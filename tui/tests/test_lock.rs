//! ほかのプロセスが錠を持つファイルを書き換えるときの問い (`ask-user-about-lock`) のテスト.

mod common;

use common::Fixture;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

const OTHER: &str = "other@elsewhere.1234:1";

/// ほかのプロセスの錠がある `a.txt` を開く.
fn setup() -> (Fixture, tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, "old\n").unwrap();
    let lock = dir.path().join(".#a.txt");
    symlink(OTHER, &lock).unwrap();
    let fx = Fixture::sized(30, 200, &[]).unwrap();
    fx.app
        .eval(&format!("(find-file {:?})", file.to_string_lossy()))
        .unwrap();
    (fx, dir, lock)
}

fn holder(lock: &PathBuf) -> String {
    fs::read_link(lock)
        .map(|link| link.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn text(fx: &Fixture) -> String {
    fx.app.eval("(buffer-string)").unwrap()
}

#[test]
fn test_steal_the_lock() {
    let (fx, _dir, lock) = setup();
    fx.feed("x s");
    fx.app.eval("(insert \"1\")").unwrap();
    assert_eq!(text(&fx), "\"1old\\n\"");
    assert_ne!(holder(&lock), OTHER);
    assert_eq!(
        fx.app.eval("(file-locked-p (buffer-file-name))").unwrap(),
        "#t"
    );
    // 保存すると, 錠は消える
    fx.app.eval("(save-buffer)").unwrap();
    assert_eq!(holder(&lock), "");
}

#[test]
fn test_proceed_and_quit() {
    let (fx, _dir, lock) = setup();
    fx.feed("q");
    assert!(fx.app.eval("(insert \"1\")").is_err());
    assert_eq!(text(&fx), "\"old\\n\"");
    fx.feed("p");
    fx.app.eval("(insert \"2\")").unwrap();
    // 続けて書き換えるときは, 聞かない
    fx.app.eval("(insert \"3\")").unwrap();
    assert_eq!(text(&fx), "\"23old\\n\"");
    assert_eq!(holder(&lock), OTHER);
    assert!(fx
        .app
        .eval("(file-locked-p (buffer-file-name))")
        .unwrap()
        .contains("other@elsewhere"));
    assert!(fx.app.eval("(file-locked-p)").is_err());
}

#[test]
fn test_lock_is_released_when_the_buffer_is_killed() {
    let (fx, _dir, lock) = setup();
    fs::remove_file(&lock).unwrap();
    fx.app.eval("(insert \"1\")").unwrap();
    assert_ne!(holder(&lock), "");
    fx.app.eval("(kill-buffer \"a.txt\")").unwrap_or_default();
    fx.app
        .eval("(when (get-buffer \"a.txt\") (with-current-buffer \"a.txt\" (set-buffer-modified-p #f)))")
        .unwrap();
    assert_eq!(holder(&lock), "");
}

#[test]
fn test_create_lockfiles_off() {
    let (fx, _dir, lock) = setup();
    fx.app
        .eval("(begin (set! create-lockfiles #f) (insert \"1\"))")
        .unwrap();
    assert_eq!(holder(&lock), OTHER);
}

#[test]
fn test_help_asks_again() {
    let (fx, _dir, lock) = setup();
    fx.feed("? s");
    fx.app.eval("(insert \"1\")").unwrap();
    assert_ne!(holder(&lock), OTHER);
    assert!(fx
        .frames
        .lock()
        .unwrap()
        .iter()
        .any(|frame| frame.lines().iter().any(|l| l.contains("steal the lock"))));
}

#[test]
fn test_batch_mode_fails_on_a_lock() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, "old\n").unwrap();
    symlink(OTHER, dir.path().join(".#a.txt")).unwrap();
    let code = format!(
        "(with-current-buffer (find-file-noselect {:?}) (insert \"1\"))",
        file.to_string_lossy()
    );
    let io = rseditor_tui::batch::Io {
        out: Box::new(std::io::sink()),
        err: Box::new(std::io::sink()),
        input: Box::new(std::io::empty()),
    };
    let args = ["--batch".to_string(), "--eval".to_string(), code];
    assert_eq!(rseditor_tui::batch::run(&args, io), 255);
}
