//! シンタックスハイライトの増分の再解析 (設定ファイルと TOML. `core/src/highlight/conf.rs`) のテスト.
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

/// TOML のバッファを作ります.
fn toml_buffer(text: &str) -> Buffer {
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_mode_name("conf-toml-mode");
    b
}

/// Unix 風の設定ファイルのバッファを作ります.
fn unix_buffer(text: &str) -> Buffer {
    let mut b = Buffer::new("a");
    b.load(text);
    b.set_mode_name("conf-unix-mode");
    b
}

/// `b.token_spans()` (増分) が, 全体を読み直した結果と同じかを確かめる.
fn assert_matches_full_reparse(b: &Buffer) {
    let incremental = canon((*b.token_spans()).clone());
    let full = canon(tokenize(b.highlight_language().unwrap(), &b.text()));
    assert_eq!(incremental, full);
}

/// コメント, 文字列, セクション, 代入を含む, 複数行の TOML (セクションの数を `n` にする).
fn toml_sample(n: usize) -> String {
    let mut text = String::new();
    for i in 0..n {
        text.push_str(&format!(
            "# comment {i}\n[section{i}]\nname = \"value {i}\"\nflag = true\ncount = {i}\n\n"
        ));
    }
    text
}

#[test]
fn test_toml_matches_full_reparse_after_edits_at_various_positions() {
    let text = toml_sample(200);
    let mut b = toml_buffer(&text);
    let _ = b.token_spans();

    b.insert_at(10, "X").unwrap();
    assert_matches_full_reparse(&b);

    let mid = b.text().len() / 2;
    b.insert_at(mid, " # mid\n").unwrap();
    assert_matches_full_reparse(&b);

    let near_end = b.text().chars().count() - 5;
    b.insert_at(near_end, "Y").unwrap();
    assert_matches_full_reparse(&b);

    b.delete_region(0, 5).unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_reused_prefix_is_the_same_arc_allocation_when_unchanged() {
    let b = toml_buffer(&toml_sample(5));
    let first = b.token_spans();
    let again = b.token_spans();
    assert!(std::sync::Arc::ptr_eq(&first, &again));
}

#[test]
fn test_editing_inside_a_long_unclosed_string_matches_full_reparse() {
    // 閉じない文字列は, 本文の終わりまで続く (行をまたいでも, 色は 1 つに覚える)
    let mut body = String::from("name = \"\n");
    for i in 0..300 {
        body.push_str(&format!("line {i} of the string\n"));
    }
    let mut b = toml_buffer(&body);
    let _ = b.token_spans();

    let pos = body.find("line 150").unwrap();
    b.insert_at(pos + 4, "EDITED ").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_opening_a_string_before_existing_code_matches_full_reparse() {
    let mut b = toml_buffer(&toml_sample(50));
    let pos = b.text().find("[section40]").unwrap();
    // 閉じない文字列を始める (そこから先, 閉じる引用符か本文の終わりまでが文字列になる)
    b.insert_at(pos, "\"").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_closing_a_string_early_matches_full_reparse() {
    let text = "name = \"a\nname2 = \"b\"\n[section]\n";
    let mut b = toml_buffer(text);
    let _ = b.token_spans();
    let pos = text.find('\n').unwrap();
    // 文字列を途中で閉じる (後ろの行は, 文字列の中から出る)
    b.insert_at(pos, "\"").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_a_name_far_before_a_later_brace_matches_full_reparse_unix() {
    // `name { ... }` は, 名前の行と `{` の行が離れうる (行をまたぐ規則は, まだ全体を読み直す)
    let text = "section\nname = x\nname2 = y\n{\n  inner = 1\n}\n";
    let mut b = unix_buffer(text);
    let _ = b.token_spans();
    let pos = text.find("inner").unwrap();
    b.insert_at(pos, "EDITED_").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_a_section_with_a_comma_stops_further_sections_toml() {
    // 配列と見なした section は, それより後ろの section に色を付けない (toml_sections の全体への読み直し)
    let text = "[a, b]\n[c]\nname = 1\n";
    let mut b = toml_buffer(text);
    let _ = b.token_spans();
    let pos = text.find("name").unwrap();
    b.insert_at(pos, "EDITED_").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_several_edits_between_token_spans_calls_use_the_leftmost_position() {
    let mut b = toml_buffer(&toml_sample(100));
    let _ = b.token_spans();
    let far = b.text().chars().count() - 10;
    b.insert_at(far, "Z").unwrap();
    b.insert_at(10, "W").unwrap();
    assert_matches_full_reparse(&b);
}

#[test]
fn test_switching_the_flavor_recomputes_from_scratch() {
    let mut b = toml_buffer("name = 1 # c\n[section]\n");
    let _ = b.token_spans();
    b.set_mode_name("text-mode");
    assert!(b.token_spans().is_empty());
    b.set_mode_name("conf-unix-mode");
    assert_matches_full_reparse(&b);
}

#[test]
fn test_random_edits_in_toml_match_full_reparse() {
    let mut b = toml_buffer(&toml_sample(80));
    let _ = b.token_spans();
    let mut seed: u64 = 0x61C8864680B583EB;
    let inserts = [
        "X", "\"", "\n", "[", "]", "=", "#", " ", ",", "true", "false", "name",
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
fn test_random_edits_in_unix_conf_match_full_reparse() {
    let mut text = String::new();
    for i in 0..60 {
        text.push_str(&format!(
            "# comment {i}\n[section{i}]\nname{i} = value{i}\nname{i}[0] = v\n"
        ));
    }
    let mut b = unix_buffer(&text);
    let _ = b.token_spans();
    let mut seed: u64 = 0x2545F4914F6CDD1D;
    let inserts = ["X", "\"", "\n", "[", "]", "=", "#", " ", "{", "}"];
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
