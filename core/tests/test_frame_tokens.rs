//! 見えている行の字句 (`core/src/frame.rs` の `RowFrame::tokens`) のテスト.
//!
//! 編集を続けて, 覚えた字句を直しながら作った見えている行が, 同じ本文から初めて作った見えている行と,
//! 同じになるかを確かめる.

use rseditor_core::editor::Editor;
use rseditor_core::frame::FrameBuilder;

/// 見えている行の字句 (行の番号ごと).
type Rows = Vec<(usize, Vec<(usize, usize, std::borrow::Cow<'static, str>)>)>;

/// 窓の行と桁の数を決めた, 描く内容を作るもの.
fn builder(editor: &Editor) -> FrameBuilder {
    let mut frames = FrameBuilder::new();
    let (frame, window) = (editor.selected_frame(), editor.selected_window());
    frames.set_heights(&frame, &[(window, 15)]);
    frames.set_widths(&frame, &[(window, 200)]);
    frames
}

/// 描く内容の, 一番上の行と, 見えている行の字句.
fn rows(editor: &mut Editor, frames: &mut FrameBuilder) -> (usize, Rows) {
    let window = frames.build(editor, "").windows.remove(0);
    let rows = window.rows.iter();
    (
        window.top_line,
        rows.map(|row| (row.line, row.tokens.clone())).collect(),
    )
}

/// 今の本文とカーソルから, 一番上の行 `top` で, 初めて作った見えている行の字句.
fn fresh(editor: &Editor, mode: &str, top: usize) -> (usize, Rows) {
    let mut other = Editor::new();
    let b = other.current_buffer_mut();
    b.load(&editor.current_buffer().text());
    b.set_mode_name(mode);
    b.set_point(editor.current_buffer().point());
    let mut frames = builder(&other);
    let window = other.selected_window();
    frames.scroll(&mut other, window, top as i64);
    rows(&mut other, &mut frames)
}

/// 覚えた字句を直しながら作った見えている行と, 初めて作った見えている行を比べます.
fn check(editor: &mut Editor, frames: &mut FrameBuilder, mode: &str) {
    let shown = rows(editor, frames);
    assert_eq!(shown, fresh(editor, mode, shown.0));
}

/// `mode` のバッファで, 疑似乱数の編集 (1 回の描く内容に, 1 つから 3 つ) を続け, 毎回確かめます.
fn check_random_edits(mode: &str, text: &str, words: &[&str], seed: u64) {
    let mut editor = Editor::new();
    let b = editor.current_buffer_mut();
    b.load(text);
    b.set_mode_name(mode);
    let mut frames = builder(&editor);
    check(&mut editor, &mut frames, mode);
    let mut seed = seed;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for _ in 0..150 {
        for _ in 0..1 + next() % 3 {
            let b = editor.current_buffer_mut();
            let len = b.len();
            let pos = next() % (len + 1);
            if next() % 3 == 0 && pos < len {
                b.delete_region(pos, (pos + 1 + next() % 3).min(len))
                    .unwrap();
            } else {
                b.insert_at(pos, words[next() % words.len()]).unwrap();
            }
            // カーソルを動かして, 見えている範囲も変える
            let len = b.len();
            b.set_point(next() % (len + 1));
        }
        check(&mut editor, &mut frames, mode);
    }
}

#[test]
fn test_random_edits_in_c_keep_the_tokens_in_step() {
    let text: String = (0..40)
        .map(|i| format!("int f{i}(void) {{ /* c */ return \"s\"; }}\n"))
        .collect();
    check_random_edits(
        "c-mode",
        &text,
        &["x", "\n", "\"", "/*", "*/", "int ", "#define A\n"],
        1,
    );
}

#[test]
fn test_random_edits_in_javascript_keep_the_tokens_in_step() {
    let text: String = (0..60)
        .map(|i| format!("const a{i} = 'x'; // c\nfunction f{i}() {{ return `t`; }}\n"))
        .collect();
    check_random_edits(
        "js-mode",
        &text,
        &["x", "\n", "'", "`", "//", "/*", "*/", "const ", "function "],
        2,
    );
}

#[test]
fn test_shown_ranges_of_windows_that_no_longer_show_the_buffer_are_forgotten() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    let text: String = (0..200).map(|i| format!("const a{i} = 1;\n")).collect();
    let b = editor.current_buffer_mut();
    b.load(&text);
    b.set_mode_name("js-mode");
    let frame = editor.selected_frame();
    let window = editor.selected_window();
    let all = |editor: &Editor| editor.current_buffer().token_spans_full().len();
    // 出していないウィンドウの範囲は, 描く内容を作るときに忘れる. 出しているウィンドウの範囲は, 残す
    editor
        .current_buffer()
        .show_range(&frame, window + 100, 0, 10);
    editor
        .current_buffer()
        .show_range("no-such-frame", window, 0, 10);
    frames.build(&mut editor, "");
    assert_eq!(all(&editor), 400);
    assert!(editor.current_buffer().token_spans().len() < 400);
}

#[test]
fn test_folded_lines_keep_their_tokens_and_faces() {
    let mut editor = Editor::new();
    let b = editor.current_buffer_mut();
    b.load("int a;\nint b;\nint c;\n");
    b.set_mode_name("c-mode");
    let mut frames = builder(&editor);
    let unfolded = frames.build(&mut editor, "").windows.remove(0);
    // 1 行目の終わりから, 2 行目の終わりまでを隠す
    editor.current_buffer_mut().set_invisible(6, 13, true, true);
    let folded = frames.build(&mut editor, "").windows.remove(0);
    assert_eq!(folded.rows[0].text, "int a;...");
    assert_eq!(folded.rows[0].tokens, unfolded.rows[0].tokens);
    assert_eq!(folded.rows[1].tokens, unfolded.rows[2].tokens);
}
