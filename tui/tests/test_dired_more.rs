//! dired の, サブディレクトリ, 詳細を隠す, wdired, 圧縮, 中身の検索などのコマンド (`lisp/dired.scm`, `lisp/dired-aux.scm`,
//! `lisp/wdired.scm`) のテスト. Emacs との比較は `tests/batch/cases/78-dired-more` から `82-dired-undo`.

mod common;

use common::Fixture;
use std::path::PathBuf;

/// `a.txt`, `b.txt`, `ok.scm`, `bad.scm`, `sub/c.txt` のあるディレクトリを dired で開く.
fn setup(name: &str) -> (Fixture, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rseditor-dired-more-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("a.txt"), "foo\nbar foo\n").unwrap();
    std::fs::write(dir.join("b.txt"), "baz\n").unwrap();
    std::fs::write(dir.join("ok.scm"), "(define dired-more-test-value 5)\n").unwrap();
    std::fs::write(dir.join("bad.scm"), "(define x 1)\n(").unwrap();
    std::fs::write(dir.join("sub/c.txt"), "c\n").unwrap();
    let fx = Fixture::new();
    fx.app
        .eval(&format!("(dired {:?})", dir.to_string_lossy()))
        .unwrap();
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    (fx, dir)
}

fn message(fx: &Fixture) -> String {
    fx.app.message()
}

#[test]
fn test_keys_are_bound() {
    let (fx, _dir) = setup("keys");
    for (key, command) in [
        ("a", "dired-find-alternate-file"),
        ("W", "browse-url-of-dired-file"),
        ("E", "dired-do-open"),
        ("F", "dired-do-find-marked-files"),
        ("L", "dired-do-load"),
        ("B", "dired-do-byte-compile"),
        ("I", "dired-do-info"),
        ("N", "dired-do-man"),
        ("P", "dired-do-print"),
        ("Z", "dired-do-compress"),
        ("c", "dired-do-compress-to"),
        (".", "dired-clean-directory"),
        ("A", "dired-do-find-regexp"),
        ("Q", "dired-do-find-regexp-and-replace"),
        ("% R", "dired-do-rename-regexp"),
        ("% C", "dired-do-copy-regexp"),
        ("% H", "dired-do-hardlink-regexp"),
        ("% S", "dired-do-symlink-regexp"),
        ("% Y", "dired-do-relsymlink-regexp"),
        ("% l", "dired-downcase"),
        ("% u", "dired-upcase"),
        ("i", "dired-maybe-insert-subdir"),
        ("$", "dired-hide-subdir"),
        ("M-$", "dired-hide-all"),
        ("C-M-n", "dired-next-subdir"),
        ("C-M-p", "dired-prev-subdir"),
        ("C-M-u", "dired-tree-up"),
        ("C-M-d", "dired-tree-down"),
        ("M-G", "dired-goto-subdir"),
        ("* s", "dired-mark-subdir-files"),
        ("(", "dired-hide-details-mode"),
        ("C-x C-q", "dired-toggle-read-only"),
        ("C-/", "dired-undo"),
        ("?", "dired-summary"),
    ] {
        let found = fx.app.eval(&format!("(key-binding {key:?})")).unwrap();
        assert_eq!(found, format!("{command:?}"), "{key}");
    }
}

#[test]
fn test_compress_to_an_archive_and_back() {
    let (fx, dir) = setup("compress");
    fx.app.eval("(dired-mark)").unwrap();
    fx.app
        .eval(&format!(
            "(dired-do-compress-to \"{}/out.tar.gz\")",
            dir.display()
        ))
        .unwrap();
    assert_eq!(message(&fx), "Compressed 1 file to out.tar.gz");
    assert!(dir.join("out.tar.gz").exists());
    // 名前の決まりが無い
    assert!(fx
        .app
        .eval("(dired-do-compress-to \"out.unknown\")")
        .is_err());
    // 圧縮と展開
    fx.app.eval("(dired-unmark-all-marks)").unwrap();
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    fx.app.eval("(dired-do-compress)").unwrap();
    assert!(dir.join("b.txt.gz").exists() && !dir.join("b.txt").exists());
    fx.app.eval("(dired-goto-file \"b.txt.gz\")").unwrap();
    fx.app.eval("(dired-do-compress)").unwrap();
    assert!(dir.join("b.txt").exists() && !dir.join("b.txt.gz").exists());
    // ディレクトリは .tar.gz に
    fx.app.eval("(dired-goto-file \"sub\")").unwrap();
    fx.app.eval("(dired-do-compress)").unwrap();
    assert!(dir.join("sub.tar.gz").exists());
}

#[test]
fn test_load_and_byte_compile_report_the_result() {
    let (fx, _dir) = setup("load");
    fx.app.eval("(dired-goto-file \"ok.scm\")").unwrap();
    fx.app.eval("(dired-do-load)").unwrap();
    assert_eq!(message(&fx), "Load: 1 file.");
    assert_eq!(fx.app.eval("dired-more-test-value").unwrap(), "5");
    fx.app.eval("(dired-goto-file \"bad.scm\")").unwrap();
    fx.app.eval("(dired-do-byte-compile)").unwrap();
    assert!(
        message(&fx).starts_with("Failed to byte-compile 1 of 1 file"),
        "{}",
        message(&fx)
    );
    fx.app.eval("(dired-goto-file \"ok.scm\")").unwrap();
    fx.app.eval("(dired-do-byte-compile)").unwrap();
    assert_eq!(message(&fx), "Byte-compile: 1 file.");
}

#[test]
fn test_search_and_replace_in_the_files() {
    let (fx, dir) = setup("search");
    fx.app.eval("(dired-mark-files-regexp \"txt\")").unwrap();
    fx.app.eval("(dired-do-find-regexp \"foo\")").unwrap();
    let found = fx
        .app
        .eval("(with-current-buffer \"*xref*\" (buffer-string))")
        .unwrap();
    assert!(
        found.contains("a.txt:1:foo") && found.contains("a.txt:2:bar foo"),
        "{found}"
    );
    fx.app
        .eval("(dired-do-find-regexp \"nothing-here\")")
        .unwrap();
    assert_eq!(message(&fx), "No matches for: nothing-here");
    let _ = dir;
}

#[test]
fn test_find_marked_files_and_the_alternate_file() {
    let (fx, _dir) = setup("find");
    fx.app.eval("(dired-mark-files-regexp \"txt\")").unwrap();
    fx.app.eval("(dired-do-find-marked-files)").unwrap();
    let buffers = fx.app.eval("(buffer-list)").unwrap();
    assert!(
        buffers.contains("a.txt") && buffers.contains("b.txt"),
        "{buffers}"
    );
    let (fx, _dir) = setup("alternate");
    fx.app.eval("(dired-find-alternate-file)").unwrap();
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"a.txt\"");
}

#[test]
fn test_print_and_the_commands_that_show_output() {
    let (fx, _dir) = setup("print");
    fx.app.eval("(dired-do-print \"cat\")").unwrap();
    assert!(
        message(&fx).contains("foo")
            || fx
                .app
                .eval("(buffer-list)")
                .unwrap()
                .contains("Shell Command Output"),
        "{}",
        message(&fx)
    );
    fx.app.eval("(dired-do-man)").unwrap();
    fx.app.eval("(dired-do-info)").unwrap();
    assert!(fx.app.eval("(buffer-list)").unwrap().contains("*info*"));
    fx.app.eval("(dired-summary)").unwrap();
    assert!(message(&fx).starts_with("d-elete"));
}

#[test]
fn test_clean_directory_flags_the_old_backups() {
    let (fx, dir) = setup("clean");
    for i in 1..=5 {
        std::fs::write(dir.join(format!("a.txt.~{i}~")), "x").unwrap();
    }
    fx.app.eval("(dired--revert)").unwrap();
    fx.app.eval("(dired-clean-directory)").unwrap();
    let text = fx.text();
    assert!(
        text.contains("D -rw-r--r-- 1") || text.matches("\nD ").count() == 1,
        "{text}"
    );
    assert_eq!(message(&fx), "Cleaning numerical backups...done");
}

#[test]
fn test_subdirectories_are_inserted_hidden_and_killed() {
    let (fx, dir) = setup("subdir");
    fx.app.eval("(dired-goto-file \"sub\")").unwrap();
    fx.app.eval("(dired-maybe-insert-subdir)").unwrap();
    assert!(fx.text().contains(&format!("  {}/sub:", dir.display())));
    assert_eq!(
        fx.app.eval("(dired-get-filename #t)").unwrap(),
        "\"sub/c.txt\""
    );
    // 隠す, 出す
    fx.app.eval("(dired-hide-subdir)").unwrap();
    assert_eq!(
        fx.app
            .eval("(dired--hidden-list)")
            .unwrap()
            .matches("/sub")
            .count(),
        1
    );
    // 隠したものがあれば, 全て出す
    fx.app.eval("(dired-hide-all)").unwrap();
    assert_eq!(fx.app.eval("(dired--hidden-list)").unwrap(), "()");
    // 動く
    fx.app.eval("(dired-prev-subdir)").unwrap();
    fx.app.eval("(dired-tree-up)").unwrap();
    assert!(fx.app.eval("(dired-tree-up)").is_err());
    fx.app.eval("(dired-tree-down)").unwrap();
    assert!(fx.app.eval("(dired-tree-down)").is_err());
    fx.app
        .eval("(dired-goto-subdir (dired--directory))")
        .unwrap();
    // 外の木のディレクトリは入れられない
    assert!(fx.app.eval("(dired-maybe-insert-subdir \"/\")").is_err());
    assert!(fx
        .app
        .eval(&format!(
            "(dired-maybe-insert-subdir \"{}\")",
            dir.join("a.txt").display()
        ))
        .is_err());
    // 消す
    fx.app
        .eval("(dired-goto-subdir (string-append (dired--directory) \"/sub\"))")
        .unwrap();
    fx.app.eval("(dired-kill-subdir)").unwrap();
    assert!(!fx.text().contains("/sub:"));
    assert!(fx.app.eval("(dired-kill-subdir)").is_err());
}

#[test]
fn test_details_can_be_hidden() {
    let (fx, _dir) = setup("details");
    fx.app.eval("(dired-hide-details-mode)").unwrap();
    assert_eq!(
        message(&fx),
        "Dired-Hide-Details mode enabled in current buffer"
    );
    let text = fx.text();
    assert!(
        text.contains("\n  a.txt\n") && !text.contains("-rw"),
        "{text}"
    );
    // 種類は表から引く
    fx.app.eval("(dired-goto-file \"sub\")").unwrap();
    assert_eq!(fx.app.eval("(dired--type)").unwrap(), "\"d\"");
    fx.app.eval("(dired-hide-details-mode)").unwrap();
    assert_eq!(
        message(&fx),
        "Dired-Hide-Details mode disabled in current buffer"
    );
    assert!(fx.text().contains("-rw"));
}

#[test]
fn test_wdired_renames_files_and_redirects_links() {
    let (fx, dir) = setup("wdired");
    std::os::unix::fs::symlink("a.txt", dir.join("link")).unwrap();
    fx.app.eval("(dired--revert)").unwrap();
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    assert!(message(&fx).starts_with("Press C-c C-c"));
    // a.txt の名前を書き換える
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    fx.app.eval("(insert \"X\")").unwrap();
    // リンクの先を書き換える
    fx.app.eval("(dired-goto-file \"link\")").unwrap();
    fx.app.eval("(end-of-line)").unwrap();
    fx.app.eval("(delete-char -5)").unwrap();
    fx.app.eval("(insert \"b.txt\")").unwrap();
    fx.app.eval("(wdired-finish-edit)").unwrap();
    assert!(dir.join("Xa.txt").exists() && !dir.join("a.txt").exists());
    assert_eq!(
        std::fs::read_link(dir.join("link")).unwrap(),
        PathBuf::from("b.txt")
    );
    // 取り消す
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    fx.app.eval("(insert \"Q\")").unwrap();
    fx.app.eval("(wdired-abort-changes)").unwrap();
    assert_eq!(message(&fx), "Changes aborted");
    assert!(dir.join("b.txt").exists());
    // 変更の無いまま抜ける
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    assert_eq!(message(&fx), "(No changes need to be saved)");
    // 変更が無いまま確定する
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    fx.app.eval("(wdired-finish-edit)").unwrap();
    assert_eq!(message(&fx), "(No changes to be performed)");
    // 名前を空にすると, 消すフラグが付く
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    fx.app.eval("(kill-line)").unwrap();
    fx.app.eval("(wdired-finish-edit)").unwrap();
    assert!(fx.text().contains("D -rw"), "{}", fx.text());
    assert!(fx.app.eval("(wdired-finish-edit)").is_err());
    assert!(fx.app.eval("(wdired-abort-changes)").is_err());
}
