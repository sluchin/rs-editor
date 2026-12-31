//! シンタックスハイライト: 本文を字句に分けて範囲と種類を返します.
//!
//! 核は, 色を知りません. 「どこからどこまでが, どの種類か」だけを返し, 色への割り当ては, 画面 (Tauri) と
//! ターミナル (ncurses) が, それぞれ行います. 種類は, Emacs の font-lock の face に当たります.
//! 手本は, Emacs 30 の `c-mode` です (`tests/c-highlight/` で Emacs の結果と比べる).

mod conf;
mod css;
mod decl;
mod elisp_keywords;
mod html;
mod js;
mod lang;
mod lisp;
mod paint;
mod rust;
mod typescript;

pub use lang::{Language, LanguageSpec};

/// `M-x term` の端末の文字の飾り (SGR). 色は, xterm の 256 色の番号.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TermStyle {
    /// 前景の色.
    pub fg: Option<u8>,
    /// 背景の色.
    pub bg: Option<u8>,
    /// 太字か.
    pub bold: bool,
    /// 下線を引くか.
    pub underline: bool,
    /// 前景と背景を入れ替えるか.
    pub reverse: bool,
}

/// 字句の種類 (括弧内は, Emacs の face).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// コメントの本文 (`font-lock-comment-face`).
    Comment,
    /// コメントの区切り (`font-lock-comment-delimiter-face`). `/*` と `//` の後の空白, `*/` の前の空白を含む.
    CommentDelimiter,
    /// ドキュメントのコメント `/** ... */` の全体 (`font-lock-doc-face`).
    DocComment,
    /// 文字列と文字定数 (`font-lock-string-face`). `#include <...>` と `#error` の本文も.
    String,
    /// キーワード (`font-lock-keyword-face`).
    Keyword,
    /// 組み込みの型 (`font-lock-type-face`).
    Type,
    /// 組み込みの定数 (`font-lock-constant-face`).
    Constant,
    /// プリプロセッサの指示 (`font-lock-preprocessor-face`).
    Preprocessor,
    /// 数値 (Emacs の `c-mode` は, 色を付けない).
    Number,
    /// 関数の名前 (`font-lock-function-name-face`). 宣言と定義の関数, 関数ポインタの変数, 関数のような `#define` の名前.
    FunctionName,
    /// 変数の名前 (`font-lock-variable-name-face`). 宣言の変数, 引数, 構造体のメンバー, 列挙子, `#define` の名前.
    VariableName,
    /// 組み込みの名前 (`font-lock-builtin-face`). Lisp の `:key`.
    Builtin,
    /// 警告 (`font-lock-warning-face`). Emacs Lisp の `error` の形, 要らない `\`, 閉じた括弧の後ろに続く引数.
    Warning,
    /// 正規表現のグループ (`font-lock-regexp-grouping-backslash` と `-construct`). Emacs Lisp の文字列の中の `\(` など.
    RegexpGroup,
    /// JSDoc のタグ `@param` (typescript-mode の `typescript-jsdoc-tag`).
    DocTag,
    /// JSDoc の型 `{string}` (`typescript-jsdoc-type`).
    DocType,
    /// JSDoc のタグの値 (引数の名前など. `typescript-jsdoc-value`).
    DocValue,
    /// `^X` の形で出す制御文字 (`escape-glyph`).
    EscapeGlyph,
    /// `M-x term` の端末の文字の飾り.
    Term(TermStyle),
}

impl TokenKind {
    /// 端末の飾りを除く, 全ての種類 (番号を付けて使うため).
    pub const ALL: [TokenKind; 18] = [
        TokenKind::Comment,
        TokenKind::CommentDelimiter,
        TokenKind::DocComment,
        TokenKind::String,
        TokenKind::Keyword,
        TokenKind::Type,
        TokenKind::Constant,
        TokenKind::Preprocessor,
        TokenKind::Number,
        TokenKind::FunctionName,
        TokenKind::VariableName,
        TokenKind::Builtin,
        TokenKind::Warning,
        TokenKind::RegexpGroup,
        TokenKind::DocTag,
        TokenKind::DocType,
        TokenKind::DocValue,
        TokenKind::EscapeGlyph,
    ];

    /// `set-link-faces` の face の名前の種類. `name` の名前のほかに, 端末の色 (`term-red` など) と
    /// `term-bold` を受ける.
    pub fn from_face(face: &str) -> Option<TokenKind> {
        const COLORS: [&str; 8] = [
            "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
        ];
        if let Some(kind) = TokenKind::ALL.into_iter().find(|kind| kind.name() == face) {
            return Some(kind);
        }
        let term = face.strip_prefix("term-")?;
        let mut style = TermStyle::default();
        if term == "bold" {
            style.bold = true;
        } else {
            style.fg = Some(COLORS.iter().position(|color| *color == term)? as u8);
        }
        Some(TokenKind::Term(style))
    }

    /// 画面のアプリが付ける CSS のクラス (`cm-tok-` の後ろ). 端末の飾りは, 色と飾りのクラスも並べる.
    pub fn css_class(self) -> std::borrow::Cow<'static, str> {
        let TokenKind::Term(style) = self else {
            return self.name().into();
        };
        // 反転は, 前景と背景を入れ替える (指定の無い方は, `term-reverse` の色)
        let (fg, bg) = if style.reverse {
            (style.bg, style.fg)
        } else {
            (style.fg, style.bg)
        };
        let mut class = "term".to_string();
        let mut add = |name: String| {
            class.push(' ');
            class.push_str(&name);
        };
        if style.reverse {
            add("term-reverse".to_string());
        }
        if style.bold {
            add("term-bold".to_string());
        }
        if style.underline {
            add("term-underline".to_string());
        }
        if let Some(n) = fg {
            add(format!("term-fg-{n}"));
        }
        if let Some(n) = bg {
            add(format!("term-bg-{n}"));
        }
        class.into()
    }

    /// 画面に渡す名前 (CSS のクラス名と, Lisp の記号に使う).
    pub fn name(self) -> &'static str {
        match self {
            TokenKind::Comment => "comment",
            TokenKind::EscapeGlyph => "escape-glyph",
            TokenKind::CommentDelimiter => "comment-delimiter",
            TokenKind::DocComment => "doc",
            TokenKind::String => "string",
            TokenKind::Keyword => "keyword",
            TokenKind::Type => "type",
            TokenKind::Constant => "constant",
            TokenKind::Preprocessor => "preprocessor",
            TokenKind::Number => "number",
            TokenKind::FunctionName => "function-name",
            TokenKind::VariableName => "variable-name",
            TokenKind::Builtin => "builtin",
            TokenKind::Warning => "warning",
            TokenKind::RegexpGroup => "regexp-group",
            TokenKind::DocTag => "doc-tag",
            TokenKind::DocType => "doc-type",
            TokenKind::DocValue => "doc-value",
            TokenKind::Term(_) => "term",
        }
    }
}

/// 本文の範囲 (文字の位置. `start` から `end` の前まで) と, その種類.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// 始まり.
    pub start: usize,
    /// 終わり (この位置の文字は含まない).
    pub end: usize,
    /// 種類.
    pub kind: TokenKind,
}

/// 字句に分けます.
///
/// # Arguments
///
/// * `language` - 言語.
/// * `text` - 本文.
///
/// # Returns
///
/// 範囲の並び (始まりの順. 重ならない). 色の付かない文字は, 含まない.
pub fn tokenize(language: Language, text: &str) -> Vec<Span> {
    let Some(spec) = language.spec() else {
        match language {
            Language::Rust => return rust::tokenize(text),
            Language::TypeScript => return typescript::tokenize(text),
            Language::Html => return html::tokenize(text),
            Language::Css => return css::tokenize(text),
            Language::JavaScript => return js::tokenize(js::Flavor::Js, text),
            Language::Json => return js::tokenize(js::Flavor::Json, text),
            Language::ConfUnix => return conf::tokenize(conf::Flavor::Unix, text),
            Language::ConfToml => return conf::tokenize(conf::Flavor::Toml, text),
            _ => {}
        }
        let dialect = if language == Language::Scheme {
            lisp::Dialect::Scheme
        } else {
            lisp::Dialect::Elisp
        };
        return lisp::tokenize(dialect, text);
    };
    let chars: Vec<char> = text.chars().collect();
    let (lex_spans, tokens, _) = lex(spec, &chars, 0);
    // 宣言の名前 (字句だけでは決まらない) は, コードの語と記号の並びから決める
    let names = decl::declarations(spec, &chars, &tokens);
    let mut spans: Vec<Span> = lex_spans.into_iter().chain(names).collect();
    spans.sort_by_key(|span| span.start);
    spans
}

/// 増分で再解析するための, 覚えておく結果. 言語ごとに形が違う (まだ対応していない言語は `None`).
#[derive(Debug, Clone, Default)]
pub enum Incremental {
    /// まだ増分の再解析に対応していない言語.
    #[default]
    None,
    /// C と C++.
    C(CState),
    /// Scheme と Emacs Lisp.
    Lisp(lisp::Incremental),
    /// Unix 風の設定ファイルと TOML.
    Conf(conf::Incremental),
    /// CSS.
    Css(css::Incremental),
    /// Rust.
    Rust(rust::Incremental),
    /// JavaScript と JSON.
    Js(js::Incremental),
    /// TypeScript.
    TypeScript(typescript::Incremental),
    /// HTML.
    Html(html::Incremental),
}

/// C と C++ の, 増分で再解析するための, 覚えておく結果.
#[derive(Debug, Clone, Default)]
pub struct CState {
    /// 字句解析器が付けた範囲 (宣言の名前を除く. `tokenize_c_incremental` が, 宣言の名前と合わせて返す).
    lex_spans: Vec<Span>,
    /// コードの字句 (宣言の名前を決める元).
    tokens: Vec<Tok>,
    /// 行の始まりの位置のうち, そこから読み直しても同じ結果になる位置 (昇順. 0 を含む).
    safe_restarts: Vec<usize>,
    /// 宣言の名前の, 増分で再解析するための状態.
    decl: decl::Incremental,
}

impl CState {
    /// `pos` 以前で, 一番後ろの, 安全に再開できる位置.
    fn restart_before(&self, pos: usize) -> usize {
        let i = self.safe_restarts.partition_point(|&p| p <= pos);
        self.safe_restarts[..i].last().copied().unwrap_or(0)
    }
}

/// 字句に分けます (増分). 本文の `dirty_from` より手前が前回 (`previous`) と変わっていなければ,
/// そこまでは前回の結果を使い回し, そこから先だけ読み直します.
///
/// # Arguments
///
/// * `language` - 言語.
/// * `text` - 本文.
/// * `dirty_from` - 前回から書き換えた, 一番手前の位置 (文字の位置).
/// * `previous` - 前回の結果 (同じ言語のときだけ渡す. 使い回せる分は, 中身を動かして使う).
/// * `ranges` - 正規表現の規則を当てる範囲 (文字の位置. 行の始まりから行の始まりか本文の終わりまで.
///   始まりの順で, 重ならない). `None` なら, 本文の全体. 範囲の外は, 構文 (コメントと文字列など) の色だけに
///   なります. 規則を範囲の本文だけに当てるので, 改行をまたいで当たる規則が範囲の端にかかると,
///   全体に当てた色と違うことがあります (Emacs が, 範囲を決めて font-lock を当てるのと同じ).
///   C, C++, Scheme, Emacs Lisp は, 速いので, 範囲によらず全体に当てます.
///
/// # Returns
///
/// 範囲の並び (`tokenize` と同じ) と, 次回のための増分の結果.
pub fn tokenize_incremental(
    language: Language,
    text: &str,
    dirty_from: usize,
    previous: Option<Incremental>,
    ranges: Option<&[(usize, usize)]>,
) -> (Vec<Span>, Incremental) {
    match language {
        Language::C | Language::Cpp => {
            let spec = language.spec().expect("C と C++ には, 字句の表がある");
            let previous = match previous {
                Some(Incremental::C(state)) => Some(state),
                _ => None,
            };
            let (spans, state) = tokenize_c_incremental(spec, text, dirty_from, previous);
            (spans, Incremental::C(state))
        }
        Language::Scheme | Language::Elisp => {
            let dialect = if language == Language::Scheme {
                lisp::Dialect::Scheme
            } else {
                lisp::Dialect::Elisp
            };
            let previous = match previous {
                Some(Incremental::Lisp(state)) => Some(state),
                _ => None,
            };
            let (spans, state) = lisp::tokenize_incremental(dialect, text, dirty_from, previous);
            (spans, Incremental::Lisp(state))
        }
        Language::ConfUnix | Language::ConfToml => {
            let flavor = if language == Language::ConfUnix {
                conf::Flavor::Unix
            } else {
                conf::Flavor::Toml
            };
            let previous = match previous {
                Some(Incremental::Conf(state)) => Some(state),
                _ => None,
            };
            let (spans, state) =
                conf::tokenize_incremental(flavor, text, dirty_from, previous, ranges);
            (spans, Incremental::Conf(state))
        }
        Language::Css => {
            let previous = match previous {
                Some(Incremental::Css(state)) => Some(state),
                _ => None,
            };
            let (spans, state) = css::tokenize_incremental(text, dirty_from, previous, ranges);
            (spans, Incremental::Css(state))
        }
        Language::Rust => {
            let previous = match previous {
                Some(Incremental::Rust(state)) => Some(state),
                _ => None,
            };
            let (spans, state) = rust::tokenize_incremental(text, dirty_from, previous, ranges);
            (spans, Incremental::Rust(state))
        }
        Language::JavaScript | Language::Json => {
            let flavor = if language == Language::JavaScript {
                js::Flavor::Js
            } else {
                js::Flavor::Json
            };
            let previous = match previous {
                Some(Incremental::Js(state)) => Some(state),
                _ => None,
            };
            let (spans, state) =
                js::tokenize_incremental(flavor, text, dirty_from, previous, ranges);
            (spans, Incremental::Js(state))
        }
        Language::TypeScript => {
            let previous = match previous {
                Some(Incremental::TypeScript(state)) => Some(state),
                _ => None,
            };
            let (spans, state) =
                typescript::tokenize_incremental(text, dirty_from, previous, ranges);
            (spans, Incremental::TypeScript(state))
        }
        Language::Html => {
            let previous = match previous {
                Some(Incremental::Html(state)) => Some(state),
                _ => None,
            };
            let (spans, state) = html::tokenize_incremental(text, dirty_from, previous, ranges);
            (spans, Incremental::Html(state))
        }
    }
}

/// C と C++ の字句に分けます (増分).
fn tokenize_c_incremental(
    spec: &'static LanguageSpec,
    text: &str,
    dirty_from: usize,
    previous: Option<CState>,
) -> (Vec<Span>, CState) {
    let chars: Vec<char> = text.chars().collect();
    let resume = previous
        .as_ref()
        .map_or(0, |state| state.restart_before(dirty_from.min(chars.len())));
    let (new_spans, new_tokens, new_restarts) = lex(spec, &chars, resume);
    // 前回の結果のうち, 読み直さない手前の部分は, 複製せずに動かして使う (削る分だけ捨てる)
    let (mut lex_spans, mut tokens, mut safe_restarts, decl_previous) = match previous {
        Some(state) => {
            let CState {
                mut lex_spans,
                mut tokens,
                mut safe_restarts,
                decl,
            } = state;
            lex_spans.truncate(lex_spans.partition_point(|s| s.end <= resume));
            tokens.truncate(tokens.partition_point(|t| t.end <= resume));
            // `resume` は, 読み直しでもう一度覚える
            safe_restarts.truncate(safe_restarts.partition_point(|&p| p < resume));
            (lex_spans, tokens, safe_restarts, Some(decl))
        }
        None => (Vec::new(), Vec::new(), Vec::new(), None),
    };
    // 字句が変わっていないと分かっているトークンの位置 (この前は, 前回と同じ字句の並び)
    let lexer_boundary = tokens.len();
    lex_spans.extend(new_spans);
    tokens.extend(new_tokens);
    safe_restarts.extend(new_restarts);
    let (names, decl) = decl::declarations_incremental(
        spec,
        &chars,
        &tokens,
        lexer_boundary,
        resume,
        decl_previous,
    );
    let mut spans: Vec<Span> = lex_spans.iter().copied().chain(names).collect();
    spans.sort_by_key(|span| span.start);
    (
        spans,
        CState {
            lex_spans,
            tokens,
            safe_restarts,
            decl,
        },
    )
}

/// `start` から, 字句解析器を走らせます.
///
/// # Returns
///
/// 字句解析器が付けた範囲, コードの字句, 安全に再開できる行の始まりの位置 (`start` を含む).
fn lex(
    spec: &'static LanguageSpec,
    chars: &[char],
    start: usize,
) -> (Vec<Span>, Vec<Tok>, Vec<usize>) {
    let mut lexer = Lexer {
        spec,
        chars,
        pos: start,
        spans: Vec::new(),
        tokens: Vec::new(),
        safe_restarts: vec![start],
    };
    lexer.run();
    (lexer.spans, lexer.tokens, lexer.safe_restarts)
}

/// コードの字句の種類 (宣言の名前を決めるために, 字句解析器が覚える).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// 語 (キーワードと識別子).
    Word,
    /// 数値, 文字列, 文字定数 (中身は見ない).
    Literal,
    /// 記号 1 文字.
    Punct,
}

/// コードの字句 (コメントとプリプロセッサの行を除く).
#[derive(Debug, Clone, Copy)]
struct Tok {
    /// 始まり.
    start: usize,
    /// 終わり (この位置の文字は含まない).
    end: usize,
    /// 種類.
    class: Class,
}

/// 字句解析器の状態.
struct Lexer<'a> {
    /// 言語の表.
    spec: &'static LanguageSpec,
    /// 本文.
    chars: &'a [char],
    /// 次に読む位置.
    pos: usize,
    /// ここまでの結果.
    spans: Vec<Span>,
    /// コードの字句 (宣言の名前を決める元).
    tokens: Vec<Tok>,
    /// 行の始まりの位置のうち, そこから読み直しても同じ結果になる位置 (昇順. 始まりの位置を含む).
    safe_restarts: Vec<usize>,
}

/// 語の文字か (Emacs の `c-symbol`: 英数字, `_`, `$`).
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// 空白か (行の中の空白. 改行を含まない).
fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

impl Lexer<'_> {
    /// 位置 `i` の文字 (本文の外は `'\0'`).
    fn at(&self, i: usize) -> char {
        self.chars.get(i).copied().unwrap_or('\0')
    }

    /// 範囲を足します (空の範囲は足さない).
    fn push(&mut self, start: usize, end: usize, kind: TokenKind) {
        if start < end {
            self.spans.push(Span { start, end, kind });
        }
    }

    /// `from` から, 空白を読み飛ばした位置.
    fn skip_blanks(&self, from: usize) -> usize {
        let mut i = from;
        while is_blank(self.at(i)) {
            i += 1;
        }
        i
    }

    /// 本文の終わりまで読みます.
    fn run(&mut self) {
        // 行の始まりか (空白だけを読んだあとも).
        let mut line_start = true;
        // 今の行の始まりの位置 (指示の色は, 行頭の空白から).
        let mut line_begin = self.pos;
        // プリプロセッサの指示の中か (行の終わりまで. `\` で続く).
        let mut directive: Option<Directive> = None;
        while self.pos < self.chars.len() {
            let c = self.at(self.pos);
            let next = self.at(self.pos + 1);
            if c == '\n' {
                self.pos += 1;
                directive = None;
                line_start = true;
                line_begin = self.pos;
                // 指示が続いていなければ (前の行が `\` で終わっていなければ), ここから読み直せる
                self.safe_restarts.push(line_begin);
                continue;
            }
            if c == '\\' && next == '\n' {
                // 行の継続: 次の行は, 指示の続き (指示の始まりではない)
                self.pos += 2;
                line_start = false;
                continue;
            }
            if is_blank(c) || c == '\r' {
                self.pos += 1;
                continue;
            }
            let at_line_start = line_start;
            line_start = false;
            let begin = self.pos;
            let class = if c == '/' && next == '*' {
                self.block_comment();
                None
            } else if c == '/' && next == '/' {
                self.line_comment();
                None
            } else if c == '"' || c == '\'' {
                self.quoted(c);
                Some(Class::Literal)
            } else if c == '#' && at_line_start {
                directive = self.directive(line_begin);
                if directive == Some(Directive::Define) {
                    self.define_names();
                }
                None
            } else if c == '<' && directive == Some(Directive::Include) {
                self.header_name();
                None
            } else if c.is_ascii_digit() || (c == '.' && next.is_ascii_digit()) {
                self.number();
                Some(Class::Literal)
            } else if is_word(c) {
                Some(if self.word(directive) {
                    Class::Literal
                } else {
                    Class::Word
                })
            } else {
                self.pos += 1;
                Some(Class::Punct)
            };
            if let (Some(class), None) = (class, directive) {
                self.tokens.push(Tok {
                    start: begin,
                    end: self.pos,
                    class,
                });
            }
            if let Some(Directive::Message) = directive {
                // #error と #warning の, 行の終わりまでの本文
                self.message_text();
                directive = None;
            }
        }
    }

    /// `/* ... */` を読みます. `/**` で始まれば, 全体がドキュメントのコメント.
    ///
    /// 区切りは, Emacs に合わせます. 始まりは, `/*` と, 続く `*` (最後の `*` が `*/` の一部なら除く) と, 続く空白.
    /// 終わりは, `*/` と, その前の空白. 本文が空なら全体が区切り.
    fn block_comment(&mut self) {
        let start = self.pos;
        let doc = self.at(start + 2) == '*' && !matches!(self.at(start + 3), '/' | '*');
        let mut open_end = start + 2;
        while self.at(open_end) == '*' && self.at(open_end + 1) != '/' {
            open_end += 1;
        }
        open_end = self.skip_blanks(open_end);
        let mut close = open_end;
        while close < self.chars.len() && !(self.at(close) == '*' && self.at(close + 1) == '/') {
            close += 1;
        }
        let closed = close < self.chars.len();
        let end = if closed { close + 2 } else { close };
        self.pos = end;
        if doc {
            self.push(start, end, TokenKind::DocComment);
            return;
        }
        let mut body_end = close;
        while body_end > open_end && is_blank(self.at(body_end - 1)) {
            body_end -= 1;
        }
        if body_end <= open_end {
            // 本文が空 (空白だけ): 全体が区切り
            self.push(start, end, TokenKind::CommentDelimiter);
            return;
        }
        self.push(start, open_end, TokenKind::CommentDelimiter);
        self.push(open_end, body_end, TokenKind::Comment);
        self.push(body_end, end, TokenKind::CommentDelimiter);
    }

    /// `//` から, 行の終わりまで (`\` で続く行を含む) 読みます.
    fn line_comment(&mut self) {
        let start = self.pos;
        let mut i = start;
        while self.at(i) == '/' {
            i += 1;
        }
        let body_start = self.skip_blanks(i);
        let mut end = body_start;
        while end < self.chars.len() {
            match self.at(end) {
                '\n' => break,
                '\\' if self.at(end + 1) == '\n' => end += 2,
                _ => end += 1,
            }
        }
        self.pos = end;
        self.push(start, body_start, TokenKind::CommentDelimiter);
        self.push(body_start, end, TokenKind::Comment);
    }

    /// 文字列と文字定数 (`quote` で閉じる) を読みます. `\` の次の文字は, 読み飛ばす. 閉じないまま行が終われば, そこまで
    /// (その引用符は, 含めない).
    fn quoted(&mut self, quote: char) {
        let start = self.pos;
        let mut i = start + 1;
        let mut closed = false;
        while i < self.chars.len() {
            match self.at(i) {
                '\\' => i += 2,
                '\n' => break,
                c if c == quote => {
                    i += 1;
                    closed = true;
                    break;
                }
                _ => i += 1,
            }
        }
        self.pos = i.min(self.chars.len());
        // 閉じない文字列の, 始まりの引用符は, Emacs では警告の色 (文字列の色ではない)
        self.push(
            if closed { start } else { start + 1 },
            self.pos,
            TokenKind::String,
        );
    }

    /// `#` から, 指示の名前までを読みます.
    ///
    /// # Arguments
    ///
    /// * `line_begin` - 行の始まりの位置 (色は, 行頭の空白から付ける).
    ///
    /// # Returns
    ///
    /// 指示の種類 (`#` の次に名前が無ければ `None`).
    fn directive(&mut self, line_begin: usize) -> Option<Directive> {
        let start = self.pos;
        let name_start = self.skip_blanks(start + 1);
        let mut end = name_start;
        while is_word(self.at(end)) {
            end += 1;
        }
        if end == name_start {
            self.pos = start + 1;
            return None;
        }
        self.pos = end;
        self.push(line_begin, end, TokenKind::Preprocessor);
        let name: String = self.chars[name_start..end].iter().collect();
        Some(match name.as_str() {
            "include" | "include_next" | "import" => Directive::Include,
            "if" | "elif" => Directive::Condition,
            "error" | "warning" => Directive::Message,
            "define" => Directive::Define,
            _ => Directive::Other,
        })
    }

    /// `#include <...>` の `<...>` を, 文字列として読みます (行の中で閉じなければ, `<` だけ読み飛ばす).
    fn header_name(&mut self) {
        let start = self.pos;
        let mut i = start + 1;
        while i < self.chars.len() && !matches!(self.at(i), '>' | '\n') {
            i += 1;
        }
        if self.at(i) == '>' {
            self.pos = i + 1;
            self.push(start, self.pos, TokenKind::String);
        } else {
            self.pos = start + 1;
        }
    }

    /// `#error` と `#warning` の, 行の終わりまでの本文を, 文字列として読みます.
    fn message_text(&mut self) {
        let start = self.skip_blanks(self.pos);
        let mut end = start;
        while end < self.chars.len() && self.at(end) != '\n' {
            end += 1;
        }
        while end > start && matches!(self.at(end - 1), ' ' | '\t' | '\r') {
            end -= 1;
        }
        self.push(start, end, TokenKind::String);
        self.pos = end;
    }

    /// 生の文字列 `R"x(...)x"` の, `"` の位置から読みます. 色が付くのは, `(` から `)` まで (引用符と区切りの `x` は除く).
    /// 終わりが無ければ, `(` の次から本文の終わりまで.
    ///
    /// # Arguments
    ///
    /// * `quote` - 始まりの `"` の位置.
    ///
    /// # Returns
    ///
    /// 生の文字列だったか (区切りの書き方が正しくなければ偽. 普通の文字列として読む).
    fn raw_string(&mut self, quote: usize) -> bool {
        let mut open = quote + 1;
        while self.at(open) != '(' {
            // 区切りは 16 文字まで. 空白, 括弧, `\`, 引用符は使えない
            let c = self.at(open);
            if open - quote > 16
                || c == '\0'
                || c == ')'
                || c == '\\'
                || c == '"'
                || c.is_whitespace()
            {
                return false;
            }
            open += 1;
        }
        let end_mark: Vec<char> = std::iter::once(')')
            .chain(self.chars[quote + 1..open].iter().copied())
            .chain(std::iter::once('"'))
            .collect();
        let found = (open + 1..self.chars.len()).find(|&i| self.chars[i..].starts_with(&end_mark));
        match found {
            Some(close) => {
                self.push(open, close + 1, TokenKind::String);
                self.pos = close + end_mark.len();
            }
            None => {
                self.push(open + 1, self.chars.len(), TokenKind::String);
                self.pos = self.chars.len();
            }
        }
        true
    }

    /// 数値 (`0x1F`, `1.5e-3`, `10UL`) を読みます.
    fn number(&mut self) {
        let start = self.pos;
        let mut i = start;
        while i < self.chars.len() {
            let c = self.at(i);
            let exponent_sign = matches!(c, '+' | '-')
                && i > start
                && matches!(self.at(i - 1), 'e' | 'E' | 'p' | 'P');
            let separator = c == '\''
                && self.spec.digit_separators
                && i > start
                && is_word(self.at(i - 1))
                && is_word(self.at(i + 1));
            if is_word(c) || c == '.' || exponent_sign || separator {
                i += 1;
            } else {
                break;
            }
        }
        self.pos = i;
        self.push(start, i, TokenKind::Number);
    }

    /// 語を読んで, キーワード, 型, 定数ならその種類にします.
    ///
    /// 生の文字列だったときは, 真を返します (数値や文字列と同じく, 中身を見ない字句).
    ///
    /// `#if` と `#elif` の行の `defined` は, 指示の色です. Emacs は, `_` で区切った部分にも色を付けるので (`__off64_t_defined` の
    /// 終わりの `defined`), 同じにします.
    fn word(&mut self, directive: Option<Directive>) -> bool {
        let start = self.pos;
        let mut end = start;
        while is_word(self.at(end)) {
            end += 1;
        }
        self.pos = end;
        let word: String = self.chars[start..end].iter().collect();
        let raw_prefix = matches!(word.as_str(), "R" | "LR" | "uR" | "UR" | "u8R");
        if self.spec.raw_strings && raw_prefix && self.at(end) == '"' && self.raw_string(end) {
            return true;
        }
        if directive == Some(Directive::Condition) {
            let mut at = start;
            for part in word.split('_') {
                if part == "defined" {
                    self.push(at, at + part.chars().count(), TokenKind::Preprocessor);
                }
                at += part.chars().count() + 1;
            }
        }
        let kind = if self.spec.is_constant(&word) {
            Some(TokenKind::Constant)
        } else if self.spec.is_type(&word) {
            Some(TokenKind::Type)
        } else if self.spec.is_keyword(&word) {
            Some(TokenKind::Keyword)
        } else {
            None
        };
        if let Some(kind) = kind {
            self.push(start, end, kind);
        }
        false
    }

    /// `#define` の次の名前と, 関数のような形 (`F(a, b)`) の引数の名前を読みます.
    ///
    /// 名前が関数のような形 (名前の直後に `(`) なら関数の名前, そうでなければ変数の名前の色です (Emacs に合わせる).
    /// 名前がキーワードなら何もしません.
    fn define_names(&mut self) {
        let start = self.skip_blanks(self.pos);
        let mut end = start;
        while is_word(self.at(end)) {
            end += 1;
        }
        if !self.is_name(start, end) {
            return;
        }
        let function_like = self.at(end) == '(';
        self.pos = end;
        if !function_like {
            self.push(start, end, TokenKind::VariableName);
            return;
        }
        self.push(start, end, TokenKind::FunctionName);
        let mut i = end + 1;
        while !matches!(self.at(i), ')' | '\n' | '\0') {
            let from = i;
            while is_word(self.at(i)) {
                i += 1;
            }
            if self.is_name(from, i) {
                self.push(from, i, TokenKind::VariableName);
            }
            if i == from {
                i += 1;
            }
        }
        self.pos = i + usize::from(self.at(i) == ')');
    }

    /// `from` から `to` の前までが, 名前 (数字で始まらずキーワードでもない語) か.
    fn is_name(&self, from: usize, to: usize) -> bool {
        let word: String = self.chars[from..to].iter().collect();
        from < to && !self.at(from).is_ascii_digit() && !self.spec.is_keyword(&word)
    }
}

/// プリプロセッサの指示の種類.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Directive {
    /// `#include` など (`<...>` が文字列).
    Include,
    /// `#if` と `#elif` (`defined` が指示の色).
    Condition,
    /// `#error` と `#warning` (行の終わりまでが文字列).
    Message,
    /// `#define` (名前が変数か関数の名前の色).
    Define,
    /// それ以外.
    Other,
}
