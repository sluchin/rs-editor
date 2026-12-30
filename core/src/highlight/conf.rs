//! 設定ファイルのシンタックスハイライト. Emacs の `conf-unix-mode` (`.gitmodules` `.gitconfig`) と `conf-toml-mode`
//! (`.toml` `Cargo.lock`) の font-lock (`conf-mode.el`) と同じ所に, 同じ色を付けます.
//!
//! conf-mode は, 構文表 (コメントと文字列) と, 正規表現の並び (`conf-font-lock-keywords`, `conf-toml-font-lock-keywords`) で色を付けます.
//! ここでも同じ形です. まず, コメントと文字列を読み, 次に, 規則を上から順に, 本文の全体へ当てます.
//! 後の規則は, 先の規則が付けた色を上書きしません (`prepend` の規則だけは, 上書きします).
//!
//! 色の付く所 (Emacs の face): `[section]` の名前 (type), `name = ...` の名前 (variable-name), `name[index] = ...` の添え字 (constant),
//! `name {` の名前 (type. conf-unix-mode だけ), `false` と `true` (keyword. conf-toml-mode だけ), コメント (comment), 文字列 (string).

use std::sync::OnceLock;

use regex::Regex;

use super::paint::{Fill, Painter};
use super::{Span, TokenKind};

/// 設定ファイルの種類.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flavor {
    /// `conf-unix-mode`.
    Unix,
    /// `conf-toml-mode`.
    Toml,
}

/// 構文表の空白 (`\s-`) の正規表現.
const SPACE: &str = r"[ \t\x0c]";

/// 規則の 1 つ分の色 (番号の付いた部分式の, 種類と付け方).
type Groups = &'static [(usize, TokenKind, Fill)];

/// 規則 1 つ.
struct Rule {
    /// 正規表現.
    re: Regex,
    /// 色を付ける部分式.
    groups: Groups,
}

/// 規則を作ります.
fn rule(pattern: &str, groups: Groups) -> Rule {
    Rule {
        re: Regex::new(pattern).expect("正規表現が正しい"),
        groups,
    }
}

/// conf-unix-mode の, 1 行の中だけで決まる規則 (`conf-font-lock-keywords` の, 行をまたがない分).
fn unix_line_rules() -> &'static Vec<Rule> {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        vec![
            // [section] (変数の代入に見えるので, 先に)
            rule(r"(?m)^[ \t]*\[(.+)\]", &[(1, TokenKind::Type, Fill::Whole)]),
            // var=val と var[index]=val
            rule(
                r"(?m)^[ \t]*(.+?)(?:\[(.*?)\])?[ \t]*=",
                &[
                    (1, TokenKind::VariableName, Fill::Whole),
                    (2, TokenKind::Constant, Fill::Whole),
                ],
            ),
        ]
    })
}

/// conf-unix-mode の `name { ... }` の規則. `{` の前に, 改行をまたいでもよい空白が続くので,
/// 名前の行と `{` の行が離れうる (増分の再解析では, まだ本文の全体を読み直す).
fn unix_brace_rule() -> &'static Rule {
    static RULE: OnceLock<Rule> = OnceLock::new();
    RULE.get_or_init(|| {
        rule(
            r"(?m)^[ \t]*([^#=:\n]+?)[ \t\n]*\{[^{}]*?$",
            &[(1, TokenKind::Type, Fill::Over)],
        )
    })
}

/// conf-toml-mode の `var=val` の規則 (`conf-toml-font-lock-keywords`).
fn toml_assignment() -> &'static Rule {
    static RULE: OnceLock<Rule> = OnceLock::new();
    RULE.get_or_init(|| {
        rule(
            &format!(r"(?m)^{SPACE}*(.+?)(?:\[(.*?)\])?{SPACE}*="),
            &[
                (1, TokenKind::VariableName, Fill::Whole),
                (2, TokenKind::Constant, Fill::Whole),
            ],
        )
    })
}

/// TOML の, 行の頭の `[` の並び (`conf-toml-recognize-section` の `re-search-forward`).
fn toml_section_start() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!(r"(?m)^{SPACE}*\[+")).expect("正規表現が正しい"))
}

/// 文字列の終わりを探します (`\` は次の 1 文字を飛ばす).
///
/// # Arguments
///
/// * `chars` - 本文.
/// * `open` - 文字列の始まり (引用符) の位置.
///
/// # Returns
///
/// 閉じる引用符の次の位置. 閉じていなければ [`None`].
fn string_end(chars: &[char], open: usize) -> Option<usize> {
    let quote = chars[open];
    let mut i = open + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            c if c == quote => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// 行の終わり (改行の位置. 無ければ本文の長さ) を返します.
fn line_end(chars: &[char], from: usize) -> usize {
    chars[from.min(chars.len())..]
        .iter()
        .position(|&c| c == '\n')
        .map_or(chars.len(), |n| from + n)
}

/// `[` から, 対応する閉じ括弧の次の位置を探します (Emacs の `forward-list`. コメントは飛ばし, 文字列の中の括弧は数えない.
/// 括弧の種類は, 見比べない: `[a)` は, `)` で閉じる).
///
/// # Arguments
///
/// * `chars` - 本文.
/// * `open` - `[` の位置.
///
/// # Returns
///
/// 対応する括弧の次の位置. 閉じていなければ [`None`] (Emacs では `scan-error`).
fn forward_list(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < chars.len() {
        match chars[i] {
            '(' | '[' | '{' => {
                depth += 1;
                i += 1;
            }
            ')' | ']' | '}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            '"' | '\'' => i = string_end(chars, i)?,
            '#' => i = line_end(chars, i),
            '\\' => i += 2,
            _ => i += 1,
        }
    }
    None
}

/// 構文表で, 単語か記号の一部になる文字か (`\_<` と `\_>` の判定. conf-toml-mode の構文表).
fn symbol_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(
            c,
            '$' | '%' | '_' | '-' | '+' | '*' | '/' | '&' | '|' | '<' | '>' | '.'
        )
}

/// `start` (行の始まりの位置) から, コメントと文字列に色を付けます.
///
/// # Returns
///
/// 行の始まりの位置のうち, そこから読み直しても同じ結果になる位置 (昇順. `start` を含む).
/// 文字列は閉じなければ本文の終わりまで続くので, その間の行の始まりは含みません.
fn syntax_from(painter: &mut Painter, start: usize) -> Vec<usize> {
    let n = painter.chars.len();
    let mut i = start;
    let mut restarts = vec![start];
    while i < n {
        if i > start && painter.chars[i - 1] == '\n' {
            restarts.push(i);
        }
        match painter.chars[i] {
            '\\' => i += 2,
            '#' => {
                let end = line_end(&painter.chars, i);
                painter.paint(i, end, Some(TokenKind::Comment), Fill::Over);
                i = end;
            }
            '"' | '\'' => {
                let end = string_end(&painter.chars, i).unwrap_or(n);
                painter.paint(i, end, Some(TokenKind::String), Fill::Over);
                i = end;
            }
            _ => i += 1,
        }
    }
    restarts
}

/// 規則を, 本文の全体へ当てます.
fn apply(painter: &mut Painter, rule: &Rule, text: &str) {
    apply_from(painter, rule, text, 0);
}

/// 規則を, `resume` (文字の位置) より先の本文へ当てます. 1 行の中だけで決まる規則だけに使えます
/// (`(?m)` の `^` と `$` は, 文字の位置が `resume` からでも, 正しく行の境目に合うため).
fn apply_from(painter: &mut Painter, rule: &Rule, text: &str, resume: usize) {
    let byte_start = painter.byte_of[resume];
    for caps in rule.re.captures_iter(&text[byte_start..]) {
        for &(group, kind, fill) in rule.groups {
            if let Some(m) = caps.get(group) {
                let (from, to) = (
                    painter.char_of[byte_start + m.start()],
                    painter.char_of[byte_start + m.end()],
                );
                painter.paint(from, to, Some(kind), fill);
            }
        }
    }
}

/// `[section]` の名前に色を付けます (`conf-toml-recognize-section`).
///
/// 行の頭の `[` の並びの後ろから, 最後の `[` に対応する `]` の前まで. 括弧が閉じていなければ, 行の終わりまで.
/// その中に `,` があれば配列と見なし, Emacs と同じく, そこで探すのをやめる (後ろの section には, 色を付けない).
fn toml_sections(painter: &mut Painter, text: &str) {
    let regex = toml_section_start();
    let mut from = 0;
    while let Some(m) = regex.find_at(text, from) {
        let start = painter.char_of[m.end()];
        let open = start - 1;
        let (end, next) = match forward_list(&painter.chars, open) {
            Some(after) => (after - 1, after),
            None => {
                let eol = line_end(&painter.chars, open);
                (eol, eol)
            }
        };
        if painter.chars[start..end].contains(&',') {
            return;
        }
        painter.paint(start, end, Some(TokenKind::Type), Fill::Over);
        from = painter.byte_of[next.max(start)];
    }
}

/// `false` と `true` に色を付けます (`\_<false\|true\_>`. 選択は `\_<false` と `true\_>`). `from` より先だけ.
fn toml_booleans(painter: &mut Painter, from: usize) {
    let chars = painter.chars.clone();
    let n = chars.len();
    let starts = |i: usize, word: &str| {
        word.chars()
            .enumerate()
            .all(|(k, c)| chars.get(i + k) == Some(&c))
    };
    let mut i = from;
    while i < n {
        let symbol_start = i == 0 || !symbol_char(chars[i - 1]);
        let len = if symbol_start && starts(i, "false") {
            5
        } else if starts(i, "true") && !chars.get(i + 4).is_some_and(|&c| symbol_char(c)) {
            4
        } else {
            i += 1;
            continue;
        };
        painter.paint(i, i + len, Some(TokenKind::Keyword), Fill::Whole);
        i += len;
    }
}

/// 字句に分けます.
///
/// # Arguments
///
/// * `flavor` - 設定ファイルの種類.
/// * `text` - 本文.
///
/// # Returns
///
/// 範囲の並び (始まりの順. 重ならない. 行をまたがない. 続く同じ種類の範囲は, 1 つにする).
pub(super) fn tokenize(flavor: Flavor, text: &str) -> Vec<Span> {
    tokenize_incremental(flavor, text, 0, None, None).0
}

/// 増分で, 次回のために覚えられる規則 (1 行の中だけで決まり, 行をまたぐ規則の塗り方に左右されない分)
/// を, `resume` より先だけに当てます.
///
/// Unix は, 行をまたぐ規則 (`unix_brace_rule`) が最後に当たるので, 行の中だけの規則は, その塗り方に
/// 左右されません. TOML は, 行をまたぐ `toml_sections` が先に当たり, `toml_assignment` と
/// `toml_booleans` の `Fill::Whole` が, その塗り方 (本文の離れた所の書き換えでも変わりうる) に
/// 左右されるので, 覚えられる規則がありません (`paint_remaining_rules` で, 毎回全体を読み直します).
fn paint_incremental_rules(flavor: Flavor, painter: &mut Painter, text: &str, resume: usize) {
    if flavor == Flavor::Unix {
        for rule in unix_line_rules() {
            apply_from(painter, rule, text, resume);
        }
    }
}

/// 行をまたぐ規則 (と, それに塗り方が左右される規則) を, 本文の全体に当てます.
/// 増分では, 次回のために覚えません (`paint_incremental_rules` の結果の上に, 毎回新しく当て直します).
fn paint_remaining_rules(flavor: Flavor, painter: &mut Painter, text: &str) {
    match flavor {
        Flavor::Unix => apply(painter, unix_brace_rule(), text),
        Flavor::Toml => {
            toml_sections(painter, text);
            apply(painter, toml_assignment(), text);
            toml_booleans(painter, 0);
        }
    }
}

/// 増分で再解析するための, 覚えておく結果 (`paint_incremental_rules` までの色. 行をまたぐ規則は含みません).
#[derive(Debug, Clone, Default)]
pub struct Incremental {
    /// 文字ごとの種類 (`Painter::kinds` と同じ).
    kinds: Vec<Option<TokenKind>>,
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
    let mut painter = match &previous {
        Some(inc) => Painter::resumed(text, resume, &inc.kinds),
        None => Painter::new(text),
    };
    let new_restarts = syntax_from(&mut painter, resume);
    paint_incremental_rules(flavor, &mut painter, text, resume);
    let mut safe_restarts = match &previous {
        // `resume` は, 読み直しでもう一度覚える
        Some(inc) => {
            inc.safe_restarts[..inc.safe_restarts.partition_point(|&p| p < resume)].to_vec()
        }
        None => Vec::new(),
    };
    safe_restarts.extend(new_restarts);
    let stored = Incremental {
        kinds: painter.kinds.clone(),
        safe_restarts,
    };
    match ranges {
        None => paint_remaining_rules(flavor, &mut painter, text),
        Some(ranges) => {
            for &(from, to) in ranges {
                let (region, mut sub) = painter.region(text, from, to);
                paint_remaining_rules(flavor, &mut sub, region);
                painter.kinds[from..to].copy_from_slice(&sub.kinds);
            }
        }
    }
    (painter.spans(), stored)
}
