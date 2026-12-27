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

#[test]
fn test_dir_keeps_its_repository_and_commits_unusual_names() {
    let dir = repository();
    let other = repository();
    std::fs::write(dir.path().join("日本 語.txt"), "n\n").unwrap();
    git(dir.path(), &["mv", "a.txt", "b c.txt"]);
    std::fs::write(other.path().join("a.txt"), "changed\n").unwrap();
    let mut fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, &format!("(vc-dir {:?})", dir.path()));
    let text = fx.text();
    assert!(text.contains("renamed         b c.txt"), "{text}");
    assert!(text.contains("unregistered    日本 語.txt"), "{text}");

    // ほかのリポジトリの差分を見ても, *vc-dir* は元のまま
    let visit = format!("(find-file {:?})", other.path().join("a.txt"));
    eval(&fx, &visit);
    fx.press("C-x v =");
    eval(&fx, "(switch-to-buffer \"*vc-dir*\") (vc-dir-refresh)");
    assert!(fx.text().contains("b c.txt"), "{}", fx.text());

    // 未登録と, 名前を変えたファイルに印を付けて, `v` でコミットする
    eval(
        &fx,
        "(goto-char (point-min)) (forward-line 5) (vc-dir-mark) (vc-dir-mark)",
    );
    fx.press("v");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*vc-log*\"");
    eval(&fx, "(insert \"second\")");
    fx.press("C-c C-c");
    assert_eq!(fx.app.message(), "Committed");
    let status = Command::new("git")
        .current_dir(dir.path())
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout), "");
}

#[test]
fn test_switching_branches_reads_the_buffers_again() {
    let dir = repository();
    let file = dir.path().join("a.txt");
    git(dir.path(), &["checkout", "-qb", "other"]);
    std::fs::write(&file, "other\n").unwrap();
    git(dir.path(), &["commit", "-qam", "other"]);
    git(dir.path(), &["checkout", "-q", "-"]);
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, &format!("(find-file {file:?})"));
    eval(&fx, "(vc-switch-branch \"other\")");
    assert_eq!(eval(&fx, "(buffer-string)"), "\"other\\n\"");
    // 失敗したら, 知らせる
    assert!(fx.app.eval("(vc-switch-branch \"none\")").is_err());
}

#[test]
fn test_ediff_revision_and_copying_twice() {
    let dir = repository();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "ONE\ntwo\nTHREE\n").unwrap();
    let mut fx = Fixture::sized(30, 80, &[]).unwrap();
    eval(&fx, &format!("(find-file {file:?})"));
    eval(&fx, "(vc-revision-other-window \"HEAD\")");
    eval(&fx, &format!("(find-file {file:?}) (ediff-revision)"));
    fx.press("n n a");
    let current = "(with-current-buffer \"a.txt\" (buffer-string))";
    assert_eq!(eval(&fx, current), "\"ONE\\ntwo\\nthree\\n\"");
    // 写した後は, 選び直すまで写さない
    fx.press("a");
    assert_eq!(eval(&fx, current), "\"ONE\\ntwo\\nthree\\n\"");
    fx.press("p a");
    assert_eq!(eval(&fx, current), "\"one\\ntwo\\nthree\\n\"");
    fx.press("n");
    assert_eq!(fx.app.message(), "No more differences");
}
