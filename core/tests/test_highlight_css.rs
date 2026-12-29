//! CSS の色付け (`core/src/highlight/css.rs`) のテスト.
//! 期待値は, Emacs の `css-mode` の font-lock の結果 (`tests/css-highlight/expected/`).
//! 同じ入力 (`tests/css-highlight/cases/`) を, `tests/css-highlight/run.sh` で, Emacs と直に比べられる.

use rseditor_core::highlight::{tokenize, Language};

/// 範囲を, Emacs の出力 (`dump.el`) と同じ形 (始まりと終わりは 1 から数える. タブ区切り) にする.
/// Emacs は, 範囲に改行を含めないので, 改行を含む範囲 (複数行の文字列) は, 行ごとに分ける.
fn dump(language: Language, text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut lines: Vec<(usize, usize, &str)> = Vec::new();
    for span in tokenize(language, text) {
        let mut start = span.start;
        for part in chars[span.start..span.end].split(|&c| c == '\n') {
            if !part.is_empty() {
                lines.push((start, start + part.len(), span.kind.name()));
            }
            start += part.len() + 1;
        }
    }
    lines
        .iter()
        .map(|(s, e, k)| format!("{}\t{}\t{}\n", s + 1, e + 1, k))
        .collect()
}

/// 試験の入力と, Emacs の出力を, 同じ名前で比べる.
macro_rules! golden {
    ($($test:ident: $language:expr, $name:literal,)*) => {$(
        #[test]
        fn $test() {
            let text = include_str!(concat!("../../tests/css-highlight/cases/", $name));
            let expected =
                include_str!(concat!("../../tests/css-highlight/expected/", $name, ".txt"));
            assert_eq!(dump($language, text), expected);
        }
    )*};
}

golden! {
    test_01_basics_css: Language::Css, "01-basics.css",
    test_02_selectors_css: Language::Css, "02-selectors.css",
    test_03_properties_css: Language::Css, "03-properties.css",
    test_04_strings_comments_css: Language::Css, "04-strings-comments.css",
    test_05_edges_css: Language::Css, "05-edges.css",
    test_06_variables_css: Language::Css, "06-variables.css",
    test_07_url_escapes_css: Language::Css, "07-url-escapes.css",
}

/// 大きな本文でも, 60 秒の内に色付けが終わるか (止まったときに, テストが待ち続けないように, 別のスレッドで動かす).
fn finishes(language: Language, text: String) -> bool {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tokenize(language, &text);
        let _ = done.send(());
    });
    wait.recv_timeout(std::time::Duration::from_secs(60))
        .is_ok()
}

#[test]
fn test_a_large_file_does_not_stop() {
    // `--変数` の前の文字を fancy-regex の後読みで確かめていたときは, この本文 (76 万文字) で止まらなかった
    let css: String = (0..15000)
        .map(|i| format!("/* c {i} */\n.a{i} {{ color: red; margin: {i}px; }}\n"))
        .collect();
    assert!(finishes(Language::Css, css));
}
