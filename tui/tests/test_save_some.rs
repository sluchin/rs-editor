//! `C-x s` (`save-some-buffers`) の問いの答えと, dired の確認のキーのテスト.

mod common;

use common::Fixture;
use std::path::PathBuf;

/// `a.txt` (old) を開き, 本文の先頭に `new ` を足して, `*scratch*` に切り替える.
fn setup(name: &str) -> (Fixture, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rseditor-save-some-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.txt");
    std::fs::write(&file, "old\n").unwrap();
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    fx.app
        .eval(&format!("(find-file {:?})", file.to_string_lossy()))
        .unwrap();
    fx.app
        .eval("(begin (insert \"new \") (switch-to-buffer \"*scratch*\"))")
        .unwrap();
    (fx, file)
}

/// `C-x s` を押して, 問いに `keys` で答える.
fn save_some(fx: &mut Fixture, keys: &str) {
    fx.feed(keys);
    fx.press("C-x s");
}

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

fn read(file: &PathBuf) -> String {
    std::fs::read_to_string(file).unwrap()
}

/// どれかの画面に, `text` を含む行があるか.
fn shown(fx: &Fixture, text: &str) -> bool {
    fx.frames
        .lock()
        .unwrap()
        .iter()
        .any(|frame| frame.lines().iter().any(|line| line.contains(text)))
}

#[test]
fn test_view_keys_ask_again() {
    // C-r は本文, d は差分, C-h は説明を見せて, 聞き直す. 終わると, ウィンドウは元に戻る
    for (key, text) in [
        ("C-r", "new old"),
        ("d", "+new old"),
        ("C-h", "DEL or n to skip"),
    ] {
        let (mut fx, file) = setup(key);
        save_some(&mut fx, &format!("{key} C-M-v y"));
        assert!(shown(&fx, text), "{key}");
        assert_eq!(read(&file), "new old\n");
        assert_eq!(eval(&fx, "(length (window-list))"), "1");
        assert_eq!(eval(&fx, "(buffer-name)"), "\"*scratch*\"");
    }
}

#[test]
fn test_view_and_quit() {
    // C-f は, バッファに切り替えて, 保存せずに終える
    let (mut fx, file) = setup("quit");
    save_some(&mut fx, "d C-f");
    assert_eq!(read(&file), "old\n");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"a.txt\"");
    assert_eq!(eval(&fx, "(length (window-list))"), "1");
}

#[test]
fn test_quit_restores_windows() {
    // C-g でやめても, ウィンドウは元に戻る
    let (mut fx, file) = setup("abort");
    save_some(&mut fx, "C-r C-g");
    assert_eq!(read(&file), "old\n");
    assert_eq!(eval(&fx, "(length (window-list))"), "1");
}

#[test]
fn test_prompt_and_renamed_buffer() {
    let (mut fx, file) = setup("prompt");
    eval(
        &fx,
        "(with-current-buffer \"a.txt\" (rename-buffer \"memo\"))",
    );
    save_some(&mut fx, "n");
    assert_eq!(read(&file), "old\n");
    assert!(shown(&fx, "(buffer memo)"));
}

#[test]
fn test_diff_buffer_with_file() {
    let (fx, _file) = setup("diff");
    let text = "(with-current-buffer \"*Diff*\" (buffer-substring (point-min) (point-max)))";
    eval(&fx, "(diff-buffer-with-file \"a.txt\")");
    assert!(eval(&fx, text).contains("+new old"));
    // 違いが無いときと, ファイルの無いバッファ
    eval(
        &fx,
        "(with-current-buffer \"a.txt\" (save-buffer) (diff-buffer-with-file))",
    );
    assert_eq!(eval(&fx, text), "\"No differences found\\n\"");
    assert!(fx.app.eval("(diff-buffer-with-file)").is_err());
}

#[test]
fn test_dired_query_accepts_space_and_delete() {
    // 名前の置き換えの確認は, SPC で実行し, DEL で飛ばす
    let dir = std::env::temp_dir().join("rseditor-save-some-query");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("x1"), "").unwrap();
    std::fs::write(dir.join("x2"), "").unwrap();
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, &format!("(dired {:?})", dir.to_string_lossy()));
    eval(
        &fx,
        "(begin (dired-goto-file \"x1\") (dired-mark) (dired-mark))",
    );
    fx.feed("SPC DEL");
    eval(&fx, "(dired-do-rename-regexp \"x\" \"y\")");
    assert!(dir.join("y1").exists());
    assert!(dir.join("x2").exists());
}
