//! `scheme::parser` のテスト.

use rseditor_core::scheme::evaluator::MAX_DEPTH;
use rseditor_core::scheme::parser::*;
use rseditor_core::scheme::value::Value;
fn parse_one(input: &str) -> Value {
    Parser::new(input)
        .parse()
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
}

#[test]
fn parses_integers() {
    assert_eq!(parse_one("42"), Value::Number(42.0));
}

#[test]
fn parses_negative_numbers() {
    assert_eq!(parse_one("-3.5"), Value::Number(-3.5));
}

#[test]
fn parses_symbols() {
    assert_eq!(parse_one("foo-bar?"), Value::Symbol("foo-bar?".to_string()));
}

#[test]
fn parses_booleans() {
    assert_eq!(parse_one("#t"), Value::Boolean(true));
    assert_eq!(parse_one("#f"), Value::Boolean(false));
}

#[test]
fn parses_strings_with_escapes() {
    assert_eq!(
        parse_one(r#""hello\nworld""#),
        Value::String("hello\nworld".to_string())
    );
}

#[test]
fn parses_nested_lists() {
    let value = parse_one("(+ 1 (* 2 3))");
    match value {
        Value::List(items) => {
            assert_eq!(items.len(), 3);
            assert_eq!(items[0], Value::Symbol("+".to_string()));
            assert_eq!(items[1], Value::Number(1.0));
            assert_eq!(
                items[2],
                Value::List(
                    vec![
                        Value::Symbol("*".to_string()),
                        Value::Number(2.0),
                        Value::Number(3.0),
                    ]
                    .into()
                )
            );
        }
        _ => panic!("expected a list"),
    }
}

#[test]
fn parses_empty_list() {
    assert_eq!(parse_one("()"), Value::List(vec![].into()));
}

#[test]
fn skips_comments() {
    let values = Parser::new("; a comment\n(+ 1 1)").parse().unwrap();
    assert_eq!(values.len(), 1);
}

#[test]
fn parses_multiple_top_level_forms() {
    let values = Parser::new("1 2 3").parse().unwrap();
    assert_eq!(
        values,
        vec![Value::Number(1.0), Value::Number(2.0), Value::Number(3.0)]
    );
}

#[test]
fn parses_quote_and_dots() {
    assert_eq!(
        parse_one("'(a . b)"),
        Value::List(
            vec![
                Value::Symbol("quote".to_string()),
                Value::cons(
                    Value::Symbol("a".to_string()),
                    Value::Symbol("b".to_string())
                ),
            ]
            .into()
        )
    );
    assert_eq!(parse_one(".5"), Value::Number(0.5));
    assert_eq!(parse_one("a.b:c"), Value::Symbol("a.b:c".to_string()));
}

#[test]
fn errors_on_unclosed_list() {
    assert!(Parser::new("(+ 1 2").parse().is_err());
}

#[test]
fn errors_on_invalid_boolean() {
    assert!(Parser::new("#x").parse().is_err());
    assert!(Parser::new("#tx").parse().is_err());
}

#[test]
fn parses_long_booleans() {
    assert_eq!(parse_one("#true"), Value::Boolean(true));
    assert_eq!(parse_one("#false"), Value::Boolean(false));
}

#[test]
fn parses_atoms_like_emacs() {
    // 数として読めない, 数字で始まる並びは, 記号
    assert_eq!(parse_one("1+"), Value::Symbol("1+".to_string()));
    assert_eq!(parse_one("1.2.3"), Value::Symbol("1.2.3".to_string()));
    assert_eq!(parse_one("+5"), Value::Number(5.0));
    assert_eq!(parse_one("-.5"), Value::Number(-0.5));
    assert_eq!(parse_one("1e3"), Value::Number(1000.0));
    // 数の形でないものは, 数として読めても記号
    assert_eq!(parse_one("inf"), Value::Symbol("inf".to_string()));
    assert_eq!(parse_one("-"), Value::Symbol("-".to_string()));
    // Unicode の数字の文字は, 記号
    assert_eq!(parse_one("①"), Value::Symbol("①".to_string()));
    assert_eq!(parse_one("x①"), Value::Symbol("x①".to_string()));
}

#[test]
fn errors_on_too_deep_nesting() {
    // 上限まで潜るので, 評価と同じく, 大きなスタックで読む
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(|| {
            let deep = format!("{}{}", "(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
            assert_eq!(Parser::new(&deep).parse().unwrap_err(), "Too deeply nested");
            let quoted = format!("{}x", "'".repeat(MAX_DEPTH + 1));
            assert_eq!(
                Parser::new(&quoted).parse().unwrap_err(),
                "Too deeply nested"
            );
            // 上限までは, 読める
            let ok = format!("{}{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
            assert!(Parser::new(&ok).parse().is_ok());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn skips_block_and_datum_comments() {
    let code = "#| a #| nested |# b |# 1 #;(skip (this)) 2 (a #;b c #;d) #;e";
    let values = Parser::new(code).parse().unwrap();
    assert_eq!(values, Parser::new("1 2 (a c)").parse().unwrap(),);
    assert_eq!(
        Parser::new("#;1 2").parse_first().unwrap(),
        Some(Value::Number(2.0))
    );
    assert_eq!(Parser::new("#| only |#").parse_first().unwrap(), None);
    for bad in ["#| open", "#| #| |#", "#;", "(a #|", "1 #;)", "'#| x"] {
        assert!(Parser::new(bad).parse().is_err(), "{bad}");
    }
    assert!(Parser::new("#|").parse_first().is_err());
}

#[test]
fn reports_the_line_of_each_form() {
    let code = "; a\n\n(a\n b) #| c\n |# d\n";
    let values = Parser::new(code).parse_located().unwrap();
    assert_eq!(values.iter().map(|(l, _)| *l).collect::<Vec<_>>(), [3, 5]);
    for (code, line) in [
        ("1\n(a \"b", 2),
        ("1\n\n#| open\n\n", 3),
        ("1\n#;\n", 2),
        ("x\n)\n", 2),
    ] {
        assert_eq!(
            Parser::new(code).parse_located().unwrap_err().0,
            line,
            "{code}"
        );
    }
}

#[test]
fn load_errors_name_the_file_and_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.scm");
    let path = file.display().to_string().replace('\\', "/");
    let evaluator = rseditor_core::scheme::evaluator::Evaluator::new();
    for (code, expected) in [
        (
            "(define a 1)\n\n(car\n 5)",
            "bad.scm:3: Wrong type argument",
        ),
        ("1\n(a \"b", "bad.scm:2: Unclosed string"),
    ] {
        std::fs::write(&file, code).unwrap();
        let error = evaluator.eval(&format!("(load \"{path}\")")).unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[test]
fn dotted_pairs_behave_like_emacs() {
    let evaluator = rseditor_core::scheme::evaluator::Evaluator::new();
    let eval = |code: &str| evaluator.eval(code).unwrap();
    for (code, expected) in [
        ("(cons 1 2)", "(1 . 2)"),
        ("(cons 1 (cons 2 3))", "(1 2 . 3)"),
        ("(cons 1 #f)", "(1 . #f)"),
        ("(cdr '(1 . #f))", "#f"),
        ("(append '(1) #f)", "(1)"),
        ("'(a . b)", "(a . b)"),
        ("'(a . (b c))", "(a b c)"),
        ("'(a . (b . c))", "(a b . c)"),
        ("(car '(1 . 2))", "1"),
        ("(cdr '(1 . 2))", "2"),
        ("(cdr '(1 2 . 3))", "(2 . 3)"),
        ("(pair? (cons 1 2))", "#t"),
        ("(list? (cons 1 2))", "#f"),
        ("(equal (cons 1 (cons 2 3)) '(1 2 . 3))", "#t"),
        ("(equal '(1 . 2) '(1 . 3))", "#f"),
        ("(equal '(1 . 2) '(2 . 2))", "#f"),
        ("(equal '(1 2 . 3) '(1 . 3))", "#f"),
        ("(cdr (assoc 'b '((a . 1) (b . 2))))", "2"),
        ("(append '(1) 2)", "(1 . 2)"),
        ("(append '() 2)", "2"),
        ("(append '(1) '(2) '())", "(1 2)"),
        ("(append)", "()"),
        ("((lambda (a . r) (list a r)) 1 2 3)", "(1 (2 3))"),
        ("(define (f a b . r) r) (f 1 2 3)", "f\n(3)"),
        ("(define (g . r) r) (g 1)", "g\n(1)"),
        (
            "(define-syntax m (syntax-rules () ((_ (a . b)) '(b a . a)))) (m (1 2 3))",
            "m\n((2 3) 1 . 1)",
        ),
        (
            "(define-syntax n (syntax-rules () ((_ (a ... . z)) '(z a ... . z)) ((_ (a b)) 'two) ((_ x) 'other))) (list (n (1 2 . 3)) (n (1 2)))",
            "n\n((3 1 2 . 3) (() 1 2))",
        ),
        (
            "(define-syntax p (syntax-rules () ((_ x . y) '(y . x)))) (p 1 2 3)",
            "p\n((2 3) . 1)",
        ),
        (
            "(define-syntax q (syntax-rules () ((_ x y) (lambda (x . y) y)))) ((q a b) 1 2)",
            "q\n(2)",
        ),
    ] {
        assert_eq!(eval(code), expected, "{code}");
    }
    for bad in ["(eval '(car . 1))", "(length (cons 1 2))", "((cons 1 2))"] {
        assert!(evaluator.eval(bad).is_err(), "{bad}");
    }
    // 長い鎖も, スタックを使い切らずに, 比べて放せる
    eval("(define (chain n acc) (if (= n 0) acc (chain (- n 1) (cons n acc))))");
    assert_eq!(eval("(equal (chain 200000 'z) (chain 200000 'z))"), "#t");
    assert!(eval("(cons (lambda () 1) 2)").ends_with(" . 2)"));
}

#[test]
fn dotted_pairs_in_other_places() {
    let evaluator = rseditor_core::scheme::evaluator::Evaluator::new();
    let eval = |code: &str| evaluator.eval(code).unwrap();
    // 手続きを持つ鎖を変数に入れて, 環境の後始末がたどる
    eval("(define p (cons (lambda () 1) (cons (lambda () 2) 3)))");
    assert!(eval("p").ends_with(" . 3)"));
    // ドット対の形のパターンに足りない式と, ドットの無いパターンにドット対の式は, 当たらない
    eval("(define-syntax m (syntax-rules () ((_ (a b . c)) 'dot) ((_ (a b c)) 'three) ((_ x) 'other)))");
    assert_eq!(
        eval("(list (m (1)) (m (1 2 . 3)) (m (1 . 2)))"),
        "(other dot other)"
    );
    eval("(define-syntax n (syntax-rules () ((_ (a b c)) 'three) ((_ x) 'other)))");
    assert_eq!(eval("(n (1 . 2))"), "other");
    // 鎖の後ろを, ほかでも使っていれば, そこは残る
    let tail = Value::cons(Value::Number(2.0), Value::Number(3.0));
    drop(Value::cons(Value::Number(1.0), tail.clone()));
    assert_eq!(tail.to_string(), "(2 . 3)");
}
