//! シンタックスハイライトの増分の再解析 (HTML. `core/src/highlight/html.rs`) のテスト.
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

/// HTML のバッファを作ります.
fn html_buffer(text: &str) -> Buffer {
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_mode_name("mhtml-mode");
    b
}

/// `b.token_spans()` (増分) が, 全体を読み直した結果と同じかを確かめる.
fn assert_matches_full_reparse(b: &Buffer) {
    let incremental = canon((*b.token_spans()).clone());
    let full = canon(tokenize(b.highlight_language().unwrap(), &b.text()));
    assert_eq!(incremental, full);
}

/// コメント, タグ, 属性, `<script>`, `<style>` を含む, 複数行の HTML (段落の数を `n` にする).
fn sample(n: usize) -> String {
    let mut text = String::from("<!DOCTYPE html>\n<html>\n<head>\n<style>\nbody { color: red; }\n</style>\n</head>\n<body>\n");
    for i in 0..n {
        text.push_str(&format!(
            "<!-- comment {i} -->\n<div class=\"item{i}\" id='d{i}'>\n  <p>text {i} &amp; more</p>\n  <script>\n    var x{i} = {i};\n    console.log(x{i});\n  </script>\n</div>\n"
        ));
    }
    text.push_str("</body>\n</html>\n");
    text
}

#[test]
fn test_matches_full_reparse_after_edits_at_various_positions() {
    let text = sample(200);
    let mut b = html_buffer(&text);
    let _ = b.token_spans();

    b.insert_at(10, "X").unwrap();
    assert_matches_full_reparse(&b);

    let mid = b.text().len() / 2;
    b.insert_at(mid, " <!-- mid --> ").unwrap();
    assert_matches_full_reparse(&b);

    let near_end = b.text().chars().count() - 5;
    b.insert_at(near_end, "Y").unwrap();
    assert_matches_full_reparse(&b);

    b.delete_region(0, 5).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_reused_prefix_is_the_same_arc_allocation_when_unchanged() {
    let b = html_buffer(&sample(5));
    let first = b.token_spans();
    let again = b.token_spans();
    assert!(std::sync::Arc::ptr_eq(&first, &again));
}

#[test]
fn test_editing_inside_a_long_comment_matches_full_reparse() {
    let mut body = String::from("<!--\n");
    for i in 0..300 {
        body.push_str(&format!("line {i} of the comment\n"));
    }
    body.push_str("-->\n<p>x</p>\n");
    let mut b = html_buffer(&body);
    let _ = b.token_spans();

    let pos = body.find("line 150").unwrap();
    b.insert_at(pos + 4, "EDITED ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_opening_a_comment_before_existing_code_matches_full_reparse() {
    let mut b = html_buffer(&sample(50));
    let pos = b.text().find("item40").unwrap();
    b.insert_at(pos, "<!-- ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_removing_a_comment_close_matches_full_reparse() {
    let text = "<!-- a --><p>x</p>\n<!-- b --><p>y</p>\n";
    let mut b = html_buffer(text);
    let _ = b.token_spans();
    let close = text.find("-->").unwrap();
    b.delete_region(close, close + 3).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_editing_inside_a_long_script_region_matches_full_reparse() {
    let mut body = String::from("<script>\n");
    for i in 0..300 {
        body.push_str(&format!("var v{i} = {i};\n"));
    }
    body.push_str("</script>\n<p>x</p>\n");
    let mut b = html_buffer(&body);
    let _ = b.token_spans();

    let pos = body.find("v150").unwrap();
    b.insert_at(pos, "EDITED_").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_removing_a_script_close_tag_matches_full_reparse() {
    // `</script>` を消すと, 後ろの HTML も script の中に入る
    let text = "<script>\nvar a = 1;\n</script>\n<p>x</p>\n<script>\nvar b = 2;\n</script>\n";
    let mut b = html_buffer(text);
    let _ = b.token_spans();
    let close = text.find("</script>").unwrap();
    b.delete_region(close, close + "</script>".len()).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_an_unclosed_opening_tag_depth_matches_full_reparse() {
    // `<` が `>` で閉じないまま続くと, 深さがずれる (再開には深さも要る)
    let text = "<div\n  class=\"a\"\n>\n<p>first</p>\n<p>second</p>\n";
    let mut b = html_buffer(text);
    let _ = b.token_spans();
    let pos = text.find("second").unwrap();
    b.insert_at(pos, "EDITED_").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_several_edits_between_token_spans_calls_use_the_leftmost_position() {
    let mut b = html_buffer(&sample(100));
    let _ = b.token_spans();
    let far = b.text().chars().count() - 10;
    b.insert_at(far, "Z").unwrap();
    b.insert_at(10, "W").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_switching_the_major_mode_recomputes_from_scratch() {
    let mut b = html_buffer("<p>x</p> <!-- c -->\n");
    let _ = b.token_spans();
    b.set_mode_name("text-mode");
    assert!(b.token_spans().is_empty());
    b.set_mode_name("mhtml-mode");
    assert_matches_full_reparse(&b);
}

#[test]
fn test_random_edits_match_full_reparse() {
    let mut b = html_buffer(&sample(60));
    let _ = b.token_spans();
    let mut seed: u64 = 0x9E3779B97F4A7C15;
    let inserts = [
        "X",
        "<",
        ">",
        "<!--",
        "-->",
        "\"",
        "'",
        "\n",
        "<script>",
        "</script>",
        "<style>",
        "</style>",
        "=",
        "&amp;",
        " ",
    ];
    for _ in 0..150 {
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
fn test_breaking_a_close_tag_after_resuming_at_its_line_matches_full_reparse() {
    // 1 回目の書き換えで, `</script>` の行の始めから読み直す. そこで覚える `reach` が, 閉じタグを
    // 探して読んだ分を失うと, 2 回目に `</script>` を壊しても, 古い `<script>` の範囲を使い回す
    let text = "<script>\nvar a;\n</script>\n<p>x</p>\n<script>\nb\n</script>\n";
    let mut b = html_buffer(text);
    let _ = b.token_spans();
    let close = text.find("</script>").unwrap();
    b.insert_at(close + "</script>".len(), "X").unwrap();
    assert_matches_full_reparse(&b);
    b.delete_region(close + 2, close + 3).unwrap();
    assert_matches_full_reparse(&b);
}
