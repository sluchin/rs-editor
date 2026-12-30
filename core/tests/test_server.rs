//! サーバー (`server`) と, 頼む側 (`client`) のテスト.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rseditor_core::client::{
    parse_args, request_line, run, server_running, spawn_daemon, ClientIo, ClientOptions,
};
use rseditor_core::server::{
    default_socket_path, message_lines, parse, parse_position, quote, socket_path, unquote, Event,
    FileRequest, Request, Server, Wake,
};

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// 起きたことが届くまで待つ.
fn next(server: &Server) -> Event {
    for _ in 0..1000 {
        if let Some(event) = server.next_event() {
            return event;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no event");
}

#[test]
fn test_quote_is_undone_by_unquote() {
    assert_eq!(quote("-a b&c\nd-"), "&-a&_b&&c&nd-");
    for text in ["-a b&c\nd-", "", "日本 語", "& &"] {
        assert_eq!(unquote(&quote(text)), text);
    }
    // 終わりの `&` は捨てる
    assert_eq!(unquote("a&"), "a");
}

#[test]
fn test_long_messages_are_split_for_emacsclient() {
    assert_eq!(message_lines("-print", "a b"), "-print a&_b\n");
    let text = " &x".repeat(900);
    let lines = message_lines("-print", &text);
    assert!(lines.lines().count() > 3);
    assert!(lines.lines().all(|line| line.len() < 1024));
    let mut joined = String::new();
    for (i, line) in lines.lines().enumerate() {
        let (word, rest) = line.split_once(' ').unwrap();
        assert_eq!(word, if i == 0 { "-print" } else { "-print-nonl" });
        // `&` の組は, 行をまたがない
        joined.push_str(&unquote(rest));
    }
    assert_eq!(joined, text);
}

#[test]
fn test_parse_reads_a_request_of_emacsclient() {
    let line = "-env A=b&_-file -dir /home/a&_b/ -current-frame -display :0 -tty /dev/pts/1 xterm \
                -position +3:4 -file &-x -position bad -file y -eval (+&_1&_2) -unknown";
    let file = |name: &str, line, column| FileRequest {
        name: name.to_string(),
        line,
        column,
    };
    assert_eq!(
        parse(line),
        Request {
            dir: Some("/home/a b/".to_string()),
            files: vec![file("-x", Some(3), Some(4)), file("y", None, None)],
            evals: strings(&["(+ 1 2)"]),
            ..Request::default()
        }
    );
    let request = parse("-nowait -window-system -tty /dev/pts/1 xterm");
    assert!(request.nowait && request.create_frame && !request.tty);
    assert!(parse("-tty /dev/pts/1 xterm").tty);
    assert_eq!(parse_position("+12"), Some((12, None)));
    for wrong in ["12", "+", "+a", "+1:", "+1:b"] {
        assert_eq!(parse_position(wrong), None, "{wrong}");
    }
}

#[test]
fn test_socket_path_uses_the_runtime_directory_or_home() {
    let home = Path::new("/home/a");
    let path = |name, runtime: Option<&str>| socket_path(name, runtime.map(PathBuf::from), home);
    assert_eq!(
        path("s", Some("/run/user/1")),
        Path::new("/run/user/1/rseditor/s")
    );
    assert_eq!(path("s", None), Path::new("/home/a/.rseditor.d/server/s"));
    assert_eq!(path("/x/s", Some("/run")), Path::new("/x/s"));
    assert_eq!(default_socket_path("./s"), Path::new("./s"));
}

#[test]
fn test_server_reports_requests_and_lost_clients() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/server");
    let woken = Arc::new(AtomicUsize::new(0));
    let count = woken.clone();
    let wake = Wake(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    assert_eq!(format!("{wake:?}"), "Wake");
    let server = Server::start(&path, Some(wake)).unwrap();
    assert_eq!(server.path(), path);
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
    // 動いているサーバーのソケットは奪わない
    let error = Server::start(&path, None).unwrap_err();
    assert!(error.starts_with("There is an existing server"), "{error}");
    // 何も頼まずに切れたものは, 数えない
    drop(UnixStream::connect(&path).unwrap());
    let mut broken = UnixStream::connect(&path).unwrap();
    broken.write_all(b"-file a").unwrap();
    drop(broken);

    let mut client = UnixStream::connect(&path).unwrap();
    client.write_all(b"-file a\n").unwrap();
    let Event::Request(id, request) = next(&server) else {
        panic!("not a request");
    };
    assert_eq!(request.files[0].name, "a");
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    server.send(id, "-print", "x y");
    server.send(id + 1, "-print", "nobody");
    server.disconnect(id);
    server.disconnect(id);
    let mut reply = String::new();
    client.read_to_string(&mut reply).unwrap();
    let pid = std::process::id();
    assert_eq!(reply, format!("-emacs-pid {pid}\n-print x&_y\n"));

    // 済む前にいなくなった
    let mut client = UnixStream::connect(&path).unwrap();
    client.write_all(b"-file b\n").unwrap();
    let Event::Request(id, _) = next(&server) else {
        panic!("not a request");
    };
    drop(client);
    assert_eq!(next(&server), Event::Gone(id));

    // 終わると, 待っているクライアントを切って, ソケットを消す
    let mut client = UnixStream::connect(&path).unwrap();
    client.write_all(b"-file c\n").unwrap();
    next(&server);
    drop(server);
    client.read_to_string(&mut reply).unwrap();
    assert!(!path.exists());
}

#[test]
fn test_server_replaces_a_stale_socket_but_no_other_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server");
    drop(UnixListener::bind(&path).unwrap());
    assert!(path.exists());
    drop(Server::start(&path, None).unwrap());
    std::fs::write(&path, "text").unwrap();
    assert!(Server::start(&path, None).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "text");
    // ディレクトリを作れない
    assert!(Server::start(&path.join("a/b"), None).is_err());
}

#[test]
fn test_client_arguments() {
    let args = strings(&[
        "-c",
        "-r",
        "-n",
        "-q",
        "-u",
        "-e",
        "-V",
        "-H",
        "--socket-name=s",
        "-a",
        "",
        "-w",
        "3",
        "x",
        "--",
        "-y",
    ]);
    let options = parse_args(&args).unwrap();
    assert_eq!(
        options,
        ClientOptions {
            version: true,
            help: true,
            create_frame: false,
            eval: true,
            no_wait: true,
            quiet: true,
            suppress_output: true,
            timeout: Some(Duration::from_secs(3)),
            socket: Some("s".to_string()),
            alternate: Some(String::new()),
            args: strings(&["x", "-y"]),
        }
    );
    for (args, error) in [
        (&["--bogus"][..], "unrecognized option '--bogus'"),
        (&["-s"], "option '-s' requires an argument"),
        (&["--timeout=0"], "Invalid timeout: \"0\""),
    ] {
        assert_eq!(parse_args(&strings(args)).unwrap_err(), error);
    }
    let line =
        |args: &[&str]| request_line(&parse_args(&strings(args)).unwrap(), Path::new("/a b"));
    assert_eq!(
        line(&["+3", "x y", "z"]),
        "-dir /a&_b/ -current-frame -position +3 -file x&_y -file z \n"
    );
    assert_eq!(
        line(&["-c", "-n", "-e", "+3"]),
        "-dir /a&_b/ -nowait -window-system -eval +3 \n"
    );
}

/// クライアントを動かして, 終了コード, 標準出力, 標準エラー出力を返す.
fn client(
    args: &[&str],
    env: &[(&str, &str)],
    start: &dyn Fn(&str) -> Result<(), String>,
) -> (i32, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &strings(args),
        "1.2",
        &mut ClientIo {
            out: &mut out,
            err: &mut err,
            env: &|name| {
                env.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| v.to_string())
            },
            dir: PathBuf::from("/tmp"),
            start_daemon: start,
        },
    );
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (code, text(out), text(err))
}

fn no_daemon(_name: &str) -> Result<(), String> {
    Err("no daemon".to_string())
}

/// 1 回だけ, 頼みを読んで `reply` を返すサーバー.
fn fake_server(path: &Path, reply: &'static str) -> std::thread::JoinHandle<String> {
    let listener = UnixListener::bind(path).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        stream.write_all(reply.as_bytes()).unwrap();
        line
    })
}

#[test]
fn test_client_prints_the_answer_of_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    let socket = path.to_str().unwrap();
    let server = fake_server(
        &path,
        "-emacs-pid 1\n-print a&_b\n-print-nonl c\n-print d\n-later\n",
    );
    let (code, out, err) = client(&["-s", socket, "-e", "x"], &[], &no_daemon);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "a bc\nd\n", ""));
    assert_eq!(
        server.join().unwrap(),
        "-dir /tmp/ -current-frame -eval x \n"
    );

    // 値を出さない. ソケットは環境変数でも決まる
    let path = dir.path().join("b");
    let server = fake_server(&path, "-print a\n");
    let env = [("RSEDITOR_SOCKET_NAME", path.to_str().unwrap())];
    assert_eq!(client(&["-u", "-e", "x"], &env, &no_daemon).1, "");
    server.join().unwrap();

    let path = dir.path().join("c");
    let server = fake_server(&path, "-error went&_wrong\n");
    let (code, _, err) = client(&["-s", path.to_str().unwrap(), "x"], &[], &no_daemon);
    assert_eq!(
        (code, err.as_str()),
        (1, "Waiting for rseditor...\n*ERROR*: went wrong\n")
    );
    server.join().unwrap();
}

#[test]
fn test_client_gives_up_after_the_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    let _listener = UnixListener::bind(&path).unwrap();
    let args = ["-q", "-w", "1", "-s", path.to_str().unwrap(), "x"];
    let (code, _, err) = client(&args, &[], &no_daemon);
    assert_eq!(
        (code, err.as_str()),
        (1, "rseditor: Server not responding; timed out\n")
    );
}

#[test]
fn test_client_information_and_mistakes() {
    assert_eq!(client(&["-V"], &[], &no_daemon).1, "rseditor 1.2\n");
    assert!(client(&["-H"], &[], &no_daemon)
        .1
        .starts_with("Usage: rseditor --client"));
    let (code, _, err) = client(&[], &[], &no_daemon);
    assert!(
        code == 1 && err.contains("file name or argument required"),
        "{err}"
    );
    let (code, _, err) = client(&["--bogus"], &[], &no_daemon);
    assert!(code == 1 && err.contains("unrecognized option"), "{err}");
}

#[test]
fn test_client_without_a_server_uses_the_alternate_editor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    let socket = path.to_str().unwrap();
    let (code, _, err) = client(&["-s", socket, "x"], &[], &no_daemon);
    assert!(code == 1 && err.contains("can't find socket"), "{err}");
    // 引数の付いた名前
    let (code, _, _) = client(&["-s", socket, "-a", "test -n", "x"], &[], &no_daemon);
    assert_eq!(code, 0);
    let env = [("ALTERNATE_EDITOR", "/nonexistent/editor")];
    let (code, _, err) = client(&["-s", socket, "x"], &env, &no_daemon);
    assert!(code == 1 && err.contains("/nonexistent/editor"), "{err}");
    // 空なら, 画面の無いエディタを始めて, もう一度頼む
    let (code, _, err) = client(&["-s", socket, "-a", "", "x"], &[], &no_daemon);
    assert_eq!((code, err.as_str()), (1, "rseditor: no daemon\n"));
    let start = |name: &str| {
        fake_server(Path::new(name), "-print ok\n");
        Ok(())
    };
    let (code, out, _) = client(&["-s", socket, "-a", "", "-e", "x"], &[], &start);
    assert_eq!((code, out.as_str()), (0, "ok\n"));
}

#[test]
fn test_spawn_daemon_waits_until_the_server_answers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    let name = path.to_str().unwrap();
    // 始まらずに終わるプログラムと, 無いプログラム
    let error = spawn_daemon(Path::new("/bin/false"), &[], name).unwrap_err();
    assert!(error.starts_with("the daemon exited"), "{error}");
    assert!(spawn_daemon(Path::new("/nonexistent"), &[], name).is_err());
    assert!(!server_running(name));
    // 頼みを受けるのは, このテストのサーバー. プログラムは, 受けた引数を書いて待つ
    let program = dir.path().join("editor");
    let log = dir.path().join("log");
    let script = format!("#!/bin/sh\necho \"$@\" > {}\nsleep 5\n", log.display());
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (socket, seen) = (path.clone(), log.clone());
    let starting = std::thread::spawn(move || {
        while std::fs::read_to_string(&seen)
            .unwrap_or_default()
            .is_empty()
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        Server::start(&socket, None).unwrap()
    });
    spawn_daemon(&program, &strings(&["-Q"]), name).unwrap();
    let _server = starting.join().unwrap();
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!("--fg-daemon={name} -Q\n")
    );
    assert!(server_running(name));
    let error = spawn_daemon(&program, &[], name).unwrap_err();
    assert!(error.contains("already running"), "{error}");
}

/// 画面の要る操作が無いことを確かめる偽物.
struct NoUi;

impl rseditor_core::scheme::host::Host for NoUi {
    fn call(
        &self,
        op: &str,
        _args: Vec<rseditor_core::scheme::value::Value>,
    ) -> Result<rseditor_core::scheme::value::Value, rseditor_core::error::Error> {
        Err(format!("ui: {op}").into())
    }
}

#[test]
fn test_background_work_wakes_the_editor() {
    use rseditor_core::scheme::editor_host::EditorHost;
    use rseditor_core::scheme::value::Value;
    let woken = Arc::new(AtomicUsize::new(0));
    let count = woken.clone();
    let mut editor = rseditor_core::editor::Editor::new();
    editor.server.wake = Some(Wake(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    let host = EditorHost::new(editor, NoUi);
    let set = |flag| {
        rseditor_core::scheme::host::Host::call(
            &host,
            "set-background-work",
            vec![Value::Boolean(flag)],
        )
        .unwrap();
    };
    set(true);
    assert!(host.editor().background_work);
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    set(false);
    assert!(!host.editor().background_work);
    assert_eq!(woken.load(Ordering::SeqCst), 1);
}
