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
    assert!(found.contains("a.txt\\n1:foo\\n2:bar foo\\n"), "{found}");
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
    fx.app
        .eval("(dired-goto-subdir (string-append (dired--directory) \"/sub\"))")
        .unwrap();
    fx.app.eval("(dired-prev-subdir)").unwrap();
    fx.app.eval("(dired-next-subdir 1)").unwrap();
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

#[test]
fn test_isearch_goes_through_the_marked_files() {
    let (mut fx, _dir) = setup("multi");
    // a.txt は "foo" が 2 つ, b.txt には無い. ok.scm にも無い
    std::fs::write(_dir.join("ok.scm"), "x foo\n").unwrap();
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    fx.app.eval("(dired-mark)").unwrap();
    fx.app.eval("(dired-goto-file \"ok.scm\")").unwrap();
    fx.app.eval("(dired-mark)").unwrap();
    fx.feed("f o o C-s C-s C-s");
    fx.press("M-s a C-s");
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"ok.scm\"");
    assert_eq!(fx.app.eval("(point)").unwrap(), "6");
    // 最後のファイルの次は, 最初のファイルへ戻る
    let (mut fx, dir) = setup("multi2");
    std::fs::write(dir.join("ok.scm"), "x foo\n").unwrap();
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    fx.app.eval("(dired-mark)").unwrap();
    fx.app.eval("(dired-goto-file \"ok.scm\")").unwrap();
    fx.app.eval("(dired-mark)").unwrap();
    // 失敗した後の C-s で, 最初のファイルへ戻る
    fx.feed("f o o C-s C-s C-s C-s C-s C-s RET");
    fx.press("M-s a C-s");
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"a.txt\"");
    // 印が無ければ, 今の行のファイルを使う. ディレクトリだけならエラー
    let (fx, _dir) = setup("multi3");
    fx.app.eval("(dired-goto-file \"sub\")").unwrap();
    assert!(fx.app.eval("(dired-do-isearch)").is_err());
}

#[test]
fn test_isearch_in_file_names_skips_the_details() {
    let (mut fx, _dir) = setup("names");
    // "rw" は権限にだけ有る
    fx.feed("r w RET");
    fx.press("M-s f C-s");
    assert_eq!(fx.app.eval("(dired-get-filename #t)").unwrap(), "\"a.txt\"");
    fx.feed("b RET");
    fx.press("M-s f C-s");
    assert_eq!(fx.app.eval("(dired-get-filename #t)").unwrap(), "\"b.txt\"");
    fx.feed("s c m RET");
    fx.press("M-s f C-M-s");
    assert_eq!(
        fx.app.eval("(dired-get-filename #t)").unwrap(),
        "\"bad.scm\""
    );
}

#[test]
fn test_wdired_changes_the_permissions_when_allowed() {
    use std::os::unix::fs::PermissionsExt;
    let (mut fx, dir) = setup("perms");
    std::fs::set_permissions(dir.join("a.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::set_permissions(dir.join("b.txt"), std::fs::Permissions::from_mode(0o640)).unwrap();
    // 作った時の権限は umask で変わるので, 一覧を読み直す
    fx.app.eval("(revert-buffer)").unwrap();
    fx.app
        .eval("(set! wdired-allow-to-change-permissions #t)")
        .unwrap();
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    // "x" 替わりに上書きする: -rw- を -rwx に
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    fx.app.eval("(beginning-of-line)").unwrap();
    fx.app.eval("(forward-char 5)").unwrap();
    fx.press("x");
    // 権限の外の文字は, 普通に入る
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    fx.press("q");
    // 正しくない権限の文字列は, 無視する
    fx.app.eval("(dired-goto-file \"ok.scm\")").unwrap();
    fx.app.eval("(beginning-of-line)").unwrap();
    fx.app.eval("(forward-char 5)").unwrap();
    fx.press("z");
    fx.app.eval("(wdired-finish-edit)").unwrap();
    assert_eq!(
        std::fs::metadata(dir.join("a.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o744
    );
    assert!(dir.join("qb.txt").exists());
    // 特別なビット
    fx.app.eval("(dired-toggle-read-only)").unwrap();
    assert_eq!(
        fx.app.eval("(wdired--mode-bits \"-rwsr-sr-t\")").unwrap(),
        (0o7755).to_string()
    );
    assert_eq!(
        fx.app.eval("(wdired--mode-bits \"-rwSr-Sr-T\")").unwrap(),
        (0o7644).to_string()
    );
    assert_eq!(
        fx.app.eval("(wdired--mode-bits \"-rwz------\")").unwrap(),
        "#f"
    );
    assert_eq!(fx.app.eval("(wdired--mode-bits #f)").unwrap(), "#f");
}

#[test]
fn test_subdirectory_can_be_listed_with_other_switches() {
    let (mut fx, dir) = setup("switches");
    std::fs::write(dir.join("sub/.hid"), "x").unwrap();
    let sub = format!("{}/sub", dir.display());
    fx.app
        .eval(&format!("(dired-maybe-insert-subdir {sub:?} \"-l\")"))
        .unwrap();
    assert!(!fx.text().contains(".hid"));
    // もう有る一覧は, 別のスイッチで作り直す
    fx.app
        .eval(&format!("(dired-maybe-insert-subdir {sub:?} \"-al\")"))
        .unwrap();
    assert_eq!(fx.text().matches(".hid").count(), 1);
    assert_eq!(fx.text().matches("sub:").count(), 1);
    // 読み直しても, そのスイッチを使う
    fx.app.eval("(dired--revert)").unwrap();
    assert!(fx.text().contains(".hid"));
    assert!(fx
        .app
        .eval(&format!("(dired-maybe-insert-subdir {sub:?} \"-a\")"))
        .is_err());
    // 前置引数があれば, スイッチを聞く
    fx.app
        .eval(&format!("(dired-kill-subdir {sub:?})"))
        .unwrap();
    fx.app.eval("(dired-goto-file \"sub\")").unwrap();
    fx.feed("DEL DEL DEL - l RET");
    fx.press("C-u i");
    assert!(!fx.text().contains(".hid"), "{}", fx.text());
    assert_eq!(
        fx.app.eval("(dired-get-filename #t)").unwrap(),
        "\"sub/c.txt\""
    );
}

#[test]
fn test_gnupg_commands_encrypt_sign_and_verify() {
    let (mut fx, dir) = setup("gpg");
    let home = dir.join("gnupg");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::set_permissions(&home, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let gpg = |args: &str| {
        std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "gpg --homedir {} --batch --pinentry-mode loopback {args}",
                home.display()
            ))
            .output()
            .unwrap()
    };
    let made =
        gpg("--passphrase '' --quick-gen-key rseditor-test@example.com default default never");
    if !made.status.success() {
        eprintln!("gpg cannot make a key: skipped");
        return;
    }
    fx.app
        .eval(&format!(
            "(set! epa-gpg-program \"gpg --homedir {}\")",
            home.display()
        ))
        .unwrap();
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    let typed: Vec<String> = "rseditor-test@example.com"
        .chars()
        .map(String::from)
        .collect();
    fx.feed(&format!("{} RET", typed.join(" ")));
    fx.press(": e");
    assert!(dir.join("a.txt.gpg").exists());
    assert_eq!(message(&fx), "Encrypted 1 file");
    // 復号 (a.txt の名前は, もうあるので上書きする)
    std::fs::remove_file(dir.join("a.txt")).unwrap();
    fx.app.eval("(dired--revert)").unwrap();
    fx.app.eval("(dired-goto-file \"a.txt.gpg\")").unwrap();
    fx.press(": d");
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "foo\nbar foo\n"
    );
    // 署名と確認
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    fx.press(": s");
    assert!(dir.join("a.txt.sig").exists());
    fx.app.eval("(dired--revert)").unwrap();
    fx.app.eval("(dired-goto-file \"a.txt.sig\")").unwrap();
    fx.press(": v");
    assert_eq!(message(&fx), "Verified");
    // 失敗
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    assert!(fx.app.eval("(epa-dired-do-decrypt)").is_err());
    assert!(fx.app.eval("(epa-dired-do-verify)").is_err());
    // 合言葉の暗号化 (gpg は, 合言葉を聞けないので失敗する)
    fx.app.eval("(set! epa-gpg-program \"false\")").unwrap();
    assert!(fx.app.eval("(epa-dired-do-encrypt \"\")").is_err());
    assert_eq!(
        fx.app
            .eval("(dired-aux--decrypted-name \"x.asc\")")
            .unwrap(),
        "\"x\""
    );
    assert_eq!(
        fx.app.eval("(dired-aux--decrypted-name \"x\")").unwrap(),
        "\"x.decrypted\""
    );
    // 動かした gpg-agent を止める
    let _ = std::process::Command::new("gpgconf")
        .args(["--homedir", &home.to_string_lossy(), "--kill", "all"])
        .output();
}

#[test]
fn test_view_mode_reads_a_file_and_goes_back() {
    let (mut fx, dir) = setup("view");
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    fx.press("v");
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"a.txt\"");
    assert_eq!(fx.app.eval("(buffer-read-only)").unwrap(), "#t");
    // 検索: 無ければ, 点を動かさずに知らせる
    fx.feed("b a r RET");
    fx.press("/");
    assert_eq!(fx.app.eval("(point)").unwrap(), "5");
    fx.press("n");
    assert!(message(&fx).contains("find occurrence"), "{}", message(&fx));
    assert_eq!(fx.app.eval("(point)").unwrap(), "5");
    fx.feed("f o o RET");
    fx.press("\\");
    assert_eq!(fx.app.eval("(point)").unwrap(), "1");
    fx.press("p");
    assert!(message(&fx).contains("find occurrence"));
    fx.press(">");
    fx.press("<");
    assert_eq!(fx.app.eval("(point)").unwrap(), "1");
    // 抜ける: 見るために開いたバッファは消す
    fx.press("q");
    assert!(fx.app.eval("(get-buffer \"a.txt\")").unwrap() == "#f");
    assert!(fx
        .app
        .eval("(dired--directory)")
        .unwrap()
        .contains("rseditor-dired-more-view"));
    // 前の検索が無ければ, エラー
    fx.app.eval("(set! view--regexp #f)").unwrap();
    assert!(fx.app.eval("(view-search-last-regexp-forward)").is_err());
    assert!(fx.app.eval("(view-search-last-regexp-backward)").is_err());
    // e: バッファを残して, view-mode だけ抜ける
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    fx.press("v e");
    assert_eq!(fx.app.eval("(buffer-read-only)").unwrap(), "#f");
    assert_eq!(fx.app.eval("(buffer-name)").unwrap(), "\"b.txt\"");
    fx.app.eval("(view-mode #t)").unwrap();
    assert_eq!(fx.app.eval("(buffer-read-only)").unwrap(), "#t");
    fx.app.eval("(view-mode)").unwrap();
    assert_eq!(fx.app.eval("(buffer-read-only)").unwrap(), "#f");
    // 見ていないバッファでの q は quit-window
    fx.app.eval("(view-quit)").unwrap();
    // view-buffer
    fx.app.eval("(view-buffer \"b.txt\")").unwrap();
    assert_eq!(fx.app.eval("(buffer-read-only)").unwrap(), "#t");
    fx.app.eval("(view-exit)").unwrap();
    fx.app.eval("(view-exit)").unwrap();
    let _ = dir;
}

#[test]
fn test_dired_other_frame_is_dired_other_window() {
    let (fx, dir) = setup("frame");
    fx.app
        .eval(&format!(
            "(dired-other-frame {:?})",
            dir.join("sub").to_string_lossy()
        ))
        .unwrap();
    assert!(fx
        .app
        .eval("(dired--directory)")
        .unwrap()
        .ends_with("sub\""));
    assert_eq!(
        fx.app.eval("(key-binding \"C-x 5 d\")").unwrap(),
        "\"dired-other-frame\""
    );
}

#[test]
fn test_h_describes_the_mode() {
    let (fx, _dir) = setup("describe");
    assert_eq!(
        fx.app.eval("(key-binding \"h\")").unwrap(),
        "\"describe-mode\""
    );
}

#[test]
fn test_regexp_commands_ask_again_and_overwrite() {
    let (fx, dir) = setup("regexp-answer");
    // `!` は, その 1 回のコマンドだけ
    fx.feed("!");
    fx.app
        .eval("(dired-do-copy-regexp \"txt\" \"bak\")")
        .unwrap();
    fx.feed("n");
    fx.app
        .eval("(dired-goto-file \"a.txt\") (dired-do-copy-regexp \"txt\" \"new\")")
        .unwrap();
    assert!(!dir.join("a.new").exists());
    // 「上書きする」と答えたら, 上書きする
    fx.feed("y");
    fx.feed("y");
    fx.app
        .eval("(dired-goto-file \"a.txt\") (dired-do-rename-regexp \"a.txt\" \"b.txt\")")
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("b.txt")).unwrap(),
        "foo\nbar foo\n"
    );
}

#[test]
fn test_names_with_an_apostrophe_and_binary_files() {
    let (fx, dir) = setup("apostrophe");
    std::fs::write(dir.join("it's"), "foo\n").unwrap();
    std::fs::write(dir.join("0bin"), [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(
        fx.app
            .eval("(car (dired-aux--substitute \"cat *\" (list \"it's\")))")
            .unwrap(),
        "\"cat 'it'\\\\''s'\""
    );
    fx.app.eval("(revert-buffer)").unwrap();
    fx.app
        .eval("(dired-mark-files-containing-regexp \"foo\")")
        .unwrap();
    assert_eq!(
        fx.app.eval("(length (dired--marked-or-current))").unwrap(),
        "2"
    );
}

#[test]
fn test_gpg_asks_before_overwriting() {
    let (fx, dir) = setup("gpg-overwrite");
    std::fs::write(dir.join("a.txt.sig"), "keep").unwrap();
    fx.feed("n");
    fx.app.eval("(epa-dired-do-sign)").unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt.sig")).unwrap(),
        "keep"
    );
    assert_eq!(message(&fx), "Signed 0 files");
}

#[test]
fn test_wdired_keeps_the_link_when_ln_fails() {
    let (fx, dir) = setup("wdired-link");
    std::os::unix::fs::symlink("a.txt", dir.join("link")).unwrap();
    // 長すぎる行き先は, `ln` が失敗する
    fx.app
        .eval("(revert-buffer) (wdired-change-to-wdired-mode)")
        .unwrap();
    fx.app
        .eval(&format!(
            "(goto-char (point-min)) (search-forward \" -> a.txt\") (delete-region (- (point) 5) (point)) (insert \"{}\") (wdired-finish-edit)",
            "x".repeat(5000)
        ))
        .unwrap();
    assert_eq!(
        std::fs::read_link(dir.join("link")).unwrap(),
        std::path::Path::new("a.txt")
    );
    assert_eq!(message(&fx), "1 actions failed");
}
