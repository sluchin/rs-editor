//! `calc-eval`: Emacs の calc の, 数の計算. 整数は桁数に上限が無く, 小数は calc の既定と同じ 12 桁です.
//!
//! 式の読み方も calc と同じです. `*` は `/`, `%`, `\` より強く結び付くので, `1/2*4` は `1/(2*4)` です.

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{FromPrimitive, Signed, ToPrimitive, Zero};

use crate::builtins::{fixed, string};
use crate::error::Error;
use crate::evaluator::Machine;
use crate::register;
use crate::registry::Registry;
use crate::value::Value;

/// 有効な桁数 (`calc-internal-prec`).
const PRECISION: usize = 12;
/// 整数の大きさの上限 (ビット). これを超える計算は, 固まらないようにエラーにします.
const MAX_BITS: u64 = 200_000;
/// 階乗を求める数の上限.
const MAX_FACTORIAL: u32 = 5000;
/// 括弧などの入れ子の上限.
const MAX_DEPTH: usize = 200;

/// calc の数.
#[derive(Clone)]
enum Num {
    Int(BigInt),
    Float(f64),
}

fn fail<T>(message: &str) -> Result<T, Error> {
    Err(message.to_string().into())
}

/// 小数を 12 桁に丸めます (十進で四捨五入する).
fn float(x: f64) -> Result<Num, Error> {
    if !x.is_finite() {
        return fail("Floating-point overflow");
    }
    let text = format!("{:.16e}", x.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    let mut head: u64 = digits[..PRECISION]
        .iter()
        .fold(0, |n, d| n * 10 + u64::from(d - b'0'));
    if digits[PRECISION] >= b'5' {
        head += 1;
    }
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let rounded: f64 = format!("{head}e{}", exponent - (PRECISION as i32 - 1))
        .parse()
        .unwrap_or(x.abs());
    Ok(Num::Float(if x < 0.0 { -rounded } else { rounded }))
}

fn int(n: BigInt) -> Result<Num, Error> {
    if n.bits() > MAX_BITS {
        return fail("Integer too large");
    }
    Ok(Num::Int(n))
}

impl Num {
    fn to_float(&self) -> f64 {
        match self {
            Num::Int(n) => n.to_f64().unwrap_or(f64::INFINITY),
            Num::Float(x) => *x,
        }
    }

    fn is_zero(&self) -> bool {
        match self {
            Num::Int(n) => n.is_zero(),
            Num::Float(x) => *x == 0.0,
        }
    }

    /// calc の書き方にします. 小数は, 整数の値でも `.` を付け, 大きい値と小さい値は指数で書きます.
    fn format(&self) -> String {
        let x = match self {
            Num::Int(n) => return n.to_string(),
            Num::Float(x) => *x,
        };
        if x == 0.0 {
            return "0.".to_string();
        }
        let text = format!("{:.*e}", PRECISION - 1, x.abs());
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let exponent: i32 = exponent.parse().unwrap_or(0);
        let digits = mantissa.replace('.', "");
        let digits = digits.trim_end_matches('0');
        let sign = if x < 0.0 { "-" } else { "" };
        let point = |whole: &str, rest: &str| format!("{sign}{whole}.{rest}");
        if !(-2..PRECISION as i32).contains(&exponent) {
            let mantissa = match digits.len() {
                1 => format!("{sign}{digits}"),
                _ => point(&digits[..1], &digits[1..]),
            };
            format!("{mantissa}e{exponent}")
        } else if exponent < 0 {
            point(
                "0",
                &format!("{}{digits}", "0".repeat((-exponent - 1) as usize)),
            )
        } else {
            let whole = exponent as usize + 1;
            if digits.len() <= whole {
                point(&format!("{digits}{}", "0".repeat(whole - digits.len())), "")
            } else {
                point(&digits[..whole], &digits[whole..])
            }
        }
    }
}

/// 2 つの数の四則. 両方が整数なら整数のまま計算します.
fn arithmetic(op: char, a: Num, b: Num) -> Result<Num, Error> {
    if matches!(op, '/' | '%' | '\\') && b.is_zero() {
        return fail("Division by zero");
    }
    match (op, a, b) {
        ('+', Num::Int(a), Num::Int(b)) => int(a + b),
        ('-', Num::Int(a), Num::Int(b)) => int(a - b),
        ('*', Num::Int(a), Num::Int(b)) => int(a * b),
        ('/', Num::Int(a), Num::Int(b)) if a.is_multiple_of(&b) => int(a / b),
        ('\\', Num::Int(a), Num::Int(b)) => int(a.div_floor(&b)),
        ('%', Num::Int(a), Num::Int(b)) => int(a.mod_floor(&b)),
        (op, a, b) => {
            let (a, b) = (a.to_float(), b.to_float());
            match op {
                '+' => float(a + b),
                '-' => float(a - b),
                '*' => float(a * b),
                '/' => float(a / b),
                '\\' => whole((a / b).floor()),
                _ => float(a - b * (a / b).floor()),
            }
        }
    }
}

fn whole(x: f64) -> Result<Num, Error> {
    match BigInt::from_f64(x) {
        Some(n) => int(n),
        None => fail("Floating-point overflow"),
    }
}

fn power(a: Num, b: Num) -> Result<Num, Error> {
    if let (Num::Int(a), Num::Int(b)) = (&a, &b) {
        if !b.is_negative() {
            // 0, 1, -1 は, 指数がいくら大きくても小さい
            if a.bits() <= 1 {
                let odd = b.is_odd();
                return int(match (a.is_zero(), b.is_zero()) {
                    (true, false) => BigInt::zero(),
                    (false, _) if a.is_negative() && odd => a.clone(),
                    _ => BigInt::from(1),
                });
            }
            return match b.to_u32() {
                Some(b) if a.bits().saturating_mul(u64::from(b)) <= MAX_BITS => int(a.pow(b)),
                _ => fail("Integer too large"),
            };
        }
    }
    if a.is_zero() && b.to_float() < 0.0 {
        return fail("Division by zero");
    }
    let (a, b) = (a.to_float(), b.to_float());
    if a < 0.0 && b.fract() != 0.0 {
        return fail("Complex numbers are not supported");
    }
    float(a.powf(b))
}

fn factorial(a: Num) -> Result<Num, Error> {
    let n = match a {
        Num::Int(n) => n.to_u32().filter(|n| *n <= MAX_FACTORIAL),
        Num::Float(_) => None,
    };
    match n {
        Some(n) => int((1..=n).map(BigInt::from).product()),
        None => fail("Factorial needs an integer from 0 to 5000"),
    }
}

/// 整数の引数で, 結果も整数になる値は, 整数にします (`arctan(1)` は `45`).
fn exact_for(argument: &Num, result: f64) -> Result<Num, Error> {
    if matches!(argument, Num::Int(_)) && (result - result.round()).abs() < 1e-9 {
        whole(result.round())
    } else {
        float(result)
    }
}

/// 関数を呼びます. 角度は度です.
fn call(name: &str, args: Vec<Num>) -> Result<Num, Error> {
    let mut args = args.into_iter();
    let (first, second) = (args.next(), args.next());
    if args.next().is_some() {
        return fail("Wrong number of arguments");
    }
    match (name, first, second) {
        ("pi", None, None) => float(std::f64::consts::PI),
        ("e", None, None) => float(std::f64::consts::E),
        ("idiv", Some(a), Some(b)) => arithmetic('\\', a, b),
        ("mod", Some(a), Some(b)) => arithmetic('%', a, b),
        ("log", Some(a), Some(b)) => {
            let (x, base) = (a.to_float(), b.to_float());
            if x <= 0.0 || base <= 0.0 || base == 1.0 {
                return fail("Logarithm of a number out of range");
            }
            exact_for(&a, x.ln() / base.ln())
        }
        ("min" | "max", Some(a), Some(b)) => {
            let a_is_less = a.to_float() < b.to_float();
            Ok(if a_is_less == (name == "min") { a } else { b })
        }
        (_, Some(a), None) => unary(name, a),
        _ => fail("Wrong number of arguments"),
    }
}

fn unary(name: &str, a: Num) -> Result<Num, Error> {
    let x = a.to_float();
    match name {
        "abs" => match a {
            Num::Int(n) => int(n.abs()),
            Num::Float(x) => float(x.abs()),
        },
        "floor" | "ceil" | "round" | "trunc" => match a {
            Num::Int(n) => int(n),
            Num::Float(x) => whole(match name {
                "floor" => x.floor(),
                "ceil" => x.ceil(),
                "round" => x.round(),
                _ => x.trunc(),
            }),
        },
        "sqrt" => {
            if x < 0.0 {
                return fail("Complex numbers are not supported");
            }
            match &a {
                Num::Int(n) if n.sqrt().pow(2) == *n => int(n.sqrt()),
                _ => float(x.sqrt()),
            }
        }
        "exp" => float(x.exp()),
        "ln" | "log10" if x <= 0.0 => fail("Logarithm of a number out of range"),
        "ln" => float(x.ln()),
        "log10" => exact_for(&a, x.log10()),
        "sin" | "cos" | "tan" => {
            let radians = x.to_radians();
            // 90 度の倍数は, 誤差を出さない
            let quarter = matches!(&a, Num::Int(n) if n.mod_floor(&BigInt::from(90)).is_zero());
            match name {
                "tan" if quarter && (x / 90.0) % 2.0 != 0.0 => fail("Division by zero"),
                "tan" if quarter => int(BigInt::zero()),
                "tan" => float(radians.tan()),
                "sin" if quarter => whole(radians.sin().round()),
                "sin" => float(radians.sin()),
                _ if quarter => whole(radians.cos().round()),
                _ => float(radians.cos()),
            }
        }
        "arcsin" | "arccos" if x.abs() > 1.0 => fail("Complex numbers are not supported"),
        "arcsin" => exact_for(&a, x.asin().to_degrees()),
        "arccos" => exact_for(&a, x.acos().to_degrees()),
        "arctan" => exact_for(&a, x.atan().to_degrees()),
        _ => Err(format!("Unknown function: {name}").into()),
    }
}

/// 式を読みながら計算します.
struct Parser<'a> {
    rest: &'a str,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    /// 次の文字が `c` なら, 読み進めます.
    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.rest = &self.rest[c.len_utf8()..];
        }
        found
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> &str {
        let end = self.rest.find(|c| !keep(c)).unwrap_or(self.rest.len());
        let (head, tail) = self.rest.split_at(end);
        self.rest = tail;
        head
    }

    fn sum(&mut self) -> Result<Num, Error> {
        let mut value = self.quotient()?;
        loop {
            let op = match self.peek() {
                Some(op @ ('+' | '-')) if self.eat(op) => op,
                _ => return Ok(value),
            };
            value = arithmetic(op, value, self.quotient()?)?;
        }
    }

    fn quotient(&mut self) -> Result<Num, Error> {
        let mut value = self.product()?;
        loop {
            let op = match self.peek() {
                Some(op @ ('/' | '%' | '\\')) if self.eat(op) => op,
                _ => return Ok(value),
            };
            value = arithmetic(op, value, self.product()?)?;
        }
    }

    fn product(&mut self) -> Result<Num, Error> {
        let mut value = self.signed()?;
        while self.eat('*') {
            value = arithmetic('*', value, self.signed()?)?;
        }
        Ok(value)
    }

    /// 符号の付いた数. 累乗は右から結び付きます.
    fn signed(&mut self) -> Result<Num, Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return fail("Expression nested too deeply");
        }
        let value = if self.eat('-') {
            arithmetic('-', Num::Int(BigInt::zero()), self.signed()?)?
        } else if self.eat('+') {
            self.signed()?
        } else {
            let mut value = self.atom()?;
            while self.eat('!') {
                value = factorial(value)?;
            }
            if self.eat('^') {
                value = power(value, self.signed()?)?;
            }
            value
        };
        self.depth -= 1;
        Ok(value)
    }

    fn atom(&mut self) -> Result<Num, Error> {
        if self.eat('(') {
            let value = self.sum()?;
            return match self.eat(')') {
                true => Ok(value),
                false => fail("Expected `)'"),
            };
        }
        match self.peek() {
            Some(c) if c.is_ascii_digit() || c == '.' => self.number(),
            Some(c) if c.is_ascii_alphabetic() => {
                let name = self.take_while(|c| c.is_ascii_alphanumeric()).to_string();
                let mut args = Vec::new();
                if self.eat('(') && !self.eat(')') {
                    args.push(self.sum()?);
                    while self.eat(',') {
                        args.push(self.sum()?);
                    }
                    if !self.eat(')') {
                        return fail("Expected `)'");
                    }
                }
                call(&name, args)
            }
            _ => fail("Expected a number"),
        }
    }

    fn number(&mut self) -> Result<Num, Error> {
        let start = self.rest;
        let whole = self.take_while(|c| c.is_ascii_digit()).len();
        let mut is_float = false;
        if let Some(rest) = self.rest.strip_prefix('.') {
            self.rest = rest;
            is_float = true;
            self.take_while(|c| c.is_ascii_digit());
        }
        // `e` の後に数字が続くときだけ, 指数
        if let Some(rest) = self.rest.strip_prefix('e') {
            let unsigned = rest.strip_prefix(['+', '-']).unwrap_or(rest);
            if unsigned.starts_with(|c: char| c.is_ascii_digit()) {
                self.rest = unsigned;
                is_float = true;
                self.take_while(|c| c.is_ascii_digit());
            }
        }
        let text = &start[..start.len() - self.rest.len()];
        let parsed = if is_float {
            text.parse().ok().map(float)
        } else {
            BigInt::parse_bytes(&text.as_bytes()[..whole], 10).map(int)
        };
        parsed.unwrap_or_else(|| fail("Bad number"))
    }
}

/// 式を計算して, calc の書き方の文字列にします.
fn evaluate(text: &str) -> Result<String, Error> {
    let mut parser = Parser {
        rest: text,
        depth: 0,
    };
    let value = parser.sum()?;
    match parser.peek() {
        None => Ok(value.format()),
        Some(c) => Err(format!("Unexpected `{c}'").into()),
    }
}

fn calc_eval(_: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error> {
    let [text] = fixed(name, args)?;
    evaluate(string(name, &text)?).map(Value::String)
}

/// この モジュールの手続きを登録します.
pub fn register(registry: &mut Registry) {
    register!(registry, "calc-eval" => calc_eval);
}
