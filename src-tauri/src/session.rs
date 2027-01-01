//! 画面 (Tauri) のエディタ: 核のエディタとコマンドループを持ち, 画面からの入力 (キー, 文字, クリック) を
//! 順に処理して, 描く内容 ([`Frame`]) を画面に送ります.
//!
//! 問い (`read-string`, `completing-read`, `read-key` など) と, 画面だけの操作 (色, フォント, スクロール) は,
//! 画面に頼みます ([`Front`]). Tauri に依存する部分 (イベントとスレッド) は [`crate::commands`] に置きます.

use rseditor_core::command_loop::minibuffer_changed;
use rseditor_core::error::Error;
use rseditor_core::line_edit::{completions_code, lisp_string, COMPLETIONS_HIDE};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rseditor_core::command_loop::{read_key_name, CommandLoop, LoopUi};
use rseditor_core::editor::Editor;
use rseditor_core::frame::{Frame, FrameBuilder};
use rseditor_core::kbd_macro::STEP_KEY;
use rseditor_core::keymap::{buffer_keymap, lookup_in, Keymap, Lookup};
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;
use rseditor_core::startup::Options;
use rseditor_core::sync::LockExt;
use rseditor_core::syntax::Dialect;
use serde::Deserialize;

/// *scratch* バッファの始めの本文 (Emacs と同じ).
pub const SCRATCH_TEXT: &str =
    ";; This buffer is for text that is not saved, and for Lisp evaluation.
;; To create a file, visit it with C-x C-f and enter text in its buffer.
";

/// メッセージを書き溜めるバッファの名前 (Emacs と同じ).
pub use rseditor_core::editor::MESSAGES_BUFFER;

/// 覚えておく最近のキーの数 (Emacs の `recent-keys` と同じ).
const RECENT_KEYS_MAX: usize = 300;

/// 画面: 描く内容を受け取り, 問いと画面だけの操作に答える.
pub trait Front: Send + Sync {
    /// 自動保存のファイルの一覧 (`recover-session` が読む) を書くか. 画面のアプリだけが書く.
    fn records_session(&self) -> bool;

    /// 選んでいるフレームの描く内容を送ります.
    fn frame(&self, frame: &Frame);

    /// 選んでいないフレームの描く内容を送ります (フレームごとに OS のウィンドウを持つ画面だけが使う).
    fn other_frame(&self, name: &str, frame: &Frame);

    /// フレームの一覧と, 選んでいるフレームを知らせます. 画面は, 一覧に合わせて OS のウィンドウを開け閉めします.
    /// 描くたびに, 描く内容の前に呼びます.
    fn show_frames(&self, names: &[String], selected: &str);

    /// 使う人が, フレームのウィンドウを選んだことを知らせます (画面が, もう一度前に出さないように).
    fn frame_focused(&self, name: &str);

    /// 問いと画面だけの操作を頼み, 返事を待ちます.
    ///
    /// # Errors
    ///
    /// 画面が失敗を返したとき (`C-g` でやめたときは `Quit`).
    fn request(&self, op: &str, args: Vec<Value>) -> Result<Value, Error>;

    /// 問いを頼み、答えを待ちます. 待つ間は、`idle` を何度も呼びます (答えを待つ間にも、タブやウィンドウを押せるように).
    ///
    /// # Errors
    ///
    /// 画面が失敗を返したとき (`C-g` でやめたときは `Quit`).
    fn request_idle(&self, op: &str, args: Vec<Value>, idle: &dyn Fn()) -> Result<Value, Error>;

    /// 答えを待つ間に、画面から届いた入力を取り出します (取り出したものは、忘れる).
    fn take_waiting_inputs(&self) -> Vec<Input>;

    /// 画面で `C-g` を押したか (押していれば, 押したことを忘れて `true`).
    /// 入力の列で `C-g` が順番を待っている間も, キーボードマクロの繰り返しを止めるため.
    fn interrupted(&self) -> bool;

    /// エディタを受け取ります. ミニバッファの行の編集が, エディタの kill-ring を使う.
    fn share_editor(&self, _editor: Arc<Mutex<Editor>>) {}
}

/// 画面からの入力.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Input {
    /// キー (Emacs の書き方. `C-x`, `a`, `RET`).
    Key {
        /// キー.
        key: String,
    },
    /// 文字 (日本語の入力で確定した文字など. 1 回の入力として入れる).
    Text {
        /// 文字.
        text: String,
    },
    /// クリック: ウィンドウを選び, 見えている行の `row` 行目の `column` 文字目に, カーソルを動かす.
    /// ドラッグで選んだときは, 始めた所にマークを置く.
    Click {
        /// ウィンドウの番号.
        window: usize,
        /// 見えている行の番号 (上から, 0 から).
        row: usize,
        /// その行の, 文字の位置.
        column: usize,
        /// ドラッグを始めた所 (行の番号と, 文字の位置. クリックだけなら無し).
        #[serde(default)]
        anchor: Option<(usize, usize)>,
        /// 続けて押した回数 (2 なら語を, 3 なら行を選ぶ. 省けば 1).
        #[serde(default)]
        count: usize,
    },
    /// ホイール: ウィンドウを `lines` 行スクロールする (正なら下の行へ).
    Scroll {
        /// ウィンドウの番号.
        window: usize,
        /// 行の数.
        lines: i64,
    },
    /// 本文の全体を送るバッファ (文書のビューアに出すもの. 空ならどれも送らない).
    Viewer {
        /// バッファの名前.
        names: Vec<String>,
    },
    /// コマンドを名前で動かす (`M-x` を経ない. サイドバーやメニューから).
    Command {
        /// コマンドの名前.
        name: String,
    },
    /// ファイルを開く (サイドバーから).
    FindFile {
        /// パス.
        path: String,
    },
    /// タブを選ぶ (タブの行から).
    SelectTab {
        /// タブの番号 (1 から).
        number: usize,
    },
    /// タブを動かす (タブの行で、ドラッグして).
    MoveTab {
        /// 動かすタブの番号 (1 から).
        from: usize,
        /// 動かした先の番号 (1 から).
        to: usize,
    },
    /// 問いの入力が変わった (`string-rectangle` の結果を見せる).
    Minibuffer {
        /// 入力.
        input: String,
    },
    /// タブを閉じる (タブの行の「×」から).
    CloseTab {
        /// タブの番号 (1 から).
        number: usize,
    },
    /// ウィンドウの見えている行の数 (`window-body-height`. ウィンドウの番号と行の数).
    Resize {
        /// ウィンドウごとの行の数.
        heights: Vec<(usize, usize)>,
    },
    /// ウィンドウの本文の桁数 (`M-x term` の端末の幅. ウィンドウの番号と桁数).
    Widths {
        /// ウィンドウごとの桁数.
        widths: Vec<(usize, usize)>,
    },
    /// 描く内容を, 本文の全体から送り直す (画面を読み直したとき).
    Redraw,
    /// OS のウィンドウを選んだ (そのフレームを選ぶ).
    Focus,
    /// OS のウィンドウを閉じる. 最後の 1 つなら, エディタを終わる (保存していないバッファがあれば, 聞く).
    CloseWindow,
    /// サーバーに頼みが届いた (ほかのプログラムがファイルを開くなど. 画面ではなく, サーバーが送る).
    Server,
    /// フレームのウィンドウから届いた入力 (画面の窓口が, 送り元の名前を付ける).
    InFrame {
        /// フレームの名前.
        frame: String,
        /// 入力.
        input: Box<Input>,
    },
    /// ミニバッファの補完の候補を, `*Completions*` のウィンドウに出す (空なら閉じる. 問いの答えを待つ間に届く).
    Completions {
        /// 候補.
        items: Vec<String>,
        /// 選んでいる候補の位置 (選んでいなければ無し).
        #[serde(default)]
        selected: Option<usize>,
        /// 候補を出すウィンドウの幅 (文字の数. 候補を並べる列の数を決める).
        #[serde(default = "default_completions_width")]
        width: usize,
    },
}

/// ウィンドウの幅が分からないときの, 候補を並べる幅 (Emacs と同じ 80 桁).
fn default_completions_width() -> usize {
    80
}

/// 画面の状態.
#[derive(Debug, Default)]
struct State {
    /// エコー領域の文字.
    message: String,
    /// 今の入力で, エコー領域に何か出したか (出していなければ, `eldoc` が前の文を替えてよい).
    echoed: bool,
    /// 最近のキー (古いものから).
    recent_keys: VecDeque<String>,
    /// 打ったことにするキー (キーボードマクロ).
    macro_keys: VecDeque<String>,
    /// 失敗するまで繰り返すマクロのキー.
    macro_loop: Vec<String>,
    /// 1 つのキーの問いに, まとめて届いた文字の残り (日本語の入力で確定した文字など). 今の入力の間だけ使う.
    typed_ahead: VecDeque<String>,
    /// 今のキーが, キーボードマクロから来たものか.
    executing_macro: bool,
    /// マクロを止めているか (`C-u C-x q` の再帰編集. キーは画面から読み, マクロに覚えない).
    macro_suspended: bool,
    /// フレームの名前ごとの, ウィンドウの見えている行の数.
    heights: HashMap<String, Vec<(usize, usize)>>,
    /// フレームの名前ごとの, ウィンドウの本文の桁数.
    widths: HashMap<String, Vec<(usize, usize)>>,
    /// 選んでいないフレームに, 前に送った描く内容 (同じなら送らない).
    others: HashMap<String, Frame>,
    /// 長い行を切るか (Lisp の `truncate-lines`).
    truncate_lines: bool,
    /// この桁以上に字下げした行は出さない (Lisp の `selective-display`).
    selective_display: Option<usize>,
    /// 描く内容を作るもの.
    frames: FrameBuilder,
}

/// コマンドループが画面に頼むこと (エディタの核が受けない操作) を受けるもの.
pub struct SessionUi<F: Front> {
    /// 画面.
    front: Arc<F>,
    /// エディタ.
    editor: Arc<Mutex<Editor>>,
    /// キーの割り当て.
    keymap: Arc<Mutex<Keymap>>,
    /// 画面の状態.
    state: Mutex<State>,
}

/// 文字列の引数.
fn text(args: &[Value], i: usize) -> String {
    match args.get(i) {
        Some(Value::String(s)) | Some(Value::Symbol(s)) => s.clone(),
        _ => String::new(),
    }
}

/// 文字列のリスト.
fn strings(items: impl IntoIterator<Item = String>) -> Value {
    Value::List(items.into_iter().map(Value::String).collect())
}

impl<F: Front> SessionUi<F> {
    /// 状態を借ります.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock_recover()
    }

    /// 描く内容を作って画面に送ります.
    pub fn send_frame(&self) {
        let (names, frames) = {
            let mut editor = self.editor.lock_recover();
            let mut state = self.state();
            let message = state.message.clone();
            let (truncate, selective) = (state.truncate_lines, state.selective_display);
            state.frames.set_display(truncate, selective);
            let mut frames = state.frames.build_all(&mut editor, &message);
            // フレームには, 選んでいるバッファの設定を載せる
            let display = rseditor_core::view::Display {
                truncate_lines: truncate,
                selective_display: selective,
                whitespace: false,
                word_wrap: false,
            }
            .for_window(&editor, editor.current_buffer());
            for (_, frame) in &mut frames {
                frame.truncate_lines = display.truncate_lines;
                frame.selective_display = display.selective_display;
            }
            (editor.frame_names(), frames)
        };
        let mut frames = frames.into_iter();
        let (selected, frame) = frames.next().expect("the selected frame");
        self.front.show_frames(&names, &selected);
        self.front.frame(&frame);
        let mut others = HashMap::new();
        for (name, frame) in frames {
            if self.state().others.get(&name) != Some(&frame) {
                self.front.other_frame(&name, &frame);
            }
            others.insert(name, frame);
        }
        self.state().others = others;
    }

    /// エコー領域に出し, *Messages* にも書きます (空の文は, 書かない).
    fn show_message(&self, message: &str) {
        {
            let mut state = self.state();
            state.message = message.to_string();
            state.echoed |= !message.is_empty();
        }
        if !message.is_empty() {
            append_message(&mut self.editor.lock_recover(), message);
        }
    }

    /// 選んでいるウィンドウの, 見えている行の数 (知らなければ 20).
    fn body_height(&self) -> usize {
        let (frame, selected) = {
            let editor = self.editor.lock_recover();
            (editor.selected_frame(), editor.selected_window())
        };
        self.state()
            .heights
            .get(&frame)
            .and_then(|heights| heights.iter().find(|(w, _)| *w == selected))
            .map_or(20, |(_, h)| *h)
    }

    /// 選んでいるウィンドウの本文の桁数 (知らなければ 80).
    fn body_width(&self) -> usize {
        let (frame, selected) = {
            let editor = self.editor.lock_recover();
            (editor.selected_frame(), editor.selected_window())
        };
        self.state()
            .widths
            .get(&frame)
            .and_then(|widths| widths.iter().find(|(w, _)| *w == selected))
            .map_or(80, |(_, w)| *w)
    }

    /// 選んでいるウィンドウの, 上から `row` 行目 (負なら下から. 省くと真ん中) の行の始めへ動きます.
    fn move_to_window_line(&self, row: Option<&Value>) -> Result<Value, Error> {
        let height = self.body_height();
        let (frame, window) = {
            let editor = self.editor.lock_recover();
            (editor.selected_frame(), editor.selected_window())
        };
        // 一番上の行は, 描くときに決める
        self.send_frame();
        let top = self.state().frames.top_line(&frame, window);
        let row = match row {
            Some(Value::Number(n)) if *n >= 0.0 => *n as usize,
            Some(Value::Number(n)) => height.saturating_sub((-n) as usize),
            _ => height / 2,
        }
        .min(height.saturating_sub(1));
        let mut editor = self.editor.lock_recover();
        let buffer = editor.current_buffer_mut();
        let last = buffer.line_count().saturating_sub(1);
        let line = (top + row).min(last);
        let current = buffer.line_of_position(buffer.point());
        buffer.forward_line(line as i64 - current as i64);
        Ok(Value::Number((line - top.min(line)) as f64))
    }

    /// キーボードマクロのキーを 1 つ取ります (繰り返すマクロは, 尽きたら始めから).
    /// `C-g` を押したことを忘れます.
    fn clear_interrupt(&self) {
        self.front.interrupted();
    }

    /// 打ったことにするキーが残っている間に `C-g` を押したら, マクロを止めて `None` を返します.
    fn pop_macro_key(&self) -> Option<String> {
        let mut state = self.state();
        if state.macro_suspended {
            return None;
        }
        if (!state.macro_keys.is_empty() || !state.macro_loop.is_empty())
            && self.front.interrupted()
        {
            state.macro_keys.clear();
            state.macro_loop.clear();
            state.message = "Quit".to_string();
            state.executing_macro = false;
            return None;
        }
        if state.macro_keys.is_empty() && !state.macro_loop.is_empty() {
            state.macro_keys = state.macro_loop.iter().cloned().collect();
        }
        let key = state.macro_keys.pop_front();
        state.executing_macro = key.is_some();
        key
    }
}

/// *Messages* の終わりに 1 行書きます (無ければ読み取り専用で作る).
pub fn append_message(editor: &mut Editor, message: &str) {
    editor.append_message(message);
}

/// クリック (見えている行の `row` 行目の `column` 文字目) で, ウィンドウを選び, カーソルを動かします.
/// `anchor` (ドラッグを始めた所) があれば, そこにマークを置きます. 続けて 2 回押したら語を, 3 回押したら行を
/// (改行を含めて), リージョンにします (Emacs の, マウスのダブルクリックとトリプルクリック).
fn click(
    editor: &mut Editor,
    frames: &rseditor_core::frame::FrameBuilder,
    window: usize,
    (row, column): (usize, usize),
    anchor: Option<(usize, usize)>,
    count: usize,
) {
    let frame = editor.selected_frame();
    let Some(pos) = frames.position_at(&frame, window, row, column) else {
        return;
    };
    let anchor = anchor.and_then(|(row, column)| frames.position_at(&frame, window, row, column));
    if editor.select_window(window).is_ok() {
        let buffer = editor.current_buffer_mut();
        if count >= 2 {
            let line = buffer.line_of_position(pos);
            let start = buffer.line_start_position(line);
            let (from, to) = if count == 2 {
                let text: Vec<char> = buffer.line_text(line).chars().collect();
                let (from, to) = rseditor_core::word::word_bounds(&text, pos - start);
                (start + from, start + to)
            } else {
                (start, buffer.line_start_position(line + 1))
            };
            buffer.push_mark(from, true);
            buffer.set_point(to);
            return;
        }
        match anchor {
            Some(anchor) if anchor != pos => buffer.push_mark(anchor, true),
            _ => buffer.deactivate_mark(),
        }
        buffer.set_point(pos);
    }
}

impl<F: Front> SessionUi<F> {
    /// 1 つのキーの問いの答えから, 初めのキーを取り出します. 文字が続けて届いていれば, 残りを次の問いのために覚えます.
    fn first_key(&self, answer: Value) -> String {
        let Value::List(keys) = answer else {
            return text(&[answer], 0);
        };
        let mut state = self.state();
        state.typed_ahead = (0..keys.len()).map(|i| text(&keys, i)).collect();
        state.typed_ahead.pop_front().unwrap_or_default()
    }

    /// 答えを待つ間に届いた入力 (タブやウィンドウを押した) を処理して, 描きます.
    fn handle_waiting(&self, eval: &dyn Fn(&str) -> Result<String, Error>) {
        let inputs = self.front.take_waiting_inputs();
        if inputs.is_empty() {
            return;
        }
        for input in inputs {
            let code = match input {
                #[rustfmt::skip]
                Input::Click { window, row, column, anchor, count } => {
                    let mut editor = self.editor.lock_recover();
                    let frames = &self.state().frames;
                    click(&mut editor, frames, window, (row, column), anchor, count);
                    continue;
                }
                #[rustfmt::skip]
                Input::Completions { items, selected, width } => completions_code(&items, selected, width),
                Input::Minibuffer { input } => minibuffer_changed(&input),
                Input::SelectTab { number } => format!("(tab-bar-select-tab {number})"),
                Input::MoveTab { from, to } => format!("(tab-bar-move-tab-to {from} {to})"),
                Input::CloseTab { number } => format!("(tab-close {number})"),
                // 作れるのは、新しいタブだけ (ほかのコマンドは、答えが済んでから)
                _ => "(tab-new)".to_string(),
            };
            if let Err(e) = eval(&code) {
                self.show_message(&e);
            }
        }
        self.send_frame();
    }
}

impl<F: Front> Host for SessionUi<F> {
    fn call_waiting(
        &self,
        op: &str,
        args: Vec<Value>,
        eval: &dyn Fn(&str) -> Result<String, Error>,
    ) -> Result<Value, Error> {
        if !matches!(op, "read-string" | "read-file-name" | "completing-read") {
            return self.call(op, args);
        }
        // 入力を知らせる関数があれば, 画面に, 変わるたびに知らせてもらう (7 つ目の引数)
        let mut args = args;
        if op == "read-string" && eval("(if minibuffer-change-function 1 0)")?.ends_with('1') {
            args.resize(6, Value::Nil);
            args.push(Value::Boolean(true));
        }
        self.send_frame();
        let answer = self
            .front
            .request_idle(op, args, &|| self.handle_waiting(eval));
        // 答えと同時に届いた分も、取りこぼさない
        self.handle_waiting(eval);
        // 補完の候補のウィンドウは、問いが済んだら閉じる
        let _ = eval(COMPLETIONS_HIDE);
        self.send_frame();
        answer
    }

    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, Error> {
        match op {
            "message" => {
                self.show_message(&text(&args, 0));
                Ok(Value::Nil)
            }
            // キーを 1 つ読む (マクロの中ならマクロのキー). C-g は, 許されていなければ, やめる
            "read-key" => {
                let allow_quit = text(&args, 1) == "allow-quit";
                let from_macro = if self.state().executing_macro {
                    std::iter::from_fn(|| self.pop_macro_key()).find(|key| key != STEP_KEY)
                } else {
                    None
                };
                let key = match from_macro {
                    Some(key) => key,
                    None => {
                        let ahead = self.state().typed_ahead.pop_front();
                        let key = match ahead {
                            Some(key) => key,
                            None => {
                                self.send_frame();
                                self.first_key(self.front.request(op, args)?)
                            }
                        };
                        self.note_key(&key);
                        if !self.state().macro_suspended {
                            self.editor.lock_recover().kbd_macro.record(&key);
                        }
                        key
                    }
                };
                if key == "C-g" && !allow_quit {
                    return Err(Error::bare("quit"));
                }
                Ok(Value::String(read_key_name(&key)))
            }
            // eldoc: コマンドが何も出していないときだけ出し, *Messages* には残さない
            "eldoc--show" => {
                let mut state = self.state();
                if !state.echoed {
                    state.message = text(&args, 0);
                }
                Ok(Value::Nil)
            }
            "execute-kbd-macro" => {
                let keys: Vec<String> = match args.first() {
                    Some(Value::List(items)) => items
                        .iter()
                        .map(|v| text(std::slice::from_ref(v), 0))
                        .collect(),
                    _ => Vec::new(),
                };
                let count = match args.get(1) {
                    Some(Value::Number(n)) => *n as usize,
                    _ => 1,
                };
                let mut state = self.state();
                if count == 0 {
                    state.macro_loop = keys;
                } else {
                    let repeated: Vec<String> = keys
                        .iter()
                        .cloned()
                        .cycle()
                        .take(keys.len() * count)
                        .collect();
                    for key in repeated.into_iter().rev() {
                        state.macro_keys.push_front(key);
                    }
                }
                Ok(Value::Nil)
            }
            "executing-kbd-macro-p" => {
                let state = self.state();
                let executing = state.executing_macro && !state.macro_suspended;
                Ok(Value::Boolean(executing))
            }
            "kbd-macro--take" => {
                let keys = self
                    .state()
                    .macro_keys
                    .drain(..)
                    .map(Value::String)
                    .collect();
                Ok(Value::List(keys))
            }
            "kbd-macro--suspend" => {
                let flag = args.first().is_some_and(Value::is_true);
                Ok(Value::Boolean(std::mem::replace(
                    &mut self.state().macro_suspended,
                    flag,
                )))
            }
            // マクロの途中で, 続けるか聞く (キーは, マクロからでなく, 画面から読む). `y` と SPC 以外は, マクロを止める
            "kbd-macro--ask" => {
                self.send_frame();
                // IME で打った文字は, リストで届く. 答えは 1 つなので, 残りは捨てる
                let key = self.first_key(self.front.request("read-key", args)?);
                self.state().typed_ahead.clear();
                let go = key == "y" || key == "SPC";
                if !go {
                    self.stop_macro();
                }
                Ok(Value::Boolean(go))
            }
            // 長い仕事の途中で, 画面を描き直し, `C-g` を押したか確かめる (押したことは忘れる)
            "redisplay" => {
                self.send_frame();
                Ok(Value::Nil)
            }
            "quit-requested-p" => Ok(Value::Boolean(self.front.interrupted())),
            "window-body-height" => Ok(Value::Number(self.body_height() as f64)),
            // 一番上の行は核が持つので, 表示をずらせる
            "window--scrolls-view" => Ok(Value::Boolean(true)),
            "scroll-up" | "scroll-down" => {
                let mut editor = self.editor.lock_recover();
                let mut state = self.state();
                state
                    .frames
                    .scroll_selected(&mut editor, args.first(), op == "scroll-down")?;
                Ok(Value::Nil)
            }
            // 一番上の行は核が持つ
            "recenter" => {
                let row = match args.first() {
                    Some(Value::Number(n)) => Some(*n as i64),
                    _ => None,
                };
                let editor = self.editor.lock_recover();
                self.state().frames.recenter(&editor, row);
                Ok(Value::Nil)
            }
            "term--window-size" => Ok(Value::List(
                vec![
                    Value::Number(self.body_height() as f64),
                    Value::Number(self.body_width() as f64),
                ]
                .into(),
            )),
            "move-to-window-line" => self.move_to_window_line(args.first()),
            "where-is-internal" => Ok(strings(
                self.keymap.lock_recover().keys_for(&text(&args, 0)),
            )),
            "key-binding" => {
                let keys: Vec<String> = text(&args, 0).split(' ').map(str::to_string).collect();
                let local = buffer_keymap(self.editor.lock_recover().current_buffer());
                Ok(
                    match lookup_in(&local, &self.keymap.lock_recover(), &keys) {
                        Lookup::Command(command) => Value::String(command),
                        Lookup::Prefix => Value::Boolean(true),
                        Lookup::Unbound => Value::Boolean(false),
                    },
                )
            }
            "all-key-bindings" => Ok(Value::List(
                self.keymap
                    .lock_recover()
                    .bindings()
                    .into_iter()
                    .map(|(keys, command)| strings([keys, command]))
                    .collect(),
            )),
            "recent-keys" => Ok(strings(self.state().recent_keys.iter().cloned())),
            "editor-command-names" => Ok(Value::List(Vec::new().into())),
            "command" => Err(format!("Undefined command: {}", text(&args, 0)).into()),
            // スクロール, 色, フォント, 隠すこと, 終わること: 画面に頼む
            _ => {
                self.send_frame();
                self.front.request(op, args)
            }
        }
    }
}

impl<F: Front> LoopUi for SessionUi<F> {
    fn echo(&self, text: &str) {
        let mut state = self.state();
        state.message = text.to_string();
        // 空の文は消すだけなので, 出したことにしない
        state.echoed |= !text.is_empty();
    }

    fn say(&self, text: &str) {
        // コマンドの失敗の文 (`Quit` など) も, Emacs と同じく *Messages* に残す (空の文は, 消すだけ)
        if text.is_empty() {
            self.echo(text);
        } else {
            self.show_message(text);
        }
    }

    fn stop_macro(&self) {
        let mut state = self.state();
        state.macro_keys.clear();
        state.macro_loop.clear();
    }

    fn set_display(&self, truncate_lines: bool, selective_display: Option<usize>) {
        let mut state = self.state();
        state.truncate_lines = truncate_lines;
        state.selective_display = selective_display;
    }
}

impl<F: Front> SessionUi<F> {
    /// 画面から読んだキーを, 最近のキーに覚えます.
    fn note_key(&self, key: &str) {
        let mut state = self.state();
        state.recent_keys.push_back(key.to_string());
        if state.recent_keys.len() > RECENT_KEYS_MAX {
            state.recent_keys.pop_front();
        }
    }
}

/// 画面のエディタ.
pub struct Session<F: Front> {
    /// コマンドループ.
    commands: CommandLoop<SessionUi<F>>,
}

impl<F: Front> Session<F> {
    /// 作ります. `*scratch*` (始めの文) と `*Messages*` を作り, エディタの基本のコマンドを読む.
    ///
    /// # Errors
    ///
    /// 基本のコマンドを読めないとき.
    pub fn new(front: Arc<F>) -> Result<Self, Error> {
        let mut editor = Editor::new();
        editor.displays_images = true;
        let scratch = editor.current_buffer_mut();
        scratch.insert(SCRATCH_TEXT);
        scratch.set_modified(false);
        scratch.set_dialect(Dialect::Scheme);
        // 方言を決めるとモードの名前が消えるので, 後で付ける (`C-j` の評価は, このモードのキー)
        scratch.set_mode_name("lisp-interaction-mode");
        let messages = editor.get_buffer_create(MESSAGES_BUFFER);
        messages.set_read_only(true);
        let editor = Arc::new(Mutex::new(editor));
        front.share_editor(editor.clone());
        let keymap = Arc::new(Mutex::new(Keymap::default()));
        let ui = SessionUi {
            front,
            editor: editor.clone(),
            keymap: keymap.clone(),
            state: Mutex::new(State::default()),
        };
        let host = EditorHost::shared(editor, ui);
        let commands = CommandLoop::new(host, rseditor_core::scheme::loadup::evaluator(), keymap)?;
        Ok(Session { commands })
    }

    /// エディタの窓口.
    pub fn host(&self) -> &EditorHost<SessionUi<F>> {
        self.commands.host()
    }

    /// コードを評価し, 失敗したらエコー領域に出します. 終わったら描く (初期設定ファイルを読むときなど).
    pub fn eval(&mut self, code: &str) -> Result<String, Error> {
        let result = self.commands.eval(code);
        if let Err(error) = &result {
            self.host().ui().show_message(error);
        }
        self.commands.sync_lisp_keys();
        self.host().ui().send_frame();
        result
    }

    /// 起動の引数を当てます (`rseditor_core::startup::apply_options`). 初期設定ファイルを読む前に呼びます.
    pub fn apply_startup(&mut self, options: &Options) {
        rseditor_core::startup::apply_options(&self.commands, options);
    }

    /// 起動の引数のファイルを開きます (最後のファイルが, 出ているバッファになる. Emacs と同じ).
    pub fn open_files(&mut self, files: &[String]) {
        for file in rseditor_core::startup::absolute_files(&self.commands, files) {
            let _ = self.eval(&format!("(find-file {file})"));
        }
    }

    /// 前のセッションのバッファを戻します (`desktop-save-mode`). 初期設定ファイルのあとで呼びます.
    pub fn restore_desktop(&mut self, options: &Options) {
        if let Some(error) = rseditor_core::startup::restore_desktop(&self.commands, options) {
            self.host().ui().show_message(&error);
        }
    }

    /// 初期設定ファイルを読みます (`user-init-file` にする). 無ければ何もしません.
    /// 失敗したら, エコー領域と `*Warnings*` に出します (Emacs と同じ).
    pub fn load_init(&mut self, path: Option<&Path>) {
        if let Some(error) = rseditor_core::startup::load_init(&self.commands, path) {
            self.host().ui().show_message(&error);
        }
    }

    /// 設定 (`project-default-root`) で決めたプロジェクトの根を, 画面に知らせます (ターミナルを開く場所に使う).
    /// 決めていなければ, 何も頼みません.
    pub fn send_project_root(&mut self) {
        let root = self.commands.eval("(project--configured-root)");
        if let Some(root) = root.ok().as_deref().and_then(configured_root) {
            let _ = self
                .host()
                .ui()
                .front
                .request("project-root", vec![Value::String(root)]);
        }
    }

    /// 書き換えたファイルのバッファを, 自動保存のファイル (`#名前#`) に書きます (Emacs の `do-auto-save`).
    /// 書いたら, "Auto-saving...done" と出して描きます.
    pub fn auto_save(&mut self) {
        let saved = rseditor_core::files::auto_save(&mut self.host().editor());
        if saved > 0 {
            self.host().ui().show_message("Auto-saving...done");
            self.host().ui().send_frame();
        }
    }

    /// Lisp の式を評価し, 失敗したらエコー領域に出します.
    fn eval_showing_error(&mut self, code: &str) {
        if let Err(e) = self.commands.eval(code) {
            self.host().ui().show_message(&e);
        }
    }

    /// ファイルが外で書き換わっていれば, `auto-revert-mode` のバッファを読み直します (`auto-revert-interval` 秒ごと).
    /// 最後のコミットから変わった行の印 (`diff-hl-mode`) も付け直し, `flyspell-mode` の新しい語を確かめます. どれかが変わったら描きます.
    pub fn auto_revert(&mut self) {
        let reverted = self.commands.eval(
            "(idle-tick auto-revert-tick diff-hl-tick flyspell-tick server-tick mcp-server-tick shell-tick agent-shell-tick)",
        );
        if reverted.is_ok_and(|count| count != "0") {
            self.host().ui().send_frame();
        }
    }

    /// 入力を 1 つ処理して描く内容を送ります.
    pub fn handle(&mut self, input: Input) {
        // 前の問いに余った文字は, 次の入力に残さない
        self.host().ui().state().typed_ahead.clear();
        // 押した所へ動くのと, メニューのコマンドも, 新しい入力
        let typed = matches!(input, Input::Text { .. });
        let pointed = matches!(input, Input::Click { .. } | Input::Command { .. });
        if typed || pointed {
            self.host().ui().state().echoed = false;
        }
        match input {
            Input::Key { key } => {
                self.host().ui().note_key(&key);
                self.key(&key);
                // キーボードマクロのキーが残っていれば, 続けて処理する
                while let Some(key) = self.host().ui().pop_macro_key() {
                    self.key(&key);
                }
            }
            Input::Text { text } => self.commands.self_insert(&text),
            Input::Viewer { names } => self.host().ui().state().frames.set_text_buffers(&names),
            Input::Scroll { window, lines } => {
                let host = self.host();
                let mut editor = host.editor();
                host.ui().state().frames.scroll(&mut editor, window, lines);
            }
            #[rustfmt::skip]
            Input::Click { window, row, column, anchor, count } => {
                {
                    let host = self.host();
                    let mut editor = host.editor();
                    let frames = &host.ui().state().frames;
                    click(&mut editor, frames, window, (row, column), anchor, count);
                }
                self.commands.note_click();
            }
            Input::Command { name } => self.commands.execute(&name),
            Input::FindFile { path } => {
                let code = format!("(find-file {})", Value::String(path));
                self.eval_showing_error(&code);
            }
            Input::SelectTab { number } => {
                self.eval_showing_error(&format!("(tab-bar-select-tab {number})"));
            }
            Input::MoveTab { from, to } => {
                self.eval_showing_error(&format!("(tab-bar-move-tab-to {from} {to})"));
            }
            // 問いが済んだ後に届いた入力は, 捨てる
            Input::Minibuffer { .. } => {}
            Input::CloseTab { number } => {
                self.eval_showing_error(&format!("(tab-close {number})"));
            }
            #[rustfmt::skip]
            Input::Completions { items, selected, width } => {
                self.eval_showing_error(&completions_code(&items, selected, width));
            }
            Input::Resize { heights } => {
                let frame = self.host().editor().selected_frame();
                let mut state = self.host().ui().state();
                state.frames.set_heights(&frame, &heights);
                state.heights.insert(frame, heights);
            }
            Input::Widths { widths } => {
                let frame = self.host().editor().selected_frame();
                let mut state = self.host().ui().state();
                state.frames.set_widths(&frame, &widths);
                state.widths.insert(frame, widths);
            }
            Input::Redraw => {
                let mut state = self.host().ui().state();
                state.frames.reset();
                state.others.clear();
            }
            Input::Focus => {}
            Input::Server => self.eval_showing_error(
                "(server-tick) (mcp-server-tick) (shell-tick) (agent-shell-tick)",
            ),
            Input::CloseWindow => {
                let frame = self.host().editor().selected_frame();
                self.close_frame(&frame);
            }
            Input::InFrame { frame, input } => return self.handle_in_frame(&frame, *input),
        }
        self.host().ui().send_frame();
    }

    /// フレームのウィンドウから届いた入力を処理します. 閉じたフレームの入力は, 捨てる.
    fn handle_in_frame(&mut self, frame: &str, input: Input) {
        let (names, selected) = {
            let editor = self.host().editor();
            (editor.frame_names(), editor.selected_frame())
        };
        if !names.iter().any(|name| name == frame) {
            return;
        }
        match input {
            // 選ばずに済ませるもの (開いたばかりのウィンドウと, 大きさの変わったウィンドウが送る)
            Input::Resize { heights } => {
                let mut state = self.host().ui().state();
                state.frames.set_heights(frame, &heights);
                state.heights.insert(frame.to_string(), heights);
            }
            Input::Widths { widths } => {
                let mut state = self.host().ui().state();
                state.frames.set_widths(frame, &widths);
                state.widths.insert(frame.to_string(), widths);
            }
            Input::Redraw => {
                let mut state = self.host().ui().state();
                state.frames.reset_frame(frame);
                state.others.remove(frame);
            }
            Input::CloseWindow => self.close_frame(frame),
            input => {
                if frame != selected {
                    self.host().ui().front.frame_focused(frame);
                    let name = lisp_string(frame);
                    self.eval_showing_error(&format!("(frame--select-name {name})"));
                }
                return self.handle(input);
            }
        }
        self.host().ui().send_frame();
    }

    /// フレームを閉じます. 最後の 1 つなら, エディタを終わります (保存していないバッファがあれば, 聞く).
    fn close_frame(&mut self, frame: &str) {
        if self.host().editor().frame_names().len() < 2 {
            // 画面の無いエディタ (`--daemon`) は, 隠すだけで, 動き続ける
            let hidden = self.commands.eval("(server--hide-last-frame)");
            if hidden.as_deref() != Ok("#t") {
                self.commands.execute("save-buffers-kill-terminal");
            }
        } else {
            self.eval_showing_error(&format!("(frame--close-name {})", lisp_string(frame)));
        }
    }

    /// キーを 1 つ処理します (キーボードマクロを覚えているなら, 覚える).
    fn key(&mut self, key: &str) {
        // `C-g` の順番が来たので, 押したことを忘れる (マクロを止めたあとも残さない)
        if key == "C-g" {
            self.host().ui().clear_interrupt();
        }
        self.host().ui().state().echoed = false;
        let from_macro = self.host().ui().state().executing_macro;
        if self.commands.at_command_start() {
            self.host().editor().kbd_macro.begin_command();
        }
        if !from_macro {
            self.host().editor().kbd_macro.record(key);
        }
        self.commands.handle_key(key);
        // 画面から読んだキーが 300 個になったら, 自動保存する (Emacs の `auto-save-interval`)
        if !from_macro && rseditor_core::files::note_key(&mut self.host().editor()) {
            self.auto_save();
        }
    }
}

/// `(project--configured-root)` の評価結果 (文字列なら `"/path/"` の形. 無ければ `#f`) から, ディレクトリを取り出します.
///
/// # Arguments
///
/// * `printed` - 評価結果の文字列.
///
/// # Returns
///
/// ディレクトリ (最後の `/` は取る. `/` と `C:/` のような根は残す). 決めていなければ [`None`].
pub fn configured_root(printed: &str) -> Option<String> {
    let quoted = printed.strip_prefix('"')?.strip_suffix('"')?;
    // 出力では, `\` は `\\` に, `"` は `\"` になる. 元に戻す
    let mut dir = String::new();
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => dir.extend(chars.next()),
            other => dir.push(other),
        }
    }
    let trimmed = dir.trim_end_matches('/');
    let is_drive = |s: &str| matches!(s.as_bytes(), [d, b':'] if d.is_ascii_alphabetic());
    Some(if trimmed.is_empty() || is_drive(trimmed) {
        // `C:` は, ドライブの今のディレクトリのことなので, 根の `C:/` のままにする
        format!("{trimmed}/")
    } else {
        trimmed.to_string()
    })
}

/// 入力が無いまま, 自動保存するまでの時間 (Emacs の `auto-save-timeout`).
pub const AUTO_SAVE_TIMEOUT: Duration = rseditor_core::files::AUTO_SAVE_TIMEOUT;

/// 画面のエディタを動かします: 作って, 起動の引数を当て, 初期設定ファイルを読み, 引数のファイルを開き, 描いてから入力を順に処理します.
/// 入力が `auto_save_timeout` の間無ければ自動保存し, 待つ間は 1 秒ごとに, 外で書き換わったファイルを読み直します (`auto-revert-mode`).
/// 入力の送り手が無くなったら, 終わります.
///
/// # Errors
///
/// エディタを作れないとき.
pub fn run<F: Front>(
    front: Arc<F>,
    init_file: Option<&Path>,
    startup: &Options,
    inputs: Receiver<Input>,
    auto_save_timeout: Duration,
) -> Result<(), Error> {
    let records = front.records_session();
    let mut session = Session::new(front)?;
    session.apply_startup(startup);
    session.load_init(init_file);
    if records {
        let _ = session.eval("(files--start-auto-save-list)");
        session.restore_desktop(startup);
    }
    session.send_project_root();
    session.open_files(&startup.files);
    if records {
        rseditor_core::startup::show_startup_screen(&session.commands, startup);
    }
    rseditor_core::startup::start_daemon(&session.commands, startup);
    session.host().ui().send_frame();
    // 入力が無い間は, `IDLE_TICK` ごとに, ファイルの書き換わりを見る. 入力が止まった時間が `auto_save_timeout` になったら, 自動保存する
    let tick = auto_save_timeout.min(rseditor_core::files::IDLE_TICK);
    let mut idle = Duration::ZERO;
    loop {
        match inputs.recv_timeout(tick) {
            Ok(input) => {
                idle = Duration::ZERO;
                session.handle(input);
            }
            Err(RecvTimeoutError::Timeout) => {
                session.auto_revert();
                idle += tick;
                if idle >= auto_save_timeout {
                    idle = Duration::ZERO;
                    session.auto_save();
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

pub use rseditor_core::startup::init_error_text;
