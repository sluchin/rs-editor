//! 終了のときに錠をまとめて消す `release_all` のテスト (プロセス全体に効くので, ファイルを分ける).

use std::fs;
use std::os::unix::fs::symlink;

use rseditor_core::filelock::{acquire, lock_path, release_all};
use tempfile::tempdir;

#[test]
fn test_release_all_keeps_locks_taken_by_others() {
    let dir = tempdir().unwrap();
    let (mine, stolen) = (dir.path().join("a"), dir.path().join("b"));
    let _a = acquire(&mine).unwrap();
    let _b = acquire(&stolen).unwrap();
    fs::remove_file(lock_path(&stolen)).unwrap();
    symlink("other@elsewhere.1:1", lock_path(&stolen)).unwrap();
    release_all();
    assert!(fs::symlink_metadata(lock_path(&mine)).is_err());
    assert!(fs::symlink_metadata(lock_path(&stolen)).is_ok());
}
