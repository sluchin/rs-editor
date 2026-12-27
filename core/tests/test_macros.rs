//! `define-syntax` (`syntax-rules`) の試験.

use rseditor_core::scheme::evaluator::Evaluator;

/// 評価して, 最後の式の値を返します.
fn last(evaluator: &Evaluator, code: &str) -> String {
    let out = evaluator.eval(code).unwrap();
    out.lines().last().unwrap_or_default().to_string()
}

/// 評価の失敗の内容.
fn error(evaluator: &Evaluator, code: &str) -> String {
    evaluator.eval(code).unwrap_err().to_string()
}

#[test]
fn test_patterns_and_templates() {
    let e = rseditor_core::scheme::loadup::evaluator();
    e.eval("(define-syntax my-or (syntax-rules () ((_) #f) ((_ a) a) ((_ a b ...) (let ((t a)) (if t t (my-or b ...))))))")
        .unwrap();
    assert_eq!(last(&e, "(my-or)"), "#f");
    assert_eq!(last(&e, "(my-or #f #f 3)"), "3");
    // テンプレートが束縛する名前は, 使う側の名前を隠さない
    assert_eq!(last(&e, "(define t 5) (my-or #f t)"), "5");
    // 入れ子の繰り返し, 繰り返しの後のパターン, リテラル, 何でもよい _
    e.eval("(define-syntax pairs (syntax-rules (=>) ((_ (k => v ...) ... last) (list (list 'k v ...) ... last))))")
        .unwrap();
    assert_eq!(
        last(&e, "(pairs (a => 1 2) (b => 3) 4)"),
        "((a 1 2) (b 3) 4)"
    );
    e.eval("(define-syntax second (syntax-rules () ((_ _ x) x) ((_ 0) 'zero) ((_ #t) 'yes)))")
        .unwrap();
    assert_eq!(last(&e, "(second 1 2)"), "2");
    assert_eq!(last(&e, "(second 0)"), "zero");
    assert_eq!(last(&e, "(second #t)"), "yes");
    // 束縛する形ごとの名前の付け替え (quote の中は, そのまま)
    e.eval(
        "(define-syntax binds (syntax-rules () ((_ v)
           (list ((lambda (x) x) v) ((lambda x x) v) (let loop ((i 0)) (if (< i 1) (loop 1) i))
                 (let* ((y v)) y) (letrec ((z v)) z) '(let ((q 1)) q)))))",
    )
    .unwrap();
    assert_eq!(last(&e, "(binds 7)"), "(7 (7) 1 7 7 (let ((q 1)) q))");
}

#[test]
fn test_macro_errors() {
    let e = rseditor_core::scheme::loadup::evaluator();
    for code in [
        "(define-syntax m 1)",
        "(define-syntax m (rules () ((_) 1)))",
        "(define-syntax m (syntax-rules 1))",
        "(define-syntax m (syntax-rules (1)))",
        "(define-syntax m (syntax-rules () 1))",
        "(define-syntax m (syntax-rules () (1 2)))",
    ] {
        assert!(error(&e, code).contains("syntax-rules"), "{code}");
    }
    assert!(error(&e, "(define-syntax 1 2)").contains("expects a name"));
    assert!(error(&e, "(define-syntax car (syntax-rules ()))").contains("already defined"));
    e.eval(
        "(define-syntax m (syntax-rules () ((_ a ...) (list a)) ((_ (a ...) (b ...)) 1)))
         (define-syntax none (syntax-rules () ((_ a) (list a ...))))
         (define-syntax uneven (syntax-rules () ((_ (a ...) (b ...)) (list (list a b) ...))))
         (define-syntax leading (syntax-rules () ((_ ... a) 1)))
         (define-syntax two (syntax-rules () ((_ a b) 1) ((_ a ... 0 1) 2)))",
    )
    .unwrap();
    assert!(error(&e, "(m 1)").contains("Missing ..."));
    assert!(error(&e, "(none 1)").contains("must follow"));
    assert!(error(&e, "(uneven (1) (1 2))").contains("different number"));
    assert!(error(&e, "(leading 1)").contains("No syntax-rules pattern"));
    assert!(error(&e, "(two)").contains("No syntax-rules pattern"));
    assert!(error(&e, "(two 1 2 3)").contains("No syntax-rules pattern"));
    assert!(error(&e, "(no-such-macro)").contains("no-such-macro"));
}

#[test]
fn test_macro_help() {
    let e = rseditor_core::scheme::loadup::evaluator();
    e.eval(
        "(set! help-language \"en\") (define-syntax m (syntax-rules () ((_) 1)) \"Return one.\")",
    )
    .unwrap();
    assert_eq!(last(&e, "(documentation 'm)"), "\"Return one.\"");
    assert_eq!(last(&e, "(fboundp 'm)"), "#t");
    assert_eq!(last(&e, "(help-function-arglist 'm)"), "#t");
    assert_eq!(
        last(
            &e,
            "(define found #f) (mapatoms (lambda (s) (if (equal? s 'm) (set! found #t)))) found"
        ),
        "#t"
    );
    // 手続きの定義は, マクロより先に使う
    assert_eq!(last(&e, "(define (m) 2) (m)"), "2");
    assert!(last(&e, "(documentation 'm)") != "\"Return one.\"");
}

#[test]
fn test_macro_from_a_file_and_partial_repetitions() {
    let e = rseditor_core::scheme::loadup::evaluator();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("m.scm");
    std::fs::write(&file, "(define-syntax m (syntax-rules () ((_) 1)))").unwrap();
    e.eval(&format!("(load {:?})", file.to_str().unwrap()))
        .unwrap();
    assert!(last(&e, "(symbol-file 'm)").contains("m.scm"));
    // 繰り返しの一部が当てはまらなければ, 次の規則
    e.eval("(define-syntax kv (syntax-rules () ((_ (k v) ...) (list (list 'k v 0) ...)) ((_ x ...) 'other)))")
        .unwrap();
    assert_eq!(last(&e, "(kv (a 1) (b 2))"), "((a 1 0) (b 2 0))");
    assert_eq!(last(&e, "(kv (a 1) 2)"), "other");
}
