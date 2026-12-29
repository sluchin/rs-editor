//! 描く内容 (`frame`) と, 本文の変更の記録のテスト.

use rseditor_core::buffer::{Buffer, Changes, TextChange};
use rseditor_core::editor::{Editor, FrameInfo};
use rseditor_core::frame::{BufferFrame, Frame, FrameBuilder};
use rseditor_core::highlight::{Span, TokenKind};
use rseditor_core::window::Direction;

fn change(from: usize, to: usize, insert: &str) -> TextChange {
    TextChange {
        from,
        to,
        insert: insert.to_string(),
    }
}

#[test]
fn test_changes_are_recorded_in_utf16() {
    let mut b = Buffer::new("a");
    // 作ったばかりのバッファは, 全体を読み直したことにする
    assert_eq!(b.take_changes(), Changes::Reload);
    assert_eq!(b.version(), 0);
    b.insert("😀a");
    b.insert("b");
    b.delete_region(2, 3).unwrap();
    assert_eq!(b.version(), 3);
    assert_eq!(
        b.take_changes(),
        Changes::Edits(vec![
            change(0, 0, "😀a"),
            change(3, 3, "b"),
            change(3, 4, "")
        ])
    );
    assert_eq!(b.take_changes(), Changes::Edits(vec![]));
    // 読み込むと, 全体
    b.load("new");
    assert_eq!(b.take_changes(), Changes::Reload);
    assert_eq!(b.utf16_position(1), 1);
    b.load("😀x");
    assert_eq!(b.utf16_position(1), 2);
    assert_eq!(b.utf16_position(99), 3);
    assert_eq!(b.char_position(2), 1);
    assert_eq!(b.char_position(99), 2);
}

#[test]
fn test_too_many_changes_become_a_reload() {
    let mut b = Buffer::new("a");
    b.take_changes();
    for _ in 0..1001 {
        b.insert("x");
    }
    assert_eq!(b.take_changes(), Changes::Reload);
    // 大きな文字も
    b.insert(&"y".repeat((1 << 20) + 1));
    assert_eq!(b.take_changes(), Changes::Reload);
    // 読み直したことにした後の変更は, 覚えない
    b.insert(&"z".repeat((1 << 20) + 1));
    b.insert("w");
    assert_eq!(b.take_changes(), Changes::Reload);
}

#[test]
fn test_frame_sends_the_text_once_and_then_the_changes() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    editor.current_buffer_mut().insert("hello");
    let frame = frames.build(&mut editor, "hi");
    assert_eq!(frame.message, "hi");
    assert_eq!(frame.selected, 1);
    assert_eq!(frame.windows.len(), 1);
    assert_eq!(frame.windows[0].buffer, "*scratch*");
    assert_eq!(frame.windows[0].point, 5);
    assert_eq!(frame.windows[0].mark, None);
    assert_eq!(frame.windows[0].width, 100.0);
    let scratch = &frame.buffers[0];
    assert_eq!(scratch.text.as_deref(), Some("hello"));
    assert!(scratch.changes.is_empty());
    assert!(scratch.modified);
    // 次は, 変更だけ
    editor.current_buffer_mut().insert("!");
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.buffers[0].text, None);
    assert_eq!(frame.buffers[0].changes, vec![change(5, 5, "!")]);
    // 変えなければ, 何も送らない
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.buffers[0].text, None);
    assert!(frame.buffers[0].changes.is_empty());
    // 送り直す
    frames.reset();
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.buffers[0].text.as_deref(), Some("hello!"));
}

#[test]
fn test_frame_of_windows_marks_and_hidden_buffers() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    let b = editor.get_buffer_create("other");
    b.insert("ab");
    b.set_file(Some("/tmp/other.txt".to_string()));
    b.set_read_only(true);
    b.set_directory(Some("/tmp".to_string()));
    b.add_highlight(rseditor_core::buffer::Highlight {
        regexp: "a+".to_string(),
        face: "hi-yellow".to_string(),
        group: 0,
        fold: true,
        js: false,
    });
    // 出していないバッファは, 本文を送らない
    let frame = frames.build(&mut editor, "");
    let other = &frame.buffers[1];
    assert_eq!(other.name, "other");
    assert_eq!(other.text, None);
    assert_eq!(other.file.as_deref(), Some("/tmp/other.txt"));
    assert_eq!(other.directory.as_deref(), Some("/tmp"));
    assert!(other.read_only);
    assert_eq!(other.highlights[0].regexp, "a+");
    assert_eq!(other.highlights[0].face, "hi-yellow");
    assert_eq!(other.highlights[0].group, 0);
    // 窓を分けて出すと, 全体を送る. マークを使っていれば, リージョンの端も
    let w = editor.split_window(Direction::Right);
    editor.set_window_buffer(w, "other").unwrap();
    let b = editor.get_buffer_mut("other").unwrap();
    b.set_point(2);
    b.push_mark(0, true);
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.windows.len(), 2);
    assert_eq!(frame.windows[1].left, 50.0);
    assert_eq!(frame.windows[1].mark, Some(0));
    assert!(frame.windows[1].rectangle.is_empty());
    // 矩形の領域は, 行ごとの範囲 (UTF-16 の位置) で送る
    let b = editor.get_buffer_mut("other").unwrap();
    b.set_rectangle_mark(true);
    assert_eq!(frames.build(&mut editor, "").windows[1].rectangle, [(0, 2)]);
    assert_eq!(frame.buffers[1].text.as_deref(), Some("ab"));
    // 消したバッファは忘れ, 同じ名前で作り直すと, 全体を送る
    editor.kill_buffer("other").unwrap();
    frames.build(&mut editor, "");
    editor.get_buffer_create("other").insert("new");
    let w = editor.selected_window();
    editor.set_window_buffer(w, "other").unwrap();
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.buffers[1].text.as_deref(), Some("new"));
}

#[test]
fn test_frame_sends_syntax_tokens_for_shown_buffers_in_utf16() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    // 出していないバッファには, 字句を送らない
    let b = editor.get_buffer_create("hidden");
    b.load("int x;");
    b.set_mode_name("c-mode");
    let frame = frames.build(&mut editor, "");
    assert_eq!(frame.buffers[1].tokens, None);
    // 出しているバッファには, UTF-16 の位置で送る (😀 は 2 つ)
    let b = editor.current_buffer_mut();
    b.load("/* 😀 */ int x;");
    b.set_mode_name("c-mode");
    let frame = frames.build(&mut editor, "");
    let kinds: Vec<(usize, usize, &str)> = frame.buffers[0]
        .tokens
        .iter()
        .flatten()
        .map(|t| (t.from, t.to, t.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (0, 3, "comment-delimiter"),
            (3, 5, "comment"),
            (5, 8, "comment-delimiter"),
            (9, 12, "type"),
            (13, 14, "variable-name")
        ]
    );
    // 変わらなければ, 送り直さない. 本文を書き換えるか, 画面を作り直すと, 送る
    editor.current_buffer_mut().set_point(0);
    assert_eq!(frames.build(&mut editor, "").buffers[0].tokens, None);
    editor.current_buffer_mut().insert("int y;\n");
    let tokens = frames.build(&mut editor, "").buffers[0].tokens.clone();
    assert_eq!(tokens.map(|t| t.len()), Some(7));
    frames.reset();
    let tokens = frames.build(&mut editor, "").buffers[0].tokens.clone();
    assert_eq!(tokens.map(|t| t.len()), Some(7));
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
fn test_highlight_regexp_is_translated_for_the_screen() {
    use rseditor_core::search::translate_js;
    use rseditor_core::syntax::Dialect;

    let js = |regexp: &str| translate_js(regexp, Dialect::Scheme).unwrap();
    assert_eq!(js(r"\(a\|b\)"), "(a|b)");
    assert_eq!(js("^a.$"), "^a.$");
    assert_eq!(js("a-b#&~"), "a-b#&~");
    assert_eq!(js(r"\`a\'"), r"(?<![\s\S])a(?![\s\S])");
    assert_eq!(js(r"[a\-]"), r"[a\\-]");
    assert!(js(r"\<a").contains(r"\p{L}"));
    assert!(js("[[:nonascii:]]").starts_with(r"[\u{80}"));
    assert!(translate_js(r"a\{", Dialect::Scheme).is_err());
}

#[test]
fn test_the_overlay_arrow_is_sent_only_while_its_line_exists() {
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

/// バッファの本文と変更.
fn buffer_of<'a>(frames: &'a [(String, Frame)], frame: usize, name: &str) -> &'a BufferFrame {
    let buffers = &frames[frame].1.buffers;
    buffers.iter().find(|b| b.name == name).unwrap()
}

#[test]
fn test_every_frame_gets_its_own_buffers() {
    let mut editor = two_frames();
    assert_eq!(editor.frame_names(), ["F1", "F2"]);
    let mut builder = FrameBuilder::new();
    let frames = builder.build_all(&mut editor, "hello");
    let names: Vec<&str> = frames.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["F2", "F1"]);
    assert_eq!(frames[0].1.message, "hello");
    assert_eq!(frames[1].1.message, "");
    assert_eq!(frames[1].1.tabs, ["t"]);
    assert_eq!(frames[0].1.windows[0].buffer, "b");
    assert_eq!(frames[1].1.windows[0].buffer, "a");
    assert_eq!(buffer_of(&frames, 0, "b").text.as_deref(), Some("bb"));
    assert_eq!(buffer_of(&frames, 0, "a").text, None);
    assert_eq!(buffer_of(&frames, 1, "a").text.as_deref(), Some("aa"));

    // 選んでいないフレームのバッファの変更も, 変更だけを送る
    editor.get_buffer_mut("a").unwrap().insert("!");
    let frames = builder.build_all(&mut editor, "");
    assert_eq!(buffer_of(&frames, 1, "a").text, None);
    assert_eq!(buffer_of(&frames, 1, "a").changes.len(), 1);
}

#[test]
fn test_two_frames_share_the_changes_of_a_buffer() {
    let mut editor = two_frames();
    let window = editor.selected_window();
    editor.set_window_buffer(window, "a").unwrap();
    let mut builder = FrameBuilder::new();
    builder.build_all(&mut editor, "");
    editor.get_buffer_mut("a").unwrap().insert("!");
    let frames = builder.build_all(&mut editor, "");
    for frame in 0..2 {
        assert_eq!(buffer_of(&frames, frame, "a").text, None);
        assert_eq!(buffer_of(&frames, frame, "a").changes.len(), 1);
    }
    // 出していない間に, ほかのフレームが受け取った変更があれば, 次に出すときは全体を送る
    editor.set_window_buffer(window, "b").unwrap();
    editor.get_buffer_mut("a").unwrap().insert("?");
    builder.build_all(&mut editor, "");
    editor.set_window_buffer(window, "a").unwrap();
    let frames = builder.build_all(&mut editor, "");
    let whole = editor.get_buffer("a").unwrap().text();
    assert_eq!(buffer_of(&frames, 0, "a").text, Some(whole));
    assert_eq!(buffer_of(&frames, 1, "a").text, None);
    // 画面を作り直したフレームにだけ, 全体を送る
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
fn test_frame_has_the_line_changes_in_utf16() {
    use rseditor_core::buffer::ChangeKind;
    let mut editor = Editor::new();
    let name = editor.current_buffer().name().to_string();
    let buffer = editor.get_buffer_mut(&name).unwrap();
    buffer.insert("😀\nb\nc");
    buffer.set_line_changes(None, &[(2, 2, ChangeKind::Insert)]);
    let frame = FrameBuilder::new().build(&mut editor, "");
    let changes = &frame
        .buffers
        .iter()
        .find(|b| b.name == name)
        .unwrap()
        .line_changes;
    assert_eq!(
        (changes[0].from, changes[0].to, changes[0].kind),
        (3, 5, "insert")
    );
}

#[test]
fn test_frame_resends_the_faces_when_the_text_before_them_changes() {
    let mut editor = Editor::new();
    let mut frames = FrameBuilder::new();
    let b = editor.current_buffer_mut();
    b.load("ab red");
    b.set_faces(
        0,
        vec![Span {
            start: 3,
            end: 6,
            kind: TokenKind::Comment,
        }],
    );
    let mut places = |editor: &mut Editor| {
        let tokens = frames.build(editor, "").buffers[0].tokens.clone();
        tokens.map(|t| t.iter().map(|t| (t.from, t.to)).collect::<Vec<_>>())
    };
    assert_eq!(places(&mut editor), Some(vec![(3, 6)]));
    assert_eq!(places(&mut editor), None);
    // 文字の数は同じでも, UTF-16 の位置は後ろにずれる
    let b = editor.current_buffer_mut();
    b.delete_region(0, 1).unwrap();
    b.set_point(0);
    b.insert("😀");
    assert_eq!(places(&mut editor), Some(vec![(4, 7)]));
}
