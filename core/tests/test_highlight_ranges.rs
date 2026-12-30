//! 正規表現の規則を当てる範囲 (`tokenize_incremental` の `ranges`) のテスト.

use rseditor_core::highlight::{tokenize, tokenize_incremental, Language, Span, TokenKind};

/// 範囲を指定して, 字句に分けます (前回の結果は無し).
fn tokenize_in(language: Language, text: &str, ranges: &[(usize, usize)]) -> Vec<Span> {
    tokenize_incremental(language, text, 0, None, Some(ranges)).0
}

/// 比較試験のケースのファイルと, その言語.
fn cases() -> Vec<(String, Language)> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests");
    let mut cases = Vec::new();
    for dir in [
        "conf-highlight",
        "css-highlight",
        "html-highlight",
        "js-highlight",
        "rust-highlight",
        "ts-highlight",
    ] {
        let Ok(entries) = std::fs::read_dir(format!("{root}/{dir}/cases")) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let language = match path.extension().and_then(|e| e.to_str()) {
                Some("toml") => Language::ConfToml,
                Some("conf") => Language::ConfUnix,
                Some("css") => Language::Css,
                Some("html") => Language::Html,
                Some("js") => Language::JavaScript,
                Some("json") => Language::Json,
                Some("rs") => Language::Rust,
                Some("ts") => Language::TypeScript,
                _ => continue,
            };
            cases.push((std::fs::read_to_string(&path).unwrap(), language));
        }
    }
    cases
}

/// 行の始まりの位置 (文字の位置. 最後は本文の長さ).
fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, c) in text.chars().enumerate() {
        if c == '\n' {
            starts.push(i + 1);
        }
    }
    let len = text.chars().count();
    if *starts.last().unwrap() != len {
        starts.push(len);
    }
    starts
}

#[test]
fn test_a_range_over_the_whole_text_matches_the_full_result() {
    let cases = cases();
    assert!(cases.len() > 40);
    for (text, language) in cases {
        let len = text.chars().count();
        assert_eq!(
            tokenize_in(language, &text, &[(0, len)]),
            tokenize(language, &text),
            "{language:?}"
        );
    }
}

#[test]
fn test_outside_the_ranges_only_the_syntax_is_colored() {
    // 1 行目と 3 行目は範囲の外. コメントと文字列だけに色が付き, キーワードには付かない
    let text = "const a = 'x'; // c\nconst b = 1;\nconst c = \"y\";\n";
    let starts = line_starts(text);
    let spans = tokenize_in(Language::JavaScript, text, &[(starts[1], starts[2])]);
    let chars: Vec<char> = text.chars().collect();
    let got: Vec<(String, &str)> = spans
        .iter()
        .map(|s| (chars[s.start..s.end].iter().collect(), s.kind.name()))
        .collect();
    let expect = |items: &[(&str, &'static str)]| -> Vec<(String, &'static str)> {
        items.iter().map(|(t, k)| (t.to_string(), *k)).collect()
    };
    assert_eq!(
        got,
        expect(&[
            ("'x'", "string"),
            ("// c", "comment"),
            ("const", "keyword"),
            ("b", "variable-name"),
            ("\"y\"", "string"),
        ])
    );
}

#[test]
fn test_ranges_of_single_line_constructs_match_the_full_result_inside() {
    // 規則が改行をまたがない本文なら, 範囲の中の色は, 全体に当てた色と同じ
    let mut text = String::new();
    for i in 0..60 {
        text.push_str(&format!(
            "/* c {i} */ function f{i}(a, b) {{ const s = 'x{i}'; return new Foo.Bar(a); }}\n"
        ));
    }
    let starts = line_starts(&text);
    let full = tokenize(Language::JavaScript, &text);
    let ranges = [
        (starts[3], starts[10]),
        (starts[20], starts[21]),
        (starts[50], starts[60]),
    ];
    let spans = tokenize_in(Language::JavaScript, &text, &ranges);
    for &(from, to) in &ranges {
        let inside = |spans: &[Span]| -> Vec<Span> {
            spans
                .iter()
                .copied()
                .filter(|s| from <= s.start && s.end <= to)
                .collect()
        };
        assert_eq!(inside(&spans), inside(&full));
    }
    // 範囲の外は, コメントと文字列だけ
    assert!(spans
        .iter()
        .filter(|s| !ranges.iter().any(|&(f, t)| f <= s.start && s.end <= t))
        .all(|s| matches!(
            s.kind,
            TokenKind::Comment | TokenKind::CommentDelimiter | TokenKind::String
        )));
}

#[test]
fn test_ranges_in_html_paint_embedded_parts_whole() {
    // 埋め込みの言語は, 範囲と重なれば, 部分の全体を読む (範囲の前から続くコメントも, 正しく読む)
    let text = "<p>a</p>\n<script>\n/* long\ncomment */ var x = 1;\n</script>\n<p>b</p>\n";
    let starts = line_starts(text);
    let full = tokenize(Language::Html, text);
    let spans = tokenize_in(Language::Html, text, &[(starts[3], starts[4])]);
    let inside = |spans: &[Span]| -> Vec<Span> {
        spans
            .iter()
            .copied()
            .filter(|s| starts[3] <= s.start && s.end <= starts[4])
            .collect()
    };
    assert_eq!(inside(&spans), inside(&full));
    // 範囲の外の HTML の部分 (`<p>` のタグの名前) には, 色が付かない
    assert!(!spans
        .iter()
        .any(|s| s.kind == TokenKind::FunctionName && s.start < starts[1]));
}
