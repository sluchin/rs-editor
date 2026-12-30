//! eww の画像とフォーム (`lisp/eww.scm`, `scheme/src/html.rs`) のテスト.

#[path = "common/loop.rs"]
mod screen;
use screen::{answer, message, name, press, setup, text, Ui};

use std::io::{Read, Write};
use std::net::TcpListener;

use rseditor_core::command_loop::CommandLoop;

const FORM: &str = "<form action=\"/echo\">\
<input name=q value=\"a b\"> <input type=checkbox name=c> \
<input type=radio name=r value=1 checked> <input type=radio name=r value=2> \
<select name=s><option value=x selected>Ex</option><option>Why</option></select>\
<textarea name=t>\nold</textarea><input type=hidden name=h value=&amp;>\
<input type=password name=p><input type=file name=f><button type=reset>R</button>\
<input type=submit name=go value=Go></form>\
<form method=post><input name=m><button>Send</button></form>\
<form action=\"file:///etc/hostname\"><input type=submit></form>";

/// フォームのページと, 送られた内容を返すページを持つ HTTP サーバー.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = [0; 4096];
            let length = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..length]).into_owned();
            let mut line = request.split(' ');
            let method = line.next().unwrap_or("").to_string();
            let path = line.next().unwrap_or("/").to_string();
            let sent = request.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
            let (kind, body) = match path.as_str() {
                "/form" if method == "GET" => ("text/html", FORM.to_string()),
                "/pictures" => (
                    "text/html",
                    "<p>a<img src=/a.png alt=cat><img src=/b><img src=/none>\
<img src=\"file:///x.png\"><img alt=only>z"
                        .to_string(),
                ),
                "/a.png" | "/b" => ("image/png", "png".to_string()),
                "/none" => ("text/html", "no".to_string()),
                _ => ("text/plain", format!("{method} {path} {sent}")),
            };
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });
    root
}

fn visit(commands: &mut CommandLoop<Ui>, url: &str) {
    answer(commands, &[url]);
    commands.execute("eww");
}

#[test]
fn test_fill_and_submit_forms() {
    let root = serve();
    let mut commands = setup();
    visit(&mut commands, &format!("{root}/form"));
    let shown = text(&commands);
    assert!(shown.contains("[a b                 ]"), "{shown}");
    assert!(shown.contains("[ ] (*) ( ) [Ex]"), "{shown}");
    assert_eq!(name(&commands), "*eww*");

    // 入力欄
    answer(&commands, &["new"]);
    press(&mut commands, "RET");
    assert!(text(&commands).contains("[new                 ]"));
    // チェックボックスとラジオボタン
    press(&mut commands, "TAB RET");
    press(&mut commands, "TAB TAB RET");
    assert!(
        text(&commands).contains("[X] ( ) (*)"),
        "{}",
        text(&commands)
    );
    press(&mut commands, "RET");
    // 選択肢
    press(&mut commands, "TAB");
    answer(&commands, &["Nope"]);
    press(&mut commands, "RET");
    assert_eq!(message(&commands), "No such choice: Nope");
    answer(&commands, &["Why"]);
    press(&mut commands, "RET");
    // textarea
    press(&mut commands, "TAB");
    answer(&commands, &["text"]);
    press(&mut commands, "RET");
    // パスワード
    press(&mut commands, "TAB RET");
    assert_eq!(message(&commands), "Password fields are not supported");
    press(&mut commands, "TAB RET");
    assert_eq!(
        text(&commands),
        "GET /echo?q=new&c=on&r=2&s=Why&t=text&h=%26&p=&go=Go "
    );

    // POST (送り先を省くと, ページの URL)
    press(&mut commands, "l");
    press(&mut commands, "M-<");
    for _ in 0..8 {
        press(&mut commands, "TAB");
    }
    answer(&commands, &["x y"]);
    press(&mut commands, "RET");
    press(&mut commands, "C-c C-c");
    assert_eq!(text(&commands), "POST /form m=x%20y");

    // 遠くのページから, 手元のファイルへは送らない
    press(&mut commands, "l");
    press(&mut commands, "M-<");
    for _ in 0..10 {
        press(&mut commands, "TAB");
    }
    press(&mut commands, "RET");
    assert_eq!(message(&commands), "Unsupported link: file:///etc/hostname");
    press(&mut commands, "M-<");
    press(&mut commands, "C-e");
    press(&mut commands, "C-c C-c");
    assert_eq!(message(&commands), "No form at point");
}

#[test]
fn test_bad_arguments_and_odd_markup() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("odd.html");
    // フォームの外の欄は出さない. 閉じていない option は無視する
    std::fs::write(
        &file,
        "<input name=a><form><select><option </select>x</form>",
    )
    .unwrap();
    let mut commands = setup();
    visit(&mut commands, file.to_str().unwrap());
    assert_eq!(text(&commands), "[]x");
    // リストでなければ, 画像は無し
    commands.eval("(set-buffer-images #f)").unwrap();
    for (code, error) in [
        ("(set-buffer-images '(1))", "(START ROWS FILE)"),
        ("(set-buffer-images '((1 2)))", "(START ROWS FILE)"),
        ("(shr--render \"\" \"\" 70 0 '(1))", "(INDEX STRING)"),
        ("(shr--render \"\" \"\" 70 0 '((1 2)))", "(INDEX STRING)"),
    ] {
        let result = commands.eval(code);
        let shown = result.unwrap_or_else(|e| e.to_string());
        assert!(shown.contains(error), "{code}: {shown}");
    }
}

#[test]
fn test_images_over_lines() {
    let root = serve();
    let mut commands = setup();
    visit(&mut commands, &format!("{root}/pictures"));
    assert_eq!(text(&commands), "acatonlyz");

    commands.host().editor().displays_images = true;
    commands.eval("(set! shr-image-rows 2)").unwrap();
    press(&mut commands, "g");
    let images: Vec<(usize, usize, String)> = commands
        .host()
        .editor()
        .current_buffer()
        .image_lines()
        .into_iter()
        .map(|(line, rows, file)| (line, rows, file.to_string()))
        .collect();
    assert_eq!(images.len(), 2, "{images:?} {}", text(&commands));
    assert!(images.iter().all(|i| i.1 == 2 && i.2.ends_with(".png")));
    for image in images {
        std::fs::remove_file(image.2).unwrap();
    }
    commands.eval("(set! shr-inhibit-images #t)").unwrap();
    press(&mut commands, "g");
    assert_eq!(
        commands
            .host()
            .editor()
            .current_buffer()
            .image_lines()
            .len(),
        0
    );
}
