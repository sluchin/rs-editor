//! `calc-eval` と Calculator (`lisp/calc.scm`) のテスト. 式の値は, Emacs 30.2 の `calc-eval` の結果.

#[path = "common/loop.rs"]
mod screen;
use screen::{answer, message, name, press, setup, text};

/// 式を順に `calc-eval` で計算する. エラーは `error: ...`.
fn calc(expressions: &[&str]) -> Vec<String> {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let commands = setup();
    let one = |expression: &&str| {
        let form = format!("(calc-eval {expression:?})");
        match ev.eval_with(&form, commands.host()) {
            Ok(value) => value.trim_matches('"').to_string(),
            Err(e) => format!("error: {e}"),
        }
    };
    expressions.iter().map(one).collect()
}

/// 式と値の組を確かめる.
fn check(cases: &[(&str, &str)]) {
    let expressions: Vec<&str> = cases.iter().map(|c| c.0).collect();
    for ((expression, expected), value) in cases.iter().zip(calc(&expressions)) {
        assert_eq!(value, *expected, "{expression}");
    }
}

#[test]
fn test_calc_eval_matches_emacs() {
    check(&[
        ("2^100", "1267650600228229401496703205376"),
        ("10/4", "2.5"),
        ("6/3", "2"),
        ("6./3", "2."),
        ("sqrt(2)", "1.41421356237"),
        ("sqrt(2)^2", "1.99999999999"),
        ("sqrt(16)", "4"),
        ("sqrt(10^24)", "1000000000000"),
        ("sqrt(2.25)", "1.5"),
        ("1e20*10", "1e21"),
        ("0.1+0.2", "0.3"),
        ("-7 % 3", "2"),
        ("7 % -3", "-2"),
        ("7.5%2", "1.5"),
        ("10\\3", "3"),
        ("-7\\2", "-4"),
        ("idiv(7,-2)", "-4"),
        ("2*3+4", "10"),
        ("1/2*4", "0.125"),
        ("6/2*3", "1"),
        ("100/10/2", "5"),
        ("1 + 2 ^ 3 ^ 2", "513"),
        ("-2^2", "-4"),
        ("-3!", "-6"),
        ("2^-1", "0.5"),
        ("2^-10", "9.765625e-4"),
        ("10^-2", "0.01"),
        ("0^0", "1"),
        ("2^0.5", "1.41421356237"),
        ("4^0.5", "2."),
        ("8^(1/3)", "2."),
        ("2.0^100", "1.26765060023e30"),
        ("1/3", "0.333333333333"),
        ("2/3", "0.666666666667"),
        ("1/30", "0.0333333333333"),
        ("1/300", "3.33333333333e-3"),
        ("1/3e5", "3.33333333333e-6"),
        ("2.5*4", "10."),
        ("100.5-0.5", "100."),
        ("3.-3", "0."),
        ("-2.5", "-2.5"),
        ("-0.001", "-1e-3"),
        ("0.00999", "9.99e-3"),
        ("0.0100", "0.01"),
        ("0.0012", "1.2e-3"),
        ("1.5e-7", "1.5e-7"),
        ("123456.0*1e9", "1.23456e14"),
        ("1e11+0.", "100000000000."),
        ("1e12+0.", "1e12"),
        ("123456789012.5", "123456789013."),
        ("999999999999.9", "1e12"),
        ("123456789*987654321", "121932631112635269"),
        ("12345678901234567890+1", "12345678901234567891"),
        ("1.0*12345678901234567890", "1.23456789012e19"),
        ("5!", "120"),
        ("floor(-2.5)", "-3"),
        ("floor(1e20+0.5)", "100000000000000000000"),
        ("round(2.5)", "3"),
        ("round(-2.5)", "-3"),
        ("exp(1)", "2.71828182846"),
        ("ln(10)", "2.30258509299"),
        ("log10(1000)", "3"),
        ("sin(30)", "0.5"),
        ("sin(180)", "0"),
        ("cos(60)", "0.5"),
        ("sin(90)+cos(90)", "1"),
        ("tan(45)", "1."),
        ("arcsin(1)", "90"),
        ("arctan(1)", "45"),
        ("abs(-3)", "3"),
        ("abs(-2.5)", "2.5"),
    ]);
}

#[test]
fn test_calc_eval_other_functions() {
    check(&[
        ("pi", "3.14159265359"),
        ("e()", "2.71828182846"),
        ("+4", "4"),
        (".5", "0.5"),
        ("2e+3", "2000."),
        ("mod(7,3)", "1"),
        ("log(8,2)", "3"),
        ("min(2,3)+max(2,3)*10", "32"),
        ("ceil(2.1)", "3"),
        ("trunc(-2.9)", "-2"),
        ("round(7)", "7"),
        ("abs(-1.)", "1."),
        ("ln(1.0)", "0."),
        ("arccos(0)", "90"),
        ("cos(180)", "-1"),
        ("tan(180)", "0"),
        ("sin(45)", "0.707106781187"),
        ("7.5\\2", "3"),
        ("arcsin(0.5)", "30."),
        ("arctan(2)", "63.4349488229"),
        ("cos(0)", "1"),
        ("1^100000000000000000000", "1"),
        ("(-1)^3", "-1"),
        ("(-1)^4", "1"),
        ("0^5", "0"),
        ("(-2.5)^2", "6.25"),
    ]);
}

#[test]
fn test_calc_eval_errors() {
    let cases = [
        ("7/0", "Division by zero"),
        ("1%0", "Division by zero"),
        ("0^-1", "Division by zero"),
        ("tan(90)", "Division by zero"),
        ("sqrt(-4)", "Complex"),
        ("(-8)^(1/3)", "Complex"),
        ("arcsin(2)", "Complex"),
        ("ln(0)", "out of range"),
        ("log(8,1)", "out of range"),
        ("1e999", "overflow"),
        ("1e308*10", "overflow"),
        ("2^1000000", "too large"),
        ("2^100000000000", "too large"),
        ("(2^90000)*(2^90000)*(2^90000)", "too large"),
        ("1e308\\1e-308", "overflow"),
        ("(2^150000)*(2^150000)", "too large"),
        ("2.5!", "Factorial"),
        ("6000!", "Factorial"),
        ("foo(1)", "Unknown function"),
        ("sin()", "Wrong number"),
        ("sin(1,2)", "Wrong number"),
        ("min(1,2,3)", "Wrong number"),
        ("(1", "Expected"),
        ("sin(1", "Expected"),
        ("", "Expected a number"),
        ("2 3", "Unexpected"),
        (".", "Bad number"),
    ];
    let expressions: Vec<&str> = cases.iter().map(|c| c.0).collect();
    for ((expression, error), value) in cases.iter().zip(calc(&expressions)) {
        assert!(value.contains(error), "{expression}: {value}");
    }
    let nested = format!("{}1{}", "(".repeat(300), ")".repeat(300));
    assert!(calc(&[&nested])[0].contains("nested"));
}

#[test]
fn test_calculator_stack() {
    let mut commands = setup();
    press(&mut commands, "C-x * *");
    assert_eq!(name(&commands), "*Calculator*");
    assert_eq!(text(&commands), "    .");

    answer(&commands, &["RET"]);
    press(&mut commands, "1");
    answer(&commands, &["0", "+"]);
    press(&mut commands, "2");
    assert_eq!(text(&commands), "1:  21\n    .");

    press(&mut commands, "RET");
    press(&mut commands, "*");
    assert_eq!(text(&commands), "1:  441\n    .");
    press(&mut commands, "Q");
    press(&mut commands, "n");
    press(&mut commands, "A");
    press(&mut commands, "&");
    press(&mut commands, "&");
    assert_eq!(text(&commands), "1:  21.\n    .");

    press(&mut commands, "P");
    press(&mut commands, "TAB");
    assert_eq!(text(&commands), "2:  3.14159265359\n1:  21.\n    .");
    press(&mut commands, "' ");
}

#[test]
fn test_calculator_commands() {
    let mut commands = setup();
    press(&mut commands, "C-x * c");
    for (first, second, operator, expected) in [
        ("7", "3", "-", "4"),
        ("7", "2", "/", "3.5"),
        ("2", "8", "^", "256"),
        ("7", "3", "%", "1"),
        ("7", "3", "\\", "2"),
    ] {
        answer(&commands, &["RET"]);
        press(&mut commands, first);
        // 数の入力は, 演算子のキーで終わる
        answer(&commands, &[operator]);
        press(&mut commands, second);
        assert_eq!(text(&commands), format!("1:  {expected}\n    ."));
        press(&mut commands, "DEL");
    }
    answer(&commands, &["RET"]);
    press(&mut commands, "5");
    for (key, expected) in [
        ("!", "120"),
        ("L", "4.78749174278"),
        ("E", "120."),
        ("F", "120"),
        ("R", "120"),
        ("S", "0.866025403784"),
        ("C", "0.999885770642"),
        ("T", "0.0174530706425"),
    ] {
        press(&mut commands, key);
        assert_eq!(text(&commands), format!("1:  {expected}\n    ."), "{key}");
    }
}

#[test]
fn test_calculator_entry_undo_and_copy() {
    let mut commands = setup();
    press(&mut commands, "a C-x * *");
    // 符号を変え, 1 文字消してから積む
    answer(&commands, &["_", "5", "DEL", "4", "_", "_", "SPC"]);
    press(&mut commands, "1");
    assert_eq!(text(&commands), "1:  -14\n    .");
    // 空になるまで消すと, 何も積まない
    answer(&commands, &["DEL", "DEL"]);
    press(&mut commands, "1");
    assert_eq!(text(&commands), "1:  -14\n    .");
    answer(&commands, &["C-g"]);
    press(&mut commands, "1");
    answer(&commands, &["Z"]);
    press(&mut commands, "1");
    assert!(
        message(&commands).contains("undefined"),
        "{}",
        message(&commands)
    );

    answer(&commands, &["2+3*4"]);
    press(&mut commands, "'");
    assert_eq!(text(&commands), "3:  -14\n2:  1\n1:  14\n    .");
    press(&mut commands, "M-TAB");
    assert_eq!(text(&commands), "3:  1\n2:  14\n1:  -14\n    .");
    press(&mut commands, "U");
    press(&mut commands, "U");
    assert_eq!(text(&commands), "2:  -14\n1:  1\n    .");
    press(&mut commands, "D");
    assert_eq!(text(&commands), "3:  -14\n2:  1\n1:  14\n    .");
    press(&mut commands, "D D");
    assert!(message(&commands).contains("No further redo"));

    press(&mut commands, "?");
    assert!(message(&commands).starts_with("+ -"));
    press(&mut commands, "y");
    press(&mut commands, "q");
    assert_eq!(name(&commands), "*scratch*");
    assert!(text(&commands).contains("14"));

    press(&mut commands, "C-x * *");
    press(&mut commands, "DEL DEL DEL DEL");
    assert!(message(&commands).contains("Too few"));
    for _ in 0..20 {
        press(&mut commands, "U");
    }
    assert!(message(&commands).contains("No further undo"));
}

#[test]
fn test_quick_calc() {
    let mut commands = setup();
    answer(&commands, &["2^10", "3*3"]);
    press(&mut commands, "C-x * q");
    assert_eq!(message(&commands), "Result: 2^10 =>  1024");
    press(&mut commands, "C-u C-x * q");
    assert_eq!(text(&commands), "9");
}
