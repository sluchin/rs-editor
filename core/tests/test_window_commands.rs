//! ウィンドウのコマンド (`lisp/window.scm`) のテスト.
//! バッチの Emacs には窓が 1 つしか無いので, Emacs との比べは無く, ここで窓の動きを試す.

use std::collections::VecDeque;
use std::sync::Mutex;

use rseditor_core::editor::Editor;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

/// 答えを並べる画面の偽物 (窓の高さは 5 行).
#[derive(Default)]
struct Ui {
    answers: Mutex<VecDeque<String>>,
}

impl Host for Ui {
    fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        match op {
            "message" => Ok(Value::Nil),
            "window-body-height" => Ok(Value::Number(5.0)),
            "recenter" => Ok(Value::Nil),
            "read-string" | "read-key" | "read-file-name" | "completing-read" => self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .map(Value::String)
                .ok_or_else(|| "no answer".into()),
            other => Err(format!("ui: {other}").into()),
        }
    }
}

/// 式を評価して, 最後の行を返す (失敗は `error: 理由`).
fn eval_with(answers: &[&str], code: &str) -> String {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let mut editor = Editor::new();
    // 窓の高さは 24 行 (最後の 1 行は, ミニバッファ), 幅は 80 桁
    editor.set_screen_size(25, 80);
    let host = EditorHost::new(editor, Ui::default());
    host.ui()
        .answers
        .lock()
        .unwrap()
        .extend(answers.iter().map(|a| a.to_string()));
    ev.eval_with(include_str!("../../lisp/simple.scm"), &host)
        .unwrap();
    match ev.eval_with(code, &host) {
        Ok(value) => value.lines().last().unwrap_or("").to_string(),
        Err(message) => format!("error: {message}"),
    }
}

fn eval(code: &str) -> String {
    eval_with(&[], code)
}

/// 本文の 30 行を持つバッファ `big` を 2 番目の窓に出した状態を作る式 (選んでいる窓は 1 番目で, `*scratch*` を出す).
const TWO_WINDOWS: &str = "(set-buffer (get-buffer-create \"big\")) \
    (let loop ((i 0)) (if (< i 30) (begin (insert (format \"line%d\\n\" i)) (loop (+ i 1))))) \
    (goto-char 1) (set-buffer \"*scratch*\") \
    (split-window 'below) (set-window-buffer (car (cdr (window-screen-list))) \"big\")";

/// 2 番目の窓のバッファの, 点の行 (1 から).
const OTHER_LINE: &str = "(with-current-buffer \"big\" \
    (length (split-string (buffer-substring 1 (point)) \"\\n\")))";

#[test]
fn test_switch_to_buffer_other_window_and_display_buffer() {
    assert_eq!(
        eval(
            "(switch-to-buffer-other-window \"other\") \
             (list (buffer-name) (length (window-screen-list)) (= (selected-window) (car (window-screen-list))))"
        ),
        "(\"other\" 2 #f)"
    );
    // 名前を読む (既定は別のバッファ)
    assert_eq!(
        eval_with(&["foo"], "(switch-to-buffer-other-window) (buffer-name)"),
        "\"foo\""
    );
    assert_eq!(
        eval_with(
            &[""],
            "(switch-to-buffer-other-window) (length (window-screen-list))"
        ),
        "1"
    );
    // display-buffer は, 選んだ窓を変えない
    assert_eq!(
        eval(
            "(display-buffer \"shown\") \
             (list (buffer-name) (length (window-screen-list)) (window-buffer (car (cdr (window-screen-list)))))"
        ),
        "(\"*scratch*\" 2 \"shown\")"
    );
    assert_eq!(
        eval_with(
            &["asked"],
            "(display-buffer) (window-buffer (car (cdr (window-screen-list))))"
        ),
        "\"asked\""
    );
    assert_eq!(
        eval_with(&[""], "(display-buffer) (length (window-screen-list))"),
        "1"
    );
}

#[test]
fn test_next_and_previous_buffer() {
    assert_eq!(eval("(next-buffer)"), "error: No other buffer to show");
    assert_eq!(
        eval(
            "(get-buffer-create \"b\") (get-buffer-create \" hidden\") (get-buffer-create \"c\") \
             (next-buffer) (list (buffer-name) (begin (next-buffer) (buffer-name)) \
             (begin (next-buffer) (buffer-name)) (begin (previous-buffer) (buffer-name)))"
        ),
        "(\"b\" \"c\" \"*scratch*\" \"c\")"
    );
    assert_eq!(
        eval("(get-buffer-create \"b\") (get-buffer-create \"c\") (next-buffer 2) (buffer-name)"),
        "\"c\""
    );
}

#[test]
fn test_delete_windows_on_kill_buffer_and_quit_window() {
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (delete-windows-on \"big\") (list (length (window-screen-list)) (buffer-name))"
        )),
        "(1 \"*scratch*\")"
    );
    // 窓が 1 つなら, 別のバッファを出す
    assert_eq!(
        eval(
            "(get-buffer-create \"b\") (switch-to-buffer \"b\") (delete-windows-on \"b\") (buffer-name)"
        ),
        "\"*scratch*\""
    );
    // 出していないバッファは, 何もしない
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (get-buffer-create \"x\") (delete-windows-on \"x\") (length (window-screen-list))"
        )),
        "2"
    );
    // 名前を読む. 空なら, 今のバッファ
    assert_eq!(
        eval_with(
            &[""],
            &format!("{TWO_WINDOWS} (delete-windows-on) (length (window-screen-list))")
        ),
        "1"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (kill-buffer-and-window) (list (length (window-screen-list)) (buffer-name) (get-buffer \"*scratch*\"))"
        )),
        "(1 \"big\" #f)"
    );
    // 窓が 1 つなら, バッファだけ消し, 窓は消せない
    assert_eq!(
        eval("(get-buffer-create \"b\") (switch-to-buffer \"b\") (kill-buffer-and-window)"),
        "error: Attempt to delete minibuffer or sole ordinary window"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (quit-window) (list (length (window-screen-list)) (get-buffer \"big\"))"
        )),
        "(2 \"big\")"
    );
    // `display-buffer` が分けて作った窓は消す
    assert_eq!(
        eval("(get-buffer-create \"b\") (display-buffer \"b\") (other-window 1) (quit-window) (list (length (window-screen-list)) (buffer-name))"),
        "(1 \"*scratch*\")"
    );
    assert_eq!(
        eval("(get-buffer-create \"b\") (switch-to-buffer \"b\") (quit-window) (buffer-name)"),
        "\"*scratch*\""
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (quit-window '(4)) (list (length (window-screen-list)) (get-buffer \"*scratch*\"))"
        )),
        "(2 #f)"
    );
}

#[test]
fn test_scroll_other_window() {
    // 次の窓の点だけが動き, 選んだ窓は元のまま
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (scroll-other-window) \
             (list (selected-window) (buffer-name) {OTHER_LINE})"
        )),
        "(1 \"*scratch*\" 4)"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (scroll-other-window 7) (scroll-other-window-down 2) \
             {OTHER_LINE}"
        )),
        "6"
    );
    // 負の数と `-` は逆向き
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (scroll-other-window 7) (scroll-other-window -2) \
             {OTHER_LINE}"
        )),
        "6"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (scroll-other-window 9) (scroll-other-window '-) \
             (scroll-other-window-down '-) (scroll-other-window-down) \
             {OTHER_LINE}"
        )),
        "7"
    );
    // 端での失敗
    assert_eq!(
        eval(&format!("{TWO_WINDOWS} (scroll-other-window-down 1)")),
        "error: Beginning of buffer"
    );
    assert_eq!(
        eval(&format!("{TWO_WINDOWS} (scroll-other-window -1)")),
        "error: Beginning of buffer"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (end-of-buffer-other-window) (scroll-other-window 1)"
        )),
        "error: End of buffer"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (end-of-buffer-other-window) (scroll-other-window-down -1)"
        )),
        "error: End of buffer"
    );
    assert_eq!(
        eval("(scroll-other-window)"),
        "error: There is no other window"
    );
}

#[test]
fn test_buffer_ends_and_recenter_in_other_window() {
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (end-of-buffer-other-window) \
             (list (point) (with-current-buffer \"big\" (point)))"
        )),
        "(1 201)"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (end-of-buffer-other-window) (beginning-of-buffer-other-window) \
             (with-current-buffer \"big\" (point))"
        )),
        "1"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (recenter-other-window) (selected-window)"
        )),
        "1"
    );
}

#[test]
fn test_split_root_and_balance_windows() {
    assert_eq!(
        eval(
            "(split-window-right) (split-root-window-below) \
             (list (length (window-screen-list)) (selected-window) (window-total-height 3) (window-total-width 3))"
        ),
        "(3 1 12 80)"
    );
    assert_eq!(
        eval(
            "(split-window-below) (split-root-window-right) \
             (list (length (window-screen-list)) (window-total-height 3) (window-total-width 3))"
        ),
        "(3 24 40)"
    );
    assert_eq!(
        eval("(split-window-below) (enlarge-window 6) (balance-windows) (window-total-height)"),
        "12"
    );
}

#[test]
fn test_enlarge_and_shrink_windows() {
    assert_eq!(
        eval(
            "(split-window-below) (let ((before (window-total-height))) \
             (enlarge-window 4) (list before (window-total-height) (window-total-height 2)))"
        ),
        "(12 16 8)"
    );
    assert_eq!(
        eval("(split-window-below) (enlarge-window 4) (shrink-window 2) (window-total-height)"),
        "14"
    );
    // 前置引数が無ければ 1 行. 負なら逆向き
    assert_eq!(
        eval("(split-window-below) (enlarge-window) (window-total-height)"),
        "13"
    );
    assert_eq!(
        eval("(split-window-below) (enlarge-window -2) (window-total-height)"),
        "10"
    );
    assert_eq!(
        eval(
            "(split-window-right) (enlarge-window-horizontally 10) (list (window-total-width) (window-total-width 2))"
        ),
        "(50 30)"
    );
    assert_eq!(
        eval("(split-window-right) (shrink-window-horizontally 20) (window-total-width)"),
        "20"
    );
    // 分けていない向きは, 変えられない
    assert_eq!(eval("(enlarge-window 1)"), "error: Cannot resize window 1");
    assert_eq!(
        eval("(split-window-right) (enlarge-window 1)"),
        "error: Cannot resize window 1"
    );
}

#[test]
fn test_fit_window_to_buffer() {
    // 空のバッファは, 最小の高さ (window-min-height) まで縮める
    assert_eq!(
        eval("(split-window-below) (shrink-window-if-larger-than-buffer) (window-total-height)"),
        "4"
    );
    assert_eq!(
        eval("(split-window-below) (fit-window-to-buffer) (fit-window-to-buffer) (window-total-height)"),
        "4"
    );
    // 窓が 1 つなら, 何もしない
    assert_eq!(
        eval("(shrink-window-if-larger-than-buffer) (fit-window-to-buffer) (window-total-height)"),
        "24"
    );
    // バッファの方が大きければ, shrink は何もせず, fit は広げる
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (select-window 2) (shrink-window-if-larger-than-buffer) (window-total-height)"
        )),
        "12"
    );
    assert_eq!(
        eval(&format!(
            "{TWO_WINDOWS} (select-window 2) (fit-window-to-buffer) (window-total-height)"
        )),
        "23"
    );
    // 最後の改行は, 行を増やさない
    assert_eq!(
        eval(
            "(insert \"a\\nb\\n\\n\\n\\n\\n\") (split-window-below) (fit-window-to-buffer) (window-total-height)"
        ),
        "7"
    );
}

#[test]
fn test_kill_buffer_asks_for_the_name_and_for_a_modified_file() {
    // 名前を答えて消す (空なら今のバッファ). Lisp から名前を渡すと, 聞かずに消す
    assert_eq!(
        eval_with(
            &["b"],
            "(get-buffer-create \"b\") (kill-buffer) (list (get-buffer \"b\") (buffer-name))"
        ),
        "(#f \"*scratch*\")"
    );
    assert_eq!(
        eval_with(
            &[""],
            "(get-buffer-create \"b\") (switch-to-buffer \"b\") (kill-buffer) (buffer-name)"
        ),
        "\"*scratch*\""
    );
    assert_eq!(
        eval("(get-buffer-create \"b\") (kill-buffer \"b\") (get-buffer \"b\")"),
        "#f"
    );
    // 書き換えたファイルのバッファは, 聞く (no なら消さない)
    let dir = std::env::temp_dir().join(format!("rseditor-kill-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.txt");
    std::fs::write(&path, "note").unwrap();
    let code = format!(
        "(set-buffer (find-file-noselect \"{}\")) (insert \"x\") (set-buffer \"*scratch*\") (kill-buffer)",
        path.display()
    );
    let check = format!("{code} (list (and (get-buffer \"a.txt\") #t))");
    // no なら, 何も言わずに残す
    assert_eq!(eval_with(&["a.txt", "no"], &check), "(#t)");
    assert_eq!(eval_with(&["a.txt", "yes"], &check), "(#f)");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_display_warning_writes_the_warnings_buffer() {
    // *Warnings* を作って, 警告を足し, ほかの窓に出す
    assert_eq!(
        eval(
            "(display-warning 'initialization \"first\") (display-warning '(mine sub) \"second\" 'error) \
             (list (length (window-screen-list)) (with-current-buffer \"*Warnings*\" (buffer-substring 1 (point-max))))"
        ),
        "(2 \"Warning (initialization): first\\nError (mine): second\\n\")"
    );
    // debug は書くだけで, 窓は出さない
    assert_eq!(
        eval(
            "(display-warning 'x \"quiet\" 'debug) \
             (list (length (window-screen-list)) (with-current-buffer \"*Warnings*\" (buffer-substring 1 (point-max))))"
        ),
        "(1 \"Debug (x): quiet\\n\")"
    );
    // Emacs と同じく, 重さは `:error` のようなキーワードでも指定できる
    assert_eq!(
        eval(
            "(display-warning 'a \"x\" :error) (display-warning 'b \"y\" :debug) (display-warning 'c \"z\" :warning) \
             (display-warning 'd \"w\" :emergency) (with-current-buffer \"*Warnings*\" (buffer-substring 1 (point-max)))"
        ),
        "\"Error (a): x\\nDebug (b): y\\nWarning (c): z\\nError (d): w\\n\""
    );
}

/// `reposition-window` を試すための本文と, 窓 (高さ 12 行) の偽物.
/// 本文は, 8 行目からの短い定義と, 25 行目からの長い定義を持つ.
const REPOSITION: &str = r#"
(define top 1)
(define (window-body-height) 12)
(define (move-to-window-line n) (goto-char (point-min)) (forward-line (- top 1)))
(define (recenter n) (set! top (max 1 (- (line-number-at-pos) n))))
(define (lines prefix n)
  (when (> n 0) (lines prefix (- n 1)) (insert (string-append prefix "x\n"))))
(switch-to-buffer "r")
(set-syntax-dialect 'elisp)
(lines "" 5)
(insert ";; c1\n;; c2\n(defun a ()\n  1\n  2\n  3\n  4\n  5)\n")
(lines "" 7)
(insert ";; d1\n;; d2\n;; d3\n;; d4\n(defun b ()\n")
(lines "  " 18)
(insert "  end)\n")
(lines "" 16)
(define (try start line arg)
  (set! top start)
  (goto-char (point-min))
  (forward-line (- line 1))
  (let loop ((n 3) (result ""))
    (if (= n 0)
        result
        (begin
          (reposition-window arg)
          (loop (- n 1) (format "%s %d/%d" result top (line-number-at-pos)))))))
"#;

#[test]
fn test_reposition_window() {
    // 期待する値は, 端末の Emacs 30.2 (窓の高さ 12 行) の結果. `上端の行/カーソルの行` を 3 回分
    let cases = [
        ("4 10 #f", " 1/10 8/10 1/10"),
        ("1 10 #f", " 8/10 1/10 8/10"),
        ("9 11 #f", " 1/11 8/11 1/11"),
        ("20 30 #f", " 25/30 19/30 25/30"),
        ("22 27 #f", " 25/27 16/27 25/27"),
        ("27 37 #f", " 26/37 26/37 26/37"),
        ("27 37 4", " 14/25 25/25 14/25"),
        ("6 7 #f", " 2/7 7/7 2/7"),
        ("23 23 #f", " 14/23 23/23 14/23"),
        ("24 24 4", " 14/24 25/25 14/25"),
        ("22 23 #f", " 23/23 14/23 23/23"),
        ("30 41 #f", " 30/41 30/41 30/41"),
        ("30 41 4", " 14/25 25/25 14/25"),
        ("16 27 4", " 25/25 14/25 25/25"),
        ("40 47 #f", " 45/47 36/47 45/47"),
    ];
    let code = cases
        .iter()
        .map(|(args, _)| format!("(try {args})"))
        .collect::<Vec<_>>()
        .join(" ");
    let result = eval(&format!("{REPOSITION} (string-join (list {code}) \",\")"));
    let expected = cases
        .iter()
        .map(|(_, expected)| *expected)
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(result.trim_matches('"'), expected);
}

#[test]
fn test_erase_buffer_asks_only_when_invoked() {
    let run = |answers: &[&str], command: &str| {
        eval_with(
            answers,
            &format!(
                "(insert \"abc\") (set! simple--interactive #t) (set! this-command '{command}) \
                 (erase-buffer) (buffer-string)"
            ),
        )
    };
    // 利用者が呼ぶと確かめる. ほかのコマンドの中から呼ぶと, そのまま消す
    assert_eq!(run(&["n"], "erase-buffer"), "\"abc\"");
    assert_eq!(run(&["y"], "erase-buffer"), "\"\"");
    assert_eq!(run(&[], "other-command"), "\"\"");
}

#[test]
fn test_end_of_defun_backward() {
    // 位置ごとの結果. 期待する値は Emacs と同じ (tests/batch/cases/138-end-of-defun-backward)
    let at = |text: &str, pos: usize, arg: i64| {
        eval(&format!(
            "(set-syntax-dialect 'elisp) (insert \"{text}\") (goto-char {pos}) (end-of-defun {arg}) (point)"
        ))
    };
    assert_eq!(at("(a)\\n(b)\\n", 6, -1), "5");
    // 行頭の括弧が入れ子のときは, さらに前へ戻る
    let nested = "(x)\\n(outer\\n(inner)\\n)\\ny\\n";
    assert_eq!(at(nested, 14, -1), "5");
    assert_eq!(at(nested, 14, -2), "5");
    // 戻り直しても前に定義が無ければ, そこで止まる
    assert_eq!(at("(outer\\n(inner)\\n)\\ny\\n", 10, -1), "1");
}
