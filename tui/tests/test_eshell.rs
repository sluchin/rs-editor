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
    // 履歴と別名は, 利用者のディレクトリに保存しない
    fx.app
        .eval("(begin (set! eshell-history-file-name #f) (set! eshell-aliases-file-name #f))")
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
    assert!(run(&mut fx, "history 2").ends_with("concat a b\n23  history 2\n"));
    run(&mut fx, "clear-scrollback");
    assert_eq!(fx.text(), format!("{root} $ "));
    run(&mut fx, "clear");
    assert!(
        fx.text().ends_with(&format!("\n\n{root} $ ")),
        "{}",
        fx.text()
    );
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

#[test]
fn test_eshell_expands_redirects_and_loops() {
    let (mut fx, _dir) = setup();
    let cases: &[(&str, &str)] = &[
        ("false || echo no; true && echo yes", "no\nyes\n"),
        ("sh -c 'exit 3'; echo $?", "3\n"),
        ("echo ${echo a b} $(+ 1 2) \"$(list 1 2)\"", "a b 3 1 2\n"),
        (
            "echo *.txt '*.txt' s?b no*match [a]*",
            "a.txt *.txt sub no*match a.txt\n",
        ),
        ("echo a b | tr a-z A-Z", "A B\n"),
        ("printnl b a | sort | head -n 1", "a\n"),
        ("cat a.txt | cat > #<buffer out>; echo done", "done\n"),
        ("echo more >> #<out>", ""),
        (
            "(with-current-buffer \"out\" (buffer-string))",
            "hello\nmore\n\n",
        ),
        ("echo new > #<buffer out>; cat a.txt >>> #<out>", ""),
        ("echo x > f; echo y >> f; cat f; cat < f", "x\ny\nx\ny\n"),
        ("cat f > g 2>&1; cat g; echo z > /dev/null", "x\ny\n"),
        ("for i in 1 2 ${echo 3} {echo n$i}", "n1\nn2\nn3\n"),
        ("if {test -f f} {echo file} {echo none}", "file\n"),
        (
            "unless {test -f f} {echo none}; if (= 1 1) {echo eq}",
            "eq\n",
        ),
        ("touch w; while {test -f w} {rm w; echo once}", "once\n"),
        ("until {test -f w} {touch w}; echo $_", "w\n"),
        ("alias hi 'echo hi $1 $*'; hi a b", "hi a a b\n"),
        ("alias ls 'ls -d $*'; ls sub | cat", "sub\n"),
        (
            "which hi; unalias hi ls",
            "hi is an alias for echo hi $1 $*\n",
        ),
        (
            "export A=1 B=two; A=3 sh -c 'echo $A$B'; unset A; echo \"[$A]\"",
            "3two\n[]\n",
        ),
        ("setenv C c; C=d; sh -c 'echo $C'", "d\n"),
        ("echo 'echo $1' > s; . s arg; source s", "arg\n\n"),
        ("+ 1 2", "3\n"),
        ("listify a b", "(\"a\" \"b\")\n"),
    ];
    for (line, output) in cases {
        assert_eq!(run(&mut fx, line), *output, "{line}");
    }
}

#[test]
fn test_eshell_completes_searches_and_manages_output() {
    let (mut fx, dir) = setup();
    type_text(&mut fx, "cat a.");
    fx.press("TAB");
    assert_eq!(input(&fx), "cat a.txt ");
    fx.press("C-c C-u");
    type_text(&mut fx, "cd su");
    fx.press("TAB");
    assert_eq!(input(&fx), "cd sub/");
    fx.press("C-c C-u");
    type_text(&mut fx, "clear-scr");
    fx.press("TAB");
    assert_eq!(input(&fx), "clear-scrollback ");
    fx.press("C-c C-u");

    assert_eq!(run(&mut fx, "echo first second"), "first second\n");
    assert_eq!(run(&mut fx, "!!"), "first second\n");
    assert_eq!(run(&mut fx, "echo !$"), "second\n");
    assert_eq!(run(&mut fx, "!echo"), "second\n");
    assert_eq!(run(&mut fx, "!1"), "first second\n");
    assert_eq!(run(&mut fx, "!-1"), "first second\n");
    assert_eq!(run(&mut fx, "!nothing"), "!nothing: event not found\n");
    assert_eq!(run(&mut fx, "echo '!!' a!"), "!! a!\n");

    fx.app
        .eval("(eshell-previous-matching-input \"first\")")
        .unwrap();
    assert_eq!(input(&fx), "echo first second");
    fx.app.eval("(eshell-next-matching-input \"a!\")").unwrap();
    assert_eq!(input(&fx), "echo '!!' a!");
    fx.press("C-c C-u");

    fx.press("C-c C-p");
    let line = |fx: &Fixture| {
        fx.app
            .eval("(buffer-substring (point) (line-end-position))")
            .unwrap()
    };
    assert_eq!(line(&fx), "\"echo '!!' a!\"");
    fx.press("C-c C-n");
    assert_eq!(line(&fx), "\"\"");
    fx.press("C-c C-r");
    assert_eq!(line(&fx), "\"!! a!\"");
    fx.press("C-c C-o");
    assert!(fx.text().contains("a!\n*** output flushed ***\n"));
    fx.press("C-c M-o");
    assert_eq!(fx.text(), format!("{} $ ", dir.path().display()));

    // 出力を取り込む ${} と, パイプの途中の組み込みのコマンド
    assert_eq!(
        run(&mut fx, "echo ${cat a.txt}-${printf 'x\\ny'}"),
        "hello- x y\n"
    );
    assert_eq!(run(&mut fx, "cat a.txt | echo ignored | cat"), "ignored\n");
    assert_eq!(run(&mut fx, "echo ${echo"), "Unterminated {\n");
    assert_eq!(run(&mut fx, "echo >"), "Missing redirection target\n");
}

#[test]
fn test_eshell_saves_the_history_and_the_aliases() {
    let (mut fx, dir) = setup();
    let config = dir.path().join("config");
    fx.app
        .eval(&format!(
            "(begin (set! user-emacs-directory {:?}) (set! eshell-history-file-name \"history\") \
             (set! eshell-aliases-file-name \"aliases\") (set! eshell-history-size 2))",
            format!("{}/", config.display())
        ))
        .unwrap();
    run(&mut fx, "alias ll 'ls -l $*'");
    run(&mut fx, "echo one");
    run(&mut fx, "echo two");
    let saved = |name: &str| std::fs::read_to_string(config.join(name)).unwrap();
    assert_eq!(saved("history"), "echo one\necho two\n");
    assert_eq!(saved("aliases"), "ll ls -l $*\n");
    fx.app
        .eval(
            "(begin (set! eshell-input-history '()) (set! eshell--aliases '()) \
             (set! eshell--history-loaded #f) (eshell--load))",
        )
        .unwrap();
    assert_eq!(run(&mut fx, "alias"), "alias ll ls -l $*\n");
    assert_eq!(run(&mut fx, "history 2"), "1  alias\n2  history 2\n");
}

#[test]
fn test_eshell_shows_diff_and_man_in_their_own_buffers() {
    let (mut fx, dir) = setup();
    std::fs::write(dir.path().join("b.txt"), "bye\n").unwrap();
    assert_eq!(run(&mut fx, "diff a.txt b.txt"), "");
    assert_eq!(
        fx.app
            .eval("(list (buffer-name) (if (get-buffer \"*Diff*\") #t #f))")
            .unwrap(),
        "(\"*eshell*\" #t)"
    );
    // `*` を付けた名前, 引数の数が違うもの, パイプは, 外部のコマンドの出力になる
    assert!(run(&mut fx, "*diff a.txt b.txt").contains("> bye"));
    assert!(run(&mut fx, "diff -u a.txt b.txt").contains("+bye"));
    assert!(run(&mut fx, "diff a.txt b.txt | cat").contains("> bye"));
    assert_eq!(run(&mut fx, "which diff"), "/usr/bin/diff\n".to_string());
    run(&mut fx, "man ls");
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"*eshell*\"");
}

#[test]
fn test_eshell_goes_on_after_an_error_behind_a_program() {
    let (mut fx, _dir) = setup();
    let error = "(wrong-type-argument listp 1)\n";
    for line in [
        "echo ${sleep 0.05} $(car 1)",
        "echo ${echo a} $(car 1)",
        "if {sleep 0.05} {echo $(car 1)}",
        "while {sleep 0.05; echo $(car 1)} {echo b}",
        "echo a | cat; echo ${sleep 0.05} $(car 1)",
    ] {
        assert!(run(&mut fx, line).ends_with(error), "{line}");
        assert_eq!(run(&mut fx, "echo ok"), "ok\n", "{line}");
    }
    // 失敗の後の `||` は続ける
    let output = run(&mut fx, "echo ${sleep 0.05} $(car 1) || echo next");
    assert_eq!(output, format!("{error}next\n"));
}

#[test]
fn test_eshell_prompts_again_after_the_buffer_is_renamed() {
    let (mut fx, _dir) = setup();
    type_text(&mut fx, "sleep 0.1; echo done");
    fx.press("RET");
    fx.app.eval("(rename-buffer \"renamed\")").unwrap();
    wait(&fx, " $ ");
    assert!(fx.text().contains("\ndone\n"), "{}", fx.text());
    assert_eq!(run(&mut fx, "false"), "");
    assert_eq!(run(&mut fx, "echo $?"), "1\n");
    // 状態は, 新しい名前へ移る
    fx.app.eval("(rename-buffer \"again\")").unwrap();
    assert_eq!(run(&mut fx, "echo $_"), "1\n");
    // `clear` の位置合わせは, 次のプロンプトまで残る
    type_text(&mut fx, "clear; sleep 0.1");
    fx.press("RET");
    fx.app.eval("(rename-buffer \"cleared\")").unwrap();
    assert_eq!(fx.app.eval("eshell--recenter").unwrap(), "\"cleared\"");
    let start = std::time::Instant::now();
    while fx.app.eval("eshell--recenter").unwrap() != "#f" {
        assert!(start.elapsed().as_secs() < 10, "{}", fx.text());
        std::thread::sleep(Duration::from_millis(20));
        fx.app.eval("(shell-tick)").unwrap();
    }
}

#[test]
fn test_eshell_tree_does_not_follow_links_and_appends_bytes() {
    let (mut fx, dir) = setup();
    for name in ["l1", "l2"] {
        std::os::unix::fs::symlink(".", dir.path().join(name)).unwrap();
    }
    std::fs::write(dir.path().join("sub/x"), "").unwrap();
    assert_eq!(run(&mut fx, "echo **/x"), "sub/x\n");
    // UTF-8 でないファイルにも足せる
    let file = dir.path().join("bytes");
    std::fs::write(&file, b"\xff\n").unwrap();
    assert_eq!(run(&mut fx, "echo hi >> bytes"), "");
    assert_eq!(std::fs::read(&file).unwrap(), b"\xff\nhi\n");
}

#[test]
fn test_an_error_in_one_idle_task_does_not_stop_the_others() {
    let (fx, _dir) = setup();
    fx.app
        .eval(
            "(begin (define ran 0) (define (bad) (car 1)) (define (good) (set! ran (+ ran 1)) 2))",
        )
        .unwrap();
    assert_eq!(fx.app.eval("(idle-tick bad good)").unwrap(), "3");
    assert!(fx.app.message().contains("listp"), "{}", fx.app.message());
    // 同じエラーは, 1 度だけ出す
    fx.app.eval("(message \"other\")").unwrap();
    assert_eq!(fx.app.eval("(idle-tick bad good)").unwrap(), "2");
    assert_eq!(fx.app.message(), "other");
    assert_eq!(fx.app.eval("ran").unwrap(), "2");
}
