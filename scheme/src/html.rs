//! HTML をテキストにします (`M-x eww` の表示. Emacs の shr に当たる).
//!
//! 木は作らず, タグと本文を順に読んで書きます. 閉じ忘れのあるページも読めます.

use std::sync::LazyLock;

use regex::Regex;
use unicode_width::UnicodeWidthStr;

/// URL の先頭のスキーム.
static SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z][a-zA-Z0-9+.-]*:").expect("valid regex"));

/// タグの属性.
static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#).expect("valid regex")
});

/// 行の始めに置かない文字.
const NO_LINE_START: &str = "、。，．」』）】！？";

/// 描画の結果.
#[derive(Debug, Default, PartialEq)]
pub struct Page {
    /// `<title>`.
    pub title: String,
    /// 本文.
    pub text: String,
    /// リンク (始まりと終わりの文字の位置と, URL).
    pub links: Vec<(usize, usize, String)>,
}

/// 相対 URL を, ページの URL (`base`) から解きます.
pub fn resolve(base: &str, href: &str) -> String {
    let href = href.trim();
    if SCHEME.is_match(href) {
        return href.to_string();
    }
    let without_fragment = base.split('#').next().unwrap_or(base);
    if href.starts_with('#') {
        return format!("{without_fragment}{href}");
    }
    let path = without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment);
    if href.starts_with('?') {
        return format!("{path}{href}");
    }
    let Some((scheme, rest)) = path.split_once("://") else {
        return href.to_string();
    };
    if let Some(network) = href.strip_prefix("//") {
        return format!("{scheme}://{network}");
    }
    let (authority, directory) = match rest.split_once('/') {
        Some((authority, directory)) => (authority, directory),
        None => (rest, ""),
    };
    let end = href.find(['?', '#']).unwrap_or(href.len());
    let (target, suffix) = href.split_at(end);
    let mut parts: Vec<&str> = Vec::new();
    if !target.starts_with('/') {
        parts.extend(directory.split('/'));
        parts.pop();
    }
    let segments: Vec<&str> = target.trim_start_matches('/').split('/').collect();
    for (i, segment) in segments.iter().enumerate() {
        let last = i + 1 == segments.len();
        match *segment {
            "." | ".." => {
                if *segment == ".." {
                    parts.pop();
                }
                if last {
                    parts.push("");
                }
            }
            _ => parts.push(segment),
        }
    }
    format!("{scheme}://{authority}/{}{suffix}", parts.join("/"))
}

/// 名前の文字参照.
fn named_entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "laquo" => '«',
        "raquo" => '»',
        "times" => '×',
        "divide" => '÷',
        "middot" => '·',
        "bull" => '•',
        "yen" => '¥',
        "euro" => '€',
        "pound" => '£',
        "cent" => '¢',
        "deg" => '°',
        "plusmn" => '±',
        "larr" => '←',
        "rarr" => '→',
        "uarr" => '↑',
        "darr" => '↓',
        _ => return None,
    })
}

/// 文字参照を文字にします. 知らないものは, そのまま.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let found = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[..end];
            let c = if let Some(number) = name.strip_prefix('#') {
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => number.parse(),
                };
                code.ok()
                    .and_then(char::from_u32)
                    .filter(|c| !c.is_control() || c.is_ascii_whitespace())
            } else {
                named_entity(name)
            };
            c.map(|c| (c, end))
        });
        match found {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

/// 書いている途中の状態.
#[derive(Default)]
struct Renderer {
    page: Page,
    base: String,
    width: usize,
    /// `page.text` の文字の数.
    length: usize,
    /// 今の行の表示の幅.
    column: usize,
    /// 次の語の前の空白の数.
    space: usize,
    /// 次の語の前の改行の数.
    breaks: usize,
    /// `<pre>` の深さ.
    pre: usize,
    /// 開いている要素と, それが足した字下げ.
    open: Vec<(String, usize)>,
    /// リストの番号 (`<ul>` は `None`).
    lists: Vec<Option<usize>>,
    /// 開いているリンク (URL と, 書いた範囲).
    link: Option<(String, Option<(usize, usize)>)>,
    in_title: bool,
    /// 行頭の記号を書いた直後の `length`.
    bullet_end: Option<usize>,
}

impl Renderer {
    fn indent(&self) -> usize {
        self.open.iter().map(|(_, n)| n).sum()
    }

    fn push(&mut self, text: &str) {
        self.page.text.push_str(text);
        self.length += text.chars().count();
        self.column += text.width();
    }

    fn newline(&mut self) {
        self.page.text.push('\n');
        self.length += 1;
        self.column = 0;
    }

    /// 少なくとも `count` 個の改行を, 次の語の前に入れます.
    fn block(&mut self, count: usize) {
        self.breaks = self.breaks.max(count);
        self.space = 0;
    }

    /// 改行できる単位を 1 つ書きます.
    fn unit(&mut self, unit: &str) {
        // 記号の直後の段落は, 同じ行に続ける
        if self.bullet_end == Some(self.length) {
            self.breaks = 0;
            self.space = 1;
        }
        if self.breaks > 0 {
            if self.length > 0 {
                let written = self
                    .page
                    .text
                    .chars()
                    .rev()
                    .take_while(|c| *c == '\n')
                    .count();
                for _ in written..self.breaks {
                    self.newline();
                }
            }
            self.breaks = 0;
            self.space = 0;
        } else if self.pre == 0
            && self.column > self.indent()
            && self.column + self.space + unit.width() > self.width
            && !unit.starts_with(|c| NO_LINE_START.contains(c))
        {
            self.newline();
            self.space = 0;
        }
        if self.column == 0 {
            let indent = " ".repeat(self.indent());
            self.push(&indent);
            if self.pre == 0 {
                self.space = 0;
            }
        }
        let space = " ".repeat(self.space);
        self.push(&space);
        self.space = 0;
        let start = self.length;
        self.push(&unit.replace('\u{a0}', " "));
        if let Some((_, range)) = &mut self.link {
            let first = range.map_or(start, |(first, _)| first);
            *range = Some((first, self.length));
        }
    }

    fn text(&mut self, raw: &str) {
        let text = decode(raw);
        if self.in_title {
            self.page.title.push_str(&text);
            return;
        }
        if self.pre > 0 {
            for (i, line) in text.split('\n').enumerate() {
                if i > 0 {
                    self.newline();
                }
                if !line.is_empty() {
                    self.unit(line);
                }
            }
            return;
        }
        let mut word = String::new();
        for c in text.chars() {
            let blank = c.is_ascii_whitespace();
            // 全角の文字は, 1 文字ごとに改行できる
            let wide = c.to_string().width() > 1;
            if (blank || wide) && !word.is_empty() {
                self.unit(&std::mem::take(&mut word));
            }
            if blank {
                self.space = self.space.max(1);
            } else if wide {
                self.unit(&c.to_string());
            } else {
                word.push(c);
            }
        }
        if !word.is_empty() {
            self.unit(&word);
        }
    }

    fn close_link(&mut self) {
        if let Some((url, Some((start, end)))) = self.link.take() {
            self.page.links.push((start, end, url));
        }
    }

    fn start(&mut self, name: &str, attributes: &str) {
        let attribute = |wanted: &str| {
            ATTRIBUTE
                .captures_iter(attributes)
                .find(|c| c[1].eq_ignore_ascii_case(wanted))
                .and_then(|c| c.get(2).or_else(|| c.get(3)).or_else(|| c.get(4)))
                .map(|value| decode(value.as_str()))
        };
        match name {
            "title" => self.in_title = true,
            "a" => {
                self.close_link();
                if let Some(href) = attribute("href") {
                    self.link = Some((resolve(&self.base, &href), None));
                }
            }
            "img" => {
                if let Some(alt) = attribute("alt") {
                    self.text(&alt.replace('&', "&amp;"));
                }
            }
            "br" => {
                if self.breaks > 0 {
                    self.breaks += 1;
                } else if self.column == 0 {
                    self.newline();
                } else {
                    self.block(1);
                }
            }
            "hr" => {
                self.block(1);
                let rule = "-".repeat(self.width.saturating_sub(self.indent()));
                self.unit(&rule);
                self.block(1);
            }
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table" => self.block(2),
            "pre" => {
                self.block(2);
                self.pre += 1;
            }
            "blockquote" => {
                self.block(2);
                self.open.push((name.to_string(), 4));
            }
            "ul" | "ol" => {
                self.block(if self.lists.is_empty() { 2 } else { 1 });
                self.lists.push((name == "ol").then_some(0));
                self.open.push((name.to_string(), 0));
            }
            "li" => {
                // 閉じていない前の項目を閉じる
                let item = self
                    .open
                    .iter()
                    .rposition(|(n, _)| matches!(n.as_str(), "li" | "ul" | "ol"));
                if let Some(at) = item.filter(|&at| self.open[at].0 == "li") {
                    self.open.truncate(at);
                }
                self.block(1);
                let bullet = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{n}")
                    }
                    _ => "*".to_string(),
                };
                self.unit(&bullet);
                self.bullet_end = Some(self.length);
                self.space = 1;
                self.open.push((name.to_string(), bullet.len() + 1));
            }
            "dd" => {
                self.block(1);
                self.open.push((name.to_string(), 4));
            }
            "td" | "th" => {
                if self.column > 0 {
                    self.space = 2;
                }
            }
            "div" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside"
            | "tr" | "dt" | "dl" | "form" | "figure" | "figcaption" => self.block(1),
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "title" => self.in_title = false,
            "a" => self.close_link(),
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table" => self.block(2),
            "pre" => {
                self.pre = self.pre.saturating_sub(1);
                self.block(2);
            }
            "div" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside"
            | "tr" | "li" | "dt" | "dd" | "dl" | "form" | "figure" | "figcaption"
            | "blockquote" | "ul" | "ol" => {
                if let Some(at) = self.open.iter().rposition(|(n, _)| n == name) {
                    self.open.truncate(at);
                }
                if matches!(name, "ul" | "ol") {
                    self.lists.pop();
                    self.block(if self.lists.is_empty() { 2 } else { 1 });
                } else {
                    self.block(if name == "blockquote" { 2 } else { 1 });
                }
            }
            _ => {}
        }
    }
}

/// タグの終わりの `>` の位置 (引用符の中の `>` は除く).
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut after_equal = false;
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '>' => return Some(i),
            None if after_equal && (c == '"' || c == '\'') => quote = Some(c),
            None => {}
        }
        if !c.is_ascii_whitespace() {
            after_equal = c == '=';
        }
    }
    None
}

/// HTML を, 幅 `width` のテキストにします. 相対リンクは `base` から解きます.
pub fn render(html: &str, base: &str, width: usize) -> Page {
    let mut renderer = Renderer {
        base: base.to_string(),
        width,
        ..Renderer::default()
    };
    let html = html.replace('\r', "");
    let mut rest = html.as_str();
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            renderer.text(rest);
            break;
        };
        renderer.text(&rest[..at]);
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let closing = rest.starts_with("</");
        let inner = &rest[if closing { 2 } else { 1 }..];
        if !inner.starts_with(|c: char| c.is_ascii_alphabetic() || c == '!' || c == '?') {
            renderer.text("<");
            rest = &rest[1..];
            continue;
        }
        let Some(end) = tag_end(inner) else {
            break;
        };
        let tag = &inner[..end];
        rest = &inner[end + 1..];
        let name_end = tag
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(tag.len());
        let name = tag[..name_end].to_ascii_lowercase();
        if closing {
            renderer.end(&name);
        } else if matches!(name.as_str(), "script" | "style" | "template" | "select") {
            // 中身は読み飛ばす
            let end = rest.match_indices("</").find(|(at, _)| {
                rest.as_bytes()
                    .get(at + 2..at + 2 + name.len())
                    .is_some_and(|tag| tag.eq_ignore_ascii_case(name.as_bytes()))
            });
            rest = end.map_or("", |(at, _)| &rest[at..]);
        } else {
            renderer.start(&name, &tag[name_end..]);
            // `<pre>` の直後の改行は, 本文にしない
            if name == "pre" {
                rest = rest.strip_prefix('\n').unwrap_or(rest);
            }
        }
    }
    renderer.close_link();
    let mut page = renderer.page;
    page.title = page.title.split_whitespace().collect::<Vec<_>>().join(" ");
    page
}
