//! シンタックスハイライトの増分の再解析 (CSS. `core/src/highlight/css.rs`) のテスト.
//!
//! `Buffer::token_spans` が, 書き換えた所から先だけ読み直した結果を, 常に全体を読み直した結果
//! (`tokenize`) と比べて確かめる (`core/tests/test_highlight_incremental.rs` の C 版と同じ作り).

use rseditor_core::buffer::Buffer;
use rseditor_core::highlight::{tokenize, Span};

/// 比べやすいように, 始まりの位置, 終わりの位置, 種類の名前の並びにする.
fn canon(mut spans: Vec<Span>) -> Vec<(usize, usize, &'static str)> {
    spans.sort_by_key(|s| (s.start, s.end));
    spans
        .into_iter()
        .map(|s| (s.start, s.end, s.kind.name()))
        .collect()
}

/// CSS のバッファを作ります.
fn css_buffer(text: &str) -> Buffer {
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_mode_name("css-mode");
    b
}

/// `b.token_spans()` (増分) が, 全体を読み直した結果と同じかを確かめる.
fn assert_matches_full_reparse(b: &Buffer) {
    let incremental = canon((*b.token_spans()).clone());
    let full = canon(tokenize(b.highlight_language().unwrap(), &b.text()));
    assert_eq!(incremental, full);
}

/// コメント, 文字列, セレクタ, プロパティ, 変数を含む, 複数行の CSS (規則の数を `n` にする).
fn sample(n: usize) -> String {
    let mut text = String::new();
    for i in 0..n {
        text.push_str(&format!(
            "/* rule {i} */\n.cls{i}, #id{i} {{\n  color: red;\n  --my-var{i}: {i}px;\n  content: \"item {i}\";\n  background: url(image{i}.png) !important;\n}}\n\n"
        ));
    }
    text
}

#[test]
fn test_matches_full_reparse_after_edits_at_various_positions() {
    let text = sample(200);
    let mut b = css_buffer(&text);
    let _ = b.token_spans();

    b.insert_at(10, "X").unwrap();
    assert_matches_full_reparse(&b);

    let mid = b.text().len() / 2;
    b.insert_at(mid, " /* mid */ ").unwrap();
    assert_matches_full_reparse(&b);

    let near_end = b.text().chars().count() - 5;
    b.insert_at(near_end, "Y").unwrap();
    assert_matches_full_reparse(&b);

    b.delete_region(0, 5).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_reused_prefix_is_the_same_arc_allocation_when_unchanged() {
    let b = css_buffer(&sample(5));
    let first = b.token_spans();
    let again = b.token_spans();
    assert!(std::sync::Arc::ptr_eq(&first, &again));
}

#[test]
fn test_editing_inside_a_long_block_comment_matches_full_reparse() {
    let mut body = String::from("/*\n");
    for i in 0..300 {
        body.push_str(&format!("line {i} of the comment\n"));
    }
    body.push_str("*/\n.cls { color: red; }\n");
    let mut b = css_buffer(&body);
    let _ = b.token_spans();

    let pos = body.find("line 150").unwrap();
    b.insert_at(pos + 4, "EDITED ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_opening_a_comment_before_existing_code_matches_full_reparse() {
    let mut b = css_buffer(&sample(50));
    let pos = b.text().find(".cls40").unwrap();
    b.insert_at(pos, "/* ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_removing_a_comment_close_matches_full_reparse() {
    let text = "/* a */ .x { color: red; }\n/* b */ .y { color: blue; }\n";
    let mut b = css_buffer(text);
    let _ = b.token_spans();
    let close = text.find("*/").unwrap();
    b.delete_region(close, close + 2).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_a_selector_spanning_multiple_lines_matches_full_reparse() {
    // セレクタは, `,` やブレースの前で改行をまたげる (規則は, まだ全体を読み直す)
    let text = ".a,\n.b,\n.c\n{\n  color: red;\n}\n.d { color: blue; }\n";
    let mut b = css_buffer(text);
    let _ = b.token_spans();
    let pos = text.find(".d").unwrap();
    b.insert_at(pos, "EDITED_").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_an_important_spanning_lines_matches_full_reparse() {
    // `!important` は, `!` と `important` の間で改行をまたげる
    let text = ".a {\n  color: red !\nimportant;\n}\n.b { color: blue; }\n";
    let mut b = css_buffer(text);
    let _ = b.token_spans();
    let pos = text.find(".b").unwrap();
    b.insert_at(pos, "EDITED_").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_several_edits_between_token_spans_calls_use_the_leftmost_position() {
    let mut b = css_buffer(&sample(100));
    let _ = b.token_spans();
    let far = b.text().chars().count() - 10;
    b.insert_at(far, "Z").unwrap();
    b.insert_at(10, "W").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_switching_the_major_mode_recomputes_from_scratch() {
    let mut b = css_buffer(".x { color: red; } /* c */\n");
    let _ = b.token_spans();
    b.set_mode_name("text-mode");
    assert!(b.token_spans().is_empty());
    b.set_mode_name("css-mode");
    assert_matches_full_reparse(&b);
}

#[test]
fn test_random_edits_match_full_reparse() {
    let mut b = css_buffer(&sample(80));
    let _ = b.token_spans();
    let mut seed: u64 = 0xD1B54A32D192ED03;
    let inserts = [
        "X",
        "/*",
        "*/",
        "\"",
        "'",
        "\n",
        "{",
        "}",
        ";",
        ":",
        "!important",
        "url(",
        ")",
        "--v",
        " ",
    ];
    for _ in 0..300 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let len = b.text().chars().count();
        let pos = (seed >> 33) as usize % (len + 1);
        if (seed >> 20).is_multiple_of(4) && pos < len {
            b.delete_region(pos, pos + 1).unwrap();
        } else {
            b.insert_at(pos, inserts[(seed >> 16) as usize % inserts.len()])
                .unwrap();
        }
        assert_matches_full_reparse(&b);
    }
}

#[test]
fn test_closing_a_url_on_a_later_line_matches_full_reparse() {
    // `url(` の正規表現は, `(` と `)` の間の改行も許す. 前の行の `url(abc` が, 後ろの行の `)` で閉じる
    let text = "x { y: url(abc\nz; }\n";
    let mut b = css_buffer(text);
    let _ = b.token_spans();
    b.insert_at(text.find('z').unwrap(), ")").unwrap();
    assert_matches_full_reparse(&b);
}
