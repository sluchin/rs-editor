//! eww (`lisp/eww.scm`, `scheme/src/net.rs`) のテスト. 通信は, 手元のファイルとサーバーだけ.

#[path = "common/loop.rs"]
mod screen;
use screen::{answer, message, name, press, setup, text, Ui};

use std::io::{Read, Write};
use std::net::TcpListener;

use rseditor_core::command_loop::CommandLoop;

/// パスごとの応答を返す HTTP サーバー. 根の URL を返す.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = [0; 2048];
            let length = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..length]);
            let path = request.split(' ').nth(1).unwrap_or("/");
            let (kind, body): (&str, &[u8]) = match path {
                "/latin" => ("text/plain; charset=ISO-8859-1", b"caf\xe9 \x1b[1m"),
                "/meta" => ("text/html", b"<meta charset=\"Shift_JIS\"><p>\x93\xfa\x96\x7b"),
                "/json" => ("application/json", b"{\"a\": 1}"),
                "/image" => ("image/png", b"png"),
                "/bare" => ("", b"<p>bare</p>"),
                "/plain" => ("", b"plain"),
                "/x[a]={b,c}" => ("text/plain", b"brackets"),
                "/local" => ("text/html", b"<a href=\"file:///etc/hostname\">f</a> <a href=\"ftp://x/\">g</a> <a href=\"mailto:a@b.example?subject=x\">m</a>"),
                _ => ("text/html; charset=utf-8", b"<title>Root</title><a href=\"/json\">data</a> and <a href=\"/latin\">latin</a>"),
            };
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    root
}

fn point(commands: &CommandLoop<Ui>) -> usize {
    commands.host().editor().current_buffer().point()
}

fn visit(commands: &mut CommandLoop<Ui>, url: &str) {
    answer(commands, &[url]);
    commands.execute("eww");
}

#[test]
fn test_links_history_and_reload() {
    let root = serve();
    let mut commands = setup();
    visit(&mut commands, &root);
    assert_eq!(name(&commands), "*eww*");
    assert_eq!(text(&commands), "data and latin");
    assert_eq!(message(&commands), "Root");
    let spans = commands.host().editor().current_buffer().token_spans();
    assert_eq!(spans.len(), 2);

    press(&mut commands, "TAB");
    assert_eq!(point(&commands), 9);
    press(&mut commands, "TAB");
    assert_eq!(message(&commands), "No next link");
    press(&mut commands, "S-TAB");
    assert_eq!(point(&commands), 0);
    press(&mut commands, "M-TAB");
    assert_eq!(message(&commands), "No previous link");

    press(&mut commands, "RET");
    assert_eq!(text(&commands), "{\"a\": 1}");
    assert_eq!(message(&commands), format!("{root}/json"));
    press(&mut commands, "RET");
    assert_eq!(message(&commands), "No link at point");
    press(&mut commands, "l");
    assert_eq!(text(&commands), "data and latin");
    press(&mut commands, "l");
    assert_eq!(message(&commands), "No previous page");
    press(&mut commands, "r");
    assert_eq!(text(&commands), "{\"a\": 1}");
    press(&mut commands, "r");
    assert_eq!(message(&commands), "No next page");
    press(&mut commands, "g");
    assert_eq!(text(&commands), "{\"a\": 1}");
    press(&mut commands, "w");
    assert_eq!(message(&commands), format!("Copied {root}/json"));
    commands
        .eval("(set! browse-url-generic-program \"true\")")
        .unwrap();
    press(&mut commands, "&");
    press(&mut commands, "q");
    assert_ne!(name(&commands), "*eww*");
}

#[test]
fn test_content_types_and_encodings() {
    let root = serve();
    let mut commands = setup();
    for (path, expected) in [
        ("latin", "café [1m"),
        ("meta", "日本"),
        ("bare", "bare"),
        ("plain", "plain"),
    ] {
        visit(&mut commands, &format!("{root}/{path}"));
        assert_eq!(text(&commands), expected, "{path}");
    }
    visit(&mut commands, &format!("{root}/image"));
    assert!(message(&commands).starts_with("Unsupported content type image/png"));
}

#[test]
fn test_unsafe_links_and_mail() {
    let root = serve();
    let mut commands = setup();
    visit(&mut commands, &format!("{root}/local"));
    press(&mut commands, "RET");
    assert_eq!(message(&commands), "Unsupported link: file:///etc/hostname");
    press(&mut commands, "TAB RET");
    assert_eq!(message(&commands), "Unsupported link: ftp://x/");
    press(&mut commands, "TAB RET");
    assert_eq!(name(&commands), "*unsent mail*");
    assert!(text(&commands).starts_with("To: a@b.example\n"));
}

#[test]
fn test_files_search_and_errors() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.html");
    std::fs::write(&file, "<a href=\"b c.txt\">next</a>").unwrap();
    std::fs::write(dir.path().join("b c.txt"), "second").unwrap();
    let mut commands = setup();
    commands.execute("eww-reload");
    assert_eq!(message(&commands), "No page is shown");

    visit(&mut commands, file.to_str().unwrap());
    press(&mut commands, "RET");
    assert_eq!(text(&commands), "second");
    answer(&commands, &[file.to_str().unwrap()]);
    commands.execute("eww-open-file");
    assert_eq!(text(&commands), "next");

    visit(&mut commands, "");
    assert_eq!(message(&commands), "No URL given");
    visit(&mut commands, "file:///nonexistent");
    assert!(
        message(&commands).starts_with("curl: "),
        "{}",
        message(&commands)
    );
    visit(&mut commands, "gopher://x/");
    assert_eq!(message(&commands), "Unsupported URL: gopher://x/");
    commands
        .eval("(set! eww-curl-program \"/nonexistent\")")
        .unwrap();
    visit(&mut commands, "example.com/a");
    assert!(
        message(&commands).starts_with("/nonexistent: "),
        "{}",
        message(&commands)
    );
    commands.eval("(set! eww-curl-program \"true\")").unwrap();
    visit(&mut commands, "localhost:1");
    assert_eq!(message(&commands), "true: no response");

    // 検索の語は, `eww-search-prefix` の後ろに %XX で付ける
    commands
        .eval("(set! eww-search-prefix \"file:///nonexistent/\")")
        .unwrap();
    commands.eval("(set! eww-curl-program \"curl\")").unwrap();
    assert_eq!(
        commands.eval("(eww--url \"two words\")").unwrap(),
        "\"file:///nonexistent/two%20words\""
    );
    answer(&commands, &["a b"]);
    press(&mut commands, "M-s M-w");
    assert!(message(&commands).starts_with("curl: "));
    commands.eval("(begin (set-mark 1) (goto-char 3))").unwrap();
    press(&mut commands, "M-s M-w");
}

#[test]
fn test_render_line_breaks_and_argument_errors() {
    let commands = setup();
    let page = commands
        .eval("(shr--render \"<p>a</p><br>b\" \"\" 40)")
        .unwrap()
        .to_string();
    assert!(page.contains('b'), "{page}");
    assert!(commands.eval("(shr--render \"\" \"\" \"x\")").is_err());
    commands.eval("(set-link-faces 1)").unwrap();
    assert!(commands.eval("(set-link-faces (list 1))").is_err());
}

#[test]
fn test_brackets_and_braces_in_a_url_are_sent_as_they_are() {
    let root = serve();
    let mut commands = setup();
    visit(&mut commands, &format!("{root}/x[a]={{b,c}}"));
    assert_eq!(text(&commands), "brackets");
}
