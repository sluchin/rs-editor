//! `desktop-save-mode` (開いていたバッファを, 次の起動で戻す) の試験.

mod common;

use common::Fixture;
use rseditor_core::startup::Options;

/// `user-emacs-directory` を `dir` にする.
fn use_directory(fx: &mut Fixture, dir: &std::path::Path) {
    fx.app
        .eval(&format!(
            "(set! user-emacs-directory \"{}/\")",
            dir.display()
        ))
        .unwrap();
}

/// 単語を打って, `RET` を押すキーの並び.
fn word(word: &str) -> String {
    let keys: Vec<String> = word.chars().map(String::from).collect();
    format!("{} RET", keys.join(" "))
}

/// 今のバッファの名前とポイント.
fn here(fx: &Fixture) -> String {
    fx.app.eval("(list (buffer-name) (point))").unwrap()
}

#[test]
fn test_save_and_restore() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let one = work.path().join("one.txt");
    let two = work.path().join("two.txt");
    std::fs::write(&one, "first file\n").unwrap();
    std::fs::write(&two, "second file\n").unwrap();
    let desktop = home.path().join(".rseditor.desktop");

    let mut fx = Fixture::sized(30, 200, &[]).unwrap();
    use_directory(&mut fx, home.path());
    fx.app.eval("(desktop-save-mode 1)").unwrap();
    fx.app
        .open_files(&[
            one.display().to_string(),
            two.display().to_string(),
            work.path().display().to_string(),
        ])
        .unwrap();
    fx.app
        .eval("(begin (switch-to-buffer \"one.txt\") (goto-char 4))")
        .unwrap();
    // 保存したファイルが無いときは, 終わる前に聞く
    fx.feed("n");
    fx.press("C-x C-c");
    assert!(fx.app.quit());
    assert!(!desktop.exists());
    fx.feed("y");
    fx.press("C-x C-c");
    assert!(desktop.exists());

    let mut fx = Fixture::sized(30, 200, &[]).unwrap();
    use_directory(&mut fx, home.path());
    fx.app.eval("(desktop-save-mode 1)").unwrap();
    std::fs::remove_file(&two).unwrap();
    fx.app.restore_desktop(&Options::default());
    assert_eq!(
        fx.app.message(),
        "Desktop: 2 buffers restored, 1 failed to restore."
    );
    assert_eq!(here(&fx), "(\"one.txt\" 4)");
    // 2 回目からは, 聞かずに保存する
    fx.press("C-x C-c");
    assert!(fx.app.quit());
    let saved = std::fs::read_to_string(&desktop).unwrap();
    assert!(!saved.contains("two.txt"), "{saved}");
}

#[test]
fn test_no_desktop_and_commands() {
    let home = tempfile::tempdir().unwrap();
    let other = home.path().join("sub");
    let file = home.path().join("kept.txt");
    std::fs::write(&file, "kept\n").unwrap();

    let mut fx = Fixture::sized(30, 200, &[]).unwrap();
    use_directory(&mut fx, home.path());
    fx.app.open_files(&[file.display().to_string()]).unwrap();
    fx.app.eval("(desktop-read)").unwrap();
    assert_eq!(fx.app.message(), "No desktop file.");
    // M-x desktop-save は, ディレクトリを聞く (無ければ作る)
    fx.feed(&format!("{} C-a C-k", word("desktop-save")));
    fx.feed(&word(&other.display().to_string()));
    fx.press("M-x");
    assert!(other.join(".rseditor.desktop").exists());
    assert!(fx.app.message().starts_with("Desktop saved in "));
    // desktop-clear のあとで読み直すと, 戻る
    fx.app.eval("(desktop-clear)").unwrap();
    assert_eq!(fx.app.eval("(get-buffer \"kept.txt\")").unwrap(), "#f");
    fx.app
        .eval(&format!("(desktop-read \"{}\")", other.display()))
        .unwrap();
    assert_eq!(fx.app.message(), "Desktop: 1 buffer restored.");
    assert_eq!(here(&fx), "(\"kept.txt\" 1)");
    fx.app.eval("(desktop-remove)").unwrap();
    assert!(!other.join(".rseditor.desktop").exists());
    fx.app.eval("(desktop-remove)").unwrap();

    // --no-desktop は戻さず, モードも切る (終わるときに聞かない)
    fx.app.eval("(desktop-save-mode 1)").unwrap();
    fx.app.restore_desktop(&Options {
        no_desktop: true,
        ..Options::default()
    });
    fx.press("C-x C-c");
    assert!(fx.app.quit());
    // 壊れたファイルは, 失敗を出す
    std::fs::write(home.path().join(".rseditor.desktop"), "(").unwrap();
    fx.app.eval("(desktop-save-mode 1)").unwrap();
    fx.app.restore_desktop(&Options::default());
    let message = fx.app.message();
    assert!(
        message.starts_with("Desktop: ") && !message.contains("restored"),
        "{message}"
    );
}

/// ウィンドウの分け方と, それぞれのバッファ.
const WINDOWS: &str = "(window-state-get)";

#[test]
fn test_save_and_restore_the_windows() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let one = work.path().join("one.txt");
    std::fs::write(&one, "first file\n").unwrap();

    let mut fx = Fixture::sized(30, 200, &[one.display().to_string()]).unwrap();
    use_directory(&mut fx, home.path());
    fx.press("C-x 2 C-x o C-x 3");
    fx.app.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    let before = fx.app.eval(WINDOWS).unwrap();
    fx.app.eval("(desktop-save user-emacs-directory)").unwrap();

    let mut fx = Fixture::sized(30, 200, &[]).unwrap();
    use_directory(&mut fx, home.path());
    fx.app.eval("(desktop-read)").unwrap();
    assert_eq!(fx.app.eval(WINDOWS).unwrap(), before);
    // 無いバッファのウィンドウは, 今のバッファを出す
    fx.app
        .eval("(window-state-put '(right 0.5 (window \"none\" #f) (window \"*scratch*\" #t)))")
        .unwrap();
    assert_eq!(fx.app.eval("(length (window-screen-list))").unwrap(), "2");
    for invalid in ["1", "'(window)", "'(left 0.5 1 2)"] {
        assert!(fx
            .app
            .eval(&format!("(window-state-put {invalid})"))
            .is_err());
    }
}
