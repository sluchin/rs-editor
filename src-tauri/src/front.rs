//! 画面 (Tauri) への窓口: 描く内容を `frame` のイベントで送り, 問いと画面だけの操作を `editor-request` のイベントで頼みます.
//! 画面からの入力は, Tauri のコマンド [`session_input`] で受け, エディタのスレッド ([`session::run`]) に渡します.

use rseditor_core::editor::{Editor, FIRST_FRAME};
use rseditor_core::error::Error;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use rseditor_core::frame::Frame;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::commands::{
    choose_init_file, edit_line, init_file_path, startup_options, LineReply, LineRequest,
    EDITOR_REQUEST_EVENT,
};
use crate::scheme::host::{to_json, Bridge, EditorRequest};
use crate::scheme::value::Value;
use crate::session::{self, Front, Input};
use rseditor_core::server::Wake;
use rseditor_core::sync::LockExt;

/// 描く内容を送るイベントの名前.
pub const FRAME_EVENT: &str = "frame";

/// 始めのフレームのウィンドウの名前 (`tauri.conf.json` の既定). ツリー, ターミナル, 更新の知らせは, ここにだけ出す.
/// フレームを閉じても, ウィンドウは隠すだけにする (ターミナルと, ダウンロードした更新を残すため).
const MAIN_WINDOW: &str = "main";

/// 2 つ目からのフレームのウィンドウの名前の始まり (後ろはフレームの名前).
const FRAME_WINDOW: &str = "frame-";

/// 新しいウィンドウの大きさ (`tauri.conf.json` の始めのウィンドウと同じ).
const WINDOW_SIZE: (f64, f64) = (1200.0, 800.0);

/// 始めのウィンドウにだけ頼む操作.
const MAIN_OPS: [&str; 4] = [
    "project-root",
    "toggle-project-tree",
    "terminal-send",
    "kill-emacs",
];

/// 全てのウィンドウに当てる操作 (色とフォント). 新しいウィンドウにも, 開いたときに当てる.
const STYLE_OPS: [&str; 4] = [
    "set-background-color",
    "set-foreground-color",
    "set-font",
    "frame--set-text-scale",
];

/// フレームのウィンドウの名前.
fn window_label(frame: &str) -> String {
    if frame == FIRST_FRAME {
        MAIN_WINDOW.to_string()
    } else {
        format!("{FRAME_WINDOW}{frame}")
    }
}

/// ウィンドウの名前から, フレームの名前を取り出します.
fn frame_name(label: &str) -> &str {
    label.strip_prefix(FRAME_WINDOW).unwrap_or(FIRST_FRAME)
}

/// フレームごとの OS のウィンドウの状態.
///
/// 錠を持ったまま, ウィンドウを開け閉めしない (開け閉めは画面のスレッドを待つが, 画面のスレッドも [`session_input`] で
/// この錠を取るため).
struct Screens {
    /// 選んでいるフレーム.
    selected: String,
    /// 出しているフレーム.
    shown: Vec<String>,
    /// 問いの答えを待っているフレーム.
    asking: Option<String>,
    /// まだイベントを受けられないウィンドウに送るもの (始めの入力が届いたら, 順に送る).
    waiting: HashMap<String, Vec<(&'static str, serde_json::Value)>>,
    /// 当てた色とフォント.
    styles: Vec<(String, Vec<Value>)>,
}

impl Default for Screens {
    fn default() -> Self {
        Screens {
            selected: FIRST_FRAME.to_string(),
            shown: vec![FIRST_FRAME.to_string()],
            asking: None,
            waiting: HashMap::new(),
            styles: Vec::new(),
        }
    }
}

impl Screens {
    /// フレームのウィンドウにイベントを送ります. まだ受けられなければ, 覚えておきます.
    fn send(
        &mut self,
        app: &AppHandle,
        frame: &str,
        event: &'static str,
        payload: serde_json::Value,
    ) -> Result<(), String> {
        if let Some(waiting) = self.waiting.get_mut(frame) {
            waiting.push((event, payload));
            return Ok(());
        }
        app.emit_to(window_label(frame), event, payload)
            .map_err(|e| e.to_string())
    }

    /// ウィンドウがイベントを受けられるようになったので, 覚えておいたものを送ります.
    fn ready(&mut self, app: &AppHandle, frame: &str) {
        for (event, payload) in self.waiting.remove(frame).unwrap_or_default() {
            if let Err(error) = self.send(app, frame, event, payload) {
                log::warn!("Could not send {event} to the frame {frame}: {error}");
            }
        }
    }
}

/// 返事の要らない頼み (番号 0. 画面は返事をしない).
fn one_way(op: &str, args: &[Value]) -> serde_json::Value {
    serde_json::json!({ "id": 0, "op": op, "args": args.iter().map(to_json).collect::<Vec<_>>() })
}

/// フレームのウィンドウを開きます.
fn open_window(app: &AppHandle, frame: &str) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, window_label(frame), WebviewUrl::default())
        .title(format!("rseditor - {frame}"))
        .inner_size(WINDOW_SIZE.0, WINDOW_SIZE.1)
        .build()
}

/// ウィンドウの操作の失敗を, ログに出します.
fn log_failure(what: &str, frame: &str, result: tauri::Result<()>) {
    if let Err(error) = result {
        log::warn!("Could not {what} the window of the frame {frame}: {error}");
    }
}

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
    /// フレームごとの OS のウィンドウ (`Inputs` と同じもの).
    screens: Arc<Mutex<Screens>>,
    /// サーバーに頼みが届いたことを, エディタのスレッドに知らせる関数.
    wake: Wake,
}

impl TauriFront {
    /// フレームのウィンドウを返します.
    fn window(&self, frame: &str) -> Option<WebviewWindow> {
        self.app.get_webview_window(&window_label(frame))
    }

    /// 描く内容を, フレームのウィンドウに送ります.
    fn send_frame(&self, name: &str, frame: &Frame) {
        let sent = serde_json::to_value(frame)
            .map_err(|e| e.to_string())
            .and_then(|payload| {
                let mut screens = self.screens.lock_recover();
                screens.send(&self.app, name, FRAME_EVENT, payload)
            });
        if let Err(error) = sent {
            log::warn!("Could not send a frame: {error}");
        }
    }

    /// 選んでいるフレームのウィンドウを, 前に出すか, 隠します (`--daemon` とサーバーが使う).
    fn set_visible(&self, visible: bool) {
        let frame = self.screens.lock_recover().selected.clone();
        if let Some(window) = self.window(&frame) {
            let done = if visible {
                window
                    .show()
                    .and_then(|()| window.unminimize())
                    .and_then(|()| window.set_focus())
            } else {
                window.hide()
            };
            log_failure("show or hide", &frame, done);
        }
    }

    /// 選んでいるフレームのウィンドウに頼み, 返事を待ちます. 始めのウィンドウの操作は, 始めのウィンドウに頼みます.
    fn ask(&self, op: &str, args: Vec<Value>, idle: Option<&dyn Fn()>) -> Result<Value, Error> {
        if op == "frame--set-visible" {
            self.set_visible(args.first().is_some_and(Value::is_non_nil));
            return Ok(Value::Nil);
        }
        let (target, others) = {
            let mut screens = self.screens.lock_recover();
            let main = MAIN_OPS.contains(&op);
            if op == "toggle-project-tree" && !screens.shown.iter().any(|f| f == FIRST_FRAME) {
                return Err(Error::plain(
                    "The project tree is shown only in the first frame",
                ));
            }
            let target = if main {
                FIRST_FRAME.to_string()
            } else {
                screens.selected.clone()
            };
            if STYLE_OPS.contains(&op) {
                screens.styles.retain(|(name, _)| name != op);
                screens.styles.push((op.to_string(), args.clone()));
                for frame in screens.shown.clone() {
                    if frame != target {
                        let _ = screens.send(
                            &self.app,
                            &frame,
                            EDITOR_REQUEST_EVENT,
                            one_way(op, &args),
                        );
                    }
                }
            }
            if matches!(
                op,
                "read-string" | "read-file-name" | "completing-read" | "read-key"
            ) {
                screens.asking = Some(target.clone());
            }
            let others = screens.shown.iter().filter(|f| *f != FIRST_FRAME).cloned();
            (target, others.collect::<Vec<_>>())
        };
        // 終わるときは, ほかのウィンドウを先に閉じる (残っていると, アプリが終わらない)
        if op == "kill-emacs" {
            for frame in others {
                if let Some(window) = self.window(&frame) {
                    log_failure("close", &frame, window.destroy());
                }
            }
        }
        let send = |request: EditorRequest| {
            let payload = serde_json::to_value(request).map_err(|e| e.to_string())?;
            let mut screens = self.screens.lock_recover();
            screens.send(&self.app, &target, EDITOR_REQUEST_EVENT, payload)
        };
        let answer = match idle {
            Some(idle) => self.bridge.request_idle(op, args, &send, idle),
            None => self.bridge.request(op, args, &send),
        };
        self.screens.lock_recover().asking = None;
        answer
    }
}

impl Front for TauriFront {
    fn records_session(&self) -> bool {
        true
    }

    fn frame(&self, frame: &Frame) {
        let selected = self.screens.lock_recover().selected.clone();
        self.send_frame(&selected, frame);
    }

    fn other_frame(&self, name: &str, frame: &Frame) {
        self.send_frame(name, frame);
    }

    fn show_frames(&self, names: &[String], selected: &str) {
        let (opened, closed, moved) = {
            let mut screens = self.screens.lock_recover();
            let moved = screens.selected != selected;
            if !moved && screens.shown == names {
                return;
            }
            let missing = |from: &[String], other: &[String]| -> Vec<String> {
                from.iter()
                    .filter(|f| !other.contains(f))
                    .cloned()
                    .collect()
            };
            let opened = missing(names, &screens.shown);
            let closed = missing(&screens.shown, names);
            screens.selected = selected.to_string();
            screens.shown = names.to_vec();
            for frame in &closed {
                screens.waiting.remove(frame);
            }
            // 始めのウィンドウは, 隠していただけなので, すぐに受けられる
            for frame in opened.iter().filter(|f| *f != FIRST_FRAME) {
                let styles = screens.styles.iter();
                let styles = styles.map(|(op, args)| (EDITOR_REQUEST_EVENT, one_way(op, args)));
                let styles = styles.collect();
                screens.waiting.insert(frame.clone(), styles);
            }
            (opened, closed, moved)
        };
        for frame in &opened {
            let shown = match self.window(frame) {
                Some(window) => window.show(),
                None => open_window(&self.app, frame).map(|_| ()),
            };
            log_failure("open", frame, shown);
        }
        if moved {
            if let Some(window) = self.window(selected) {
                log_failure("focus", selected, window.set_focus());
            }
        }
        for frame in &closed {
            if let Some(window) = self.window(frame) {
                let hidden = if frame == FIRST_FRAME {
                    window.hide()
                } else {
                    window.destroy()
                };
                log_failure("close", frame, hidden);
            }
        }
    }

    fn frame_focused(&self, name: &str) {
        self.screens.lock_recover().selected = name.to_string();
    }

    fn request(&self, op: &str, args: Vec<Value>) -> Result<Value, Error> {
        self.ask(op, args, None)
    }

    fn request_idle(&self, op: &str, args: Vec<Value>, idle: &dyn Fn()) -> Result<Value, Error> {
        self.ask(op, args, Some(idle))
    }

    fn take_waiting_inputs(&self) -> Vec<Input> {
        self.waiting.lock_recover().drain(..).collect()
    }

    fn interrupted(&self) -> bool {
        self.interrupt.swap(false, Ordering::SeqCst)
    }

    fn share_editor(&self, editor: Arc<Mutex<Editor>>) {
        let mut shared = editor.lock_recover();
        shared.server.wake = Some(self.wake.clone());
        // アプリが XWayland にした設定を, シェルから起動するアプリに引き継がない
        shared.processes.env =
            crate::window_state::child_gdk_backend(crate::window_state::forced_x11())
                .into_iter()
                .collect();
        drop(shared);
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
    /// フレームごとの OS のウィンドウ.
    Arc<Mutex<Screens>>,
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
        Input::Click { .. }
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
    window: WebviewWindow,
    app: AppHandle,
    bridge: State<'_, Arc<Bridge>>,
    inputs: State<'_, Inputs>,
) -> Result<(), String> {
    let frame = frame_name(window.label()).to_string();
    let asking = {
        let mut screens = inputs.4.lock_recover();
        screens.ready(&app, &frame);
        screens.asking.clone().filter(|asking| *asking != frame)
    };
    // ほかのウィンドウで答えを待っている間は, 答えるまで操作できない. 押したら, 問いのウィンドウを前に出す
    if let Some(asking) = asking {
        if !matches!(input, Input::Resize { .. } | Input::Redraw | Input::Focus) {
            if let Some(window) = app.get_webview_window(&window_label(&asking)) {
                log_failure("focus", &asking, window.set_focus());
            }
            return Ok(());
        }
        if matches!(input, Input::Focus) {
            return Ok(());
        }
    }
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
            session_input_normal(&frame, input, &app, &bridge, &inputs)?;
        }
        return Ok(());
    }
    session_input_normal(&frame, input, &app, &bridge, &inputs)
}

/// 入力を, 順番を待つ列に入れて, エディタに渡します (初めてなら, スレッドを作る).
fn session_input_normal(
    frame: &str,
    input: Input,
    app: &AppHandle,
    bridge: &Arc<Bridge>,
    inputs: &Inputs,
) -> Result<(), String> {
    let mut sender = inputs.0.lock_recover();
    if sender.is_none() {
        let (tx, rx) = mpsc::channel();
        let requests = tx.clone();
        let wake = Wake(Arc::new(move || {
            // エディタのスレッドが終わっていれば, 知らせなくてよい
            let _ = requests.send(Input::Server);
        }));
        let front = Arc::new(TauriFront {
            wake,
            app: app.clone(),
            bridge: Arc::clone(bridge),
            interrupt: Arc::clone(&inputs.1),
            waiting: Arc::clone(&inputs.2),
            editor: Arc::clone(&inputs.3),
            screens: Arc::clone(&inputs.4),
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
        .send(Input::InFrame {
            frame: frame.to_string(),
            input: Box::new(input),
        })
        .map_err(|e| e.to_string())
}
