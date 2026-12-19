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

#[test]
fn test_terminal_log_names_the_file_by_id_and_time() {
    use rseditor::terminal::{terminal_log_dir, terminal_log_name};
    assert_eq!(
        terminal_log_dir(std::path::Path::new("/data")),
        std::path::PathBuf::from("/data/rseditor/terminal-logs")
    );
    assert_eq!(
        terminal_log_name(3, "20261219-093000"),
        "terminal-3-20261219-093000.log"
    );
}

#[test]
fn test_begin_log_creates_the_directory_and_records_plain_text() {
    use rseditor::session_log::LogState;
    use rseditor::terminal::begin_log;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("a").join("logs");
    let state = LogState::default();
    let path = begin_log(&state, &dir, 2, "20261219-093000").unwrap();
    assert_eq!(path, dir.join("terminal-2-20261219-093000.log"));
    assert!(state.is_active(2));
    state.record(2, "\x1b[1mhello\x1b[0m\r\n");
    assert!(state.stop(2));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello\n");
}

#[test]
fn test_begin_log_reports_a_directory_or_file_that_cannot_be_made() {
    use rseditor::session_log::LogState;
    use rseditor::terminal::begin_log;
    let root = tempfile::tempdir().unwrap();
    let blocker = root.path().join("file");
    std::fs::write(&blocker, "x").unwrap();
    let state = LogState::default();
    let error = begin_log(&state, &blocker.join("sub"), 1, "s").unwrap_err();
    assert!(error.starts_with("Could not create the directory"));
    // ファイル名と同じ名前のディレクトリがあると、ファイルを開けない
    let dir = root.path().join("logs");
    std::fs::create_dir_all(dir.join("terminal-1-s.log")).unwrap();
    let error = begin_log(&state, &dir, 1, "s").unwrap_err();
    assert!(error.starts_with("Could not open the log file"));
    assert!(!state.is_active(1));
}
