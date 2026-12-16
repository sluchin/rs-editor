//! 評価器から, エディタ (画面) を動かす窓口.
//!
//! 評価は Rust で行うので, エディタの操作 (`insert`, `point` など) は, 画面に頼んで返事を待ちます.
//! アプリでは, [`Bridge`] が, 頼みを画面へ送って (Tauri のイベント), 返事 (Tauri のコマンド) を待ちます.

use crate::error::Error;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::scheme::value::Value;
use crate::sync::LockExt;

/// ミニバッファの入力 (`read-string`) を待つ長さ (人が入力するので長くする).
pub const READ_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// 人の答えを待つ間に、画面からの入力を調べる間隔.
pub const IDLE_INTERVAL: Duration = Duration::from_millis(20);

/// エディタ. 操作の名前と引数を受け取って, 結果を返します.
pub trait Host: Sync {
    /// エディタを操作します.
    ///
    /// # Arguments
    ///
    /// * `op` - 操作の名前 (`point`, `insert` など).
    /// * `args` - 引数.
    ///
    /// # Returns
    ///
    /// 結果, または失敗の内容.
    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, Error>;

    /// 問い (ミニバッファ) のように、人の答えを待つ操作を頼みます. 待つ間に、`eval` で Lisp を評価できます
    /// (Emacs で、ミニバッファが開いている間に、タブやウィンドウを押せるのと同じ). 始めは、ただ待つだけ.
    ///
    /// # Arguments
    ///
    /// * `op` - 操作の名前 (`read-string` など).
    /// * `args` - 引数.
    /// * `eval` - 待つ間に Lisp を評価する関数.
    ///
    /// # Returns
    ///
    /// 結果, または失敗の内容.
    fn call_waiting(
        &self,
        op: &str,
        args: Vec<Value>,
        eval: &dyn Fn(&str) -> Result<String, Error>,
    ) -> Result<Value, Error> {
        let _ = eval;
        self.call(op, args)
    }
}

/// エディタのないところ (テストや, 画面のない評価). 操作は, 全て失敗します.
pub struct NoHost;

impl Host for NoHost {
    fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, Error> {
        Err(format!("No editor is attached ({})", op).into())
    }
}

/// 画面への頼み.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct EditorRequest {
    /// 返事と組にする番号.
    pub id: u64,
    /// 操作の名前.
    pub op: String,
    /// 引数.
    pub args: Vec<serde_json::Value>,
}

/// 画面に頼んで返事を待つ仕組み.
pub struct Bridge {
    /// 人の答えを待っている頼みの数 (この間は、画面からの一部の入力を、待つ間に処理する).
    asking: AtomicUsize,
    /// 次の頼みに付ける番号.
    next_id: AtomicU64,
    /// 返事を待っている頼み (番号と, 返事を渡す先).
    pending: Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>,
    /// 返事を待つ長さ (過ぎたら失敗にする. `read-string` は [`READ_TIMEOUT`]).
    timeout: Duration,
}

impl Bridge {
    /// 作ります.
    ///
    /// # Arguments
    ///
    /// * `timeout` - 返事を待つ長さ (過ぎたら失敗にする).
    ///
    /// # Returns
    ///
    /// 仕組み.
    pub fn new(timeout: Duration) -> Self {
        Bridge {
            asking: AtomicUsize::new(0),
            next_id: AtomicU64::new(1),
            pending: Mutex::new(HashMap::new()),
            timeout,
        }
    }

    /// 画面に頼んで返事を待ちます.
    ///
    /// # Arguments
    ///
    /// * `op` - 操作の名前.
    /// * `args` - 引数.
    /// * `send` - 頼みを画面へ送る関数.
    ///
    /// # Returns
    ///
    /// 返事, または失敗の内容.
    pub fn request(
        &self,
        op: &str,
        args: Vec<Value>,
        send: &dyn Fn(EditorRequest) -> Result<(), String>,
    ) -> Result<Value, Error> {
        self.wait(op, args, send, None)
    }

    /// 人の答えを待っている間か (画面からの一部の入力を、待つ間に処理する).
    pub fn is_asking(&self) -> bool {
        self.asking.load(Ordering::SeqCst) > 0
    }

    /// 画面に頼んで返事を待ちます. 待つ間は、[`IDLE_INTERVAL`] ごとに `idle` を呼びます.
    ///
    /// # Arguments
    ///
    /// * `op` - 操作の名前.
    /// * `args` - 引数.
    /// * `send` - 頼みを画面へ送る関数.
    /// * `idle` - 待つ間に、呼ぶ関数.
    ///
    /// # Returns
    ///
    /// 返事, または失敗の内容.
    pub fn request_idle(
        &self,
        op: &str,
        args: Vec<Value>,
        send: &dyn Fn(EditorRequest) -> Result<(), String>,
        idle: &dyn Fn(),
    ) -> Result<Value, Error> {
        self.wait(op, args, send, Some(idle))
    }

    /// 頼んで返事を待つ (`idle` があれば、待つ間に呼び、人の答えを待つ間として数える).
    fn wait(
        &self,
        op: &str,
        args: Vec<Value>,
        send: &dyn Fn(EditorRequest) -> Result<(), String>,
        idle: Option<&dyn Fn()>,
    ) -> Result<Value, Error> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        self.pending.lock_recover().insert(id, sender);
        let sent = send(EditorRequest {
            id,
            op: op.to_string(),
            args: args.iter().map(to_json).collect(),
        });
        // ミニバッファの入力は, 人を待つ
        let timeout = if matches!(
            op,
            "read-string" | "read-file-name" | "completing-read" | "read-key"
        ) {
            READ_TIMEOUT
        } else {
            self.timeout
        };
        let asking = idle.is_some();
        if asking {
            self.asking.fetch_add(1, Ordering::SeqCst);
        }
        let answer = sent.and_then(|()| {
            let deadline = Instant::now() + timeout;
            loop {
                let wait = deadline.saturating_duration_since(Instant::now());
                match receiver.recv_timeout(wait.min(IDLE_INTERVAL)) {
                    Ok(answer) => break answer,
                    Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {
                        if let Some(idle) = idle {
                            idle();
                        }
                    }
                    Err(_) => break Err(format!("The editor did not answer ({})", op)),
                }
            }
        });
        if asking {
            self.asking.fetch_sub(1, Ordering::SeqCst);
        }
        self.pending.lock_recover().remove(&id);
        answer.map_err(screen_error)
    }

    /// 画面からの返事を, 待っている頼みに渡します.
    ///
    /// # Arguments
    ///
    /// * `id` - 頼みの番号.
    /// * `value` - 結果.
    /// * `error` - 失敗の内容 (成功したときは `None`).
    ///
    /// # Returns
    ///
    /// 待っている頼みがあれば `true`.
    pub fn reply(&self, id: u64, value: serde_json::Value, error: Option<String>) -> bool {
        let Some(sender) = self.pending.lock_recover().remove(&id) else {
            return false;
        };
        // 待つのをやめていても (時間切れ), かまわない
        let _ = sender.send(match error {
            Some(e) => Err(e),
            None => Ok(from_json(value)),
        });
        true
    }
}

/// 画面が返した失敗の文を, エラーにします (`Quit` は `quit`).
fn screen_error(message: String) -> Error {
    if message == "Quit" {
        Error::bare("quit")
    } else {
        Error::plain(message)
    }
}

/// [`Bridge`] を使うエディタ.
pub struct BridgeHost<'a, F> {
    /// 返事を待つ仕組み.
    bridge: &'a Bridge,
    /// 頼みを画面へ送る関数.
    send: F,
}

impl<'a, F> BridgeHost<'a, F>
where
    F: Fn(EditorRequest) -> Result<(), String> + Sync,
{
    /// 作ります.
    ///
    /// # Arguments
    ///
    /// * `bridge` - 返事を待つ仕組み.
    /// * `send` - 頼みを画面へ送る関数.
    ///
    /// # Returns
    ///
    /// エディタ.
    pub fn new(bridge: &'a Bridge, send: F) -> Self {
        BridgeHost { bridge, send }
    }
}

impl<F> Host for BridgeHost<'_, F>
where
    F: Fn(EditorRequest) -> Result<(), String> + Sync,
{
    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, Error> {
        self.bridge.request(op, args, &self.send)
    }
}

/// 値を, 画面へ送る JSON にします. 記号と手続きは, 文字列にします.
///
/// # Arguments
///
/// * `value` - 値.
///
/// # Returns
///
/// JSON.
pub fn to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::Nil => serde_json::Value::Null,
        Value::Boolean(b) => serde_json::Value::Bool(*b),
        Value::Number(n) => serde_json::json!(n),
        Value::String(s) | Value::Symbol(s) => serde_json::Value::String(s.clone()),
        Value::List(items) => serde_json::Value::Array(items.iter().map(to_json).collect()),
        other => serde_json::Value::String(other.to_string()),
    }
}

/// 画面からの JSON を, 値にします.
///
/// # Arguments
///
/// * `json` - JSON.
///
/// # Returns
///
/// 値.
pub fn from_json(json: serde_json::Value) -> Value {
    match json {
        serde_json::Value::Null => Value::Nil,
        serde_json::Value::Bool(b) => Value::Boolean(b),
        serde_json::Value::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        serde_json::Value::String(s) => Value::String(s),
        serde_json::Value::Array(items) => Value::List(items.into_iter().map(from_json).collect()),
        object => Value::String(object.to_string()),
    }
}
