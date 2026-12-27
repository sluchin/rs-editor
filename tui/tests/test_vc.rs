//! バージョン管理 (`C-x v`), `diff-mode`, `ediff` の試験.

mod common;

use std::path::Path;
use std::process::Command;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
        .status;
    assert!(status.success(), "git {args:?}");
}

/// `a.txt` を 1 回コミットしたリポジトリ.
fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["config", "user.email", "t@example.com"]);
    std::fs::write(dir.path().join("a.txt"), "one\ntwo\nthree\n").unwrap();
    git(dir.path(), &["add", "a.txt"]);
    git(dir.path(), &["commit", "-qm", "first"]);
    dir
}

#[test]
fn test_diff_log_annotate_and_commit() {
    let dir = repository();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "one\nTWO\nthree\n").unwrap();
    let mut fx = Fixture::sized(30, 100, &[]).unwrap();
    let visit = format!("(delete-other-windows) (find-file {file:?})");

    eval(&fx, &visit);
    fx.press("C-x v =");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*vc-diff*\"");
    assert!(fx.text().contains("-two\n+TWO\n"), "{}", fx.text());
    eval(&fx, "(goto-char (point-min))");
    fx.press("n RET");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"a.txt\"");

    eval(&fx, &visit);
    fx.press("C-x v l");
    assert!(fx.text().contains("    first"), "{}", fx.text());
    fx.press("d");
    assert!(fx.text().contains("+one"), "{}", fx.text());

    eval(&fx, &visit);
    fx.press("C-x v g");
    assert!(fx.text().contains("two") || fx.text().contains("TWO"));

    eval(&fx, &visit);
    fx.press("C-x v v");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*vc-log*\"");
    eval(&fx, "(insert \"second\")");
    fx.press("C-c C-c");
    assert_eq!(fx.app.message(), "Committed");
    eval(&fx, &visit);
    fx.press("C-x v =");
    assert!(
        fx.app.message().starts_with("No changes"),
        "{}",
        fx.app.message()
    );
}

#[test]
fn test_dir_register_and_revert() {
    let dir = repository();
    std::fs::write(dir.path().join("new.txt"), "n\n").unwrap();
    std::fs::write(dir.path().join("a.txt"), "changed\n").unwrap();
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, &format!("(vc-dir {:?})", dir.path()));
    let text = fx.text();
    assert!(text.contains("edited          a.txt"), "{text}");
    assert!(text.contains("unregistered    new.txt"), "{text}");
    eval(
        &fx,
        "(goto-char (point-min)) (forward-line 6) (vc-register)",
    );
    assert!(
        fx.text().contains("added           new.txt"),
        "{}",
        fx.text()
    );
    eval(
        &fx,
        "(goto-char (point-min)) (forward-line 5) (vc-dir-mark)",
    );
    assert!(fx.text().contains("  * edited"), "{}", fx.text());
    eval(
        &fx,
        "(goto-char (point-min)) (forward-line 5) (vc-dir-unmark)",
    );
    assert!(!fx.text().contains('*'), "{}", fx.text());
    eval(&fx, "(goto-char (point-min)) (forward-line 5)");
    fx.feed("y");
    eval(&fx, "(vc-revert)");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "one\ntwo\nthree\n"
    );
}

#[test]
fn test_ediff_copies_a_difference() {
    let mut fx = Fixture::sized(30, 80, &[]).unwrap();
    eval(&fx, "(switch-to-buffer \"a\") (insert \"one\\ntwo\\n\")");
    eval(&fx, "(switch-to-buffer \"b\") (insert \"one\\n2\\n\")");
    eval(&fx, "(ediff-buffers \"a\" \"b\")");
    fx.press("n a");
    assert_eq!(
        eval(&fx, "(with-current-buffer \"b\" (buffer-string))"),
        "\"one\\ntwo\\n\""
    );
    fx.press("q");
}
