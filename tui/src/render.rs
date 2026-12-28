//! エディタの状態から画面を作ります: ウィンドウ (本文とモードライン) と, 最後の行 (エコー領域かミニバッファ).

use std::collections::BTreeMap;

use rseditor_core::buffer::{Buffer, TAB_WIDTH};
use rseditor_core::editor::Editor;
use rseditor_core::highlight::TokenKind;
use rseditor_core::scheme::builtins::char_width;
use rseditor_core::window::FULL;

use crate::screen::{Cell, Frame};

/// ミニバッファ (問いと入力).
pub struct Minibuffer<'a> {
    /// 問い.
    pub prompt: &'a str,
    /// 入力.
    pub input: &'a str,
    /// カーソルの, 入力の中の位置 (文字の数).
    pub cursor: usize,
}

/// 画面の出し方の設定 (Lisp の `truncate-lines` と `selective-display`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Display {
    /// 真なら, 長い行を折り返さず窓の端で切る.
    pub truncate_lines: bool,
    /// 数 N なら, N 桁以上字下げした行を出さない.
    pub selective_display: Option<usize>,
    /// 真なら, 空白, タブ, 改行に印を付ける (`whitespace-mode`. 窓のバッファごと).
    pub whitespace: bool,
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

/// 行を, 窓の幅で折り返したマスの行にします.
fn wrap(line: &str, width: usize) -> Vec<Vec<char>> {
    let mut rows: Vec<Vec<char>> = vec![Vec::new()];
    let mut column = 0;
    for c in line.chars() {
        let cells = cells_of(c, column);
        column += cells.len();
        // 幅を越えるなら次の行へ (幅の広い文字を割らない)
        if rows.last().unwrap().len() + cells.len() > width {
            rows.push(Vec::new());
        }
        rows.last_mut().unwrap().extend(cells);
    }
    rows
}

/// [`wrap`] した行の空白を `·` に, タブを `»` にします (`whitespace-mode`). `newline` なら, 末尾に `$` を足します.
/// 返すのは, 行末の空白のマス (行の番号と桁) です.
fn mark_whitespace(
    line: &str,
    width: usize,
    rows: &mut [Vec<char>],
    newline: bool,
) -> Vec<(usize, usize)> {
    let trailing = line.trim_end_matches([' ', '\t']).chars().count();
    let mut marked = Vec::new();
    let (mut row, mut x, mut column) = (0, 0, 0);
    for (i, c) in line.chars().enumerate() {
        let count = cells_of(c, column).len();
        column += count;
        if x + count > width {
            row += 1;
            x = 0;
        }
        if c == ' ' || c == '\t' {
            rows[row][x] = if c == ' ' { '·' } else { '»' };
            if i >= trailing {
                marked.extend((x..x + count).map(|x| (row, x)));
            }
        }
        x += count;
    }
    if newline && x < width {
        rows[row].push('$');
    }
    marked
}

/// `wrap` と同じに折り返して, マスごとに, 文字の位置 `value` で決まる値を返します (幅の広い文字の 2 マスは, 同じ値).
fn wrap_values<T: Copy>(line: &str, width: usize, value: impl Fn(usize) -> T) -> Vec<Vec<T>> {
    let mut rows: Vec<Vec<T>> = vec![Vec::new()];
    let mut column = 0;
    for (i, c) in line.chars().enumerate() {
        let cells = cells_of(c, column);
        column += cells.len();
        if rows.last().unwrap().len() + cells.len() > width {
            rows.push(Vec::new());
        }
        rows.last_mut().unwrap().extend(vec![value(i); cells.len()]);
    }
    rows
}

/// `wrap` と同じに折り返して, マスごとに, 強調する範囲 (文字の位置) の中かを返します.
fn wrap_marks(line: &str, width: usize, spans: &[(usize, usize)]) -> Vec<Vec<bool>> {
    wrap_values(line, width, |i| {
        spans.iter().any(|&(from, to)| from <= i && i < to)
    })
}

/// `wrap` と同じに折り返して, マスごとに, 字句の種類を返します.
fn wrap_tokens(
    line: &str,
    width: usize,
    spans: &[(usize, usize, TokenKind)],
) -> Vec<Vec<Option<TokenKind>>> {
    wrap_values(line, width, |i| {
        spans
            .iter()
            .find(|&&(from, to, _)| from <= i && i < to)
            .map(|&(_, _, kind)| kind)
    })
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

/// 行を, 画面のマスの行にします (出さない行は無く, 切る設定なら 1 行).
fn rows_for(line: &str, width: usize, display: Display) -> Vec<Vec<char>> {
    if hidden(line, display) {
        return Vec::new();
    }
    let mut rows = wrap(line, width);
    if display.truncate_lines {
        rows.truncate(1);
    }
    rows
}

/// 画面の 1 行 (隠した文字を除き, 改行が隠れていれば, 続きの行をつなげたもの).
struct VisualLine {
    /// 出す文字 (隠した所は, `...` を出す設定なら `...` に替える).
    text: String,
    /// この行が含む最後の行の, 次の行の番号.
    next: usize,
    /// カーソルの, `text` の中の位置 (文字の数. この行の中に無ければ `None`).
    cursor: Option<usize>,
    /// 隠した文字を除いたか (除いたら, 強調や字句の位置を使えない).
    changed: bool,
}

/// 行 `line` を始めとする, 画面の 1 行を作ります.
fn visual_line(buffer: &Buffer, line: usize) -> VisualLine {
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
        };
    }
    let mut text = String::new();
    let mut cursor = None;
    let mut changed = false;
    let mut hidden_run = false;
    let mut current = line;
    loop {
        let start = buffer.line_start_position(current);
        let content = buffer.line_text(current);
        let end = start + content.chars().count();
        for (i, c) in content.chars().enumerate() {
            let pos = start + i;
            if pos == point && cursor.is_none() {
                cursor = Some(text.chars().count());
            }
            // 表示だけの置き換え (始めの位置に出して, 置き換える文字は出さない)
            if let Some((_, _, shown)) = previews.iter().find(|p| p.0 == pos) {
                changed = true;
                text.push_str(shown);
            }
            if previews.iter().any(|p| p.0 <= pos && pos < p.1) {
                continue;
            }
            if buffer.invisible_at(pos) {
                changed = true;
                if !hidden_run && buffer.ellipsis_at(pos) {
                    text.push_str("...");
                }
                hidden_run = true;
            } else {
                hidden_run = false;
                text.push(c);
            }
        }
        if end == point && cursor.is_none() {
            cursor = Some(text.chars().count());
        }
        // 行の終わりに足す置き換え
        if let Some((_, _, shown)) = previews.iter().find(|p| p.0 == end) {
            changed = true;
            text.push_str(shown);
        }
        // 改行が隠れていれば, 次の行も同じ行
        if current + 1 < buffer.line_count() && buffer.invisible_at(end) {
            changed = true;
            if !hidden_run && buffer.ellipsis_at(end) {
                text.push_str("...");
            }
            hidden_run = true;
            current += 1;
            continue;
        }
        break;
    }
    VisualLine {
        text,
        next: current + 1,
        cursor,
        changed,
    }
}

/// 行 `line` が, 隠れた改行でつながった画面の行の, 2 行目以降なら, その始めの行 (でなければ `line`).
fn visual_start(buffer: &Buffer, mut line: usize) -> usize {
    while line > buffer.first_line() && buffer.invisible_at(buffer.line_start_position(line) - 1) {
        line -= 1;
    }
    line
}

/// カーソルの, 行の中の画面の位置 (折り返した行の番号と, 桁). 幅の広い文字を割らずに折り返すので, 桁の数からは決まらない.
/// `line` は, 画面の 1 行で, カーソルの前までの文字だけを使う.
fn cursor_cell(line: &VisualLine, width: usize) -> (usize, usize) {
    let before: String = line.text.chars().take(line.cursor.unwrap_or(0)).collect();
    let rows = wrap(&before, width);
    let last = rows.last().map_or(0, Vec::len);
    // ちょうど行の幅まで来たら, 次の行の始め
    if last >= width {
        (rows.len(), 0)
    } else {
        (rows.len() - 1, last)
    }
}

/// モードラインの文字 (`line-number-mode` が入っていれば, 行を出す).
fn mode_line(buffer: &Buffer, line_number: bool, width: usize) -> String {
    let flag = if buffer.modified() { "**" } else { "--" };
    let mode = buffer.mode_info().name;
    let line = buffer.line_of_position(buffer.point()) + 1;
    let place = if line_number {
        format!("L{line}   ")
    } else {
        String::new()
    };
    let mut text = format!("-:{flag}-  {}   {place}({mode}) ", buffer.name());
    if !buffer.mode_line_info().is_empty() {
        text.push_str(buffer.mode_line_info());
        text.push(' ');
    }
    let used: usize = text.chars().map(char_width).sum();
    format!("{text}{}", "-".repeat(width.saturating_sub(used)))
}

/// 窓の枠の位置 (割合 %) を, 画面のマスにします.
fn to_cells(percent: f64, total: usize) -> usize {
    (percent / 100.0 * total as f64).round() as usize
}

/// タブの行に使う行の数 (タブが 2 つ以上で, 画面に余裕があれば 1).
pub fn tab_rows(editor: &Editor, rows: usize) -> usize {
    usize::from(editor.tab_bar().0.len() > 1 && rows > 3)
}

/// 画面を作ります.
///
/// # Arguments
///
/// * `editor` - エディタ.
/// * `tops` - ウィンドウごとの, 画面の一番上の行 (カーソルが見えるように, ここで直す).
/// * `rows` - 画面の行の数.
/// * `cols` - 画面の桁の数.
/// * `echo` - エコー領域に出す文字.
/// * `minibuffer` - 入力を読んでいるときの, ミニバッファ.
pub fn render(
    editor: &Editor,
    tops: &mut BTreeMap<usize, usize>,
    rows: usize,
    cols: usize,
    echo: &str,
    minibuffer: Option<&Minibuffer>,
) -> Frame {
    render_with(
        editor,
        tops,
        rows,
        cols,
        echo,
        minibuffer,
        Display::default(),
    )
}

/// 出し方の設定を使って, 画面を作ります (引数は [`render`] と同じ. `display` は出し方の設定).
pub fn render_with(
    editor: &Editor,
    tops: &mut BTreeMap<usize, usize>,
    rows: usize,
    cols: usize,
    echo: &str,
    minibuffer: Option<&Minibuffer>,
    display: Display,
) -> Frame {
    let mut frame = Frame::blank(rows, cols);
    // タブが 2 つ以上なら, 一番上の行に出す (`tab-bar-show` の 1 と同じ)
    let top_rows = tab_rows(editor, rows);
    let body_rows = rows.saturating_sub(1 + top_rows);
    let selected = editor.selected_window();
    if top_rows > 0 {
        let (names, current) = editor.tab_bar();
        let mut x = 0;
        for (i, name) in names.iter().enumerate() {
            for c in format!(" {name} ").chars() {
                if x + char_width(c) > cols {
                    break;
                }
                frame.cells[0][x].ch = c;
                frame.cells[0][x].reverse = i == current;
                if char_width(c) == 2 {
                    frame.cells[0][x + 1].ch = '\0';
                    frame.cells[0][x + 1].reverse = i == current;
                }
                x += char_width(c);
            }
            if x < cols {
                frame.cells[0][x].ch = '|';
                x += 1;
            }
        }
    }
    let mut cursor = (0, 0);
    for rect in editor.layout().rects(FULL) {
        let (x0, x1) = (
            to_cells(rect.left, cols),
            to_cells(rect.left + rect.width, cols),
        );
        let (y0, y1) = (
            top_rows + to_cells(rect.top, body_rows),
            top_rows + to_cells(rect.top + rect.height, body_rows),
        );
        if y1 < y0 + 2 || x1 <= x0 {
            continue;
        }
        let width = x1 - x0;
        let text_rows = y1 - y0 - 1;
        // 窓は, 開いているバッファを出している
        let buffer = editor
            .get_buffer(editor.window_buffer(rect.id).unwrap())
            .unwrap();
        // 切る設定なら, 行は折り返さず, 横にずらした桁 (`window-hscroll`) から出す
        let (wrap_width, left) = if display.truncate_lines {
            (usize::MAX / 2, editor.window_hscroll(rect.id))
        } else {
            (width, 0)
        };
        let display = Display {
            whitespace: editor.global_mode("whitespace")
                || buffer.minor_modes().iter().any(|m| m == "whitespace"),
            ..display
        };
        let top = tops.entry(rect.id).or_insert(0);
        // 絞り込んでいれば, 見える範囲の最初の行から
        *top = (*top).max(buffer.first_line());
        let point_line = buffer.line_of_position(buffer.point());
        // カーソルのある画面の行 (隠れた改行でつながった行は, 1 行)
        let point_start = visual_start(buffer, point_line);
        let point_visual = visual_line(buffer, point_start);
        let is_selected = rect.id == selected;
        // shell と端末の出力は, 選んでいないウィンドウでも追いかける
        if is_selected
            || matches!(
                buffer.mode_info().name.as_str(),
                "Shell" | "EShell" | "Term"
            )
        {
            // カーソルの行が見えるように, 一番上の行を直す
            *top = visual_start(buffer, (*top).min(point_start));
            let (in_line, _) = cursor_cell(&point_visual, wrap_width);
            let fits = |top: usize| -> bool {
                let mut above = 0;
                let mut line = top;
                while line < point_start {
                    let visual = visual_line(buffer, line);
                    above += rows_for(&visual.text, wrap_width, display).len();
                    line = visual.next;
                }
                above + in_line < text_rows
            };
            while *top < point_start && !fits(*top) {
                *top = visual_line(buffer, *top).next;
            }
        } else {
            *top = visual_start(buffer, *top);
        }
        let (in_cursor_row, cursor_col) = {
            let (row, col) = cursor_cell(&point_visual, wrap_width);
            (row, col.saturating_sub(left))
        };
        let arrow_line = buffer
            .overlay_arrow()
            .map(|pos| buffer.line_of_position(pos));
        let marked_lines: Vec<usize> = buffer
            .line_marks()
            .into_iter()
            .map(|pos| buffer.line_of_position(pos))
            .collect();
        let misspellings = editor.misspellings(buffer);
        let mut row = 0;
        let mut line = *top;
        while row < text_rows && line < buffer.line_count() {
            let visual = visual_line(buffer, line);
            let text = &visual.text;
            // 隠した文字を除いた行は, 強調や字句の位置が合わないので, 使わない
            let highlighted = || {
                let start = buffer.line_start_position(line);
                let end = start + text.chars().count();
                let mut spans = buffer.highlighted_spans(line);
                let first = misspellings.partition_point(|&(_, to)| to <= start);
                let wrong = misspellings[first..].iter();
                spans.extend(
                    wrong
                        .take_while(|&&(from, _)| from < end)
                        .map(|&(from, to)| (from - start, to - start)),
                );
                spans
            };
            let (marks, tokens) = if visual.changed {
                (Vec::new(), Vec::new())
            } else {
                (
                    wrap_marks(text, wrap_width, &highlighted()),
                    wrap_tokens(text, wrap_width, &buffer.line_token_spans(line)),
                )
            };
            let mut cell_rows = rows_for(text, wrap_width, display);
            let trailing = if display.whitespace && !cell_rows.is_empty() {
                let newline = visual.next < buffer.line_count();
                mark_whitespace(text, wrap_width, &mut cell_rows, newline)
            } else {
                Vec::new()
            };
            for (i, cells) in cell_rows.into_iter().enumerate() {
                if row >= text_rows {
                    break;
                }
                for (x, ch) in cells.into_iter().skip(left).enumerate().take(width) {
                    // 幅の広い文字の, 後ろ半分から出すときは, 空白にする
                    let ch = if x == 0 && ch == '\0' { ' ' } else { ch };
                    let underline = marks
                        .get(i)
                        .and_then(|m| m.get(x + left))
                        .copied()
                        .unwrap_or(false);
                    let token = tokens
                        .get(i)
                        .and_then(|t| t.get(x + left))
                        .copied()
                        .flatten();
                    frame.cells[y0 + row][x0 + x] = Cell {
                        ch,
                        reverse: trailing.contains(&(i, x + left))
                            || token == Some(TokenKind::TermReverse),
                        underline: underline || marked_lines.contains(&line),
                        token,
                    };
                }
                // 行の印は, 端末の Emacs と同じく, 行の先頭の 2 マスに重ねて出す
                if i == 0 && arrow_line == Some(line) && width >= 2 {
                    for (x, ch) in ['=', '>'].into_iter().enumerate() {
                        frame.cells[y0 + row][x0 + x].ch = ch;
                    }
                    // 幅の広い文字の前半を消したら, 後半は空白にする
                    if width > 2 && frame.cells[y0 + row][x0 + 2].ch == '\0' {
                        frame.cells[y0 + row][x0 + 2].ch = ' ';
                    }
                }
                if is_selected && line == point_start && i == in_cursor_row {
                    // 切った行では, 窓の端より先のカーソルは, 端に置く
                    cursor = (y0 + row, x0 + cursor_col.min(width - 1));
                }
                row += 1;
            }
            line = visual.next;
        }
        for (x, ch) in mode_line(buffer, editor.global_mode("line-number"), width)
            .chars()
            .take(width)
            .enumerate()
        {
            frame.cells[y1 - 1][x0 + x] = Cell {
                ch,
                reverse: true,
                underline: false,
                token: None,
            };
        }
    }
    // 最後の行: ミニバッファかエコー領域
    if rows > 0 {
        let last = rows - 1;
        let (text, at) = match minibuffer {
            Some(m) => {
                let before: String = m.input.chars().take(m.cursor).collect();
                let at: usize = m.prompt.chars().chain(before.chars()).map(char_width).sum();
                (format!("{}{}", m.prompt, m.input), Some(at))
            }
            None => (echo.to_string(), None),
        };
        let mut x = 0;
        for c in text.chars() {
            if x + char_width(c) > cols {
                break;
            }
            frame.cells[last][x].ch = c;
            if char_width(c) == 2 {
                frame.cells[last][x + 1].ch = '\0';
            }
            x += char_width(c);
        }
        if let Some(at) = at {
            cursor = (last, at.min(cols.saturating_sub(1)));
        }
    }
    frame.cursor = cursor;
    frame
}
