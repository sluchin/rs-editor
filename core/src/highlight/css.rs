//! CSS のシンタックスハイライト. Emacs 30 の `css-mode` (`css-mode.el` の `css--font-lock-keywords`) の font-lock と, 同じ所に, 同じ色を付けます.
//!
//! 構文 (コメント `/* */`, 文字列 `"` `'`, `url(...)` の中) を先に読み, 次に規則を, Emacs と同じ順に当てます (`paint.rs`).
//! `font-lock-defaults` の大文字と小文字の区別は, しません (`css-font-lock-defaults` の 3 つ目が `t`).
//!
//! 色が付く所 (Emacs の face): `@media` などの at 規則と `!important` (builtin), セレクタ (function-name), プロパティ (keyword.
//! `-webkit-` などの独自のものは, 斜体の keyword), `--変数` (variable-name), コメント (comment), 文字列と `url(...)` の中 (string).
//!
//! 移していないもの: `css-fontify-colors` (`#ff0000` などの色を, その色の背景にする), 独自のプロパティの斜体.

use std::sync::OnceLock;

use regex::Regex;

use super::paint::{Fill, Painter};
use super::{Span, TokenKind};

/// 疑似クラス (`css-pseudo-class-ids`).
const PSEUDO_CLASSES: &[&str] = &[
    "active",
    "checked",
    "default",
    "disabled",
    "empty",
    "enabled",
    "first",
    "first-child",
    "first-of-type",
    "focus",
    "focus-within",
    "hover",
    "in-range",
    "indeterminate",
    "invalid",
    "lang",
    "last-child",
    "last-of-type",
    "left",
    "link",
    "not",
    "nth-child",
    "nth-last-child",
    "nth-last-of-type",
    "nth-of-type",
    "only-child",
    "only-of-type",
    "optional",
    "out-of-range",
    "read-only",
    "read-write",
    "required",
    "right",
    "root",
    "scope",
    "target",
    "valid",
    "visited",
];

/// 疑似要素 (`css-pseudo-element-ids`).
const PSEUDO_ELEMENTS: &[&str] = &["after", "before", "first-letter", "first-line", "selection"];

/// エスケープ (`css-escapes-re`).
const ESCAPE: &str = r"\\(?:[^\x00-\x1f\x7f]|[0-9a-fA-F]+[ \n\t\r\x0c]?)";

/// 空白 (構文が空白の文字).
const SPACE: &str = r"[ \t\n\r\x0c]";

/// `a|b|c` (長いものを先にする. `regexp-opt` は, 長いものを選ぶ).
fn alternatives(words: &[&str]) -> String {
    let mut words = words.to_vec();
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    words.join("|")
}

/// 使う正規表現.
struct Res {
    url: Regex,
    bang: Regex,
    at_rule: Regex,
    root: Regex,
    selector: Regex,
    variable: Regex,
    property: Regex,
}

/// 正規表現の表.
fn res() -> &'static Res {
    static RES: OnceLock<Res> = OnceLock::new();
    RES.get_or_init(|| {
        let nmchar = format!(r"(?:[-_\p{{Alphabetic}}\p{{N}}]|{ESCAPE})");
        let nmstart = format!(r"(?:\p{{Alphabetic}}|{ESCAPE})");
        let pseudo = alternatives(&[PSEUDO_CLASSES, PSEUDO_ELEMENTS].concat());
        let elements = alternatives(PSEUDO_ELEMENTS);
        // セレクタ 1 つ (`css--selector-regexp`)
        let atom = format!(
            r"(?:[-_%*#.>\p{{Alphabetic}}\p{{N}}]+(?:(?::(?:{pseudo})|::(?:{elements})))?(?:\[[^\]\n]+\])?(?:\([^)]+\))?|\[[^\]\n]+\]|::?[\p{{Alphabetic}}\p{{N}}]+(?:\([^)]+\))?)"
        );
        let re = |pattern: String| Regex::new(&format!("(?im){pattern}")).expect("正規表現が正しい");
        Res {
            url: re(r#"url(\()[ \t\n\r\x0c]*(?:\\.|[^()\x20\t\n\r\x0c'"])+[ \t\n\r\x0c]*(\))"#.to_string()),
            bang: re(format!(r"!{SPACE}*(important)")),
            at_rule: re(format!(r"@{nmchar}+")),
            root: re(r"^[ \t]*(:root)[\n \t]*\{".to_string()),
            selector: re(format!(
                r"^[ \t]*({atom}(?:[ \n\t,+~>]+{atom})*)[ \n\t]*\{{"
            )),
            // 前の文字 (`[\p{Alphabetic}\p{N}_\-@#.|]` でないこと) は, `variables` が確かめる
            variable: re(format!(r"--{nmchar}+")),
            property: re(format!(
                r"(?:[{{;]|^)[ \t]*((?:(?:[-_](?:khtml|moz|ms|o|webkit)-)|{nmstart}){nmchar}*){SPACE}*:"
            )),
        }
    })
}

/// 本文と, 文字ごとの種類.
struct Css<'a> {
    /// 本文.
    text: &'a str,
    /// 文字ごとの種類.
    p: Painter,
}

impl Css<'_> {
    /// `start` (行の始まりの位置) から, 構文を読んで, コメントと文字列と `url(...)` に, 種類を付けます.
    /// `reach` は, `start` の時点で, それまでに読んで確かめた一番先の位置です.
    ///
    /// # Returns
    ///
    /// 行の始まりの位置と, その時点までに読んで確かめた一番先の位置の組 (昇順. `start` を含む).
    /// `url(` は, 閉じる `)` が後ろの行にあっても当たるので, 当たらなかったときも, 読んだ所までを覚えます.
    fn syntax_from(&mut self, start: usize, reach: usize) -> Vec<(usize, usize)> {
        let n = self.p.chars.len();
        let res = res();
        let mut i = start;
        let mut reach = reach;
        let mut restarts = vec![(start, reach)];
        while i < n {
            if i > start && self.p.chars[i - 1] == '\n' {
                restarts.push((i, reach));
            }
            let c = self.p.chars[i];
            if c == '/' && self.p.at(i + 1) == '*' {
                let end = (i + 2..n)
                    .find(|&k| self.p.chars[k] == '*' && self.p.at(k + 1) == '/')
                    .map_or(n, |k| k + 2);
                self.p.kinds[i..end].fill(Some(TokenKind::Comment));
                i = end;
            } else if c == '"' || c == '\'' {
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
                let end = k.min(n);
                self.p.kinds[i..end].fill(Some(TokenKind::String));
                i = end;
            } else if let Some(seen) = self.url_reach(i) {
                reach = reach.max(seen);
                if let Some((open, close)) = self.url_at(res, i) {
                    // `url(` の `(` から `)` までが, 文字列 (括弧は, 後で消す)
                    self.p.kinds[open..close + 1].fill(Some(TokenKind::String));
                    i = close + 1;
                } else {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
        restarts
    }

    /// `i` から `url(` が始まるなら, `url(...)` の正規表現が `i` から読みうる, 一番先の位置 (その文字の次).
    /// 正規表現は, `(` と `)` と引用符のどれかの所までしか進めない (`\` の後の文字は, 飛ばす).
    fn url_reach(&self, i: usize) -> Option<usize> {
        let chars = &self.p.chars;
        let n = chars.len();
        if !(i + 4 <= n
            && chars[i..i + 4]
                .iter()
                .collect::<String>()
                .eq_ignore_ascii_case("url("))
        {
            return None;
        }
        let mut k = i + 4;
        while k < n {
            match chars[k] {
                '\\' if k + 1 < n && chars[k + 1] != '\n' => k += 2,
                '(' | ')' | '\'' | '"' => break,
                _ => k += 1,
            }
        }
        Some((k + 1).min(n))
    }

    /// `i` から `url(...)` が始まるなら, `(` と `)` の位置.
    fn url_at(&self, res: &Res, i: usize) -> Option<(usize, usize)> {
        let caps = res.url.captures_at(self.text, self.p.byte_of[i])?;
        let whole = caps.get(0)?;
        if self.p.char_of[whole.start()] != i {
            return None;
        }
        let open = caps.get(1)?;
        let close = caps.get(2)?;
        Some((self.p.char_of[open.start()], self.p.char_of[close.start()]))
    }

    /// 規則 1 つを, 本文の全体に当てます (括弧 `group` の範囲に, 色を付ける).
    fn apply(&mut self, re: &Regex, group: usize, kind: Option<TokenKind>, fill: Fill) {
        for caps in re.captures_iter(self.text) {
            if let Some(m) = caps.get(group) {
                self.p.paint(
                    self.p.char_of[m.start()],
                    self.p.char_of[m.end()],
                    kind,
                    fill,
                );
            }
        }
    }

    /// `--変数` に色を付けます. 前の文字が `[\p{Alphabetic}\p{N}_\-@#.|]` でないことは, 正規表現の外で確かめます
    /// (後読みで書くと, 大きな本文で遅く, バックトラックの上限を超えて失敗するため). 外れたら, 次の `-` から探し直します.
    fn variables(&mut self) {
        let text = self.text;
        let mut from = 0;
        while let Some(m) = res().variable.find_at(text, from) {
            let before = text[..m.start()].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || "_-@#.|".contains(c)) {
                from = m.start() + 1;
                continue;
            }
            self.p.paint(
                self.p.char_of[m.start()],
                self.p.char_of[m.end()],
                Some(TokenKind::VariableName),
                Fill::Whole,
            );
            from = m.end();
        }
    }

    /// 規則を, `css--font-lock-keywords` の並びで当てます.
    fn rules(&mut self) {
        use TokenKind::{Builtin, FunctionName, Keyword};
        let res = res();
        self.apply(&res.bang, 0, Some(Builtin), Fill::Whole);
        self.apply(&res.at_rule, 0, Some(Builtin), Fill::Whole);
        self.apply(&res.root, 1, Some(FunctionName), Fill::Gaps);
        self.apply(&res.selector, 1, Some(FunctionName), Fill::Gaps);
        self.variables();
        self.apply(&res.property, 1, Some(Keyword), Fill::Whole);
        // `url(...)` の括弧は, 文字列にしない
        self.apply(&res.url, 1, None, Fill::Over);
        self.apply(&res.url, 2, None, Fill::Over);
    }
}

/// 本文を字句に分けます.
///
/// # Arguments
///
/// * `text` - 本文.
///
/// # Returns
///
/// 範囲の並び (始まりの順. 重ならない. 行をまたがない. 続く同じ種類の範囲は, 1 つにする).
pub(super) fn tokenize(text: &str) -> Vec<Span> {
    tokenize_incremental(text, 0, None, None).0
}

/// 増分で再解析するための, 覚えておく結果 (構文 (コメントと文字列) の分だけ. 規則は, ほとんどが改行をまたいで
/// 当たりうる (`!{SPACE}*important` など. `SPACE` に改行を含む) ので, 覚えずに毎回全体に当て直す).
#[derive(Debug, Clone, Default)]
pub struct Incremental {
    /// 文字ごとの種類 (`Painter::kinds` と同じ).
    kinds: Vec<Option<TokenKind>>,
    /// 行の始まりの位置と, その時点までに読んで確かめた一番先の位置の組 (昇順. 0 を含む).
    safe_restarts: Vec<(usize, usize)>,
}

impl Incremental {
    /// `pos` 以前で, 一番後ろの, 安全に再開できる位置と, その時点までに読んだ一番先の位置
    /// (`pos` 以前まで読んだものに限る).
    fn restart_before(&self, pos: usize) -> (usize, usize) {
        let i = self
            .safe_restarts
            .partition_point(|&(p, reach)| p <= pos && reach <= pos);
        self.safe_restarts[..i].last().copied().unwrap_or((0, 0))
    }
}

/// 字句に分けます (増分). `tokenize_incremental` (`mod.rs`) と同じ決まりです.
pub(super) fn tokenize_incremental(
    text: &str,
    dirty_from: usize,
    previous: Option<Incremental>,
    ranges: Option<&[(usize, usize)]>,
) -> (Vec<Span>, Incremental) {
    let len = text.chars().count();
    let (resume, reach) = previous
        .as_ref()
        .map_or((0, 0), |inc| inc.restart_before(dirty_from.min(len)));
    let p = match &previous {
        Some(inc) => Painter::resumed(text, resume, &inc.kinds),
        None => Painter::new(text),
    };
    let mut css = Css { text, p };
    let new_restarts = css.syntax_from(resume, reach);
    let mut safe_restarts = match &previous {
        // `resume` は, 読み直しでもう一度覚える
        Some(inc) => {
            inc.safe_restarts[..inc.safe_restarts.partition_point(|&(p, _)| p < resume)].to_vec()
        }
        None => Vec::new(),
    };
    safe_restarts.extend(new_restarts);
    let stored = Incremental {
        kinds: css.p.kinds.clone(),
        safe_restarts,
    };
    match ranges {
        None => css.rules(),
        Some(ranges) => {
            for &(from, to) in ranges {
                let (text, p) = css.p.region(text, from, to);
                let mut region = Css { text, p };
                region.rules();
                css.p.kinds[from..to].copy_from_slice(&region.p.kinds);
            }
        }
    }
    (css.p.spans(), stored)
}
