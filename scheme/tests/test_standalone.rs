//! エディタの核 (`rseditor-core`) が無くても, 処理系だけで使えることの試験.

use rseditor_scheme::error::Error;
use rseditor_scheme::evaluator::Evaluator;
use rseditor_scheme::host::Host;
use rseditor_scheme::value::Value;

#[test]
fn test_evaluates_without_an_editor() {
    let evaluator = Evaluator::default();
    assert_eq!(
        evaluator
            .eval("(define (fact n) (if (= n 0) 1 (* n (fact (- n 1))))) (fact 10)")
            .unwrap(),
        "fact\n3628800"
    );
    assert_eq!(
        evaluator
            .eval("(condition-case e (car 1) (error (car e)))")
            .unwrap(),
        "wrong-type-argument"
    );
    // エディタの Lisp は読んでいない. 操作は失敗する
    assert!(evaluator.eval("(find-file \"/tmp/x\")").is_err());
    assert!(evaluator.eval("(point)").is_err());
}

#[test]
fn test_files_are_loaded_in_order() {
    let evaluator = Evaluator::with_files(&[
        ("a.scm", "(define a 1)"),
        ("b.scm", "(define (b) \"Return b.\" (+ a 1))"),
    ]);
    assert_eq!(evaluator.eval("(b)").unwrap(), "2");
    assert_eq!(evaluator.eval("(symbol-file 'b)").unwrap(), "\"b.scm\"");
}

/// カーソルの位置だけを答えるエディタ.
struct Point;

impl Host for Point {
    fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, Error> {
        match op {
            "point" => Ok(Value::Number(42.0)),
            _ => Err(Error::plain(format!("Unknown operation: {op}"))),
        }
    }
}

#[test]
fn test_a_host_answers_the_editor_operations() {
    let evaluator = Evaluator::new();
    assert_eq!(evaluator.eval_with("(+ (point) 1)", &Point).unwrap(), "43");
    evaluator
        .load_files(&[("c.scm", "(define c (point))")], &Point)
        .unwrap();
    assert_eq!(evaluator.eval("c").unwrap(), "42");
    assert!(evaluator.load_files(&[("d.scm", "(")], &Point).is_err());
}

#[test]
fn test_cons_on_the_empty_list_makes_a_list() {
    use rseditor_scheme::value::Value;
    assert_eq!(
        Value::cons(Value::Boolean(false), Value::Nil),
        Value::List([Value::Boolean(false)].into())
    );
}
