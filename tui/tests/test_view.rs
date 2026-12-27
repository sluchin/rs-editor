//! View モード (`lisp/view.scm`) と, 起動の引数のファイル, ibuffer の名前の幅, `M-x` のキーの案内, isearch の貼り付けの試験.

mod common;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

#[test]
fn test_view_keeps_read_only_and_local_keys() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("v.txt");
    std::fs::write(&file, "text\n").unwrap();
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, &format!("(view-file {file:?}) (view-file {file:?})"));
    eval(&fx, "(view-exit)");
    assert_eq!(eval(&fx, "(buffer-read-only)"), "#f");

    eval(&fx, "(local-set-key \"q\" 'what-line) (view-mode)");
    assert_eq!(eval(&fx, "(local-key-binding \"q\")"), "\"view-quit\"");
    eval(&fx, "(view-mode)");
    assert_eq!(eval(&fx, "(local-key-binding \"q\")"), "\"what-line\"");
    assert_eq!(eval(&fx, "(local-key-binding \"RET\")"), "#f");
}

#[test]
fn test_startup_files_are_relative_to_the_same_directory() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join("tests")).unwrap();
    eval(&fx, &format!("(set-buffer-directory {:?})", dir.path()));
    fx.app
        .open_files(&["src/a.rs".to_string(), "tests/b.rs".to_string()])
        .unwrap();
    let name = eval(&fx, "(buffer-file-name)");
    assert!(name.ends_with("/tests/b.rs\""), "{name}");
    assert!(!name.contains("src/tests"), "{name}");
}

#[test]
fn test_ibuffer_shortens_wide_names() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, "(switch-to-buffer \"会議議事録二〇二六年\") (ibuffer)");
    assert!(fx.text().contains("会議議事録二〇..."), "{}", fx.text());
}

#[test]
fn test_key_hint_keeps_the_message_of_the_command() {
    let mut fx = Fixture::sized(30, 120, &[]).unwrap();
    for key in "w h a t - l i n e RET".split(' ') {
        fx.feed(key);
    }
    fx.press("M-x");
    let message = fx.app.message();
    assert!(message.starts_with("Line 1"), "{message}");
}

#[test]
fn test_yank_into_regexp_isearch_is_literal() {
    let mut fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, "(insert \"a.c abc a.c\") (goto-char (point-min))");
    eval(&fx, "(kill-new \"a.c\") (forward-char 1)");
    for key in ["C-y", "RET"] {
        fx.feed(key);
    }
    fx.press("C-M-s");
    // "abc" ではなく, 後ろの "a.c" に合う
    assert_eq!(eval(&fx, "(point)"), "12");
}

#[test]
fn test_rust_regexp_quote_escapes_parentheses() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    assert_eq!(
        eval(
            &fx,
            "(regexp-match (rust-regexp-quote \"f(a|b)\") \"x f(a|b)\")"
        ),
        "(\"f(a|b)\")"
    );
}
