//! コマンド (`commands`) のテスト.

use std::fs;

use tempfile::tempdir;

use rseditor::commands::{
    choose_init_file, create_path, delete_path, highlight_code, home_dir, init_file_candidates,
    init_file_path, list_directory, project_root, read_image, rename_path,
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

#[test]
fn test_highlight_code_splits_the_text_into_colored_and_plain_pieces() {
    let segments = highlight_code("rust".to_string(), "let x = 1; // é\n".to_string());
    let joined: String = segments.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(joined, "let x = 1; // é\n");
    assert_eq!(segments[0].text, "let");
    assert_eq!(segments[0].kind.as_deref(), Some("keyword"));
    assert_eq!(segments[1].text, " ");
    assert_eq!(segments[1].kind, None);
    let comment = segments
        .iter()
        .find(|s| s.kind.as_deref() == Some("comment"));
    assert_eq!(comment.unwrap().text, "// é");
    // 色の付く所だけのコードと, 空のコード
    let only = highlight_code("JSON".to_string(), "true".to_string());
    assert_eq!(only.len(), 1);
    assert_eq!(only[0].kind.as_deref(), Some("constant"));
    assert!(highlight_code("rust".to_string(), String::new()).is_empty());
}

#[test]
fn test_highlight_code_returns_nothing_for_an_unknown_language() {
    assert!(highlight_code("brainfuck".to_string(), "+++".to_string()).is_empty());
    assert!(highlight_code(String::new(), "x".to_string()).is_empty());
}

#[test]
fn test_read_image_returns_a_data_url() {
    let dir = tempdir().unwrap();
    for (name, mime) in [
        ("a.png", "image/png"),
        ("b.JPG", "image/jpeg"),
        ("c.jpeg", "image/jpeg"),
        ("d.gif", "image/gif"),
        ("e.webp", "image/webp"),
        ("f.bmp", "image/bmp"),
        ("g.ico", "image/x-icon"),
        ("h.svg", "image/svg+xml"),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, [1u8, 2, 3, 4]).unwrap();
        assert_eq!(
            read_image(path.to_string_lossy().into_owned()).unwrap(),
            format!("data:{mime};base64,AQIDBA==")
        );
    }
}

#[test]
fn test_read_image_refuses_other_files_and_big_or_missing_ones() {
    let dir = tempdir().unwrap();
    let text = dir.path().join("a.txt");
    fs::write(&text, "x").unwrap();
    assert!(read_image(text.to_string_lossy().into_owned())
        .unwrap_err()
        .contains("Not an image"));
    let none = dir.path().join("none");
    assert!(read_image(none.to_string_lossy().into_owned())
        .unwrap_err()
        .contains("Not an image"));
    assert!(read_image(dir.path().join("none.png").to_string_lossy().into_owned()).is_err());
    let big = dir.path().join("big.png");
    let file = fs::File::create(&big).unwrap();
    file.set_len(21 * 1024 * 1024).unwrap();
    assert!(read_image(big.to_string_lossy().into_owned())
        .unwrap_err()
        .contains("too large"));
}

#[test]
fn test_edit_line_uses_the_kill_ring_and_the_clipboard() {
    use rseditor::commands::{edit_line, LineRequest};
    use rseditor_core::kill_ring::KillRing;
    use rseditor_core::line_edit::LineState;

    let request = |key: &str, clipboard: Option<&str>| LineRequest {
        key: key.to_string(),
        text: "abc".to_string(),
        cursor: 1,
        last: LineState::default(),
        clipboard: clipboard.map(str::to_string),
    };
    let mut ring = KillRing::new();
    let reply = edit_line(&request("C-k", None), &mut ring).unwrap();
    assert_eq!((reply.text.as_str(), reply.cursor), ("a", 1));
    assert_eq!(reply.killed.as_deref(), Some("bc"));
    // クリップボードが kill-ring の先頭と同じか空なら, 足さない
    for clipboard in [None, Some(""), Some("bc")] {
        edit_line(&request("C-y", clipboard), &mut ring).unwrap();
        assert_eq!(ring.len(), 1);
    }
    let reply = edit_line(&request("C-y", Some("out")), &mut ring).unwrap();
    assert_eq!(reply.text, "aoutbc");
    assert_eq!(ring.len(), 2);
    assert_eq!(edit_line(&request("RET", None), &mut ring), None);
}

#[test]
fn test_git_status_of_a_directory_without_a_repository() {
    let dir = tempdir().unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    let states = tauri::async_runtime::block_on(rseditor::commands::git_status(root));
    assert!(states.is_empty());
}
