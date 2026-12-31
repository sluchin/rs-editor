//! `M-x term` の端末の画面. 端末の出力を解釈して, 文字の格子と, 上に流れ出た行を持つ.
//! 解析は `vte`, 画面への働きはここで受け持つ (VT100 と xterm のうち, よく使うもの).

use unicode_width::UnicodeWidthChar;
use vte::{Params, Parser, Perform};

use crate::buffer::Buffer;
use crate::highlight::{Span, TermStyle, TokenKind};

/// 全角の文字の, 後ろのマス.
const WIDE: char = '\0';

/// DEC の罫線の文字 (`` ` `` から `~` まで).
const LINES: &str = "◆▒␉␌␍␊°±␤␋┘┐┌└┼⎺⎻─⎼⎽├┤┴┬│≤≥π≠£·";

/// 1 マス.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    ch: char,
    face: Option<TokenKind>,
}

const BLANK: Cell = Cell {
    ch: ' ',
    face: None,
};

/// 真の色に近い, xterm の 256 色 (6 段の色の立方体) の番号.
fn cube(r: u16, g: u16, b: u16) -> u8 {
    let level = |value: u16| (value.min(255) * 5 + 127) / 255;
    (16 + 36 * level(r) + 6 * level(g) + level(b)) as u8
}

/// 飾りのある文字の face (無ければ `None`).
fn face(pen: TermStyle) -> Option<TokenKind> {
    (pen != TermStyle::default()).then_some(TokenKind::Term(pen))
}

/// カーソルの位置と, 次の文字で折り返すか.
#[derive(Debug, Default, Clone, Copy)]
struct Cursor {
    row: usize,
    col: usize,
    wrap: bool,
}

/// 画面の文字と色. `spans` の位置は, `text` の中の文字の位置.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub spans: Vec<Span>,
    len: usize,
}

impl Text {
    fn push(&mut self, ch: char, face: Option<TokenKind>) {
        self.text.push(ch);
        if let Some(kind) = face {
            match self.spans.last_mut() {
                Some(last) if last.end == self.len && last.kind == kind => last.end += 1,
                _ => self.spans.push(Span {
                    start: self.len,
                    end: self.len + 1,
                    kind,
                }),
            }
        }
        self.len += 1;
    }

    fn push_row(&mut self, row: &[Cell]) {
        for cell in row.iter().filter(|cell| cell.ch != WIDE) {
            self.push(cell.ch, cell.face);
        }
    }

    /// 文字の数.
    pub fn len(&self) -> usize {
        self.len
    }

    /// 文字が無いか.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// 行の末尾の, 飾りの無い空白を除いた長さ.
fn used(row: &[Cell]) -> usize {
    row.iter()
        .rposition(|cell| *cell != BLANK)
        .map_or(0, |last| last + 1)
}

/// 画面の状態.
#[derive(Debug)]
struct Grid {
    rows: usize,
    cols: usize,
    cells: Vec<Vec<Cell>>,
    cursor: Cursor,
    saved: (Cursor, TermStyle),
    pen: TermStyle,
    /// 流れる範囲 (始めと終わりの行. 終わりも含む).
    region: (usize, usize),
    /// 代わりの画面を使っている間の, 元の画面とカーソル.
    main: Option<(Vec<Vec<Cell>>, Cursor)>,
    /// 上に流れ出て, まだ取り出していない行.
    scrolled: Text,
    /// 端末からの返事.
    reply: String,
    /// 矢印のキーを `ESC O` で送るか (DECCKM).
    app_cursor: bool,
    /// 罫線の文字の組を使っているか.
    lines: bool,
}

fn blank_row(cols: usize) -> Vec<Cell> {
    vec![BLANK; cols]
}

impl Grid {
    fn new(rows: usize, cols: usize) -> Self {
        let (rows, cols) = (rows.max(2), cols.max(2));
        Grid {
            rows,
            cols,
            cells: vec![blank_row(cols); rows],
            cursor: Cursor::default(),
            saved: Default::default(),
            pen: TermStyle::default(),
            region: (0, rows - 1),
            main: None,
            scrolled: Text::default(),
            reply: String::new(),
            app_cursor: false,
            lines: false,
        }
    }

    fn move_to(&mut self, row: usize, col: usize) {
        self.cursor = Cursor {
            row: row.min(self.rows - 1),
            col: col.min(self.cols - 1),
            wrap: false,
        };
    }

    /// 範囲を上に `n` 行流し, 下に空の行を入れる.
    fn scroll_up(&mut self, from: usize, n: usize) {
        let bottom = self.region.1;
        for _ in 0..n.min(bottom + 1 - from) {
            let row = self.cells.remove(from);
            // 画面の一番上から流れ出た行は, 覚える
            if from == 0 && self.main.is_none() {
                self.scrolled.push_row(&row[..used(&row)]);
                self.scrolled.push('\n', None);
            }
            self.cells.insert(bottom, blank_row(self.cols));
        }
    }

    /// 範囲を下に `n` 行流し, 上に空の行を入れる.
    fn scroll_down(&mut self, from: usize, n: usize) {
        let bottom = self.region.1;
        for _ in 0..n.min(bottom + 1 - from) {
            self.cells.remove(bottom);
            self.cells.insert(from, blank_row(self.cols));
        }
    }

    fn line_feed(&mut self) {
        self.cursor.wrap = false;
        if self.cursor.row == self.region.1 {
            self.scroll_up(self.region.0, 1);
        } else if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        }
    }

    fn reverse_line_feed(&mut self) {
        self.cursor.wrap = false;
        if self.cursor.row == self.region.0 {
            self.scroll_down(self.region.0, 1);
        } else {
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
    }

    /// 桁 `col` が幅の広い文字の途中なら, その文字を空白にする (片側だけを書き換えても, 残りの半分が残らないように).
    fn split(&mut self, row: usize, col: usize) {
        let line = &mut self.cells[row];
        if line.get(col).is_some_and(|cell| cell.ch == WIDE) {
            line[col - 1].ch = ' ';
            line[col].ch = ' ';
        }
    }

    /// 行の `from` から `to` の前までを空にする.
    fn erase(&mut self, row: usize, from: usize, to: usize) {
        let to = to.min(self.cols);
        self.split(row, from.min(to));
        self.split(row, to);
        self.cells[row][from.min(to)..to].fill(BLANK);
    }

    fn erase_display(&mut self, mode: usize) {
        let Cursor { row, col, .. } = self.cursor;
        let (rows, cols) = (self.rows, self.cols);
        match mode {
            0 => {
                self.erase(row, col, cols);
                (row + 1..rows).for_each(|r| self.erase(r, 0, cols));
            }
            1 => {
                (0..row).for_each(|r| self.erase(r, 0, cols));
                self.erase(row, 0, col + 1);
            }
            _ => (0..rows).for_each(|r| self.erase(r, 0, cols)),
        }
    }

    fn save(&mut self) {
        self.saved = (self.cursor, self.pen);
    }

    fn restore(&mut self) {
        let (cursor, pen) = self.saved;
        self.move_to(cursor.row, cursor.col);
        self.pen = pen;
    }

    fn alternate(&mut self, on: bool) {
        if on && self.main.is_none() {
            let cells = std::mem::replace(&mut self.cells, vec![blank_row(self.cols); self.rows]);
            self.main = Some((cells, self.cursor));
        } else if !on {
            if let Some((cells, cursor)) = self.main.take() {
                self.cells = cells;
                self.cursor = cursor;
            }
        }
    }

    fn set_mode(&mut self, mode: usize, on: bool) {
        match mode {
            1 => self.app_cursor = on,
            47 | 1047 | 1049 => self.alternate(on),
            _ => {}
        }
    }

    fn sgr(&mut self, params: &Params) {
        let mut values = params.iter().flatten().copied();
        while let Some(value) = values.next() {
            let low = (value % 10) as u8;
            match value {
                0 => self.pen = TermStyle::default(),
                1 => self.pen.bold = true,
                4 => self.pen.underline = true,
                7 => self.pen.reverse = true,
                22 => self.pen.bold = false,
                24 => self.pen.underline = false,
                27 => self.pen.reverse = false,
                30..=37 => self.pen.fg = Some(low),
                90..=97 => self.pen.fg = Some(low + 8),
                39 => self.pen.fg = None,
                40..=47 => self.pen.bg = Some(low),
                100..=107 => self.pen.bg = Some(low + 8),
                49 => self.pen.bg = None,
                // 256 色 (`38;5;N`) と, 真の色 (`38;2;R;G;B`. 近い 256 色にする)
                38 | 48 => {
                    let color = match values.next() {
                        Some(5) => values.next().and_then(|n| u8::try_from(n).ok()),
                        Some(2) => {
                            let mut next = || values.next().unwrap_or(0);
                            Some(cube(next(), next(), next()))
                        }
                        _ => None,
                    };
                    if value == 38 {
                        self.pen.fg = color;
                    } else {
                        self.pen.bg = color;
                    }
                }
                _ => {}
            }
        }
    }

    fn resize(&mut self, rows: usize, cols: usize) {
        let (rows, cols) = (rows.max(2), cols.max(2));
        let fit = |cells: &mut Vec<Vec<Cell>>| {
            for row in cells.iter_mut() {
                // 端で切れる幅の広い文字は, 空白にする
                if row.get(cols).is_some_and(|cell| cell.ch == WIDE) {
                    row[cols - 1].ch = ' ';
                }
                row.resize(cols, BLANK);
            }
            cells.resize(rows, blank_row(cols));
        };
        // 低くするときは, カーソルが残るように, 上の行を流し出す
        let excess = (self.cursor.row + 1).saturating_sub(rows);
        self.region = (0, self.rows - 1);
        self.scroll_up(0, excess);
        self.cursor.row -= excess;
        fit(&mut self.cells);
        if let Some((cells, cursor)) = &mut self.main {
            fit(cells);
            cursor.row = cursor.row.min(rows - 1);
            cursor.col = cursor.col.min(cols - 1);
        }
        self.rows = rows;
        self.cols = cols;
        self.region = (0, rows - 1);
        self.move_to(self.cursor.row, self.cursor.col);
    }
}

impl Perform for Grid {
    fn print(&mut self, c: char) {
        let c = match c {
            '`'..='~' if self.lines => LINES.chars().nth(c as usize - '`' as usize).unwrap_or(c),
            _ => c,
        };
        // 幅の無い文字 (結合文字) は捨てる
        let width = c.width().unwrap_or(0);
        if width == 0 {
            return;
        }
        if self.cursor.wrap || self.cursor.col + width > self.cols {
            self.cursor.col = 0;
            self.line_feed();
        }
        let Cursor { row, col, .. } = self.cursor;
        let face = face(self.pen);
        self.split(row, col);
        self.split(row, col + width);
        self.cells[row][col] = Cell { ch: c, face };
        if width == 2 {
            self.cells[row][col + 1] = Cell { ch: WIDE, face };
        }
        if col + width >= self.cols {
            self.cursor.col = self.cols - 1;
            self.cursor.wrap = true;
        } else {
            self.cursor.col = col + width;
        }
    }

    fn execute(&mut self, byte: u8) {
        let Cursor { row, col, .. } = self.cursor;
        match byte {
            b'\r' => self.move_to(row, 0),
            b'\n' | 0x0b | 0x0c => self.line_feed(),
            0x08 => self.move_to(row, col.saturating_sub(1)),
            b'\t' => self.move_to(row, (col / 8 + 1) * 8),
            0x0e => self.lines = true,
            0x0f => self.lines = false,
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let values: Vec<usize> = params.iter().map(|p| usize::from(p[0])).collect();
        let value = |i: usize| values.get(i).copied().unwrap_or(0);
        let n = value(0).max(1);
        let Cursor { row, col, .. } = self.cursor;
        if intermediates == b"?" {
            if action == 'h' || action == 'l' {
                for mode in values {
                    self.set_mode(mode, action == 'h');
                }
            }
            return;
        }
        if !intermediates.is_empty() {
            return;
        }
        match action {
            'A' => self.move_to(row.saturating_sub(n), col),
            'B' | 'e' => self.move_to(row + n, col),
            'C' | 'a' => self.move_to(row, col + n),
            'D' => self.move_to(row, col.saturating_sub(n)),
            'E' => self.move_to(row + n, 0),
            'F' => self.move_to(row.saturating_sub(n), 0),
            'G' | '`' => self.move_to(row, n - 1),
            'd' => self.move_to(n - 1, col),
            'H' | 'f' => self.move_to(n - 1, value(1).max(1) - 1),
            'J' => self.erase_display(value(0)),
            'K' => match value(0) {
                0 => self.erase(row, col, self.cols),
                1 => self.erase(row, 0, col + 1),
                _ => self.erase(row, 0, self.cols),
            },
            'X' => self.erase(row, col, col + n),
            'P' => {
                self.split(row, col);
                self.split(row, col + n);
                let line = &mut self.cells[row];
                line.drain(col..(col + n).min(line.len()));
                line.resize(self.cols, BLANK);
            }
            '@' => {
                self.split(row, col);
                self.split(row, self.cols - n.min(self.cols - col));
                let line = &mut self.cells[row];
                for _ in 0..n.min(self.cols - col) {
                    line.insert(col, BLANK);
                }
                line.truncate(self.cols);
            }
            'L' | 'M' if (self.region.0..=self.region.1).contains(&row) => {
                if action == 'L' {
                    self.scroll_down(row, n);
                } else {
                    // 消した行は, 流れ出た行にしない
                    let bottom = self.region.1;
                    for _ in 0..n.min(bottom + 1 - row) {
                        self.cells.remove(row);
                        self.cells.insert(bottom, blank_row(self.cols));
                    }
                }
            }
            'S' => self.scroll_up(self.region.0, n),
            'T' => self.scroll_down(self.region.0, n),
            'r' => {
                let top = n - 1;
                let bottom = match value(1) {
                    0 => self.rows,
                    last => last.min(self.rows),
                } - 1;
                if top < bottom {
                    self.region = (top, bottom);
                    self.move_to(0, 0);
                }
            }
            'm' => self.sgr(params),
            's' => self.save(),
            'u' => self.restore(),
            'n' if value(0) == 6 => {
                self.reply += &format!("\x1b[{};{}R", row + 1, col + 1);
            }
            'c' => self.reply += "\x1b[?1;2c",
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        match (intermediates, byte) {
            (b"(", b'0') => self.lines = true,
            (b"(", _) => self.lines = false,
            ([], b'7') => self.save(),
            ([], b'8') => self.restore(),
            ([], b'D') => self.line_feed(),
            ([], b'E') => {
                self.cursor.col = 0;
                self.line_feed();
            }
            ([], b'M') => self.reverse_line_feed(),
            ([], b'c') => {
                let scrolled = std::mem::take(&mut self.scrolled);
                *self = Grid::new(self.rows, self.cols);
                self.scrolled = scrolled;
            }
            _ => {}
        }
    }
}

/// 端末.
pub struct Terminal {
    parser: Parser,
    grid: Grid,
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.grid.fmt(f)
    }
}

impl Terminal {
    /// `rows` 行 `cols` 桁の端末を作ります.
    pub fn new(rows: usize, cols: usize) -> Self {
        Terminal {
            parser: Parser::new(),
            grid: Grid::new(rows, cols),
        }
    }

    /// 端末への出力を解釈します.
    pub fn feed(&mut self, data: &str) {
        self.parser.advance(&mut self.grid, data.as_bytes());
    }

    /// 大きさ (行, 桁).
    pub fn size(&self) -> (usize, usize) {
        (self.grid.rows, self.grid.cols)
    }

    /// 大きさを変えます.
    pub fn resize(&mut self, rows: usize, cols: usize) {
        self.grid.resize(rows, cols);
    }

    /// 上に流れ出た行を取り出します (行ごとに改行で終わる).
    pub fn take_scrolled(&mut self) -> Text {
        std::mem::take(&mut self.grid.scrolled)
    }

    /// 端末からの返事を取り出します.
    pub fn take_reply(&mut self) -> String {
        std::mem::take(&mut self.grid.reply)
    }

    /// 代わりの画面 (全画面のプログラムが使う) か.
    pub fn alternate_screen(&self) -> bool {
        self.grid.main.is_some()
    }

    /// 矢印のキーを `ESC O` で送るか.
    pub fn application_cursor(&self) -> bool {
        self.grid.app_cursor
    }

    /// 画面の文字と, その中のカーソルの位置. カーソルより後ろの, 空の行は除く.
    pub fn screen(&self) -> (Text, usize) {
        let grid = &self.grid;
        let Cursor { row, col, .. } = grid.cursor;
        // 代わりの画面 (全画面のプログラム) は, 全ての行を出す
        let last = if grid.main.is_some() {
            grid.rows - 1
        } else {
            grid.cells
                .iter()
                .rposition(|line| used(line) > 0)
                .map_or(row, |last| last.max(row))
        };
        let mut text = Text::default();
        let mut cursor = 0;
        for (i, line) in grid.cells[..=last].iter().enumerate() {
            if i > 0 {
                text.push('\n', None);
            }
            let mut end = used(line);
            if i == row {
                cursor = text.len() + line[..col].iter().filter(|c| c.ch != WIDE).count();
                end = end.max(col);
            }
            text.push_row(&line[..end]);
        }
        (text, cursor)
    }
}

/// 端末を映すバッファの状態. バッファは, 流れ出た行の後ろに, 画面を置く.
/// 行の入力 (line mode) では, 画面はカーソルまでで, その後ろは入力中の文字.
#[derive(Debug)]
pub struct TermBuffer {
    pub terminal: Terminal,
    /// 画面の始まりの位置.
    start: usize,
    /// カーソルの位置 (行の入力では, 入力の始まり).
    mark: usize,
    line_mode: bool,
}

impl TermBuffer {
    /// `rows` 行 `cols` 桁の端末を映すバッファの状態を作ります. `buffer` の末尾から映す.
    pub fn new(buffer: &Buffer, rows: usize, cols: usize) -> Self {
        TermBuffer {
            terminal: Terminal::new(rows, cols),
            start: buffer.len(),
            mark: buffer.len(),
            line_mode: false,
        }
    }

    /// 行の入力か.
    pub fn line_mode(&self) -> bool {
        self.line_mode
    }

    /// 画面の始まりの位置.
    pub fn start(&self) -> usize {
        self.start
    }

    /// 端末への出力を解釈して, `buffer` を書き直します.
    pub fn redisplay(&mut self, buffer: &mut Buffer, data: &str) {
        self.terminal.feed(data);
        unprotect(buffer);
        let len = buffer.len();
        let start = self.start.min(len);
        let mark = self.mark.clamp(start, len);
        let input = if self.line_mode {
            buffer.substring(mark, len).unwrap_or_default()
        } else {
            String::new()
        };
        let point = buffer.point();
        let scrolled = self.terminal.take_scrolled();
        let (screen, cursor) = self.terminal.screen();
        let shown = if self.line_mode {
            screen.text.chars().take(cursor).collect()
        } else {
            screen.text.clone()
        };
        let text = format!("{}{shown}{input}", scrolled.text);
        // 書けるようにしたので, 失敗しない
        let _ = buffer.replace_region(start, len, &text);
        self.start = start + scrolled.len();
        self.mark = self.start + cursor;
        let mut faces = scrolled.spans;
        faces.extend(screen.spans.iter().map(|span| Span {
            start: span.start + scrolled.len,
            end: span.end + scrolled.len,
            kind: span.kind,
        }));
        buffer.set_faces(start, faces);
        buffer.set_point(if !self.line_mode {
            self.mark
        } else if point >= mark {
            self.mark + (point - mark)
        } else {
            point
        });
        // 端末の出力は, 取り消せない (覚えも増やさない)
        buffer.set_undo_list(Vec::new());
        self.protect(buffer);
    }

    /// 行の入力にするか (`on`) を切り替えます. 入力中の文字があれば, 取り除いて返す.
    pub fn set_line_mode(&mut self, buffer: &mut Buffer, on: bool) -> String {
        let input = self.take_input(buffer);
        unprotect(buffer);
        let _ = buffer.delete_region(self.mark.min(buffer.len()), buffer.len());
        self.line_mode = on;
        self.redisplay(buffer, "");
        input
    }

    /// 行の入力の, 入力中の文字を取り除いて返します.
    pub fn take_input(&mut self, buffer: &mut Buffer) -> String {
        if !self.line_mode {
            return String::new();
        }
        let from = self.mark.min(buffer.len());
        let input = buffer.delete_region(from, buffer.len()).unwrap_or_default();
        buffer.set_point(from);
        input
    }

    /// 端末の出力は書き換えられないようにします.
    fn protect(&self, buffer: &mut Buffer) {
        if self.line_mode {
            buffer.put_text_read_only(0, self.mark, true, false, false, false);
        } else {
            buffer.set_read_only(true);
        }
    }
}

fn unprotect(buffer: &mut Buffer) {
    buffer.set_read_only(false);
    buffer.set_text_read_only(0, buffer.len(), false);
}

/// キーの名前 (`C-a`, `M-f`, `RET`, `<up>`) を, 端末に送る文字列にします. 送れないキーは `None`.
pub fn encode_key(key: &str, application_cursor: bool) -> Option<String> {
    if let Some(rest) = key.strip_prefix("C-M-") {
        return encode_key(&format!("C-{rest}"), application_cursor)
            .map(|data| format!("\x1b{data}"));
    }
    if let Some(rest) = key.strip_prefix("M-") {
        return encode_key(rest, application_cursor).map(|data| format!("\x1b{data}"));
    }
    if let Some(rest) = key.strip_prefix("C-") {
        let c = match rest {
            "SPC" => '@',
            _ => {
                let mut chars = rest.chars();
                let c = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                c
            }
        };
        return match c {
            '@'..='_' | 'a'..='z' => Some(char::from(c as u8 & 0x1f).to_string()),
            '?' => Some("\x7f".to_string()),
            _ => None,
        };
    }
    let cursor = if application_cursor { "\x1bO" } else { "\x1b[" };
    let data = match key {
        "SPC" => " ",
        "RET" => "\r",
        "TAB" => "\t",
        "DEL" => "\x7f",
        "ESC" => "\x1b",
        "S-TAB" | "<backtab>" => "\x1b[Z",
        "<up>" => return Some(format!("{cursor}A")),
        "<down>" => return Some(format!("{cursor}B")),
        "<right>" => return Some(format!("{cursor}C")),
        "<left>" => return Some(format!("{cursor}D")),
        "<home>" => return Some(format!("{cursor}H")),
        "<end>" => return Some(format!("{cursor}F")),
        "<insert>" => "\x1b[2~",
        "<delete>" => "\x1b[3~",
        "<prior>" => "\x1b[5~",
        "<next>" => "\x1b[6~",
        "<f1>" => "\x1bOP",
        "<f2>" => "\x1bOQ",
        "<f3>" => "\x1bOR",
        "<f4>" => "\x1bOS",
        "<f5>" => "\x1b[15~",
        "<f6>" => "\x1b[17~",
        "<f7>" => "\x1b[18~",
        "<f8>" => "\x1b[19~",
        "<f9>" => "\x1b[20~",
        "<f10>" => "\x1b[21~",
        "<f11>" => "\x1b[23~",
        "<f12>" => "\x1b[24~",
        _ => {
            let mut chars = key.chars();
            let c = chars.next()?;
            return (chars.next().is_none() && !c.is_control()).then(|| c.to_string());
        }
    };
    Some(data.to_string())
}
