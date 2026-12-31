//! ミニバッファの行の編集のテスト.

use rseditor_core::kill_ring::KillRing;
use rseditor_core::line_edit::{line_edit, LastEdit, Line, LineState};

/// `|` をカーソルの位置にした行.
fn line(text: &str, last: LastEdit) -> Line {
    let cursor = text.chars().position(|c| c == '|').unwrap();
    Line {
        text: text.replace('|', ""),
        cursor,
        state: LineState {
            last,
            ..LineState::default()
        },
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

#[test]
fn test_mark_kill_region_and_copy() {
    let mut ring = KillRing::new();
    assert_eq!(keys("ab|cdef", "C-SPC C-f C-f C-w", &mut ring), "ab|ef");
    assert_eq!(ring.head(), Some("cd"));
    assert_eq!(keys("abcd|", "C-@ C-a M-w", &mut ring), "|abcd");
    assert_eq!(ring.head(), Some("abcd"));
    // マークが無ければ, 何もしない
    assert_eq!(keys("ab|", "C-w M-w", &mut ring), "ab|");
    assert_eq!(ring.len(), 2);
    // 空のリージョンは, 写さない
    assert_eq!(keys("ab|", "C-SPC M-w", &mut ring), "ab|");
    assert_eq!(ring.len(), 2);
}

#[test]
fn test_transpose_characters() {
    let mut ring = KillRing::new();
    assert_eq!(keys("a|bc", "C-t", &mut ring), "ba|c");
    assert_eq!(keys("abc|", "C-t", &mut ring), "acb|");
    assert_eq!(keys("|abc", "C-t", &mut ring), "|abc");
    assert_eq!(keys("a|", "C-t", &mut ring), "a|");
}

#[test]
fn test_undo() {
    let mut ring = KillRing::new();
    assert_eq!(keys("ab|cd", "C-k C-/", &mut ring), "ab|cd");
    assert_eq!(keys("ab|cd", "C-d C-d C-_ C-_", &mut ring), "ab|cd");
    assert_eq!(keys("ab|", "C-/", &mut ring), "ab|");
    // 編集の後に打った文字は, まとめて戻す
    let start = Line {
        text: "x".to_string(),
        cursor: 1,
        state: LineState::starting("x"),
    };
    let moved = line_edit("C-a", &start, &mut ring).unwrap().line;
    let typed = Line {
        text: "yzx".to_string(),
        cursor: 2,
        state: moved.state,
    };
    let undone = line_edit("C-/", &typed, &mut ring).unwrap().line;
    assert_eq!((undone.text.as_str(), undone.cursor), ("x", 0));
}

#[test]
fn test_prefix_argument() {
    let mut ring = KillRing::new();
    let mut run = |text: &str, key: &str| keys(text, key, &mut ring);
    assert_eq!(run("|abcdefgh", "C-u C-f"), "abcd|efgh");
    assert_eq!(run("|abcdefgh", "C-u C-u C-f"), "abcdefgh|");
    assert_eq!(run("|abcdefgh", "C-u 2 C-f"), "ab|cdefgh");
    assert_eq!(run("|abcdefgh", "M-3 C-d"), "|defgh");
    assert_eq!(run("abc|", "C-u - 2 C-f"), "a|bc");
    assert_eq!(run("abc|", "C-u - C-f"), "ab|c");
    assert_eq!(run("abc|", "M-- C-f"), "ab|c");
    assert_eq!(run("abc|", "C-u 2 DEL"), "a|");
    assert_eq!(run("|", "C-u 3 x"), "xxx|");
    assert_eq!(run("|", "C-u SPC"), "    |");
    assert_eq!(run("ab|cd", "C-u 0 C-k"), "|cd");
    assert_eq!(run("one two three|", "C-u 2 M-b"), "one |two three");
    assert_eq!(run("|a", "C-u 9 9 9 9 9 9 C-f"), "a|");
    // 前置引数が無ければ, 文字はミニバッファに任せる
    assert_eq!(line_edit("x", &Line::default(), &mut ring), None);
    assert_eq!(line_edit("5", &Line::default(), &mut ring), None);
}

#[test]
fn test_substitute_file_name_drops_what_is_before_a_new_root() {
    use rseditor_core::line_edit::substitute_file_name;
    for (input, expected) in [
        ("~/work", "~/work"),
        ("~/~/work", "~/work"),
        ("/home/a//etc/hosts", "/etc/hosts"),
        ("src/~/x", "~/x"),
        ("", ""),
    ] {
        assert_eq!(substitute_file_name(input), expected, "{input}");
    }
}

#[test]
fn test_completions_code_quotes_the_candidates() {
    use rseditor_core::line_edit::{completions_code, COMPLETIONS_HIDE};
    assert_eq!(completions_code(&[], None, 80), COMPLETIONS_HIDE);
    let items = ["a\"b".to_string(), "c\\d\ne".to_string()];
    assert_eq!(
        completions_code(&items, Some(1), 40),
        "(if (fboundp 'completion--list-show) (completion--list-show '(\"a\\\"b\" \"c\\\\d\\ne\") 1 40))"
    );
}
