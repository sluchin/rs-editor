//! ミニバッファの行の編集のテスト.

use rseditor_core::kill_ring::KillRing;
use rseditor_core::line_edit::{line_edit, LastEdit, Line};

/// `|` をカーソルの位置にした行.
fn line(text: &str, last: LastEdit) -> Line {
    let cursor = text.chars().position(|c| c == '|').unwrap();
    Line {
        text: text.replace('|', ""),
        cursor,
        last,
    }
}

/// キーを順に打った後の行 (`|` はカーソル).
fn keys(text: &str, keys: &str, ring: &mut KillRing) -> String {
    let mut current = line(text, LastEdit::Other);
    for key in keys.split(' ') {
        current = line_edit(key, &current, ring).unwrap().line;
    }
    let mut chars: Vec<char> = current.text.chars().collect();
    chars.insert(current.cursor, '|');
    chars.into_iter().collect()
}

#[test]
fn test_the_cursor_moves_by_characters_and_words() {
    let mut ring = KillRing::new();
    let mut run = |text: &str, key: &str| keys(text, key, &mut ring);
    assert_eq!(run("ab|c", "C-a"), "|abc");
    assert_eq!(run("ab|c", "<home>"), "|abc");
    assert_eq!(run("a|bc", "C-e"), "abc|");
    assert_eq!(run("a|bc", "<end>"), "abc|");
    assert_eq!(run("|a", "C-b"), "|a");
    assert_eq!(run("a|", "<left>"), "|a");
    assert_eq!(run("a|", "C-f"), "a|");
    assert_eq!(run("|a", "<right>"), "a|");
    assert_eq!(run("foo/bar|", "M-b"), "foo/|bar");
    assert_eq!(run("|foo/bar", "M-f"), "foo|/bar");
    assert_eq!(run("a|bc", "C-d"), "a|c");
    assert_eq!(run("abc|", "<delete>"), "abc|");
}

#[test]
fn test_kills_go_to_the_kill_ring_and_are_appended_in_a_row() {
    let mut ring = KillRing::new();
    assert_eq!(keys("ab |cd ef", "C-k", &mut ring), "ab |");
    assert_eq!(ring.head(), Some("cd ef"));
    assert_eq!(keys("|one two three", "M-d M-d", &mut ring), "| three");
    assert_eq!(ring.head(), Some("one two"));
    assert_eq!(keys("one two|", "M-DEL M-DEL", &mut ring), "|");
    assert_eq!(ring.head(), Some("one two"));
    // 何も切らなければ, kill-ring は変わらない
    let edited = line_edit("C-k", &line("x|", LastEdit::Other), &mut ring).unwrap();
    assert_eq!(edited.killed, None);
    assert_eq!(ring.len(), 3);
    let edited = line_edit("C-k", &line("|x", LastEdit::Other), &mut ring).unwrap();
    assert_eq!(edited.killed.as_deref(), Some("x"));
}

#[test]
fn test_yank_and_yank_pop() {
    let mut ring = KillRing::new();
    assert_eq!(keys("a|", "C-y", &mut ring), "a|");
    assert_eq!(keys("a|", "M-y", &mut ring), "a|");
    ring.kill_new("old", false);
    ring.kill_new("new", false);
    assert_eq!(keys("[|]", "C-y", &mut ring), "[new|]");
    assert_eq!(keys("[|]", "C-y M-y", &mut ring), "[old|]");
    assert_eq!(keys("[|]", "C-y M-y M-y", &mut ring), "[old|]");
    // `C-y` の後でなければ, `M-y` は何もしない
    assert_eq!(keys("[|]", "M-y", &mut ring), "[|]");
}

#[test]
fn test_other_keys_are_left_to_the_minibuffer() {
    let mut ring = KillRing::new();
    assert_eq!(line_edit("RET", &Line::default(), &mut ring), None);
}
