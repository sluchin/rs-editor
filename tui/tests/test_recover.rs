//! `recover-this-file` の問い (一覧, `diff`, `help`) のテスト.

mod common;

use common::Fixture;
use std::fs;

/// `a.txt` と, それより新しい `#a.txt#` を作り, `a.txt` を開く.
fn setup() -> (Fixture, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, "old\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    fs::write(dir.path().join("#a.txt#"), "new\n").unwrap();
    let fx = Fixture::sized(30, 200, &[]).unwrap();
    fx.app
        .eval(&format!("(find-file {:?})", file.to_string_lossy()))
        .unwrap();
    (fx, dir)
}

/// どれかの画面に, `text` を含む行があるか.
fn shown(fx: &Fixture, text: &str) -> bool {
    fx.frames
        .lock()
        .unwrap()
        .iter()
        .any(|frame| frame.lines().iter().any(|line| line.contains(text)))
}

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

/// 単語を打って, `RET` を押すキーの並び.
fn words(words: &[&str]) -> String {
    words
        .iter()
        .map(|word| {
            let keys: Vec<String> = word.chars().map(String::from).collect();
            format!("{} RET", keys.join(" "))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn test_diff_and_help_ask_again() {
    let (fx, _dir) = setup();
    fx.feed(&words(&["maybe", "help", "diff", "yes"]));
    eval(&fx, "(call-interactively 'recover-this-file)");
    assert!(shown(&fx, "-rw"));
    assert!(shown(&fx, "Please answer"));
    assert!(shown(&fx, "to show this help message"));
    assert!(shown(&fx, "+new"));
    assert_eq!(eval(&fx, "(buffer-string)"), "\"new\\n\"");
    // 一覧のウィンドウは閉じ, 差分は残る
    assert_eq!(eval(&fx, "(length (window-list))"), "2");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"a.txt\"");
}

#[test]
fn test_no_restores_windows() {
    let (fx, _dir) = setup();
    fx.feed(&words(&["no"]));
    eval(&fx, "(call-interactively 'recover-this-file)");
    assert_eq!(eval(&fx, "(buffer-string)"), "\"old\\n\"");
    assert_eq!(eval(&fx, "(length (window-list))"), "1");
}

#[test]
fn test_nothing_to_recover() {
    let dir = tempfile::tempdir().unwrap();
    let (file, auto) = (dir.path().join("a.txt"), dir.path().join("#a.txt#"));
    let fx = Fixture::sized(30, 200, &[]).unwrap();
    let recover = || {
        eval(&fx, "(call-interactively 'recover-this-file)");
        fx.app.message()
    };
    assert!(recover().contains("not visiting a file"));
    // ファイルがあって, 自動保存のファイルが無い
    fs::write(&file, "saved\n").unwrap();
    eval(&fx, &format!("(find-file {:?})", file.to_string_lossy()));
    assert!(recover().contains("does not exist"));
    // 自動保存のファイルの方が古い
    fs::write(&auto, "auto\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    fs::write(&file, "saved\n").unwrap();
    assert!(recover().contains("not current"));
}

#[test]
fn test_recover_a_missing_file() {
    // ファイルが無くても, 自動保存のファイルから読み直せる. 変更ありになる
    let (fx, dir) = setup();
    fs::remove_file(dir.path().join("a.txt")).unwrap();
    fx.feed(&words(&["diff", "yes"]));
    eval(&fx, "(call-interactively 'recover-this-file)");
    assert!(shown(&fx, "+new"));
    assert_eq!(eval(&fx, "(buffer-string)"), "\"new\\n\"");
    assert_eq!(eval(&fx, "(buffer-modified-p)"), "#t");
}
