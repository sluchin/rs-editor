//! 描く内容 (frame): 画面 (Tauri) が描くための, ウィンドウとバッファの状態.
//!
//! コマンドの後に作って, 画面に送ります. ウィンドウは, 見えている行 (折り返し, 字句の色, リージョンなどを
//! 済ませたもの) を送ります. 本文の全体は, 画面が頼んだバッファ (文書のビューア) だけを送ります.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::buffer::Buffer;
use crate::editor::{Editor, WindowConfiguration};
use crate::highlight::TokenKind;
use crate::mode::ModeInfo;
use crate::view::{
    keep_point_visible, place_top, scroll_amount, scrolled_top, wheeled_top, window_rows, Display,
    Pane, ScreenRow, Top,
};
use crate::window::FULL;

/// ウィンドウの描く内容.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindowFrame {
    /// ウィンドウの番号.
    pub id: usize,
    /// 左の位置 (画面の幅に対する %).
    pub left: f64,
    /// 上の位置 (画面の高さに対する %).
    pub top: f64,
    /// 幅 (%).
    pub width: f64,
    /// 高さ (%).
    pub height: f64,
    /// 出しているバッファの名前.
    pub buffer: String,
    /// カーソル (文字の位置).
    pub point: usize,
    /// 見えている行.
    pub rows: Vec<RowFrame>,
    /// カーソルの, 行の番号 (`rows` の中) と, その行の文字の位置. 見えていなければ `None`.
    pub cursor: Option<(usize, usize)>,
    /// 一番上の行 (バッファの行の番号. 0 から).
    pub top_line: usize,
    /// バッファの行の数 (行番号の幅を決める).
    pub lines: usize,
    /// カーソルの行 (1 から数える. モードラインに出す).
    pub line: usize,
    /// カーソルの桁 (行の始めからの文字の数. 0 から数える).
    pub column: usize,
    /// モードラインに出す, 見えている所 (`All`, `Top`, `Bot`, 割合).
    pub position: String,
}

/// 窓の, 画面の 1 行 (自前の表示のため. 位置は, 全て `text` の文字の位置).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowFrame {
    /// バッファの行 (隠れた改行でつながった画面の行の, 始めの行. 0 から).
    pub line: usize,
    /// その画面の行の中の, 折り返した何行目か (0 から).
    pub wrap: usize,
    /// 出す文字 (タブは空白に, 制御文字は `^X` にしたもの).
    pub text: String,
    /// 字句 (始め, 終わり, 種類の名前).
    pub tokens: Vec<(usize, usize, std::borrow::Cow<'static, str>)>,
    /// 強調する正規表現 (`highlight-regexp`) の範囲と, face の名前 (後の強調が後ろ. 空の名前は, 下線).
    pub faces: Vec<(usize, usize, Vec<String>)>,
    /// 下線の範囲 (綴りの誤りの語).
    pub underline: Vec<(usize, usize)>,
    /// 行末の空白の印の範囲 (`whitespace-mode`).
    pub trailing: Vec<(usize, usize)>,
    /// リージョンの範囲 (矩形の領域のときは空).
    pub region: Vec<(usize, usize)>,
    /// リージョンが, 行の終わりの改行を含むか (行の終わりにも色を付ける).
    pub region_eol: bool,
    /// 核が決める印の範囲と, 種類 (`rectangle`: 矩形の領域, `paren-match` と `paren-mismatch`: 括弧の強調).
    pub marks: Vec<(usize, usize, &'static str)>,
    /// 行の印 `=>` (Emacs の `overlay-arrow`) を, この行の始めに出すか.
    pub arrow: bool,
    /// 目印 (`bm-toggle`) を付けた行か.
    pub line_mark: bool,
    /// 最後のコミットから変わった行なら, 変わり方 (`insert`, `change`, `delete`. `diff-hl-mode`).
    pub line_change: Option<&'static str>,
    /// この行に重ねる画像 (ファイル, 画像の中の何行目か, 画像の行の数).
    pub image: Option<(String, usize, usize)>,
}

/// 画面の行に付ける, 窓ごとの印 (行の位置と範囲は, 全て文字の位置).
struct RowMarks {
    /// リージョン (矩形の領域のときは `None`).
    region: Option<(usize, usize)>,
    /// 矩形の領域の, 行ごとの範囲.
    rectangle: Vec<(usize, usize)>,
    /// 強調する括弧の位置と, 種類.
    parens: Vec<(usize, &'static str)>,
    /// 強調する正規表現の, face の名前 (バッファの強調の順).
    faces: Vec<String>,
    /// 行の印 `=>` の行.
    arrow: Option<usize>,
    /// 目印を付けた行.
    marked: Vec<usize>,
    /// 最後のコミットから変わった行 (始め, 終わり, 変わり方).
    changes: Vec<(usize, usize, &'static str)>,
    /// 画像の, 始めの行と, 行の数と, ファイル.
    images: Vec<(usize, usize, String)>,
}

impl RowMarks {
    /// 窓 (選んでいれば `selected`) に出すバッファの印を集めます.
    fn new(editor: &Editor, buffer: &Buffer, selected: bool) -> Self {
        let rectangle = buffer.rectangle_spans();
        let region = buffer
            .mark()
            .filter(|_| buffer.mark_active() && rectangle.is_empty())
            .map(|mark| (mark.min(buffer.point()), mark.max(buffer.point())));
        let show_paren = editor.global_mode("show-paren")
            || buffer.minor_modes().iter().any(|m| m == "show-paren");
        // 括弧の強調は, 選んでいる窓だけ (Emacs と同じ)
        let parens = match (selected && show_paren)
            .then(|| crate::paren::show_paren(buffer))
            .flatten()
        {
            Some(paren) => {
                let kind = if paren.mismatch {
                    "paren-mismatch"
                } else {
                    "paren-match"
                };
                std::iter::once(paren.here)
                    .chain(paren.there)
                    .map(|pos| (pos, kind))
                    .collect()
            }
            None => Vec::new(),
        };
        Self {
            region,
            rectangle,
            parens,
            images: buffer
                .image_lines()
                .into_iter()
                .map(|(line, rows, file)| (line, rows, file.to_string()))
                .collect(),
            faces: buffer
                .highlights()
                .iter()
                .map(|h| h.face.clone())
                .chain(std::iter::once("isearch".to_string()))
                .chain(buffer.range_face_names().into_iter().map(str::to_string))
                .collect(),
            arrow: buffer
                .overlay_arrow()
                .map(|pos| buffer.line_of_position(pos)),
            marked: buffer
                .line_marks()
                .into_iter()
                .map(|pos| buffer.line_of_position(pos))
                .collect(),
            changes: buffer
                .line_changes()
                .into_iter()
                .map(|change| {
                    (
                        buffer.line_of_position(change.from),
                        buffer.line_of_position(change.to),
                        change.kind.name(),
                    )
                })
                .collect(),
        }
    }
}

/// バッファの描く内容.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BufferFrame {
    /// 名前.
    pub name: String,
    /// 本文の版.
    pub version: u64,
    /// 本文の全体 (画面が頼んだバッファ (`FrameBuilder::set_text_buffers`) を, 初めてと, 書き換えた後に送る.
    /// ほかは `None`).
    pub text: Option<String>,
    /// 書き換えたか.
    pub modified: bool,
    /// 読み取り専用か.
    pub read_only: bool,
    /// ファイルのパス.
    pub file: Option<String>,
    /// dired のディレクトリ.
    pub directory: Option<String>,
    /// モードラインに足す文字.
    pub mode_line_info: String,
    /// 文字の大きさの段 (0 は元の大きさ. 1 段は 1.2 倍).
    pub text_scale: i32,
    /// モードラインに出す版管理の状態 (無ければ空).
    pub vc_mode: String,
    /// メジャーモードの情報 (モードラインの名前, Lisp の方言, 字下げ).
    pub mode: ModeInfo,
    /// 効いている副モード (`display-line-numbers`, `hl-line`, `line-number`, `column-number`, `overwrite`, `auto-fill`).
    pub minor_modes: Vec<String>,
}

/// 描く内容.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Frame {
    /// ウィンドウ (左上から).
    pub windows: Vec<WindowFrame>,
    /// 選んでいるウィンドウの番号.
    pub selected: usize,
    /// バッファ (開いた順. 本文は, ウィンドウに出しているものだけ).
    pub buffers: Vec<BufferFrame>,
    /// エコー領域.
    pub message: String,
    /// タブの名前 (タブが 2 つ未満なら空. 空ならタブの行を出さない).
    pub tabs: Vec<String>,
    /// 選んでいるタブの番号.
    pub tab: usize,
    /// 長い行を折り返さずに切るか (Lisp の `truncate-lines`).
    pub truncate_lines: bool,
    /// この桁以上に字下げした行は出さない (Lisp の `selective-display`).
    pub selective_display: Option<usize>,
}

/// フレームに出すもの: ウィンドウの分け方と, ウィンドウごとのバッファ.
struct View {
    /// フレームの名前.
    name: String,
    /// ウィンドウの設定.
    windows: WindowConfiguration,
    /// タブの名前.
    tabs: Vec<String>,
    /// 選んでいるタブの番号.
    tab: usize,
}

impl View {
    /// 全てのフレームに出すもの (選んでいるフレームが先頭).
    fn all(editor: &Editor) -> Vec<View> {
        let ids = editor.window_list();
        let shown = |w: usize| (w, editor.window_buffer(w).unwrap_or_default().to_string());
        let mut views = vec![View {
            name: editor.selected_frame(),
            windows: WindowConfiguration {
                layout: editor.layout().clone(),
                window_buffers: ids.into_iter().map(shown).collect(),
                selected: editor.selected_window(),
            },
            tabs: editor.tab_bar().0.to_vec(),
            tab: editor.tab_bar().1,
        }];
        for frame in editor.other_frames() {
            let windows = frame
                .configuration
                .and_then(|id| editor.window_configuration(id));
            views.extend(windows.map(|windows| View {
                name: frame.name,
                windows,
                tabs: frame.tabs,
                tab: frame.tab,
            }));
        }
        views
    }
}

/// 本文の全体を送ったバッファと, その版 (バッファの名前ごと).
type Sent = HashMap<String, u64>;

/// ウィンドウ (フレームの名前と, ウィンドウの番号).
type WindowKey = (String, usize);

/// ウィンドウの見えている行, カーソル (行の番号と, その行の文字の位置), 一番上の行, 見えている所の名前.
type ShownRows = (Vec<RowFrame>, Option<(usize, usize)>, usize, String);

/// 自前の表示のための, ウィンドウごとの覚え.
#[derive(Debug, Default)]
struct Screens {
    /// 本文の行の数.
    heights: HashMap<WindowKey, usize>,
    /// 本文の桁の数.
    widths: HashMap<WindowKey, usize>,
    /// 一番上の行.
    tops: HashMap<WindowKey, Top>,
    /// 前に作った見えている行と, 横にずらした桁 (押した所の位置を求めるため).
    shown: HashMap<WindowKey, (Vec<ScreenRow>, usize)>,
    /// 出し方の設定 (`truncate-lines` と `selective-display`).
    display: Display,
}

impl Screens {
    /// ウィンドウの一番上の行 (知らなければ, 本文の始め).
    fn top(&self, key: &WindowKey) -> Top {
        self.tops.get(key).copied().unwrap_or_default()
    }

    /// ウィンドウの大きさと, バッファ `buffer` の出し方.
    fn pane(&self, editor: &Editor, key: &WindowKey, buffer: &Buffer) -> Pane {
        let display = self.display.for_window(editor, buffer);
        Pane {
            rows: self.heights.get(key).copied().unwrap_or(20),
            width: if display.truncate_lines {
                usize::MAX / 2
            } else {
                self.widths.get(key).copied().unwrap_or(80).max(1)
            },
            display,
        }
    }
}

/// 描く内容を作るもの (フレームごとに, 前に本文の全体を送ったバッファを覚える).
#[derive(Debug, Default)]
pub struct FrameBuilder {
    /// 画面が本文の全体を頼んだバッファ (文書のビューア).
    texts: HashSet<String>,
    /// フレームの名前ごとの, 本文の全体を送ったバッファと, その版.
    sent: HashMap<String, Sent>,
    /// 自前の表示のための, ウィンドウごとの覚え.
    screens: Screens,
}

impl FrameBuilder {
    /// 作ります.
    pub fn new() -> Self {
        Self::default()
    }

    /// 本文の全体を送るバッファを決めます (文書のビューアに出すバッファ). 書き換えるたびに, 全体を送る.
    pub fn set_text_buffers(&mut self, names: &[String]) {
        self.texts = names.iter().cloned().collect();
    }

    /// ウィンドウの一番上の行 (前に描いたとき. 知らなければ 0).
    pub fn top_line(&self, frame: &str, window: usize) -> usize {
        let key = (frame.to_string(), window);
        self.screens.top(&key).line
    }

    /// 選んでいるウィンドウで, カーソルの行を, 上から `row` 行目 (負なら下から. `None` は真ん中) にします (`recenter`).
    pub fn recenter(&mut self, editor: &Editor, row: Option<i64>) {
        let key = (editor.selected_frame(), editor.selected_window());
        let height = self.screens.heights.get(&key).copied().unwrap_or(20).max(1);
        let row = match row {
            Some(n) if n >= 0 => n as usize,
            Some(n) => height.saturating_sub(n.unsigned_abs() as usize),
            None => height / 2,
        }
        .min(height - 1);
        let buffer = editor.current_buffer();
        let line = buffer.line_of_position(buffer.point());
        self.screens
            .tops
            .insert(key, Top::line(line.saturating_sub(row)));
    }

    /// ウィンドウ `window` を, `lines` 行スクロールします (正なら下の行へ). カーソルが見えなくなれば,
    /// 見えている行に動かします (Emacs のホイールと同じ).
    pub fn scroll(&mut self, editor: &mut Editor, window: usize, lines: i64) {
        let key = (editor.selected_frame(), window);
        let Some(name) = editor.window_buffer(window).map(str::to_string) else {
            return;
        };
        let buffer = editor.get_buffer(&name).expect("window buffer");
        let pane = self.screens.pane(editor, &key, buffer);
        let top = wheeled_top(buffer, self.screens.top(&key), &pane, lines);
        self.screens.tops.insert(key, top);
        let buffer = editor.get_buffer_mut(&name).expect("window buffer");
        keep_point_visible(buffer, top, &pane);
    }

    /// 選んでいるウィンドウを, `scroll-up` (`down` なら `scroll-down`) の引数 `arg` の分だけスクロールします.
    /// カーソルが見えなくなれば, 見えている行に動かします.
    ///
    /// # Errors
    ///
    /// 本文の終わり (始め) がもう見えていれば, `End of buffer` (`Beginning of buffer`).
    pub fn scroll_selected(
        &mut self,
        editor: &mut Editor,
        arg: Option<&crate::scheme::value::Value>,
        down: bool,
    ) -> Result<(), String> {
        let key = (editor.selected_frame(), editor.selected_window());
        let pane = self.screens.pane(editor, &key, editor.current_buffer());
        let buffer = editor.current_buffer_mut();
        // まだ描いていなければ, 描くときと同じに, カーソルの行が見えるように直してから動かす
        let top = place_top(buffer, self.screens.top(&key), &pane, true);
        let lines = scroll_amount(arg, pane.rows.max(1), down);
        let top = scrolled_top(buffer, top, &pane, lines)?;
        self.screens.tops.insert(key, top);
        keep_point_visible(buffer, top, &pane);
        Ok(())
    }

    /// フレームの, ウィンドウごとの本文の行の数を覚えます.
    pub fn set_heights(&mut self, frame: &str, heights: &[(usize, usize)]) {
        for &(window, rows) in heights {
            self.screens
                .heights
                .insert((frame.to_string(), window), rows);
        }
    }

    /// フレームの, ウィンドウごとの本文の桁の数を覚えます.
    pub fn set_widths(&mut self, frame: &str, widths: &[(usize, usize)]) {
        for &(window, cols) in widths {
            self.screens
                .widths
                .insert((frame.to_string(), window), cols);
        }
    }

    /// 出し方の設定 (`truncate-lines` と `selective-display`) を覚えます.
    pub fn set_display(&mut self, truncate_lines: bool, selective_display: Option<usize>) {
        self.screens.display = Display {
            truncate_lines,
            selective_display,
            whitespace: false,
            word_wrap: false,
        };
    }

    /// 前に送った見えている行の, `row` 行目の `column` 文字目 (`RowFrame::text` の文字の位置) の, バッファの位置.
    ///
    /// # Returns
    ///
    /// 文字の位置. 行の文字より右なら, その行の終わり. 見えている行を知らなければ `None`.
    pub fn position_at(
        &self,
        frame: &str,
        window: usize,
        row: usize,
        column: usize,
    ) -> Option<usize> {
        let (rows, left) = self.screens.shown.get(&(frame.to_string(), window))?;
        let row = rows.get(row.min(rows.len().checked_sub(1)?))?;
        let cells: Vec<usize> = (*left..row.cells.len())
            .filter(|&x| x == *left || row.cells[x] != '\0')
            .collect();
        Some(
            cells
                .get(column..)
                .into_iter()
                .flatten()
                .find_map(|&x| row.positions[x])
                .unwrap_or(row.end),
        )
    }

    /// 全ての本文を送り直すようにします (画面を作り直したとき).
    pub fn reset(&mut self) {
        self.sent.clear();
    }

    /// フレームの本文を送り直すようにします (そのフレームの画面を作り直したとき).
    ///
    /// # Arguments
    ///
    /// * `frame` - フレームの名前.
    pub fn reset_frame(&mut self, frame: &str) {
        self.sent.remove(frame);
    }

    /// 選んでいるフレームの描く内容を作ります. ウィンドウに出しているバッファの変更を取り出す.
    ///
    /// # Arguments
    ///
    /// * `editor` - エディタ.
    /// * `message` - エコー領域の文字.
    pub fn build(&mut self, editor: &mut Editor, message: &str) -> Frame {
        self.build_all(editor, message).swap_remove(0).1
    }

    /// 全てのフレームの描く内容を作ります. ウィンドウに出しているバッファの変更を取り出す.
    ///
    /// # Arguments
    ///
    /// * `editor` - エディタ.
    /// * `message` - エコー領域の文字 (選んでいるフレームにだけ出す).
    ///
    /// # Returns
    ///
    /// フレームの名前と描く内容. 選んでいるフレームが先頭.
    pub fn build_all(&mut self, editor: &mut Editor, message: &str) -> Vec<(String, Frame)> {
        let views = View::all(editor);
        let names = editor.buffer_list();
        // 閉じたフレームは, 忘れる
        self.sent
            .retain(|frame, _| views.iter().any(|view| view.name == *frame));
        // 見えている範囲は, 今もそのバッファを出しているウィンドウの分だけを残す
        for name in &names {
            let buffer = editor.get_buffer(name).expect("listed buffer");
            buffer.retain_shown(|frame, window| {
                views.iter().any(|view| {
                    view.name == frame && view.windows.window_buffers.get(&window) == Some(name)
                })
            });
        }
        let mut frames = Vec::new();
        for (i, view) in views.into_iter().enumerate() {
            let sent = self.sent.entry(view.name.clone()).or_default();
            // 消したバッファと, 頼まれなくなったバッファは, 忘れる
            sent.retain(|name, _| names.contains(name) && self.texts.contains(name));
            let message = if i == 0 { message } else { "" };
            let frame = view_frame(
                editor,
                &view,
                &names,
                (&self.texts, sent),
                &mut self.screens,
                message,
            );
            frames.push((view.name, frame));
        }
        frames
    }
}

/// 1 つのフレームの描く内容を作ります.
///
/// # Arguments
///
/// * `(texts, sent)` - 本文の全体を送るバッファと, このフレームに送ったバッファの版.
fn view_frame(
    editor: &mut Editor,
    view: &View,
    names: &[String],
    (texts, sent): (&HashSet<String>, &mut Sent),
    screens: &mut Screens,
    message: &str,
) -> Frame {
    let mut shown: HashMap<usize, ShownRows> = HashMap::new();
    for (&id, name) in &view.windows.window_buffers {
        shown.insert(id, screen_rows(editor, view, id, name, screens));
    }
    let global_modes = editor.global_modes();
    let mut buffers = Vec::new();
    for name in names {
        let buffer = editor.get_buffer(name).expect("listed buffer");
        let version = buffer.version();
        let text = (texts.contains(name) && sent.get(name) != Some(&version)).then(|| {
            sent.insert(name.clone(), version);
            buffer.text()
        });
        buffers.push(BufferFrame {
            name: name.clone(),
            version,
            text,
            modified: buffer.modified(),
            read_only: buffer.read_only(),
            file: buffer.file().map(str::to_string),
            directory: buffer.directory().map(str::to_string),
            mode_line_info: buffer.mode_line_info().to_string(),
            vc_mode: buffer.vc_mode().to_string(),
            text_scale: buffer.text_scale(),
            mode: ModeInfo {
                name: buffer.mode_line_name(),
                ..buffer.mode_info()
            },
            minor_modes: {
                let mut modes = buffer.minor_modes();
                modes.extend(global_modes.iter().cloned());
                modes.sort();
                modes.dedup();
                modes
            },
        });
    }
    let windows = view
        .windows
        .layout
        .rects(FULL)
        .into_iter()
        .map(|r| {
            let name = view.windows.window_buffers[&r.id].clone();
            let buffer = editor.get_buffer(&name).expect("window buffer");
            let mut frame = WindowFrame {
                id: r.id,
                left: r.left,
                top: r.top,
                width: r.width,
                height: r.height,
                point: buffer.point(),
                buffer: name,
                rows: Vec::new(),
                cursor: None,
                top_line: 0,
                lines: buffer.line_count(),
                line: buffer.line_of_position(buffer.point()) + 1,
                column: buffer.point()
                    - buffer.line_start_position(buffer.line_of_position(buffer.point())),
                position: "All".to_string(),
            };
            if let Some((rows, cursor, top_line, position)) = shown.remove(&r.id) {
                frame.position = position;
                frame.rows = rows;
                frame.cursor = cursor;
                frame.top_line = top_line;
            }
            frame
        })
        .collect();
    Frame {
        windows,
        selected: view.windows.selected,
        buffers,
        message: message.to_string(),
        tabs: view.tabs.clone(),
        tab: view.tab,
        truncate_lines: false,
        selective_display: None,
    }
}

/// ウィンドウ `id` (バッファ `name` を出す) の見えている行を作ります. 一番上の行を決め, 見えている範囲をバッファに知らせる.
///
/// # Returns
///
/// 見えている行, カーソル (行の番号と, その行の文字の位置), 一番上の行.
fn screen_rows(
    editor: &Editor,
    view: &View,
    id: usize,
    name: &str,
    screens: &mut Screens,
) -> ShownRows {
    let key = (view.name.clone(), id);
    let buffer = editor.get_buffer(name).expect("window buffer");
    let cols = screens.widths.get(&key).copied().unwrap_or(80).max(1);
    let pane = screens.pane(editor, &key, buffer);
    // 切る設定なら, 行は折り返さず, 横にずらした桁 (`window-hscroll`) から出す
    let left = if pane.display.truncate_lines {
        editor.window_hscroll(id)
    } else {
        0
    };
    // 選んでいる窓と, shell と端末の出力は, カーソルを追いかける
    let follow = id == view.windows.selected || crate::view::follows_output(buffer);
    let top = place_top(buffer, screens.top(&key), &pane, follow);
    screens.tops.insert(key.clone(), top);
    let last = (top.line + pane.rows).min(buffer.line_count());
    buffer.show_range(
        &view.name,
        id,
        buffer.line_start_position(top.line),
        buffer.line_start_position(last),
    );
    let shown = window_rows(buffer, &editor.misspellings(buffer), top, &pane);
    let marks = RowMarks::new(editor, buffer, id == view.windows.selected);
    let rows = shown
        .rows
        .iter()
        .map(|row| row_frame(row, left, cols, &marks))
        .collect();
    let cursor = shown.cursor.map(|(row, col)| {
        let col = col.saturating_sub(left).min(cols.saturating_sub(1));
        let cells = &shown.rows[row].cells;
        let chars = (left..(left + col).min(cells.len()))
            .filter(|&x| x == left || cells[x] != '\0')
            .count();
        (row, chars)
    });
    let position = position_name(buffer, &shown.rows);
    screens.shown.insert(key, (shown.rows, left));
    (rows, cursor, top.line, position)
}

/// 見えている所の名前を返します (Emacs のモードラインの `%p` に当たる).
///
/// # Arguments
///
/// * `buffer` - バッファ.
/// * `rows` - 見えている行.
///
/// # Returns
///
/// 全て見えていれば `All`, 始めが見えていれば `Top`, 終わりが見えていれば `Bot`, ほかは上の割合.
fn position_name(buffer: &Buffer, rows: &[ScreenRow]) -> String {
    // 行を出せないほど低い窓は, 全て見えている扱い
    let top = rows
        .first()
        .is_none_or(|row| row.line == 0 && row.wrap == 0);
    // 折り返した行は, 最後まで出ていれば. 閉じた見出しの行は, 隠れた行も含む
    let bottom = rows
        .last()
        .is_none_or(|row| row.last && row.end >= buffer.zv());
    match (top, bottom) {
        (true, true) => "All".to_string(),
        (true, false) => "Top".to_string(),
        (false, true) => "Bot".to_string(),
        (false, false) => {
            let start = buffer.line_start_position(rows[0].line);
            format!("{}%", start * 100 / buffer.len().max(1))
        }
    }
}

/// 同じ値が続く範囲 (始め, 終わり, 値).
fn runs<T: PartialEq + Copy>(values: &[T]) -> Vec<(usize, usize, T)> {
    let mut out: Vec<(usize, usize, T)> = Vec::new();
    for (i, &value) in values.iter().enumerate() {
        match out.last_mut() {
            Some(last) if last.1 == i && last.2 == value => last.1 = i + 1,
            _ => out.push((i, i + 1, value)),
        }
    }
    out
}

/// 画面の行を, 画面に送る形にします (横にずらした桁 `left` から, 桁の数 `cols` まで).
fn row_frame(row: &ScreenRow, left: usize, cols: usize, marks: &RowMarks) -> RowFrame {
    // 幅の広い文字の 2 つ目のマスは, 文字にしない. 後ろ半分から出すときは, 空白にする
    let cells: Vec<usize> = (left..row.cells.len().min(left + cols))
        .filter(|&x| x == left || row.cells[x] != '\0')
        .collect();
    let text = cells
        .iter()
        .map(|&x| {
            if row.cells[x] == '\0' {
                ' '
            } else {
                row.cells[x]
            }
        })
        .collect();
    let flags = |f: &dyn Fn(usize) -> bool| -> Vec<(usize, usize)> {
        let values: Vec<bool> = cells.iter().map(|&x| f(x)).collect();
        runs(&values)
            .into_iter()
            .filter(|r| r.2)
            .map(|(from, to, _)| (from, to))
            .collect()
    };
    let kinds: Vec<Option<TokenKind>> = cells.iter().map(|&x| row.tokens[x]).collect();
    let region = marks.region;
    let bits: Vec<u64> = cells.iter().map(|&x| row.faces[x]).collect();
    let faces = runs(&bits)
        .into_iter()
        .filter(|r| r.2 != 0)
        .map(|(from, to, bits)| {
            let names = (0..marks.faces.len().min(64))
                .filter(|n| bits & 1 << n != 0)
                .map(|n| marks.faces[n].clone())
                .collect();
            (from, to, names)
        })
        .collect();
    // 矩形の領域と, 括弧の強調 (文字の位置で決まる)
    let mark_kinds: Vec<Option<&'static str>> = cells
        .iter()
        .map(|&x| {
            let pos = row.positions[x]?;
            if let Some(&(_, kind)) = marks.parens.iter().find(|(p, _)| *p == pos) {
                return Some(kind);
            }
            let inside = |&(from, to): &(usize, usize)| from <= pos && pos < to;
            marks.rectangle.iter().any(inside).then_some("rectangle")
        })
        .collect();
    RowFrame {
        line: row.line,
        wrap: row.wrap,
        text,
        tokens: runs(&kinds)
            .into_iter()
            .filter_map(|(from, to, kind)| kind.map(|kind| (from, to, kind.css_class())))
            .collect(),
        faces,
        underline: flags(&|x| row.misspelled[x]),
        trailing: flags(&|x| row.trailing[x]),
        region: flags(&|x| {
            region.is_some_and(|(from, to)| row.positions[x].is_some_and(|p| from <= p && p < to))
        }),
        region_eol: row.last && region.is_some_and(|(from, to)| from <= row.end && row.end < to),
        marks: runs(&mark_kinds)
            .into_iter()
            .filter_map(|(from, to, kind)| kind.map(|kind| (from, to, kind)))
            .collect(),
        arrow: row.wrap == 0 && marks.arrow == Some(row.line),
        line_mark: marks.marked.contains(&row.line),
        image: marks
            .images
            .iter()
            .find(|(line, rows, _)| (*line..line + rows).contains(&row.line))
            .filter(|_| row.wrap == 0)
            .map(|(line, rows, file)| (file.clone(), row.line - line, *rows)),
        line_change: marks
            .changes
            .iter()
            .find(|&&(from, to, _)| from <= row.line && row.line <= to)
            .map(|&(_, _, kind)| kind),
    }
}
