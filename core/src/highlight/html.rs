//! HTML のシンタックスハイライト. Emacs 30 の `mhtml-mode` (`sgml-mode.el` の font-lock と, `mhtml-mode.el` の `<script>` と `<style>`) と, 同じ所に, 同じ色を付けます.
//!
//! 本文を, 3 つに分けて読みます.
//!
//! - HTML の部分: コメント `<!-- -->` と, タグの中の文字列 (`"` `'`) を先に読み, 次に, `sgml-font-lock-keywords-2` の規則を当てます.
//!   タグの外の引用符は, 文字列にしません (`sgml-font-lock-syntactic-face`).
//! - `<script ...>` から `</script>` の前まで: JavaScript (`js.rs`. `js-mode` の font-lock).
//! - `<style ...>` から `</style>` の前まで: CSS (`css.rs`. `css-mode` の font-lock).
//!
//! 色が付く所 (Emacs の face): `<!DOCTYPE` (keyword), タグの名前 (function-name. `svg:rect` の `svg` は builtin), 属性の名前 (variable-name),
//! `&amp;` などの実体 (variable-name), コメント (comment), タグの中の文字列 (string).
//!
//! 移していないもの: `<h1>` や `<b>` などの中の文字の, 太字と斜体と下線 (`sgml-tag-face-alist`. 色ではない).

use std::sync::OnceLock;

use regex::Regex;

use super::paint::{Fill, Painter};
use super::{css, js, Span, TokenKind};

/// 名前空間 (`sgml-namespace-re`).
const NAMESPACE: &str = r"[_\p{Alphabetic}][-_.\p{Alphabetic}\p{N}]*";

/// 名前 (`sgml-name-re`).
const NAME: &str = r"[_:\p{Alphabetic}][-_.:\p{Alphabetic}\p{N}]*";

/// `<script>` と `<style>` の中の言語.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Embedded {
    /// JavaScript.
    Js,
    /// CSS.
    Css,
}

/// 使う正規表現.
struct Res {
    declaration: Regex,
    tag: Regex,
    attribute: Regex,
    entity: Regex,
    comment_end: Regex,
}

/// 正規表現の表.
fn res() -> &'static Res {
    static RES: OnceLock<Res> = OnceLock::new();
    RES.get_or_init(|| {
        let re =
            |pattern: String| Regex::new(&format!("(?im){pattern}")).expect("正規表現が正しい");
        Res {
            declaration: re(format!(r"<([!?]{NAME})")),
            tag: re(format!(r"</?({NAMESPACE})(?::({NAME}))?")),
            attribute: re(format!(r#"(?:^|[ \t])({NAMESPACE})(?::({NAME}))?=["']"#)),
            entity: re(format!(r"[&%]{NAME};?")),
            comment_end: re(r"--[ \t\n]*>".to_string()),
        }
    })
}

/// `<script>` か `<style>` の中の範囲.
#[derive(Debug, Clone, Copy)]
struct Region {
    /// 始まり.
    start: usize,
    /// 終わり (閉じタグの前).
    end: usize,
    /// 言語.
    language: Embedded,
    /// 始まりでの, 括弧の深さ.
    depth: usize,
}

/// 本文と, 文字ごとの種類.
struct Html<'a> {
    /// 本文.
    text: &'a str,
    /// 文字ごとの種類.
    p: Painter,
    /// `<script>` と `<style>` の中.
    embedded: Vec<Region>,
    /// コメントや `<script>` の閉じタグなどを探して, ここまでは読んだという, 一番先の位置.
    reach: usize,
}

impl Html<'_> {
    /// `i` から, `word` で始まるか (大文字と小文字は区別しない).
    fn starts_with(&self, i: usize, word: &str) -> bool {
        word.chars()
            .enumerate()
            .all(|(k, c)| self.p.at(i + k).to_ascii_lowercase() == c)
    }

    /// `from` から後ろで, `word` が最初に始まる位置 (大文字と小文字は区別しない).
    fn find(&self, from: usize, word: &str) -> Option<usize> {
        (from..self.p.chars.len()).find(|&i| self.starts_with(i, word))
    }

    /// 本文を読んで, コメントと, タグの中の文字列に, 種類を付けます. `<script>` と `<style>` の中を, 控えます.
    /// `start` (行の始まりの位置) から, `depth` (そこでのタグの深さ) で, 本文を読み直します.
    /// `reach` は, `start` の時点で, それまでに読んで確かめた一番先の位置です.
    ///
    /// # Returns
    ///
    /// 行の始まりの位置, そこでの深さ, その時点までに読んだ一番先の位置 (`reach`) の組 (昇順. `start` を含む).
    /// 深さが要るのは, `<` と `>` の数が対応しない入力でも, 本文の先頭からと同じ深さで, 正しく再開するためです.
    /// `reach` が要るのは, コメントや `<script>` の閉じタグを, ずっと先まで探すことがあるためです
    /// (その間の本文が書き換わると, 探す結果も変わりうるので, `reach` より手前の位置からしか再開できません).
    fn syntax_from(
        &mut self,
        start: usize,
        depth: usize,
        reach: usize,
    ) -> Vec<(usize, usize, usize)> {
        let n = self.p.chars.len();
        let res = res();
        let mut depth = depth;
        let mut i = start;
        self.reach = reach;
        let mut restarts = vec![(start, depth, self.reach)];
        while i < n {
            if i > start && self.p.chars[i - 1] == '\n' {
                restarts.push((i, depth, self.reach));
            }
            let c = self.p.chars[i];
            if c == '<' && self.starts_with(i, "<!--") {
                // コメント. `<!-->` は閉じない
                let end = res
                    .comment_end
                    .find_at(self.text, self.p.byte_of[i + 4])
                    .map_or(n, |m| self.p.char_of[m.end()]);
                self.reach = self.reach.max(end);
                self.p.kinds[i..end].fill(Some(TokenKind::Comment));
                i = end;
            } else if c == '<' && matches!(self.p.at(i + 1), '!' | '?') {
                // `<!DOCTYPE ...>` と `<?xml ...?>` と `<![CDATA[ ... ]]>` は, 閉じるまで, 文字列と同じに読む (タグの中にあるときだけ, 色が付く)
                let terminator = if self.starts_with(i, "<![cdata[") {
                    "]]>"
                } else {
                    ">"
                };
                let end = self
                    .find(i + 2, terminator)
                    .map_or(n, |k| k + terminator.chars().count());
                self.reach = self.reach.max(end);
                if depth > 0 {
                    self.p.kinds[i..end].fill(Some(TokenKind::String));
                }
                i = end;
            } else if c == '<' && (self.starts_with(i, "<script") || self.starts_with(i, "<style"))
            {
                i = self.embedded_element(i, &mut depth);
            } else if c == '<' {
                depth += 1;
                i += 1;
            } else if c == '>' {
                depth = depth.saturating_sub(1);
                i += 1;
            } else if depth > 0 && (c == '"' || c == '\'') {
                let end = (i + 1..n)
                    .find(|&k| self.p.chars[k] == c)
                    .map_or(n, |k| k + 1);
                self.reach = self.reach.max(end);
                self.p.kinds[i..end].fill(Some(TokenKind::String));
                i = end;
            } else {
                i += 1;
            }
        }
        restarts
    }

    /// `i` から始まる `<script ...>` か `<style ...>` を読みます. 開始タグが 1 行で閉じていなければ, 普通の `<` と同じにします.
    ///
    /// # Returns
    ///
    /// 次に読む位置 (閉じたタグの前. 閉じタグが無ければ, 本文の終わり).
    fn embedded_element(&mut self, i: usize, depth: &mut usize) -> usize {
        let script = self.starts_with(i, "<script");
        let name_len = if script { 7 } else { 6 };
        let n = self.p.chars.len();
        // `<script.*?>`: 同じ行の, 最初の `>`
        let Some(close) = (i + name_len..n)
            .take_while(|&k| self.p.chars[k] != '\n')
            .find(|&k| self.p.chars[k] == '>')
        else {
            *depth += 1;
            return i + 1;
        };
        // 開始タグの中の文字列
        let mut k = i + name_len;
        while k < close {
            let c = self.p.chars[k];
            if c == '"' || c == '\'' {
                let end = (k + 1..close)
                    .find(|&m| self.p.chars[m] == c)
                    .map_or(close + 1, |m| m + 1);
                self.p.kinds[k..end].fill(Some(TokenKind::String));
                k = end;
            } else {
                k += 1;
            }
        }
        let end_tag = if script { "</script>" } else { "</style>" };
        let found = self.find(close + 1, end_tag);
        let end = found.unwrap_or(n);
        // 閉じタグが見つかったときは, その文字自体を読んで確かめた分も, 読んだことにする
        self.reach = self
            .reach
            .max(found.map_or(n, |k| k + end_tag.chars().count()));
        self.embedded.push(Region {
            start: close + 1,
            end,
            language: if script { Embedded::Js } else { Embedded::Css },
            depth: *depth,
        });
        end
    }

    /// 文字の範囲 `from..to` を含む行の, 前の行の改行から `to` までを返します (JavaScript と CSS の解析に渡す).
    /// 範囲の前の文字は, 無害な文字に置き換えます (改行は残す). 名前にも空白にも引用符にもならないので,
    /// 範囲の前の文字を, 正規表現が, 見る形が, Emacs と同じになります. 前の行は, 解析に関係しないので, 渡しません.
    ///
    /// 返すのは, 本文と, その先頭の位置 (全体の文字の位置).
    fn masked(&self, from: usize, to: usize) -> (String, usize) {
        let line = self.p.chars[..from]
            .iter()
            .rposition(|&c| c == '\n')
            .map_or(0, |k| k + 1);
        let origin = line.saturating_sub(1);
        let text = self.p.chars[origin..to]
            .iter()
            .enumerate()
            .map(|(k, &c)| {
                if origin + k < from && c != '\n' {
                    '\u{1}'
                } else {
                    c
                }
            })
            .collect();
        (text, origin)
    }

    /// HTML の部分 `from..to` に, 規則を当てます (`sgml-font-lock-keywords-2`).
    fn rules(&mut self, from: usize, to: usize) {
        use TokenKind::{Builtin, FunctionName, Keyword, VariableName};
        let res = res();
        let text = &self.text[..self.p.byte_of[to]];
        let start = self.p.byte_of[from];
        let mut pos = start;
        while let Some(caps) = res.declaration.captures_at(text, pos) {
            let m = caps.get(1).expect("括弧 1 がある");
            self.paint(m.start(), m.end(), Keyword);
            pos = caps.get(0).expect("全体がある").end();
        }
        pos = start;
        while let Some(caps) = res.tag.captures_at(text, pos) {
            let first = caps.get(1).expect("括弧 1 がある");
            let kind = if caps.get(2).is_some() {
                Builtin
            } else {
                FunctionName
            };
            self.paint(first.start(), first.end(), kind);
            if let Some(second) = caps.get(2) {
                self.paint(second.start(), second.end(), FunctionName);
            }
            pos = caps.get(0).expect("全体がある").end();
        }
        pos = start;
        while let Some(caps) = res.attribute.captures_at(text, pos) {
            let first = caps.get(1).expect("括弧 1 がある");
            let kind = if caps.get(2).is_some() {
                Builtin
            } else {
                VariableName
            };
            self.paint(first.start(), first.end(), kind);
            if let Some(second) = caps.get(2) {
                self.paint(second.start(), second.end(), VariableName);
            }
            pos = caps.get(0).expect("全体がある").end();
        }
        pos = start;
        while let Some(m) = res.entity.find_at(text, pos) {
            self.paint(m.start(), m.end(), VariableName);
            pos = m.end();
        }
    }

    /// バイトの範囲に, 種類を付けます (色が付いていない所だけ).
    fn paint(&mut self, from: usize, to: usize, kind: TokenKind) {
        self.p.paint(
            self.p.char_of[from],
            self.p.char_of[to],
            Some(kind),
            Fill::Whole,
        );
    }

    /// 埋め込みの言語の解析を, 範囲 `from..to` について行います (範囲の前は, 無害な文字にして, 見ない).
    fn tokenize_embedded(&self, language: Embedded, from: usize, to: usize) -> Vec<Span> {
        let (masked, origin) = self.masked(from, to);
        let spans = match language {
            Embedded::Js => js::tokenize(js::Flavor::Js, &masked),
            Embedded::Css => css::tokenize(&masked),
        };
        spans
            .into_iter()
            .map(|s| Span {
                start: s.start + origin,
                end: s.end + origin,
                kind: s.kind,
            })
            .collect()
    }

    /// 埋め込みの言語の部分 `from..to` (`<script>` と `<style>` の中の行) に, その言語の色を付けます.
    fn embedded_spans(&mut self, language: Embedded, from: usize, to: usize) {
        for span in self.tokenize_embedded(language, from, to) {
            self.p
                .paint(span.start, span.end, Some(span.kind), Fill::Over);
        }
    }

    /// HTML の部分 `from..to` に, 埋め込みの言語の部分が, はみ出しているとき (開始タグと同じ行の, 中身), その部分のコメントと, 括弧の中の文字列に色を付けます.
    /// HTML の `sgml-font-lock-syntactic-face` は, 構文が決めるコメントと, 括弧の中の文字列にだけ色を付けるため, ほかは付きません.
    fn embedded_syntax(&mut self, from: usize, to: usize) {
        let regions: Vec<Region> = self
            .embedded
            .iter()
            .copied()
            .filter(|r| r.start >= from && r.start < to)
            .collect();
        for region in regions {
            let end = region.end.min(to);
            let spans = self.tokenize_embedded(region.language, region.start, end);
            let mut depth = region.depth;
            let mut i = region.start;
            // 範囲は, 始まりの順で, 重ならない. 位置を進めながら, 順に見る
            let mut next = 0;
            while i < end {
                while next < spans.len() && spans[next].end <= i {
                    next += 1;
                }
                let found = spans.get(next).filter(|s| s.start <= i);
                match found.map(|s| (s.kind, s.end)) {
                    Some((TokenKind::Comment | TokenKind::DocComment, stop)) => {
                        self.p.paint(i, stop, Some(TokenKind::Comment), Fill::Over);
                        i = stop;
                    }
                    Some((TokenKind::String, stop)) => {
                        if depth > 0 {
                            self.p.paint(i, stop, Some(TokenKind::String), Fill::Over);
                        }
                        i = stop;
                    }
                    _ => {
                        match self.p.chars[i] {
                            '(' | '[' | '{' => depth += 1,
                            ')' | ']' | '}' => depth = depth.saturating_sub(1),
                            _ => {}
                        }
                        i += 1;
                    }
                }
            }
        }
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

/// 増分で再解析するための, 覚えておく結果 (構文 (コメント, タグの中の文字列, `<script>` と `<style>` の範囲)
/// の分だけ. タグや属性などの規則は, 本文の全体に塗るたびに読み直すので, 覚えません).
#[derive(Debug, Clone, Default)]
pub struct Incremental {
    /// 文字ごとの種類 (`Painter::kinds` と同じ. `syntax_from` の直後, 規則を当てる前の状態).
    kinds: Vec<Option<TokenKind>>,
    /// `<script>` と `<style>` の範囲 (`Html::embedded` と同じ).
    embedded: Vec<Region>,
    /// 行の始まりの位置, そこでの深さ, その時点までの `reach` の組のうち, そこから読み直しても
    /// 同じ結果になるもの (昇順. 0 を含む).
    safe_restarts: Vec<(usize, usize, usize)>,
}

impl Incremental {
    /// `pos` 以前で, 一番後ろの, 安全に再開できる位置と, そこでの深さと `reach` (`reach` も `pos` 以前であること).
    fn restart_before(&self, pos: usize) -> (usize, usize, usize) {
        let i = self
            .safe_restarts
            .partition_point(|&(p, _, reach)| p <= pos && reach <= pos);
        self.safe_restarts[..i].last().copied().unwrap_or((0, 0, 0))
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
    let (resume, depth, reach) = previous
        .as_ref()
        .map_or((0, 0, 0), |inc| inc.restart_before(dirty_from.min(len)));
    let p = match &previous {
        Some(inc) => Painter::resumed(text, resume, &inc.kinds),
        None => Painter::new(text),
    };
    // `reach` が `resume` より手前の範囲だけ, 安全に使い回せる (閉じタグなどを, その先まで探していないこと)
    let embedded = match &previous {
        Some(inc) => inc
            .embedded
            .iter()
            .copied()
            .filter(|r| r.end <= resume)
            .collect(),
        None => Vec::new(),
    };
    let mut html = Html {
        text,
        p,
        embedded,
        reach: 0,
    };
    let new_restarts = html.syntax_from(resume, depth, reach);
    let mut safe_restarts = match &previous {
        // `resume` は, 読み直しでもう一度覚える
        Some(inc) => {
            inc.safe_restarts[..inc.safe_restarts.partition_point(|&(p, _, _)| p < resume)].to_vec()
        }
        None => Vec::new(),
    };
    safe_restarts.extend(new_restarts);
    let stored = Incremental {
        kinds: html.p.kinds.clone(),
        embedded: html.embedded.clone(),
        safe_restarts,
    };
    let n = html.p.chars.len();
    let ranges = ranges.map_or_else(|| vec![(0, n)], <[_]>::to_vec);
    // `mhtml--submode-fontify-region`: 言語ごとの部分を, 行の単位で (部分の終わりは, 次の行の始めまで広げる), 順に塗る
    let mut at = 0;
    while at < n {
        let inside = html
            .embedded
            .iter()
            .find(|r| r.start <= at && at < r.end)
            .copied();
        let mut end = match inside {
            Some(region) => region.end,
            None => html
                .embedded
                .iter()
                .map(|r| r.start)
                .find(|&start| start > at)
                .unwrap_or(n),
        };
        if end < n && html.p.chars[end - 1] != '\n' {
            end = (end..n)
                .find(|&k| html.p.chars[k] == '\n')
                .map_or(n, |k| k + 1);
        }
        // 規則は, 範囲 (`ranges`) と重なる所だけに当てる. 埋め込みの言語は, 範囲の前から続くコメントなどを
        // 正しく読むため, 範囲と重なれば, 部分の全体を読む
        let overlaps = ranges.iter().map(|&(from, to)| (at.max(from), end.min(to)));
        match inside {
            Some(region) => {
                if overlaps.clone().any(|(from, to)| from < to) {
                    html.embedded_spans(region.language, at, end);
                }
            }
            None => {
                for (from, to) in overlaps.filter(|(from, to)| from < to) {
                    html.embedded_syntax(from, to);
                    html.rules(from, to);
                }
            }
        }
        at = end;
    }
    (html.p.spans(), stored)
}
