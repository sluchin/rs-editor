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

/// 記号, 分数, ベクトル, 単位. 値は, 項の順を除いて Emacs 30.2 の `calc-eval` と同じ.
#[test]
fn test_calc_eval_symbols_fractions_vectors_and_units() {
    check(&[
        ("a+a", "2 a"),
        ("a*a", "a^2"),
        ("2 a + 3 a - a", "4 a"),
        ("(a+b)^2", "(a + b)^2"),
        ("x*2", "2 x"),
        ("b+a", "b + a"),
        ("a - a", "0"),
        ("a/a", "1"),
        ("2*(a+1)", "2 a + 2"),
        ("x^2 x", "x^3"),
        ("-a", "-a"),
        ("1/a", "1 / a"),
        ("a/2", "a / 2"),
        ("sqrt(x)", "sqrt(x)"),
        ("x + 0", "x"),
        ("3 + x + 4", "x + 7"),
        ("a*b+b*a", "2 a b"),
        ("1:3 + 1:6", "1:2"),
        ("[1,2,3] + [4,5,6]", "[5, 7, 9]"),
        ("2 [1,2]", "[2, 4]"),
        ("[1,2]*[3,4]", "11"),
        ("a^0", "1"),
        ("(x y)^2", "x^2 y^2"),
        ("x^-1", "x^-1"),
        ("x - 2 y", "x - 2 y"),
        ("deriv(x^3 + 2 x, x)", "3 x^2 + 2"),
        ("expand((a+b)^2)", "a^2 + 2 a b + b^2"),
        ("expand(2 (x+1))", "2 x + 2"),
        ("usimplify(3 m + 20 cm)", "3.2 m"),
        ("usimplify(2 m * 3 m)", "6 m^2"),
        ("vsum([1,2,3])", "6"),
        ("vmean([1,2,3,4])", "2.5"),
        ("a = b", "a = b"),
        ("4:6", "2:3"),
        ("2:1", "2"),
        ("1:3 * 3", "1"),
        ("idiv(7,2)", "3"),
        ("simplify(a + a)", "2 a"),
    ]);
}

#[test]
fn test_calc_eval_more_symbolic_forms() {
    check(&[
        // 分数
        ("1:2 - 1:3", "1:6"),
        ("2:3 / 4", "1:6"),
        ("(2:3)^2", "4:9"),
        ("(2:3)^-2", "9:4"),
        ("1:2 + 0.5", "1."),
        ("-1:2", "-1:2"),
        ("abs(-1:2)", "1:2"),
        ("floor(7:2)", "3"),
        ("1 + 1:2", "3:2"),
        ("-(1:2)", "-1:2"),
        ("pfloat(1:4)", "0.25"),
        ("pfrac(0.75)", "3:4"),
        ("pfrac(-0.333333333333)", "-1:3"),
        ("pfrac(3)", "3"),
        // 式の形
        ("a - b", "a - b"),
        ("a + 1 - 1", "a"),
        ("a / b", "a / b"),
        ("a / (b + 1)", "a / (b + 1)"),
        ("(a + 1) / 2", "(a + 1) / 2"),
        ("a / b / c", "a / (b c)"),
        ("a / (b c)", "a / (b c)"),
        ("a / (b / c)", "a c / b"),
        ("(a / b) * c", "a c / b"),
        ("c * (a / b)", "c a / b"),
        ("a / 1", "a"),
        ("0 / a", "0"),
        ("x^3 / x", "x^2"),
        ("x y / x", "y"),
        ("x / x^2", "x^-1"),
        ("2 x / x^2", "2 x^-1"),
        ("-(a + b)", "-a - b"),
        ("(a^2)^3", "a^6"),
        ("a^b", "a^b"),
        ("(a+1)^x", "(a + 1)^x"),
        ("(-2)^x", "(-2)^x"),
        ("2 (a + b) c", "(2 a + 2 b) c"),
        ("x^1", "x"),
        ("a % 3", "mod(a, 3)"),
        ("a \\ 3", "idiv(a, 3)"),
        ("a!", "fact(a)"),
        ("f", "f"),
        ("sin(x)", "sin(x)"),
        ("[a, 1] - 1", "[a - 1, 0]"),
        ("1 + [1, 2]", "[2, 3]"),
        ("abs([-1, 2])", "[1, 2]"),
        ("[2, 4] / 2", "[1, 2]"),
        ("[2, 3]^2", "[4, 9]"),
        ("[]", "[]"),
        ("vlen([1, 2])", "2"),
        ("vmax([1, 3, 2])", "3"),
        ("vmin([4, 3, 5])", "3"),
        ("vconcat([1], 2)", "[1, 2]"),
        // 微分と展開
        ("deriv(5, x)", "0"),
        ("deriv(y, x)", "0"),
        ("deriv(x y, x)", "y"),
        ("deriv(x / y, x)", "y^-1"),
        ("deriv(exp(2 x), x)", "2 exp(2 x)"),
        ("deriv(ln(x), x)", "1 / x"),
        ("deriv(sqrt(x), x)", "1 / (2 sqrt(x))"),
        ("deriv(sin(x), x)", "pi cos(x) / 180"),
        ("expand((x + 1) (x - 1))", "x^2 - 1"),
        ("expand(x^2)", "x^2"),
        ("expand(3)", "3"),
        // 単位
        ("uconvert(1 mi, km)", "1.609344 km"),
        ("uconvert(100 km/hr, m/s)", "27.7777777778 m / s"),
        ("uconvert(1 lb, kg)", "0.45359237 kg"),
        ("uconvert(1 N, kg m / s^2)", "kg m / s^2"),
        ("uconvert(2 m, m)", "2 m"),
        ("usimplify((1 km / h) * 30 min)", "0.5 km"),
        ("usimplify(1 m + 1 ft - 0.3048 m)", "m"),
        ("usimplify(5)", "5"),
        ("tconvert(32 degF, degC)", "0 degC"),
        ("tconvert(33 degF, degC)", "0.555555555556 degC"),
        ("tconvert(100 degC, K)", "373.15 K"),
        ("tconvert(212 degF, degC)", "100 degC"),
        ("tconvert(273.15 K, degC)", "0 degC"),
        ("tconvert(1 K, degC)", "-272.15 degC"),
    ]);
}

#[test]
fn test_calc_eval_symbolic_errors() {
    let cases = [
        ("1:0", "Division by zero"),
        ("1:", "Bad number"),
        ("a / 0", "Division by zero"),
        ("[1] + [1, 2]", "Dimension"),
        ("[1] * [1, 2]", "Dimension"),
        ("deriv(x^x, x)", "Cannot differentiate"),
        ("deriv(abs(x), x)", "Cannot differentiate"),
        ("expand((a + b)^100)", "too large"),
        ("uconvert(1 m, s)", "Inconsistent units"),
        ("uconvert(x, m)", "Not a unit"),
        ("usimplify(m^x)", "Not a unit"),
        ("usimplify(m^0.5)", "Not a unit"),
        ("usimplify(sin(x))", "Not a unit"),
        ("tconvert(1 m, degC)", "Not a temperature"),
        ("tconvert(5, degC)", "Not a temperature"),
        ("tconvert(1 degC, 2)", "Not a temperature"),
        ("vmax([a])", "numbers expected"),
        ("vmean([])", "numbers expected"),
        ("foo(x)", "Unknown function"),
        ("[1, 2", "Expected"),
    ];
    let expressions: Vec<&str> = cases.iter().map(|c| c.0).collect();
    for ((expression, error), value) in cases.iter().zip(calc(&expressions)) {
        assert!(value.contains(error), "{expression}: {value}");
    }
}

#[test]
fn test_calculator_symbols_units_vectors_and_trail() {
    let mut commands = setup();
    press(&mut commands, "C-x * c");
    // スタックに式を積んで, キーを順に押し, 一番上の値を確かめる
    for (value, keys, answers, expected) in [
        ("x^2", ["a", "d"], &["x"][..], "2 x"),
        ("(a + 1)^2", ["a", "x"], &[], "a^2 + 2 a + 1"),
        ("a + a", ["a", "s"], &[], "2 a"),
        ("1 mi", ["u", "c"], &["km"], "1.609344 km"),
        ("1 m + 50 cm", ["u", "s"], &[], "1.5 m"),
        ("212 degF", ["u", "t"], &["degC"], "100 degC"),
        ("[1, 2, 6]", ["u", "+"], &[], "9"),
        ("[1, 2, 6]", ["u", "#"], &[], "3"),
        ("[1, 2, 6]", ["u", "M"], &[], "3"),
        ("[1, 2, 6]", ["u", "X"], &[], "6"),
        ("[1, 2, 6]", ["u", "N"], &[], "1"),
        ("1:4", ["c", "f"], &[], "0.25"),
        ("0.75", ["c", "F"], &[], "3:4"),
    ] {
        eval_stack(&commands, &[value]);
        answer(&commands, answers);
        press(&mut commands, &keys.join(" "));
        assert_eq!(
            text(&commands),
            format!("1:  {expected}\n    ."),
            "{keys:?} {value}"
        );
    }
    // ベクトルにまとめる, つなぐ, ばらす
    eval_stack(&commands, &["1", "[2, 3]"]);
    press(&mut commands, "|");
    assert_eq!(text(&commands), "1:  [1, 2, 3]\n    .");
    press(&mut commands, "v u");
    assert_eq!(text(&commands), "3:  1\n2:  2\n1:  3\n    .");
    press(&mut commands, "v p");
    assert_eq!(text(&commands), "2:  1\n1:  [2, 3]\n    .");
    eval_stack(&commands, &["[[1, 2], 3]"]);
    press(&mut commands, "v u");
    assert_eq!(text(&commands), "2:  [1, 2]\n1:  3\n    .");
    press(&mut commands, "v u");
    assert_eq!(message(&commands), "Not a vector");
    // 分数モードと軌跡
    press(&mut commands, "m f");
    assert_eq!(message(&commands), "Fraction mode enabled");
    eval_stack(&commands, &["1/3"]);
    assert_eq!(text(&commands), "1:  1:3\n    .");
    press(&mut commands, "m f");
    assert_eq!(message(&commands), "Fraction mode disabled");
    press(&mut commands, "t d");
    press(&mut commands, "P");
    let trail = "(with-current-buffer \"*Calc Trail*\" (buffer-string))";
    let shown = commands
        .evaluator()
        .eval_with(trail, commands.host())
        .unwrap()
        .to_string();
    assert!(shown.contains("1:3\\n3.14159265359\\n"), "{shown}");
    press(&mut commands, "t d");
}

/// スタックを, `values` の式を順に積んだものにする (最後が一番上).
fn eval_stack(commands: &rseditor_core::command_loop::CommandLoop<screen::Ui>, values: &[&str]) {
    let mut code = String::from("(set! calc--stack '())");
    for value in values {
        code.push_str(&format!(" (calc--push {value:?})"));
    }
    commands
        .evaluator()
        .eval_with(&code, commands.host())
        .unwrap();
}

#[test]
fn test_calc_eval_partial_cancel_large_expansion_and_float_fractions() {
    // 一部だけが約せる割り算
    let shown = calc(&["x^2 / (x y)"]);
    assert_eq!(shown, ["x / y"]);
    // 負の小数の底は, 括弧に入れる
    assert_eq!(calc(&["(-2.5)^x"]), ["(-2.5)^x"]);
    // 負の分数の指数
    let shown = calc(&["x^(-1:2)"]);
    assert!(shown[0].contains('x'), "{shown:?}");
    // 項が多すぎる展開
    let sum = |prefix: &str| {
        let terms: Vec<String> = (0..40).map(|n| format!("{prefix}{n}")).collect();
        format!("({})", terms.join(" + "))
    };
    let large = calc(&[&format!("expand({} {})", sum("a"), sum("b"))]);
    assert!(large[0].contains("too large"), "{large:?}");
    // 分数モードでも, 小数は小数
    let ev = rseditor_core::scheme::loadup::evaluator();
    let commands = setup();
    let value = ev.eval_with("(calc-eval \"1.5 / 2\" #t)", commands.host());
    assert_eq!(value.unwrap(), "\"0.75\"");
}
