//! `define-syntax` の `syntax-rules` (マクロの展開).
//!
//! パターンは, リスト, 記号, 定数, 省略 (`...`), 何でもよい `_`, リテラルを使える (ドット対は無い).
//! 衛生的なマクロは, 一部だけです: テンプレートの中で束縛する名前 (`let` や `lambda` の名前) は, 展開のたびに
//! 別の名前にします (使う側の名前を隠さないため). ほかの名前は, 使う側の環境で探します.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::value::Value;
use crate::error::Error;

/// 名前を付け替えるときの番号.
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// マクロ.
#[derive(Debug)]
pub struct Macro {
    /// そのまま比べる記号.
    literals: Vec<String>,
    /// パターンとテンプレートの組 (書いた順).
    rules: Vec<(Vec<Value>, Value)>,
    /// docstring.
    doc: Option<String>,
}

/// パターンの変数に当てはまったもの.
#[derive(Debug, Clone)]
enum Match {
    /// 1 つの式.
    One(Value),
    /// `...` の繰り返し.
    Many(Vec<Match>),
}

/// パターンの変数と, 当てはまったもの.
type Bindings = HashMap<String, Match>;

/// 記号が `name` かを調べます.
fn is_symbol(value: &Value, name: &str) -> bool {
    matches!(value, Value::Symbol(s) if s == name)
}

/// リストの要素 (リストでなければ `None`).
fn items(value: &Value) -> Option<&[Value]> {
    match value {
        Value::List(items) => Some(items),
        _ => None,
    }
}

impl Macro {
    /// `(syntax-rules (リテラル...) (パターン テンプレート)...)` を読みます.
    ///
    /// # Arguments
    ///
    /// * `spec` - `syntax-rules` の式.
    /// * `doc` - docstring.
    ///
    /// # Returns
    ///
    /// マクロ. 書き方が誤っている場合は [`Err`].
    pub fn new(spec: &Value, doc: Option<String>) -> Result<Self, Error> {
        let invalid = || Error::from("define-syntax expects syntax-rules".to_string());
        let Some([head, literals, rules @ ..]) = items(spec) else {
            return Err(invalid());
        };
        if !is_symbol(head, "syntax-rules") {
            return Err(invalid());
        }
        let literals = items(literals)
            .ok_or_else(invalid)?
            .iter()
            .map(|v| match v {
                Value::Symbol(s) => Ok(s.clone()),
                _ => Err(invalid()),
            })
            .collect::<Result<_, _>>()?;
        let rules = rules
            .iter()
            .map(|rule| match items(rule) {
                // パターンの始め (マクロの名前の所) は, 比べない
                Some([pattern, template]) => match pattern.syntax_items().as_deref() {
                    Some([_, rest @ ..]) => Ok((rest.to_vec(), template.clone())),
                    _ => Err(invalid()),
                },
                _ => Err(invalid()),
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            literals,
            rules,
            doc,
        })
    }

    /// docstring.
    pub fn doc(&self) -> Option<&str> {
        self.doc.as_deref()
    }

    /// マクロの呼び出しを展開します (始めに当てはまった規則を使う).
    ///
    /// # Arguments
    ///
    /// * `name` - マクロの名前.
    /// * `args` - 名前の後の式.
    ///
    /// # Returns
    ///
    /// 展開した式. 当てはまる規則が無い場合は [`Err`].
    pub fn expand(&self, name: &str, args: &[Value]) -> Result<Value, Error> {
        for (pattern, template) in &self.rules {
            let mut bindings = Bindings::new();
            if self.match_list(pattern, args, &mut bindings) {
                let number = COUNTER.fetch_add(1, Ordering::Relaxed);
                let mut renames = HashMap::new();
                binders(template, &bindings, number, &mut renames);
                return instantiate(template, &bindings, &renames);
            }
        }
        Err(format!("No syntax-rules pattern matches the use of {name}").into())
    }

    /// パターンの並びと, 式の並びを比べます.
    fn match_list(&self, pattern: &[Value], forms: &[Value], bindings: &mut Bindings) -> bool {
        // 呼び出しがドット対の形なら, `.` の前の式と, 終わりの値に分ける
        let (items, end) = match forms {
            [items @ .., dot, end] if is_symbol(dot, ".") => (items, Some(end)),
            _ => (forms, None),
        };
        // `(a . rest)`: `rest` は, 残りの全ての式のリスト (ドット対の形なら, 終わりの値まで)
        if let [before @ .., dot, rest] = pattern {
            if is_symbol(dot, ".") {
                let count = if before.iter().any(|p| is_symbol(p, "...")) {
                    items.len()
                } else {
                    before.len()
                };
                if items.len() < count || !self.match_list(before, &items[..count], bindings) {
                    return false;
                }
                let empty = Value::List(Vec::new().into());
                let value = items[count..]
                    .iter()
                    .rfold(end.cloned().unwrap_or(empty), |tail, head| {
                        Value::cons(head.clone(), tail)
                    });
                return self.match_one(rest, &value, bindings);
            }
        }
        // ドットの無いパターンは, ドット対の形に当たらない
        if end.is_some() {
            return false;
        }
        let Some(dots) = pattern.iter().position(|p| is_symbol(p, "...")) else {
            return pattern.len() == forms.len()
                && pattern
                    .iter()
                    .zip(forms)
                    .all(|(p, f)| self.match_one(p, f, bindings));
        };
        if dots == 0 {
            return false;
        }
        let (before, repeated) = (&pattern[..dots - 1], &pattern[dots - 1]);
        let after = &pattern[dots + 1..];
        if forms.len() < before.len() + after.len() {
            return false;
        }
        let (head, rest) = forms.split_at(before.len());
        let (middle, tail) = rest.split_at(rest.len() - after.len());
        if !self.match_list(before, head, bindings) || !self.match_list(after, tail, bindings) {
            return false;
        }
        let mut matches = Vec::new();
        for form in middle {
            let mut one = Bindings::new();
            if !self.match_one(repeated, form, &mut one) {
                return false;
            }
            matches.push(one);
        }
        for variable in self.variables(repeated) {
            let values = matches
                .iter()
                .filter_map(|m| m.get(&variable).cloned())
                .collect();
            bindings.insert(variable, Match::Many(values));
        }
        true
    }

    /// パターンと式を比べます.
    fn match_one(&self, pattern: &Value, form: &Value, bindings: &mut Bindings) -> bool {
        match pattern {
            Value::Symbol(s) if self.literals.contains(s) => is_symbol(form, s),
            Value::Symbol(s) if s == "_" => true,
            Value::Symbol(s) => {
                bindings.insert(s.clone(), Match::One(form.clone()));
                true
            }
            Value::List(p) => items(form).is_some_and(|f| self.match_list(p, f, bindings)),
            Value::Pair(_) => pattern.syntax_items().is_some_and(|p| {
                form.syntax_items()
                    .is_some_and(|f| self.match_list(&p, &f, bindings))
            }),
            constant => constant == form,
        }
    }

    /// パターンの中の変数.
    fn variables(&self, pattern: &Value) -> Vec<String> {
        match pattern {
            Value::Symbol(s) if s != "..." && s != "_" && !self.literals.contains(s) => {
                vec![s.clone()]
            }
            Value::List(_) | Value::Pair(_) => pattern
                .syntax_items()
                .unwrap_or_default()
                .iter()
                .filter(|p| !is_symbol(p, "."))
                .flat_map(|p| self.variables(p))
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// テンプレートが束縛する名前を集めて, 付け替える名前を決めます.
fn binders(
    template: &Value,
    bindings: &Bindings,
    number: usize,
    renames: &mut HashMap<String, String>,
) {
    let Some(list) = items(template) else {
        return;
    };
    let mut bind = |value: &Value| {
        if let Value::Symbol(s) = value {
            if s != "..." && s != "." && !bindings.contains_key(s) {
                renames.insert(s.clone(), format!("{s}%{number}"));
            }
        }
    };
    if let [Value::Symbol(head), second, rest @ ..] = list {
        match head.as_str() {
            "quote" => return,
            "lambda" => match second {
                Value::List(_) | Value::Pair(_) => second
                    .syntax_items()
                    .unwrap_or_default()
                    .iter()
                    .for_each(&mut bind),
                rest_param => bind(rest_param),
            },
            "let" | "let*" | "letrec" | "do" => {
                // 名前付きの let は, 名前と, その後の束縛
                let pairs = match second {
                    Value::Symbol(_) => {
                        bind(second);
                        rest.first()
                    }
                    _ => Some(second),
                };
                for pair in pairs.and_then(items).unwrap_or_default() {
                    if let Some(name) = items(pair).and_then(<[Value]>::first) {
                        bind(name);
                    }
                }
            }
            _ => {}
        }
    }
    for item in list {
        binders(item, bindings, number, renames);
    }
}

/// テンプレートに, 当てはまったものを入れます.
fn instantiate(
    template: &Value,
    bindings: &Bindings,
    renames: &HashMap<String, String>,
) -> Result<Value, Error> {
    match template {
        Value::Symbol(s) => match bindings.get(s) {
            Some(Match::One(value)) => Ok(value.clone()),
            Some(Match::Many(_)) => {
                Err(format!("Missing ... after the pattern variable {s}").into())
            }
            None => Ok(Value::Symbol(renames.get(s).unwrap_or(s).clone())),
        },
        Value::List(list) => {
            // quote の中は, 名前を付け替えない
            let none = HashMap::new();
            let renames = match list.first() {
                Some(head) if is_symbol(head, "quote") => &none,
                _ => renames,
            };
            let mut result = Vec::new();
            let mut iter = list.iter().peekable();
            while let Some(item) = iter.next() {
                if iter.next_if(|next| is_symbol(next, "...")).is_some() {
                    repeat(item, bindings, renames, &mut result)?;
                } else {
                    result.push(instantiate(item, bindings, renames)?);
                }
            }
            Ok(Value::List(result.into()))
        }
        Value::Pair(_) => {
            // `.` の前は, リストとして作り (`...` も使える), 終わりの値を `cdr` にする
            let mut prefix = template.syntax_items().unwrap_or_default().into_owned();
            let tail = prefix.pop().unwrap_or(Value::Nil);
            prefix.pop();
            let mut result = instantiate(&tail, bindings, renames)?;
            let head = instantiate(&Value::List(prefix.into()), bindings, renames)?;
            for item in items(&head).unwrap_or_default().iter().rev() {
                result = Value::cons(item.clone(), result);
            }
            Ok(result)
        }
        constant => Ok(constant.clone()),
    }
}

/// `...` の付いたテンプレートを, 当てはまった数だけ繰り返します.
fn repeat(
    template: &Value,
    bindings: &Bindings,
    renames: &HashMap<String, String>,
    result: &mut Vec<Value>,
) -> Result<(), Error> {
    let mut used = Vec::new();
    repeated_variables(template, bindings, &mut used);
    let lengths: Vec<usize> = used.iter().map(|(_, values)| values.len()).collect();
    let Some(&count) = lengths.first() else {
        return Err("... must follow a pattern variable that repeats"
            .to_string()
            .into());
    };
    if lengths.iter().any(|&n| n != count) {
        return Err("The pattern variables repeat a different number of times"
            .to_string()
            .into());
    }
    for i in 0..count {
        let mut one = bindings.clone();
        for (name, values) in &used {
            one.insert(name.clone(), values[i].clone());
        }
        result.push(instantiate(template, &one, renames)?);
    }
    Ok(())
}

/// テンプレートの中の, 繰り返す変数.
fn repeated_variables<'a>(
    template: &Value,
    bindings: &'a Bindings,
    used: &mut Vec<(String, &'a [Match])>,
) {
    match template {
        Value::Symbol(s) => {
            if let Some(Match::Many(values)) = bindings.get(s) {
                used.push((s.clone(), values));
            }
        }
        Value::List(list) => {
            for item in list.iter() {
                repeated_variables(item, bindings, used);
            }
        }
        _ => {}
    }
}
