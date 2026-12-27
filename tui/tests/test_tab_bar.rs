//! タブのコマンド (`C-x t ...`) の試験.

mod common;

use common::Fixture;

/// タブの名前の並びと, 今のタブの位置.
fn tabs(fx: &Fixture) -> String {
    fx.app
        .eval("(list (tab-bar--names) tab-bar--current)")
        .unwrap()
}

#[test]
fn test_tab_commands() {
    let mut fx = Fixture::new();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "a").unwrap();
    let file = file.to_str().unwrap();
    let dir = dir.path().to_str().unwrap();
    fx.press("C-x t u");
    assert_eq!(fx.app.message(), "No more closed tabs to undo");
    fx.app
        .eval(&format!("(find-file-other-tab \"{file}\")"))
        .unwrap();
    assert_eq!(
        tabs(&fx),
        "((\"scratch\" \"a.txt\") 1)".replace("scratch", "*scratch*")
    );
    // 閉じたタブを戻す
    fx.press("C-x t 0");
    assert_eq!(tabs(&fx), "((\"*scratch*\") 0)");
    fx.press("C-x t u");
    assert_eq!(tabs(&fx), "((\"*scratch*\" \"a.txt\") 1)");
    assert_eq!(fx.text(), "a");
    // 写し, 移し, 新しいタブ
    fx.press("C-x t n");
    assert_eq!(tabs(&fx), "((\"*scratch*\" \"a.txt\" \"a.txt\") 2)");
    fx.press("C-x t M");
    assert_eq!(fx.app.eval("tab-bar--current").unwrap(), "0");
    fx.press("C-u - 1 C-x t M");
    assert_eq!(fx.app.eval("tab-bar--current").unwrap(), "2");
    fx.press("C-u 2 C-x t N");
    assert_eq!(fx.app.eval("tab-bar--current").unwrap(), "1");
    // ほかを閉じると, 全て戻せる
    fx.press("C-x t 1");
    assert_eq!(fx.app.eval("(length tab-bar--closed)").unwrap(), "3");
    fx.press("C-x t u C-x t u C-x t u");
    assert_eq!(fx.app.eval("(length tab-bar--tabs)").unwrap(), "4");
    fx.press("C-x t 1");
    fx.app
        .eval(&format!("(find-file-read-only-other-tab \"{file}\")"))
        .unwrap();
    assert_eq!(fx.app.eval("(buffer-read-only)").unwrap(), "#t");
    fx.app
        .eval(&format!("(dired-other-tab \"{dir}\")"))
        .unwrap();
    assert_eq!(
        fx.app.eval("(dired--default-directory)").unwrap(),
        format!("\"{dir}/\"")
    );
    // キーで呼ぶと, 名前を聞く
    fx.feed("RET");
    fx.press("C-x t 1 C-x t b");
    fx.feed(&format!(
        "C-a C-k {} RET",
        file.chars().map(String::from).collect::<Vec<_>>().join(" ")
    ));
    fx.press("C-x t f");
    assert_eq!(fx.text(), "a");
    fx.press("C-x t 1");
    fx.feed("RET");
    fx.press("C-x t C-r");
    fx.feed("RET");
    fx.press("C-x t d");
    assert!(
        fx.app
            .eval("(length tab-bar--tabs)")
            .unwrap()
            .parse::<u32>()
            .unwrap()
            >= 2
    );
}
