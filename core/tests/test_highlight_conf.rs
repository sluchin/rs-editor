//! 設定ファイルの色付け (`core/src/highlight/conf.rs`) のテスト.
//! 期待値は, Emacs の `conf-unix-mode` と `conf-toml-mode` の font-lock の結果 (`tests/conf-highlight/expected/`).
//! 同じ入力 (`tests/conf-highlight/cases/`) を, `tests/conf-highlight/run.sh` で, Emacs と直に比べられる.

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

/// 本文の色付けを, (文字列, 種類の名前) の並びにする.
fn kinds(language: Language, text: &str) -> Vec<(String, &'static str)> {
    let chars: Vec<char> = text.chars().collect();
    tokenize(language, text)
        .iter()
        .map(|s| {
            (
                chars[s.start..s.end].iter().collect::<String>(),
                s.kind.name(),
            )
        })
        .collect()
}

/// `(文字列, 種類)` の並びを作る.
fn expect(items: &[(&str, &'static str)]) -> Vec<(String, &'static str)> {
    items.iter().map(|(t, k)| (t.to_string(), *k)).collect()
}

/// 試験の入力と, Emacs の出力を, 同じ名前で比べる.
macro_rules! golden {
    ($($test:ident: $language:expr, $name:literal,)*) => {$(
        #[test]
        fn $test() {
            let text = include_str!(concat!("../../tests/conf-highlight/cases/", $name));
            let expected =
                include_str!(concat!("../../tests/conf-highlight/expected/", $name, ".txt"));
            assert_eq!(dump($language, text), expected);
        }
    )*};
}

golden! {
    test_gitmodules: Language::ConfUnix, "01-gitmodules.conf",
    test_unix_edges: Language::ConfUnix, "02-edges.conf",
    test_cargo_toml: Language::ConfToml, "01-cargo.toml",
    test_cargo_lock: Language::ConfToml, "02-cargo-lock.toml",
    test_toml_edges: Language::ConfToml, "03-edges.toml",
    test_array_stops_sections: Language::ConfToml, "04-array-stops-sections.toml",
    test_unterminated: Language::ConfToml, "05-unterminated.toml",
    test_comments_and_keys: Language::ConfToml, "06-comments-and-keys.toml",
    test_brackets: Language::ConfToml, "07-brackets.toml",
}

#[test]
fn test_mode_names() {
    assert_eq!(
        Language::from_mode_name("conf-unix-mode"),
        Some(Language::ConfUnix)
    );
    assert_eq!(
        Language::from_mode_name("conf-toml-mode"),
        Some(Language::ConfToml)
    );
    assert!(Language::ConfUnix.spec().is_none());
    assert!(Language::ConfToml.spec().is_none());
    assert_eq!(kinds(Language::ConfToml, ""), expect(&[]));
}

#[test]
fn test_a_trailing_backslash_and_an_open_string_end_the_text() {
    assert_eq!(
        kinds(Language::ConfUnix, "a = \\"),
        expect(&[("a", "variable-name")])
    );
    assert_eq!(
        kinds(Language::ConfToml, "a = \"b\\"),
        expect(&[("a", "variable-name"), ("\"b\\", "string")])
    );
}
