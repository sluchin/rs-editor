//! `string-rectangle` の入力中のプレビューの試験.

mod common;

use common::Fixture;

#[test]
fn test_string_rectangle_shows_the_result_while_typing() {
    let mut fx = Fixture::sized(10, 40, &[]).unwrap();
    fx.app
        .eval("(insert \"abcd\\ne\\nfghi\") (goto-char 2) (set-mark (point)) (goto-char 11)")
        .unwrap();
    // 入力の途中で, 画面に結果を出し, 本文は変えない
    fx.feed("X Y");
    fx.press("C-x r t");
    // 答えを打ち終える前にキーが無くなると, やめる. 置き換えは残らない
    assert_eq!(fx.text(), "abcd\ne\nfghi");
    assert!(fx
        .app
        .host()
        .editor()
        .current_buffer()
        .previews()
        .is_empty());
    let shown: Vec<String> = fx
        .frames
        .lock()
        .unwrap()
        .iter()
        .flat_map(|f| f.lines())
        .collect();
    assert!(shown.iter().any(|l| l.starts_with("aXYd")), "{shown:?}");
    // 短い行は, 空白で桁をそろえる
    assert!(shown.iter().any(|l| l.starts_with("eXY")), "{shown:?}");
    fx.app
        .eval("(goto-char 2) (set-mark (point)) (goto-char 11)")
        .unwrap();
    fx.feed("Z RET");
    fx.press("C-x r t");
    assert_eq!(fx.text(), "aZd\neZ\nfZi");
    // 使わない設定なら, 出さない
    fx.app
        .eval("(set! rectangle-preview #f) (goto-char 1) (set-mark (point)) (goto-char 2)")
        .unwrap();
    fx.feed("RET");
    fx.press("C-x r t");
    assert_eq!(fx.text(), "Zd\neZ\nfZi");
}

#[test]
fn test_a_failing_change_function_shows_the_error() {
    let fx = Fixture::new();
    fx.app
        .eval("(set! minibuffer-change-function (lambda (input) (car 1)))")
        .unwrap();
    fx.feed("RET");
    assert_eq!(fx.app.eval("(read-string \"x: \")").unwrap(), "\"\"");
    assert!(!fx.app.message().is_empty());
    // リストでない項目は, 無視する
    fx.app
        .eval("(set-preview-overlays '(1 (1 1 \"a\")))")
        .unwrap();
    assert_eq!(fx.app.host().editor().current_buffer().previews().len(), 1);
}
