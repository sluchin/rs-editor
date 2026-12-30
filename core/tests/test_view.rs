//! ウィンドウの見えている行のための計算 (`core/src/view.rs`) と, 画面が表示をずらせないときのスクロールのテスト.

use rseditor_core::buffer::Buffer;
use rseditor_core::editor::Editor;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;
use rseditor_core::view::{follows_output, scroll_amount};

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
