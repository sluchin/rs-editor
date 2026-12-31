//! `rseditor_core::mcp` と `lisp/mcp.scm` のテスト.

#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rseditor_core::mcp::{self, McpServer};
use rseditor_core::server::Wake;
use serde_json::{json, Value};

#[path = "common/loop.rs"]
#[allow(dead_code)]
mod screen;

/// クライアント (`serve_stdio`) に 1 行ずつ頼み, 返事を読む.
fn talk(socket: &Path, lines: &[String]) -> Vec<Value> {
    let mut output = Vec::new();
    mcp::serve_stdio(lines.join("\n").as_bytes(), &mut output, socket).unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// 道具を呼ぶ頼み.
fn tool(name: &str, arguments: Value) -> String {
    json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
           "params": {"name": name, "arguments": arguments}})
    .to_string()
}

#[test]
fn test_protocol_without_an_editor() {
    let socket = PathBuf::from("/no/such/socket");
    let lines = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "x"}})
            .to_string(),
        json!({"jsonrpc": "2.0", "id": 2, "method": "initialize"}).to_string(),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string(),
        String::new(),
        json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}).to_string(),
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list"}).to_string(),
        json!({"jsonrpc": "2.0", "id": 5, "method": "nothing"}).to_string(),
        "{".to_string(),
        tool("get_buffers", json!({})),
    ];
    let replies = talk(&socket, &lines);
    assert_eq!(replies.len(), 7);
    assert_eq!(replies[0]["result"]["protocolVersion"], "x");
    assert_eq!(replies[1]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(replies[2]["result"], json!({}));
    let names: Vec<&str> = replies[3]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["open_file", "get_buffers", "get_selection"]);
    assert_eq!(replies[4]["error"]["code"], -32601);
    assert_eq!(replies[5]["error"]["code"], -32700);
    assert_eq!(replies[6]["result"]["isError"], true);
    assert!(replies[6]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("M-x mcp-server-start"));
    // 引数の名前のソケットに, つながらなくても, 入力が終われば 0
    assert_eq!(mcp::socket_path("/tmp/x"), PathBuf::from("/tmp/x"));
}

#[test]
fn test_server_checks_the_token() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("sub").join("mcp");
    let woken = Arc::new(AtomicBool::new(false));
    let flag = woken.clone();
    let wake = Wake(Arc::new(move || flag.store(true, Ordering::SeqCst)));
    let server = McpServer::start(&socket, Some(wake)).unwrap();
    assert_eq!(server.path(), socket);
    let token = mcp::token_path(&socket);
    for file in [&socket, &token] {
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{file:?}");
    }
    assert!(McpServer::start(&socket, None)
        .unwrap_err()
        .contains("existing server"));
    assert!(McpServer::start(Path::new("/proc/no/mcp"), None).is_err());
    for request in ["{\"token\":\"wrong\"}\n", "garbage\n"] {
        let mut stream = UnixStream::connect(&socket).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        assert!(reply.contains("Invalid token"), "{reply}");
    }
    assert!(server.next_call().is_none());
    assert!(!woken.load(Ordering::SeqCst));
    // 返事をせずに呼び出しを捨てると, クライアントは閉じられたことを知る
    let client = {
        let socket = socket.clone();
        std::thread::spawn(move || mcp::call(&socket, "get_buffers", &json!({})))
    };
    let call = loop {
        if let Some(call) = server.next_call() {
            break call;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(call.tool, "get_buffers");
    drop(call);
    assert!(client.join().unwrap().unwrap_err().contains("closed"));
    assert!(woken.load(Ordering::SeqCst));
    drop(server);
    assert!(!socket.exists() && !token.exists());
}

#[test]
fn test_tools_use_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    let file = file.to_str().unwrap().to_string();
    let socket = dir.path().join("mcp");
    let commands = screen::setup();
    let mut eval = |code: String| commands.eval(&code).unwrap();
    eval(format!(
        "(set! mcp-server-name \"{}\") (mcp-server-start)",
        socket.display()
    ));
    // 呼び出しを別のスレッドで行い, 答えが来るまで, エディタを動かす
    let request = |lines: Vec<String>, eval: &mut dyn FnMut(String) -> String| -> Vec<Value> {
        let socket = socket.clone();
        let client = std::thread::spawn(move || talk(&socket, &lines));
        while !client.is_finished() {
            eval("(mcp-server-tick)".to_string());
            std::thread::sleep(Duration::from_millis(5));
        }
        client.join().unwrap()
    };
    let text = |reply: &Value| {
        reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };

    let replies = request(
        vec![
            tool("open_file", json!({"path": file, "line": 2})),
            tool("open_file", json!({"path": "a.txt"})),
            tool(
                "open_file",
                json!({"path": dir.path().join("no/such/b.txt"), "line": "x"}),
            ),
            tool("eval", json!({})),
        ],
        &mut eval,
    );
    assert_eq!(text(&replies[0]), format!("Opened {file}"));
    assert!(text(&replies[1]).contains("absolute"));
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(text(&replies[3]), "Unknown tool: eval");

    eval(format!("(find-file \"{file}\") (goto-char 5)"));
    let selected =
        |replies: Vec<Value>| -> Value { serde_json::from_str(&text(&replies[0])).unwrap() };
    let none = selected(request(vec![tool("get_selection", json!({}))], &mut eval));
    assert_eq!(
        (none["text"].as_str(), none["start_line"].as_u64()),
        (Some(""), Some(2))
    );
    eval("(set-mark 1) (goto-char 9)".to_string());
    let some = selected(request(vec![tool("get_selection", json!({}))], &mut eval));
    assert_eq!(some["text"], "one\ntwo\n");
    assert_eq!(
        (some["start_line"].as_u64(), some["end_line"].as_u64()),
        (Some(1), Some(2))
    );
    assert_eq!(some["file"], file);

    let list = request(vec![tool("get_buffers", json!({}))], &mut eval);
    let list: Vec<Value> = serde_json::from_str(&text(&list[0])).unwrap();
    assert!(list
        .iter()
        .any(|b| b["name"] == "a.txt" && b["current"] == true && b["modified"] == false));

    // ファイルを開けなければ, 失敗を返す
    eval("(define (find-file file) (error \"cannot\"))".to_string());
    let failed = request(vec![tool("open_file", json!({"path": file}))], &mut eval);
    assert_eq!(failed[0]["result"]["isError"], true);
    assert_eq!(text(&failed[0]), "cannot");

    eval("(mcp-server-stop)".to_string());
    assert!(!socket.exists());
    assert_eq!(eval("(mcp-server-tick)".to_string()), "0");
}

#[test]
fn test_request_after_the_server_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("mcp");
    let server = McpServer::start(&socket, None).unwrap();
    let token = std::fs::read_to_string(mcp::token_path(&socket)).unwrap();
    let mut stream = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    drop(server);
    std::thread::sleep(Duration::from_millis(50));
    let request = json!({"token": token, "tool": "get_buffers"});
    writeln!(stream, "{request}").unwrap();
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).unwrap();
    assert_eq!(reply, "");
}

#[test]
fn test_run_returns_the_exit_status() {
    let args = ["/no/such/socket".to_string()];
    let mut output = Vec::new();
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();
    assert_eq!(mcp::run_with(&args, ping.as_bytes(), &mut output), 0);
    assert!(!output.is_empty());
    assert_eq!(mcp::run_with(&[], &b"\xff\n"[..], &mut output), 1);
}

#[test]
fn test_socket_left_by_a_crashed_editor_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("mcp");
    drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
    assert!(socket.exists());
    let server = McpServer::start(&socket, None).unwrap();
    assert!(UnixStream::connect(server.path()).is_ok());
}
