//! `M-x shell` (`lisp/shell.scm` と `core/src/process.rs`) のテスト. シェルは `/bin/sh`.
#![cfg(unix)]

mod common;

use common::Fixture;
use std::time::Duration;

/// `dir` のディレクトリで, `*shell*` を開く.
fn setup() -> (Fixture, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("a.txt"), "").unwrap();
    let mut fx = Fixture::sized(12, 60, &[]).unwrap();
    fx.app
        .eval("(set! explicit-shell-file-name \"/bin/sh\")")
        .unwrap();
    let file = dir.path().join("a.txt");
    fx.app
        .eval(&format!("(find-file {:?})", file.to_string_lossy()))
        .unwrap();
    fx.feed("s h e l l RET");
    fx.press("M-x");
    wait(&fx, "$ ");
    (fx, dir)
}

/// 本文が `end` で終わるまで, シェルの出力を取り込む.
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

/// 1 行を送り, 次のプロンプトまで待つ.
fn run(fx: &mut Fixture, line: &str) {
    type_text(fx, line);
    fx.press("RET");
    wait(fx, "$ ");
}

fn input(fx: &Fixture) -> String {
    let text = fx.text();
    text[text.rfind("$ ").unwrap() + 2..].to_string()
}

#[test]
fn test_shell_sends_lines_and_follows_cd() {
    let (mut fx, dir) = setup();
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"*shell*\"");
    run(&mut fx, "echo $((6*7))");
    assert!(fx.text().contains("$ echo $((6*7))\n42\n"), "{}", fx.text());
    run(&mut fx, "cd sub");
    let sub = format!("{}/sub/", dir.path().display());
    assert_eq!(
        fx.app.eval("(buffer-default-directory)").unwrap(),
        format!("{sub:?}")
    );
    // 無いディレクトリへの cd では, 変えない
    run(&mut fx, "cd nowhere");
    assert_eq!(
        fx.app.eval("(buffer-default-directory)").unwrap(),
        format!("{sub:?}")
    );
    // もう一度呼んでも, 同じシェルを使う
    let before = fx.text();
    fx.app.eval("(shell)").unwrap();
    assert_eq!(fx.text(), before);
}

#[test]
fn test_shell_edits_the_input_and_goes_through_the_history() {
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
    // C-a は入力の始めへ, C-d は 1 文字を消し, C-c C-u は入力を消す
    fx.press("C-a C-d");
    assert_eq!(input(&fx), "bc");
    fx.press("C-c C-u");
    assert_eq!(input(&fx), "");
    // 前の行で RET を押すと, その行をもう一度送る
    fx.press("M-< C-a RET");
    wait(&fx, "$ ");
    assert!(fx.text().ends_with("$ echo one\none\n$ "), "{}", fx.text());
    // 入力より前の行の C-a は, 行の始め
    fx.press("M-< C-e C-a");
    assert_eq!(fx.point(), 0);
}

#[test]
fn test_shell_interrupts_ends_and_restarts() {
    let (mut fx, _dir) = setup();
    type_text(&mut fx, "sleep 100");
    fx.press("RET");
    std::thread::sleep(Duration::from_millis(200));
    fx.press("C-c C-c");
    wait(&fx, "$ ");
    // 入力の途中に届いた出力は, 入力の前に入る
    type_text(&mut fx, "(sleep 0.3; echo late) &");
    fx.press("RET");
    wait(&fx, "$ ");
    type_text(&mut fx, "xy");
    wait(&fx, "late\nxy");
    assert_eq!(fx.point(), fx.text().chars().count());
    fx.press("C-c C-u C-c C-d");
    wait(&fx, "Process shell finished\n");
    assert!(fx.app.eval("(shell--send \"a\")").unwrap().contains("#f"));
    fx.press("RET");
    assert_eq!(fx.app.message(), "Current buffer has no process");
    // 呼び直すと, 新しいシェルを起動する
    fx.app.eval("(shell)").unwrap();
    wait(&fx, "$ ");
    // 本文の終わりの C-d は, EOF
    fx.press("C-d");
    wait(&fx, "Process shell finished\n");
}

#[test]
fn test_shell_names_the_buffer_and_shows_output_while_waiting_for_keys() {
    let (mut fx, _dir) = setup();
    fx.feed("s h e l l RET m y RET");
    fx.press("C-u M-x");
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"my\"");
    // 名前を変えても, 消しても, シェルは付いていく
    fx.app.eval("(rename-buffer \"other\")").unwrap();
    wait(&fx, "$ ");
    type_text(&mut fx, "echo waited");
    fx.press("RET");
    for _ in 0..100 {
        fx.feed(&["<idle>"; 30].join(" "));
        fx.app.run();
        if fx.text().ends_with("waited\n$ ") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(fx.text().ends_with("waited\n$ "), "{}", fx.text());
    // 選んでいないウィンドウでも, 出力を追いかける
    type_text(&mut fx, "seq 40");
    fx.press("RET C-x 2 C-x o");
    fx.app.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    for _ in 0..500 {
        fx.app.eval("(shell-tick)").unwrap();
        fx.app.draw();
        if fx.screen().iter().any(|line| line.trim() == "40") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(fx.screen().iter().any(|line| line.trim() == "40"));
    fx.app.eval("(kill-buffer \"other\")").unwrap();
    assert!(fx.app.host().editor().processes.is_running());
    fx.app.eval("(kill-buffer \"*shell*\")").unwrap();
    assert!(!fx.app.host().editor().processes.is_running());
}
