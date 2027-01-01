//! 印, ポイントと変更の位置の履歴, 行の目印, 選ぶメニュー, ファイルのキャッシュ, 絵文字 (`lisp/user-commands.scm`,
//! `lisp/filecache.scm`, `lisp/emoji.scm`) と, ibuffer の列と印刷の試験.

mod common;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

/// `*scratch*` の本文を `text` にして, カーソルを `point` に置いた画面.
fn with_text(text: &str, point: usize) -> Fixture {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(
        &fx,
        &format!("(erase-buffer) (insert {text:?}) (goto-char {point})"),
    );
    fx
}

const REGION: &str = "(buffer-substring (region-beginning) (region-end))";

#[test]
fn test_marking_things() {
    let fx = with_text("(a-b \"c d\" ef)", 3);
    eval(&fx, "(mark-symbol)");
    assert_eq!(eval(&fx, REGION), "\"a-b\"");
    eval(&fx, "(goto-char 4) (mark-word*)");
    assert_eq!(eval(&fx, REGION), "\"b\"");
    eval(&fx, "(goto-char 8) (mark-string)");
    assert_eq!(eval(&fx, REGION), "\"\\\"c d\\\"\"");
    assert!(fx.app.eval("(goto-char 2) (mark-string)").is_err());
    assert!(fx
        .app
        .eval("(goto-char (point-max)) (mark-symbol)")
        .is_err());
}

#[test]
fn test_mark_ring_and_comments() {
    let fx = with_text("one\ntwo\n", 1);
    eval(&fx, "(push-mark 2) (push-mark 3) (push-mark 4)");
    eval(&fx, "(goto-char 2) (delete-mark-ring)");
    assert_eq!(fx.app.message(), "Deleted marks: 1");
    eval(&fx, "(clear-mark-ring)");
    eval(&fx, "(goto-char 3) (delete-mark-ring)");
    assert_eq!(fx.app.message(), "Deleted marks: 0");
    // コメントの書き方は, モードで決まる
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.scm");
    std::fs::write(&file, "one\ntwo\n").unwrap();
    eval(&fx, &format!("(find-file {file:?})"));
    eval(
        &fx,
        "(set-mark 1) (goto-char (point-max)) (comment-or-uncomment-region)",
    );
    assert!(fx.text().starts_with(';'), "{}", fx.text());
    eval(&fx, "(comment-or-uncomment-region)");
    assert_eq!(fx.text(), "one\ntwo\n");
    // マークを使わない状態では使えない設定なら, 書き換えない
    eval(&fx, "(set! mark-even-if-inactive #f)");
    eval(&fx, "(deactivate-mark)");
    let error = fx.app.eval("(comment-or-uncomment-region)").unwrap_err();
    assert!(error.contains("The mark is not active now"), "{error}");
    assert_eq!(fx.text(), "one\ntwo\n");
}

#[test]
fn test_parentheses_windows_and_files() {
    let mut fx = with_text("(a) b", 1);
    fx.press("C-x %");
    assert_eq!(fx.point(), 3);
    fx.press("C-x %");
    assert_eq!(fx.point(), 0);
    eval(&fx, "(goto-char 6)");
    fx.press("C-x %");
    assert_eq!(fx.text(), "(a) b%");
    fx.press("C-RET");
    eval(&fx, "(other-window-or-split) (other-window-or-split)");
    assert_eq!(eval(&fx, "(length (window-list))"), "2");

    let dir = tempfile::tempdir().unwrap();
    let junk = dir.path().join("sub/junk.txt");
    eval(&fx, &format!("(open-junk-file {junk:?})"));
    assert!(junk.parent().unwrap().is_dir());
    eval(&fx, "(insert-date) (insert \" \") (insert-date-time)");
    assert_eq!(fx.text().len(), 30, "{}", fx.text());
}

#[test]
fn test_point_undo_and_redo() {
    let mut fx = with_text("abcdefgh", 1);
    fx.press("C-f C-f C-f");
    fx.press("<f7> <f7>");
    assert_eq!(fx.point(), 1);
    fx.press("S-<f7>");
    assert_eq!(fx.point(), 2);
    fx.press("S-<f7>");
    assert!(fx.app.eval("(point-redo)").is_err());
    let empty = Fixture::new();
    assert!(empty.app.eval("(point-undo)").is_err());
}

#[test]
fn test_goto_last_change() {
    let fx = with_text("0123456789", 1);
    assert!(fx
        .app
        .eval("(switch-to-buffer \"none\") (goto-last-change)")
        .is_err());
    eval(&fx, "(switch-to-buffer \"*scratch*\")");
    eval(&fx, "(undo-boundary) (goto-char 3) (insert \"ab\")");
    eval(&fx, "(undo-boundary) (goto-char 1) (delete-char 1)");
    eval(&fx, "(goto-char (point-max)) (goto-last-change)");
    assert_eq!(eval(&fx, "(point)"), "1");
    eval(
        &fx,
        "(set! last-command 'goto-last-change) (goto-last-change)",
    );
    // 前の削除の分, 1 つ前にずれる
    assert_eq!(eval(&fx, "(point)"), "4");
}

#[test]
fn test_line_marks() {
    let mut fx = with_text("a\nb\nc\n", 3);
    assert!(fx.app.eval("(bm-next)").is_err());
    eval(&fx, "(bm-toggle)");
    assert_eq!(fx.app.message(), "Bookmark added");
    eval(
        &fx,
        "(goto-char 5) (bm-toggle) (goto-char 1) (insert \"x\\n\")",
    );
    eval(&fx, "(goto-char 1) (bm-next)");
    assert_eq!(eval(&fx, "(point)"), "5");
    eval(&fx, "(bm-next) (bm-next)");
    assert_eq!(eval(&fx, "(point)"), "5");
    eval(&fx, "(bm-previous)");
    assert_eq!(eval(&fx, "(point)"), "7");
    eval(&fx, "(bm-previous)");
    assert_eq!(eval(&fx, "(point)"), "5");
    fx.press("C-l");
    eval(&fx, "(bm-toggle)");
    assert_eq!(fx.app.message(), "Bookmark removed");
    assert_eq!(eval(&fx, "(length (line-marks))"), "1");
}

#[test]
fn test_choice_menus() {
    let mut fx = with_text("", 1);
    let dir = tempfile::tempdir().unwrap();
    eval(
        &fx,
        &format!(
            "(set! bookmark-default-file {:?})",
            dir.path().join("bookmarks")
        ),
    );
    fx.feed("t");
    fx.press("M-x");
    fx.feed("t");
    eval(&fx, "(calendar-datetime-choice)");
    assert_eq!(fx.text().len(), 10, "{}", fx.text());
    fx.feed("z");
    eval(&fx, "(vc-choice)");
    assert_eq!(fx.app.message(), "z is not a choice");
    fx.feed("s");
    eval(&fx, "(bookmark-choice)");
    assert_eq!(fx.app.message(), "Bookmarks saved");
    fx.feed("f");
    eval(&fx, "(bookmark-choice)");
    assert_eq!(fx.app.message(), "Bookmarks loaded");
    fx.feed("d");
    eval(&fx, "(file-cache-choice)");
    assert_eq!(fx.app.message(), "Filecache cleared");
    eval(&fx, "(occur-by-moccur \".\")");
}

#[test]
fn test_org_menu() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let lisp = concat!(env!("CARGO_MANIFEST_DIR"), "/../lisp");
    eval(&fx, &format!("(set! load-path (list {lisp:?}))"));
    eval(&fx, "(require 'org)");
    eval(&fx, &format!("(set! org-directory {:?})", dir.path()));
    eval(&fx, "(org-find-file-feed)");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"feeds.org\"");
    fx.feed("k");
    eval(&fx, "(org-choice)");
    assert_eq!(fx.app.message(), "Killed 1 buffers");
    eval(&fx, "(org-capture-code-reading)");
    eval(&fx, "(org-capture-kill)");
    eval(&fx, "(org-dired)");
    assert!(
        fx.text().contains(dir.path().to_str().unwrap()),
        "{}",
        fx.text()
    );
}

#[test]
fn test_file_cache() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a")).unwrap();
    std::fs::create_dir_all(dir.path().join("b")).unwrap();
    std::fs::write(dir.path().join("a/one.txt"), "a\n").unwrap();
    std::fs::write(dir.path().join("b/one.txt"), "b\n").unwrap();
    let list = dir.path().join("dirs");
    std::fs::write(&list, format!("{}\n\n", dir.path().join("a").display())).unwrap();
    eval(
        &fx,
        &format!("(set! file-cache-save-file {:?})", dir.path().join("cache")),
    );
    eval(&fx, &format!("(file-cache-add-dir-from-file {list:?})"));
    eval(&fx, "(file-cache-find-file \"one.txt\")");
    assert_eq!(eval(&fx, "(buffer-string)"), "\"a\\n\"");
    eval(
        &fx,
        &format!("(file-cache-add-directory-recursively {:?})", dir.path()),
    );
    eval(&fx, "(file-cache-save-to-file)");
    eval(&fx, "(file-cache-clear-cache)");
    assert!(fx.app.eval("(file-cache-find-file \"one.txt\")").is_err());
    // 空のキャッシュも, 書いて読める
    let cache = dir.path().join("cache");
    let saved = std::fs::read_to_string(&cache).unwrap();
    eval(
        &fx,
        "(file-cache-save-to-file) (file-cache-recovery-from-file)",
    );
    assert_eq!(eval(&fx, "(length file-cache-alist)"), "0");
    std::fs::write(&cache, saved).unwrap();
    eval(&fx, "(file-cache-recovery-from-file)");
    assert_eq!(
        eval(&fx, "(length (cdr (assoc \"one.txt\" file-cache-alist)))"),
        "2"
    );
}

#[test]
fn test_emoji() {
    let fx = with_text("", 1);
    assert!(fx.app.eval("(emoji-recent)").is_err());
    eval(&fx, "(emoji--insert (list \"snowman\" \"\u{2603}\"))");
    assert_eq!(fx.text(), "\u{2603}");
    assert_eq!(
        eval(&fx, "(if (assoc \"grinning face\" (emoji-names)) 'yes 'no)"),
        "yes"
    );
}

#[test]
fn test_ibuffer_formats_and_printing() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("printed");
    eval(&fx, "(switch-to-buffer \"p\") (insert \"page\") (ibuffer)");
    eval(&fx, "(ibuffer-switch-format)");
    assert!(fx.text().contains("Filename\n"), "{}", fx.text());
    eval(&fx, "(ibuffer-switch-format)");
    assert!(fx.text().contains("Filename/Process"), "{}", fx.text());
    eval(
        &fx,
        "(set! ibuffer-formats '((mark \" \" (name 1 3 :left) \"|\" (size 6 -1 :right)))) (ibuffer-redisplay)",
    );
    assert!(fx.text().contains("p|     4"), "{}", fx.text());
    eval(
        &fx,
        &format!("(set! ibuffer-print-command \"cat > {}\")", out.display()),
    );
    eval(&fx, "(ibuffer-jump-to-buffer \"p\") (ibuffer-do-print)");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "page");
    eval(&fx, "(set! ibuffer-print-command \"false\")");
    assert!(fx.app.eval("(ibuffer-do-print)").is_err());
}
