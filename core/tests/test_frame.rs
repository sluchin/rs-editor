//! 描く内容 (`frame`) のテスト.

use rseditor_core::buffer::{ChangeKind, Highlight};
use rseditor_core::editor::{Editor, FrameInfo};
use rseditor_core::frame::{BufferFrame, Frame, FrameBuilder, RowFrame};
use rseditor_core::window::Direction;

/// 選んでいるウィンドウの, 見えている行.
fn rows(editor: &mut Editor, frames: &mut FrameBuilder) -> Vec<RowFrame> {
    let frame = frames.build(editor, "");
    let selected = frame.selected;
    let window = frame.windows.into_iter().find(|w| w.id == selected);
    window.unwrap().rows
}

#[test]
fn test_frame_sends_the_text_only_of_the_buffers_asked_for() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    editor.current_buffer_mut().insert("hello");
    let frame = frames.build(&mut editor, "hi");
    assert_eq!(frame.message, "hi");
    assert_eq!(frame.selected, 1);
    assert_eq!(frame.windows.len(), 1);
    assert_eq!(frame.windows[0].buffer, "*scratch*");
    assert_eq!(frame.windows[0].point, 5);
    assert_eq!(frame.windows[0].width, 100.0);
    let scratch = &frame.buffers[0];
    // 頼まれていなければ, 本文を送らない
    assert_eq!(scratch.text, None);
    assert!(scratch.modified);
    // 頼まれたら, 全体を送る. 書き換えなければ, 送らない
    frames.set_text_buffers(&["*scratch*".to_string()]);
    let text = |frames: &mut FrameBuilder, editor: &mut Editor| {
        frames.build(editor, "").buffers[0].text.clone()
    };
    assert_eq!(text(&mut frames, &mut editor).as_deref(), Some("hello"));
    assert_eq!(text(&mut frames, &mut editor), None);
    editor.current_buffer_mut().insert("!");
    assert_eq!(text(&mut frames, &mut editor).as_deref(), Some("hello!"));
    // 送り直す
    frames.reset();
    assert_eq!(text(&mut frames, &mut editor).as_deref(), Some("hello!"));
    // 頼まれなくなったら忘れ, また頼まれたら, 全体を送る
    frames.set_text_buffers(&[]);
    assert_eq!(text(&mut frames, &mut editor), None);
    frames.set_text_buffers(&["*scratch*".to_string()]);
    assert_eq!(text(&mut frames, &mut editor).as_deref(), Some("hello!"));
}

#[test]
fn test_frame_of_windows_and_buffers() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    let b = editor.get_buffer_create("other");
    b.insert("ab\ncd");
    b.set_file(Some("/tmp/other.txt".to_string()));
    b.set_read_only(true);
    b.set_directory(Some("/tmp".to_string()));
    let frame = frames.build(&mut editor, "");
    let other = &frame.buffers[1];
    assert_eq!(other.name, "other");
    assert_eq!(other.file.as_deref(), Some("/tmp/other.txt"));
    assert_eq!(other.directory.as_deref(), Some("/tmp"));
    assert!(other.read_only);
    // 窓を分けて出す. 行の数と, カーソルの行と桁も送る
    let w = editor.split_window(Direction::Right);
    editor.set_window_buffer(w, "other").unwrap();
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.windows.len(), 2);
    assert_eq!(frame.windows[1].left, 50.0);
    let window = &frame.windows[1];
    assert_eq!((window.lines, window.line, window.column), (2, 2, 2));
}

#[test]
fn test_rows_carry_the_faces_of_ranges_next_to_the_highlights() {
    let mut editor = Editor::new();
    let b = editor.current_buffer_mut();
    b.load("abcd\nefgh\n");
    b.add_highlight(Highlight {
        regexp: "bc".to_string(),
        face: "hi-yellow".to_string(),
        group: 0,
        fold: false,
        js: false,
    });
    // 2 行にまたがる範囲と, 別の face
    b.set_range_faces(vec![
        (3, 7, "diff-added".to_string()),
        (8, 9, "ediff-current".to_string()),
    ]);
    let window = FrameBuilder::new().build(&mut editor, "").windows.remove(0);
    let named = |row: usize| -> Vec<(usize, usize, String)> {
        let faces = &window.rows[row].faces;
        faces
            .iter()
            .map(|(a, z, n)| (*a, *z, n.join(" ")))
            .collect()
    };
    assert_eq!(
        named(0),
        [
            (1, 3, "hi-yellow".to_string()),
            (3, 4, "diff-added".to_string())
        ]
    );
    assert_eq!(
        named(1),
        [
            (0, 2, "diff-added".to_string()),
            (3, 4, "ediff-current".to_string())
        ]
    );
}

#[test]
fn test_rows_carry_the_faces_rectangle_and_line_marks() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    let b = editor.current_buffer_mut();
    b.load("ab red\ncd\nef\n");
    let highlight = |regexp: &str, face: &str| Highlight {
        regexp: regexp.to_string(),
        face: face.to_string(),
        group: 0,
        fold: false,
        js: false,
    };
    b.add_highlight(highlight("re", "hi-yellow"));
    b.add_highlight(highlight("ed", ""));
    b.set_overlay_arrow(Some(7));
    b.set_line_changes(None, &[(3, 1, ChangeKind::Insert)]);
    let shown = rows(&mut editor, &mut frames);
    // 重なった強調は, 両方の face を送る (空の名前は, 下線)
    assert_eq!(
        shown[0].faces,
        [
            (3, 4, vec!["hi-yellow".to_string()]),
            (4, 5, vec!["hi-yellow".to_string(), String::new()]),
            (5, 6, vec![String::new()]),
        ]
    );
    assert!(shown[0].underline.is_empty());
    assert!(shown[1].arrow && !shown[0].arrow);
    assert_eq!(
        (shown[1].line_change, shown[2].line_change),
        (None, Some("insert"))
    );
    assert!(!shown[0].line_mark);
    // 矩形の領域は, 行ごとの範囲. リージョンは出さない
    let b = editor.current_buffer_mut();
    b.set_point(9);
    b.push_mark(1, true);
    assert_eq!(rows(&mut editor, &mut frames)[0].region, [(1, 6)]);
    editor.current_buffer_mut().set_rectangle_mark(true);
    let shown = rows(&mut editor, &mut frames);
    assert!(shown[0].region.is_empty());
    assert_eq!(shown[0].marks, [(1, 2, "rectangle")]);
    assert_eq!(shown[1].marks, [(1, 2, "rectangle")]);
}

#[test]
fn test_rows_show_the_matching_paren_in_the_selected_window() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    let b = editor.current_buffer_mut();
    b.load("(a [b) \\(\n");
    editor.set_global_mode("show-paren", true);
    let marks = |editor: &mut Editor, frames: &mut FrameBuilder, point: usize| {
        editor.current_buffer_mut().set_point(point);
        rows(editor, frames)[0].marks.clone()
    };
    // 前の閉じる括弧を先に見る. 種類が違えば, 合わない印
    let mismatch = [(3, 4, "paren-mismatch"), (5, 6, "paren-mismatch")];
    assert_eq!(marks(&mut editor, &mut frames, 6), mismatch);
    assert_eq!(marks(&mut editor, &mut frames, 3), mismatch);
    // 対が無い括弧 (Emacs と同じく, 括弧の種類を見ずに数える) と, `\` の後の括弧
    assert_eq!(
        marks(&mut editor, &mut frames, 0),
        [(0, 1, "paren-mismatch")]
    );
    assert!(marks(&mut editor, &mut frames, 8).is_empty());
    assert!(marks(&mut editor, &mut frames, 1).is_empty());
    // 対になる括弧
    editor.current_buffer_mut().load("(a)\n");
    assert_eq!(
        marks(&mut editor, &mut frames, 3),
        [(0, 1, "paren-match"), (2, 3, "paren-match")]
    );
    // 副モードを切れば, 付けない
    editor.set_global_mode("show-paren", false);
    assert!(marks(&mut editor, &mut frames, 3).is_empty());
}

#[test]
fn test_frame_carries_the_tab_bar() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    let frame = frames.build(&mut editor, "");
    assert!(frame.tabs.is_empty());
    assert_eq!(frame.tab, 0);
    editor.set_tab_bar(vec!["a".to_string(), "b".to_string()], 1);
    assert_eq!(
        editor.tab_bar(),
        (&["a".to_string(), "b".to_string()][..], 1)
    );
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.tabs, vec!["a", "b"]);
    assert_eq!(frame.tab, 1);
}

#[test]
fn test_the_overlay_arrow_is_kept_only_while_its_line_exists() {
    let mut editor = Editor::new();
    editor.current_buffer_mut().load("ab\ncd\n");
    editor.current_buffer_mut().set_overlay_arrow(Some(3));
    assert_eq!(editor.current_buffer().overlay_arrow(), Some(3));
    editor.current_buffer_mut().set_overlay_arrow(Some(99));
    assert_eq!(editor.current_buffer().overlay_arrow(), None);
    editor.current_buffer_mut().set_overlay_arrow(Some(3));
    editor.current_buffer_mut().load("x");
    assert_eq!(editor.current_buffer().overlay_arrow(), None);
}

/// 2 つのフレーム: F1 は `a` を, F2 (選んでいる) は `b` を出す.
fn two_frames() -> Editor {
    let mut editor = Editor::new();
    editor.get_buffer_create("a").insert("aa");
    editor.get_buffer_create("b").insert("bb");
    let window = editor.selected_window();
    editor.set_window_buffer(window, "a").unwrap();
    let configuration = Some(editor.save_window_configuration());
    editor.set_window_buffer(window, "b").unwrap();
    editor.select_window(window).unwrap();
    let info = |name: &str, configuration| FrameInfo {
        name: name.to_string(),
        configuration,
        tabs: vec!["t".to_string()],
        tab: 0,
    };
    editor.set_frames(vec![info("F1", configuration), info("F2", None)], 1);
    editor
}

/// バッファの描く内容.
fn buffer_of<'a>(frames: &'a [(String, Frame)], frame: usize, name: &str) -> &'a BufferFrame {
    let buffers = &frames[frame].1.buffers;
    buffers.iter().find(|b| b.name == name).unwrap()
}

#[test]
fn test_every_frame_gets_its_own_windows_and_texts() {
    let mut editor = two_frames();
    assert_eq!(editor.frame_names(), ["F1", "F2"]);
    let mut builder = FrameBuilder::new();
    builder.set_text_buffers(&["a".to_string()]);
    let frames = builder.build_all(&mut editor, "hello");
    let names: Vec<&str> = frames.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["F2", "F1"]);
    assert_eq!(frames[0].1.message, "hello");
    assert_eq!(frames[1].1.message, "");
    assert_eq!(frames[1].1.tabs, ["t"]);
    assert_eq!(frames[0].1.windows[0].buffer, "b");
    assert_eq!(frames[1].1.windows[0].rows[0].text, "aa");
    // 本文は, フレームごとに送る
    for frame in 0..2 {
        assert_eq!(buffer_of(&frames, frame, "a").text.as_deref(), Some("aa"));
        assert_eq!(buffer_of(&frames, frame, "b").text, None);
    }
    // 画面を作り直したフレームにだけ, 送り直す
    builder.reset_frame("F1");
    let frames = builder.build_all(&mut editor, "");
    assert_eq!(buffer_of(&frames, 0, "a").text, None);
    assert!(buffer_of(&frames, 1, "a").text.is_some());
}

#[test]
fn test_a_killed_buffer_is_replaced_in_the_other_frames() {
    let mut editor = two_frames();
    editor.kill_buffer("a").unwrap();
    let frames = FrameBuilder::new().build_all(&mut editor, "");
    assert_eq!(frames[1].1.windows[0].buffer, "b");
}

#[test]
fn test_control_characters_are_colored_as_escape_glyphs() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    editor.current_buffer_mut().insert("a\u{1}\tb\u{7f}");
    let row = rows(&mut editor, &mut frames).remove(0);
    assert_eq!(row.text, "a^A     b^?");
    let tokens: Vec<(usize, usize, &str)> = row
        .tokens
        .iter()
        .map(|(from, to, class)| (*from, *to, class.as_ref()))
        .collect();
    assert_eq!(tokens, [(1, 3, "escape-glyph"), (9, 11, "escape-glyph")]);
}
