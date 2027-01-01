//! コマンドループ: キーを引いて, コマンドを Lisp で動かす (Emacs の `command-loop` に当たる).
//!
//! 画面 (Tauri) とターミナルのアプリで共通です. 前置引数, `this-command`, `last-command`,
//! 元に戻す区切り (`undo-boundary`), 変更した後のマークの解除を受け持ちます.
//! 画面の違い (エコー領域, キーボードマクロ, 出し方の設定) は [`LoopUi`] で受けます.

use crate::error::Error;
use std::sync::{Arc, Mutex};

use crate::editor::prefix_numeric_value;
use crate::keymap::{from_dom_keys, unshifted, Keymap, Lookup};
use crate::scheme::editor_host::EditorHost;
use crate::scheme::evaluator::Evaluator;
use crate::scheme::host::Host;
use crate::scheme::value::Value;
use crate::sync::LockExt;

/// 一度だけ使うキーの表の, Lisp の変数 (`((KEY COMMAND) ...)`. Lisp の `set-transient-map` が置く).
pub const TRANSIENT_KEYS: &str = "transient-map--keys";

/// 前置引数のコマンド (`last-repeatable-command` にしない).
const PREFIX_COMMANDS: &[&str] = &[
    "universal-argument",
    "universal-argument-more",
    "digit-argument",
    "negative-argument",
];

/// コマンドループが画面に頼むこと.
pub trait LoopUi {
    /// エコー領域に出します (空ならエコー領域を消す).
    fn say(&self, text: &str);

    /// 打ちかけのキーや前置引数を, エコー領域に出します (Emacs と同じく, *Messages* には残さない).
    fn echo(&self, text: &str) {
        self.say(text);
    }

    /// 動かしているキーボードマクロを止めます (コマンドが失敗したとき).
    fn stop_macro(&self);

    /// 画面の出し方の設定 (Lisp の `truncate-lines` と `selective-display`) を知らせます. コマンドの後に呼ぶ.
    fn set_display(&self, truncate_lines: bool, selective_display: Option<usize>);
}

/// コマンドループ.
pub struct CommandLoop<U: Host + LoopUi> {
    /// エディタを動かす窓口.
    host: EditorHost<U>,
    /// 評価器.
    evaluator: Evaluator,
    /// キーの割り当て.
    keymap: Arc<Mutex<Keymap>>,
    /// 読んでいる途中のキー (`C-x` など).
    pending: Mutex<Vec<String>>,
    /// 今のキーを, Shift を外して引き直したか (Emacs の `this-command-keys-shift-translated`).
    shift_translated: std::sync::atomic::AtomicBool,
    /// Lisp で割り当てたキーを写したときの, 割り当てた回数 ([`CommandLoop::sync_lisp_keys`]).
    synced_keys: std::sync::atomic::AtomicUsize,
    /// Shift の付いた移動で始めたリージョンの, バッファの名前とマークの位置 (Shift の無い移動で外すため).
    shift_mark: Mutex<Option<(String, usize)>>,
    /// 元に戻すまとまりを 1 つにまとめている, バッファの名前とコマンドの数 (Emacs の `undo-auto-amalgamate`).
    amalgamating: Mutex<Option<(String, usize)>>,
}

/// 続けて動かすと, 元に戻すまとまりを 1 つにまとめるコマンド (Emacs で `undo-auto-amalgamate` を呼ぶもの).
const AMALGAMATING_COMMANDS: &[&str] =
    &["self-insert-command", "delete-char", "delete-backward-char"];

/// 1 つにまとめるコマンドの数の上限 (Emacs の `amalgamating-undo-limit`).
const AMALGAMATING_UNDO_LIMIT: usize = 20;

/// Shift を外して引き直したキーで動かすと, リージョンを始める移動のコマンド
/// (Emacs で `interactive` に `^` を付けたもの. `shift-select-mode`).
const SHIFT_SELECT_COMMANDS: &[&str] = &[
    "forward-char",
    "backward-char",
    "right-char",
    "left-char",
    "next-line",
    "previous-line",
    "next-logical-line",
    "previous-logical-line",
    "forward-word",
    "backward-word",
    "right-word",
    "left-word",
    "move-beginning-of-line",
    "move-end-of-line",
    "beginning-of-line",
    "end-of-line",
    "beginning-of-visual-line",
    "end-of-visual-line",
    "back-to-indentation",
    "beginning-of-buffer",
    "end-of-buffer",
    "forward-sentence",
    "backward-sentence",
    "forward-paragraph",
    "backward-paragraph",
    "forward-sexp",
    "backward-sexp",
    "forward-list",
    "backward-list",
    "up-list",
    "down-list",
    "backward-up-list",
    "beginning-of-defun",
    "end-of-defun",
    "scroll-up-command",
    "scroll-down-command",
];

/// コマンドの名前の記号.
fn symbol(name: &str) -> Value {
    Value::Symbol(name.to_string())
}

/// キーが, 入れる文字ならその文字.
pub fn printable(key: &str) -> Option<char> {
    if key == "SPC" {
        return Some(' ');
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_control() => Some(c),
        _ => None,
    }
}

/// キーの名前を, `read-key` が返す名前 (Lisp のコマンドが決まりにしている, 画面のキーの名前) にします.
pub fn read_key_name(key: &str) -> String {
    match key {
        "SPC" => " ",
        "RET" => "Enter",
        "DEL" => "Backspace",
        "<delete>" => "Delete",
        "ESC" => "Escape",
        other => other,
    }
    .to_string()
}

/// キーに Meta を付けます (`f` は `M-f`, `C-f` は `C-M-f`). 付いていれば, そのまま.
fn with_meta(key: &str) -> String {
    match key.strip_prefix("C-") {
        Some(rest) if rest.starts_with("M-") => key.to_string(),
        Some(rest) => format!("C-M-{rest}"),
        None if key.starts_with("M-") => key.to_string(),
        None => format!("M-{key}"),
    }
}

impl<U: Host + LoopUi> CommandLoop<U> {
    /// エディタの窓口と, 評価器と, キーの割り当てから作り, エディタの基本のコマンド (`lisp/simple.scm` など) を読みます.
    ///
    /// # Errors
    ///
    /// 基本のコマンドを読めないとき.
    pub fn new(
        host: EditorHost<U>,
        evaluator: Evaluator,
        keymap: Arc<Mutex<Keymap>>,
    ) -> Result<Self, Error> {
        crate::scheme::loadup::load_editor_files(&evaluator, &host)?;
        Ok(CommandLoop {
            host,
            evaluator,
            keymap,
            pending: Mutex::new(Vec::new()),
            shift_translated: std::sync::atomic::AtomicBool::new(false),
            synced_keys: std::sync::atomic::AtomicUsize::new(0),
            shift_mark: Mutex::new(None),
            amalgamating: Mutex::new(None),
        })
    }

    /// エディタの窓口.
    pub fn host(&self) -> &EditorHost<U> {
        &self.host
    }

    /// 評価器.
    pub fn evaluator(&self) -> &Evaluator {
        &self.evaluator
    }

    /// キーの割り当て.
    pub fn keymap(&self) -> &Arc<Mutex<Keymap>> {
        &self.keymap
    }

    /// 続きのキーを待っていなければ `true` (新しいコマンドの始め).
    pub fn at_command_start(&self) -> bool {
        self.pending.lock_recover().is_empty()
    }

    /// Scheme を評価します (初期設定ファイルを読むときなど).
    ///
    /// # Errors
    ///
    /// 評価に失敗したとき.
    pub fn eval(&self, code: &str) -> Result<String, Error> {
        self.evaluator.eval_with(code, &self.host)
    }

    /// ファイルの中身を評価します ([`Evaluator::eval_file`]).
    ///
    /// # Arguments
    ///
    /// * `code` - ファイルの中身.
    ///
    /// # Errors
    ///
    /// 読めないとき, 評価が失敗したときは, 行の番号と失敗の内容.
    pub fn eval_file(&self, code: &str) -> Result<(), (usize, Error)> {
        self.evaluator.eval_file(code, &self.host)
    }

    /// Lisp の変数を返します (無ければ偽).
    pub fn variable(&self, name: &str) -> Value {
        self.evaluator
            .global()
            .get(name)
            .unwrap_or(Value::Boolean(false))
    }

    /// エコー領域に出します.
    fn say(&self, text: &str) {
        self.host.ui().say(text);
    }

    /// 失敗の文を, 変数 `message-language` の言語に訳します (エコー領域に出すとき).
    ///
    /// # Arguments
    ///
    /// * `error` - 失敗.
    ///
    /// # Returns
    ///
    /// 表示する文. 言語が無ければ, 元の文.
    fn localized(&self, error: &Error) -> String {
        match self.variable("message-language") {
            Value::String(language) => error.localized(&language),
            _ => error.message().to_string(),
        }
    }

    /// 前置引数を読んでいる間 (`universal-argument-map`) のキーなら, 受けるコマンドの名前を返します.
    fn prefix_command(&self, key: &str) -> Option<&'static str> {
        if !self.pending.lock_recover().is_empty()
            || self.variable("universal-argument-mode") == Value::Boolean(false)
        {
            return None;
        }
        let last = key.chars().last().unwrap_or(' ');
        match key {
            "C-u" => Some("universal-argument-more"),
            "-" | "M--" | "C--" if !matches!(self.variable("prefix-arg"), Value::Number(_)) => {
                Some("negative-argument")
            }
            "M--" | "C--" => Some("negative-argument"),
            _ if last.is_ascii_digit() && (key.len() == 1 || key.starts_with(['M', 'C'])) => {
                Some("digit-argument")
            }
            _ => None,
        }
    }

    /// Lisp の `truncate-lines` と `selective-display` を, 画面に知らせます.
    fn sync_display(&self) {
        let truncate_lines = !matches!(self.variable("truncate-lines"), Value::Boolean(false));
        let selective_display = match self.variable("selective-display") {
            Value::Number(n) if n >= 0.0 => Some(n as usize),
            _ => None,
        };
        self.host
            .ui()
            .set_display(truncate_lines, selective_display);
    }

    /// 前置引数をエコー領域に出します.
    fn say_prefix(&self) {
        let text = match self.variable("prefix-arg") {
            Value::Symbol(_) => "C-u -".to_string(),
            Value::Number(n) => format!("C-u {n}-"),
            // C-u だけなら `C-u-`, C-u C-u なら `C-u C-u-` (4 の累乗は, C-u の数で出す. Emacs と同じ)
            Value::List(items) => {
                let first = items.first();
                let mut n = if let Some(Value::Number(n)) = first {
                    *n as i64
                } else {
                    4
                };
                let mut text = "C-u".to_string();
                while n > 4 && n % 4 == 0 {
                    text.push_str(" C-u");
                    n /= 4;
                }
                if n != 4 {
                    text = format!("C-u {n}");
                }
                format!("{text}-")
            }
            _ => return,
        };
        self.host.ui().echo(&text);
    }

    /// Lisp で割り当てたキー (`global-set-key`) を, キーの割り当てに写します.
    /// 前に写してから割り当てが変わっていなければ, 何もしない (キーを打つたびに呼ぶため).
    pub fn sync_lisp_keys(&self) {
        let revision = self.evaluator.keys_revision();
        let synced = self
            .synced_keys
            .swap(revision, std::sync::atomic::Ordering::SeqCst);
        if synced == revision {
            return;
        }
        let mut keymap = self.keymap.lock_recover();
        for binding in self.evaluator.key_bindings() {
            keymap.bind(&from_dom_keys(&binding.key), &binding.command);
        }
    }

    /// キーを 1 つ処理します.
    pub fn handle_key(&self, key: &str) {
        if key == "C-g" && !self.pending.lock_recover().is_empty() {
            self.pending.lock_recover().clear();
            self.say("Quit");
            return;
        }
        self.evaluator
            .global()
            .define("last-command-event", Value::String(key.to_string()));
        if self.term_key(key) {
            return;
        }
        if let Some(command) = self.transient_command(key) {
            self.execute(&command);
            return;
        }
        if let Some(command) = self.prefix_command(key) {
            self.execute(command);
            return;
        }
        self.pending.lock_recover().push(key.to_string());
        // Shift を外して引き直したかは, 最後のキーだけで決める
        self.shift_translated
            .store(false, std::sync::atomic::Ordering::SeqCst);
        // Lisp で割り当てたキーが先
        self.sync_lisp_keys();
        let lookup = self.lookup_pending();
        match lookup {
            Lookup::Prefix => {
                let shown = self.pending.lock_recover().join(" ");
                self.host.ui().echo(&format!("{shown}-"));
            }
            Lookup::Command(command) => {
                // コマンドを呼んだキーの並びを, `this-command-keys-list` で見られるようにする
                let keys = std::mem::take(&mut *self.pending.lock_recover());
                self.evaluator.global().define(
                    "this-command-keys-list",
                    Value::List(keys.into_iter().map(Value::String).collect()),
                );
                self.shift_select(&command);
                self.execute(&command);
            }
            Lookup::Unbound => {
                let keys = std::mem::take(&mut *self.pending.lock_recover());
                // 文字は, Shift を外した後のキーで決める (S-SPC は空白)
                match (keys.as_slice(), keys.first().and_then(|k| printable(k))) {
                    ([_], Some(c)) => self.self_insert(&c.to_string()),
                    _ => {
                        self.say(&format!("{} is undefined", keys.join(" ")));
                        // Emacs の `undefined` は, ベルも鳴らす
                        let _ = self.eval("(ding)");
                    }
                }
            }
        }
    }

    /// キーをそのまま送る端末 (`M-x term` の char mode) では, キーをプログラムに送ります.
    /// `M-x`, `M-:` と, `C-c` で始まるキーはエディタが受け持ち, `C-c k` などは `C-x k` として扱う (Emacs の term-raw-escape-map).
    fn term_key(&self, key: &str) -> bool {
        let mut editor = self.host.editor();
        let buffer = editor.current_buffer_name().to_string();
        if !editor.processes.term_char_mode(&buffer) {
            return false;
        }
        let mut pending = self.pending.lock_recover();
        match pending.as_slice() {
            [] if !matches!(key, "C-c" | "M-x" | "M-:") => editor
                .processes
                .term_key(&buffer, key)
                .is_some_and(|data| editor.processes.send(&buffer, &data)),
            [prefix] if prefix == "C-c" && !matches!(key, "C-c" | "C-j" | "C-k") => {
                *pending = vec!["C-x".to_string()];
                false
            }
            _ => false,
        }
    }

    /// 一度だけ使うキーの表 (Lisp の `set-transient-map` が置く, `transient-map--keys`) から, キーのコマンドを引きます.
    /// 表は, 次のキーで捨てる (Emacs の `set-transient-map` の, 次のコマンドまでの表).
    fn transient_command(&self, key: &str) -> Option<String> {
        if !self.pending.lock_recover().is_empty() {
            return None;
        }
        let globals = self.evaluator.global();
        let Some(Value::List(entries)) = globals.get(TRANSIENT_KEYS) else {
            return None;
        };
        globals.define(TRANSIENT_KEYS, Value::Boolean(false));
        entries.iter().find_map(|entry| match entry {
            Value::List(pair) if pair.len() == 2 && pair[0] == Value::String(key.to_string()) => {
                match &pair[1] {
                    Value::Symbol(command) => Some(command.clone()),
                    _ => None,
                }
            }
            _ => None,
        })
    }

    /// 読んでいるキーを引きます. 割り当てが無く, 最後のキーの前が `ESC` なら, 2 つを Meta を付けた 1 つのキーにして引き直し
    /// (Emacs の meta-prefix-char), 最後のキーに Shift があれば, Shift を外して引き直す
    /// (Emacs の shift-translation).
    fn lookup_pending(&self) -> Lookup {
        let found = self.lookup_keys();
        if found != Lookup::Unbound {
            return found;
        }
        let mut pending = self.pending.lock_recover();
        if let [.., escape, key] = pending.as_slice() {
            if escape == "ESC" {
                let key = with_meta(key);
                let start = pending.len() - 2;
                pending.truncate(start);
                pending.push(key);
                drop(pending);
                return self.lookup_pending();
            }
        }
        let key = pending.last().and_then(|key| unshifted(key));
        let (Some(key), Some(last)) = (key, pending.last_mut()) else {
            return found;
        };
        *last = key;
        drop(pending);
        self.shift_translated
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.lookup_pending()
    }

    /// 読んでいるキーを引きます. バッファだけのキー (`local-set-key`) を, 全体の割り当てより先に引く.
    fn lookup_keys(&self) -> Lookup {
        let local = crate::keymap::buffer_keymap(self.host.editor().current_buffer());
        let pending = self.pending.lock_recover().clone();
        crate::keymap::lookup_in(&local, &self.keymap.lock_recover(), &pending)
    }

    /// 文字を入れます (前置引数の数だけ繰り返す). 画面の IME で確定した文字も, ここから入れる.
    pub fn self_insert(&self, text: &str) {
        self.pending.lock_recover().clear();
        self.say("");
        self.take_prefix();
        let count = prefix_numeric_value(self.host.editor().prefix_arg).max(1);
        let text = text.repeat(count as usize);
        {
            // キーをそのまま送る端末には, 文字を送る
            let mut editor = self.host.editor();
            let buffer = editor.current_buffer_name().to_string();
            if editor.processes.term_char_mode(&buffer) {
                editor.processes.send(&buffer, &text);
                return;
            }
        }
        let globals = self.evaluator.global();
        globals.define("this-command", symbol("self-insert-command"));
        globals.define("last-command-event", Value::String(text.clone()));
        globals.define("self-insert-text", Value::String(text.clone()));
        // 入れる前 (delete-selection-mode, overwrite-mode) と, 入れた後 (electric-pair-mode, auto-fill-mode) のフック
        self.amalgamate("self-insert-command");
        // 文字を入れるのもコマンドなので, コマンドの前後のフックを走らせる
        self.run_command_hook("pre-command-hook");
        self.run_command_hook("pre-self-insert-hook");
        let outcome = self
            .host
            .call("insert", vec![Value::String(text)])
            .map(|_| ());
        self.run_command_hook("post-self-insert-hook");
        self.run_command_hook("post-command-hook");
        self.finish("self-insert-command", outcome);
    }

    /// Lisp の `prefix-arg` を, 次のコマンドの前置引数にします (`prefix-arg` は空にする).
    fn take_prefix(&self) {
        let arg = self.variable("prefix-arg");
        let globals = self.evaluator.global();
        globals.define("prefix-arg", Value::Boolean(false));
        globals.define("universal-argument-mode", Value::Boolean(false));
        // 前置引数は, 前置引数のコマンドが作ったものだけなので, 失敗しない
        let _ = self.host.call("set-current-prefix-arg", vec![arg]);
    }

    /// Shift の付いた移動で, リージョンを始めるか外します (Emacs の `shift-select-mode` と `handle-shift-selection`).
    /// Shift を外して引き直したキーで移動のコマンドを動かすなら, Shift で始めたリージョンが無ければ, カーソルの所に
    /// マークを置いて始める. Shift の無いキーで動かすなら, Shift で始めたリージョンを外す.
    fn shift_select(&self, command: &str) {
        let translated = self
            .shift_translated
            .swap(false, std::sync::atomic::Ordering::SeqCst);
        self.evaluator.global().define(
            "this-command-keys-shift-translated",
            Value::Boolean(translated),
        );
        if !SHIFT_SELECT_COMMANDS.contains(&command)
            || !self.variable("shift-select-mode").is_true()
        {
            return;
        }
        let mut editor = self.host.editor();
        let name = editor.current_buffer_name().to_string();
        let buffer = editor.current_buffer_mut();
        let mut shift_mark = self.shift_mark.lock_recover();
        let ours = |mark: &Option<(String, usize)>| {
            buffer.mark_active()
                && mark
                    .as_ref()
                    .is_some_and(|(b, m)| *b == name && buffer.mark() == Some(*m))
        };
        if translated {
            if !ours(&shift_mark) {
                let point = buffer.point();
                buffer.push_mark(point, true);
                *shift_mark = Some((name, point));
            }
        } else if ours(&shift_mark) {
            buffer.deactivate_mark();
            *shift_mark = None;
        }
    }

    /// 文字を入れることと消すことを, 続けて同じコマンドで行うなら, 前のまとまりとの区切りを外します
    /// (Emacs の `undo-auto-amalgamate`). `C-x u` は, 続けて入れた 20 文字までを, 1 度に戻す.
    fn amalgamate(&self, command: &str) {
        let mut amalgamating = self.amalgamating.lock_recover();
        if !AMALGAMATING_COMMANDS.contains(&command) {
            *amalgamating = None;
            return;
        }
        let mut editor = self.host.editor();
        let buffer = editor.current_buffer_name().to_string();
        let same = matches!(self.variable("last-command"), Value::Symbol(last) if last == command);
        let count = match amalgamating.take() {
            Some((name, count)) if same && name == buffer && count < AMALGAMATING_UNDO_LIMIT => {
                editor.current_buffer_mut().amalgamate_undo();
                count + 1
            }
            _ => 1,
        };
        *amalgamating = Some((buffer, count));
    }

    /// 画面のクリックでカーソルを動かしたことを, 前のコマンドとして覚えます (Emacs の `mouse-set-point`).
    /// クリックの前と後に入れた文字は, 元に戻すまとまりを分ける.
    pub fn note_click(&self) {
        *self.amalgamating.lock_recover() = None;
        self.evaluator
            .global()
            .define("last-command", symbol("mouse-set-point"));
        let _ = self.host.call("undo-boundary", vec![]);
    }

    /// コマンドを動かします (キーから, または `M-x` から).
    pub fn execute(&self, command: &str) {
        self.say("");
        self.take_prefix();
        self.host
            .editor()
            .current_buffer_mut()
            .set_deactivate_requested(false);
        let globals = self.evaluator.global();
        globals.define("this-command", symbol(command));
        // ミニバッファで読んだ答えは, コマンドごとに覚え直す (`repeat` は, 前のコマンドの答えを使う)
        if command != "repeat" {
            globals.define("repeat--answers", Value::List(Vec::new().into()));
        }
        // キーから動かすコマンドは, 対話的 (called-interactively-p)
        globals.define("simple--interactive", Value::Boolean(true));
        // `point-undo` のための位置の記録 (利用者のフックとは分ける)
        self.run_command_hook("point-undo-record-hook");
        self.run_command_hook("pre-command-hook");
        self.amalgamate(command);
        let outcome = self.evaluator.run_command(command, &self.host).map(|_| ());
        self.evaluator
            .global()
            .define("simple--interactive", Value::Boolean(false));
        self.run_command_hook("post-command-hook");
        self.finish(command, outcome);
    }

    /// コマンドの前か後のフック (`pre-command-hook`, `post-command-hook`) を走らせます.
    /// 手続きが無ければ評価しない. 失敗は, エコー領域に出す.
    fn run_command_hook(&self, hook: &str) {
        let empty = match self.evaluator.global().get(hook) {
            None | Some(Value::Nil) | Some(Value::Boolean(false)) => true,
            Some(Value::List(items)) => items.is_empty(),
            Some(_) => false,
        };
        if !empty {
            if let Err(error) = self
                .evaluator
                .eval_with(&format!("(run-hooks '{hook})"), &self.host)
            {
                self.say(&format!("Error in {hook}: {error}"));
            }
        }
    }

    /// コマンドを終えた後の処理: 失敗を知らせ, 元に戻す区切りを入れ,前のコマンドを覚え, マークを外す.
    fn finish(&self, command: &str, outcome: Result<(), Error>) {
        if let Err(error) = outcome {
            // マクロは, 失敗したところで止める
            self.host.ui().stop_macro();
            self.say(&self.localized(&error));
            // `debug-on-error` が真なら, 失敗した式の跡を `*Backtrace*` に出す
            if self.variable("debug-on-error").is_non_nil() && !error.trace().is_empty() {
                let text = crate::startup::init_error_text(&error, true);
                let _ = self.eval(&format!("(debug--show-backtrace {})", Value::String(text)));
            }
        }
        // 区切りのための呼び出しは, 失敗しない
        let _ = self.host.call("undo-boundary", vec![]);
        let globals = self.evaluator.global();
        let this = globals
            .get("this-command")
            .unwrap_or_else(|| symbol(command));
        globals.define(
            "last-command",
            if matches!(this, Value::Symbol(_)) {
                this
            } else {
                symbol(command)
            },
        );
        globals.define("this-command", symbol(command));
        // 繰り返す (C-x z) ためのコマンドと前置引数. 前置引数のコマンドは除く
        if !PREFIX_COMMANDS.contains(&command) {
            globals.define("last-repeatable-command", symbol(command));
            let arg = self
                .host
                .call("current-prefix-arg", vec![])
                .unwrap_or(Value::Nil);
            globals.define("last-prefix-arg", arg);
        }
        self.host.editor().prefix_arg = None;
        self.sync_display();
        // 前置引数のコマンドの後は, 次のコマンドに前置引数を渡す
        self.say_prefix();
        // 変更したコマンドの終わりには, マークを使わない状態にする (Emacs の deactivate-mark)
        let mut editor = self.host.editor();
        let buffer = editor.current_buffer_mut();
        if buffer.deactivate_requested() {
            buffer.deactivate_mark();
            buffer.set_deactivate_requested(false);
        }
    }
}

/// ミニバッファの入力が変わったことを, Lisp に知らせる式.
pub fn minibuffer_changed(input: &str) -> String {
    let escaped = input.replace('\\', "\\\\").replace('"', "\\\"");
    format!("(minibuffer--changed \"{escaped}\")")
}
