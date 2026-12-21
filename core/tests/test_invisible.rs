//! 見えない文字の範囲 (Emacs のテキストプロパティ `invisible`) のテスト.

use rseditor_core::buffer::Buffer;
use rseditor_core::editor::Editor;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::evaluator::Evaluator;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

fn text_buffer() -> Buffer {
    Buffer::with_text("t", "abcdefghij\nline2\nline3\n")
}

#[test]
fn test_ranges_merge_split_and_move_with_edits() {
    let mut b = text_buffer();
    assert!(!b.has_invisible());
    b.set_invisible(5, 2, true, true);
    assert!(b.has_invisible());
    assert!(b.invisible_at(2) && b.invisible_at(4) && !b.invisible_at(5) && !b.invisible_at(1));
    assert!(b.ellipsis_at(3));
    // 重なる, 同じ種類は 1 つに, 違う種類は, 新しい方が上書きする
    b.set_invisible(4, 8, true, true);
    assert_eq!(b.invisible_ranges(), &[(2, 8, true)]);
    b.set_invisible(3, 5, true, false);
    assert_eq!(
        b.invisible_ranges(),
        &[(2, 3, true), (3, 5, false), (5, 8, true)]
    );
    assert!(b.invisible_at(3) && !b.ellipsis_at(3) && b.ellipsis_at(6));
    // 戻す: 範囲の一部を外すと, 残りが分かれる. 範囲の外は何も起きない
    b.set_invisible(0, 100, false, false);
    assert!(!b.has_invisible());
    b.set_invisible(2, 8, true, true);
    b.set_invisible(4, 6, false, false);
    assert_eq!(b.invisible_ranges(), &[(2, 4, true), (6, 8, true)]);
    b.set_invisible(20, 30, false, false);
    b.set_invisible(0, 1, true, false);
    assert_eq!(b.invisible_ranges().len(), 3);
    // 範囲の中への挿入は, 範囲を分け, 入れた文字は見える. 前の端では後ろへずれ, 後ろの端では伸びない
    let mut b = text_buffer();
    b.set_invisible(2, 6, true, true);
    b.insert_at(4, "XY").unwrap();
    assert_eq!(b.invisible_ranges(), &[(2, 4, true), (6, 8, true)]);
    b.insert_at(2, "Q").unwrap();
    assert_eq!(b.invisible_ranges(), &[(3, 5, true), (7, 9, true)]);
    b.insert_at(9, "Z").unwrap();
    assert_eq!(b.invisible_ranges(), &[(3, 5, true), (7, 9, true)]);
    b.insert_at(0, "!").unwrap();
    assert_eq!(b.invisible_ranges(), &[(4, 6, true), (8, 10, true)]);
    // 削除: 範囲が縮み, 消えた範囲はなくなる
    b.delete_region(5, 9).unwrap();
    assert_eq!(b.invisible_ranges(), &[(4, 5, true), (5, 6, true)]);
    b.delete_region(0, 20).unwrap();
    assert!(!b.has_invisible());
    // 読み込み直すと, 隠した範囲は消える
    b.set_invisible(0, 0, true, true);
    let mut b = text_buffer();
    b.set_invisible(1, 3, true, true);
    b.load("new");
    assert!(!b.has_invisible());
    assert_eq!(b.line_start_position(0), 0);
}

fn eval_with(core_folding: bool, code: &str) -> Result<String, String> {
    struct Ui;
    impl Host for Ui {
        fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
            Err(format!("ui: {op}").into())
        }
    }
    let mut editor = Editor::new();
    editor.core_folding = core_folding;
    let host = EditorHost::new(editor, Ui);
    Evaluator::new()
        .eval_with(code, &host)
        .map(|out| out.lines().last().unwrap_or("").to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn test_the_text_property_procedures() {
    let program = "(insert \"abcdefghij\")
                   (put-text-property 3 6 'invisible #t)
                   (define a (list (invisible-p 3) (invisible-p 6) (get-text-property 4 'invisible)
                                   (get-text-property 4 'face)))
                   (remove-text-properties 3 6 '(invisible nil))
                   (list a (invisible-p 4))";
    assert_eq!(eval_with(true, program).unwrap(), "((#t #f #t #f) #f)");
}

#[test]
fn test_outline_procedures_are_the_editors_when_the_screen_does_not_fold() {
    let program = "(insert \"abcdefghij\")
                   (outline-flag-region 3 6 #t)
                   (define a (list (outline-invisible-p 4) (outline-invisible-p 7) (outline-invisible-p)))
                   (outline-flag-region 6 3 #f)
                   (list a (outline-invisible-p 4))";
    assert_eq!(eval_with(true, program).unwrap(), "((#t #f #f) #f)");
    // 画面が受け持つなら, 画面に頼む (ここでは頼む先が無い)
    let err = eval_with(false, "(outline-flag-region 1 2 #t)").unwrap_err();
    assert!(err.contains("ui: outline-flag-region"), "{err}");
}
