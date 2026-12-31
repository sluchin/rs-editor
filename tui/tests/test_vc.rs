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

#[test]
fn test_diff_hl_marks_the_lines_changed_since_the_last_commit() {
    let dir = repository();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "one\nTWO\nthree\nfour\nfive\n").unwrap();
    let mut fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, &format!("(find-file {file:?})"));
    assert_eq!(eval(&fx, "(diff-hl-tick)"), "1");
    assert_eq!(eval(&fx, "(line-changes)"), "((5 5 change) (15 20 insert))");
    // 変わっていなければ, 決め直さない
    assert_eq!(eval(&fx, "(diff-hl-tick)"), "0");
    fx.press("C-x v ]");
    assert_eq!(eval(&fx, "(point)"), "5");
    fx.press("C-x v ]");
    assert_eq!(eval(&fx, "(point)"), "15");
    fx.press("C-x v ]");
    assert_eq!(fx.app.message(), "No further hunks found");
    fx.press("C-x v [");
    assert_eq!(eval(&fx, "(point)"), "5");
    // 書き換えている間は, 印が行に付いて動く. 保存すると決め直す
    eval(&fx, "(goto-char 1) (delete-region 1 5)");
    assert_eq!(eval(&fx, "(diff-hl-tick)"), "0");
    assert_eq!(eval(&fx, "(line-changes)"), "((1 1 change) (11 16 insert))");
    eval(&fx, "(save-buffer)");
    eval(&fx, "(diff-hl-tick)");
    assert_eq!(eval(&fx, "(line-changes)"), "((1 1 change) (11 16 insert))");
    // 始めの行を消した所は, 次の行に出す
    std::fs::write(&file, "two\nthree\n").unwrap();
    eval(&fx, "(revert-buffer #t #t) (diff-hl-tick)");
    assert_eq!(eval(&fx, "(line-changes)"), "((1 1 delete))");
    // コミットすると消える
    git(dir.path(), &["commit", "-qam", "second"]);
    assert_eq!(eval(&fx, "(diff-hl-tick)"), "1");
    assert_eq!(eval(&fx, "(line-changes)"), "()");
}

#[test]
fn test_diff_hl_modes_and_files_outside_of_a_repository() {
    let dir = repository();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "one\n").unwrap();
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(
        &fx,
        &format!("(find-file {file:?}) (global-diff-hl-mode 0)"),
    );
    assert_eq!(eval(&fx, "(line-changes)"), "()");
    eval(&fx, "(diff-hl-mode 1)");
    assert_eq!(eval(&fx, "(line-changes)"), "((5 5 delete))");
    eval(&fx, "(diff-hl-mode 0)");
    assert_eq!(eval(&fx, "(line-changes)"), "()");
    eval(&fx, "(global-diff-hl-mode 1)");
    assert_eq!(eval(&fx, "(length (line-changes))"), "1");
    // コミットの無いリポジトリと, リポジトリの外では, 印を付けない
    let empty = tempfile::tempdir().unwrap();
    git(empty.path(), &["init", "-q"]);
    let outside = tempfile::tempdir().unwrap();
    for place in [empty.path(), outside.path()] {
        let file = place.join("b.txt");
        std::fs::write(&file, "x\n").unwrap();
        eval(&fx, &format!("(find-file {file:?}) (diff-hl-tick)"));
        assert_eq!(eval(&fx, "(line-changes)"), "()");
        assert_eq!(eval(&fx, "(diff-hl-tick)"), "0");
    }
    // 変わった所の書き方の誤り
    for bad in ["(1 1 other)", "(1 1)", "1"] {
        let error = fx.app.eval(&format!("(set-line-changes #f '({bad}))"));
        assert!(error.unwrap_err().contains("(LINE COUNT KIND)"));
    }
    assert_eq!(eval(&fx, "(set-line-changes #f #f)"), "#f");
}

#[test]
fn test_the_mode_line_shows_the_state_of_the_file() {
    let dir = repository();
    let tracked = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.is_file())
        .unwrap();
    let branch = Command::new("git")
        .current_dir(dir.path())
        .args(["branch", "--show-current"])
        .output()
        .unwrap();
    let branch = String::from_utf8(branch.stdout).unwrap().trim().to_string();
    let new = dir.path().join("new.txt");
    std::fs::write(&new, "new\n").unwrap();
    let mut fx = Fixture::sized(12, 100, &[]).unwrap();
    let mode_line = |fx: &mut Fixture| {
        fx.app.draw();
        fx.screen()[10].clone()
    };
    eval(&fx, &format!("(find-file {tracked:?})"));
    assert!(mode_line(&mut fx).contains(&format!("Git-{branch}  (")));
    eval(&fx, "(insert \"x\") (save-buffer)");
    assert!(mode_line(&mut fx).contains(&format!("Git:{branch}")));
    // 登録していないファイルは, 出さない. 登録すると `@`
    eval(&fx, &format!("(find-file {new:?})"));
    assert!(!mode_line(&mut fx).contains("Git"));
    git(dir.path(), &["add", "new.txt"]);
    eval(&fx, "(vc--refresh-states)");
    assert!(mode_line(&mut fx).contains(&format!("Git@{branch}")));
}

/// バッファ NAME を, 本文 TEXT で作る.
fn make(fx: &Fixture, name: &str, text: &str) {
    eval(
        fx,
        &format!("(switch-to-buffer {name:?}) (erase-buffer) (insert {text:?})"),
    );
}

/// バッファ NAME の本文.
fn body(fx: &Fixture, name: &str) -> String {
    eval(
        fx,
        &format!("(with-current-buffer {name:?} (buffer-string))"),
    )
}

#[test]
fn test_ediff_three_buffers() {
    let mut fx = Fixture::sized(30, 100, &[]).unwrap();
    make(&fx, "a", "one\ntwo\nthree\n");
    make(&fx, "b", "one\n2\nthree\n");
    make(&fx, "c", "one\ntwo\nthree\nfour\n");
    eval(&fx, "(ediff-buffers3 \"a\" \"b\" \"c\")");
    assert_eq!(fx.app.message(), "2 differences");
    assert_eq!(eval(&fx, "(length (window-screen-list))"), "4");
    fx.press("n a b");
    assert_eq!(body(&fx, "b"), "\"one\\ntwo\\nthree\\n\"");
    fx.press("n c a");
    assert_eq!(body(&fx, "a"), "\"one\\ntwo\\nthree\\nfour\\n\"");
    for (keys, from, to) in [
        ("n a c", "a", "c"),
        ("n b a", "b", "a"),
        ("n b c", "b", "c"),
        ("n c b", "c", "b"),
    ] {
        make(&fx, "a", "A\n");
        make(&fx, "b", "B\n");
        make(&fx, "c", "C\n");
        eval(&fx, "(ediff-buffers3 \"a\" \"b\" \"c\")");
        fx.press(keys);
        assert_eq!(body(&fx, to), body(&fx, from), "{keys}");
        fx.press("q");
    }
}

#[test]
fn test_ediff_merge_with_and_without_an_ancestor() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        format!("{:?}", path.display().to_string())
    };
    let ancestor = file("base", "1\n2\n3\n4\n5\n");
    let ours = file("ours", "one\n2\n3\n4\nfive\n");
    let theirs = file("theirs", "1\n2\nTHREE\nextra\n4\n5!\n");
    let mut fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(
        &fx,
        &format!("(ediff-merge-files-with-ancestor {ours} {theirs} {ancestor})"),
    );
    // 片方だけの変更は取り, 両方の変更は並べる
    let merged = "\"one\\n2\\nTHREE\\nextra\\n4\\n<<<<<<< variant A\\nfive\\n>>>>>>> variant B\\n5!\\n======= end\\n\"";
    assert_eq!(body(&fx, "*ediff-merge*"), merged);
    fx.press("n b n a n b");
    assert_eq!(body(&fx, "*ediff-merge*"), "\"1\\n2\\n3\\n4\\n5!\\n\"");
    fx.press("p a");
    // `q` は, 聞いてから終える
    fx.feed("y");
    fx.press("q");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*ediff-merge*\"");
    assert_eq!(eval(&fx, "(length (window-screen-list))"), "1");

    // 祖先が無ければ, 違う所は全て並べる
    make(&fx, "a", "x\nsame\n");
    make(&fx, "b", "y\nsame\n");
    eval(&fx, "(ediff-merge-buffers \"a\" \"b\")");
    assert_eq!(
        body(&fx, "*ediff-merge*"),
        "\"<<<<<<< variant A\\nx\\n>>>>>>> variant B\\ny\\n======= end\\nsame\\n\""
    );
    fx.press("n b");
    assert_eq!(body(&fx, "*ediff-merge*"), "\"y\\nsame\\n\"");
    fx.press("q");
    for code in [
        format!("(ediff-merge {ours} {theirs})"),
        format!("(ediff-files3 {ours} {theirs} {ancestor})"),
    ] {
        eval(&fx, &code);
        fx.press("q");
    }
    assert!(fx.app.eval("(ediff-buffers \"a\" \"none\")").is_err());
}
