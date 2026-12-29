//! 描く内容 (frame): 画面 (Tauri) が描くための, ウィンドウとバッファの状態.
//!
//! コマンドの後に作って, 画面に送ります. 本文は, 前に送ったバッファなら変更だけ (UTF-16 の位置) を,
//! 初めて送るバッファと, 読み直したバッファは全体を送ります.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

use crate::buffer::{Buffer, Changes, Highlight, TextChange};
use crate::editor::{Editor, WindowConfiguration};
use crate::highlight::Span;
use crate::mode::ModeInfo;
use crate::search::translate_js;
use crate::syntax::Dialect;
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
    /// カーソル (UTF-16 の位置).
    pub point: usize,
    /// リージョンの端 (マークを使っているときだけ. UTF-16 の位置).
    pub mark: Option<usize>,
    /// 矩形の領域の, 行ごとの範囲 (`rectangle-mark-mode`. UTF-16 の位置. 矩形でなければ空).
    pub rectangle: Vec<(usize, usize)>,
}

/// 強調する正規表現 (Lisp の `highlight-regexp`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HighlightFrame {
    /// 正規表現 (画面の JavaScript の書き方).
    pub regexp: String,
    /// face の名前.
    pub face: String,
    /// 色付けする括弧の番号.
    pub group: usize,
    /// 大文字と小文字を区別しないか.
    pub fold: bool,
}

/// シンタックスハイライトの字句 (種類と範囲).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TokenFrame {
    /// 始まり (UTF-16 の位置).
    pub from: usize,
    /// 終わり (UTF-16 の位置. この位置の文字は含まない).
    pub to: usize,
    /// 種類の名前 (`comment`, `keyword` など. `TokenKind::name`).
    pub kind: &'static str,
}

/// 表示だけを置き換える範囲 (UTF-16 の位置).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreviewFrame {
    /// 始め.
    pub from: usize,
    /// 終わり (含まない).
    pub to: usize,
    /// 出す文字.
    pub text: String,
}

/// 最後のコミットから変わった所 (行の始めの位置. UTF-16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineChangeFrame {
    /// 始めの行.
    pub from: usize,
    /// 終わりの行 (この行も含む).
    pub to: usize,
    /// 変わり方 (`insert`, `change`, `delete`).
    pub kind: &'static str,
}

/// バッファの描く内容.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BufferFrame {
    /// 名前.
    pub name: String,
    /// 本文の版.
    pub version: u64,
    /// 本文の全体 (初めて送るときと, 読み直したとき. ほかは `None`).
    pub text: Option<String>,
    /// 前に送ってからの変更 (全体を送るときと, ウィンドウに出していないときは空).
    pub changes: Vec<TextChange>,
    /// 書き換えたか.
    pub modified: bool,
    /// 読み取り専用か.
    pub read_only: bool,
    /// ファイルのパス.
    pub file: Option<String>,
    /// dired のディレクトリ.
    pub directory: Option<String>,
    /// 行の印 `=>` を出す位置 (UTF-16 の位置).
    pub arrow: Option<usize>,
    /// 目印を付けた行の位置 (`bm-toggle`. UTF-16 の位置).
    pub line_marks: Vec<usize>,
    /// 最後のコミットから変わった所 (`diff-hl-mode`).
    pub line_changes: Vec<LineChangeFrame>,
    /// モードラインに足す文字.
    pub mode_line_info: String,
    /// 文字の大きさの段 (0 は元の大きさ. 1 段は 1.2 倍).
    pub text_scale: i32,
    /// 強調する正規表現.
    pub highlights: Vec<HighlightFrame>,
    /// 表示だけを置き換える範囲 (`string-rectangle` の入力中の結果).
    pub previews: Vec<PreviewFrame>,
    /// シンタックスハイライトの字句と, 綴りの誤りの語 (`misspelled`). `None` なら, 前に送ったものと同じ.
    pub tokens: Option<Vec<TokenFrame>>,
    /// メジャーモードの情報 (モードラインの名前, Lisp の方言, 字下げ).
    pub mode: ModeInfo,
    /// 効いている副モード (`visual-line`, `display-line-numbers`, `hl-line`, `line-number`, `column-number`, `overwrite`, `auto-fill`).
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

    /// バッファを出しているか.
    fn shows(&self, name: &str) -> bool {
        self.windows.window_buffers.values().any(|b| b == name)
    }
}

/// 字句の元 (バッファが覚えている結果. 同じものなら, 送り直さない).
#[derive(Debug, Default)]
struct Tokens {
    spans: Arc<Vec<Span>>,
    misspellings: Arc<Vec<(usize, usize)>>,
}

impl Tokens {
    fn same(&self, other: &Tokens) -> bool {
        fn same<T>(a: &Arc<Vec<T>>, b: &Arc<Vec<T>>) -> bool {
            Arc::ptr_eq(a, b) || (a.is_empty() && b.is_empty())
        }
        same(&self.spans, &other.spans) && same(&self.misspellings, &other.misspellings)
    }
}

/// 前に送ったものの覚え (バッファの名前ごと).
type Sent = HashMap<String, Tokens>;

/// 描く内容を作るもの (フレームごとに, 前に本文と字句を送ったバッファを覚える).
#[derive(Debug, Default)]
pub struct FrameBuilder {
    /// フレームの名前ごとの, 本文を送ったバッファ (送った後の変更は, 全て送ってある) と, 送った字句.
    sent: HashMap<String, Sent>,
}

impl FrameBuilder {
    /// 作ります.
    pub fn new() -> Self {
        Self::default()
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
        // 変更は 1 度しか取り出せないので, どのフレームが出していても, 先に取り出して分け合う. 全体を送るものは `None`
        let mut taken: HashMap<String, Option<Vec<TextChange>>> = HashMap::new();
        for name in &names {
            if views.iter().any(|view| view.shows(name)) {
                let buffer = editor.get_buffer_mut(name).expect("listed buffer");
                let changes = match buffer.take_changes() {
                    Changes::Edits(changes) => Some(changes),
                    _ => None,
                };
                taken.insert(name.clone(), changes);
            }
        }
        // 閉じたフレームは, 忘れる
        self.sent
            .retain(|frame, _| views.iter().any(|view| view.name == *frame));
        let mut frames = Vec::new();
        for (i, view) in views.into_iter().enumerate() {
            let sent = self.sent.entry(view.name.clone()).or_default();
            // 消したバッファと, ほかのフレームだけが変更を受け取ったバッファは, 忘れる
            sent.retain(|name, _| {
                names.contains(name)
                    && (view.shows(name)
                        || taken
                            .get(name)
                            .is_none_or(|c| c.as_ref().is_some_and(Vec::is_empty)))
            });
            let message = if i == 0 { message } else { "" };
            let frame = view_frame(editor, &view, &names, sent, &taken, message);
            frames.push((view.name, frame));
        }
        frames
    }
}

/// 1 つのフレームの描く内容を作ります.
fn view_frame(
    editor: &mut Editor,
    view: &View,
    names: &[String],
    sent: &mut Sent,
    taken: &HashMap<String, Option<Vec<TextChange>>>,
    message: &str,
) -> Frame {
    let global_modes = editor.global_modes();
    let mut buffers = Vec::new();
    for name in names {
        let misspellings = if view.shows(name) {
            let buffer = editor.get_buffer(name).expect("listed buffer");
            editor.misspellings(buffer)
        } else {
            Default::default()
        };
        let buffer = editor.get_buffer_mut(name).expect("listed buffer");
        let (text, changes) = if view.shows(name) {
            match (&taken[name], !sent.contains_key(name)) {
                (Some(changes), false) => (None, changes.clone()),
                _ => (Some(buffer.text()), Vec::new()),
            }
        } else {
            (None, Vec::new())
        };
        let tokens = if view.shows(name) {
            let now = Tokens {
                spans: buffer.token_spans(),
                misspellings,
            };
            // 端末の色 (`faces`) は, 本文を書き換えても同じものなので, 本文の変更も見る (UTF-16 の位置が変わる)
            let unchanged = text.is_none()
                && changes.is_empty()
                && sent.get(name).is_some_and(|old| old.same(&now));
            let frames = (!unchanged).then(|| token_frames(buffer, &now));
            sent.insert(name.clone(), now);
            frames
        } else {
            None
        };
        buffers.push(BufferFrame {
            name: name.clone(),
            version: buffer.version(),
            text,
            changes,
            modified: buffer.modified(),
            read_only: buffer.read_only(),
            file: buffer.file().map(str::to_string),
            directory: buffer.directory().map(str::to_string),
            arrow: buffer.overlay_arrow().map(|pos| buffer.utf16_position(pos)),
            mode_line_info: buffer.mode_line_info().to_string(),
            line_marks: buffer
                .line_marks()
                .into_iter()
                .map(|pos| buffer.utf16_position(pos))
                .collect(),
            line_changes: buffer
                .line_changes()
                .into_iter()
                .map(|change| LineChangeFrame {
                    from: buffer.utf16_position(change.from),
                    to: buffer.utf16_position(change.to),
                    kind: change.kind.name(),
                })
                .collect(),
            text_scale: buffer.text_scale(),
            previews: buffer
                .previews()
                .iter()
                .map(|(from, to, text)| PreviewFrame {
                    from: buffer.utf16_position(*from),
                    to: buffer.utf16_position(*to),
                    text: text.clone(),
                })
                .collect(),
            highlights: buffer
                .highlights()
                .iter()
                .map(|h| highlight_frame(h, buffer.dialect()))
                .collect(),
            mode: buffer.mode_info(),
            minor_modes: {
                let mut modes = buffer.minor_modes();
                modes.extend(global_modes.iter().cloned());
                modes.sort();
                modes.dedup();
                modes
            },
            tokens,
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
            let utf16 = |pos: usize| buffer.utf16_position(pos);
            WindowFrame {
                id: r.id,
                left: r.left,
                top: r.top,
                width: r.width,
                height: r.height,
                point: utf16(buffer.point()),
                mark: buffer.mark().filter(|_| buffer.mark_active()).map(utf16),
                rectangle: buffer
                    .rectangle_spans()
                    .into_iter()
                    .map(|(from, to)| (utf16(from), utf16(to)))
                    .collect(),
                buffer: name,
            }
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

/// 強調する正規表現の描く内容.
fn highlight_frame(h: &Highlight, dialect: Dialect) -> HighlightFrame {
    // Emacs の書き方は, 画面の JavaScript の書き方に直す (誤りは, 画面が捨てる)
    let regexp = if h.js {
        h.regexp.clone()
    } else {
        translate_js(&h.regexp, dialect).unwrap_or_else(|_| h.regexp.clone())
    };
    HighlightFrame {
        regexp,
        fold: !h.js && h.fold,
        face: h.face.clone(),
        group: h.group,
    }
}

/// 画面に送る字句 (位置は UTF-16).
fn token_frames(buffer: &Buffer, tokens: &Tokens) -> Vec<TokenFrame> {
    let frame = |from: usize, to: usize, kind| TokenFrame {
        from: buffer.utf16_position(from),
        to: buffer.utf16_position(to),
        kind,
    };
    tokens
        .spans
        .iter()
        .map(|span| frame(span.start, span.end, span.kind.name()))
        // 誤りの語は, ほかの字句と重なってよい字句として送る (`flyspell-mode`)
        .chain(
            tokens
                .misspellings
                .iter()
                .map(|&(from, to)| frame(from, to, "misspelled")),
        )
        .collect()
}
