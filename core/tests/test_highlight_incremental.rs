//! シンタックスハイライトの増分の再解析 (`core/src/highlight/mod.rs` の `Incremental`) のテスト.
//!
//! `Buffer::token_spans` が, 書き換えた所から先だけ読み直した結果を, 常に全体を読み直した結果
//! (`tokenize`) と比べて確かめる.

use rseditor_core::buffer::Buffer;
use rseditor_core::highlight::{tokenize, Span};

/// 比べやすいように, 始まりの位置, 終わりの位置, 種類の名前の並びにする (始まりと終わりの順に並べ直す).
fn canon(mut spans: Vec<Span>) -> Vec<(usize, usize, &'static str)> {
    spans.sort_by_key(|s| (s.start, s.end));
    spans
        .into_iter()
        .map(|s| (s.start, s.end, s.kind.name()))
        .collect()
}

/// C のバッファを作ります.
fn c_buffer(text: &str) -> Buffer {
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_mode_name("c-mode");
    b
}

/// `b.token_spans()` (増分) が, 全体を読み直した結果と同じかを確かめる.
fn assert_matches_full_reparse(b: &Buffer) {
    let incremental = canon((*b.token_spans()).clone());
    let full = canon(tokenize(b.highlight_language().unwrap(), &b.text()));
    assert_eq!(incremental, full);
}

/// コメントと構造体, 関数, 文字列を含む, 複数行の C のソース (行の数を `lines` にする).
fn sample(lines: usize) -> String {
    let mut text = String::from("#include <stdio.h>\n\nstruct point { int x; int y; };\n\n");
    for i in 0..lines {
        text.push_str(&format!(
            "/* comment {i} */\nint value_{i} = {i}; // trailing\nchar *name_{i} = \"item {i}\";\n"
        ));
    }
    text.push_str("\nint main(void) {\n    struct point p;\n    p.x = 1;\n    return 0;\n}\n");
    text
}

#[test]
fn test_matches_full_reparse_after_edits_at_various_positions() {
    let text = sample(200);
    let mut b = c_buffer(&text);
    let _ = b.token_spans();

    // 始まりの近く
    b.insert_at(10, "X").unwrap();
    assert_matches_full_reparse(&b);

    // 真ん中
    let mid = b.text().len() / 2;
    b.insert_at(mid, " /* mid */ ").unwrap();
    assert_matches_full_reparse(&b);

    // 終わりの近く
    let near_end = b.text().chars().count() - 5;
    b.insert_at(near_end, "Y").unwrap();
    assert_matches_full_reparse(&b);

    // 消す
    b.delete_region(0, 5).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_reused_prefix_is_the_same_arc_allocation_when_unchanged() {
    // 字句だけでなく, 版が同じなら同じ Arc を返す (既存の仕組みが, 増分でも壊れていないこと)
    let b = c_buffer(&sample(5));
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
    body.push_str("*/\nint x;\n");
    let mut b = c_buffer(&body);
    let _ = b.token_spans();

    // コメントの, 途中の行の中を書き換える (閉じる `*/` より, ずっと手前)
    let pos = body.find("line 150").unwrap();
    b.insert_at(pos + 4, "EDITED ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_inserting_a_comment_start_before_existing_code_matches_full_reparse() {
    let mut b = c_buffer(&sample(50));
    let pos = b.text().find("int main").unwrap();
    // コメントを始める文字を, 既にあるコードの前に入れる (閉じなければ, そこから先が全てコメントになる)
    b.insert_at(pos, "/* ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_removing_a_comment_close_matches_full_reparse() {
    let text = "/* a */ int x;\n/* b */ int y;\n";
    let mut b = c_buffer(text);
    let _ = b.token_spans();
    // 最初のコメントの閉じを消す (後ろの `/* b */` も, コメントの中に入る)
    let close = text.find("*/").unwrap();
    b.delete_region(close, close + 2).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_several_edits_between_token_spans_calls_use_the_leftmost_position() {
    let mut b = c_buffer(&sample(100));
    let _ = b.token_spans();
    let far = b.text().chars().count() - 10;
    b.insert_at(far, "Z").unwrap();
    // 1 回目より手前の位置を, 続けて書き換える (一番手前の位置を覚えて, 読み直す範囲を広げる)
    b.insert_at(10, "W").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_switching_the_major_mode_recomputes_from_scratch() {
    let mut b = c_buffer("int x; /* c */\n");
    let _ = b.token_spans();
    b.set_mode_name("text-mode");
    assert!(b.token_spans().is_empty());
    b.set_mode_name("c++-mode");
    assert_matches_full_reparse(&b);
}

#[test]
fn test_declaration_names_stay_correct_after_an_incremental_edit() {
    // 宣言の名前 (decl.rs) も, 字句と同じく増分で再解析するので, 編集の前後で合っていること
    let text = "struct point { int x; int y; };\nint add(int a, int b) { return a + b; }\n";
    let mut b = c_buffer(text);
    let _ = b.token_spans();
    let pos = text.find("int add").unwrap();
    b.insert_at(pos, "static ").unwrap();
    let pos = b.text().find("return").unwrap();
    b.insert_at(pos, "int extra = a * b;\n    ").unwrap();
    assert_matches_full_reparse(&b);
    let names: Vec<_> = canon((*b.token_spans()).clone())
        .into_iter()
        .filter(|(_, _, kind)| *kind == "variable-name" || *kind == "function-name")
        .collect();
    assert!(!names.is_empty());
}

#[test]
fn test_names_before_a_newly_formed_gap_are_not_kept_stale() {
    // 字句の次の位置が, ずっと先になっても (コメントになった間に, 前は宣言だった名前があっても),
    // 本文が変わった所より手前の名前しか, 使い回さないこと (段階 4 の実装で見つけた不具合の再現)
    let text = "int old_name;\nint x;\n";
    let mut b = c_buffer(text);
    let _ = b.token_spans();
    // `int old_name;` の手前から, 閉じないコメントを始める (この行から先が, 全てコメントになる)
    b.insert_at(0, "/* ").unwrap();
    assert_matches_full_reparse(&b);
    let names: Vec<_> = canon((*b.token_spans()).clone())
        .into_iter()
        .filter(|(_, _, kind)| *kind == "variable-name")
        .collect();
    assert!(names.is_empty(), "{names:?}");
}

#[test]
fn test_editing_inside_a_class_body_matches_full_reparse() {
    // クラスの本体は, 別の再開 (top_level が偽) で読むので, そこでも正しいこと
    let text = "class Widget {\npublic:\n    int width;\n    int height;\n    void resize(int w, int h);\n};\nint total;\n";
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_mode_name("c++-mode");
    let _ = b.token_spans();
    let pos = text.find("int height").unwrap();
    b.insert_at(pos, "static ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_random_single_character_edits_always_match_full_reparse() {
    // 多くの位置への編集を試して, 全体を読み直した結果と必ず合うことを確かめる (簡単な疑似乱数)
    let mut b = c_buffer(&sample(80));
    let _ = b.token_spans();
    let mut seed: u64 = 0x2545F4914F6CDD1D;
    let inserts = [
        "X", "/*", "*/", "\"", "\n", "{", "}", ";", " ", "(", ")", "[", "]", "int ", "case ", ":",
    ];
    for _ in 0..300 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let len = b.text().chars().count();
        let pos = (seed >> 33) as usize % (len + 1);
        let text = inserts[(seed >> 16) as usize % inserts.len()];
        b.insert_at(pos, text).unwrap();
        assert_matches_full_reparse(&b);
        if b.text().chars().count() > 2 * sample(80).chars().count() {
            // 閉じないコメントなどで, 際限なく大きくならないようにする
            b = c_buffer(&sample(80));
            let _ = b.token_spans();
        }
    }
}

#[test]
fn test_a_far_close_paren_after_an_unclosed_one_matches_full_reparse() {
    // 閉じない `(` の判定は, ずっと先の `)` まで読むので, その先を書き換えたら, 手前の文から読み直すこと
    let text = "int f(int a;\nint b;\nint c;\n";
    let mut b = c_buffer(text);
    let _ = b.token_spans();
    let end = b.text().chars().count();
    b.insert_at(end, ");\n").unwrap();
    assert_matches_full_reparse(&b);
    // 元に戻す (閉じない `(` に戻る)
    let end = b.text().chars().count();
    b.delete_region(end - 3, end).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_a_text_without_code_can_be_edited() {
    // コードの字句が 1 つも無い本文 (再開できる文の位置が無い) でも, 読み直せること
    let mut b = c_buffer("/* only a comment */\n");
    let _ = b.token_spans();
    let end = b.text().chars().count();
    b.insert_at(end, "int x;\n").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_random_edits_with_brackets_in_cpp_match_full_reparse() {
    // C++ (クラスの本体, テンプレート, 修飾した名前) で, 括弧を含む編集を続けても, 全体を読み直した結果と合うこと
    let mut text = String::new();
    for i in 0..30 {
        text.push_str(&format!(
            "template <typename T> class C{i} : public B {{\npublic:\n    C{i}(int v) : v_(v) {{}}\n    std::vector<T> items;\n    int v_;\n}};\nint f{i}(int a) {{ switch (a) {{ case 1: return 0; }} return a; }}\n"
        ));
    }
    let mut b = Buffer::new("a");
    b.load(&text);
    b.set_mode_name("c++-mode");
    let _ = b.token_spans();
    let mut seed: u64 = 0x9E3779B97F4A7C15;
    let inserts = [
        "(", ")", "{", "}", "<", ">", ";", ":", "::", "case ", "int ", "\n", "/*", "*/",
    ];
    for _ in 0..300 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let len = b.text().chars().count();
        let pos = (seed >> 33) as usize % (len + 1);
        if (seed >> 20).is_multiple_of(4) && pos < len {
            // ときどき, 1 文字消す
            b.delete_region(pos, pos + 1).unwrap();
        } else {
            b.insert_at(pos, inserts[(seed >> 16) as usize % inserts.len()])
                .unwrap();
        }
        assert_matches_full_reparse(&b);
    }
}
