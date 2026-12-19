//! HTML の色付け (`core/src/highlight/html.rs`) のテスト.
//! 期待値は, Emacs の `mhtml-mode` の font-lock の結果 (`tests/html-highlight/expected/`).
//! 同じ入力 (`tests/html-highlight/cases/`) を, `tests/html-highlight/run.sh` で, Emacs と直に比べられる.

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
            let text = include_str!(concat!("../../tests/html-highlight/cases/", $name));
            let expected =
                include_str!(concat!("../../tests/html-highlight/expected/", $name, ".txt"));
            assert_eq!(dump($language, text), expected);
        }
    )*};
}

golden! {
    test_01_basics_html: Language::Html, "01-basics.html",
    test_02_edges_html: Language::Html, "02-edges.html",
    test_03_embedded_html: Language::Html, "03-embedded.html",
    test_04_tags_html: Language::Html, "04-tags.html",
    test_06_generic_html: Language::Html, "06-generic.html",
    test_05_nested_html: Language::Html, "05-nested.html",
}
