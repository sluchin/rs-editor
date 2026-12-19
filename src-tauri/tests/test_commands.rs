//! コマンド (`commands`) のテスト.

use std::fs;

use tempfile::tempdir;

use rseditor::commands::{
    choose_init_file, create_path, delete_path, home_dir, init_file_candidates, init_file_path,
    list_directory, project_root, rename_path,
};

#[test]
fn test_list_directory_marks_the_directories() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("b.scm"), "").unwrap();
    fs::create_dir(dir.path().join("a")).unwrap();
    let path = dir.path().to_string_lossy().into_owned();
    assert_eq!(list_directory(path.clone()).unwrap(), vec!["a/", "b.scm"]);
    assert!(list_directory(path + "/none").is_err());
}

#[test]
fn test_home_dir_reads_home() {
    // テストの実行環境には, HOME がある
    assert_eq!(
        home_dir().unwrap(),
        dirs::home_dir().unwrap().to_string_lossy()
    );
    assert_eq!(home_dir().unwrap(), std::env::var("HOME").unwrap());
}

#[test]
fn test_init_file_candidates() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let config = dir.path().join("config");
    assert_eq!(
        init_file_candidates(Some(&home), Some(&config)),
        vec![
            home.join(".rseditor"),
            home.join(".rseditor.d/init.scm"),
            config.join("rseditor/init.scm")
        ]
    );
    assert!(init_file_candidates(None, None).is_empty());
    // あるファイルだけ (どれも無いこともある)
    if let Some(found) = init_file_path() {
        assert!(found.exists());
    }
}

#[test]
fn test_project_root_finds_git() {
    let dir = tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".git")).unwrap();
    fs::create_dir_all(dir.path().join("a/b")).unwrap();
    let sub = dir.path().join("a/b").to_string_lossy().into_owned();
    assert_eq!(project_root(sub), dir.path().to_string_lossy());
}

#[test]
fn test_choose_init_file_follows_the_startup_options() {
    use rseditor_core::startup::Options;
    use std::path::PathBuf;

    let dir = tempdir().unwrap();
    let default = Some(PathBuf::from("/home/u/.rseditor"));
    // 引数が無ければ, 既定のファイル
    assert_eq!(
        choose_init_file(&Options::default(), default.clone()),
        default
    );
    // -q と -Q は, 読まない
    let quiet = Options {
        no_init_file: true,
        ..Options::default()
    };
    assert_eq!(choose_init_file(&quiet, default.clone()), None);
    // --init-directory は, そのディレクトリの init.scm (あれば)
    let options = Options {
        init_directory: Some(dir.path().to_string_lossy().into_owned()),
        ..Options::default()
    };
    assert_eq!(choose_init_file(&options, default.clone()), None);
    fs::write(dir.path().join("init.scm"), "").unwrap();
    assert_eq!(
        choose_init_file(&options, default),
        Some(dir.path().join("init.scm"))
    );
}

#[test]
fn test_create_rename_and_delete_paths() {
    let dir = tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    // 作る: 空のファイルと, ディレクトリ. 同じ名前があれば失敗する
    create_path(at("a.txt"), false).unwrap();
    create_path(at("d"), true).unwrap();
    assert_eq!(fs::read_to_string(at("a.txt")).unwrap(), "");
    assert!(dir.path().join("d").is_dir());
    assert!(create_path(at("a.txt"), false)
        .unwrap_err()
        .contains("a.txt"));
    assert!(create_path(at("d"), true).is_err());
    assert!(create_path(at("none/x"), false).is_err());
    // 名前を変える: 上書きしない
    fs::write(at("a.txt"), "A").unwrap();
    rename_path(at("a.txt"), at("b.txt")).unwrap();
    assert_eq!(fs::read_to_string(at("b.txt")).unwrap(), "A");
    assert!(rename_path(at("b.txt"), at("d"))
        .unwrap_err()
        .contains("exists"));
    assert!(rename_path(at("none"), at("c"))
        .unwrap_err()
        .contains("none"));
    // 消す: ファイル, 中身のあるディレクトリ. 無ければ失敗する
    fs::write(dir.path().join("d/inner.txt"), "").unwrap();
    delete_path(at("b.txt")).unwrap();
    delete_path(at("d")).unwrap();
    assert!(!dir.path().join("b.txt").exists());
    assert!(!dir.path().join("d").exists());
    assert!(delete_path(at("d")).unwrap_err().contains('d'));
}

#[test]
fn test_ui_language_follows_the_environment() {
    // 環境変数は, プロセスで共有されるので, 決め方は `locale_language` のテストで確かめる
    assert!(rseditor::commands::ui_language().is_none_or(|language| !language.is_empty()));
}
