//! dired の, 追加のコマンド (`lisp/dired-aux.scm`) のテスト.

mod common;

use common::Fixture;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// `a.txt` (hello) と `b.txt` (world) のあるディレクトリを dired で開く.
fn setup(name: &str) -> (Fixture, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("rseditor-dired-aux-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
    std::fs::write(dir.join("b.txt"), "world\n").unwrap();
    let fx = Fixture::new();
    fx.app
        .eval(&format!("(dired {:?})", dir.to_string_lossy()))
        .unwrap();
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    (fx, dir)
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// ミニバッファに打つ文字を 1 文字ずつ, `RET` のあとに送る.
fn feed_line(fx: &Fixture, text: &str) {
    for ch in text.chars() {
        fx.feed(&if ch == ' ' {
            "SPC".to_string()
        } else {
            ch.to_string()
        });
    }
    fx.feed("RET");
}

/// ミニバッファの初めの文字を消してから, 1 行打つ.
fn replace_line(fx: &Fixture, text: &str) {
    fx.feed("C-a C-k");
    feed_line(fx, text);
}

fn message(fx: &Fixture) -> String {
    fx.app.message()
}

#[test]
fn test_keys_are_bound() {
    let (fx, _dir) = setup("keys");
    for (key, command) in [
        ("H", "dired-do-hardlink"),
        ("S", "dired-do-symlink"),
        ("Y", "dired-do-relsymlink"),
        ("M", "dired-do-chmod"),
        ("G", "dired-do-chgrp"),
        ("O", "dired-do-chown"),
        ("T", "dired-do-touch"),
        ("!", "dired-do-shell-command"),
        ("X", "dired-do-shell-command"),
        ("&", "dired-do-async-shell-command"),
        ("=", "dired-diff"),
        ("y", "dired-show-file-type"),
        ("s", "dired-sort-toggle-or-edit"),
        ("* N", "dired-number-of-marked-files"),
        ("* c", "dired-change-marks"),
        ("% g", "dired-mark-files-containing-regexp"),
    ] {
        let found = fx.app.eval(&format!("(key-binding {key:?})")).unwrap();
        assert_eq!(found, format!("{command:?}"), "{key}");
    }
}

#[test]
fn test_links_are_made_and_marked() {
    let (mut fx, dir) = setup("links");
    feed_line(&fx, "hard");
    fx.press("H");
    assert_eq!(
        std::fs::read_to_string(dir.join("hard")).unwrap(),
        "hello\n"
    );
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    feed_line(&fx, "sym");
    fx.press("S");
    assert!(std::fs::symlink_metadata(dir.join("sym"))
        .unwrap()
        .is_symlink());
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    feed_line(&fx, "rel");
    fx.press("Y");
    // 相対パスの link
    assert_eq!(
        std::fs::read_link(dir.join("rel")).unwrap(),
        Path::new("b.txt")
    );
    // 作った行に印が付く. Emacs と同じく, symlink は Y, 相対パスの link は S
    let text = fx.text();
    assert!(text.contains("H -rw"), "{text}");
    for (mark, name) in [("Y lrw", " sym -> "), ("S lrw", " rel -> ")] {
        assert!(
            text.lines()
                .any(|line| line.contains(mark) && line.contains(name)),
            "{mark} {name}: {text}"
        );
    }
    // 失敗は, エラー (すでにある名前)
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    feed_line(&fx, "hard");
    fx.press("H");
    assert!(message(&fx).contains("ln"), "{}", message(&fx));
}

#[test]
fn test_chmod_touch_and_the_other_attributes() {
    let (fx, dir) = setup("attr");
    fx.app.eval("(dired-do-chmod \"600\")").unwrap();
    assert_eq!(mode(&dir.join("a.txt")), 0o600);
    // 印を付けたファイルが対象
    fx.app.eval("(dired-mark)").unwrap();
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    fx.app.eval("(dired-mark)").unwrap();
    fx.app.eval("(dired-do-chmod \"640\")").unwrap();
    assert_eq!(mode(&dir.join("a.txt")), 0o640);
    assert_eq!(mode(&dir.join("b.txt")), 0o640);
    // 空の入力は, エラー
    assert!(fx.app.eval("(dired-do-chmod \"\")").is_err());
    assert!(fx.app.eval("(dired-do-chmod \"zzz\")").is_err());
    // touch (数字は -t, 語は -d)
    fx.app.eval("(dired-do-touch \"200001011200\")").unwrap();
    let modified = std::fs::metadata(dir.join("a.txt"))
        .unwrap()
        .modified()
        .unwrap();
    let seconds = modified
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!((946_000_000..947_000_000).contains(&seconds), "{seconds}");
    fx.app
        .eval("(dired-do-touch \"2001-01-02 00:00\")")
        .unwrap();
    assert!(fx.app.eval("(dired-do-touch \"\")").is_err());
    assert!(fx.app.eval("(dired-do-touch \"not a date\")").is_err());
    // グループと所有者は, 今のものに変えれば通る
    fx.app.eval("(dired-do-chgrp (car (cdr (split-string (cadr (call-shell-command \"id -gn\" #f #f)) \"\\n\"))))").ok();
    let user = std::env::var("USER").unwrap_or_default();
    fx.app.eval(&format!("(dired-do-chown {user:?})")).unwrap();
    assert!(fx
        .app
        .eval("(dired-do-chown \"no-such-user-xyz\")")
        .is_err());
    // 入力で聞く
    feed_line(&fx, "644");
    fx.app.eval("(dired-do-chmod)").unwrap();
    assert_eq!(mode(&dir.join("a.txt")), 0o644);
}

#[test]
fn test_shell_commands_substitute_the_names() {
    let (fx, _dir) = setup("shell");
    fx.app.eval("(dired-mark)").unwrap();
    fx.app.eval("(dired-goto-file \"b.txt\")").unwrap();
    fx.app.eval("(dired-mark)").unwrap();
    // `*` は, 全部のファイルで 1 回
    fx.app
        .eval("(dired-do-shell-command \"cat * | wc -l\")")
        .unwrap();
    assert_eq!(message(&fx), "2");
    // `?` は, ファイルごと
    fx.app
        .eval("(dired-do-shell-command \"echo ? ?\")")
        .unwrap();
    fx.app.eval("(dired-do-shell-command \"echo x\")").unwrap();
    // 何も出さない
    fx.app.eval("(dired-do-shell-command \"true\")").unwrap();
    assert_eq!(message(&fx), "(Shell command succeeded with no output)");
    // 出力が長ければ, バッファに出す
    fx.app
        .eval("(dired-do-async-shell-command \"printf 'a\\nb\\nc\\n'\")")
        .unwrap();
    let output = fx
        .app
        .eval("(with-current-buffer \"*Shell Command Output*\" (buffer-string))")
        .unwrap();
    assert_eq!(output, "\"a\\nb\\nc\\na\\nb\\nc\\n\"");
    // 入力で聞く
    feed_line(&fx, "echo hi");
    fx.app.eval("(dired-do-shell-command)").unwrap();
    feed_line(&fx, "echo ho");
    fx.app.eval("(dired-do-async-shell-command)").unwrap();
    let substituted = fx
        .app
        .eval("(dired-aux--substitute \"tar cf x.tar *\" '(\"a b\" \"c\"))")
        .unwrap();
    assert_eq!(substituted, "(\"tar cf x.tar 'a b' 'c'\")");
    let each = fx
        .app
        .eval("(dired-aux--substitute \"cp ? /d\" '(\"a\" \"b\"))")
        .unwrap();
    assert_eq!(each, "(\"cp 'a' /d\" \"cp 'b' /d\")");
}

#[test]
fn test_diff_and_the_file_type() {
    let (fx, _dir) = setup("diff");
    fx.app.eval("(dired-diff \"b.txt\")").unwrap();
    let diff = fx
        .app
        .eval("(with-current-buffer \"*Diff*\" (buffer-string))")
        .unwrap();
    assert!(diff.contains("-world") && diff.contains("+hello"), "{diff}");
    // 同じなら, 知らせるだけ
    fx.app.eval("(dired-diff \"a.txt\")").unwrap();
    assert_eq!(message(&fx), "No differences found");
    // スイッチを聞く
    feed_line(&fx, "b.txt");
    fx.app.eval("(dired-diff)").unwrap();
    fx.app.eval("(dired-diff \"b.txt\" \"-c\")").unwrap();
    fx.app.eval("(dired-show-file-type)").unwrap();
    assert_eq!(message(&fx), "a.txt: ASCII text");
    fx.app.eval("(dired-show-file-type #t)").unwrap();
    // ファイルの無い行は, エラー
    fx.app.eval("(goto-char (point-min))").unwrap();
    assert!(fx.app.eval("(dired-show-file-type)").is_err());
    assert!(fx.app.eval("(dired-diff \"b.txt\")").is_err());
}

#[test]
fn test_sort_toggles_between_name_and_date() {
    let (fx, dir) = setup("sort");
    std::fs::write(dir.join("c.txt"), "c\n").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(1000);
    std::fs::File::open(dir.join("a.txt"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    fx.app.eval("(revert-buffer #t #t)").unwrap();
    let order = |fx: &Fixture| {
        let text = fx.text();
        ["a.txt", "b.txt", "c.txt"].map(|n| text.find(n).unwrap())
    };
    let by_name = order(&fx);
    assert!(by_name[0] < by_name[1] && by_name[1] < by_name[2]);
    fx.app.eval("(dired-sort-toggle-or-edit)").unwrap();
    assert_eq!(fx.app.eval("(dired-aux--switches)").unwrap(), "\"-alt\"");
    // 新しい順 (a.txt が最後)
    let by_date = order(&fx);
    assert!(by_date[0] > by_date[1] && by_date[0] > by_date[2]);
    fx.app.eval("(dired-sort-toggle-or-edit)").unwrap();
    assert_eq!(fx.app.eval("(dired-aux--switches)").unwrap(), "\"-al\"");
    // 前置引数で, スイッチを書き換える
    replace_line(&fx, "-alr");
    fx.app.eval("(dired-sort-toggle-or-edit #t)").unwrap();
    assert_eq!(fx.app.eval("(dired-aux--switches)").unwrap(), "\"-alr\"");
    fx.app.eval("(dired-sort-toggle-or-edit #t)").ok();
    // -l の無いスイッチは, エラー
    replace_line(&fx, "-a");
    assert!(fx.app.eval("(dired-sort-toggle-or-edit #t)").is_err());
    // dired でないバッファは, エラー
    fx.app.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    assert!(fx.app.eval("(dired-sort-toggle-or-edit)").is_err());
}

#[test]
fn test_marks_count_change_and_contents() {
    let (fx, dir) = setup("marks");
    std::fs::create_dir(dir.join("sub")).unwrap();
    fx.app.eval("(revert-buffer #t #t)").unwrap();
    fx.app.eval("(dired-number-of-marked-files)").unwrap();
    assert_eq!(message(&fx), "No marked files");
    // 中身が合うファイルに印を付ける (ディレクトリと, `.` と `..` は付けない)
    fx.app
        .eval("(dired-mark-files-containing-regexp \"wor\")")
        .unwrap();
    assert_eq!(message(&fx), "1 matching file marked");
    fx.app.eval("(dired-number-of-marked-files)").unwrap();
    assert_eq!(message(&fx), "1 marked file (6 total size)");
    fx.app.eval("(dired-goto-file \"a.txt\")").unwrap();
    fx.app.eval("(dired-mark)").unwrap();
    std::fs::write(dir.join("a.txt"), vec![b'x'; 2000]).unwrap();
    fx.app.eval("(dired-number-of-marked-files)").unwrap();
    assert_eq!(message(&fx), "2 marked files (2k total size)");
    // 印を変える (D にして, 戻す)
    fx.app.eval("(dired-change-marks \"*\" \"D\")").unwrap();
    assert!(fx.text().contains("D -rw"));
    fx.feed("D *");
    fx.app.eval("(dired-change-marks)").unwrap();
    assert!(!fx.text().contains("D -rw"));
    assert!(fx.app.eval("(dired-change-marks \"*\" \"ab\")").is_err());
    // 外す
    fx.app
        .eval("(dired-mark-files-containing-regexp \"wor\" \" \")")
        .unwrap();
    feed_line(&fx, "zzz");
    fx.app.eval("(dired-mark-files-containing-regexp)").unwrap();
    assert_eq!(message(&fx), "0 matching files marked");
    // 空白の印は, ファイルの行だけ
    fx.app.eval("(dired-change-marks \" \" \"X\")").unwrap();
    let text = fx.text();
    assert!(text.contains("X -rw") && !text.starts_with('X'), "{text}");
    // 大きさの表記
    for (size, text) in [
        (100, "100"),
        (1024, "1k"),
        (1536, "1.5k"),
        (3_145_728, "3M"),
        (5_497_558_138_880_u64, "5T"),
        (5_629_499_534_213_120_u64, "5120T"),
    ] {
        assert_eq!(
            fx.app
                .eval(&format!("(dired-aux--size-string {size})"))
                .unwrap(),
            format!("{text:?}")
        );
    }
}
