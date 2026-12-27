//! バックアップ (`backup-buffer`) と, それが使う `add-name-to-file`, `file-chase-links` のテスト.

use std::fs;
use std::os::unix::fs::{symlink, MetadataExt};
use std::path::Path;

use tempfile::tempdir;

/// パスを, Scheme の文字列にする.
fn lisp(path: &Path) -> String {
    format!("{:?}", path.to_string_lossy())
}

fn inode(path: &Path) -> u64 {
    fs::metadata(path).unwrap().ino()
}

#[test]
fn test_add_name_to_file() {
    let dir = tempdir().unwrap();
    let (file, other) = (dir.path().join("a"), dir.path().join("b"));
    fs::write(&file, "text").unwrap();
    let ev = rseditor_core::scheme::loadup::evaluator();
    let add = format!("(add-name-to-file {} {}", lisp(&file), lisp(&other));
    ev.eval(&format!("{add})")).unwrap();
    assert_eq!(inode(&file), inode(&other));
    // 既にある名前は, 3 つ目の引数が真のときだけ置き換える
    let error = ev.eval(&format!("{add})")).unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    fs::remove_file(&other).unwrap();
    fs::write(&other, "x").unwrap();
    ev.eval(&format!("{add} #t)")).unwrap();
    assert_eq!(inode(&file), inode(&other));
    // 無いファイルと, 引数の数の違い
    assert!(ev
        .eval(&format!(
            "(add-name-to-file {} {})",
            lisp(&dir.path().join("none")),
            lisp(&dir.path().join("c"))
        ))
        .is_err());
    assert!(ev.eval("(add-name-to-file \"a\")").is_err());
}

#[test]
fn test_file_chase_links() {
    let dir = tempdir().unwrap();
    let link = dir.path().join("link");
    symlink("real", &link).unwrap();
    let ev = rseditor_core::scheme::loadup::evaluator();
    assert_eq!(
        ev.eval(&format!("(file-chase-links {})", lisp(&link)))
            .unwrap(),
        lisp(&dir.path().join("real"))
    );
    assert!(ev.eval("(file-chase-links)").is_err());
}
