//! 見えている範囲だけに規則を当てる字句 (`Buffer::show_range`, `Buffer::token_spans`) のテスト.

use rseditor_core::buffer::Buffer;
use rseditor_core::highlight::{tokenize, Span, TokenKind};

/// 1 行ずつ, 同じ形の JavaScript を `n` 行並べた本文.
fn lines(n: usize) -> String {
    (0..n)
        .map(|i| format!("const a{i} = 'x'; // c\n"))
        .collect()
}

/// JavaScript のバッファ.
fn js_buffer(text: &str) -> Buffer {
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_mode_name("js-mode");
    b
}

/// 行 `line` の始まりの位置 (どの行も同じ長さ).
fn line_start(text: &str, line: usize) -> usize {
    text.lines().take(line).map(|l| l.chars().count() + 1).sum()
}

/// `line` 行目に, キーワードの色が付いているか.
fn keyword_on(b: &Buffer, line: usize) -> bool {
    let text = b.text();
    let (from, to) = (line_start(&text, line), line_start(&text, line + 1));
    b.token_spans()
        .iter()
        .any(|s| s.kind == TokenKind::Keyword && from <= s.start && s.end <= to)
}

#[test]
fn test_without_shown_ranges_the_rules_cover_the_whole_text() {
    let text = lines(100);
    let b = js_buffer(&text);
    assert_eq!(
        *b.token_spans(),
        tokenize(b.highlight_language().unwrap(), &text)
    );
}

#[test]
fn test_the_rules_cover_only_the_shown_lines_and_a_margin() {
    let text = lines(200);
    let b = js_buffer(&text);
    b.show_range("F1", 1, line_start(&text, 100), line_start(&text, 110));
    // 見えている行と, 前後 20 行には, 規則の色が付く. それより外は, 構文の色 (文字列とコメント) だけ
    for line in [80, 100, 109, 130] {
        assert!(keyword_on(&b, line), "{line}");
    }
    for line in [0, 79, 131, 199] {
        assert!(!keyword_on(&b, line), "{line}");
    }
    let full = tokenize(b.highlight_language().unwrap(), &text);
    let syntax_only = |s: &Span| matches!(s.kind, TokenKind::String | TokenKind::Comment);
    assert!(b
        .token_spans()
        .iter()
        .filter(|s| s.start < line_start(&text, 80))
        .all(syntax_only));
    // Lisp の `token-spans` は, 見えている範囲によらず, 全体の結果
    assert_eq!(*b.token_spans_full(), full);
}

#[test]
fn test_painted_lines_keep_their_colors_after_scrolling_and_editing_before_them() {
    let text = lines(300);
    let mut b = js_buffer(&text);
    b.show_range("F1", 1, line_start(&text, 50), line_start(&text, 60));
    let first = b.token_spans();
    // 下へスクロールしても, 前に塗った行の色は残る
    b.show_range("F1", 1, line_start(&text, 200), line_start(&text, 210));
    assert!(keyword_on(&b, 55));
    assert!(keyword_on(&b, 205));
    assert!(!keyword_on(&b, 120));
    // 同じなら, 覚えた結果を返す
    assert!(std::sync::Arc::ptr_eq(&b.token_spans(), &b.token_spans()));
    assert!(!std::sync::Arc::ptr_eq(&first, &b.token_spans()));
    // 塗った範囲より前を書き換えると, 範囲は後ろへずれて, 色を残す
    b.insert_at(0, "// new\n").unwrap();
    assert!(keyword_on(&b, 56));
    // 塗った範囲の中を書き換えると, その範囲は捨てる (見えていなければ, 構文の色だけ)
    let inside = line_start(&b.text(), 56) + 2;
    b.insert_at(inside, "x").unwrap();
    assert!(!keyword_on(&b, 56));
    assert!(keyword_on(&b, 206));
    // 読み直したら, 見えていない範囲の色は, 全て捨てる
    b.show_range("F1", 1, 0, line_start(&b.text(), 10));
    assert!(keyword_on(&b, 206));
    let reloaded = b.text();
    b.load(&reloaded);
    assert!(!keyword_on(&b, 206));
    assert!(keyword_on(&b, 5));
}

#[test]
fn test_shown_ranges_of_several_windows_are_merged_and_forgotten() {
    let text = lines(300);
    let b = js_buffer(&text);
    // 重なる範囲と, 接する範囲 (余裕の行で接する) は, まとめる
    b.show_range("F1", 1, line_start(&text, 100), line_start(&text, 110));
    b.show_range("F1", 2, line_start(&text, 105), line_start(&text, 120));
    b.show_range("F2", 1, line_start(&text, 161), line_start(&text, 170));
    assert!(keyword_on(&b, 100));
    assert!(keyword_on(&b, 165));
    assert!(!keyword_on(&b, 250));
    // ウィンドウを忘れると, 残りの範囲だけ. 全て忘れると, 本文の全体に当てる
    b.retain_shown(|frame, window| frame == "F1" && window == 1);
    assert!(keyword_on(&b, 100));
    b.retain_shown(|_, _| false);
    assert_eq!(
        *b.token_spans(),
        tokenize(b.highlight_language().unwrap(), &text)
    );
}

#[test]
fn test_c_and_lisp_ignore_the_shown_ranges() {
    let text: String = (0..100).map(|i| format!("int a{i};\n")).collect();
    let mut b = Buffer::new("a");
    b.load(&text);
    b.set_mode_name("c-mode");
    b.show_range("F1", 1, 0, 10);
    assert_eq!(
        *b.token_spans(),
        tokenize(b.highlight_language().unwrap(), &text)
    );
    assert_eq!(*b.token_spans_full(), *b.token_spans());
}

#[test]
fn test_painted_ranges_that_touch_are_joined() {
    let text = lines(300);
    let b = js_buffer(&text);
    // 50 から 60 行目を見せると, 30 から 80 行目までを塗る. 次に 101 行目からを見せると, 81 行目から塗るので,
    // 2 つの範囲は接する
    b.show_range("F1", 1, line_start(&text, 50), line_start(&text, 60));
    b.token_spans();
    b.show_range("F1", 1, line_start(&text, 101), line_start(&text, 110));
    for line in [30, 80, 81, 130] {
        assert!(keyword_on(&b, line), "{line}");
    }
    assert!(!keyword_on(&b, 29));
    // まとめた範囲の色も, 次に見せる範囲が変わっても残る
    b.show_range("F1", 1, line_start(&text, 250), line_start(&text, 260));
    assert!(keyword_on(&b, 30) && keyword_on(&b, 130) && keyword_on(&b, 255));
}
