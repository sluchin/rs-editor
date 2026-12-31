//! エディタの状態から画面を作ります: ウィンドウ (本文とモードライン) と, 最後の行 (エコー領域かミニバッファ).

use std::collections::BTreeMap;

use rseditor_core::buffer::Buffer;
use rseditor_core::editor::Editor;
use rseditor_core::highlight::TokenKind;
use rseditor_core::scheme::builtins::char_width;
pub use rseditor_core::view::Display;
use rseditor_core::view::{place_top, window_rows, Pane, Top};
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

/// モードラインの文字 (`line-number-mode` が入っていれば, 行を出す).
fn mode_line(buffer: &Buffer, line_number: bool, width: usize) -> String {
    // 読み取り専用は `%%` (書き換えていれば `%*`)
    let flag = match (buffer.read_only(), buffer.modified()) {
        (true, true) => "%*",
        (true, false) => "%%",
        (false, true) => "**",
        (false, false) => "--",
    };
    let mode = buffer.mode_line_name();
    let line = buffer.line_of_position(buffer.point()) + 1;
    let place = if line_number {
        format!("L{line}   ")
    } else {
        String::new()
    };
    let vc = match buffer.vc_mode() {
        "" => String::new(),
        vc => format!("{vc}  "),
    };
    let mut text = format!("-:{flag}-  {}   {place}{vc}({mode}) ", buffer.name());
    if !buffer.mode_line_info().is_empty() {
        text.push_str(buffer.mode_line_info());
        text.push(' ');
    }
    let used: usize = text.chars().map(char_width).sum();
    format!("{text}{}", "-".repeat(width.saturating_sub(used)))
}

/// 行番号を出す桁の数 (`display-line-numbers-mode` でなければ 0).
fn number_width(editor: &Editor, buffer: &Buffer) -> usize {
    const MODE: &str = "display-line-numbers";
    if !editor.global_mode(MODE) && !buffer.minor_modes().iter().any(|m| m == MODE) {
        return 0;
    }
    // 番号の前後に 1 桁ずつ空ける. 番号は少なくとも 2 桁 (Emacs と同じ)
    buffer.line_count().to_string().len().max(2) + 2
}

/// 本文を折り返す桁の数と, 行番号の桁の数.
fn columns(editor: &Editor, buffer: &Buffer, width: usize) -> (usize, usize) {
    let numbers = number_width(editor, buffer);
    if numbers < width {
        (width - numbers, numbers)
    } else {
        (width, 0)
    }
}

/// ウィンドウ `id` の, 本文の行の数と桁の数を返します (描くときと同じ大きさ. スクロールに使う).
///
/// # Returns
///
/// 行の数と桁の数. ウィンドウが無いか小さすぎれば `None`.
pub fn text_area(editor: &Editor, id: usize, rows: usize, cols: usize) -> Option<(usize, usize)> {
    let top_rows = tab_rows(editor, rows);
    let body_rows = rows.saturating_sub(1 + top_rows);
    let rect = editor
        .layout()
        .rects(FULL)
        .into_iter()
        .find(|r| r.id == id)?;
    let width = to_cells(rect.left + rect.width, cols) - to_cells(rect.left, cols);
    let height = to_cells(rect.top + rect.height, body_rows) - to_cells(rect.top, body_rows);
    let buffer = editor.get_buffer(editor.window_buffer(id)?)?;
    (height > 1 && width > 0).then(|| (height - 1, columns(editor, buffer, width).0))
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
    tops: &mut BTreeMap<usize, Top>,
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
    tops: &mut BTreeMap<usize, Top>,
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
        let display = display.for_window(editor, buffer);
        let (text_width, numbers) = columns(editor, buffer, width);
        // 切る設定なら, 行は折り返さず, 横にずらした桁 (`window-hscroll`) から出す
        let (wrap_width, left) = if display.truncate_lines {
            (usize::MAX / 2, editor.window_hscroll(rect.id))
        } else {
            (text_width, 0)
        };
        let is_selected = rect.id == selected;
        // shell と端末の出力は, 選んでいないウィンドウでも追いかける
        let follow = is_selected || rseditor_core::view::follows_output(buffer);
        let pane = Pane {
            rows: text_rows,
            width: wrap_width,
            display,
        };
        let top = tops.entry(rect.id).or_default();
        *top = place_top(buffer, *top, &pane, follow);
        // 見えている行 (一番上から, 窓の行の数まで) を, バッファに知らせる (規則の色を, そこだけに付けるため)
        let frame_name = editor.selected_frame();
        let name = editor.window_buffer(rect.id).unwrap_or_default();
        buffer.retain_shown(|frame, window| {
            frame != frame_name || editor.window_buffer(window) == Some(name)
        });
        let last = (top.line + text_rows).min(buffer.line_count());
        buffer.show_range(
            &frame_name,
            rect.id,
            buffer.line_start_position(top.line),
            buffer.line_start_position(last),
        );
        let arrow_line = buffer
            .overlay_arrow()
            .map(|pos| buffer.line_of_position(pos));
        let marked_lines: Vec<usize> = buffer
            .line_marks()
            .into_iter()
            .map(|pos| buffer.line_of_position(pos))
            .collect();
        let misspellings = editor.misspellings(buffer);
        let shown = window_rows(buffer, &misspellings, *top, &pane);
        // 本文は, 行番号の右に出す
        let edge = x0;
        let (x0, width) = (x0 + numbers, width - numbers);
        for (row, screen) in shown.rows.iter().enumerate() {
            if numbers > 0 && screen.wrap == 0 {
                let number = format!(" {:>w$} ", screen.line + 1, w = numbers - 2);
                for (x, ch) in number.chars().enumerate() {
                    frame.cells[y0 + row][edge + x].ch = ch;
                }
            }
            for (x, &ch) in screen.cells.iter().skip(left).enumerate().take(width) {
                // 幅の広い文字の, 後ろ半分から出すときは, 空白にする
                let ch = if x == 0 && ch == '\0' { ' ' } else { ch };
                let token = screen.tokens[x + left];
                frame.cells[y0 + row][x0 + x] = Cell {
                    ch,
                    reverse: screen.trailing[x + left]
                        || matches!(token, Some(TokenKind::Term(style)) if style.reverse),
                    underline: screen.underline(x + left)
                        || marked_lines.contains(&screen.line)
                        || matches!(token, Some(TokenKind::Term(style)) if style.underline),
                    token,
                };
            }
            // 行の印は, 端末の Emacs と同じく, 行の先頭の 2 マスに重ねて出す
            if screen.wrap == 0 && arrow_line == Some(screen.line) && width >= 2 {
                for (x, ch) in ['=', '>'].into_iter().enumerate() {
                    frame.cells[y0 + row][x0 + x].ch = ch;
                }
                // 幅の広い文字の前半を消したら, 後半は空白にする
                if width > 2 && frame.cells[y0 + row][x0 + 2].ch == '\0' {
                    frame.cells[y0 + row][x0 + 2].ch = ' ';
                }
            }
        }
        if let (true, Some((row, col))) = (is_selected, shown.cursor) {
            // 切った行では, 窓の端より先のカーソルは, 端に置く
            cursor = (y0 + row, x0 + col.saturating_sub(left).min(width - 1));
        }
        let (x0, width) = (edge, width + numbers);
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
