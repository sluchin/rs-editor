//! 自前の表示のための, ウィンドウの見えている行 (`WindowFrame::rows`, `FrameBuilder::position_at` など) のテスト.

use rseditor_core::editor::Editor;
use rseditor_core::frame::{FrameBuilder, RowFrame, WindowFrame};

/// 見えている行を作るようにした, 窓の行の数 `rows` と桁の数 `cols` の, エディタと描く内容を作るもの.
fn setup(text: &str, rows: usize, cols: usize) -> (Editor, FrameBuilder) {
    let mut editor = Editor::new();
    editor.current_buffer_mut().load(text);
    let mut frames = FrameBuilder::new();
    let (frame, window) = (editor.selected_frame(), editor.selected_window());
    frames.set_heights(&frame, &[(window, rows)]);
    frames.set_widths(&frame, &[(window, cols)]);
    (editor, frames)
}

/// 選んでいるウィンドウの描く内容.
fn window(editor: &mut Editor, frames: &mut FrameBuilder) -> WindowFrame {
    let frame = frames.build(editor, "");
    let selected = frame.selected;
    frame
        .windows
        .into_iter()
        .find(|w| w.id == selected)
        .unwrap()
}

/// 見えている行の文字.
fn texts(rows: &[RowFrame]) -> Vec<&str> {
    rows.iter().map(|r| r.text.as_str()).collect()
}

/// 本文 `n` 行 (`line 0`, `line 1`, ...).
fn numbered(n: usize) -> String {
    (0..n).map(|i| format!("line {i}\n")).collect()
}

#[test]
fn test_rows_follow_the_cursor() {
    let (mut editor, mut frames) = setup(&numbered(20), 5, 20);
    let w = window(&mut editor, &mut frames);
    assert_eq!(
        texts(&w.rows),
        ["line 0", "line 1", "line 2", "line 3", "line 4"]
    );
    assert_eq!((w.cursor, w.top_line), (Some((0, 0)), 0));
    // カーソルが下へ出たら, 見えるように一番上の行を直す
    let b = editor.current_buffer_mut();
    b.set_point(b.line_start_position(12) + 2);
    let w = window(&mut editor, &mut frames);
    assert_eq!(w.top_line, 8);
    assert_eq!(w.rows[4].text, "line 12");
    assert_eq!(w.cursor, Some((4, 2)));
    assert_eq!(
        frames.top_line(&editor.selected_frame(), editor.selected_window()),
        8
    );
}

#[test]
fn test_long_lines_wrap_and_clicks_map_back_to_positions() {
    let (mut editor, mut frames) = setup("0123456789abcdefghijKLMNO\n\tx\nあい\n", 10, 10);
    let w = window(&mut editor, &mut frames);
    assert_eq!(
        texts(&w.rows),
        ["0123456789", "abcdefghij", "KLMNO", "        x", "あい", ""]
    );
    assert_eq!((w.rows[1].line, w.rows[1].wrap), (0, 1));
    let (frame, id) = (editor.selected_frame(), editor.selected_window());
    // 折り返した行の文字, 行の右, タブの中, 幅の広い文字
    assert_eq!(frames.position_at(&frame, id, 1, 3), Some(13));
    assert_eq!(frames.position_at(&frame, id, 2, 9), Some(25));
    assert_eq!(frames.position_at(&frame, id, 0, 20), Some(10));
    assert_eq!(frames.position_at(&frame, id, 3, 5), Some(26));
    assert_eq!(frames.position_at(&frame, id, 3, 8), Some(27));
    assert_eq!(frames.position_at(&frame, id, 4, 1), Some(30));
    // 行の番号が見えている行より後ろなら, 最後の行 (本文の終わりの, 空の行). 知らないウィンドウは `None`
    assert_eq!(frames.position_at(&frame, id, 99, 0), Some(32));
    assert_eq!(frames.position_at(&frame, id + 9, 0, 0), None);
}

#[test]
fn test_rows_carry_tokens_region_and_trailing_spaces() {
    let (mut editor, mut frames) = setup("const a = 1;  \n\nx\n", 10, 40);
    let b = editor.current_buffer_mut();
    b.set_mode_name("js-mode");
    b.set_minor_mode("whitespace", true);
    // リージョン: 1 行目の 6 文字目から, 3 行目の始めまで (空行の改行も含む)
    b.set_point(16);
    b.push_mark(6, true);
    let w = window(&mut editor, &mut frames);
    let row = &w.rows[0];
    assert_eq!(row.text, "const·a·=·1;··$");
    assert!(row.tokens.contains(&(0, 5, "keyword".into())));
    assert_eq!(row.trailing, [(12, 14)]);
    assert_eq!(row.region, [(6, 14)]);
    assert!(row.region_eol);
    assert!(w.rows[1].region_eol);
    assert!(!w.rows[2].region_eol);
    assert_eq!(w.cursor, Some((2, 0)));
}

#[test]
fn test_truncated_lines_start_from_the_horizontal_scroll() {
    let (mut editor, mut frames) = setup("あいうえお\n", 5, 4);
    frames.set_display(true, None);
    let id = editor.selected_window();
    // 3 マス目から 4 マス. 始めのマスは, 幅の広い文字の後ろ半分なので, 空白にする
    editor.set_window_hscroll(id, 3);
    editor.current_buffer_mut().set_point(3);
    let w = window(&mut editor, &mut frames);
    assert_eq!(w.rows[0].text, " うえ");
    assert_eq!(w.cursor, Some((0, 2)));
    let frame = editor.selected_frame();
    assert_eq!(frames.position_at(&frame, id, 0, 1), Some(2));
}

#[test]
fn test_scroll_moves_the_view_and_keeps_the_cursor_inside() {
    let (mut editor, mut frames) = setup(&numbered(50), 5, 20);
    window(&mut editor, &mut frames);
    let id = editor.selected_window();
    // 下へスクロールすると, カーソルは, 見えている一番上の行へ動く
    frames.scroll(&mut editor, id, 10);
    let w = window(&mut editor, &mut frames);
    assert_eq!((w.top_line, w.rows[0].text.as_str()), (10, "line 10"));
    assert_eq!(w.cursor, Some((0, 0)));
    // 上へスクロールすると, カーソルは, 見えている一番下の行へ動く
    frames.scroll(&mut editor, id, -8);
    let w = window(&mut editor, &mut frames);
    assert_eq!(w.top_line, 2);
    assert_eq!(w.cursor, Some((4, 0)));
    // 本文の外へは, スクロールしない. 知らないウィンドウは, 何もしない
    frames.scroll(&mut editor, id, -100);
    assert_eq!(window(&mut editor, &mut frames).top_line, 0);
    frames.scroll(&mut editor, id + 9, 3);
    frames.scroll(&mut editor, id, 1000);
    assert_eq!(window(&mut editor, &mut frames).top_line, 50);
}

#[test]
fn test_recenter_puts_the_cursor_line_at_the_given_row() {
    let (mut editor, mut frames) = setup(&numbered(50), 10, 20);
    let b = editor.current_buffer_mut();
    b.set_point(b.line_start_position(30));
    frames.recenter(&editor, None);
    assert_eq!(window(&mut editor, &mut frames).top_line, 25);
    frames.recenter(&editor, Some(0));
    assert_eq!(window(&mut editor, &mut frames).top_line, 30);
    frames.recenter(&editor, Some(-1));
    assert_eq!(window(&mut editor, &mut frames).top_line, 21);
}

#[test]
fn test_scroll_selected_moves_by_a_screen_also_when_lines_are_truncated() {
    let (mut editor, mut frames) = setup(&numbered(50), 5, 20);
    frames.set_display(true, None);
    frames.scroll_selected(&mut editor, None, false).unwrap();
    assert_eq!(window(&mut editor, &mut frames).top_line, 3);
    frames.scroll_selected(&mut editor, None, true).unwrap();
    assert_eq!(window(&mut editor, &mut frames).top_line, 0);
    let err = frames.scroll_selected(&mut editor, None, true).unwrap_err();
    assert_eq!(err, "Beginning of buffer");
}

#[test]
fn test_scroll_selected_goes_through_wrapped_lines() {
    let (mut editor, mut frames) = setup(&format!("{}\n", "0123456789".repeat(8)).repeat(3), 6, 10);
    let mut tops = Vec::new();
    while frames.scroll_selected(&mut editor, None, false).is_ok() {
        let w = window(&mut editor, &mut frames);
        tops.push((w.rows[0].line, w.rows[0].wrap));
        assert!(w.cursor.is_some());
    }
    assert_eq!(tops, [(0, 4), (1, 0), (1, 4), (2, 0), (2, 4)]);
}

#[test]
fn test_window_frame_names_the_shown_part_of_the_buffer() {
    let mut editor = Editor::new();
    let text: String = (0..100).map(|n| format!("{n}\n")).collect();
    editor.current_buffer_mut().load(&text);
    let mut frames = FrameBuilder::new();
    let (frame, id) = (editor.selected_frame(), editor.selected_window());
    frames.set_heights(&frame, &[(id, 10)]);
    let mut position = |editor: &mut Editor, line: usize| {
        let pos = editor.current_buffer().line_start_position(line);
        editor.current_buffer_mut().set_point(pos);
        frames.scroll(editor, id, line as i64);
        frames.build(editor, "").windows.remove(0).position
    };
    assert_eq!(position(&mut editor, 0), "Top");
    assert!(position(&mut editor, 50).ends_with('%'));
    assert_eq!(position(&mut editor, 100), "Bot");
}

#[test]
fn test_position_counts_folded_text_and_cut_lines() {
    // 改行で終わらない本文の終わりを隠しても, 全て見えている
    let (mut editor, mut frames) = setup("a\nbb\ncc", 10, 5);
    assert_eq!(window(&mut editor, &mut frames).position, "All");
    editor.current_buffer_mut().set_invisible(4, 7, true, true);
    assert_eq!(window(&mut editor, &mut frames).position, "All");
    // 折り返した最後の行が途中までなら, 終わりは見えていない
    let (mut editor, mut frames) = setup(&"0123456789".repeat(8), 4, 10);
    assert_eq!(window(&mut editor, &mut frames).position, "Top");
}
