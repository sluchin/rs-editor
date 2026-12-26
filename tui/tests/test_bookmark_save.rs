//! `bookmark-save-flag` (ブックマークをいつ保存するか) の試験.

mod common;

use common::Fixture;

/// `flag` の設定で, ブックマークを 2 つ付ける. 返すのは, エディタと保存先.
fn marked(dir: &std::path::Path, flag: &str) -> (Fixture, std::path::PathBuf) {
    let file = dir.join("a.txt");
    std::fs::write(&file, "text\n").unwrap();
    let saved = dir.join(format!("bookmarks{}", flag.trim_start_matches('#')));
    let fx = Fixture::sized(30, 200, &[file.display().to_string()]).unwrap();
    fx.app
        .eval(&format!(
            "(begin (set! bookmark-default-file \"{}\") (set! bookmark-save-flag {flag}) (bookmark-set \"one\"))",
            saved.display()
        ))
        .unwrap();
    (fx, saved)
}

#[test]
fn test_bookmark_save_flag() {
    let dir = tempfile::tempdir().unwrap();
    // 数値は, その回数だけ変えたら保存する
    let (fx, saved) = marked(dir.path(), "2");
    assert!(!saved.exists());
    fx.app.eval("(bookmark-set \"two\")").unwrap();
    assert!(saved.exists());
    // #t と数値は, 終わるときに残りを保存する. #f は保存しない
    for (flag, exists) in [("#t", true), ("5", true), ("#f", false)] {
        let (mut fx, saved) = marked(dir.path(), flag);
        assert!(!saved.exists(), "{flag}");
        fx.press("C-x C-c");
        assert!(fx.app.quit());
        assert_eq!(saved.exists(), exists, "{flag}");
    }
}
