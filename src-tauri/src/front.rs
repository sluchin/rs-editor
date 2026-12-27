//! 画面 (Tauri) への窓口: 描く内容を `frame` のイベントで送り, 問いと画面だけの操作を `editor-request` のイベントで頼みます.
//! 画面からの入力は, Tauri のコマンド [`session_input`] で受け, エディタのスレッド ([`session::run`]) に渡します.

use rseditor_core::editor::Editor;
use rseditor_core::error::Error;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use rseditor_core::frame::Frame;
use tauri::{AppHandle, Emitter, State};

use crate::commands::{
    choose_init_file, edit_line, init_file_path, startup_options, LineReply, LineRequest,
    EDITOR_REQUEST_EVENT,
};
use crate::scheme::host::Bridge;
use crate::scheme::value::Value;
use crate::session::{self, Front, Input};
use rseditor_core::sync::LockExt;

/// 描く内容を送るイベントの名前.
pub const FRAME_EVENT: &str = "frame";

/// Tauri の画面.
pub struct TauriFront {
    /// アプリ (イベントを送る).
    app: AppHandle,
    /// 返事を待つ仕組み.
    bridge: Arc<Bridge>,
    /// `C-g` を押したのに, まだ処理していないか (`Inputs` と同じもの).
    interrupt: Arc<AtomicBool>,
    /// 答えを待つ間に届いた入力 (`Inputs` と同じもの).
    waiting: Arc<Mutex<VecDeque<Input>>>,
    /// エディタの受け渡し先 (`Inputs` と同じもの).
    editor: SharedEditor,
}

impl Front for TauriFront {
    fn records_session(&self) -> bool {
        true
    }

    fn frame(&self, frame: &Frame) {
        if let Err(error) = self.app.emit(FRAME_EVENT, frame) {
            log::warn!("Could not send a frame: {error}");
        }
    }

    fn request(&self, op: &str, args: Vec<Value>) -> Result<Value, Error> {
        self.bridge.request(op, args, &|request| {
            self.app
                .emit(EDITOR_REQUEST_EVENT, request)
                .map_err(|e| e.to_string())
        })
    }

    fn request_idle(&self, op: &str, args: Vec<Value>, idle: &dyn Fn()) -> Result<Value, Error> {
        self.bridge.request_idle(
            op,
            args,
            &|request| {
                self.app
                    .emit(EDITOR_REQUEST_EVENT, request)
                    .map_err(|e| e.to_string())
            },
            idle,
        )
    }

    fn take_waiting_inputs(&self) -> Vec<Input> {
        self.waiting.lock_recover().drain(..).collect()
    }

    fn interrupted(&self) -> bool {
        self.interrupt.swap(false, Ordering::SeqCst)
    }

    fn share_editor(&self, editor: Arc<Mutex<Editor>>) {
        *self.editor.lock_recover() = Some(editor);
    }
}

/// エディタのスレッドへの入力の送り口 (初めの入力でスレッドを作る).
#[derive(Default)]
pub struct Inputs(
    Mutex<Option<mpsc::Sender<Input>>>,
    /// `C-g` を受けたとき, 順番を待たずに知らせる旗 (キーボードマクロの繰り返しを止める).
    Arc<AtomicBool>,
    /// 答えを待つ間に届いた入力 (タブやウィンドウを押した). エディタが、待つ間に取り出して処理する.
    Arc<Mutex<VecDeque<Input>>>,
    /// エディタ (作る前は `None`).
    SharedEditor,
);

/// エディタのスレッドが作ったエディタを, ほかのコマンドと分け合う場所.
type SharedEditor = Arc<Mutex<Option<Arc<Mutex<Editor>>>>>;

/// ミニバッファの行の編集のキーを, エディタの kill-ring を使って処理します.
///
/// 行の編集のキーでないか, エディタがまだ無ければ `None`.
#[tauri::command]
pub fn minibuffer_edit(edit: LineRequest, inputs: State<'_, Inputs>) -> Option<LineReply> {
    let editor = inputs.3.lock_recover().clone()?;
    let mut editor = editor.lock_recover();
    edit_line(&edit, &mut editor.kill_ring)
}

/// 問いの答えを待つ間でも、すぐ処理する入力か (Emacs で、ミニバッファが開いている間にも、タブやウィンドウを押せる).
pub fn is_waiting_input(input: &Input) -> bool {
    matches!(
        input,
        Input::Point { .. }
            | Input::Minibuffer { .. }
            | Input::SelectTab { .. }
            | Input::MoveTab { .. }
            | Input::CloseTab { .. }
            | Input::Completions { .. }
    ) || matches!(input, Input::Command { name } if name == "tab-new")
}

/// 画面からの入力を, エディタに渡します. 初めの入力のときに, エディタのスレッドを作ります
/// (画面がイベントを受け始めてから, 初期設定ファイルを読み, 描くため).
///
/// # Errors
///
/// スレッドを作れないとき, エディタが止まっているとき.
#[tauri::command]
pub fn session_input(
    input: Input,
    app: AppHandle,
    bridge: State<'_, Arc<Bridge>>,
    inputs: State<'_, Inputs>,
) -> Result<(), String> {
    // `C-g` は, 前のキーを処理している間 (繰り返すマクロなど) にも, エディタに知らせる
    if matches!(&input, Input::Key { key } if key == "C-g") {
        inputs.1.store(true, Ordering::SeqCst);
    }
    // 答えを待っている間は, タブやウィンドウの操作を, エディタの待つ間に処理させる
    if bridge.is_asking() && is_waiting_input(&input) {
        inputs.2.lock_recover().push_back(input);
        // 押したときに、答えが済んでいたら, 普通の入力として渡す
        if bridge.is_asking() {
            return Ok(());
        }
        let late: Vec<Input> = inputs.2.lock_recover().drain(..).collect();
        for input in late {
            session_input_normal(input, &app, &bridge, &inputs)?;
        }
        return Ok(());
    }
    session_input_normal(input, &app, &bridge, &inputs)
}

/// 入力を, 順番を待つ列に入れて, エディタに渡します (初めてなら, スレッドを作る).
fn session_input_normal(
    input: Input,
    app: &AppHandle,
    bridge: &Arc<Bridge>,
    inputs: &Inputs,
) -> Result<(), String> {
    let mut sender = inputs.0.lock_recover();
    if sender.is_none() {
        let (tx, rx) = mpsc::channel();
        let front = Arc::new(TauriFront {
            app: app.clone(),
            bridge: Arc::clone(bridge),
            interrupt: Arc::clone(&inputs.1),
            waiting: Arc::clone(&inputs.2),
            editor: Arc::clone(&inputs.3),
        });
        std::thread::Builder::new()
            .name("session".to_string())
            .spawn(move || {
                if let Err(error) = session::run(
                    front,
                    choose_init_file(startup_options(), init_file_path()).as_deref(),
                    startup_options(),
                    rx,
                    session::AUTO_SAVE_TIMEOUT,
                ) {
                    log::error!("The editor stopped: {error}");
                }
            })
            .map_err(|e| e.to_string())?;
        *sender = Some(tx);
    }
    sender
        .as_ref()
        .expect("the editor thread is started")
        .send(input)
        .map_err(|e| e.to_string())
}
