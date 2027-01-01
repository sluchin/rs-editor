//! Scheme の評価器 (`scheme`) のテスト. 言語の核, 組み込みの手続き, エディタの操作, エラーの経路を確かめる.

use std::sync::Mutex;

use rseditor_core::scheme::evaluator::{KeyBinding, MAX_DEPTH};
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::parser::Parser;
use rseditor_core::scheme::value::Value;

/// 評価して結果を返す.
///
/// # Arguments
///
/// * `code` - コード.
///
/// # Returns
///
/// 結果 (失敗したら panic する).
fn eval(code: &str) -> String {
    rseditor_core::scheme::loadup::evaluator()
        .eval(code)
        .unwrap()
}

/// 評価して失敗の内容を返す.
///
/// # Arguments
///
/// * `code` - コード.
///
/// # Returns
///
/// 失敗の内容 (成功したら panic する).
fn eval_err(code: &str) -> String {
    rseditor_core::scheme::loadup::evaluator()
        .eval(code)
        .unwrap_err()
        .to_string()
}

/// 偽のエディタ. 本文とカーソル (1 から数える) を持ち, 呼ばれた操作を覚える.
#[derive(Default)]
struct FakeEditor {
    /// 本文.
    text: Mutex<String>,
    /// カーソルの位置 (1 から数える).
    point: Mutex<usize>,
    /// 呼ばれた操作 (`insert "a"` のように, 名前と引数).
    calls: Mutex<Vec<String>>,
}

impl FakeEditor {
    /// カーソルが先頭にある, 偽のエディタを作る.
    ///
    /// # Arguments
    ///
    /// * `text` - 本文.
    ///
    /// # Returns
    ///
    /// 偽のエディタ.
    fn new(text: &str) -> Self {
        FakeEditor {
            text: Mutex::new(text.to_string()),
            point: Mutex::new(1),
            calls: Mutex::new(Vec::new()),
        }
    }

    /// 本文を返す.
    ///
    /// # Returns
    ///
    /// 本文.
    fn text(&self) -> String {
        self.text.lock().unwrap().clone()
    }

    /// 呼ばれた操作を返す.
    ///
    /// # Returns
    ///
    /// 呼ばれた操作 (呼ばれた順).
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

/// 数を, 位置 (0 から数える) にする.
///
/// # Arguments
///
/// * `v` - 位置 (1 から数える数).
///
/// # Returns
///
/// 位置 (0 から数える. 数でなければ panic する).
fn offset(v: &Value) -> usize {
    match v {
        Value::Number(n) => *n as usize - 1,
        _ => panic!("not a number"),
    }
}

impl Host for FakeEditor {
    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        let shown: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        self.calls
            .lock()
            .unwrap()
            .push(format!("{} {}", op, shown.join(" ")).trim().to_string());
        let mut text = self.text.lock().unwrap();
        let mut point = self.point.lock().unwrap();
        Ok(match op {
            "point" => Value::Number(*point as f64),
            "point-min" => Value::Number(1.0),
            "point-max" => Value::Number(text.len() as f64 + 1.0),
            "goto-char" => {
                *point = offset(&args[0]) + 1;
                args[0].clone()
            }
            "insert" => {
                for arg in &args {
                    let Value::String(s) = arg else { panic!() };
                    text.insert_str(*point - 1, s);
                    *point += s.len();
                }
                Value::Nil
            }
            "delete-region" => {
                text.replace_range(offset(&args[0])..offset(&args[1]), "");
                Value::Nil
            }
            "buffer-string" => Value::String(text.clone()),
            "buffer-substring" => {
                Value::String(text[offset(&args[0])..offset(&args[1])].to_string())
            }
            "buffer-name" => Value::String("*scratch*".to_string()),
            "message" => Value::Nil,
            "command" => match &args[0] {
                Value::String(name) if name == "forward-char" => {
                    *point += 1;
                    Value::Boolean(true)
                }
                _ => return Err("Undefined command".into()),
            },
            "toggle-project-tree" => Value::Nil,
            "buffer-default-directory" => Value::Boolean(false),
            _ => panic!("unknown op {}", op),
        })
    }
}

#[test]
fn test_error_kinds_of_arity_and_range() {
    assert_eq!(
        eval("(condition-case e (car 1 2) (wrong-number-of-arguments (cdr e)))"),
        "(car 2)"
    );
    assert_eq!(
        eval("(condition-case e (list-ref '(1) 1) (args-out-of-range (cdr e)))"),
        "((1) 1)"
    );
    assert_eq!(
        eval("(condition-case e ((lambda (x) x)) (wrong-number-of-arguments (car e)))"),
        "wrong-number-of-arguments"
    );
}

#[test]
fn test_define_lambda_and_closures() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    assert_eq!(ev.eval("(define (square x) (* x x))").unwrap(), "square");
    assert_eq!(ev.eval("(square 7)").unwrap(), "49");
    assert_eq!(ev.eval("square").unwrap(), "#<procedure:square>");
    assert_eq!(
        ev.eval("(define add (lambda (a b) (+ a b)))").unwrap(),
        "add"
    );
    assert_eq!(ev.eval("add").unwrap(), "#<procedure:add>");
    assert_eq!(ev.eval("(define f car)").unwrap(), "f");
    assert_eq!(ev.eval("(lambda (x) x)").unwrap(), "#<procedure>");
    assert_eq!(ev.eval("((lambda (x) (+ x 1)) 1)").unwrap(), "2");
    assert_eq!(ev.eval("(define nothing)").unwrap(), "nothing");
    assert_eq!(ev.eval("nothing").unwrap(), "nil");
    // 閉包は, 作ったときの環境を覚える
    ev.eval("(define (make-counter) (let ((n 0)) (lambda () (set! n (+ n 1)) n)))")
        .unwrap();
    ev.eval("(define c (make-counter))").unwrap();
    assert_eq!(ev.eval("(c) (c) (c)").unwrap(), "1\n2\n3");
    // 残りの引数
    assert_eq!(ev.eval("((lambda args args) 1 2)").unwrap(), "(1 2)");
    assert_eq!(
        ev.eval("((lambda (a . rest) rest) 1 2 3)").unwrap(),
        "(2 3)"
    );
    assert_eq!(
        ev.eval("(define (g a . r) (list a r)) (g 1)").unwrap(),
        "g\n(1 ())"
    );
    assert_eq!(ev.eval("((lambda ()))").unwrap(), "nil");
}

#[test]
fn test_releases_the_environments_after_evaluation() {
    // 名前付き let, letrec, 内側の define は, 環境と手続きの輪を作る. 評価のあとに放す
    let ev = rseditor_core::scheme::loadup::evaluator();
    let code = "(let loop ((i 0)) (if (< i 100) (loop (+ i 1)) i))
                (letrec ((even? (lambda (n) (if (= n 0) #t (odd? (- n 1)))))
                         (odd? (lambda (n) (if (= n 0) #f (even? (- n 1))))))
                  (even? 10))
                (define (f) (define (g) 1) (g))
                (f)";
    assert_eq!(ev.eval(code).unwrap(), "100\n#t\nf\n1");
    assert_eq!(ev.live_frames(), 0);
    // 一番外側の変数から指す手続き (クロージャ) の環境は, 残す
    ev.eval("(define counter (let ((n 0)) (lambda () (set! n (+ n 1)) n)))")
        .unwrap();
    assert_eq!(ev.eval("(counter) (counter)").unwrap(), "1\n2");
    assert_eq!(ev.live_frames(), 1);
}

#[test]
fn test_control_forms() {
    assert_eq!(eval("(if #t 1 2) (if #f 1 2) (if #f 1)"), "1\n2\nnil");
    assert_eq!(eval("(if 0 'yes 'no)"), "yes");
    assert_eq!(eval("(begin 1 2 3) (begin)"), "3\nnil");
    assert_eq!(eval("(let ((a 1) (b 2)) (+ a b))"), "3");
    assert_eq!(eval("(let* ((a 1) (b (+ a 1))) (* a b))"), "2");
    assert_eq!(
        eval("(letrec ((even? (lambda (n) (if (= n 0) #t (odd? (- n 1))))) (odd? (lambda (n) (if (= n 0) #f (even? (- n 1)))))) (even? 10))"),
        "#t"
    );
    assert_eq!(eval("(letrec* ((a 1) (b (+ a 1))) b)"), "2");
    assert_eq!(
        eval("(let loop ((i 0) (acc '())) (if (= i 3) acc (loop (+ i 1) (cons i acc))))"),
        "(2 1 0)"
    );
    assert_eq!(
        eval("(cond ((> 1 2) 'a) ((< 1 2) 'b) (else 'c)) (cond (#f 1) (else 2)) (cond (#f 1)) (cond (5))"),
        "b\n2\nnil\n5"
    );
    assert_eq!(
        eval("(case 3 ((1 2) 'low) ((3 4) 'mid) (else 'high)) (case 9 ((1) 'a) (else 'b)) (case 9 ((1) 'a))"),
        "mid\nb\nnil"
    );
    assert_eq!(eval("(and) (and 1 2) (and 1 #f 2)"), "#t\n2\n#f");
    assert_eq!(eval("(or) (or #f 2) (or #f #f) (or 1 2)"), "#f\n2\n#f\n1");
    assert_eq!(
        eval("(when #t 1 2) (when #f 1) (unless #f 3) (unless #t 3)"),
        "2\nnil\n3\nnil"
    );
    assert_eq!(eval("(define x 1) (set! x 5) x"), "x\nnil\n5");
}

#[test]
fn test_tail_calls_do_not_use_the_depth() {
    assert_eq!(
        eval("(define (count n) (if (= n 0) 'done (count (- n 1)))) (count 100000)"),
        "count\ndone"
    );
    // 末尾でない入れ子は, 深さの上限まで
    assert_eq!(
        eval("(define (sum n) (if (= n 0) 0 (+ n (sum (- n 1))))) (sum 1000)"),
        "sum\n500500"
    );
    assert_eq!(
        eval_err(&format!(
            "(define (sum n) (if (= n 0) 0 (+ n (sum (- n 1))))) (sum {})",
            MAX_DEPTH
        )),
        "Too deep recursion"
    );
}

#[test]
fn test_number_procedures() {
    assert_eq!(eval("(+) (*) (- 10 1 2) (/ 1 2 2)"), "0\n1\n7\n0.25");
    assert_eq!(
        eval("(= 1 1 1) (< 1 2 3) (< 1 3 2) (> 3 2) (<= 1 1) (>= 2 3)"),
        "#t\n#t\n#f\n#t\n#t\n#f"
    );
    assert_eq!(eval("(abs -3) (min 3 1 2) (max 3 1 2)"), "3\n1\n3");
    assert_eq!(
        eval("(quotient 7 2) (remainder -7 2) (modulo -7 2)"),
        "3\n-1\n1"
    );
    assert_eq!(
        eval("(number? 1) (number? 'a) (integer? 1) (integer? 1.5) (zero? 0) (zero? 1)"),
        "#t\n#f\n#t\n#f\n#t\n#f"
    );
}

#[test]
fn test_predicates_and_equality() {
    assert_eq!(
        eval("(not #f) (not 0) (boolean? #f) (boolean? 0)"),
        "#t\n#f\n#t\n#f"
    );
    assert_eq!(eval("(symbol? 'a) (string? \"a\") (procedure? car) (procedure? (lambda () 1)) (procedure? 1)"), "#t\n#t\n#t\n#t\n#f");
    assert_eq!(
        eval("(null? '()) (null? '(1)) (pair? '(1)) (pair? '()) (list? '()) (list? 1)"),
        "#t\n#f\n#t\n#f\n#t\n#f"
    );
    assert_eq!(
        eval("(eq? 'a 'a) (eqv? 1 2) (equal? '(1 (2)) '(1 (2)))"),
        "#t\n#f\n#t"
    );
    assert_eq!(
        eval("(define (f) 1) (eq? f f) (eq? f (lambda () 1))"),
        "f\n#t\n#f"
    );
}

#[test]
fn test_list_procedures() {
    assert_eq!(
        eval("(car '(1 2)) (cdr '(1 2)) (cons 0 '(1))"),
        "1\n(2)\n(0 1)"
    );
    assert_eq!(
        eval("(length '(1 2 3)) (append '(1) '() '(2 3)) (append) (reverse '(1 2 3))"),
        "3\n(1 2 3)\n()\n(3 2 1)"
    );
    assert_eq!(eval("(list-ref '(a b c) 1)"), "b");
    assert_eq!(
        eval("(map (lambda (x) (* x x)) '(1 2 3)) (map + '(1 2) '(10 20 30))"),
        "(1 4 9)\n(11 22)"
    );
    assert_eq!(
        eval("(define acc '()) (for-each (lambda (x) (set! acc (cons x acc))) '(1 2)) acc"),
        "acc\nnil\n(2 1)"
    );
    assert_eq!(eval("(filter (lambda (x) (> x 1)) '(1 2 3))"), "(2 3)");
    assert_eq!(eval("(apply + 1 2 '(3 4)) (apply list '())"), "10\n()");
    assert_eq!(
        eval("(assoc 'b '((a 1) (b 2))) (assoc 'z '((a 1)))"),
        "(b 2)\n#f"
    );
    assert_eq!(eval("(member 2 '(1 2 3)) (member 9 '(1))"), "(2 3)\n#f");
    assert_eq!(eval_err("(member 1 2)"), "Wrong type argument: listp, 2");
    assert_eq!(eval("()"), "()");
}

#[test]
fn test_string_procedures() {
    assert_eq!(
        eval("(string-length \"あいう\") (string-append \"a\" \"b\" \"c\")"),
        "3\n\"abc\""
    );
    assert_eq!(
        eval("(substring \"hello\" 1 3) (substring \"hello\" 2)"),
        "\"el\"\n\"llo\""
    );
    assert_eq!(
        eval("(string=? \"a\" \"a\") (string<? \"a\" \"b\")"),
        "#t\n#t"
    );
    assert_eq!(
        eval("(string-upcase \"ab\") (string-downcase \"AB\")"),
        "\"AB\"\n\"ab\""
    );
    assert_eq!(
        eval("(number->string 42) (string->number \" 1.5 \") (string->number \"x\")"),
        "\"42\"\n1.5\n#f"
    );
    // 基数 (10 でなければ整数)
    assert_eq!(
        eval("(string->number \"1f\" 16) (string->number \"102\" 8) (string->number \"1.5\" 2)"),
        "31\n66\n#f"
    );
    for (code, error) in [
        (
            "(string->number)",
            "string->number expects 1 or 2 arguments",
        ),
        ("(string->number \"1\" 1)", "string->number: bad radix 1"),
    ] {
        assert_eq!(eval_err(code), error, "{code}");
    }
    assert_eq!(
        eval("(symbol->string 'abc) (string->symbol \"abc\")"),
        "\"abc\"\nabc"
    );
    assert_eq!(
        eval("(format \"%s=%S %d%% %s\" \"a\" \"b\" 3.7 '(1 \"x\"))"),
        "\"a=\\\"b\\\" 3% (1 x)\""
    );
    // 幅と旗 (期待値は Emacs の結果)
    assert_eq!(
        eval("(format \"%3d|%-3d|%03d|%5s|%-5s|%03d|%2d\" 5 5 5 \"ab\" \"ab\" -5 123)"),
        "\"  5|5  |005|   ab|ab   |-05|123\""
    );
}

#[test]
fn test_editor_procedures_use_the_host() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let editor = FakeEditor::new("hello");
    let run = |code: &str| ev.eval_with(code, &editor);
    assert_eq!(run("(point) (point-min) (point-max)").unwrap(), "1\n1\n6");
    assert_eq!(
        run("(goto-char 6) (insert \" world\" \"!\")").unwrap(),
        "6\nnil"
    );
    assert_eq!(editor.text(), "hello world!");
    assert_eq!(
        run("(buffer-substring 1 6) (buffer-name)").unwrap(),
        "\"hello\"\n\"*scratch*\""
    );
    assert_eq!(
        run("(delete-region 6 13) (buffer-string)").unwrap(),
        "nil\n\"hello\""
    );
    assert_eq!(run("(message \"at %d\" (point))").unwrap(), "\"at 13\"");
    assert_eq!(
        run("(goto-char 1) (call-interactively 'forward-char) (point)").unwrap(),
        "1\n#t\n2"
    );
    assert_eq!(run("(command-execute \"forward-char\")").unwrap(), "#t");
    assert_eq!(
        run("(call-interactively 'none)").unwrap_err(),
        "Undefined command"
    );
    assert!(editor.calls().contains(&"message \"at 13\"".to_string()));
    // エディタがなければ, 失敗する
    assert_eq!(
        ev.eval("(point)").unwrap_err(),
        "No editor is attached (point)"
    );
}

#[test]
fn test_define_command_and_global_set_key() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let editor = FakeEditor::new("");
    assert_eq!(
        ev.eval("(define-command (say-hi) (insert \"hi\"))")
            .unwrap(),
        "say-hi"
    );
    assert_eq!(ev.eval("(define-command shout say-hi)").unwrap(), "shout");
    assert_eq!(
        ev.eval("(define-command (say-hi) (insert \"hi!\"))")
            .unwrap(),
        "say-hi"
    );
    assert_eq!(
        ev.commands(),
        vec![
            "ert",
            "switch-to-buffer",
            "other-window-prefix",
            "same-window-prefix",
            "toggle-window-dedicated",
            "switch-to-buffer-other-window",
            "display-buffer",
            "next-buffer",
            "previous-buffer",
            "delete-windows-on",
            "emacs-lock-mode",
            "kill-buffer",
            "kill-buffer-and-window",
            "quit-window",
            "bury-buffer",
            "unbury-buffer",
            "scroll-other-window",
            "scroll-other-window-down",
            "beginning-of-buffer-other-window",
            "end-of-buffer-other-window",
            "recenter-other-window",
            "split-root-window-below",
            "split-root-window-right",
            "balance-windows",
            "enlarge-window",
            "shrink-window",
            "enlarge-window-horizontally",
            "shrink-window-horizontally",
            "shrink-window-if-larger-than-buffer",
            "fit-window-to-buffer",
            "move-to-window-line-top-bottom",
            "reposition-window",
            "project-tree",
            "project-tree-focus",
            "project-tree-set-root",
            "suspend-frame",
            "text-scale-set",
            "text-scale-increase",
            "text-scale-decrease",
            "text-scale-adjust",
            "global-text-scale-adjust",
            "find-file",
            "find-file-other-window",
            "find-alternate-file",
            "insert-file",
            "write-region",
            "copy-file",
            "do-auto-save",
            "set-visited-file-name",
            "append-to-file",
            "rename-visited-file",
            "basic-save-buffer",
            "cd",
            "write-file",
            "save-buffer",
            "diff-buffer-with-file",
            "save-some-buffers",
            "revert-buffer",
            "revert-buffer-quick",
            "not-modified",
            "rename-uniquely",
            "find-file-read-only",
            "find-file-read-only-other-window",
            "list-directory",
            "recover-file",
            "recover-this-file",
            "recover-session",
            "recover-session-finish",
            "help-toggle-original",
            "help-go-back",
            "help-go-forward",
            "help-follow",
            "help-next-link",
            "help-previous-link",
            "describe-function",
            "next-error",
            "previous-error",
            "first-error",
            "next-error-no-select",
            "previous-error-no-select",
            "compile-goto-error",
            "compile",
            "recompile",
            "compilation-next-error",
            "compilation-previous-error",
            "compilation-next-file",
            "compilation-previous-file",
            "compilation-display-error",
            "compilation-mode",
            "kill-compilation",
            "grep",
            "rgrep",
            "zrgrep",
            "find-grep",
            "lgrep",
            "grep-again",
            "describe-variable",
            "apropos-command",
            "apropos-documentation",
            "describe-mode",
            "describe-command",
            "describe-symbol",
            "describe-key",
            "describe-key-briefly",
            "where-is",
            "describe-bindings",
            "view-lossage",
            "view-echo-area-messages",
            "help-for-help",
            "about-rseditor",
            "help-quit",
            "help-quick-toggle",
            "search-forward-help-for-help",
            "describe-syntax",
            "help-with-tutorial",
            "dired",
            "dired-other-window",
            "dired-other-frame",
            "dired-jump",
            "dired-jump-other-window",
            "dired-next-line",
            "dired-previous-line",
            "dired-next-dirline",
            "dired-prev-dirline",
            "dired-next-marked-file",
            "dired-prev-marked-file",
            "dired-goto-file",
            "dired-mark",
            "dired-flag-file-deletion",
            "dired-unmark",
            "dired-unmark-backward",
            "dired-toggle-marks",
            "dired-mark-directories",
            "dired-mark-executables",
            "dired-mark-symlinks",
            "dired-mark-files-regexp",
            "dired-flag-files-regexp",
            "dired-flag-garbage-files",
            "dired-flag-backup-files",
            "dired-flag-auto-save-files",
            "dired-unmark-all-marks",
            "dired-unmark-all-files",
            "dired-do-redisplay",
            "dired-do-kill-lines",
            "dired-do-flagged-delete",
            "dired-do-delete",
            "dired-do-copy",
            "dired-do-rename",
            "dired-create-directory",
            "dired-copy-filename-as-kill",
            "dired-find-file",
            "dired-find-file-other-window",
            "dired-display-file",
            "dired-view-file",
            "dired-up-directory",
            "shell-send-input",
            "shell-previous-input",
            "shell-next-input",
            "shell-beginning-of-line",
            "shell-kill-input",
            "shell-interrupt",
            "shell-send-eof",
            "shell-delchar-or-send-eof",
            "shell",
            "eshell-send-input",
            "eshell-previous-input",
            "eshell-next-input",
            "eshell-previous-matching-input",
            "eshell-next-matching-input",
            "eshell-beginning-of-line",
            "eshell-kill-input",
            "eshell-previous-prompt",
            "eshell-next-prompt",
            "eshell-show-output",
            "eshell-delete-output",
            "eshell-clear-scrollback",
            "eshell-complete",
            "eshell",
            "term-line-mode",
            "term-char-mode",
            "term-send-input",
            "term-previous-input",
            "term-next-input",
            "term-interrupt-subjob",
            "term-send-eof",
            "term",
            "dired-do-hardlink",
            "dired-do-symlink",
            "dired-do-relsymlink",
            "dired-do-chmod",
            "dired-do-chgrp",
            "dired-do-chown",
            "dired-do-touch",
            "dired-do-shell-command",
            "dired-do-async-shell-command",
            "dired-diff",
            "dired-show-file-type",
            "dired-sort-toggle-or-edit",
            "dired-number-of-marked-files",
            "dired-change-marks",
            "dired-mark-files-containing-regexp",
            "dired-do-open",
            "browse-url-of-dired-file",
            "dired-do-load",
            "dired-do-byte-compile",
            "dired-do-man",
            "dired-do-info",
            "dired-do-print",
            "dired-find-alternate-file",
            "dired-do-find-marked-files",
            "dired-do-compress",
            "dired-do-compress-to",
            "dired-clean-directory",
            "dired-do-rename-regexp",
            "dired-do-copy-regexp",
            "dired-do-hardlink-regexp",
            "dired-do-symlink-regexp",
            "dired-do-relsymlink-regexp",
            "dired-upcase",
            "dired-downcase",
            "dired-do-find-regexp",
            "dired-do-find-regexp-and-replace",
            "dired-mark-extension",
            "dired-summary",
            "dired-next-subdir",
            "dired-prev-subdir",
            "dired-tree-up",
            "dired-tree-down",
            "dired-goto-subdir",
            "dired-maybe-insert-subdir",
            "dired-kill-subdir",
            "dired-hide-subdir",
            "dired-hide-all",
            "dired-mark-subdir-files",
            "dired-hide-details-mode",
            "dired-undo",
            "dired-isearch-filenames",
            "dired-isearch-filenames-regexp",
            "dired-do-isearch",
            "dired-do-isearch-regexp",
            "epa-dired-do-encrypt",
            "epa-dired-do-decrypt",
            "epa-dired-do-sign",
            "epa-dired-do-verify",
            "wdired-self-insert",
            "wdired-next-line",
            "wdired-previous-line",
            "dired-toggle-read-only",
            "wdired-change-to-wdired-mode",
            "wdired-abort-changes",
            "wdired-finish-edit",
            "wdired-exit",
            "auto-revert-mode",
            "global-auto-revert-mode",
            "bookmark-set",
            "bookmark-set-no-overwrite",
            "bookmark-jump",
            "bookmark-delete",
            "bookmark-rename",
            "bookmark-bmenu-list",
            "recentf-save-list",
            "recentf-mode",
            "recentf-open",
            "recentf-open-files-action",
            "recentf-cancel-dialog",
            "recentf-open-most-recent-file",
            "recentf-open-files",
            "desktop-save-mode",
            "desktop-save",
            "desktop-read",
            "desktop-remove",
            "desktop-clear",
            "list-buffers",
            "Buffer-menu-delete",
            "Buffer-menu-delete-backwards",
            "Buffer-menu-save",
            "Buffer-menu-unmark",
            "Buffer-menu-unmark-all",
            "Buffer-menu-backup-unmark",
            "Buffer-menu-not-modified",
            "Buffer-menu-toggle-read-only",
            "Buffer-menu-execute",
            "Buffer-menu-this-window",
            "Buffer-menu-other-window",
            "ibuffer-forward-line",
            "ibuffer-backward-line",
            "ibuffer-mark-forward",
            "ibuffer-unmark-forward",
            "ibuffer-unmark-backward",
            "ibuffer-mark-for-delete",
            "ibuffer-toggle-marks",
            "ibuffer-unmark-all-marks",
            "ibuffer-update",
            "ibuffer-do-kill-lines",
            "ibuffer-do-kill-on-deletion-marks",
            "ibuffer-toggle-filter-group",
            "ibuffer-visit-buffer",
            "ibuffer-do-isearch",
            "ibuffer-do-isearch-regexp",
            "ibuffer-visit-tags-table",
            "ibuffer-visit-buffer-other-frame",
            "ibuffer-visit-buffer-other-window",
            "ibuffer-do-view",
            "ibuffer-do-view-horizontally",
            "ibuffer-do-replace-regexp",
            "ibuffer-do-query-replace",
            "ibuffer-do-query-replace-regexp",
            "ibuffer-do-occur",
            "ibuffer-do-shell-command-pipe",
            "ibuffer-do-shell-command-pipe-replace",
            "ibuffer-do-shell-command-file",
            "ibuffer-do-eval",
            "ibuffer-do-view-and-eval",
            "ibuffer-diff-with-file",
            "ibuffer-find-file",
            "ibuffer-visit-buffer-other-window-noselect",
            "ibuffer-do-save",
            "ibuffer-do-print",
            "ibuffer-do-toggle-read-only",
            "ibuffer-do-revert",
            "ibuffer-do-delete",
            "ibuffer-mark-modified-buffers",
            "ibuffer-mark-special-buffers",
            "ibuffer-mark-dired-buffers",
            "ibuffer-mark-dissociated-buffers",
            "ibuffer-mark-help-buffers",
            "ibuffer-mark-compressed-file-buffers",
            "ibuffer-mark-by-file-name-regexp",
            "ibuffer-mark-by-content-regexp",
            "ibuffer-change-marks",
            "ibuffer-unmark-all",
            "ibuffer-mark-unsaved-buffers",
            "ibuffer-mark-read-only-buffers",
            "ibuffer-mark-by-name-regexp",
            "ibuffer-mark-by-mode",
            "ibuffer-mark-by-mode-regexp",
            "ibuffer-mark-by-locked",
            "ibuffer-do-toggle-lock",
            "ibuffer-mark-old-buffers",
            "ibuffer-do-sort-by-alphabetic",
            "ibuffer-do-sort-by-recency",
            "ibuffer-do-sort-by-major-mode",
            "ibuffer-do-sort-by-filename/process",
            "ibuffer-do-sort-by-size",
            "ibuffer-switch-format",
            "ibuffer-invert-sorting",
            "ibuffer-toggle-sorting-mode",
            "ibuffer-filter-by-name",
            "ibuffer-filter-by-filename",
            "ibuffer-filter-by-basename",
            "ibuffer-filter-by-file-extension",
            "ibuffer-filter-by-directory",
            "ibuffer-filter-by-used-mode",
            "ibuffer-filter-by-content",
            "ibuffer-filter-by-predicate",
            "ibuffer-filter-by-derived-mode",
            "ibuffer-filter-by-modified",
            "ibuffer-filter-by-visiting-file",
            "ibuffer-filter-by-starred-name",
            "ibuffer-filter-by-size-gt",
            "ibuffer-filter-by-size-lt",
            "ibuffer-negate-filter",
            "ibuffer-pop-filter",
            "ibuffer-filters-to-filter-group",
            "ibuffer-clear-filter-groups",
            "ibuffer-forward-filter-group",
            "ibuffer-backward-filter-group",
            "ibuffer-filter-disable",
            "ibuffer-or-filter",
            "ibuffer-and-filter",
            "ibuffer-decompose-filter",
            "ibuffer-exchange-filters",
            "ibuffer-pop-filter-group",
            "ibuffer-decompose-filter-group",
            "ibuffer-save-filters",
            "ibuffer-delete-saved-filters",
            "ibuffer-add-saved-filters",
            "ibuffer-switch-to-saved-filters",
            "ibuffer-save-filter-groups",
            "ibuffer-delete-saved-filter-groups",
            "ibuffer-switch-to-saved-filter-groups",
            "ibuffer-jump-to-buffer",
            "ibuffer-jump-to-filter-group",
            "ibuffer-redisplay",
            "ibuffer-forward-next-marked",
            "ibuffer-backwards-next-marked",
            "ibuffer-mark-for-delete-backwards",
            "ibuffer-copy-buffername-as-kill",
            "ibuffer-copy-filename-as-kill",
            "ibuffer-do-toggle-modified",
            "ibuffer-do-rename-uniquely",
            "ibuffer-bury-buffer",
            "ibuffer-visit-buffer-1-window",
            "ibuffer-add-to-tmp-hide",
            "ibuffer-add-to-tmp-show",
            "ibuffer-kill-line",
            "ibuffer-yank",
            "ibuffer",
            "iso-transl-insert",
            "say-hi",
            "shout",
        ]
    );
    assert_eq!(ev.run_command("say-hi", &editor).unwrap(), "nil");
    assert_eq!(editor.text(), "hi!");
    // Lisp のコマンドは, エディタに頼まずに呼ぶ
    assert_eq!(
        ev.eval_with("(call-interactively 'say-hi)", &editor)
            .unwrap(),
        "nil"
    );
    assert_eq!(editor.text(), "hi!hi!");
    assert_eq!(
        ev.run_command("none", &editor).unwrap_err(),
        "Undefined command: none"
    );
    // 内側で作ったコマンドは, 外からは見えない
    ev.eval("(let () (define-command (inner) 1))").unwrap();
    assert_eq!(
        ev.run_command("inner", &editor).unwrap_err(),
        "Symbol's value as variable is void: inner"
    );

    assert_eq!(
        ev.eval("(global-set-key \"C-c h\" 'say-hi)").unwrap(),
        "say-hi"
    );
    ev.eval("(global-set-key \"<f5>\" \"shout\")").unwrap();
    ev.eval("(global-set-key \"C-c h\" 'shout)").unwrap();
    assert_eq!(
        ev.key_bindings()
            .into_iter()
            // `C-x 8` の表 (lisp/iso-transl.scm) は, 数が多いので外す
            .filter(|binding| binding.command != "iso-transl-insert")
            .collect::<Vec<_>>(),
        vec![
            // 起動のときに読む Lisp (lisp/help-fns.scm) のキー
            KeyBinding {
                key: "Ctrl-h f".to_string(),
                command: "describe-function".to_string()
            },
            KeyBinding {
                key: "F5".to_string(),
                command: "shout".to_string()
            },
            KeyBinding {
                key: "Ctrl-c h".to_string(),
                command: "shout".to_string()
            },
        ]
    );
    assert_eq!(
        ev.eval("(global-set-key \"C-\" 'x)").unwrap_err(),
        "Invalid key: \"C-\""
    );
}

#[test]
fn test_evaluator_reports_the_errors() {
    let cases = [
        ("(1 2)", "Not a procedure: 1"),
        ("undefined", "Symbol's value as variable is void: undefined"),
        ("(-)", "- expects at least one argument"),
        (
            "(- \"a\")",
            "Wrong type argument: number-or-marker-p, \"a\"",
        ),
        ("(* 2 #t)", "Wrong type argument: number-or-marker-p, t"),
        ("(/ 1)", "/ expects at least two arguments"),
        ("(/ #f 1)", "Wrong type argument: number-or-marker-p, nil"),
        ("(quote 1 2)", "quote expects 1 argument"),
        ("(if 1)", "if expects 2 or 3 arguments"),
        ("(define)", "define expects a name and a value"),
        ("(define 1 2)", "define expects a name and a value"),
        ("(define (1) 2)", "define expects a name"),
        ("(define-command x 1)", "define-command expects a procedure"),
        (
            "(set! undefined-x 1)",
            "Symbol's value as variable is void: undefined-x",
        ),
        ("(set! 1 2)", "set! expects a name and a value"),
        ("(lambda)", "lambda expects parameters"),
        ("(lambda 1 2)", "Invalid parameter list"),
        ("(lambda (1) 2)", "Invalid parameter list"),
        ("(lambda (a .) 2)", "Invalid parameter list"),
        ("(lambda (a . b c) 2)", "Invalid parameter list"),
        ("(let)", "let expects bindings"),
        ("(let 1 2)", "let expects bindings"),
        ("(let (1) 2)", "let expects bindings"),
        ("(let ((a)) 2)", "let expects bindings"),
        ("(let*)", "let* expects bindings"),
        ("(cond 1)", "cond expects clauses"),
        ("(cond ())", "cond expects clauses"),
        ("(case)", "case expects a key"),
        ("(case 1 2)", "case expects clauses"),
        ("(case 1 (2 3))", "case expects clauses"),
        ("(when)", "when expects a test"),
        (
            "((lambda (a) a))",
            "Wrong number of arguments: #<procedure>, 0",
        ),
        (
            "(define (f a . r) a) (f)",
            "Wrong number of arguments: f, 0",
        ),
        ("(< 'a)", "Wrong type argument: number-or-marker-p, a"),
        ("(<)", "< expects at least one argument"),
        ("(max)", "max expects at least one argument"),
        ("(abs 1 2)", "Wrong number of arguments: abs, 2"),
        ("(eq? 1)", "Wrong number of arguments: eq?, 1"),
        ("(point 1)", "Wrong number of arguments: point, 1"),
        ("(modulo 1 0)", "Arithmetic error"),
        ("(zero? 'a)", "Wrong type argument: number-or-marker-p, a"),
        ("(car 1)", "Wrong type argument: listp, 1"),
        ("(length 1)", "Wrong type argument: sequencep, 1"),
        ("(list-ref '(1) 1)", "Args out of range: (1), 1"),
        ("(list-ref '(1) -1)", "Wrong type argument: integerp, -1"),
        ("(map car)", "map expects a procedure and lists"),
        ("(map)", "map expects a procedure and lists"),
        ("(map car 1)", "Wrong type argument: sequencep, 1"),
        ("(apply)", "apply expects a procedure and a list"),
        ("(apply +)", "apply expects a procedure and a list"),
        ("(assoc 1 '(1))", "assoc expects a list of lists"),
        ("(string-length 1)", "Wrong type argument: stringp, 1"),
        ("(substring \"a\")", "substring expects 2 or 3 arguments"),
        (
            "(substring \"abc\" 2 1)",
            "Args out of range: \"abc\", 2, 1",
        ),
        (
            "(substring \"abc\" 0 9)",
            "Args out of range: \"abc\", 0, 9",
        ),
        ("(symbol->string \"a\")", "symbol->string expects a symbol"),
        ("(format)", "format expects a format string"),
        ("(format \"%s\")", "format: not enough arguments"),
        ("(format \"%q\" 1)", "format: invalid directive"),
        ("(format \"%\")", "format: not enough arguments"),
        (
            "(format \"%d\" \"a\")",
            "Wrong type argument: integer-or-marker-p, \"a\"",
        ),
        (
            "(goto-char \"a\")",
            "Wrong type argument: integer-or-marker-p, \"a\"",
        ),
        (
            "(delete-region 1 \"a\")",
            "Wrong type argument: integer-or-marker-p, \"a\"",
        ),
        ("(insert 1)", "Wrong type argument: stringp, 1"),
        ("(message 1)", "Wrong type argument: stringp, 1"),
        (
            "(call-interactively 1)",
            "call-interactively expects a command name",
        ),
        (
            "(global-set-key 1 2)",
            "global-set-key expects a key and a command name",
        ),
        ("(even? 1.5)", "even? expects an integer"),
        ("(filter car 1)", "Wrong type argument: sequencep, 1"),
        (
            "(filter (lambda (x) (car x)) '(1))",
            "Wrong type argument: listp, 1",
        ),
    ];
    for (code, expected) in cases {
        assert_eq!(eval_err(code), expected, "{}", code);
    }
}

#[test]
fn test_parser_reads_escapes_and_trailing_spaces() {
    let values = Parser::new("\"a\\tb\\\"c\\\\\" ").parse().unwrap();
    assert_eq!(values, vec![Value::String("a\tb\"c\\".to_string())]);
    // マイナスだけは, 記号
    assert_eq!(
        Parser::new("-").parse().unwrap(),
        vec![Value::Symbol("-".to_string())]
    );
}

#[test]
fn test_parses_deep_nesting_on_the_big_stack() {
    // 読むのも, 評価の大きなスタックのスレッドで行う (呼ぶスレッドのスタックはあふれない)
    let depth = 2000;
    let code = format!("{}1{}", "(begin ".repeat(depth), ")".repeat(depth));
    assert_eq!(eval(&code), "1");
    // 深すぎる入れ子は, 読むときに断る
    let deep = format!("'{}{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
    assert_eq!(eval_err(&deep), "Too deeply nested");
}

#[test]
fn test_parser_reports_the_errors() {
    let err = |code: &str| Parser::new(code).parse().unwrap_err();
    assert_eq!(err("@"), "Unexpected character: @");
    assert_eq!(err("\"a\\x\""), "Invalid escape sequence");
    assert_eq!(err("\"abc"), "Unclosed string");
    assert_eq!(err("'"), "Unexpected end of input");
}

#[test]
fn test_value_display_and_equality_of_nil_and_functions() {
    assert_eq!(Value::Nil.to_string(), "nil");
    assert_eq!(
        Value::Function("car".into()).to_string(),
        "#<procedure:car>"
    );
    assert_eq!(Value::Nil, Value::Nil);
    assert_ne!(Value::Nil, Value::Boolean(false));
    assert_eq!(eval("car"), "#<procedure:car>");
}

#[test]
fn test_shared_lists_are_not_changed() {
    // リストは要素を共有するので, 新しいリストを作る手続きが, 元のリストを変えないこと
    assert_eq!(
        eval(
            "(define a '(3 1 2)) \
             (define b (list (cons 0 a) (cdr a) (append a '(4)) (reverse a) \
                             (sort a <) (member 1 a) (map (lambda (x) (* x 2)) a))) \
             (list a b)"
        )
        .lines()
        .last()
        .unwrap(),
        "((3 1 2) ((0 3 1 2) (1 2) (3 1 2 4) (2 1 3) (1 2 3) (1 2) (6 2 4)))"
    );
    // 同じ式 (lambda の本体) を何度評価しても, 同じ結果になること
    assert_eq!(
        eval("(define (f) '(1 2)) (define x (f)) (define y (cons 0 (f))) (list x y (f))")
            .lines()
            .last()
            .unwrap(),
        "((1 2) (0 1 2) (1 2))"
    );
}

#[test]
fn test_builds_and_walks_long_lists() {
    // cons で前へ足していくのと, cdr でたどるのは, 配列を写さない (長さの 2 乗にならない)
    assert_eq!(
        eval(
            "(define (iota n) (let loop ((i n) (acc '())) (if (= i 0) acc (loop (- i 1) (cons i acc))))) \
             (define (sum l) (let loop ((l l) (s 0)) (if (null? l) s (loop (cdr l) (+ s (car l)))))) \
             (define big (iota 20000)) \
             (list (sum big) (length big) (car big) (list-ref big 19999))"
        )
        .lines()
        .last()
        .unwrap(),
        "(200010000 20000 1 20000)"
    );
}

#[test]
fn test_documentation() {
    // 手続きの docstring (本体の始めの文字列. 本体が文字列だけなら値)
    assert_eq!(
        eval(
            "(define (f x) \"Add 1 to X.\" (+ x 1)) (define (g) \"value\") (define h (lambda () 1)) \
             (documentation 'f) (documentation f) (documentation 'g) (documentation 'h) (f 1)"
        ),
        "f\ng\nh\n\"Add 1 to X.\"\n\"Add 1 to X.\"\n#f\n#f\n2"
    );
    // 変数の docstring (Emacs の defvar と同じく, 3 つ目)
    assert_eq!(
        eval(
            "(define v 1 \"The value.\") (define w 2) v \
             (documentation-property 'v 'variable-documentation) \
             (documentation-property 'w 'variable-documentation) \
             (documentation-property 'v 'other)"
        ),
        "v\nw\n1\n\"The value.\"\n#f\n#f"
    );
    assert_eq!(
        eval_err("(documentation 'nothing)"),
        "Symbol's function definition is void: nothing"
    );
    assert_eq!(eval_err("(documentation 1)"), "Invalid function: 1");
    assert_eq!(
        eval_err("(documentation-property \"v\" 'variable-documentation)"),
        "documentation-property expects symbols"
    );
    assert_eq!(
        eval_err("(define v 1 2)"),
        "define expects a docstring after the value"
    );
}

#[test]
fn test_boundp_and_symbol_value() {
    assert_eq!(eval("(define v 3) (set 'v 4) v"), "v\n4\n4");
    assert_eq!(eval_err("(set 1 2)"), "set expects a symbol");
    // 手続きも, 変数も名前があれば boundp. 値は symbol-value
    assert_eq!(
        eval("(define v 3) (list (boundp 'v) (boundp 'car) (boundp 'nothing) (symbol-value 'v))"),
        "v\n(#t #t #f 3)"
    );
    assert_eq!(
        eval_err("(symbol-value 'nothing)"),
        "Symbol's value as variable is void: nothing"
    );
    assert_eq!(eval_err("(boundp 1)"), "boundp expects a symbol");
    assert_eq!(
        eval_err("(symbol-value 1)"),
        "symbol-value expects a symbol"
    );
}

#[test]
fn test_string_escapes() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    assert_eq!(
        ev.eval("(string-length \"a\\r\\n\\t\\\"\\\\\")").unwrap(),
        "6"
    );
}

#[test]
fn test_character_and_integer_builtins() {
    assert_eq!(eval("(string->utf8 \"aあ\")"), "(97 227 129 130)");
    assert_eq!(
        eval("(list (even? 4) (even? 3) (odd? 3) (odd? 4))"),
        "(#t #f #t #f)"
    );
    assert_eq!(eval("(format \"%X %x %o\" 255 255 8)"), "\"FF ff 10\"");
}

#[test]
fn test_condition_case() {
    // 失敗しなければ, 本体の値
    assert_eq!(eval("(condition-case e 1 (error 2))"), "1");
    // 失敗の内容は, (error "メッセージ")
    assert_eq!(
        eval("(condition-case e (error \"boom %d\" 3) (error (error-message-string e)))"),
        "\"boom 3\""
    );
    assert_eq!(
        eval("(condition-case e (car 1) ((quit error) e))"),
        "(wrong-type-argument listp 1)"
    );
    // 条件: 当てはまる処理だけ. scan-error は Scan error:, quit は Quit
    let scan = "(signal 'scan-error '(\"Unbalanced parentheses\" 1 2))";
    assert_eq!(
        eval(&format!(
            "(condition-case e {scan} (quit 1) (user-error 2) (scan-error (scan-error-reason e)))"
        )),
        "\"Unbalanced parentheses\""
    );
    assert_eq!(
        eval("(condition-case e (signal 'quit '()) (error 1) (quit 2))"),
        "2"
    );
    assert_eq!(
        eval("(condition-case e (user-error \"x\") (user-error 1))"),
        "1"
    );
    assert_eq!(eval("(condition-case e (error \"x\") (t 1))"), "1");
    // 偽の条件 (#t) も何でも受ける. signal のデータは, 偽 (nil) でも 1 つの値でもよい
    assert_eq!(eval("(condition-case e (error \"x\") (#t 7))"), "7");
    assert_eq!(eval("(condition-case e (signal 'foo #f) (t e))"), "(foo)");
    assert_eq!(eval("(condition-case e (signal 'foo 5) (t e))"), "(foo 5)");
    assert_eq!(eval("(condition-case e (error \"x\") ((1 error) 5))"), "5");
    // 当てはまる処理が無ければ, 失敗のまま. 条件が記号でない処理と, 処理でないものは当てはまらない
    assert_eq!(
        eval_err("(condition-case e (error \"x\") (1 2) 3 (scan-error 4) (other 5))"),
        "x"
    );
    assert_eq!(
        eval_err("(condition-case 1 2)"),
        "condition-case expects a variable and a body form"
    );
    // メッセージの文字列からも取り出せる
    assert_eq!(eval("(scan-error-reason \"plain\")"), "\"plain\"");
}

#[test]
fn test_format_prints_nil_and_t_like_emacs() {
    let eval = |code: &str| {
        rseditor_core::scheme::loadup::evaluator()
            .eval(code)
            .unwrap()
    };
    // format と princ は Emacs の書き方: 偽と空のリストは nil, 真は t. 入れ子の文字列は, %s で引用符なし
    assert_eq!(eval("(format \"%S %S %S\" #f #t '())"), "\"nil t nil\"");
    assert_eq!(
        eval("(format \"%s\" (list 1 #f \"a\" #t '()))"),
        "\"(1 nil a t nil)\""
    );
    assert_eq!(
        eval("(format \"%S\" (list 1 #f \"a\"))"),
        "\"(1 nil \\\"a\\\")\""
    );
    // null と string=
    assert_eq!(
        eval("(list (null #f) (null '()) (null 0) (null '(1)))"),
        "(#t #t #f #f)"
    );
    assert_eq!(
        eval("(list (string= \"a\" \"a\") (string= \"a\" \"b\"))"),
        "(#t #f)"
    );
}

#[test]
fn test_project_tree_default_root_comes_from_the_variable() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    // 決めていなければ、空 (画面が、バッファのプロジェクトの根を調べる)
    assert_eq!(ev.eval("(project-tree--default-root)").unwrap(), "\"\"");
    ev.eval("(set! project-tree-default-root \"/work/src\")")
        .unwrap();
    assert_eq!(
        ev.eval("(project-tree--default-root)").unwrap(),
        "\"/work/src\""
    );
    // 空の文字列は、決めていないのと同じ
    ev.eval("(set! project-tree-default-root \"\")").unwrap();
    assert_eq!(ev.eval("(project-tree--default-root)").unwrap(), "\"\"");
}

#[test]
fn test_project_tree_set_root_expands_the_directory() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let editor = FakeEditor::new("");
    ev.eval_with("(project-tree-set-root \"/work/./src\")", &editor)
        .unwrap();
    assert_eq!(
        editor.calls().last().unwrap(),
        "toggle-project-tree set \"/work/src\""
    );
    // 相対パスと ~ は, 展開した絶対パスで頼む
    ev.eval_with("(project-tree-set-root \"~\")", &editor)
        .unwrap();
    let calls = editor.calls();
    let call = calls.last().unwrap();
    assert!(call.starts_with("toggle-project-tree set \"/"), "{call}");
    assert!(!call.contains('~'), "{call}");
    ev.eval_with("(project-tree-set-root \"sub\")", &editor)
        .unwrap();
    let calls = editor.calls();
    let call = calls.last().unwrap();
    assert!(call.starts_with("toggle-project-tree set \"/"), "{call}");
    assert!(call.ends_with("/sub\""), "{call}");
    // 空の入力は, 今のディレクトリにせず, 失敗にする
    let err = ev
        .eval_with("(project-tree-set-root \"\")", &editor)
        .unwrap_err()
        .to_string();
    assert!(err.contains("needs a directory"), "{err}");
}

#[test]
fn test_toggle_project_tree_normalizes_the_arguments() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let editor = FakeEditor::new("");
    let last = |code: &str| {
        ev.eval_with(code, &editor).unwrap();
        editor.calls().last().unwrap().clone()
    };
    // 古い呼び方 (ディレクトリだけ) は set にして, 絶対パスにする
    assert_eq!(
        last("(toggle-project-tree \"/a/./b\")"),
        "toggle-project-tree set \"/a/b\""
    );
    assert!(!last("(toggle-project-tree \"~/src\")").contains('~'));
    assert!(last("(toggle-project-tree 'set \"~\")").starts_with("toggle-project-tree set \"/"));
    // 'set は, ディレクトリが要る
    for code in [
        "(toggle-project-tree 'set)",
        "(toggle-project-tree 'set \"\")",
    ] {
        let err = ev.eval_with(code, &editor).unwrap_err().to_string();
        assert!(err.contains("needs a directory"), "{err}");
    }
    // 空の文字列, 知らない記号, 引数なしは, 出し入れ. 2 つ目 (設定の根) は, そのまま渡す
    assert_eq!(
        last("(toggle-project-tree \"\")"),
        "toggle-project-tree toggle nil"
    );
    assert_eq!(
        last("(toggle-project-tree 'show)"),
        "toggle-project-tree toggle nil"
    );
    assert_eq!(
        last("(toggle-project-tree)"),
        "toggle-project-tree toggle nil"
    );
    // モードの名前は, 文字列でも, 記号と同じ (その名前のディレクトリにしない)
    assert_eq!(
        last("(toggle-project-tree \"focus\")"),
        "toggle-project-tree focus nil"
    );
    assert_eq!(
        last("(toggle-project-tree \"toggle\" \"/cfg\")"),
        "toggle-project-tree toggle \"/cfg\""
    );
    assert!(last("(toggle-project-tree \"set\" \"~\")").starts_with("toggle-project-tree set \"/"));
    // focus と toggle の 2 つ目も, 絶対パスにする
    assert!(!last("(toggle-project-tree 'toggle \"~/src\")").contains('~'));
    assert!(
        last("(toggle-project-tree 'focus \"src\")").starts_with("toggle-project-tree focus \"/")
    );
    assert_eq!(
        last("(toggle-project-tree 'toggle \"/cfg\")"),
        "toggle-project-tree toggle \"/cfg\""
    );
    assert_eq!(
        last("(toggle-project-tree 'focus \"/cfg\")"),
        "toggle-project-tree focus \"/cfg\""
    );
}

#[test]
fn test_project_default_root_decides_the_project_and_the_tree_root() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let editor = FakeEditor::new("");
    rseditor_core::scheme::loadup::load_editor_files(&ev, &editor).unwrap();
    let eval = |code: &str| ev.eval_with(code, &editor);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    // 決めていなければ、無い
    assert_eq!(eval("(project--configured-root)").unwrap(), "#f");
    eval("(set! project-default-root \"\")").unwrap();
    assert_eq!(eval("(project--configured-root)").unwrap(), "#f");
    // 決めると、バッファに関わらず、その根の (バージョン管理の無い) プロジェクトになり、ツリーの根にもなる
    eval(&format!("(set! project-default-root {root:?})")).unwrap();
    assert_eq!(
        eval("(project--configured-root)").unwrap(),
        format!("\"{root}/\"")
    );
    assert_eq!(
        eval("(project-root (project-current #f \"/x\"))").unwrap(),
        format!("\"{root}/\"")
    );
    assert_eq!(
        eval("(car (project-current #f \"/x\"))").unwrap(),
        "transient"
    );
    assert_eq!(
        eval("(project-tree--default-root)").unwrap(),
        format!("\"{root}/\"")
    );
    // ツリー専用の設定が優先する
    eval("(set! project-tree-default-root \"/tree\")").unwrap();
    assert_eq!(eval("(project-tree--default-root)").unwrap(), "\"/tree\"");
    // バージョン管理のあるディレクトリなら、そのまま vc のプロジェクト
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    assert_eq!(eval("(car (project-current #f \"/x\"))").unwrap(), "vc");
}

#[test]
fn test_undo_position_records_are_dropped_from_the_newest_group() {
    for (list, expected) in [
        ("()", "()"),
        // 位置の記録が無いか, 始めが区切りなら, そのまま
        ("'((1 2) #f 5)", "((1 2) #f 5)"),
        ("'(#f 5 5)", "(#f 5 5)"),
        // 始めの位置と同じ位置だけを, 一番新しいまとまりから除く
        ("'((1 2) 5 (3 4) 5 6 #f 5)", "((1 2) (3 4) 6 #f 5)"),
        ("'(5 (1 2))", "((1 2))"),
    ] {
        assert_eq!(
            eval(&format!("(simple--drop-point-records {list})")),
            expected
        );
    }
}
