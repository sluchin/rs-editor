//! `terminal` (ターミナルのシェルとディレクトリの決め方) のテスト.

use rseditor::terminal::{terminal_cwd, terminal_shell, TerminalExit, TerminalOutput};

#[test]
fn test_terminal_shell_uses_the_default_shell() {
    let shell = terminal_shell(&[], "/bin/zsh").unwrap();
    assert_eq!(shell.program, "/bin/zsh");
    assert!(shell.args.is_empty());
}

#[test]
fn test_terminal_cwd_accepts_only_an_existing_directory() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    assert_eq!(terminal_cwd(Some(path)), Some(dir.path().to_path_buf()));
    assert_eq!(terminal_cwd(Some("/nonexistent/rseditor-terminal")), None);
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(terminal_cwd(file.to_str()), None);
    assert_eq!(terminal_cwd(None), None);
}

#[test]
fn test_payloads_serialize_with_the_field_names_the_screen_reads() {
    let output = serde_json::to_value(TerminalOutput {
        id: 3,
        data: "hi".to_string(),
    })
    .unwrap();
    assert_eq!(output, serde_json::json!({ "id": 3, "data": "hi" }));
    let exit = serde_json::to_value(TerminalExit { id: 3 }).unwrap();
    assert_eq!(exit, serde_json::json!({ "id": 3 }));
}
