//! ウィンドウの見えている行: 一番上の行を決め, バッファの行を, 隠した文字と表示の置き換えを済ませて,
//! 窓の幅で折り返した画面の行 (マス) にします. 端末 (TUI) と画面のアプリで共通です.

use std::ops::Range;

use crate::buffer::{Buffer, TAB_WIDTH};
use crate::editor::Editor;
use crate::highlight::TokenKind;
use crate::scheme::builtins::char_width;

/// 画面の出し方の設定 (Lisp の `truncate-lines` と `selective-display`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Display {
    /// 真なら, 長い行を折り返さず窓の端で切る.
    pub truncate_lines: bool,
    /// 数 N なら, N 桁以上字下げした行を出さない.
    pub selective_display: Option<usize>,
    /// 真なら, 空白, タブ, 改行に印を付ける (`whitespace-mode`. 窓のバッファごと).
    pub whitespace: bool,
    /// 真なら, 語の切れ目で折り返す (`visual-line-mode`).
    pub word_wrap: bool,
}

/// バッファだけの出し方の設定 (Emacs のバッファローカルな `truncate-lines` と `selective-display`).
/// `None` は, 全体の設定のまま.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LocalDisplay {
    /// 長い行を切るか.
    pub truncate_lines: Option<bool>,
    /// 字下げした行を出さない桁 (`Some(None)` は, このバッファでは全て出す).
    pub selective_display: Option<Option<usize>>,
}

impl Display {
    /// `buffer` を出すときの設定 (バッファだけの設定があれば, そちら).
    pub fn for_buffer(self, buffer: &Buffer) -> Display {
        let local = buffer.local_display();
        Display {
            truncate_lines: local.truncate_lines.unwrap_or(self.truncate_lines),
            selective_display: local.selective_display.unwrap_or(self.selective_display),
            ..self
        }
    }

    /// `buffer` を出す窓の設定: バッファだけの設定と, `whitespace-mode`, `visual-line-mode` を合わせる.
    /// `visual-line-mode` では, 行を切らずに折り返す.
    pub fn for_window(self, editor: &Editor, buffer: &Buffer) -> Display {
        let mode =
            |name: &str| editor.global_mode(name) || buffer.minor_modes().iter().any(|m| m == name);
        let local = self.for_buffer(buffer);
        let word_wrap = mode("visual-line");
        Display {
            whitespace: mode("whitespace"),
            word_wrap,
            truncate_lines: local.truncate_lines && !word_wrap,
            ..local
        }
    }
}

/// 文字を画面のマスにします (タブは桁に合わせて空白に, 制御文字は `^X` に, 幅の広い文字は 2 マスにする).
///
/// # Arguments
///
/// * `c` - 文字.
/// * `column` - この文字の前の桁.
fn cells_of(c: char, column: usize) -> Vec<char> {
    if c == '\t' {
        return vec![' '; (column / TAB_WIDTH + 1) * TAB_WIDTH - column];
    }
    if c.is_control() {
        let shown = if c == '\x7f' {
            '?'
        } else {
            char::from_u32(c as u32 + 64).unwrap_or('?')
        };
        return vec!['^', shown];
    }
    if char_width(c) == 2 {
        return vec![c, '\0'];
    }
    vec![c]
}

/// [`cells_of`] のマスの数.
fn cell_count(c: char, column: usize) -> usize {
    match c {
        '\t' => (column / TAB_WIDTH + 1) * TAB_WIDTH - column,
        ' '..='~' => 1,
        _ if c.is_control() => 2,
        _ => char_width(c).max(1),
    }
}

/// 行を窓の幅で折り返すときの, 2 行目以降の始めの文字の位置を返します.
///
/// `word` なら, 語の切れ目 (空白とタブの後) で折り返し, 切れ目の無い長い語は文字で折り返します.
pub fn wrap_starts(line: &str, width: usize, word: bool) -> Vec<usize> {
    let mut starts = Vec::new();
    // 今の画面の行の始めの文字, 使ったマス, 最後の空白の次の文字
    let (mut start, mut used, mut column, mut space) = (0, 0, 0, 0);
    let mut counts = Vec::new();
    for (i, c) in line.chars().enumerate() {
        let count = cell_count(c, column);
        // 語で折り返すときだけ, 前の文字の幅を使う
        if word {
            counts.push(count);
        }
        column += count;
        // 幅を越えるなら次の行へ (幅の広い文字を割らない)
        while used + count > width && used > 0 {
            start = if word && space > start { space } else { i };
            starts.push(start);
            used = if word {
                counts[start..i].iter().sum()
            } else {
                0
            };
        }
        used += count;
        if c == ' ' || c == '\t' {
            space = i + 1;
        }
    }
    starts
}

/// 折り返した行 (2 行目以降の始めの文字の位置を, 先に決めておく). 見える行だけを, マスにする.
struct Wrapped<'a> {
    /// 行の文字.
    line: &'a str,
    /// 2 行目以降の始めの文字の位置 ([`wrap_starts`]).
    starts: &'a [usize],
    /// マスにする, 画面の行の範囲 (0 から).
    rows: Range<usize>,
}

impl Wrapped<'_> {
    /// 範囲の画面の行ごとに, 文字の位置と桁と文字を `each` に渡します (`each` の始めの引数は, 画面の行の番号).
    fn each_char(&self, mut each: impl FnMut(usize, usize, usize, char)) {
        let start_of = |row: usize| match row {
            0 => 0,
            _ => self.starts.get(row - 1).copied().unwrap_or(usize::MAX),
        };
        let (from, to) = (start_of(self.rows.start), start_of(self.rows.end));
        let (mut row, mut column) = (self.rows.start, 0);
        for (i, c) in self.line.chars().enumerate().take(to) {
            if i >= from {
                if i > from && start_of(row + 1) == i {
                    row += 1;
                }
                each(row, i, column, c);
            }
            column += cell_count(c, column);
        }
    }

    /// 文字ごとに `cells` (文字の位置と, その文字のマス) が返すマスを, 画面の行ごとに並べます.
    fn values_of<T>(&self, cells: impl Fn(usize, &[char]) -> Vec<T>) -> Vec<Vec<T>> {
        let mut rows: Vec<Vec<T>> = self.rows.clone().map(|_| Vec::new()).collect();
        self.each_char(|row, i, column, c| {
            rows[row - self.rows.start].extend(cells(i, &cells_of(c, column)));
        });
        rows
    }

    /// マスごとに, 文字の位置 `value` で決まる値を返します (幅の広い文字の 2 マスは, 同じ値).
    fn values<T: Copy>(&self, value: impl Fn(usize) -> T) -> Vec<Vec<T>> {
        self.values_of(|i, cells| vec![value(i); cells.len()])
    }

    /// マスごとに, 強調する範囲 (文字の位置) の中かを返します.
    fn marks(&self, spans: &[(usize, usize)]) -> Vec<Vec<bool>> {
        self.values(|i| spans.iter().any(|&(from, to)| from <= i && i < to))
    }

    /// マスごとに, 字句の種類を返します. `^X` にする制御文字は, `escape-glyph`.
    fn tokens(&self, spans: &[(usize, usize, TokenKind)]) -> Vec<Vec<Option<TokenKind>>> {
        self.values_of(|i, cells| {
            let token = match cells {
                ['^', shown] if *shown != '\0' => Some(TokenKind::EscapeGlyph),
                _ => spans
                    .iter()
                    .find(|&&(from, to, _)| from <= i && i < to)
                    .map(|&(_, _, kind)| kind),
            };
            vec![token; cells.len()]
        })
    }

    /// マスの空白を `·` に, タブを `»` にします (`whitespace-mode`). `width` があれば, 幅に余りのある最後の行に `$` を足します.
    /// 返すのは, 行末の空白のマス (`cells` の中の行の番号と桁) です.
    fn mark_whitespace(
        &self,
        cells: &mut [Vec<char>],
        width: Option<usize>,
    ) -> Vec<(usize, usize)> {
        let trailing = self.line.trim_end_matches([' ', '\t']).chars().count();
        let mut marked = Vec::new();
        let (mut current, mut x) = (self.rows.start, 0);
        self.each_char(|row, i, column, c| {
            if row > current {
                (current, x) = (row, 0);
            }
            let count = cell_count(c, column);
            let at = row - self.rows.start;
            if c == ' ' || c == '\t' {
                cells[at][x] = if c == ' ' { '·' } else { '»' };
                if i >= trailing {
                    marked.extend((x..x + count).map(|x| (at, x)));
                }
            }
            x += count;
        });
        if let (Some(width), true) = (width, self.rows.end > self.starts.len()) {
            cells
                .last_mut()
                .into_iter()
                .filter(|row| row.len() < width)
                .for_each(|row| row.push('$'));
        }
        marked
    }
}

/// 文字 `i` を含む強調の, 番号のビット.
fn face_bits(spans: &[(usize, usize, usize)], i: usize) -> u64 {
    spans
        .iter()
        .filter(|&&(from, to, n)| from <= i && i < to && n < 64)
        .fold(0, |bits, &(_, _, n)| bits | 1 << n)
}

impl ScreenRow {
    /// マス `x` に下線を引くか (強調する正規表現と, 綴りの誤りの語. 端末は, どちらも下線で出す).
    pub fn underline(&self, x: usize) -> bool {
        self.faces[x] != 0 || self.misspelled[x]
    }
}

/// 行の先頭の空白の桁の数.
fn indentation(line: &str) -> usize {
    let mut column = 0;
    for c in line.chars() {
        match c {
            ' ' => column += 1,
            '\t' => column = (column / TAB_WIDTH + 1) * TAB_WIDTH,
            _ => break,
        }
    }
    column
}

/// 行を出さないか (`selective-display`. 空の行は出す).
fn hidden(line: &str, display: Display) -> bool {
    display
        .selective_display
        .is_some_and(|n| !line.trim().is_empty() && indentation(line) >= n)
}

/// 行を折り返した, 画面の行の数 (出さない行は 0, 切る設定なら 1).
fn row_count(line: &str, starts: &[usize], display: Display) -> usize {
    if hidden(line, display) {
        0
    } else if display.truncate_lines {
        1
    } else {
        starts.len() + 1
    }
}

/// 画面の 1 行の, 文字ごとのバッファの位置.
pub enum Positions {
    /// 隠した文字の無い行: この位置から順に並ぶ (とても長い行でも, 表を作らない).
    From(usize),
    /// 文字ごとの位置 (`...` と, 表示だけの置き換えの文字は `None`).
    Each(Vec<Option<usize>>),
}

impl Positions {
    /// 文字 `i` の位置.
    pub fn get(&self, i: usize) -> Option<usize> {
        match self {
            Positions::From(start) => Some(start + i),
            Positions::Each(positions) => positions[i],
        }
    }

    /// 文字 `i` から後ろの, 始めの位置.
    pub fn first_from(&self, i: usize) -> Option<usize> {
        match self {
            Positions::From(start) => Some(start + i),
            Positions::Each(positions) => positions[i..].iter().flatten().next().copied(),
        }
    }
}

/// 画面の 1 行 (隠した文字を除き, 改行が隠れていれば, 続きの行をつなげたもの).
pub struct VisualLine {
    /// 出す文字 (隠した所は, `...` を出す設定なら `...` に替える).
    pub text: String,
    /// この行が含む最後の行の, 次の行の番号.
    pub next: usize,
    /// カーソルの, `text` の中の位置 (文字の数. この行の中に無ければ `None`).
    pub cursor: Option<usize>,
    /// 隠した文字を除いたか (除いたら, 強調や字句の位置を使えない).
    pub changed: bool,
    /// `text` の文字ごとの, バッファの位置 (`...` と, 表示だけの置き換えの文字は `None`).
    pub positions: Positions,
    /// この画面の行の, 終わりの位置 (最後の行の改行の位置か, 本文の終わり).
    pub end: usize,
}

/// 行 `line` を始めとする, 画面の 1 行を作ります.
pub fn visual_line(buffer: &Buffer, line: usize) -> VisualLine {
    let point = buffer.point();
    let previews = buffer.previews();
    if !buffer.has_invisible() && previews.is_empty() {
        let start = buffer.line_start_position(line);
        let text = buffer.line_text(line);
        let end = start + text.chars().count();
        return VisualLine {
            cursor: (start <= point && point <= end).then(|| point - start),
            text,
            next: line + 1,
            changed: false,
            positions: Positions::From(start),
            end,
        };
    }
    let mut text = String::new();
    let mut positions = Vec::new();
    let mut cursor = None;
    let mut changed = false;
    let mut hidden_run = false;
    let mut current = line;
    // 位置の無い文字 (`...` と, 表示だけの置き換え) を足す
    let shown = |text: &mut String, positions: &mut Vec<Option<usize>>, shown: &str| {
        text.push_str(shown);
        positions.extend(shown.chars().map(|_| None));
    };
    let end = loop {
        let start = buffer.line_start_position(current);
        let content = buffer.line_text(current);
        let end = start + content.chars().count();
        for (i, c) in content.chars().enumerate() {
            let pos = start + i;
            if pos == point && cursor.is_none() {
                cursor = Some(text.chars().count());
            }
            // 表示だけの置き換え (始めの位置に出して, 置き換える文字は出さない)
            if let Some((_, _, preview)) = previews.iter().find(|p| p.0 == pos) {
                changed = true;
                shown(&mut text, &mut positions, preview);
            }
            if previews.iter().any(|p| p.0 <= pos && pos < p.1) {
                continue;
            }
            if buffer.invisible_at(pos) {
                changed = true;
                if !hidden_run && buffer.ellipsis_at(pos) {
                    shown(&mut text, &mut positions, "...");
                }
                hidden_run = true;
            } else {
                hidden_run = false;
                text.push(c);
                positions.push(Some(pos));
            }
        }
        if end == point && cursor.is_none() {
            cursor = Some(text.chars().count());
        }
        // 行の終わりに足す置き換え
        if let Some((_, _, preview)) = previews.iter().find(|p| p.0 == end) {
            changed = true;
            shown(&mut text, &mut positions, preview);
        }
        // 改行が隠れていれば, 次の行も同じ行
        if current + 1 < buffer.line_count() && buffer.invisible_at(end) {
            changed = true;
            if !hidden_run && buffer.ellipsis_at(end) {
                shown(&mut text, &mut positions, "...");
            }
            hidden_run = true;
            current += 1;
            continue;
        }
        break end;
    };
    VisualLine {
        text,
        next: current + 1,
        cursor,
        changed,
        positions: Positions::Each(positions),
        end,
    }
}

/// 行 `line` が, 隠れた改行でつながった画面の行の, 2 行目以降なら, その始めの行 (でなければ `line`).
pub fn visual_start(buffer: &Buffer, mut line: usize) -> usize {
    while line > buffer.first_line() && buffer.invisible_at(buffer.line_start_position(line) - 1) {
        line -= 1;
    }
    line
}

/// カーソルの, 行の中の画面の位置 (折り返した行の番号と, 桁). 幅の広い文字を割らずに折り返すので, 桁の数からは決まらない.
/// `line` は, 画面の 1 行. `starts` は, その行の全体を折り返した位置 ([`wrap_starts`]).
/// 語の切れ目は, カーソルより後ろの文字でも変わるので, 行の全体で決めておく.
pub fn cursor_cell(line: &VisualLine, width: usize, starts: &[usize]) -> (usize, usize) {
    let cursor = line.cursor.unwrap_or(0);
    let row = starts.iter().filter(|&&start| start <= cursor).count();
    let start = if row == 0 { 0 } else { starts[row - 1] };
    let (mut column, mut x) = (0, 0);
    for (i, c) in line.text.chars().take(cursor).enumerate() {
        let count = cell_count(c, column);
        column += count;
        if i >= start {
            x += count;
        }
    }
    // ちょうど行の幅まで来たら, 次の行の始め
    if x >= width {
        (row + 1, 0)
    } else {
        (row, x)
    }
}

/// 窓の, 画面の 1 行 (バッファの行を折り返した 1 つ).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenRow {
    /// バッファの行 (隠れた改行でつながった画面の行の, 始めの行).
    pub line: usize,
    /// その画面の行の中の, 折り返した何行目か (0 から).
    pub wrap: usize,
    /// マス (幅の広い文字の 2 つ目は `'\0'`).
    pub cells: Vec<char>,
    /// マスごとの, 字句の種類.
    pub tokens: Vec<Option<TokenKind>>,
    /// マスごとの, 強調する正規表現 (`highlight-regexp`) の印. `n` 番目のビットは, バッファの `n` 番目の強調
    /// (64 番目より後ろの強調は, 印を付けない).
    pub faces: Vec<u64>,
    /// マスごとの, 綴りの誤りの語の印.
    pub misspelled: Vec<bool>,
    /// マスごとの, 行末の空白の印 (`whitespace-mode`).
    pub trailing: Vec<bool>,
    /// マスごとの, バッファの位置 (`...` と, 表示だけの置き換えのマスは `None`).
    pub positions: Vec<Option<usize>>,
    /// この行の文字より右を押したときの位置 (次の行の始めの文字の位置か, 画面の行の終わり).
    pub end: usize,
    /// 画面の行の, 折り返した最後の行か (`end` が, 改行か本文の終わり).
    pub last: bool,
}

/// 窓の見えている行.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowRows {
    /// 上から順の, 画面の行.
    pub rows: Vec<ScreenRow>,
    /// カーソルの, 行の番号 (`rows` の中) と桁 (横にずらす前). 見えている行に無ければ `None`.
    pub cursor: Option<(usize, usize)>,
}

/// 出力を追いかけるバッファか (shell と端末. 選んでいない窓でも, カーソルが見えるようにする).
pub fn follows_output(buffer: &Buffer) -> bool {
    ["Shell", "EShell", "Term"].contains(&buffer.mode_info().name.as_str())
}

/// 窓の一番上に出す, 画面の行.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Top {
    /// バッファの行 (隠れた改行でつながった行の, 始めの行).
    pub line: usize,
    /// その行の, 折り返した何行目から出すか (0 から).
    pub row: usize,
}

impl Top {
    /// 行 `line` の始め.
    pub fn line(line: usize) -> Self {
        Top { line, row: 0 }
    }
}

/// 窓の, 本文の大きさと出し方.
#[derive(Debug, Clone, Copy)]
pub struct Pane {
    /// 本文の行の数.
    pub rows: usize,
    /// 折り返す幅 (切る設定なら, とても大きな数).
    pub width: usize,
    /// 出し方の設定.
    pub display: Display,
}

impl Pane {
    /// 行 `line` から始まる行を折り返した, 画面の行の数 (出さない行は 0).
    fn count(&self, buffer: &Buffer, line: usize) -> usize {
        self.count_text(&visual_line(buffer, line).text)
    }

    /// 画面の 1 行の文字 `text` を折り返した, 画面の行の数.
    fn count_text(&self, text: &str) -> usize {
        let starts = wrap_starts(text, self.width, self.display.word_wrap);
        row_count(text, &starts, self.display)
    }

    /// 一番上の行を, 今の本文と幅に合わせる (絞り込んでいれば, 見える範囲の最初の行から).
    fn normalize(&self, buffer: &Buffer, top: Top) -> Top {
        let line = visual_start(buffer, top.line.max(buffer.first_line()));
        if line != top.line || top.row == 0 {
            return Top::line(line);
        }
        let row = top.row.min(self.count(buffer, line).saturating_sub(1));
        Top { line, row }
    }

    /// 一番上の行を, 画面の `lines` 行だけ動かす (正なら後ろへ). 本文の始めと終わりで止まる.
    fn step(&self, buffer: &Buffer, top: Top, lines: i64) -> Top {
        let Top { mut line, mut row } = self.normalize(buffer, top);
        let mut left = lines.unsigned_abs() as usize;
        if lines > 0 {
            let last = visual_start(buffer, buffer.line_of_position(buffer.zv()));
            loop {
                let count = self.count(buffer, line);
                if row + left < count {
                    return Top {
                        line,
                        row: row + left,
                    };
                }
                if line >= last {
                    return Top {
                        line: last,
                        row: count.saturating_sub(1),
                    };
                }
                left -= count - row;
                (line, row) = (visual_line(buffer, line).next, 0);
            }
        }
        while left > row {
            if line <= buffer.first_line() {
                return Top::line(line);
            }
            left -= row;
            line = visual_start(buffer, line - 1);
            row = self.count(buffer, line);
        }
        Top {
            line,
            row: row - left,
        }
    }

    /// 一番上の行 `top` から本文の終わりまでが, 窓に収まるか.
    fn shows_end(&self, buffer: &Buffer, top: Top) -> bool {
        let last = buffer.line_of_position(buffer.zv());
        let (mut line, mut shown) = (top.line, 0);
        while line <= last && shown <= self.rows + top.row {
            let visual = visual_line(buffer, line);
            shown += self.count_text(&visual.text);
            line = visual.next;
        }
        shown <= self.rows + top.row
    }
}

/// カーソルのある, 画面の行.
fn point_row(buffer: &Buffer, pane: &Pane) -> Top {
    let line = visual_start(buffer, buffer.line_of_position(buffer.point()));
    let visual = visual_line(buffer, line);
    let starts = wrap_starts(&visual.text, pane.width, pane.display.word_wrap);
    let (row, _) = cursor_cell(&visual, pane.width, &starts);
    // 幅ちょうどで終わる行の終わりでは, `cursor_cell` は無い行を指すので, 最後の行にする
    let last = row_count(&visual.text, &starts, pane.display).saturating_sub(1);
    Top {
        line,
        row: row.min(last),
    }
}

/// 窓の一番上の行を決めます. 絞り込んでいれば, 見える範囲の最初の行から. `follow` なら, カーソルの行が見えるように直す.
///
/// # Arguments
///
/// * `buffer` - バッファ.
/// * `top` - 前の一番上の行.
/// * `pane` - 窓の大きさと出し方.
/// * `follow` - カーソルを追いかけるか (選んでいる窓と, shell と端末の出力).
///
/// # Returns
///
/// 一番上の行.
pub fn place_top(buffer: &Buffer, top: Top, pane: &Pane, follow: bool) -> Top {
    let top = pane.normalize(buffer, top);
    if !follow {
        return top;
    }
    let point = point_row(buffer, pane);
    // 窓より高い行では, カーソルのある画面の行が一番下に来るまで, 行の途中から出す
    let row = (point.row + 1).saturating_sub(pane.rows.max(1));
    let mut placed = Top {
        line: point.line,
        row,
    };
    if point.line == top.line {
        let visible = row <= top.row && top.row <= point.row;
        return if visible { top } else { placed };
    }
    if row > 0 || point.line < top.line {
        return placed;
    }
    // カーソルの行から前へ, 窓に収まるだけさかのぼる (前の一番上の行に届けば, 動かさない)
    let mut above = point.row;
    while placed.line > top.line {
        let line = visual_start(buffer, placed.line - 1);
        let hidden = if line == top.line { top.row } else { 0 };
        above += pane.count(buffer, line).saturating_sub(hidden);
        if above >= pane.rows {
            break;
        }
        placed = Top { line, row: hidden };
    }
    placed
}

/// 窓の見えている行を作ります.
///
/// # Arguments
///
/// * `buffer` - バッファ.
/// * `misspellings` - 綴りの誤りの語の範囲 (文字の位置. 下線を引く).
/// * `top` - 一番上の行 ([`place_top`]).
/// * `pane` - 窓の大きさと出し方.
pub fn window_rows(
    buffer: &Buffer,
    misspellings: &[(usize, usize)],
    top: Top,
    pane: &Pane,
) -> WindowRows {
    let Pane {
        rows: text_rows,
        width: wrap_width,
        display,
    } = *pane;
    let point_start = visual_start(buffer, buffer.line_of_position(buffer.point()));
    let word = display.word_wrap;
    let mut rows = Vec::new();
    let mut cursor = None;
    let mut line = top.line;
    while rows.len() < text_rows && line < buffer.line_count() {
        let visual = visual_line(buffer, line);
        let text = &visual.text;
        let starts = wrap_starts(text, wrap_width, word);
        let count = row_count(text, &starts, display);
        let point_cell = (line == point_start).then(|| cursor_cell(&visual, wrap_width, &starts));
        let above = if line == top.line { top.row } else { 0 };
        // 見える行だけを作る (とても長い行でも, 遅くならないように)
        let shown_rows = above.min(count)..count.min(above + text_rows - rows.len());
        let wrapped = Wrapped {
            line: text,
            starts: &starts,
            rows: shown_rows.clone(),
        };
        // 折り返した行の右は, 次の行の始めの文字の前なので, 位置は 1 行多く作る
        let positions = Wrapped {
            rows: shown_rows.start..(shown_rows.end + 1).min(starts.len() + 1),
            ..wrapped
        }
        .values(|i| visual.positions.get(i));
        // 隠した文字を除いた行は, つながった行の強調と字句を, 画面の行の文字の位置に直す
        let start = buffer.line_start_position(line);
        let (spans, token_spans, wrong) = if let Positions::Each(shown) = &visual.positions {
            let mut spans = Vec::new();
            let mut tokens = Vec::new();
            for l in line..visual.next.min(buffer.line_count()) {
                let start = buffer.line_start_position(l);
                spans.extend(shown_spans(&buffer.highlighted_spans(l), start, shown));
                tokens.extend(shown_spans(&buffer.line_token_spans(l), start, shown));
            }
            let all: Vec<_> = misspellings.iter().map(|&(a, z)| (a, z, ())).collect();
            let wrong = shown_spans(&all, 0, shown);
            let wrong = wrong.into_iter().map(|(a, z, ())| (a, z)).collect();
            (spans, tokens, wrong)
        } else {
            let first = misspellings.partition_point(|&(_, to)| to <= start);
            let wrong: Vec<_> = misspellings[first..]
                .iter()
                .take_while(|&&(from, _)| from < visual.end)
                .map(|&(from, to)| (from - start, to - start))
                .collect();
            (
                buffer.highlighted_spans(line),
                buffer.line_token_spans(line),
                wrong,
            )
        };
        let faces = wrapped.values(|i| face_bits(&spans, i));
        let marks = wrapped.marks(&wrong);
        let tokens = wrapped.tokens(&token_spans);
        let mut cell_rows = wrapped.values_of(|_, cells| cells.to_vec());
        let trailing = if display.whitespace && !cell_rows.is_empty() {
            let newline = visual.next < buffer.line_count();
            wrapped.mark_whitespace(&mut cell_rows, newline.then_some(wrap_width))
        } else {
            Vec::new()
        };
        for (at, cells) in cell_rows.into_iter().enumerate() {
            let i = shown_rows.start + at;
            if let Some((_, x)) = point_cell.filter(|&(row, _)| row == i) {
                cursor = Some((rows.len(), x));
            }
            let n = cells.len();
            // 折り返した行の右は, 次の行の始めの文字の前
            let end = positions
                .get(at + 1)
                .and_then(|next| next.iter().flatten().next().copied())
                .unwrap_or(visual.end);
            rows.push(ScreenRow {
                line,
                wrap: i,
                // 行の終わりの `$` (`whitespace-mode` の改行の印) は, 本文の文字ではないので, 位置が無い
                positions: (0..n)
                    .map(|x| positions.get(at).and_then(|p| p.get(x)).copied().flatten())
                    .collect(),
                end,
                last: i + 1 == count,
                tokens: (0..n)
                    .map(|x| tokens.get(at).and_then(|t| t.get(x)).copied().flatten())
                    .collect(),
                faces: (0..n)
                    .map(|x| faces.get(at).and_then(|f| f.get(x)).copied().unwrap_or(0))
                    .collect(),
                misspelled: (0..n)
                    .map(|x| {
                        marks
                            .get(at)
                            .and_then(|m| m.get(x))
                            .copied()
                            .unwrap_or(false)
                    })
                    .collect(),
                trailing: (0..n).map(|x| trailing.contains(&(at, x))).collect(),
                cells,
            });
        }
        line = visual.next;
    }
    WindowRows { rows, cursor }
}

/// 行の中の範囲を, 隠した文字を除いた画面の行の, 文字の位置の範囲に直します.
///
/// # Arguments
///
/// * `spans` - 行の中の範囲 (始め, 終わり, 値).
/// * `start` - 行の始めの位置.
/// * `positions` - 画面の行の文字ごとの, バッファの位置.
///
/// # Returns
///
/// 見えている文字がある範囲.
fn shown_spans<T: Copy>(
    spans: &[(usize, usize, T)],
    start: usize,
    positions: &[Option<usize>],
) -> Vec<(usize, usize, T)> {
    spans
        .iter()
        .filter_map(|&(from, to, value)| {
            let inside = |p: &Option<usize>| p.is_some_and(|p| start + from <= p && p < start + to);
            let first = positions.iter().position(inside)?;
            let last = positions.iter().rposition(inside)?;
            Some((first, last + 1, value))
        })
        .collect()
}

/// `scroll-up` と `scroll-down` の引数 (前置引数そのもの) を, スクロールする行の数にします. 省けば
/// 窓の行の数より 2 行少ない数 (Emacs の `next-screen-context-lines`), `-` なら逆向き, 数ならその行の数.
///
/// # Arguments
///
/// * `arg` - 引数.
/// * `height` - 窓の, 本文の行の数.
/// * `down` - `scroll-down` なら真 (下向きに見せる. 一番上の行が前へ動く).
///
/// # Returns
///
/// 一番上の行を動かす数 (正なら後ろへ).
pub fn scroll_amount(arg: Option<&crate::scheme::value::Value>, height: usize, down: bool) -> i64 {
    use crate::scheme::value::Value;
    let page = height.saturating_sub(2).max(1) as i64;
    let lines = match arg {
        Some(Value::Number(n)) => *n as i64,
        Some(Value::List(items)) => match items.first() {
            Some(Value::Number(n)) => *n as i64,
            _ => page,
        },
        Some(Value::Symbol(s)) if s == "-" => -page,
        _ => page,
    };
    if down {
        -lines
    } else {
        lines
    }
}

/// 窓の一番上の行 `top` を, 画面の `lines` 行だけ動かします (`scroll-up` と `scroll-down`).
///
/// # Errors
///
/// 後ろへ動かすのに, 本文の終わりがもう見えていれば `End of buffer`. 前へ動かすのに, 一番上の行が
/// 見える範囲の始めなら `Beginning of buffer` (Emacs と同じ).
pub fn scrolled_top(buffer: &Buffer, top: Top, pane: &Pane, lines: i64) -> Result<Top, String> {
    if lines > 0 && pane.shows_end(buffer, top) {
        return Err("End of buffer".to_string());
    }
    if lines < 0 && top <= Top::line(buffer.first_line()) {
        return Err("Beginning of buffer".to_string());
    }
    Ok(pane.step(buffer, top, lines))
}

/// ホイールで, 窓の一番上の行 `top` を, 画面の `lines` 行だけ動かします (本文の始めと終わりで止まる).
pub fn wheeled_top(buffer: &Buffer, top: Top, pane: &Pane, lines: i64) -> Top {
    pane.step(buffer, top, lines)
}

/// カーソルが窓の外なら, 見えている一番上か一番下の, 画面の行の始めへ動かします.
pub fn keep_point_visible(buffer: &mut Buffer, top: Top, pane: &Pane) {
    let point = point_row(buffer, pane);
    let bottom = pane.step(buffer, top, pane.rows.max(1) as i64 - 1);
    let row = if point < top {
        top
    } else if point > bottom {
        bottom
    } else {
        return;
    };
    let visual = visual_line(buffer, row.line);
    let starts = wrap_starts(&visual.text, pane.width, pane.display.word_wrap);
    let start = row.row.checked_sub(1).map_or(0, |i| starts[i]);
    // 位置の無い文字 (`...` など) から始まる行では, 次の本文の文字
    let position = visual.positions.first_from(start);
    buffer.set_point(position.unwrap_or(visual.end));
}
