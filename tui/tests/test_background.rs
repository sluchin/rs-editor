//! 裏で動かす `compile` と `grep` のテスト.

mod common;

use std::time::{Duration, Instant};

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

/// `done` が真になるまで, `shell-tick` を呼ぶ.
fn wait(fx: &Fixture, done: impl Fn(&str) -> bool, buffer: &str) -> String {
    let start = Instant::now();
    loop {
        eval(fx, "(shell-tick)");
        let text = eval(
            fx,
            &format!("(with-current-buffer \"{buffer}\" (buffer-string))"),
        );
        if done(&text) {
            return text;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{text}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn test_compile_from_a_key_goes_on_in_the_background() {
    let dir = tempfile::tempdir().unwrap();
    let mut fx = Fixture::sized(20, 100, &[]).unwrap();
    eval(&fx, &format!("(set! default-directory {:?})", dir.path()));
    eval(
        &fx,
        "(set! compile-command \"sleep 0.3; echo a.c:1: error\")",
    );
    eval(&fx, "(set! compilation-read-command #f)");
    fx.feed("c o m p i l e RET");
    fx.press("M-x");
    // コマンドは, 終わりを待たずに戻る
    let text = eval(
        &fx,
        "(with-current-buffer \"*compilation*\" (buffer-string))",
    );
    assert!(!text.contains("Compilation finished"), "{text}");
    let text = wait(
        &fx,
        |text| text.contains("Compilation finished"),
        "*compilation*",
    );
    assert!(text.contains("a.c:1: error"), "{text}");
    // 失敗した終了コード
    eval(&fx, "(set! compilation-arguments (list \"exit 3\"))");
    fx.feed("r e c o m p i l e RET");
    fx.press("M-x");
    wait(
        &fx,
        |text| text.contains("exited abnormally with code 3"),
        "*compilation*",
    );
    // 止める
    eval(&fx, "(set! compilation-arguments (list \"sleep 30\"))");
    fx.feed("r e c o m p i l e RET");
    fx.press("M-x");
    std::thread::sleep(Duration::from_millis(200));
    eval(&fx, "(kill-compilation)");
    wait(
        &fx,
        |text| text.contains("exited abnormally"),
        "*compilation*",
    );
    assert!(fx.app.eval("(kill-compilation)").is_err());
}

#[test]
fn test_grep_from_a_key_goes_on_in_the_background() {
    let dir = tempfile::tempdir().unwrap();
    for n in 0..200 {
        std::fs::write(dir.path().join(format!("f{n}.txt")), "needle\n").unwrap();
    }
    let mut fx = Fixture::sized(20, 100, &[]).unwrap();
    eval(
        &fx,
        &format!("(set! default-directory \"{}/\")", dir.path().display()),
    );
    fx.feed("g r e p RET n e e d l e RET RET");
    fx.press("M-x");
    assert!(fx.app.host().editor().background_work);
    let text = wait(&fx, |text| text.contains("Grep finished"), "*grep*");
    assert!(text.contains("200 matches"), "{text}");
    assert!(!fx.app.host().editor().background_work);
    // 途中で止める
    fx.feed("g r e p - a g a i n RET");
    fx.press("M-x");
    eval(&fx, "(kill-compilation)");
    let text = eval(&fx, "(with-current-buffer \"*grep*\" (buffer-string))");
    assert!(text.contains("Grep interrupted"), "{text}");
}
