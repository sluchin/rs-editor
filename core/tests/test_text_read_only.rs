//! 書き換えられない文字の範囲 (Emacs のテキストプロパティ `read-only`) のテスト.

use rseditor_core::buffer::Buffer;
use rseditor_core::editor::Editor;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::evaluator::Evaluator;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

fn text_buffer() -> Buffer {
    // 0123456789
    Buffer::with_text("t", "abcdefghij")
}

#[test]
fn test_edits_inside_the_range_are_refused() {
    let mut b = text_buffer();
    b.set_text_read_only(2, 6, true);
    assert!(b.text_read_only_at(2) && b.text_read_only_at(5));
    assert!(!b.text_read_only_at(1) && !b.text_read_only_at(6));
    // 中での挿入と, 重なる削除は, 断る
    let err = b.insert_at(4, "X").unwrap_err();
    assert_eq!(err.to_string(), "Text is read-only");
    b.set_point(4);
    assert!(b.ensure_insertable().is_err());
    b.set_point(2);
    assert!(b.ensure_insertable().is_ok());
    assert!(b.delete_region(5, 8).is_err());
    assert!(b.delete_region(0, 3).is_err());
    assert!(b.delete_region(3, 4).is_err());
    assert_eq!(b.text().to_string(), "abcdefghij");
    // 前の端での挿入と, 外の削除は, 許す (後ろの端は, 断る)
    b.insert_at(2, "X").unwrap();
    assert!(b.insert_at(7, "Y").is_err());
    b.insert_at(8, "Y").unwrap();
    assert_eq!(b.text().to_string(), "abXcdefgYhij");
    b.delete_region(0, 2).unwrap();
    b.delete_region(6, 8).unwrap();
    assert_eq!(b.text().to_string(), "Xcdefgij");
    // 範囲は, 文字についてずれる (範囲の前の 1 文字が残った)
    assert!(b.text_read_only_at(1) && b.text_read_only_at(4));
    assert!(!b.text_read_only_at(0) && !b.text_read_only_at(5));
}

#[test]
fn test_ranges_join_split_and_clear() {
    let mut b = text_buffer();
    // 逆の順でも, 終わりがバッファの外でも良い
    b.set_text_read_only(4, 2, true);
    b.set_text_read_only(4, 100, true);
    assert!(b.text_read_only_at(2) && b.text_read_only_at(9));
    // つながる
    b.set_text_read_only(1, 3, true);
    assert!(b.text_read_only_at(1));
    // 真ん中だけ外す: 2 つに分かれる
    b.set_text_read_only(4, 6, false);
    assert!(b.text_read_only_at(3) && !b.text_read_only_at(4) && !b.text_read_only_at(5));
    assert!(b.text_read_only_at(6));
    // 離れた範囲には触らない
    b.set_text_read_only(0, 0, true);
    b.set_text_read_only(8, 9, false);
    assert!(b.text_read_only_at(7) && !b.text_read_only_at(8) && b.text_read_only_at(9));
    // 全て外す
    b.clear_text_read_only();
    assert!(!b.text_read_only_at(2));
    b.insert_at(3, "Z").unwrap();
    // 読み込み直すと, 外れる
    b.set_text_read_only(0, 3, true);
    b.load("new text");
    assert!(!b.text_read_only_at(1));
    // 範囲を全部消したら, 範囲は無くなる
    let mut b = text_buffer();
    b.set_text_read_only(3, 5, true);
    b.clear_text_read_only();
    b.set_text_read_only(3, 5, true);
    b.set_text_read_only(3, 5, false);
    b.delete_region(2, 6).unwrap();
    assert!(!b.text_read_only_at(2));
}

#[test]
fn test_stickiness_decides_the_insertions_at_the_ends() {
    // 既定: 前の端は許し, 後ろの端は断る
    let mut b = text_buffer();
    b.set_text_read_only(2, 6, true);
    assert!(b.insert_at(2, "X").is_ok());
    let mut b = text_buffer();
    b.set_text_read_only(2, 6, true);
    assert!(b.insert_at(6, "X").is_err());
    // front-sticky: 前の端も断る. rear-nonsticky: 後ろの端は許す
    let mut b = text_buffer();
    b.put_text_read_only(2, 6, true, true, false, false);
    assert!(b.insert_at(2, "X").is_err());
    assert!(b.insert_at(6, "X").is_ok());
    // 粘りが違う範囲は, つなげない
    let mut b = text_buffer();
    b.put_text_read_only(0, 3, true, true, false, false);
    b.put_text_read_only(3, 6, true, false, true, false);
    assert!(b.text_read_only_at(2) && b.text_read_only_at(3));
    assert!(b.insert_at(3, "X").is_ok());
}

#[test]
fn test_lazy_ranges_work_after_the_first_change_of_their_line() {
    // 0123456789 の後ろに, 行を足す
    let mut b = Buffer::with_text("t", "abc\ndef\nghi\n");
    // 各行の始めの 2 文字
    b.put_text_read_only(0, 2, true, false, true, true);
    b.put_text_read_only(4, 6, true, false, true, true);
    b.put_text_read_only(8, 10, true, false, true, true);
    assert!(!b.text_read_only_at(0));
    // 2 行目の最初の変更は, 通る (読み込み専用の所でも)
    b.delete_region(4, 5).unwrap();
    assert!(b.text_read_only_at(4));
    // 同じ行は, 次から断る. 1 行目と 3 行目は, まだ
    assert!(b.insert_at(5, "X").is_err());
    assert!(!b.text_read_only_at(0));
    b.insert_at(1, "X").unwrap();
    assert!(b.delete_region(0, 1).is_err());
    // 範囲にまたがる削除は, 触る行全てに効く
    b.delete_region(9, 10).unwrap();
    assert!(b.delete_region(8, 9).is_err());
    // 外すときは, 遅らせているものも外す
    let mut b = Buffer::with_text("t", "abc\ndef\n");
    b.put_text_read_only(0, 2, true, false, true, true);
    b.put_text_read_only(4, 6, true, false, true, true);
    b.set_text_read_only(0, 5, false);
    b.insert_at(1, "X").unwrap();
    assert!(!b.text_read_only_at(1));
    // 遅らせたものを, 遅らせないもので外す, 遅らせないものを遅らせるもので外す
    b.put_text_read_only(0, 8, true, false, true, false);
    b.put_text_read_only(2, 3, false, false, true, true);
    assert!(!b.text_read_only_at(2) && b.text_read_only_at(1));
    b.put_text_read_only(0, 2, true, false, true, true);
    b.put_text_read_only(0, 1, false, false, true, false);
    b.clear_text_read_only();
    assert!(!b.text_read_only_at(0));
    // 最後の行の後ろ (バッファの終わり) の変更でも, 終わりの文字の範囲が効く
    let mut b = Buffer::with_text("t", "abc\n");
    b.put_text_read_only(3, 4, true, false, true, true);
    b.insert_at(4, "x").unwrap();
    assert!(b.delete_region(3, 4).is_err());
}

#[test]
fn test_inhibit_read_only_lets_the_text_change() {
    let mut b = text_buffer();
    b.set_text_read_only(2, 6, true);
    assert!(b.delete_region(3, 4).is_err());
    b.set_inhibit_text_read_only(true);
    b.delete_region(3, 4).unwrap();
    b.insert_at(3, "Z").unwrap();
    b.set_inhibit_text_read_only(false);
    assert!(b.delete_region(3, 4).is_err());
}

fn eval(code: &str) -> Result<String, String> {
    struct Ui;
    impl Host for Ui {
        fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
            Err(format!("ui: {op}").into())
        }
    }
    let host = EditorHost::new(Editor::new(), Ui);
    rseditor_core::scheme::loadup::evaluator()
        .eval_with(code, &host)
        .map(|out| out.lines().last().unwrap_or("").to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn test_the_text_property_procedures() {
    let program = "(insert \"abcdefghij\")
                   (put-text-property 3 6 'read-only #t)
                   (list (get-text-property 3 'read-only) (get-text-property 6 'read-only)
                         (get-text-property 4 'face)
                         (condition-case e (begin (goto-char 4) (insert \"x\") 'inserted) (error (error-message-string e))))";
    assert_eq!(eval(program).unwrap(), "(#t #f #f \"Text is read-only\")");
    // 外す: 性質の並びに read-only が無ければ, 外さない
    let program = "(insert \"abcdefghij\")
                   (put-text-property 3 6 'read-only #t)
                   (remove-text-properties 3 6 '(face nil))
                   (remove-text-properties 3 6 'read-only)
                   (define a (get-text-property 4 'read-only))
                   (remove-text-properties 3 6 '(read-only nil))
                   (list a (get-text-property 4 'read-only))";
    assert_eq!(eval(program).unwrap(), "(#t #f)");
    // read-only 以外の性質は, 断る
    let err = eval("(insert \"abc\") (put-text-property 1 2 'face 'bold)").unwrap_err();
    assert!(err.contains("Unsupported text property: face"), "{err}");
    // put-read-only-text: 行の最初の変更だけ通る. set-inhibit-read-only で書き換える
    let program = "(insert \"abcdefghij\")
                   (put-read-only-text 3 6 #f #f #t)
                   (goto-char 4)
                   (insert \"x\")
                   (define first (get-text-property 4 'read-only))
                   (define second (condition-case e (insert \"y\") (error (error-message-string e))))
                   (set-inhibit-read-only #t)
                   (insert \"z\")
                   (list first second (get-text-property 4 'read-only))";
    assert_eq!(eval(program).unwrap(), "(#t \"Text is read-only\" #t)");
    // kill-region: 書き換えられない文字は, kill-ring に写してから, バッファの名前を添えて知らせる
    let program = "(insert \"abcdefghij\")
                   (put-text-property 3 6 'read-only #t)
                   (define e (condition-case e (kill-region 2 8) (error (error-message-string e))))
                   (list e (current-kill 0) (buffer-string))";
    assert_eq!(
        eval(program).unwrap(),
        "(\"Text is read-only: #<buffer *scratch*>\" \"bcdefg\" \"abcdefghij\")"
    );
    // ほかのエラー (バッファ全体が読み込み専用) は, そのまま
    let err = eval("(insert \"abc\") (set-buffer-read-only #t) (kill-region 1 2)").unwrap_err();
    assert!(err.contains("read-only"), "{err}");
    let err = eval("(insert \"abc\") (kill-region 1 100)").unwrap_err();
    assert!(err.contains("Args out of range"), "{err}");
    // 値が偽なら, 外す
    let program = "(insert \"abcdefghij\")
                   (put-text-property 3 6 'read-only #t)
                   (put-text-property 1 11 'read-only #f)
                   (get-text-property 4 'read-only)";
    assert_eq!(eval(program).unwrap(), "#f");
}

#[test]
fn test_char_from_name_like_emacs() {
    // 期待値は, `emacs -Q --batch` の結果 (`tests/batch/cases/97`)
    let program = "(list (char-from-name \"GREEK SMALL LETTER ALPHA\")
                         (char-from-name \"greek small letter alpha\")
                         (char-from-name \"greek small letter alpha\" #t)
                         (char-from-name \"greek_small_letter_alpha\" #t)
                         (char-from-name \"NO SUCH NAME\"))";
    assert_eq!(eval(program).unwrap(), "(945 #f 945 #f #f)");
    assert!(eval("(char-from-name 1)").is_err());
}

#[test]
fn test_default_directory_follows_the_buffer() {
    struct Ui;
    impl Host for Ui {
        fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
            Err(format!("ui: {op}").into())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    std::fs::write(path.join("f.txt"), "x").unwrap();
    let host = EditorHost::new(Editor::new(), Ui);
    let evaluator = rseditor_core::scheme::loadup::evaluator();
    let last = |code: &str, evaluator: &Evaluator| {
        evaluator
            .eval_with(code, &host)
            .map(|out| out.lines().last().unwrap_or("").to_string())
            .unwrap()
    };
    // ディレクトリが無いバッファ: 起動したディレクトリ (決めていなければ, 今のディレクトリ)
    let here = std::env::current_dir().unwrap();
    assert_eq!(
        last("default-directory", &evaluator),
        format!("\"{}/\"", here.display())
    );
    evaluator.set_default_directory(path.join("start"));
    assert_eq!(
        last("default-directory", &evaluator),
        format!("\"{}/start/\"", path.display())
    );
    // ファイルを訪れたバッファ (set-buffer-file-name で足す) と, dired のバッファのディレクトリ
    evaluator
        .eval_with(
            &format!("(files--set-buffer-file-name \"{}/f.txt\")", path.display()),
            &host,
        )
        .unwrap();
    assert_eq!(
        last("default-directory", &evaluator),
        format!("\"{}/\"", path.display())
    );
    assert_eq!(
        last("(expand-file-name \"g.txt\")", &evaluator),
        format!("\"{}/g.txt\"", path.display())
    );
    evaluator
        .eval_with(
            &format!("(set-buffer-directory \"{}/sub\")", path.display()),
            &host,
        )
        .unwrap();
    assert_eq!(
        last("default-directory", &evaluator),
        format!("\"{}/sub/\"", path.display())
    );
}
