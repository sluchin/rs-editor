//! シンタックスハイライトの増分の再解析 (Scheme と Emacs Lisp. `core/src/highlight/lisp.rs`) のテスト.
//!
//! `Buffer::token_spans` が, 書き換えた所から先だけ読み直した結果を, 常に全体を読み直した結果
//! (`tokenize`) と比べて確かめる (`core/tests/test_highlight_incremental.rs` の C 版と同じ作り).

use rseditor_core::buffer::Buffer;
use rseditor_core::highlight::{tokenize, Span};
use rseditor_core::syntax::Dialect;

/// 比べやすいように, 始まりの位置, 終わりの位置, 種類の名前の並びにする.
fn canon(mut spans: Vec<Span>) -> Vec<(usize, usize, &'static str)> {
    spans.sort_by_key(|s| (s.start, s.end));
    spans
        .into_iter()
        .map(|s| (s.start, s.end, s.kind.name()))
        .collect()
}

/// Scheme のバッファを作ります.
fn scheme_buffer(text: &str) -> Buffer {
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_dialect(Dialect::Scheme);
    b
}

/// `b.token_spans()` (増分) が, 全体を読み直した結果と同じかを確かめる.
fn assert_matches_full_reparse(b: &Buffer) {
    let incremental = canon((*b.token_spans()).clone());
    let full = canon(tokenize(b.highlight_language().unwrap(), &b.text()));
    assert_eq!(incremental, full);
}

/// コメント, 文字列, 定義, 入れ子を含む, 複数行の Scheme のソース (式の数を `n` にする).
fn sample(n: usize) -> String {
    let mut text = String::new();
    for i in 0..n {
        text.push_str(&format!(
            "; comment {i}\n(define (f{i} x)\n  (let ((y (+ x {i})))\n    (display \"item {i}\")\n    y))\n\n"
        ));
    }
    text
}

#[test]
fn test_matches_full_reparse_after_edits_at_various_positions() {
    let text = sample(200);
    let mut b = scheme_buffer(&text);
    let _ = b.token_spans();

    b.insert_at(10, "X").unwrap();
    assert_matches_full_reparse(&b);

    let mid = b.text().len() / 2;
    b.insert_at(mid, " ; mid\n").unwrap();
    assert_matches_full_reparse(&b);

    let near_end = b.text().chars().count() - 5;
    b.insert_at(near_end, "Y").unwrap();
    assert_matches_full_reparse(&b);

    b.delete_region(0, 5).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_reused_prefix_is_the_same_arc_allocation_when_unchanged() {
    let b = scheme_buffer(&sample(5));
    let first = b.token_spans();
    let again = b.token_spans();
    assert!(std::sync::Arc::ptr_eq(&first, &again));
}

#[test]
fn test_editing_inside_a_long_block_comment_matches_full_reparse() {
    // Scheme の `#| |#` は, 行をまたいで続く (閉じるまでの行の状態は, 1 つの覚えで持ち越す)
    let mut body = String::from("#|\n");
    for i in 0..300 {
        body.push_str(&format!("line {i} of the comment\n"));
    }
    body.push_str("|#\n(define x 1)\n");
    let mut b = scheme_buffer(&body);
    let _ = b.token_spans();

    let pos = body.find("line 150").unwrap();
    b.insert_at(pos + 4, "EDITED ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_opening_a_string_before_existing_code_matches_full_reparse() {
    let mut b = scheme_buffer(&sample(50));
    let pos = b.text().find("(define (f40").unwrap();
    // 閉じない文字列を始める (そこから先, 行の終わりまでが文字列になる)
    b.insert_at(pos, "\"").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_removing_a_block_comment_close_matches_full_reparse() {
    let text = "#| a |#\n(define x 1)\n#| b |#\n(define y 2)\n";
    let mut b = scheme_buffer(text);
    let _ = b.token_spans();
    let close = text.find("|#").unwrap();
    b.delete_region(close, close + 2).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_several_edits_between_token_spans_calls_use_the_leftmost_position() {
    let mut b = scheme_buffer(&sample(100));
    let _ = b.token_spans();
    let far = b.text().chars().count() - 10;
    b.insert_at(far, "Z").unwrap();
    b.insert_at(10, "W").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_switching_the_dialect_recomputes_from_scratch() {
    let mut b = scheme_buffer("(define x 1) ; c\n");
    let _ = b.token_spans();
    b.set_dialect(Dialect::Fundamental);
    assert!(b.token_spans().is_empty());
    b.set_dialect(Dialect::Elisp);
    assert_matches_full_reparse(&b);
}

#[test]
fn test_random_edits_with_brackets_and_quoting_match_full_reparse() {
    let mut b = scheme_buffer(&sample(80));
    let _ = b.token_spans();
    let mut seed: u64 = 0xA24BAED4963EE407;
    let inserts = [
        "X", "#|", "|#", "\"", "\n", "(", ")", "'", ";", " ", "#;", "let", "define",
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
