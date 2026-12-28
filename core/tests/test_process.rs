//! 裏で動くシェル (`core/src/process.rs`) のテスト.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rseditor_core::process::{Filter, Output, ProcessState};
use rseditor_core::server::Wake;

/// `buffer` のシェルが終了するまでの出力.
fn finish(state: &mut ProcessState, buffer: &str) -> String {
    let mut text = String::new();
    for _ in 0..500 {
        for output in state.take() {
            assert_eq!(output.buffer, buffer);
            text.push_str(&output.text);
            if output.exited {
                return text;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the shell did not finish: {text:?}");
}

#[test]
fn test_filter_removes_the_control_sequences() {
    let mut filter = Filter::default();
    let mut out = String::new();
    filter.push(&mut out, "a\x1b[1;3");
    filter.push(
        &mut out,
        "1mb\r\n\x1b]0;title\x07c\x1b]2;t\x1b\\d\x1b(Be\x1b=f",
    );
    filter.push(&mut out, "gh\x08\ti\n\x08j\x07");
    assert_eq!(out, "ab\ncdefg\ti\nj");
}

#[test]
fn test_process_state_runs_a_shell_for_each_buffer() {
    let dir = tempfile::tempdir().unwrap();
    let directory = dir.path().to_str().unwrap();
    let mut state = ProcessState::default();
    state.env = vec![("RSEDITOR_TEST".to_string(), "value".to_string())];
    let woken = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&woken);
    let wake = Wake(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    state.start("a", directory, "/bin/sh", Some(wake)).unwrap();
    // 起動し直すと, 前のシェルは終了させる
    state.start("a", directory, "/bin/sh", None).unwrap();
    state.rename("a", "b");
    state.rename("none", "c");
    state.set_mark("b", 3);
    state.set_mark("none", 4);
    assert_eq!(state.mark("b"), Some(3));
    assert_eq!(state.mark("a"), None);
    assert!(!state.send("a", "x"));
    assert!(format!("{state:?}").contains("Session"));
    assert!(state.send("b", "echo $RSEDITOR_TEST $TERM; exit\n"));
    assert!(finish(&mut state, "b").contains("value dumb\n"));
    assert!(!state.is_running());
    assert_eq!(state.take(), Vec::<Output>::new());
    let count = Arc::clone(&woken);
    let wake = Wake(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    // シェルを指定しなければ, `SHELL` のシェル
    state.start("c", directory, "", Some(wake)).unwrap();
    state.kill("c");
    state.kill("c");
    assert!(!state.is_running());
    assert!(state.start("d", directory, "\0", None).is_err());
}

#[test]
fn test_bash_and_zsh_are_started_without_their_line_editors() {
    let dir = tempfile::tempdir().unwrap();
    let directory = dir.path().to_str().unwrap();
    let mut state = ProcessState::default();
    for (name, flags) in [("bash", "--noediting -i"), ("zsh", "-i +Z +o promptsp")] {
        let program = dir.path().join(name);
        std::fs::write(&program, "#!/bin/sh\necho \"$@\"\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        state
            .start(name, directory, program.to_str().unwrap(), None)
            .unwrap();
        assert_eq!(finish(&mut state, name), format!("{flags}\n"));
    }
}

#[test]
fn test_run_runs_a_command_line_and_keeps_the_input_mark_of_the_buffer() {
    let dir = tempfile::tempdir().unwrap();
    let directory = dir.path().to_str().unwrap();
    let mut state = ProcessState::default();
    state.set_input_mark("a", 2);
    state
        .run("a", directory, "echo one | tr a-z A-Z", None)
        .unwrap();
    assert_eq!(finish(&mut state, "a"), "ONE\n");
    state.rename("a", "b");
    assert_eq!(state.input_mark("a"), None);
    assert_eq!(state.input_mark("b"), Some(2));
    state.kill("b");
    assert_eq!(state.input_mark("b"), None);
    assert!(state.run("c", directory, "\0", None).is_err());
}

#[test]
fn test_run_reports_the_exit_status_of_the_line() {
    let dir = tempfile::tempdir().unwrap();
    let directory = dir.path().to_str().unwrap();
    let mut state = ProcessState::default();
    for (line, status) in [("true", 0), ("sh -c 'exit 3'", 3), ("exit 5", 5)] {
        state.run("a", directory, line, None).unwrap();
        let mut last = None;
        for _ in 0..500 {
            last = state.take().pop().filter(|output| output.exited).or(last);
            if last.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            last.and_then(|output| output.status),
            Some(status),
            "{line}"
        );
    }
}

#[test]
fn test_filter_reads_the_exit_status() {
    let mut filter = Filter::default();
    let mut out = String::new();
    filter.push(
        &mut out,
        "a\x1b]0;a very long window title that is cut off\x07",
    );
    assert_eq!(filter.status, None);
    filter.push(&mut out, "b\x1b]777;sta");
    filter.push(&mut out, "tus;42\x07");
    assert_eq!((out.as_str(), filter.status), ("ab", Some(42)));
}
