//! `M-x term` (`lisp/term.scm`) のテスト. プログラムは `/bin/sh` を動かす.
#![cfg(unix)]

mod common;

use common::Fixture;
use std::time::Duration;

/// `/bin/sh` を, `*terminal*` で動かす.
fn setup() -> Fixture {
    let mut fx = Fixture::sized(12, 60, &[]).unwrap();
    fx.app
        .eval("(set! explicit-term-file-name \"/bin/sh\")")
        .unwrap();
    fx.feed("t e r m RET RET");
    fx.press("M-x");
    fx
}

/// 本文が `end` を含むまで, 出力を取り込む.
fn wait(fx: &Fixture, end: &str) {
    for _ in 0..500 {
        fx.app.eval("(shell-tick)").unwrap();
        if fx.text().contains(end) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no {end:?} in {:?}", fx.text());
}

fn send(fx: &mut Fixture, line: &str) {
    for c in line.chars() {
        let key = if c == ' ' {
            "SPC".to_string()
        } else {
            c.to_string()
        };
        fx.press(&key);
    }
    fx.press("RET");
}

#[test]
fn test_term_runs_a_program() {
    let mut fx = setup();
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"*terminal*\"");
    send(&mut fx, "stty size; echo ok-$((1+2))");
    wait(&fx, "ok-3\n");
    send(&mut fx, "exit");
    wait(&fx, "Process terminal finished");
}

#[test]
fn test_term_char_mode_and_line_mode() {
    let mut fx = setup();
    send(&mut fx, "echo one");
    wait(&fx, "one\n$ ");
    // C-c C-c は, プログラムを止める
    send(&mut fx, "sleep 30");
    fx.feed("");
    fx.press("C-c");
    fx.press("C-c");
    send(&mut fx, "echo two");
    wait(&fx, "two\n$ ");

    fx.press("C-c");
    fx.press("C-j");
    send(&mut fx, "echo line$((2+1))");
    wait(&fx, "line3\n$ ");
    fx.press("M-p");
    assert!(fx.text().ends_with("$ echo line$((2+1))"));
    fx.press("M-p");
    fx.press("M-n");
    assert!(fx.text().ends_with("$ "), "{:?}", fx.text());
    fx.press("M-n");
    // 送っていない入力は, char mode に戻るときに送る
    fx.app.eval("(insert \"echo pend\")").unwrap();
    fx.press("C-c");
    fx.press("C-k");
    send(&mut fx, "ing");
    wait(&fx, "pending\n$ ");

    // C-c の後のキーは, C-x の後のキーとして扱う
    fx.press("C-c");
    fx.press("2");
    assert_eq!(fx.app.eval("(length (window-list))").unwrap(), "2");
    fx.app.eval("(shell-tick)").unwrap();
    send(&mut fx, "stty size");
    wait(&fx, "stty size\n5 59\n");
    fx.press("C-c");
    fx.press("1");

    // もう一度呼ぶと, 同じ端末を出す
    fx.app.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    fx.feed("t e r m RET RET");
    fx.press("M-x");
    assert!(fx.text().contains("pending"));

    // 全画面のプログラムは, 画面の始まりをウィンドウの上の端に合わせる
    send(&mut fx, "printf '\\033[?1049h\\033[HFULL'; cat");
    wait(&fx, "FULL");
    fx.app.eval("(shell-tick)").unwrap();
    fx.app.draw();
    assert!(fx.screen()[0].starts_with("FULL"), "{:?}", fx.screen());
    fx.press("C-c");
    fx.press("C-d");
    fx.press("C-d");
}

#[test]
fn test_term_without_a_program() {
    let mut fx = setup();
    send(&mut fx, "exit");
    wait(&fx, "Process terminal finished");
    // 終了した後は, 普通のバッファ
    fx.press("x");
    assert!(fx.text().ends_with('x'));
    let error = |fx: &Fixture, code: &str| fx.app.eval(code).unwrap_err().to_string();
    assert!(error(&fx, "(term-interrupt-subjob)").contains("no process"));
    fx.app.eval("(switch-to-buffer \"other\")").unwrap();
    for code in ["(term-line-mode)", "(term-send-input)"] {
        assert!(error(&fx, code).contains("no terminal"), "{code}");
    }
    assert_eq!(fx.app.eval("(term--resize 5 5)").unwrap(), "#f");
    assert_eq!(fx.app.eval("(term--output \"x\")").unwrap(), "#f");
}

#[test]
fn test_term_output_is_followed_in_an_unselected_window() {
    let mut fx = setup();
    send(&mut fx, "sleep 1; seq 30; echo end-$((1+2))");
    fx.press("C-c");
    fx.press("2");
    fx.press("C-c");
    fx.press("o");
    fx.app.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    fx.app.draw();
    fx.app.eval("(other-window 1)").unwrap();
    wait(&fx, "end-3");
    fx.app.eval("(other-window 1)").unwrap();
    fx.app.draw();
    assert!(
        fx.screen().iter().any(|row| row.starts_with("end-3")),
        "{:?}",
        fx.screen()
    );
}
