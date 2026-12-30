//! `calc-eval`: Emacs の calc の計算. 整数は桁数に上限が無く, 小数は calc の既定と同じ 12 桁です.
//! 分数 (`1:3`), 変数のある式, ベクトル, 微分 (`deriv`), 展開 (`expand`), 単位の変換も扱います.
//!
//! 式の読み方も calc と同じです. `*` は `/`, `%`, `\` より強く結び付くので, `1/2*4` は `1/(2*4)` です.

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{FromPrimitive, One, Signed, ToPrimitive, Zero};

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
    /// 約分した分数. 分母は 2 以上.
    Frac(BigInt, BigInt),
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

/// 分数を約分します. 分母が 1 なら整数にします.
fn fraction(numerator: BigInt, denominator: BigInt) -> Result<Num, Error> {
    if denominator.is_zero() {
        return fail("Division by zero");
    }
    let divisor = numerator.gcd(&denominator) * denominator.signum();
    let (n, d) = (numerator / &divisor, denominator / &divisor);
    if d.is_one() {
        return int(n);
    }
    int(d.clone())?;
    int(n.clone())?;
    Ok(Num::Frac(n, d))
}

impl Num {
    fn integer(n: i64) -> Num {
        Num::Int(BigInt::from(n))
    }

    /// 整数か分数なら, 分子と分母.
    fn ratio(&self) -> Option<(BigInt, BigInt)> {
        match self {
            Num::Int(n) => Some((n.clone(), BigInt::one())),
            Num::Frac(n, d) => Some((n.clone(), d.clone())),
            Num::Float(_) => None,
        }
    }

    fn is_one(&self) -> bool {
        // 分母が 1 の分数は整数にするので, 分数は 1 にならない
        match self {
            Num::Float(x) => *x == 1.0,
            other => matches!(other, Num::Int(n) if n.is_one()),
        }
    }

    fn is_negative(&self) -> bool {
        match self {
            Num::Int(n) | Num::Frac(n, _) => n.is_negative(),
            Num::Float(x) => *x < 0.0,
        }
    }

    fn negated(&self) -> Num {
        match self {
            Num::Int(n) => Num::Int(-n),
            Num::Frac(n, d) => Num::Frac(-n, d.clone()),
            Num::Float(x) => Num::Float(-x),
        }
    }

    fn to_float(&self) -> f64 {
        match self {
            Num::Int(n) => n.to_f64().unwrap_or(f64::INFINITY),
            Num::Frac(n, d) => n.to_f64().unwrap_or(f64::INFINITY) / d.to_f64().unwrap_or(1.0),
            Num::Float(x) => *x,
        }
    }

    fn is_zero(&self) -> bool {
        match self {
            Num::Int(n) => n.is_zero(),
            Num::Frac(..) => false,
            Num::Float(x) => *x == 0.0,
        }
    }

    /// calc の書き方にします. 小数は, 整数の値でも `.` を付け, 大きい値と小さい値は指数で書きます.
    fn format(&self) -> String {
        let x = match self {
            Num::Int(n) => return n.to_string(),
            Num::Frac(n, d) => return format!("{n}:{d}"),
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
        (op @ ('+' | '-' | '*' | '/'), a @ Num::Frac(..), b)
        | (op @ ('+' | '-' | '*' | '/'), a, b @ Num::Frac(..))
            if a.ratio().is_some() && b.ratio().is_some() =>
        {
            let ((an, ad), (bn, bd)) =
                (a.ratio().unwrap_or_default(), b.ratio().unwrap_or_default());
            match op {
                '+' => fraction(an * &bd + bn * &ad, ad * bd),
                '-' => fraction(an * &bd - bn * &ad, ad * bd),
                '*' => fraction(an * bn, ad * bd),
                _ => fraction(an * bd, ad * bn),
            }
        }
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
    if let (Num::Frac(n, d), Num::Int(e)) = (&a, &b) {
        let size = e.abs();
        let n = power(Num::Int(n.clone()), Num::Int(size.clone()))?;
        let d = power(Num::Int(d.clone()), Num::Int(size))?;
        let (n, d) = if e.is_negative() { (d, n) } else { (n, d) };
        let part = |x: Num| x.ratio().map(|r| r.0).unwrap_or_default();
        return fraction(part(n), part(d));
    }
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
        _ => None,
    };
    match n {
        Some(n) => int((1..=n).map(BigInt::from).product()),
        None => fail("Factorial needs an integer from 0 to 5000"),
    }
}

/// 小数を, 12 桁まで合う分数にします (連分数). 整数と分数は, そのまま.
fn approximate(a: Num) -> Result<Num, Error> {
    let Num::Float(x) = a else {
        return Ok(a);
    };
    let (mut previous, mut current) = ((0.0_f64, 1.0_f64), (1.0_f64, 0.0_f64));
    let mut rest = x.abs();
    for _ in 0..40 {
        let term = rest.floor();
        let next = (term * current.0 + previous.0, term * current.1 + previous.1);
        previous = current;
        current = next;
        if (current.0 / current.1 - x.abs()).abs() <= x.abs() * 1e-11 {
            break;
        }
        rest = 1.0 / (rest - term);
    }
    let part = |v: f64| BigInt::from_f64(v).unwrap_or_default();
    fraction(part(current.0.copysign(x)), part(current.1))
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
            Num::Frac(n, d) => Ok(Num::Frac(n.abs(), d)),
            Num::Float(x) => float(x.abs()),
        },
        "floor" | "ceil" | "round" | "trunc" => match a {
            Num::Int(n) => int(n),
            Num::Frac(..) => unary(name, float(x)?),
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
        "pfloat" => float(x),
        "pfrac" => approximate(a),
        _ => Err(format!("Unknown function: {name}").into()),
    }
}

/// 式の木. `add`, `multiply`, `divide`, `raise` で作り, 同類の項をまとめた形にする.
#[derive(Clone)]
enum Expr {
    Num(Num),
    Var(String),
    Call(String, Vec<Expr>),
    /// 2 つ以上の項の和.
    Add(Vec<Expr>),
    /// 2 つ以上の因子の積. 数は, 先頭に 1 つだけ.
    Mul(Vec<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Vector(Vec<Expr>),
    Eq(Box<Expr>, Box<Expr>),
}

impl Expr {
    fn integer(n: i64) -> Expr {
        Expr::Num(Num::integer(n))
    }

    fn number(&self) -> Option<&Num> {
        match self {
            Expr::Num(n) => Some(n),
            _ => None,
        }
    }

    fn is_zero(&self) -> bool {
        self.number().is_some_and(Num::is_zero)
    }

    fn is_one(&self) -> bool {
        self.number().is_some_and(Num::is_one)
    }

    /// 同じ式かを調べるための書き方 (積の因子と和の項は, 順を問わない).
    fn key(&self) -> String {
        let sorted = |items: &[Expr]| {
            let mut keys: Vec<String> = items.iter().map(Expr::key).collect();
            keys.sort();
            keys.join(",")
        };
        match self {
            Expr::Add(terms) => format!("+({})", sorted(terms)),
            Expr::Mul(factors) => format!("*({})", sorted(factors)),
            _ => self.format(),
        }
    }

    /// 係数と, 残りの因子に分けます.
    fn term(self) -> (Num, Vec<Expr>) {
        match self {
            Expr::Num(n) => (n, Vec::new()),
            Expr::Mul(mut factors) => match factors.first().and_then(Expr::number).cloned() {
                Some(n) => {
                    factors.remove(0);
                    (n, factors)
                }
                None => (Num::integer(1), factors),
            },
            other => (Num::integer(1), vec![other]),
        }
    }

    /// 底と指数に分けます.
    fn base_and_exponent(self) -> (Expr, Expr) {
        match self {
            Expr::Pow(base, exponent) => (*base, *exponent),
            other => (other, Expr::integer(1)),
        }
    }
}

/// 係数と因子から, 積を作ります.
fn product_of(coefficient: Num, mut factors: Vec<Expr>) -> Expr {
    if coefficient.is_zero() || factors.is_empty() {
        return Expr::Num(coefficient);
    }
    if !coefficient.is_one() {
        factors.insert(0, Expr::Num(coefficient));
    }
    match factors.len() {
        1 => factors.remove(0),
        _ => Expr::Mul(factors),
    }
}

/// ベクトルの要素ごと (数は, 全ての要素に) に `f` を当てます. どちらもベクトルで無ければ `None`.
fn elementwise(
    a: &Expr,
    b: &Expr,
    f: impl Fn(Expr, Expr) -> Result<Expr, Error>,
) -> Option<Result<Expr, Error>> {
    let items = match (a, b) {
        (Expr::Vector(x), Expr::Vector(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .map(|(x, y)| f(x.clone(), y.clone()))
            .collect(),
        (Expr::Vector(_), Expr::Vector(_)) => return Some(fail("Dimension error")),
        (Expr::Vector(x), y) => x.iter().map(|x| f(x.clone(), y.clone())).collect(),
        (x, Expr::Vector(y)) => y.iter().map(|y| f(x.clone(), y.clone())).collect(),
        _ => return None,
    };
    Some(Result::map(items, Expr::Vector))
}

fn add(a: Expr, b: Expr) -> Result<Expr, Error> {
    if let Some(result) = elementwise(&a, &b, add) {
        return result;
    }
    // (係数, 因子, 因子の書き方)
    let mut terms: Vec<(Num, Vec<Expr>, String)> = Vec::new();
    let mut constant: Option<Num> = None;
    let parts = |e: Expr| match e {
        Expr::Add(terms) => terms,
        other => vec![other],
    };
    for part in parts(a).into_iter().chain(parts(b)) {
        let (coefficient, factors) = part.term();
        if factors.is_empty() {
            constant = Some(match constant {
                Some(sum) => arithmetic('+', sum, coefficient)?,
                None => coefficient,
            });
            continue;
        }
        let key = product_of(Num::integer(1), factors.clone()).key();
        match terms.iter_mut().find(|t| t.2 == key) {
            Some(term) => term.0 = arithmetic('+', term.0.clone(), coefficient)?,
            None => terms.push((coefficient, factors, key)),
        }
    }
    let mut out: Vec<Expr> = terms
        .into_iter()
        .filter(|t| !t.0.is_zero())
        .map(|(c, factors, _)| product_of(c, factors))
        .collect();
    let zero = constant.clone().unwrap_or_else(|| Num::integer(0));
    if let Some(n) = constant.filter(|n| !n.is_zero()) {
        out.push(Expr::Num(n));
    }
    Ok(match out.len() {
        0 => Expr::Num(zero),
        1 => out.remove(0),
        _ => Expr::Add(out),
    })
}

fn negate(a: Expr) -> Result<Expr, Error> {
    multiply(Expr::integer(-1), a)
}

fn subtract(a: Expr, b: Expr) -> Result<Expr, Error> {
    match (a, b) {
        (Expr::Num(a), Expr::Num(b)) => arithmetic('-', a, b).map(Expr::Num),
        (a, b) => add(a, negate(b)?),
    }
}

fn multiply(a: Expr, b: Expr) -> Result<Expr, Error> {
    match (&a, &b) {
        (Expr::Vector(x), Expr::Vector(y)) => {
            if x.len() != y.len() {
                return fail("Dimension error");
            }
            return x.iter().zip(y).try_fold(Expr::integer(0), |sum, (x, y)| {
                add(sum, multiply(x.clone(), y.clone())?)
            });
        }
        (Expr::Div(n, d), _) => return divide(multiply((**n).clone(), b)?, (**d).clone()),
        (_, Expr::Div(n, d)) => return divide(multiply(a, (**n).clone())?, (**d).clone()),
        _ => {}
    }
    if let Some(result) = elementwise(&a, &b, multiply) {
        return result;
    }
    let mut coefficient: Option<Num> = None;
    // (底, 指数, 底の書き方)
    let mut factors: Vec<(Expr, Expr, String)> = Vec::new();
    let parts = |e: Expr| match e {
        Expr::Mul(factors) => factors,
        other => vec![other],
    };
    for part in parts(a).into_iter().chain(parts(b)) {
        if let Expr::Num(n) = part {
            coefficient = Some(match coefficient {
                Some(c) => arithmetic('*', c, n)?,
                None => n,
            });
            continue;
        }
        let (base, exponent) = part.base_and_exponent();
        let key = base.key();
        match factors.iter_mut().find(|f| f.2 == key) {
            Some(factor) => factor.1 = add(factor.1.clone(), exponent)?,
            None => factors.push((base, exponent, key)),
        }
    }
    let coefficient = coefficient.unwrap_or_else(|| Num::integer(1));
    let mut out = Vec::new();
    for (base, exponent, _) in factors {
        let factor = raise(base, exponent)?;
        if !factor.is_one() {
            out.push(factor);
        }
    }
    // 数と和の積は, 分配する (`2 (a + 1)` は `2 a + 2`)
    if let [Expr::Add(terms)] = out.as_slice() {
        if !coefficient.is_one() {
            return terms.iter().try_fold(Expr::integer(0), |sum, term| {
                add(sum, multiply(Expr::Num(coefficient.clone()), term.clone())?)
            });
        }
    }
    Ok(product_of(coefficient, out))
}

/// 式の因子を, 底と指数の組にします.
fn powers(e: &Expr) -> Vec<(Expr, Expr)> {
    match e {
        Expr::Mul(factors) => factors
            .iter()
            .map(|f| f.clone().base_and_exponent())
            .collect(),
        other => vec![other.clone().base_and_exponent()],
    }
}

fn divide(a: Expr, b: Expr) -> Result<Expr, Error> {
    if b.is_zero() {
        return fail("Division by zero");
    }
    if let Some(result) = elementwise(&a, &b, divide) {
        return result;
    }
    match (a, b) {
        (Expr::Num(a), Expr::Num(b)) => arithmetic('/', a, b).map(Expr::Num),
        (a, b) if b.is_one() => Ok(a),
        (a, _) if a.is_zero() => Ok(a),
        (Expr::Div(n, d), b) => divide(*n, multiply(*d, b)?),
        (a, Expr::Div(n, d)) => divide(multiply(a, *d)?, *n),
        (a, b) if a.key() == b.key() => Ok(Expr::integer(1)),
        (a, b) => {
            // 同じ底は, 指数を引いて約す
            let mut top = powers(&a);
            let mut bottom = Vec::new();
            let mut cancelled = false;
            for (base, exponent) in powers(&b) {
                let key = base.key();
                let found = top
                    .iter_mut()
                    .find(|(t, _)| t.number().is_none() && t.key() == key);
                match (found, exponent.number()) {
                    (Some(found), Some(_)) => {
                        found.1 = subtract(found.1.clone(), exponent)?;
                        cancelled = true;
                    }
                    _ => bottom.push((base, exponent)),
                }
            }
            if !cancelled {
                return Ok(Expr::Div(Box::new(a), Box::new(b)));
            }
            let join = |list: Vec<(Expr, Expr)>| {
                list.into_iter()
                    .try_fold(Expr::integer(1), |product, (base, exponent)| {
                        multiply(product, raise(base, exponent)?)
                    })
            };
            let (top, bottom) = (join(top)?, join(bottom)?);
            if bottom.is_one() {
                Ok(top)
            } else {
                Ok(Expr::Div(Box::new(top), Box::new(bottom)))
            }
        }
    }
}

fn raise(base: Expr, exponent: Expr) -> Result<Expr, Error> {
    if let Some(result) = elementwise(&base, &exponent, raise) {
        return result;
    }
    let whole = matches!(exponent.number(), Some(Num::Int(_)));
    match (base, exponent) {
        (Expr::Num(a), Expr::Num(b)) => power(a, b).map(Expr::Num),
        (_, e) if e.is_zero() => Ok(Expr::integer(1)),
        (b, e) if e.is_one() => Ok(b),
        (Expr::Pow(b, inner), e) if whole => raise(*b, multiply(*inner, e)?),
        (Expr::Mul(factors), e) if whole => factors
            .into_iter()
            .try_fold(Expr::integer(1), |product, f| {
                multiply(product, raise(f, e.clone())?)
            }),
        (b, e) => Ok(Expr::Pow(Box::new(b), Box::new(e))),
    }
}

/// 積と整数の累乗を, 和に展開します.
fn expand(e: &Expr) -> Result<Expr, Error> {
    // 和と和の積を, 項ごとの積の和にする
    let distribute = |a: Expr, b: Expr| {
        let parts = |e: Expr| match e {
            Expr::Add(terms) => terms,
            other => vec![other],
        };
        let (a, b) = (parts(a), parts(b));
        if a.len().saturating_mul(b.len()) > 1000 {
            return fail("Expression too large");
        }
        let mut sum = Expr::integer(0);
        for x in &a {
            for y in &b {
                sum = add(sum, multiply(x.clone(), y.clone())?)?;
            }
        }
        Ok(sum)
    };
    match e {
        Expr::Add(terms) => terms
            .iter()
            .try_fold(Expr::integer(0), |sum, t| add(sum, expand(t)?)),
        Expr::Mul(factors) => factors.iter().try_fold(Expr::integer(1), |product, f| {
            distribute(product, expand(f)?)
        }),
        Expr::Pow(base, exponent) => {
            let base = expand(base)?;
            match exponent.number() {
                Some(Num::Int(n)) if matches!(base, Expr::Add(_)) && !n.is_negative() => {
                    let n = n.to_u32().filter(|n| *n <= 30);
                    let Some(n) = n else {
                        return fail("Expression too large");
                    };
                    (0..n).try_fold(Expr::integer(1), |product, _| {
                        distribute(product, base.clone())
                    })
                }
                _ => raise(base, (**exponent).clone()),
            }
        }
        other => Ok(other.clone()),
    }
}

/// `var` で微分します. 角度は度なので, 三角関数の微分には `pi / 180` が掛かります.
fn derivative(e: &Expr, var: &str) -> Result<Expr, Error> {
    let d = |e: &Expr| derivative(e, var);
    let call = |name: &str, args: &[Expr]| Expr::Call(name.to_string(), args.to_vec());
    let degrees = || divide(Expr::Var("pi".to_string()), Expr::integer(180));
    match e {
        Expr::Num(_) => Ok(Expr::integer(0)),
        Expr::Var(name) => Ok(Expr::integer(i64::from(name == var))),
        Expr::Add(terms) => terms
            .iter()
            .try_fold(Expr::integer(0), |sum, t| add(sum, d(t)?)),
        Expr::Mul(factors) => (0..factors.len()).try_fold(Expr::integer(0), |sum, i| {
            let term = factors
                .iter()
                .enumerate()
                .try_fold(Expr::integer(1), |product, (j, f)| {
                    multiply(product, if i == j { d(f)? } else { f.clone() })
                })?;
            add(sum, term)
        }),
        Expr::Div(n, m) => {
            let top = subtract(
                multiply(d(n)?, (**m).clone())?,
                multiply((**n).clone(), d(m)?)?,
            )?;
            divide(top, raise((**m).clone(), Expr::integer(2))?)
        }
        Expr::Pow(base, exponent) if exponent.number().is_some() => {
            let lower = subtract((**exponent).clone(), Expr::integer(1))?;
            let outer = multiply((**exponent).clone(), raise((**base).clone(), lower)?)?;
            multiply(outer, d(base)?)
        }
        Expr::Call(name, args) if args.len() == 1 => {
            let u = &args[0];
            let inner = d(u)?;
            let outer = match name.as_str() {
                "exp" => call("exp", args),
                "ln" => divide(Expr::integer(1), u.clone())?,
                "sqrt" => divide(
                    Expr::integer(1),
                    multiply(Expr::integer(2), call("sqrt", args))?,
                )?,
                "sin" => multiply(degrees()?, call("cos", args))?,
                "cos" => negate(multiply(degrees()?, call("sin", args))?)?,
                _ => return fail("Cannot differentiate"),
            };
            multiply(outer, inner)
        }
        _ => fail("Cannot differentiate"),
    }
}

/// 単位の次元: 長さ, 質量 (g), 時間, 電流, 温度, 情報 (B) の指数.
type Dimension = [i32; 6];

/// 単位の表. (名前, 次元, 基本の単位で表した大きさ, メートル法の接頭辞を付けられるか)
const UNITS: &[(&str, Dimension, f64, bool)] = &[
    ("m", [1, 0, 0, 0, 0, 0], 1.0, true),
    ("g", [0, 1, 0, 0, 0, 0], 1.0, true),
    ("s", [0, 0, 1, 0, 0, 0], 1.0, true),
    ("A", [0, 0, 0, 1, 0, 0], 1.0, true),
    ("K", [0, 0, 0, 0, 1, 0], 1.0, true),
    ("B", [0, 0, 0, 0, 0, 1], 1.0, true),
    ("b", [0, 0, 0, 0, 0, 1], 0.125, true),
    ("Hz", [0, 0, -1, 0, 0, 0], 1.0, true),
    ("N", [1, 1, -2, 0, 0, 0], 1000.0, true),
    ("J", [2, 1, -2, 0, 0, 0], 1000.0, true),
    ("W", [2, 1, -3, 0, 0, 0], 1000.0, true),
    ("Pa", [-1, 1, -2, 0, 0, 0], 1000.0, true),
    ("C", [0, 0, 1, 1, 0, 0], 1.0, true),
    ("V", [2, 1, -3, -1, 0, 0], 1000.0, true),
    ("L", [3, 0, 0, 0, 0, 0], 0.001, true),
    ("cal", [2, 1, -2, 0, 0, 0], 4186.8, true),
    ("eV", [2, 1, -2, 0, 0, 0], 1.602176634e-16, true),
    ("t", [0, 1, 0, 0, 0, 0], 1e6, false),
    ("min", [0, 0, 1, 0, 0, 0], 60.0, false),
    ("hr", [0, 0, 1, 0, 0, 0], 3600.0, false),
    ("h", [0, 0, 1, 0, 0, 0], 3600.0, false),
    ("day", [0, 0, 1, 0, 0, 0], 86400.0, false),
    ("wk", [0, 0, 1, 0, 0, 0], 604800.0, false),
    ("yr", [0, 0, 1, 0, 0, 0], 31557600.0, false),
    ("in", [1, 0, 0, 0, 0, 0], 0.0254, false),
    ("ft", [1, 0, 0, 0, 0, 0], 0.3048, false),
    ("yd", [1, 0, 0, 0, 0, 0], 0.9144, false),
    ("mi", [1, 0, 0, 0, 0, 0], 1609.344, false),
    ("au", [1, 0, 0, 0, 0, 0], 149597870700.0, false),
    ("lb", [0, 1, 0, 0, 0, 0], 453.59237, false),
    ("oz", [0, 1, 0, 0, 0, 0], 28.349523125, false),
    ("ton", [0, 1, 0, 0, 0, 0], 907184.74, false),
    ("gal", [3, 0, 0, 0, 0, 0], 0.003785411784, false),
    ("qt", [3, 0, 0, 0, 0, 0], 0.000946352946, false),
    ("cup", [3, 0, 0, 0, 0, 0], 0.0002365882365, false),
    ("mph", [1, 0, -1, 0, 0, 0], 0.44704, false),
    ("kph", [1, 0, -1, 0, 0, 0], 0.277777777778, false),
];

const PREFIXES: &[(&str, f64)] = &[
    ("T", 1e12),
    ("G", 1e9),
    ("M", 1e6),
    ("k", 1e3),
    ("h", 1e2),
    ("d", 1e-1),
    ("c", 1e-2),
    ("m", 1e-3),
    ("u", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
];

/// 単位の名前の, 次元と大きさ.
fn unit(name: &str) -> Option<(Dimension, f64)> {
    let find = |name: &str| UNITS.iter().find(|u| u.0 == name);
    if let Some(u) = find(name) {
        return Some((u.1, u.2));
    }
    PREFIXES.iter().find_map(|(prefix, scale)| {
        let u = find(name.strip_prefix(prefix)?)?;
        u.3.then_some((u.1, u.2 * scale))
    })
}

/// 単位の付いた量: 数と, 単位ごとの指数.
struct Quantity {
    value: Num,
    units: Vec<(String, i32)>,
}

impl Quantity {
    /// 式を量として読みます.
    fn read(e: &Expr) -> Result<Quantity, Error> {
        let mut quantity = Quantity {
            value: Num::integer(1),
            units: Vec::new(),
        };
        quantity.times(e, 1)?;
        Ok(quantity)
    }

    fn times(&mut self, e: &Expr, exponent: i32) -> Result<(), Error> {
        match e {
            Expr::Num(n) => {
                let factor = power(n.clone(), Num::integer(i64::from(exponent)))?;
                self.value = arithmetic('*', self.value.clone(), factor)?;
            }
            Expr::Var(name) if unit(name).is_some() => {
                let found = self.units.iter().position(|u| u.0 == *name);
                let at = found.unwrap_or_else(|| {
                    self.units.push((name.clone(), 0));
                    self.units.len() - 1
                });
                self.units[at].1 += exponent;
            }
            Expr::Mul(factors) => {
                for f in factors {
                    self.times(f, exponent)?;
                }
            }
            Expr::Div(n, d) => {
                self.times(n, exponent)?;
                self.times(d, -exponent)?;
            }
            Expr::Pow(base, e) => {
                let Some(n) = e.number().and_then(|n| match n {
                    Num::Int(n) => n.to_i32().filter(|n| n.abs() <= 100),
                    _ => None,
                }) else {
                    return fail("Not a unit expression");
                };
                self.times(base, exponent * n)?;
            }
            _ => return fail("Not a unit expression"),
        }
        Ok(())
    }

    fn dimension(&self) -> Dimension {
        let mut total = [0; 6];
        for (name, exponent) in &self.units {
            let (dimension, _) = unit(name).unwrap_or_default();
            for (t, d) in total.iter_mut().zip(dimension) {
                *t += d * exponent;
            }
        }
        total
    }

    /// 基本の単位で表した大きさ.
    fn size(&self) -> f64 {
        self.units
            .iter()
            .map(|(name, e)| unit(name).unwrap_or_default().1.powi(*e))
            .product()
    }

    /// 式に戻します.
    fn write(&self) -> Result<Expr, Error> {
        let side = |sign: i32| {
            self.units.iter().filter(|u| u.1 * sign > 0).try_fold(
                Expr::integer(1),
                |product, (name, e)| {
                    let exponent = Expr::integer(i64::from(e * sign));
                    multiply(product, raise(Expr::Var(name.clone()), exponent)?)
                },
            )
        };
        divide(
            multiply(Expr::Num(self.value.clone()), side(1)?)?,
            side(-1)?,
        )
    }

    /// `target` の単位に直した値. 比が 1 なら, 数を変えない.
    fn convert(&self, target: &Quantity) -> Result<Num, Error> {
        if self.dimension() != target.dimension() {
            return fail("Inconsistent units");
        }
        let ratio = self.size() / target.size();
        if ratio == 1.0 {
            return Ok(self.value.clone());
        }
        float(self.value.to_float() * ratio)
    }
}

/// 単位の式をまとめます. 和の項は最初の項の単位にそろえ, 積の中の同じ次元の単位は 1 つにする.
fn simplify_units(e: &Expr) -> Result<Expr, Error> {
    let terms = match e {
        Expr::Add(terms) => terms.clone(),
        other => vec![other.clone()],
    };
    let mut total: Option<Quantity> = None;
    for term in &terms {
        let mut quantity = Quantity::read(term)?;
        // 同じ次元の単位は, 先に出たものにそろえる
        let mut i = 1;
        while i < quantity.units.len() {
            let (name, exponent) = quantity.units[i].clone();
            let (dimension, size) = unit(&name).unwrap_or_default();
            let earlier = quantity.units[..i]
                .iter()
                .position(|u| unit(&u.0).is_some_and(|u| u.0 == dimension));
            match earlier {
                Some(j) => {
                    let first = unit(&quantity.units[j].0).unwrap_or_default().1;
                    let factor = (size / first).powi(exponent);
                    if factor != 1.0 {
                        // 途中で丸めると, 誤差が残る
                        quantity.value = float(quantity.value.to_float() * factor)?;
                    }
                    quantity.units[j].1 += exponent;
                    quantity.units.remove(i);
                }
                None => i += 1,
            }
        }
        total = Some(match total {
            None => quantity,
            Some(mut sum) => {
                let value = quantity.convert(&sum)?;
                sum.value = arithmetic('+', sum.value, value)?;
                sum
            }
        });
    }
    total.map_or_else(|| Ok(e.clone()), |quantity| quantity.write())
}

/// `value` を `target` の単位に直します.
fn convert_units(value: &Expr, target: &Expr) -> Result<Expr, Error> {
    let value = Quantity::read(value)?;
    let mut target = Quantity::read(target)?;
    target.value = value.convert(&target)?;
    target.write()
}

/// 温度を直します (`degC`, `degF`, `K`). 0 度の位置の違いも数える.
fn convert_temperature(value: &Expr, target: &Expr) -> Result<Expr, Error> {
    // K での値 = (値 + offset) * scale
    let scale = |name: &str| match name {
        "degC" => Some((273.15, 1.0)),
        "degF" => Some((459.67, 5.0 / 9.0)),
        "K" => Some((0.0, 1.0)),
        _ => None,
    };
    let Expr::Var(to) = target else {
        return fail("Not a temperature unit");
    };
    let parts = value.clone().term();
    let (number, from) = match parts.1.as_slice() {
        [Expr::Var(from)] => (parts.0, from.clone()),
        _ => return fail("Not a temperature"),
    };
    let (Some(from), Some(into)) = (scale(&from), scale(to)) else {
        return fail("Not a temperature unit");
    };
    let kelvin = (number.to_float() + from.0) * from.1;
    let result = kelvin / into.1 - into.0;
    // 整数の温度が整数になる直し方は, 誤差を出さない. 0 度も, 単位を残す
    let result = if (result - result.round()).abs() < 1e-9 {
        whole(result.round())?
    } else {
        float(result)?
    };
    Ok(Expr::Mul(vec![Expr::Num(result), target.clone()]))
}

/// ベクトルの要素を集める関数.
fn reduce(name: &str, items: &[Expr]) -> Result<Expr, Error> {
    let sum = || items.iter().cloned().try_fold(Expr::integer(0), add);
    match name {
        "vsum" => sum(),
        "vlen" => Ok(Expr::integer(items.len() as i64)),
        "vmean" if !items.is_empty() => divide(sum()?, Expr::integer(items.len() as i64)),
        _ => {
            let numbers: Option<Vec<&Num>> = items.iter().map(Expr::number).collect();
            let largest = name == "vmax";
            let found = numbers.and_then(|numbers| {
                numbers.into_iter().reduce(|a, b| {
                    if (b.to_float() > a.to_float()) == largest {
                        b
                    } else {
                        a
                    }
                })
            });
            match found {
                Some(n) => Ok(Expr::Num(n.clone())),
                None => fail("Vector of numbers expected"),
            }
        }
    }
}

/// 名前の分かる関数か (引数に変数があるときは, 呼び出しのまま残す).
fn is_function(name: &str) -> bool {
    matches!(
        name,
        "sin"
            | "cos"
            | "tan"
            | "arcsin"
            | "arccos"
            | "arctan"
            | "sqrt"
            | "exp"
            | "ln"
            | "log"
            | "log10"
            | "abs"
            | "floor"
            | "ceil"
            | "round"
            | "trunc"
            | "min"
            | "max"
            | "idiv"
            | "mod"
            | "pfloat"
            | "pfrac"
    )
}

/// 関数の呼び出しの値.
fn apply(name: &str, args: Vec<Expr>) -> Result<Expr, Error> {
    match (name, args.as_slice()) {
        ("deriv", [e, Expr::Var(var)]) => return derivative(e, var),
        ("expand", [e]) => return expand(e),
        ("simplify", [e]) => return Ok(e.clone()),
        ("usimplify", [e]) => return simplify_units(e),
        ("uconvert", [value, target]) => return convert_units(value, target),
        ("tconvert", [value, target]) => return convert_temperature(value, target),
        ("vsum" | "vlen" | "vmean" | "vmax" | "vmin", [Expr::Vector(items)]) => {
            return reduce(name, items)
        }
        ("vconcat", [a, b]) => {
            let items = |e: &Expr| match e {
                Expr::Vector(items) => items.clone(),
                other => vec![other.clone()],
            };
            let mut all = items(a);
            all.extend(items(b));
            return Ok(Expr::Vector(all));
        }
        (_, [Expr::Vector(items)]) => {
            return items
                .iter()
                .map(|item| apply(name, vec![item.clone()]))
                .collect::<Result<_, _>>()
                .map(Expr::Vector)
        }
        _ => {}
    }
    let numbers: Option<Vec<Num>> = args.iter().map(|a| a.number().cloned()).collect();
    match numbers {
        Some(numbers) => call(name, numbers).map(Expr::Num),
        None if is_function(name) => Ok(Expr::Call(name.to_string(), args)),
        None => Err(format!("Unknown function: {name}").into()),
    }
}

impl Expr {
    /// calc の書き方にします.
    fn format(&self) -> String {
        let list = |items: &[Expr]| {
            let texts: Vec<String> = items.iter().map(Expr::format).collect();
            texts.join(", ")
        };
        // 弱く結び付く式は, 括弧で囲む
        let wrap = |e: &Expr, needed: bool| match needed {
            true => format!("({})", e.format()),
            false => e.format(),
        };
        let loose = |e: &Expr| matches!(e, Expr::Add(_) | Expr::Eq(..));
        match self {
            Expr::Num(n) => n.format(),
            Expr::Var(name) => name.clone(),
            Expr::Call(name, args) => format!("{name}({})", list(args)),
            Expr::Vector(items) => format!("[{}]", list(items)),
            Expr::Eq(a, b) => format!("{} = {}", a.format(), b.format()),
            Expr::Add(terms) => {
                let mut out = String::new();
                for (i, term) in terms.iter().enumerate() {
                    let text = term.format();
                    match text.strip_prefix('-') {
                        _ if i == 0 => out.push_str(&text),
                        Some(rest) => {
                            out.push_str(" - ");
                            out.push_str(rest);
                        }
                        None => {
                            out.push_str(" + ");
                            out.push_str(&text);
                        }
                    }
                }
                out
            }
            Expr::Mul(factors) => {
                let minus = factors[0]
                    .number()
                    .is_some_and(|n| n.is_negative() && n.negated().is_one());
                let texts: Vec<String> = factors
                    .iter()
                    .skip(usize::from(minus))
                    .map(|f| wrap(f, loose(f) || matches!(f, Expr::Div(..))))
                    .collect();
                format!("{}{}", if minus { "-" } else { "" }, texts.join(" "))
            }
            Expr::Div(n, d) => format!(
                "{} / {}",
                wrap(n, loose(n)),
                wrap(d, loose(d) || matches!(**d, Expr::Div(..) | Expr::Mul(_)))
            ),
            Expr::Pow(base, exponent) => {
                let compound = |e: &Expr| {
                    loose(e) || matches!(e, Expr::Mul(_) | Expr::Div(..) | Expr::Pow(..))
                };
                let negative = base.number().is_some_and(Num::is_negative);
                format!(
                    "{}^{}",
                    wrap(base, compound(base) || negative),
                    wrap(exponent, compound(exponent))
                )
            }
        }
    }
}

/// 式を読みながら計算します.
struct Parser<'a> {
    rest: &'a str,
    depth: usize,
    /// 整数の割り算を, 分数にするか (`m f`).
    fractions: bool,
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

    fn equation(&mut self) -> Result<Expr, Error> {
        let value = self.sum()?;
        if self.eat('=') {
            return Ok(Expr::Eq(Box::new(value), Box::new(self.sum()?)));
        }
        Ok(value)
    }

    fn sum(&mut self) -> Result<Expr, Error> {
        let mut value = self.quotient()?;
        loop {
            let op = match self.peek() {
                Some(op @ ('+' | '-')) if self.eat(op) => op,
                _ => return Ok(value),
            };
            let right = self.quotient()?;
            value = match op {
                '+' => add(value, right)?,
                _ => subtract(value, right)?,
            };
        }
    }

    fn quotient(&mut self) -> Result<Expr, Error> {
        let mut value = self.product()?;
        loop {
            let op = match self.peek() {
                Some(op @ ('/' | '%' | '\\')) if self.eat(op) => op,
                _ => return Ok(value),
            };
            let right = self.product()?;
            value = match (op, value, right) {
                ('/', Expr::Num(a), Expr::Num(b)) if self.fractions => {
                    match (a.ratio(), b.ratio()) {
                        (Some(x), Some(y)) => Expr::Num(fraction(x.0 * y.1, x.1 * y.0)?),
                        _ => Expr::Num(arithmetic('/', a, b)?),
                    }
                }
                ('/', a, b) => divide(a, b)?,
                (op, Expr::Num(a), Expr::Num(b)) => Expr::Num(arithmetic(op, a, b)?),
                (op, a, b) => {
                    let name = if op == '%' { "mod" } else { "idiv" };
                    Expr::Call(name.to_string(), vec![a, b])
                }
            };
        }
    }

    fn product(&mut self) -> Result<Expr, Error> {
        let mut value = self.signed()?;
        loop {
            // `2 a` や `3 (x + 1)` のように, `*` は省ける
            let implicit =
                matches!(self.peek(), Some(c) if c.is_ascii_alphabetic() || c == '(' || c == '[');
            if !self.eat('*') && !implicit {
                return Ok(value);
            }
            value = multiply(value, self.signed()?)?;
        }
    }

    /// 符号の付いた数. 累乗は右から結び付きます.
    fn signed(&mut self) -> Result<Expr, Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return fail("Expression nested too deeply");
        }
        let value = if self.eat('-') {
            negate(self.signed()?)?
        } else if self.eat('+') {
            self.signed()?
        } else {
            let mut value = self.atom()?;
            while self.eat('!') {
                value = match value {
                    Expr::Num(n) => Expr::Num(factorial(n)?),
                    other => Expr::Call("fact".to_string(), vec![other]),
                };
            }
            if self.eat('^') {
                value = raise(value, self.signed()?)?;
            }
            value
        };
        self.depth -= 1;
        Ok(value)
    }

    /// `close` まで, `,` で区切った式を読みます.
    fn list(&mut self, close: char) -> Result<Vec<Expr>, Error> {
        let mut items = Vec::new();
        if !self.eat(close) {
            items.push(self.equation()?);
            while self.eat(',') {
                items.push(self.equation()?);
            }
            if !self.eat(close) {
                return Err(format!("Expected `{close}'").into());
            }
        }
        Ok(items)
    }

    fn atom(&mut self) -> Result<Expr, Error> {
        if self.eat('(') {
            let value = self.equation()?;
            return match self.eat(')') {
                true => Ok(value),
                false => fail("Expected `)'"),
            };
        }
        if self.eat('[') {
            return self.list(']').map(Expr::Vector);
        }
        match self.peek() {
            Some(c) if c.is_ascii_digit() || c == '.' => self.number().map(Expr::Num),
            Some(c) if c.is_ascii_alphabetic() => {
                let name = self.take_while(|c| c.is_ascii_alphanumeric()).to_string();
                if self.eat('(') {
                    let args = self.list(')')?;
                    return apply(&name, args);
                }
                match name.as_str() {
                    "pi" => float(std::f64::consts::PI).map(Expr::Num),
                    "e" => float(std::f64::consts::E).map(Expr::Num),
                    _ => Ok(Expr::Var(name)),
                }
            }
            _ => fail("Expected a number"),
        }
    }

    fn number(&mut self) -> Result<Num, Error> {
        let start = self.rest;
        let whole = self.take_while(|c| c.is_ascii_digit()).len();
        // `分子:分母`
        if let Some(rest) = self.rest.strip_prefix(':') {
            self.rest = rest;
            let denominator = self.take_while(|c| c.is_ascii_digit()).to_string();
            let parse = |text: &str| BigInt::parse_bytes(text.as_bytes(), 10);
            return match (parse(&start[..whole]), parse(&denominator)) {
                (Some(n), Some(d)) => fraction(n, d),
                _ => fail("Bad number"),
            };
        }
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
fn evaluate(text: &str, fractions: bool) -> Result<String, Error> {
    let mut parser = Parser {
        rest: text,
        depth: 0,
        fractions,
    };
    let value = parser.equation()?;
    match parser.peek() {
        None => Ok(value.format()),
        Some(c) => Err(format!("Unexpected `{c}'").into()),
    }
}

fn calc_eval(_: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error> {
    let [text, fractions] = match args.len() {
        1 => {
            let [text] = fixed(name, args)?;
            [text, Value::Boolean(false)]
        }
        _ => fixed(name, args)?,
    };
    evaluate(string(name, &text)?, fractions.is_true()).map(Value::String)
}

/// この モジュールの手続きを登録します.
pub fn register(registry: &mut Registry) {
    register!(registry, "calc-eval" => calc_eval);
}
