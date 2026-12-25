//! 保存のときのバックアップ (`名前~`) のテスト.

mod common;

use common::Fixture;
use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::Path;

/// `file` を開き, `new ` を足して保存する.
fn edit_and_save(file: &Path) {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    fx.app
        .eval(&format!("(find-file {:?})", file.to_string_lossy()))
        .unwrap();
    fx.app
        .eval("(begin (insert \"new \") (save-buffer))")
        .unwrap();
}

fn read(file: &Path) -> String {
    fs::read_to_string(file).unwrap()
}

#[test]
fn test_backup_is_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let (file, backup) = (dir.path().join("a.txt"), dir.path().join("a.txt~"));
    fs::write(&file, "old\n").unwrap();
    fs::write(&backup, "older\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let inode = fs::metadata(&file).unwrap().ino();
    edit_and_save(&file);
    assert_eq!(read(&file), "new old\n");
    assert_eq!(read(&backup), "old\n");
    assert_eq!(fs::metadata(&backup).unwrap().ino(), inode);
    assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o640);
}

#[test]
fn test_backup_of_a_symlink_is_next_to_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("sub/real.txt");
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(&real, "old\n").unwrap();
    let link = dir.path().join("link.txt");
    symlink("sub/real.txt", &link).unwrap();
    edit_and_save(&link);
    assert_eq!(read(&real), "new old\n");
    assert_eq!(read(&dir.path().join("sub/real.txt~")), "old\n");
    assert!(!dir.path().join("link.txt~").exists());
}

#[test]
fn test_backup_is_copied_when_it_cannot_be_linked() {
    // ディレクトリに書けないと, リンクを作れない. 既にあるバックアップには写せる
    let dir = tempfile::tempdir().unwrap();
    let (file, backup) = (dir.path().join("a.txt"), dir.path().join("a.txt~"));
    fs::write(&file, "old\n").unwrap();
    fs::write(&backup, "older\n").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
    edit_and_save(&file);
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(read(&file), "new old\n");
    assert_eq!(read(&backup), "old\n");
}
