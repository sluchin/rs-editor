//! JavaScript と JSON のシンタックスハイライト. Emacs 30 の `js-mode` と `js-json-mode` (`js.el`) の font-lock と同じ所に, 同じ色を付けます.
//!
//! `js-mode` は, 構文表 (コメントと文字列), `js-syntax-propertize` (正規表現のリテラル), `js--font-lock-keywords-3` (`cpp-font-lock-keywords` と,
//! 正規表現と, 括弧を読む関数の並び) で色を付けます. `js-json-mode` は, 同じ規則を使い, 正規表現のリテラルと `#!` だけ読みません.
//! ここでも同じ形です. まず構文を読み (`syntax`), 次に規則を上から順に当てて, 文字ごとの種類を決めます (`paint.rs`. 先に付いた色を上書きしない決まりも, Emacs と同じ).
//!
//! 色が付く所 (Emacs の face): キーワード (keyword), `false` `null` `undefined` `this` など (constant), `boolean` `int` など (type),
//! `new` と `instanceof` の次の名前 (type), `.prototype` (constant), `function` の名前 (function-name), `const` `let` `var` の名前と,
//! `function` の引数 (variable-name), `#define` などの指示 (preprocessor), コメント (comment), `/** ... */` (doc), 文字列と正規表現のリテラル (string).
//!
//! 移していないもの (今は, 色が付かない): JSX, Dojo や ExtJS などの framework のクラスの宣言 (`js--class-styles`).

use std::sync::OnceLock;

use regex::{Captures, Match, Regex};

use super::paint::{Fill, Painter};
use super::{Span, TokenKind};

/// 言語の種類.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flavor {
    /// `js-mode`.
    Js,
    /// `js-json-mode`.
    Json,
}

/// 名前の始まり (`js--name-start-re`).
const NAME_START: &str = r"[\p{Alphabetic}_$]";

/// 名前 (`js--name-re`).
const NAME: &str = r"[\p{Alphabetic}_$][\p{Alphabetic}\p{N}_$]*";

/// 空白 (`\s-`. 改行は含まない).
const SPACE: &str = r"[ \t\x0c]";

/// キーワード (`js--keyword-re`).
const KEYWORDS: &[&str] = &[
    "abstract",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "final",
    "finally",
    "for",
    "function",
    "goto",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "native",
    "new",
    "of",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "synchronized",
    "throw",
    "throws",
    "transient",
    "try",
    "typeof",
    "var",
    "void",
    "let",
    "yield",
    "volatile",
    "while",
    "with",
];

/// 組み込みの型 (`js--basic-type-re`).
const BASIC_TYPES: &[&str] = &[
    "boolean", "byte", "char", "double", "float", "int", "long", "short", "void",
];

/// 定数 (`js--constant-re`).
const CONSTANTS: &[&str] = &[
    "false",
    "null",
    "undefined",
    "Infinity",
    "NaN",
    "true",
    "arguments",
    "this",
];

/// 前処理の指示 (`cpp-font-lock-keywords-source-directives`).
const DIRECTIVES: &str =
    "define|elif|else|endif|error|file|if|ifdef|ifndef|import|include|line|pragma|undef|warning";

/// 文字の構文上の種類.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// コード.
    Code,
    /// コメント.
    Comment,
    /// 文字列 (`'` `"` `` ` `` と, 正規表現のリテラル).
    Str,
}

/// 括弧の番号, 種類, 色の付け方.
type Group = (usize, TokenKind, Fill);

/// 記号の境目 (Emacs の `\_<` と `\_>`) を, 正規表現の外で確かめる正規表現.
///
/// 境目を後読みと先読みで書くと, fancy-regex は本文の全体を 1 文字ずつ試すので遅く, 大きな本文では
/// バックトラックの上限を超えて失敗します. そのため, 境目の無い正規表現で探し, 見つけた後で前と後ろの文字を
/// 確かめます. 外れたら, 1 文字先から探し直します. 同じ位置からの一致が 1 つに決まる正規表現にだけ使います
/// (外れた一致の代わりに, 同じ位置からの別の一致を試さないため).
struct Sym {
    /// 境目の無い正規表現 (空の文字列には当たらない).
    re: Regex,
    /// 一致の前が, 記号の文字でないこと (`\_<`).
    begin: bool,
    /// 一致の後ろが, 記号の文字でないこと (`\_>`).
    end: bool,
}

impl Sym {
    /// 正規表現 `pattern` と, 確かめる境目から作ります.
    fn new(pattern: &str, begin: bool, end: bool) -> Sym {
        Sym {
            re: re(pattern),
            begin,
            end,
        }
    }

    /// 本文 `text` の, バイトの位置 `from` から後ろで, 最初の一致.
    fn find_at<'t>(&self, text: &'t str, from: usize) -> Option<Match<'t>> {
        let mut from = from;
        loop {
            let m = self.re.find_at(text, from)?;
            let before = text[..m.start()].chars().next_back();
            let after = text[m.end()..].chars().next();
            let outside = |c: Option<char>| !c.is_some_and(is_name_char);
            if (!self.begin || outside(before)) && (!self.end || outside(after)) {
                return Some(m);
            }
            from = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
        }
    }

    /// 本文の全体の, 重ならない一致.
    fn find_iter<'t>(&'t self, text: &'t str) -> impl Iterator<Item = Match<'t>> + 't {
        let mut from = 0;
        std::iter::from_fn(move || {
            let m = self.find_at(text, from)?;
            from = m.end();
            Some(m)
        })
    }

    /// 本文の全体の, 重ならない一致の括弧.
    fn captures_iter<'t>(&'t self, text: &'t str) -> impl Iterator<Item = Captures<'t>> + 't {
        self.find_iter(text)
            .filter_map(move |m| self.re.captures_at(text, m.start()))
    }
}

/// `\_<(a|b|...)\_>`. 長い語から並べます (`in` が `instanceof` の頭に当たって外れ, `instanceof` を見逃さないように).
fn symbols(list: &[&str]) -> Sym {
    let mut words = list.to_vec();
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    Sym::new(&format!("({})", words.join("|")), true, true)
}

/// 正規表現を作ります.
fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("正規表現が正しい")
}

/// 使う正規表現.
struct Res {
    import: Sym,
    heading1: Regex,
    heading2: Sym,
    keyword: Sym,
    basic: Sym,
    constant: Sym,
    prototype: Sym,
    decl: Sym,
    new: Sym,
    instanceof: Sym,
    function: Sym,
    continued: Regex,
    objfield: Regex,
    after_params: Regex,
    cpp_error: Regex,
    cpp_include: Regex,
    cpp_define: Regex,
    cpp_macro_arg: Regex,
    cpp_if: Regex,
    cpp_defined: Regex,
    cpp_directive: Regex,
}

/// 正規表現の表.
fn res() -> &'static Res {
    static RES: OnceLock<Res> = OnceLock::new();
    RES.get_or_init(|| {
        let dotted = format!(r"{NAME}(?:\.{NAME})*");
        Res {
            import: symbols(&["import"]),
            heading1: re(&format!(r"(?m)^{SPACE}*function(?:{SPACE}|\*)+({NAME})")),
            heading2: Sym::new(
                &format!(r"(?m)^{SPACE}*({NAME}){SPACE}*:{SPACE}*function"),
                false,
                true,
            ),
            keyword: symbols(KEYWORDS),
            basic: symbols(BASIC_TYPES),
            constant: symbols(CONSTANTS),
            prototype: Sym::new(r"\.(prototype)", false, true),
            // `\_<\(const\|var\|let\)\_>` と `\_<型\_>` (使うのは, 一致の終わりだけ)
            decl: symbols(&[&["const", "var", "let"], BASIC_TYPES].concat()),
            // 次の空白と `(` が `\_>` を満たすので, 後ろの境目は確かめない
            new: Sym::new(&format!(r"new{SPACE}+({dotted})"), true, false),
            instanceof: Sym::new(&format!(r"instanceof{SPACE}+({dotted})"), true, false),
            function: Sym::new(
                &format!(r"function(?:{SPACE}+{NAME})?{SPACE}*\({SPACE}*{NAME_START}"),
                true,
                false,
            ),
            continued: re(&format!(r"(?m)^{SPACE}*{NAME}{SPACE}*[,)]")),
            objfield: re(&format!(r"^{NAME}:")),
            after_params: re(&format!(r"^{SPACE}*\)")),
            cpp_error: re(r"(?m)^#[ \t]*(?:error|warning)[ \t]+(.+)"),
            cpp_include: re(r#"(?m)^#[ \t]*(?:import|include)[ \t]*(<[^>"\n]*>?)"#),
            cpp_define: re(r"(?m)^#[ \t]*define[ \t]+([\p{Alphabetic}_][\p{Alphabetic}\p{N}_$]*)\("),
            cpp_macro_arg: re(r"([\p{Alphabetic}_][\p{Alphabetic}\p{N}_]*),?"),
            cpp_if: re(r"(?m)^#[ \t]*(?:elif|if)\b"),
            cpp_defined: re(r"\b(defined)\b[ \t]*\(?([\p{Alphabetic}_][\p{Alphabetic}\p{N}_]*)?"),
            cpp_directive: re(&format!(
                r"(?m)^(#[ \t]*(?:{DIRECTIVES}))\b[ \t!]*([\p{{Alphabetic}}_][\p{{Alphabetic}}\p{{N}}_]*)?"
            )),
        }
    })
}

/// 名前の文字か (語と記号).
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// 本文と, 文字ごとの種類と, 構文.
struct Js<'a> {
    /// 本文.
    text: &'a str,
    /// 言語の種類.
    flavor: Flavor,
    /// 文字ごとの種類.
    p: Painter,
    /// 文字ごとの構文上の種類.
    class: Vec<Class>,
    /// 文字を含む, コメントか文字列の終わり (コードは, その文字の次).
    run_end: Vec<usize>,
}

impl<'a> Js<'a> {
    /// 本文の `from..to` (文字の位置. 行の始まりから) だけを, 1 つの本文とみなしたもの (`Painter::region`).
    fn region(&self, from: usize, to: usize) -> Js<'a> {
        let (text, p) = self.p.region(self.text, from, to);
        Js {
            text,
            flavor: self.flavor,
            p,
            class: self.class[from..to].to_vec(),
            run_end: self.run_end[from..to]
                .iter()
                .map(|&end| end.min(to) - from)
                .collect(),
        }
    }
}

impl Js<'_> {
    /// 文字数.
    fn len(&self) -> usize {
        self.p.chars.len()
    }

    /// `pos` を含む行の終わり (改行の位置).
    fn line_end(&self, pos: usize) -> usize {
        (pos..self.len())
            .find(|&i| self.p.chars[i] == '\n')
            .unwrap_or(self.len())
    }

    /// `start` (行の始まりの位置) から, 構文を読んで, コメントと文字列と正規表現のリテラルに, 種類を付けます.
    ///
    /// # Returns
    ///
    /// 行の始まりの位置のうち, そこから読み直しても同じ結果になる位置 (昇順. `start` を含む).
    fn syntax_from(&mut self, start: usize) -> Vec<usize> {
        let n = self.len();
        let mut i = start;
        let mut restarts = vec![start];
        if start == 0 && self.flavor == Flavor::Js && self.p.at(0) == '#' && self.p.at(1) == '!' {
            i = self.mark(0, self.line_end(0), Class::Comment);
        }
        while i < n {
            if i > start && self.p.chars[i - 1] == '\n' {
                restarts.push(i);
            }
            let c = self.p.chars[i];
            i = if c == '/' && self.p.at(i + 1) == '/' {
                self.mark(i, self.line_end(i), Class::Comment)
            } else if c == '/' && self.p.at(i + 1) == '*' {
                let end = (i + 2..n)
                    .find(|&k| self.p.chars[k] == '*' && self.p.at(k + 1) == '/')
                    .map_or(n, |k| k + 2);
                self.mark(i, end, Class::Comment)
            } else if matches!(c, '\'' | '"' | '`') {
                let mut k = i + 1;
                while k < n {
                    match self.p.chars[k] {
                        '\\' => k += 2,
                        d if d == c => {
                            k += 1;
                            break;
                        }
                        _ => k += 1,
                    }
                }
                self.mark(i, k.min(n), Class::Str)
            } else if c == '/' && self.flavor == Flavor::Js && self.regex_starts(i) {
                let end = self.regex_end(i);
                self.mark(i, end, Class::Str)
            } else {
                i + 1
            };
        }
        restarts
    }

    /// `from` から `to` の前までを, 種類 `class` にします (`/**` で始まるコメントは, ドキュメント).
    ///
    /// # Returns
    ///
    /// `to` (次に読む位置).
    fn mark(&mut self, from: usize, to: usize, class: Class) -> usize {
        self.class[from..to].fill(class);
        self.run_end[from..to].fill(to);
        let kind = match class {
            Class::Comment
                if self.p.at(from) == '/'
                    && self.p.at(from + 1) == '*'
                    && self.p.at(from + 2) == '*' =>
            {
                TokenKind::DocComment
            }
            Class::Comment => TokenKind::Comment,
            _ => TokenKind::String,
        };
        self.p.kinds[from..to].fill(Some(kind));
        to
    }

    /// `i` の `/` が, 正規表現のリテラルの始まりか (`js-syntax-propertize` の規則).
    fn regex_starts(&self, i: usize) -> bool {
        let next = self.p.at(i + 1);
        if i + 1 >= self.len() || next == '/' || next == '*' {
            return false;
        }
        let chars = &self.p.chars;
        let mut k = i;
        while k > 0 && matches!(chars[k - 1], ' ' | '\t') {
            k -= 1;
        }
        let at_line_start = k == 0 || chars[k - 1] == '\n';
        if !at_line_start && "=([{,:;|&!".contains(chars[k - 1]) {
            return true;
        }
        if at_line_start {
            // 行の始め (空白があれば, 前のコードの終わりが, 式の始まりのときだけ)
            if k == i {
                return true;
            }
            return self.after_operator(k);
        }
        // `return` の後
        let word_end = k;
        let mut start = word_end;
        while start > 0 && is_name_char(chars[start - 1]) {
            start -= 1;
        }
        chars[start..word_end].iter().collect::<String>() == "return"
    }

    /// `pos` の前の, 空白とコメントを除いた文字が, `=({[,:;` か, 本文の始め.
    fn after_operator(&self, pos: usize) -> bool {
        let mut k = pos;
        while k > 0 {
            let c = self.p.chars[k - 1];
            if c.is_whitespace() {
                k -= 1;
            } else if self.class[k - 1] == Class::Comment {
                while k > 0 && self.class[k - 1] == Class::Comment {
                    k -= 1;
                }
            } else {
                return "=({[,:;".contains(c);
            }
        }
        true
    }

    /// 正規表現のリテラル (始まりの `/` が `i`) の終わり (`js--syntax-propertize-regexp-regexp`).
    fn regex_end(&self, i: usize) -> usize {
        let n = self.len();
        let chars = &self.p.chars;
        let mut j = i + 1;
        while j < n {
            let c = chars[j];
            if c == '[' {
                let mut k = j + 1;
                let mut closed = false;
                while k < n {
                    match chars[k] {
                        ']' => {
                            closed = true;
                            break;
                        }
                        '\\' if k + 1 < n && chars[k + 1] != '\n' => k += 2,
                        '\\' => break,
                        _ => k += 1,
                    }
                }
                if !closed {
                    break;
                }
                j = k + 1;
            } else if c == '\\' {
                if j + 1 < n && chars[j + 1] != '\n' {
                    j += 2;
                } else {
                    break;
                }
            } else if c == '/' {
                return j + 1;
            } else {
                j += 1;
            }
        }
        // 閉じない (次の, 正規表現の始まりの `/` までが, 文字列)
        (j..n)
            .find(|&k| chars[k] == '/' && self.regex_starts(k))
            .map_or(n, |k| k + 1)
    }

    /// 正規表現で見つけた範囲 (バイト) を, 文字の範囲にします.
    fn span_of(&self, m: Match<'_>) -> (usize, usize) {
        (self.p.char_of[m.start()], self.p.char_of[m.end()])
    }

    /// 1 回の一致の, 括弧ごとの色を付けます.
    fn paint_groups(&mut self, caps: &Captures<'_>, groups: &[Group]) {
        for &(group, kind, fill) in groups {
            if let Some(m) = caps.get(group) {
                let (from, to) = self.span_of(m);
                self.p.paint(from, to, Some(kind), fill);
            }
        }
    }

    /// 規則 1 つを, 本文の全体に当てます.
    fn apply(&mut self, re: &Regex, groups: &[Group]) {
        for caps in re.captures_iter(self.text) {
            self.paint_groups(&caps, groups);
        }
    }

    /// 境目を確かめる規則 1 つを, 本文の全体に当てます.
    fn apply_sym(&mut self, re: &Sym, groups: &[Group]) {
        for caps in re.captures_iter(self.text) {
            self.paint_groups(&caps, groups);
        }
    }

    /// 空白とコメントを, `limit` まで読み飛ばします (Emacs の `forward-comment`).
    fn forward_comment(&self, mut pos: usize, limit: usize) -> usize {
        while pos < limit {
            if self.class[pos] == Class::Comment {
                let end = self.run_end[pos];
                if end > limit {
                    break;
                }
                pos = end;
            } else if self.p.chars[pos].is_whitespace() {
                pos += 1;
            } else {
                break;
            }
        }
        pos
    }

    /// 名前 (`js--name-re`) が `pos` から始まるなら, その終わり.
    fn name_at(&self, pos: usize, limit: usize) -> Option<usize> {
        let first = *self.p.chars.get(pos)?;
        if pos >= limit || !(first.is_alphabetic() || first == '_' || first == '$') {
            return None;
        }
        let mut end = pos + 1;
        while end < limit && is_name_char(self.p.chars[end]) {
            end += 1;
        }
        Some(end)
    }

    /// 対応する閉じ括弧の次の位置 (`pos` は, 開き括弧. 文字列とコメントは, 数えない). `limit` の中に無ければ `None`.
    fn forward_list(&self, pos: usize, limit: usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut i = pos;
        while i < limit {
            if self.class[i] != Class::Code {
                i = self.run_end[i].max(i + 1);
                continue;
            }
            match self.p.chars[i] {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// 式を 1 つ分, 読み進めます (`forward-sexp`). 閉じ括弧に当たるか, `limit` を超えると `None` (`scan-error`).
    fn forward_sexp(&self, mut pos: usize, limit: usize) -> Option<usize> {
        while pos < limit {
            let c = self.p.chars[pos];
            if self.class[pos] == Class::Comment {
                pos = self.run_end[pos];
            } else if self.class[pos] == Class::Str {
                let end = self.run_end[pos];
                return (end <= limit).then_some(end);
            } else if is_name_char(c) {
                let mut end = pos + 1;
                while end < limit && is_name_char(self.p.chars[end]) {
                    end += 1;
                }
                return Some(end);
            } else if matches!(c, '(' | '[' | '{') {
                return self.forward_list(pos, limit);
            } else if matches!(c, ')' | ']' | '}') {
                return None;
            } else {
                pos += 1;
            }
        }
        None
    }

    /// 式を 1 つ, 行の終わり (`limit`) か, `, ; ] ) }` まで読み進めます (`js--forward-expression`).
    fn forward_expression(&self, mut pos: usize, limit: usize) -> Option<usize> {
        while pos < limit {
            pos = self.forward_comment(pos, limit);
            if pos >= limit || ",;])}".contains(self.p.chars[pos]) {
                break;
            }
            pos = self.forward_sexp(pos, limit)?;
        }
        Some(pos)
    }

    /// 分割代入の形を読み進めます (`js--forward-destructuring-spec`). 読めれば, その終わり. `paint` なら, 変数の名前に色を付ける.
    fn destructuring(&mut self, pos: usize, limit: usize, paint: bool) -> Option<usize> {
        let res = res();
        match self.p.chars.get(pos).copied() {
            Some('[') => {
                let mut pos = pos + 1;
                loop {
                    pos = self.forward_comment(pos, limit);
                    let c = self.p.chars.get(pos).copied().filter(|_| pos < limit);
                    if matches!(c, Some('[' | '{')) {
                        match self.destructuring(pos, limit, paint) {
                            Some(end) => pos = end,
                            None => break,
                        }
                    } else if c == Some(',') {
                        pos += 1;
                    } else if let Some(end) = self.name_at(pos, limit) {
                        if paint {
                            self.p
                                .paint(pos, end, Some(TokenKind::VariableName), Fill::Whole);
                        }
                        pos = end;
                    } else {
                        break;
                    }
                }
                (pos < limit && self.p.chars[pos] == ']').then_some(pos + 1)
            }
            Some('{') => {
                let mut pos = self.forward_comment(pos + 1, limit);
                loop {
                    let rest: String = self.p.chars[pos.min(limit)..limit].iter().collect();
                    let Some(m) = res.objfield.find(&rest) else {
                        break;
                    };
                    pos += rest[..m.end()].chars().count();
                    pos = self.forward_comment(pos, limit);
                    let c = self.p.chars.get(pos).copied().filter(|_| pos < limit);
                    if matches!(c, Some('[' | '{')) {
                        match self.destructuring(pos, limit, paint) {
                            Some(end) => pos = end,
                            None => break,
                        }
                    } else if let Some(end) = self.name_at(pos, limit) {
                        if paint {
                            self.p
                                .paint(pos, end, Some(TokenKind::VariableName), Fill::Whole);
                        }
                        pos = end;
                    } else {
                        break;
                    }
                    pos = self.forward_comment(pos, limit);
                    if pos < limit && self.p.chars[pos] == ',' {
                        pos = self.forward_comment(pos + 1, limit);
                    } else {
                        break;
                    }
                }
                (pos < limit && self.p.chars[pos] == '}').then_some(pos + 1)
            }
            _ => None,
        }
    }

    /// `const` `let` `var` と, 組み込みの型の後ろの, 変数の名前 (`js--variable-decl-matcher`. 行の終わりまで).
    fn variable_declaration(&mut self, from: usize) {
        let limit = self.line_end(from);
        let mut pos = self.forward_comment(from, limit);
        let mut first = true;
        loop {
            if !first {
                if pos < limit && self.p.chars[pos] == ',' {
                    pos = self.forward_comment(pos + 1, limit);
                } else {
                    return;
                }
            }
            if let Some(end) = self.name_at(pos, limit) {
                self.p
                    .paint(pos, end, Some(TokenKind::VariableName), Fill::Whole);
                pos = end;
            } else if let Some(end) = self.destructuring(pos, limit, false) {
                self.destructuring(pos, limit, true);
                pos = end;
            } else {
                return;
            }
            pos = self.forward_comment(pos, limit);
            if pos < limit && self.p.chars[pos] == '=' {
                pos = match self.forward_expression(pos + 1, limit) {
                    Some(end) => self.forward_comment(end, limit),
                    None => return,
                };
            }
            first = false;
        }
    }

    /// 規則を, `js--font-lock-keywords-3` の並びで当てます.
    fn rules(&mut self) {
        use Fill::Whole;
        use TokenKind::{Constant, FunctionName, Keyword, Type};
        let res = res();
        self.cpp();
        // レベル 1 と 2
        self.apply_sym(&res.import, &[(0, Keyword, Whole)]);
        self.apply(&res.heading1, &[(1, FunctionName, Whole)]);
        self.apply_sym(&res.heading2, &[(1, FunctionName, Whole)]);
        self.apply_sym(&res.keyword, &[(1, Keyword, Whole)]);
        self.apply_sym(&res.basic, &[(0, Type, Whole)]);
        self.apply_sym(&res.constant, &[(0, Constant, Whole)]);
        // レベル 3
        self.apply_sym(&res.prototype, &[(1, Constant, Whole)]);
        self.declarations();
        self.apply_sym(&res.new, &[(1, Type, Whole)]);
        self.apply_sym(&res.instanceof, &[(1, Type, Whole)]);
        self.parameters();
        self.continued_parameters();
    }

    /// `cpp-font-lock-keywords` (`#define` などの指示).
    fn cpp(&mut self) {
        use Fill::Over;
        use TokenKind::{Builtin, FunctionName, Preprocessor, String, VariableName, Warning};
        let res = res();
        self.apply(&res.cpp_error, &[(1, Warning, Over)]);
        self.apply(&res.cpp_include, &[(1, String, Over)]);
        // 関数のような `#define` の名前と, 引数
        for caps in res.cpp_define.captures_iter(self.text) {
            self.paint_groups(&caps, &[(1, FunctionName, Over)]);
            let open = self.p.char_of[caps.get(0).unwrap().end()];
            let eol = self.line_end(open);
            let close = (open..eol)
                .find(|&i| self.p.chars[i] == ')')
                .map_or(eol, |i| i + 1);
            let region = self.slice(open, close);
            for arg in res.cpp_macro_arg.captures_iter(&region) {
                let m = arg.get(1).unwrap();
                let from = open + region[..m.start()].chars().count();
                let to = open + region[..m.end()].chars().count();
                self.p.paint(from, to, Some(VariableName), Over);
            }
        }
        // `#if` と `#elif` の `defined`
        for m in res.cpp_if.find_iter(self.text) {
            let from = self.p.char_of[m.end()];
            let eol = self.line_end(from);
            let region = self.slice(from, eol);
            for caps in res.cpp_defined.captures_iter(&region) {
                for (group, kind) in [(1, Builtin), (2, VariableName)] {
                    if let Some(g) = caps.get(group) {
                        let a = from + region[..g.start()].chars().count();
                        let b = from + region[..g.end()].chars().count();
                        self.p.paint(a, b, Some(kind), Over);
                    }
                }
            }
        }
        self.apply(
            &res.cpp_directive,
            &[(1, Preprocessor, Over), (2, VariableName, Fill::Whole)],
        );
    }

    /// 文字の範囲を, 文字列にします.
    fn slice(&self, from: usize, to: usize) -> String {
        self.p.chars[from..to].iter().collect()
    }

    /// `const` `let` `var` と, 組み込みの型の後ろの, 変数の名前.
    fn declarations(&mut self) {
        let res = res();
        let ends: Vec<usize> = res
            .decl
            .find_iter(self.text)
            .map(|m| self.p.char_of[m.end()])
            .collect();
        for end in ends {
            self.variable_declaration(end);
        }
    }

    /// `function` の引数の名前 (1 行目).
    fn parameters(&mut self) {
        let res = res();
        // Emacs は, 引数に色を付けた後, 行の終わりから続きを探す
        let mut ends = Vec::new();
        let mut from = 0;
        while let Some(m) = res.function.find_at(self.text, from) {
            let end = self.p.char_of[m.end()];
            ends.push(end);
            from = self.p.byte_of[self.line_end(end)];
        }
        for end in ends {
            // 引数の 1 つ目の始まりから, 行の終わりまで, 名前を探す
            let limit = self.line_end(end);
            let mut pos = end - 1;
            while pos < limit {
                let Some(start) = (pos..limit).find(|&i| self.name_at(i, limit).is_some()) else {
                    break;
                };
                let name_end = self.name_at(start, limit).unwrap();
                self.p
                    .paint(start, name_end, Some(TokenKind::VariableName), Fill::Whole);
                pos = name_end;
                // 名前の後ろの `)` から, 行の終わりまでは, 飛ばす
                let rest = self.slice(pos, limit);
                if res.after_params.is_match(&rest) {
                    break;
                }
            }
        }
    }

    /// 前の行から続く, 引数の名前 (行の始めの `名前,` と `名前)`).
    fn continued_parameters(&mut self) {
        let res = res();
        let matches: Vec<(usize, usize)> = res
            .continued
            .find_iter(self.text)
            .map(|m| (self.p.char_of[m.start()], self.p.char_of[m.end()]))
            .collect();
        for (start, end) in matches {
            let limit = self.line_end(end);
            if !self.inside_param_list(end - 1) {
                continue;
            }
            // 名前の始めから, 行の終わりまで, 名前に色を付ける
            let mut pos = start;
            while pos < limit {
                let Some(from) = (pos..limit).find(|&i| self.name_at(i, limit).is_some()) else {
                    break;
                };
                let to = self.name_at(from, limit).unwrap();
                self.p
                    .paint(from, to, Some(TokenKind::VariableName), Fill::Whole);
                pos = to;
            }
        }
    }

    /// `pos` が, `function` の引数の並び (`(...)`) の中か (`js--inside-param-list-p`. 前の 500 文字まで見る).
    fn inside_param_list(&self, pos: usize) -> bool {
        let low = pos.saturating_sub(500);
        let mut depth = 0usize;
        let mut i = pos;
        let open = loop {
            if i <= low {
                return false;
            }
            i -= 1;
            if self.class[i] != Class::Code {
                continue;
            }
            match self.p.chars[i] {
                ')' | ']' | '}' => depth += 1,
                '(' | '[' | '{' if depth > 0 => depth -= 1,
                '(' => break i,
                '[' | '{' => return false,
                _ => {}
            }
        };
        let Some(first) = self.symbol_before(open) else {
            return false;
        };
        if self.text_starts_with(first, "function") {
            return true;
        }
        self.symbol_before(first)
            .is_some_and(|second| self.text_starts_with(second, "function"))
    }

    /// `pos` の前にある, 記号の始まり (`forward-symbol -1`).
    fn symbol_before(&self, pos: usize) -> Option<usize> {
        let mut i = pos;
        while i > 0 && !is_name_char(self.p.chars[i - 1]) {
            i -= 1;
        }
        if i == 0 {
            return None;
        }
        while i > 0 && is_name_char(self.p.chars[i - 1]) {
            i -= 1;
        }
        Some(i)
    }

    /// `pos` から, `word` で始まるか.
    fn text_starts_with(&self, pos: usize, word: &str) -> bool {
        word.chars()
            .enumerate()
            .all(|(k, c)| self.p.at(pos + k) == c)
    }
}

/// 本文を字句に分けます.
///
/// # Arguments
///
/// * `flavor` - 言語の種類.
/// * `text` - 本文.
///
/// # Returns
///
/// 範囲の並び (始まりの順. 重ならない. 行をまたがない. 続く同じ種類の範囲は, 1 つにする).
pub(super) fn tokenize(flavor: Flavor, text: &str) -> Vec<Span> {
    tokenize_incremental(flavor, text, 0, None, None).0
}

/// 増分で再解析するための, 覚えておく結果 (構文 (コメント, 文字列, 正規表現のリテラル) の分だけ.
/// 規則は, 改行をまたいで当たりうるので, 覚えずに毎回全体に当て直す).
#[derive(Debug, Clone, Default)]
pub struct Incremental {
    /// 文字ごとの種類 (`Painter::kinds` と同じ).
    kinds: Vec<Option<TokenKind>>,
    /// 文字ごとの構文上の種類 (`Js::class` と同じ).
    class: Vec<Class>,
    /// 文字を含む, コメントか文字列の終わり (`Js::run_end` と同じ).
    run_end: Vec<usize>,
    /// 行の始まりの位置のうち, そこから読み直しても同じ結果になる位置 (昇順. 0 を含む).
    safe_restarts: Vec<usize>,
}

impl Incremental {
    /// `pos` 以前で, 一番後ろの, 安全に再開できる位置.
    fn restart_before(&self, pos: usize) -> usize {
        let i = self.safe_restarts.partition_point(|&p| p <= pos);
        self.safe_restarts[..i].last().copied().unwrap_or(0)
    }
}

/// 字句に分けます (増分). `tokenize_incremental` (`mod.rs`) と同じ決まりです.
pub(super) fn tokenize_incremental(
    flavor: Flavor,
    text: &str,
    dirty_from: usize,
    previous: Option<Incremental>,
    ranges: Option<&[(usize, usize)]>,
) -> (Vec<Span>, Incremental) {
    let len = text.chars().count();
    let resume = previous
        .as_ref()
        .map_or(0, |inc| inc.restart_before(dirty_from.min(len)))
        .min(len);
    let p = match &previous {
        Some(inc) => Painter::resumed(text, resume, &inc.kinds),
        None => Painter::new(text),
    };
    let n = p.chars.len();
    let mut class = vec![Class::Code; n];
    let mut run_end: Vec<usize> = (1..=n).collect();
    if let Some(inc) = &previous {
        let m = resume.min(inc.class.len()).min(inc.run_end.len()).min(n);
        class[..m].copy_from_slice(&inc.class[..m]);
        run_end[..m].copy_from_slice(&inc.run_end[..m]);
    }
    let mut js = Js {
        text,
        flavor,
        p,
        class,
        run_end,
    };
    let new_restarts = js.syntax_from(resume);
    let mut safe_restarts = match &previous {
        // `resume` は, 読み直しでもう一度覚える
        Some(inc) => {
            inc.safe_restarts[..inc.safe_restarts.partition_point(|&p| p < resume)].to_vec()
        }
        None => Vec::new(),
    };
    safe_restarts.extend(new_restarts);
    let stored = Incremental {
        kinds: js.p.kinds.clone(),
        class: js.class.clone(),
        run_end: js.run_end.clone(),
        safe_restarts,
    };
    match ranges {
        None => js.rules(),
        Some(ranges) => {
            for &(from, to) in ranges {
                let mut region = js.region(from, to);
                region.rules();
                js.p.kinds[from..to].copy_from_slice(&region.p.kinds);
            }
        }
    }
    (js.p.spans(), stored)
}
