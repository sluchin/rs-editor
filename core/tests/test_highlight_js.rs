//! JavaScript と JSON の色付け (`core/src/highlight/js.rs`) のテスト.
//! 期待値は, Emacs の `js-mode` と `js-json-mode` の font-lock の結果 (`tests/js-highlight/expected/`).
//! 同じ入力 (`tests/js-highlight/cases/`) を, `tests/js-highlight/run.sh` で, Emacs と直に比べられる.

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
            let text = include_str!(concat!("../../tests/js-highlight/cases/", $name));
            let expected =
                include_str!(concat!("../../tests/js-highlight/expected/", $name, ".txt"));
            assert_eq!(dump($language, text), expected);
        }
    )*};
}

golden! {
    test_01_basics_js: Language::JavaScript, "01-basics.js",
    test_02_declarations_js: Language::JavaScript, "02-declarations.js",
    test_03_parameters_js: Language::JavaScript, "03-parameters.js",
    test_04_regexp_js: Language::JavaScript, "04-regexp.js",
    test_05_comments_js: Language::JavaScript, "05-comments.js",
    test_06_cpp_js: Language::JavaScript, "06-cpp.js",
    test_07_edges_js: Language::JavaScript, "07-edges.js",
    test_08_multiline_params_js: Language::JavaScript, "08-multiline-params.js",
    test_09_shebang_js: Language::JavaScript, "09-shebang.js",
    test_10_leading_regexp_js: Language::JavaScript, "10-leading-regexp.js",
    test_11_regexp_edges_js: Language::JavaScript, "11-regexp-edges.js",
    test_12_destructuring_js: Language::JavaScript, "12-destructuring.js",
    test_13_params_edges_js: Language::JavaScript, "13-params-edges.js",
    test_14_more_edges_js: Language::JavaScript, "14-more-edges.js",
    test_15_boundaries_js: Language::JavaScript, "15-boundaries.js",
    test_01_basic_json: Language::Json, "01-basic.json",
    test_02_package_json: Language::Json, "02-package.json",
    test_03_comments_json: Language::Json, "03-comments.json",
    test_04_edges_json: Language::Json, "04-edges.json",
}

#[test]
fn test_json_has_no_regexp_literals_or_shebang() {
    assert_eq!(
        kinds(Language::Json, "#!x\n[/a/]"),
        Vec::<(String, &str)>::new()
    );
    assert_eq!(
        kinds(Language::JavaScript, "x = /a/"),
        expect(&[("/a/", "string")])
    );
}

#[test]
fn test_mode_names_select_the_languages() {
    assert_eq!(
        Language::from_mode_name("js-mode"),
        Some(Language::JavaScript)
    );
    assert_eq!(
        Language::from_mode_name("js-json-mode"),
        Some(Language::Json)
    );
}

#[test]
fn test_fence_names_select_the_languages() {
    for (name, expected) in [
        ("c", Language::C),
        ("H", Language::C),
        ("c++", Language::Cpp),
        ("cpp", Language::Cpp),
        ("Rust", Language::Rust),
        ("ts", Language::TypeScript),
        ("js", Language::JavaScript),
        ("json", Language::Json),
        ("toml", Language::ConfToml),
        ("ini", Language::ConfUnix),
        ("scheme", Language::Scheme),
        ("elisp", Language::Elisp),
    ] {
        assert_eq!(Language::from_fence_name(name), Some(expected), "{name}");
    }
    assert_eq!(Language::from_fence_name("text"), None);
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
fn test_large_files_do_not_stop() {
    // 記号の境目を fancy-regex の後読みで書いていたときは, バックトラックの上限を超えて, 止まらなかった
    // (JSON は 9 万文字ほど, JavaScript は 30 万文字ほどから)
    let json: String = (0..5000)
        .map(|i| format!("  \"k{i}\": [1, 2, \"v{i}\", true],\n"))
        .collect();
    assert!(finishes(Language::Json, json));
    let js: String = (0..6000)
        .map(|i| format!("// c {i}\nfunction f{i}(a) {{ const s = 'x{i}'; return a + {i}; }}\n"))
        .collect();
    assert!(finishes(Language::JavaScript, js));
}
