//! `M-x eshell` (`lisp/eshell.scm`) のテスト. 外部のコマンドは `/bin/sh` で動く.
#![cfg(unix)]

mod common;

use common::Fixture;
use std::time::Duration;

/// `dir` のディレクトリで, `*eshell*` を開く.
fn setup() -> (Fixture, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
    let mut fx = Fixture::sized(12, 60, &[]).unwrap();
    let file = dir.path().join("a.txt");
    fx.app
        .eval(&format!("(find-file {:?})", file.to_string_lossy()))
        .unwrap();
    fx.feed("e s h e l l RET");
    fx.press("M-x");
    (fx, dir)
}

/// 本文が `end` で終わるまで, コマンドの出力を取り込む.
fn wait(fx: &Fixture, end: &str) {
    for _ in 0..500 {
        fx.app.eval("(shell-tick)").unwrap();
        if fx.text().ends_with(end) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no {end:?} at the end of {:?}", fx.text());
}

fn type_text(fx: &mut Fixture, text: &str) {
    for c in text.chars() {
        let key = if c == ' ' {
            "SPC".to_string()
        } else {
            c.to_string()
        };
        fx.press(&key);
    }
}

/// 1 行を実行して, 次のプロンプトまで待ち, 出力を返す.
fn run(fx: &mut Fixture, line: &str) -> String {
    let start = fx.text().chars().count();
    type_text(fx, line);
    fx.press("RET");
    wait(fx, " $ ");
    let output: String = fx.text().chars().skip(start).collect();
    let output = output.split_once('\n').map_or("", |(_, rest)| rest);
    output[..output.rfind('\n').map_or(0, |end| end + 1)].to_string()
}

fn input(fx: &Fixture) -> String {
    let text = fx.text();
    text[text.rfind(" $ ").unwrap() + 3..].to_string()
}

#[test]
fn test_eshell_runs_its_commands_and_lisp() {
    let (mut fx, dir) = setup();
    let root = dir.path().display().to_string();
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"*eshell*\"");
    assert_eq!(
        fx.text(),
        format!("Welcome to the Emacs shell\n\n{root} $ ")
    );
    assert_eq!(run(&mut fx, ""), "");
    assert_eq!(run(&mut fx, "pwd"), format!("{root}\n"));
    assert_eq!(
        run(&mut fx, "cd -"),
        "cd: no such directory: -\n".to_string()
    );
    assert_eq!(run(&mut fx, "cd sub; pwd"), format!("{root}/sub\n"));
    assert_eq!(run(&mut fx, "cd -; pwd"), format!("{root}\n"));
    assert_eq!(run(&mut fx, "cd a b"), "cd: too many arguments\n");
    assert_eq!(
        run(&mut fx, "cd nowhere && pwd"),
        "cd: no such directory: nowhere\n"
    );
    assert_eq!(run(&mut fx, "cd sub && pwd; cd -"), format!("{root}/sub\n"));
    // 引用符, `\`, 変数, `~`
    assert_eq!(run(&mut fx, "cd \"s\"u'b'; cd \\.."), "");
    run(&mut fx, "cd ~");
    assert!(fx.text().ends_with("\n~ $ "), "{}", fx.text());
    run(&mut fx, "cd $HOME/");
    assert!(fx.text().ends_with("\n~ $ "), "{}", fx.text());
    run(&mut fx, "cd");
    assert_eq!(
        run(&mut fx, "cd $ \"$NO_SUCH_VARIABLE\""),
        "cd: too many arguments\n"
    );
    run(&mut fx, &format!("cd {root}"));
    assert_eq!(run(&mut fx, "(+ 1 2)"), "3\n");
    assert_eq!(run(&mut fx, "(concat \"a;\" \"b\")"), "a;b\n");
    assert_eq!(run(&mut fx, "(list 1 2)"), "(1 2)\n");
    assert_eq!(run(&mut fx, "(if #f #f)"), "");
    assert_eq!(run(&mut fx, "(error \"boom %s\" 1)"), "boom 1\n");
    assert!(run(&mut fx, "(car 1)").contains("wrong-type-argument"));
    assert_eq!(
        run(&mut fx, "which cd sh find-file no-such; which"),
        "cd is a built-in command\n/usr/bin/sh\nfind-file is a Lisp function\n\
         which: no no-such in PATH\n"
    );
    assert_eq!(
        run(&mut fx, "no-such-command"),
        "no-such-command: command not found\n"
    );
    assert_eq!(run(&mut fx, "concat a b"), "ab\n");
    assert_eq!(
        run(&mut fx, "history"),
        format!(
            "{}history\n",
            run_history(&fx)
                .strip_suffix("history\n")
                .unwrap_or_default()
        )
    );
    run(&mut fx, "clear");
    assert_eq!(fx.text(), format!("{root} $ "));
}

/// 覚えた行 (古い順).
fn run_history(fx: &Fixture) -> String {
    let lines = fx
        .app
        .eval("(apply concat (map (lambda (l) (concat l \"\\n\")) (reverse eshell-input-history)))")
        .unwrap();
    lines
        .trim_matches('"')
        .replace("\\n", "\n")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

#[test]
fn test_eshell_runs_external_commands() {
    let (mut fx, dir) = setup();
    assert_eq!(run(&mut fx, "cat a.txt | tr a-z A-Z"), "HELLO\n");
    assert_eq!(run(&mut fx, "X=1 env | grep ^X="), "X=1\n");
    assert_eq!(run(&mut fx, "/bin/echo 'a;b'; pwd"), {
        format!("a;b\n{}\n", dir.path().display())
    });
    // 実行中の行は, コマンドに送る
    type_text(&mut fx, "cat; echo done");
    fx.press("RET");
    std::thread::sleep(Duration::from_millis(200));
    type_text(&mut fx, "in");
    fx.press("RET");
    wait(&fx, "in\nin\n");
    fx.press("C-c C-d");
    wait(&fx, " $ ");
    assert!(fx
        .text()
        .ends_with(&format!("in\nin\ndone\n{} $ ", dir.path().display())));
    type_text(&mut fx, "sleep 100");
    fx.press("RET");
    std::thread::sleep(Duration::from_millis(200));
    fx.press("C-c C-c");
    wait(&fx, " $ ");
    // 打ちかけの入力は, 次のプロンプトのあとに残る
    type_text(&mut fx, "sleep 0.3; echo late");
    fx.press("RET");
    type_text(&mut fx, "xy");
    wait(&fx, " $ xy");
    assert!(fx.text().contains("late\n"));
    assert_eq!(fx.point(), fx.text().chars().count());
}

#[test]
fn test_eshell_edits_the_input_and_goes_through_the_history() {
    let (mut fx, _dir) = setup();
    run(&mut fx, "echo one");
    run(&mut fx, "echo two");
    fx.press("M-p M-p M-p");
    assert_eq!(input(&fx), "echo one");
    fx.press("M-n");
    assert_eq!(input(&fx), "echo two");
    fx.press("M-n M-n");
    assert_eq!(input(&fx), "");
    type_text(&mut fx, "abc");
    fx.press("C-a C-d");
    assert_eq!(input(&fx), "bc");
    fx.press("C-c C-u");
    assert_eq!(input(&fx), "");
    fx.press("M-< C-n C-n C-a RET");
    wait(&fx, " $ ");
    fx.press("M-< C-e C-a");
    assert_eq!(fx.point(), 0);
}

#[test]
fn test_eshell_sessions_and_exit() {
    let (mut fx, _dir) = setup();
    // 名前を変えても, 続けて使える
    fx.app.eval("(rename-buffer \"mine\")").unwrap();
    assert_eq!(run(&mut fx, "(+ 2 3)"), "5\n");
    fx.app.eval("(eshell)").unwrap();
    fx.app.eval("(eshell)").unwrap();
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"*eshell*\"");
    fx.app.eval("(eshell 2)").unwrap();
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"*eshell*<2>\"");
    fx.feed("e s h e l l RET");
    fx.press("C-u M-x");
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"*eshell*<3>\"");
    // 残りの行で別のバッファに移っても, 打ちかけの入力は eshell に残る
    type_text(&mut fx, "sleep 0.3; find-file a.txt");
    fx.press("RET");
    type_text(&mut fx, "xy");
    for _ in 0..500 {
        fx.app.eval("(shell-tick)").unwrap();
        if !fx.app.host().editor().processes.is_running() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    fx.app.eval("(switch-to-buffer \"*eshell*<3>\")").unwrap();
    assert!(fx.text().ends_with(" $ xy"), "{}", fx.text());
    fx.press("C-c C-u");
    type_text(&mut fx, "exit");
    fx.press("RET");
    assert_ne!(fx.app.eval("(buffer-name)").unwrap(), "\"*eshell*<3>\"");
    // Lisp の関数でバッファを消しても, 何も出さない
    fx.app.eval("(eshell 4)").unwrap();
    type_text(&mut fx, "(kill-buffer \"*eshell*<4>\")");
    fx.press("RET");
    assert_eq!(
        fx.app
            .eval("(member \"*eshell*<4>\" (buffer-list))")
            .unwrap(),
        "#f"
    );
    fx.app.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    assert!(fx.app.eval("(eshell-send-input)").is_err());
}
