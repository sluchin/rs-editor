//! `M-x customize` と `custom-file` (`lisp/custom.scm`) の試験.

mod common;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

/// `custom-file` を一時のディレクトリにした画面.
fn fixture(dir: &std::path::Path) -> Fixture {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    let file = dir.join("sub/custom.scm");
    eval(
        &fx,
        &format!("(set! custom-file {:?})", file.to_str().unwrap()),
    );
    fx
}

#[test]
fn test_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let fx = fixture(dir.path());
    eval(
        &fx,
        "(define custom-a 1 \"A.\") (define custom-b '(x \"y\" #f) \"B.\")",
    );
    eval(&fx, "(customize-save-variable 'custom-a 2)");
    eval(
        &fx,
        "(customize-save-variable 'custom-b '(z #t \"q\\\"\" ()))",
    );
    let saved = std::fs::read_to_string(dir.path().join("sub/custom.scm")).unwrap();
    assert!(saved.contains("'(custom-a 2)"), "{saved}");
    assert!(saved.contains("'(custom-b (z #t \"q\\\"\" ()))"), "{saved}");
    eval(
        &fx,
        "(set! custom-a 0) (set! custom-b 0) (set! custom--saved '()) (custom--load)",
    );
    assert_eq!(eval(&fx, "custom-a"), "2");
    assert_eq!(eval(&fx, "(length custom-b)"), "4");
    // 改行も 1 行に書く
    assert_eq!(
        eval(&fx, "(custom--print \"a\\nb\")"),
        "\"\\\"a\\\\nb\\\"\""
    );
    eval(&fx, "(customize-set-variable 'custom-a 3)");
    assert_eq!(eval(&fx, "custom-a"), "3");
    assert!(fx
        .app
        .eval("(customize-save-variable 'custom-a car)")
        .is_err());
    eval(&fx, "(set! custom-file #f) (custom--load)");
    assert!(fx
        .app
        .eval("(customize-save-variable 'custom-a 4)")
        .is_err());
}

#[test]
fn test_screen() {
    let dir = tempfile::tempdir().unwrap();
    let fx = fixture(dir.path());
    eval(&fx, "(define zzz-option 1 \"An option.\\nMore.\")");
    eval(&fx, "(customize-apropos \"zzz-option\")");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*Customize*\"");
    assert!(
        fx.text().contains("  zzz-option: 1\n    An option.\n"),
        "{}",
        fx.text()
    );
    eval(&fx, "(customize-change-at-point 5)");
    assert!(fx.text().contains("+ zzz-option: 5"), "{}", fx.text());
    eval(&fx, "(customize-change-and-save-at-point 6)");
    assert!(fx.text().contains("* zzz-option: 6"), "{}", fx.text());
    eval(&fx, "(customize-save-at-point) (customize-redraw)");
    eval(&fx, "(customize-reset-at-point)");
    assert_eq!(eval(&fx, "zzz-option"), "1");
    assert!(fx.app.eval("(customize-reset-at-point)").is_err());
    assert!(fx
        .app
        .eval("(goto-char 1) (customize-save-at-point)")
        .is_err());
    eval(&fx, "(customize-variable 'zzz-option)");
    assert!(fx
        .app
        .eval("(customize-apropos \"no-such-thing\")")
        .is_err());
    eval(&fx, "(customize)");
    assert!(fx.text().contains("custom-file"), "{}", fx.text());
}
