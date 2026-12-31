//! ウィンドウの見えている行のための計算 (`core/src/view.rs`) と, 画面が表示をずらせないときのスクロールのテスト.

use rseditor_core::buffer::Buffer;
use rseditor_core::editor::Editor;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;
use rseditor_core::view::{
    follows_output, keep_point_visible, place_top, scroll_amount, scrolled_top, wheeled_top,
    window_rows, Display, Pane, Top,
};

#[test]
fn test_scroll_amount_follows_the_prefix_argument() {
    let number = Value::Number(3.0);
    let universal = Value::List(vec![Value::Number(16.0)].into());
    let empty = Value::List(Vec::new().into());
    let minus = Value::Symbol("-".to_string());
    // 省けば, 窓の行の数より 2 行少ない数. 下向きなら, 逆
    assert_eq!(scroll_amount(None, 10, false), 8);
    assert_eq!(scroll_amount(None, 10, true), -8);
    assert_eq!(scroll_amount(None, 1, false), 1);
    assert_eq!(scroll_amount(Some(&number), 10, false), 3);
    assert_eq!(scroll_amount(Some(&universal), 10, false), 16);
    assert_eq!(scroll_amount(Some(&empty), 10, false), 8);
    assert_eq!(scroll_amount(Some(&minus), 10, false), -8);
}

#[test]
fn test_shell_and_terminal_buffers_follow_their_output() {
    let mut buffer = Buffer::new("a");
    assert!(!follows_output(&buffer));
    buffer.set_mode_name("shell-mode");
    assert!(follows_output(&buffer));
}

#[test]
fn test_scrolling_moves_point_when_the_screen_cannot_scroll() {
    /// 何も受け持たない画面 (表示をずらせず, 窓の行の数も答えない).
    struct Ui;
    impl Host for Ui {
        fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
            Err(format!("ui: {op}").into())
        }
    }
    let mut editor = Editor::new();
    let text: String = (0..50).map(|i| format!("{i}\n")).collect();
    editor.current_buffer_mut().load(&text);
    let host = EditorHost::new(editor, Ui);
    let evaluator = rseditor_core::scheme::loadup::evaluator();
    // 窓の行の数が分からなければ, 20 行とみなし, 18 行動く
    evaluator.eval_with("(scroll-up)", &host).unwrap();
    let editor = host.editor();
    let buffer = editor.current_buffer();
    assert_eq!(buffer.line_of_position(buffer.point()), 18);
}

fn buffer(text: &str) -> Buffer {
    let mut buffer = Buffer::new("a");
    buffer.insert(text);
    buffer
}

fn pane(rows: usize, width: usize) -> Pane {
    Pane {
        rows,
        width,
        display: Display::default(),
    }
}

#[test]
fn test_place_top_reaches_the_end_of_a_long_buffer() {
    // 行の数の 2 乗の手間だと, 終わらない
    let b = buffer(&"abc\n".repeat(50_000));
    let top = place_top(&b, Top::default(), &pane(40, 80), true);
    assert_eq!(top, Top::line(50_000 - 39));
    // 見えていれば動かさず, カーソルが上にあれば, その行にする
    assert_eq!(
        place_top(&b, Top::line(49_990), &pane(40, 80), true).line,
        49_990
    );
    assert_eq!(place_top(&b, Top::line(3), &pane(40, 80), false).line, 3);
    let mut b = b;
    b.set_point(0);
    assert_eq!(place_top(&b, top, &pane(40, 80), true), Top::default());
}

#[test]
fn test_scrolling_counts_screen_rows() {
    // 4 行に折り返す行が 5 つ (と, 最後の空の行)
    let mut b = buffer(&format!("{}\n", "a".repeat(40)).repeat(5));
    let p = pane(6, 10);
    b.set_point(0);
    let mut top = Top::default();
    let mut seen = Vec::new();
    while let Ok(next) = scrolled_top(&b, top, &p, 4) {
        top = next;
        seen.push((top.line, top.row));
        keep_point_visible(&mut b, top, &p);
        assert_eq!(place_top(&b, top, &p, true), top);
    }
    assert_eq!(seen, [(1, 0), (2, 0), (3, 0), (4, 0)]);
    assert_eq!(scrolled_top(&b, top, &p, 4).unwrap_err(), "End of buffer");
    // 行の途中に止まり, 戻れる
    assert_eq!(
        wheeled_top(&b, Top::line(1), &p, 6),
        Top { line: 2, row: 2 }
    );
    assert_eq!(
        wheeled_top(&b, Top { line: 2, row: 2 }, &p, -1),
        Top { line: 2, row: 1 }
    );
    assert_eq!(
        wheeled_top(&b, Top { line: 2, row: 2 }, &p, -5),
        Top { line: 1, row: 1 }
    );
    assert_eq!(wheeled_top(&b, Top::line(1), &p, -99), Top::default());
    assert_eq!(wheeled_top(&b, Top::line(1), &p, 99), Top::line(5));
    let error = scrolled_top(&b, Top::default(), &p, -1).unwrap_err();
    assert_eq!(error, "Beginning of buffer");
}

#[test]
fn test_a_line_taller_than_the_window_is_scrolled() {
    let mut b = buffer(&format!("{}\nend", "0123456789".repeat(10)));
    let p = pane(4, 10);
    // カーソルのある画面の行が見えるように, 行の途中から出す
    b.set_point(75);
    let top = place_top(&b, Top::default(), &p, true);
    assert_eq!(top, Top { line: 0, row: 4 });
    let shown = window_rows(&b, &[], top, &p);
    assert_eq!(shown.cursor, Some((3, 5)));
    assert_eq!(shown.rows[0].wrap, 4);
    // 前の一番上の行が, カーソルより後ろか, 前の行の途中でも, カーソルが見えるように直す
    b.set_point(5);
    assert_eq!(place_top(&b, top, &p, true), Top::default());
    b.set_point(102);
    assert_eq!(place_top(&b, top, &p, true), Top::line(1));
    assert_eq!(
        place_top(&b, Top { line: 0, row: 8 }, &p, true),
        Top { line: 0, row: 8 }
    );

    // カーソルは, 見えている画面の行へ動く
    b.set_point(0);
    keep_point_visible(&mut b, Top { line: 0, row: 3 }, &p);
    assert_eq!(b.point(), 30);
    keep_point_visible(&mut b, Top { line: 0, row: 3 }, &p);
    assert_eq!(b.point(), 30);
    b.set_point(102);
    keep_point_visible(&mut b, Top::default(), &p);
    assert_eq!(b.point(), 30);
    // 幅が広がって行の数が減れば, その行の最後にする
    let wide = pane(4, 50);
    assert_eq!(
        place_top(&b, Top { line: 0, row: 9 }, &wide, false),
        Top { line: 0, row: 1 }
    );
}
