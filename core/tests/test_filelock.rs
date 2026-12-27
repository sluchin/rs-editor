//! ファイルの錠 ([`rseditor_core::filelock`]) のテスト.

use std::fs;
use std::os::unix::fs::symlink;

use rseditor_core::filelock::{acquire, lock_path, locked_by, locked_here, set_enabled};
use tempfile::tempdir;

#[test]
fn test_lock_is_removed_when_dropped() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let lock = acquire(&file).unwrap().unwrap();
    assert!(locked_here(&file));
    assert_eq!(locked_by(&file), None);
    // 同じプロセスは, もう一度取れる
    let again = acquire(&file).unwrap().unwrap();
    drop(again);
    drop(lock);
    assert!(fs::symlink_metadata(lock_path(&file)).is_err());
    // 作らない設定では, 作らない
    set_enabled(false);
    assert!(acquire(&file).unwrap().is_none());
    set_enabled(true);
}

#[test]
fn test_other_and_stale_locks() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let link = |info: &str| {
        let _ = fs::remove_file(lock_path(&file));
        symlink(info, lock_path(&file)).unwrap();
    };
    // ほかのホストと, 読めない形の錠
    link("other@elsewhere.1234:1");
    assert_eq!(acquire(&file).unwrap_err(), "other@elsewhere (pid 1234)");
    link("garbage");
    assert_eq!(locked_by(&file), Some("garbage".to_string()));
    // このホストの, 終了したプロセスの錠と, 前の起動の錠は, 取り直す
    let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
    let host = host.trim();
    link(&format!("u@{host}.999999999:0"));
    assert_eq!(locked_by(&file), None);
    link(&format!("u@{host}.1:12345"));
    assert_eq!(locked_by(&file), None);
    // 起動の時刻がずれていても, 動いているエディタの錠は奪わない
    let emacs = dir.path().join("emacs");
    fs::write(&emacs, "#!/bin/sh\nsleep 30\n").unwrap();
    fs::set_permissions(&emacs, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut editor = std::process::Command::new(&emacs).spawn().unwrap();
    link(&format!("u@{host}.{}:12345", editor.id()));
    assert_eq!(
        locked_by(&file),
        Some(format!("u@{host} (pid {})", editor.id()))
    );
    editor.kill().unwrap();
    editor.wait().unwrap();
    // 動いているプロセスの錠は, ほかの人のもの
    link(&format!("u@{host}.1"));
    assert_eq!(locked_by(&file), Some(format!("u@{host} (pid 1)")));
}
