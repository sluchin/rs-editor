//! compose-mail (`lisp/message.scm`) のテスト. メールは送らず, 偽の sendmail が受け取る.
#![cfg(unix)]

#[path = "common/loop.rs"]
mod screen;
use screen::{answer, message, name, press, setup, text};

use std::process::Command;

/// 引数と入力を `log` に書く偽の sendmail を作る.
fn program(path: &std::path::Path, body: &str) {
    let made = Command::new("sh")
        .args([
            "-c",
            "printf '#!/bin/sh\\n%s\\n' \"$1\" > \"$2\" && chmod +x \"$2\"",
            "sh",
        ])
        .args([body, path.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(made.success());
}

#[test]
fn test_compose_and_send() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    let sendmail = dir.path().join("send mail");
    program(
        &sendmail,
        &format!("echo \"$@\" > {0}; cat >> {0}", log.display()),
    );
    let mut commands = setup();
    commands
        .eval("(set! user-mail-address \"me@example.com\")")
        .unwrap();
    commands
        .eval(&format!(
            "(set! sendmail-program \"{}\")",
            sendmail.display()
        ))
        .unwrap();

    press(&mut commands, "C-x m");
    assert_eq!(name(&commands), "*unsent mail*");
    assert_eq!(
        text(&commands),
        "To: \nSubject: \nFrom: me@example.com\n--text follows this line--\n"
    );
    assert_eq!(commands.host().editor().current_buffer().point(), 4);
    press(&mut commands, "C-c C-c");
    assert_eq!(message(&commands), "No recipient");

    commands.eval("(insert \"you@example.com\")").unwrap();
    press(&mut commands, "C-c C-f C-s");
    commands
        .eval("(insert \"こんにちは、世界のみなさん\")")
        .unwrap();
    press(&mut commands, "C-c C-f C-c");
    assert!(text(&commands).contains("\nCc: \n--text"));
    press(&mut commands, "C-c C-f C-t C-c C-b");
    commands.eval("(insert \"body\")").unwrap();
    press(&mut commands, "C-c C-s");
    assert_eq!(message(&commands), "Sending...done");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "-t -oi\nTo: you@example.com\n\
         Subject: =?UTF-8?B?44GT44KT44Gr44Gh44Gv44CB5LiW55WM44Gu44G/?=\n \
         =?UTF-8?B?44Gq44GV44KT?=\n\
         From: me@example.com\nMIME-Version: 1.0\n\
         Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: 8bit\n\nbody\n"
    );
    press(&mut commands, "C-c C-c");
    assert_ne!(name(&commands), "*unsent mail*");
}

#[test]
fn test_draft_errors_and_kill() {
    let dir = tempfile::tempdir().unwrap();
    let sendmail = dir.path().join("sendmail");
    program(&sendmail, "echo refused; exit 1");
    let mut commands = setup();
    commands.eval("(set! user-mail-address \"\")").unwrap();
    commands
        .eval(&format!(
            "(set! sendmail-program \"{}\")",
            sendmail.display()
        ))
        .unwrap();

    commands.eval("(compose-mail \"a@example.com\")").unwrap();
    assert_eq!(
        text(&commands),
        "To: a@example.com\nSubject: \n--text follows this line--\n"
    );
    commands.eval("(insert \"plain\")").unwrap();
    press(&mut commands, "C-c C-c");
    assert_eq!(message(&commands), "Sending failed: refused");
    assert_eq!(name(&commands), "*unsent mail*");

    // 書きかけがあれば, 消す前に聞く
    answer(&commands, &["n"]);
    commands.execute("compose-mail");
    assert!(text(&commands).contains("plain"));
    answer(&commands, &["y"]);
    commands
        .eval("(compose-mail \"b@example.com\" \"hi\")")
        .unwrap();
    assert_eq!(
        text(&commands),
        "To: b@example.com\nSubject: hi\n--text follows this line--\n"
    );

    commands.eval("(insert \"x\")").unwrap();
    answer(&commands, &["n"]);
    press(&mut commands, "C-c C-k");
    assert_eq!(name(&commands), "*unsent mail*");
    answer(&commands, &["y"]);
    press(&mut commands, "C-c C-k");
    assert_ne!(name(&commands), "*unsent mail*");

    press(&mut commands, "C-x 4 m");
    assert_eq!(name(&commands), "*unsent mail*");
    commands.eval("(erase-buffer)").unwrap();
    press(&mut commands, "C-c C-s");
    assert_eq!(message(&commands), "The header separator line is missing");
}
