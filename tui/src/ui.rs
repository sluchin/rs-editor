//! 画面の要る操作 (`message`, `read-string`, `completing-read`, `read-key` など) を受ける [`Host`].
//!
//! 評価器は, 別のスレッドでコマンドを動かし, 画面の要る操作で止まって, キーが来るのを待ちます.
//! ここでは, その場で画面を描き, キーを読んで,答えを返します.

use rseditor_core::command_loop::minibuffer_changed;
use rseditor_core::error::Error;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use rseditor_core::editor::Editor;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

use crate::history::{add_to_history, HistoryArgs, Navigator};
use crate::render::{render_with, Display, Minibuffer};
use crate::screen::Screen;
use rseditor_core::command_loop::LoopUi;
pub use rseditor_core::command_loop::{printable, read_key_name};
use rseditor_core::kbd_macro::STEP_KEY;
use rseditor_core::keymap::{buffer_keymap, lookup_in, Keymap, Lookup};
use rseditor_core::line_edit::{
    completions_code, line_edit, substitute_file_name, Edited, Line, LineState,
};
use rseditor_core::sync::LockExt;
use rseditor_core::view::{keep_point_visible, place_top, scroll_amount, scrolled_top, Pane, Top};

/// 画面とその状態.
pub struct UiState {
    /// 画面.
    pub screen: Box<dyn Screen>,
    /// エコー領域の文字.
    pub message: String,
    /// 今のキーで, エコー領域に何か出したか (出していなければ, `eldoc` が前の文を替えてよい).
    pub echoed: bool,
    /// ウィンドウごとの, 画面の一番上の行.
    pub tops: BTreeMap<usize, Top>,
    /// 終わるか (`kill-emacs`).
    pub quit: bool,
    /// 画面の出し方の設定.
    pub display: Display,
    /// 打ったことにするキー (キーボードマクロを動かしているとき. 画面から読む前に, これを読む).
    pub macro_keys: VecDeque<String>,
    /// 失敗するまで繰り返すマクロのキー (`call-last-kbd-macro` の引数が 0 のとき).
    pub macro_loop: Vec<String>,
    /// 今のキーが, キーボードマクロから来たものか.
    pub executing_macro: bool,
    /// マクロを止めているか (`C-u C-x q` の再帰編集. キーは画面から読み, マクロに覚えない).
    pub macro_suspended: bool,
    /// 画面から読んだ最近のキー (古いものから. `view-lossage` に使う).
    pub recent_keys: VecDeque<String>,
    /// ミニバッファの入力の履歴 (履歴の名前ごと. 新しい順).
    pub histories: BTreeMap<String, Vec<String>>,
    /// `M-r` と `M-s` で最後に探した正規表現.
    pub history_regexp: String,
}

/// 覚えておく最近のキーの数 (Emacs の `recent-keys` と同じ).
const RECENT_KEYS_MAX: usize = 300;

impl UiState {
    /// 打ったことにするキーを 1 つ取ります (繰り返すマクロは, 尽きたら始めから).
    pub fn pop_macro_key(&mut self) -> Option<String> {
        if self.macro_suspended {
            return None;
        }
        // 打ったことにするキーが残っている間は, キーを押したか確かめる (`C-g` で止める. Emacs は `quit`)
        if (!self.macro_keys.is_empty() || !self.macro_loop.is_empty()) && self.screen.interrupted()
        {
            self.stop_macro();
            self.message = "Quit".to_string();
            self.executing_macro = false;
            return None;
        }
        if self.macro_keys.is_empty() && !self.macro_loop.is_empty() {
            self.macro_keys = self.macro_loop.iter().cloned().collect();
        }
        let key = self.macro_keys.pop_front();
        self.executing_macro = key.is_some();
        key
    }

    /// 動かしているキーボードマクロを止めます.
    pub fn stop_macro(&mut self) {
        self.macro_keys.clear();
        self.macro_loop.clear();
    }
}

/// キーが来るまで, `timeout` の間だけ待ちます. 打ったことにするキー (キーボードマクロ) があれば待たない.
///
/// # Returns
///
/// キーが来たか (入力が終わったときも `true`).
pub fn wait_key(state: &Mutex<UiState>, timeout: std::time::Duration) -> bool {
    let mut state = state.lock_recover();
    !state.macro_keys.is_empty() || !state.macro_loop.is_empty() || state.screen.wait_key(timeout)
}

/// キーを 1 つ読みます. キーボードマクロを動かしているなら, そのキー. なければ画面から読みます.
///
/// # Returns
///
/// キーと, 画面から読んだなら `true`. 入力が終わっていれば `None`.
pub fn next_key(state: &Mutex<UiState>) -> Option<(String, bool)> {
    let mut state = state.lock_recover();
    if let Some(key) = state.pop_macro_key() {
        return Some((key, false));
    }
    let key = state.screen.read_key()?;
    state.recent_keys.push_back(key.clone());
    if state.recent_keys.len() > RECENT_KEYS_MAX {
        state.recent_keys.pop_front();
    }
    Some((key, true))
}

/// 入力の補完.
enum Completion {
    /// 補完しない.
    None,
    /// 候補から.
    Candidates(Vec<String>),
    /// ファイルの名前.
    Files,
}

/// 画面の要る操作を受けるもの.
pub struct UiHost {
    /// 画面とその状態.
    state: Arc<Mutex<UiState>>,
    /// エディタ (描くために読む).
    editor: Arc<Mutex<Editor>>,
    /// キーの割り当て (`where-is-internal` に使う).
    keymap: Arc<Mutex<Keymap>>,
}

impl UiHost {
    /// 作ります.
    pub fn new(
        state: Arc<Mutex<UiState>>,
        editor: Arc<Mutex<Editor>>,
        keymap: Arc<Mutex<Keymap>>,
    ) -> Self {
        UiHost {
            state,
            editor,
            keymap,
        }
    }

    /// 状態を借ります.
    fn state(&self) -> MutexGuard<'_, UiState> {
        self.state.lock_recover()
    }

    /// 画面を描きます. 入力を読んでいるときは, ミニバッファを出す.
    fn draw(&self, minibuffer: Option<&Minibuffer>) {
        let mut editor = self.editor.lock_recover();
        let mut state = self.state();
        let (rows, cols) = state.screen.size();
        editor.set_screen_size(rows, cols);
        let message = state.message.clone();
        let display = state.display;
        if display
            .for_window(&editor, editor.current_buffer())
            .truncate_lines
        {
            editor.auto_hscroll();
        }
        let frame = render_with(
            &editor,
            &mut state.tops,
            rows,
            cols,
            &message,
            minibuffer,
            display,
        );
        state.screen.draw(&frame);
    }

    /// キーを読みます. 入力が終わっていたら失敗にする.
    fn read_key(&self) -> Result<String, Error> {
        let (key, from_screen) = loop {
            let read = next_key(&self.state).ok_or_else(|| Error::bare("quit"))?;
            if read.0 != STEP_KEY {
                break read;
            }
        };
        if from_screen && !self.state().macro_suspended {
            // 画面から読んだキーは, マクロを覚えているなら覚える
            self.editor.lock_recover().kbd_macro.record(&key);
        }
        Ok(key)
    }

    /// ミニバッファで 1 行を読みます.
    fn read_line(
        &self,
        prompt: &str,
        initial: &str,
        completion: Completion,
        history: &HistoryArgs,
    ) -> Result<String, Error> {
        let watch = Watch {
            changed: &|_| {},
            list: &|_, _| {},
        };
        self.read_line_watching(prompt, initial, completion, history, &watch)
    }

    /// エコー領域に出し, *Messages* にも書きます (空の文は, 書かない).
    fn show_message(&self, message: &str) {
        {
            let mut state = self.state();
            state.message = message.to_string();
            state.echoed |= !message.is_empty();
        }
        if !message.is_empty() {
            self.editor.lock_recover().append_message(message);
        }
    }

    /// ミニバッファで 1 行を読みます. 入力が変わるたびと, 候補の一覧を出すときに, `watch` を呼ぶ.
    fn read_line_watching(
        &self,
        prompt: &str,
        initial: &str,
        completion: Completion,
        history: &HistoryArgs,
        watch: &Watch,
    ) -> Result<String, Error> {
        let mut input: Vec<char> = initial.chars().collect();
        let mut cursor = input.len();
        let defaults = &history.defaults;
        // Lisp の変数の履歴は, 画面の履歴の代わりに使い, 加えない (isearch の `history-add-new-input` が nil)
        let items = match &history.items {
            Some(items) => items.clone(),
            None => self
                .state()
                .histories
                .get(&history.name)
                .cloned()
                .unwrap_or_default(),
        };
        let mut navigator = Navigator::starting_at(history.start, initial, &items);
        // 行の編集が持ち越す状態 (続けて切った文字, マーク, 戻せる入力, 前置引数)
        let mut state = LineState::starting(initial);
        // 入力が変わるたびに知らせる (始めの入力も)
        let mut told = None;
        // *Completions* に出している候補と, その前に残す部分, 選んでいる位置
        let mut candidates: Vec<String> = Vec::new();
        let mut base = String::new();
        let mut selected: Option<usize> = None;
        loop {
            let text: String = input.iter().collect();
            if told.as_ref() != Some(&text) {
                (watch.changed)(&text);
                // 入力が変わったら, 前の候補の一覧は閉じる
                if told.is_some() {
                    (watch.list)(&[], None);
                    candidates.clear();
                }
                told = Some(text.clone());
            }
            self.draw(Some(&Minibuffer {
                prompt,
                input: &text,
                cursor,
            }));
            let key = self.read_key()?;
            // 行の編集でないキーは, 続けて切ることと前置引数を打ち切る
            let mut next = LineState {
                last: Default::default(),
                prefix: String::new(),
                ..state.clone()
            };
            // 前置引数があれば, `DEL` と文字も行の編集
            let prefixed = !state.prefix.is_empty();
            // 候補の一覧を出しているとき: `M-<down>` `M-<up>` (`M-v` も) で選び, `RET` か `M-RET` で入力に入れる
            if !candidates.is_empty() {
                let count = candidates.len();
                let moved = match key.as_str() {
                    "M-<down>" => Some(selected.map_or(0, |n| (n + 1) % count)),
                    "M-<up>" | "M-v" => Some(selected.filter(|&n| n > 0).unwrap_or(count) - 1),
                    _ => None,
                };
                if moved.is_some() {
                    selected = moved;
                    (watch.list)(&candidates, selected);
                    continue;
                }
                if matches!(key.as_str(), "RET" | "M-RET") {
                    if let Some(n) = selected.take() {
                        input = format!("{base}{}", candidates[n]).chars().collect();
                        cursor = input.len();
                        continue;
                    }
                }
            }
            match key.as_str() {
                // `C-j` も入力を確定する (Emacs の `exit-minibuffer`)
                "RET" | "C-j" => {
                    if !history.name.is_empty() && history.items.is_none() {
                        add_to_history(
                            self.state()
                                .histories
                                .entry(history.name.clone())
                                .or_default(),
                            &text,
                        );
                    }
                    return Ok(text);
                }
                "C-g" => return Err(Error::bare("quit")),
                "M-p" | "M-n" | "M-r" | "M-s" => {
                    let result = match key.as_str() {
                        "M-p" => navigator.previous(&text, &items, defaults),
                        "M-n" => navigator.next(&text, &items, defaults),
                        _ => self.search_history(&mut navigator, &key, &text, &items, defaults),
                    };
                    match result {
                        Ok(found) => {
                            input = found.chars().collect();
                            cursor = input.len();
                            self.state().message = String::new();
                        }
                        Err(message) => self.state().message = format!("[{message}]"),
                    }
                }
                "DEL" if !prefixed => {
                    if cursor > 0 {
                        cursor -= 1;
                        input.remove(cursor);
                    }
                }
                "TAB" => {
                    let (completed, mut shown, matches) = complete(&text, &completion);
                    // それ以上補完できず, 候補が複数なら, *Completions* に出す
                    if completed == text && matches.len() > 1 {
                        // ファイル名は, Emacs と同じく, ディレクトリを除いて出す
                        let names: Vec<String> = match completion {
                            Completion::Files => matches.iter().map(|m| base_name(m)).collect(),
                            _ => matches,
                        };
                        (watch.list)(&names, None);
                        base = match completion {
                            // ファイル名は, 最後の `/` の後ろを, 候補で置き換える
                            Completion::Files => {
                                completed[..completed.rfind('/').map_or(0, |i| i + 1)].to_string()
                            }
                            _ => String::new(),
                        };
                        candidates = names;
                        selected = None;
                        shown = String::new();
                        // 一覧は, この入力のもの
                        told = Some(completed.clone());
                    }
                    input = completed.chars().collect();
                    cursor = input.len();
                    self.state().message = shown;
                }
                other => {
                    let line = Line {
                        text,
                        cursor,
                        state: state.clone(),
                    };
                    let edited = line_edit(other, &line, &mut self.editor.lock_recover().kill_ring);
                    if let Some(Edited { line, .. }) = edited {
                        input = line.text.chars().collect();
                        cursor = line.cursor;
                        next = line.state;
                    } else if let Some(c) = printable(other) {
                        input.insert(cursor, c);
                        cursor += 1;
                    }
                }
            }
            state = next;
        }
    }
}

impl UiHost {
    /// `M-r` / `M-s`: 正規表現を読んで, 履歴から探します (入力を空にすると, 前に探した正規表現を使う).
    fn search_history(
        &self,
        navigator: &mut Navigator,
        key: &str,
        text: &str,
        items: &[String],
        defaults: &[String],
    ) -> Result<String, String> {
        let older = key == "M-r";
        let prompt = if older {
            "Previous element matching (regexp): "
        } else {
            "Next element matching (regexp): "
        };
        let regexp = self
            .read_line(prompt, "", Completion::None, &HistoryArgs::default())
            .map_err(|e| e.to_string())?;
        let regexp = if regexp.is_empty() {
            self.state().history_regexp.clone()
        } else {
            self.state().history_regexp = regexp.clone();
            regexp
        };
        navigator.search(&regexp, older, text, items, defaults)
    }
}

/// 共通の前の部分 (`items` は, 空でない).
fn common_prefix(items: &[String]) -> String {
    let mut prefix: Vec<char> = items[0].chars().collect();
    for item in &items[1..] {
        let shared = prefix
            .iter()
            .zip(item.chars())
            .take_while(|(a, b)| **a == *b)
            .count();
        prefix.truncate(shared);
    }
    prefix.into_iter().collect()
}

/// 単語を分ける文字 (`partial-completion`).
const WORD_SEPARATORS: [char; 5] = ['-', '_', '.', ' ', '/'];

/// 文字列を区切りの文字で分けます (区切りも, 1 つの要素として残す).
fn split_words(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    for c in text.chars() {
        if WORD_SEPARATORS.contains(&c) {
            parts.push(c.to_string());
            parts.push(String::new());
        } else if let Some(last) = parts.last_mut() {
            last.push(c);
        }
    }
    parts
}

/// 入力が, 候補に `partial-completion` で当たるか (`f-f` が `find-file` に当たる).
/// 区切りの文字で分けて, 区切りが同じで, 入力の各部分が候補の同じ位置の単語の前方なら当たる.
fn partial_match(input: &str, candidate: &str) -> bool {
    let wanted = split_words(input);
    let actual = split_words(candidate);
    wanted.len() == actual.len()
        && wanted
            .iter()
            .zip(&actual)
            .enumerate()
            .all(|(i, (part, word))| {
                if i % 2 == 1 {
                    part == word
                } else {
                    word.starts_with(part.as_str())
                }
            })
}

/// ミニバッファの入力を見守る手続き.
struct Watch<'a> {
    /// 入力が変わった.
    changed: &'a dyn Fn(&str),
    /// 候補の一覧を出す (空なら閉じる).
    list: &'a dyn Fn(&[String], Option<usize>),
}

/// 入力を補完します. 前方一致する候補が無ければ, `partial-completion` で探します.
///
/// # Returns
///
/// 補完した入力と, エコー領域に出す文字.
fn complete(input: &str, completion: &Completion) -> (String, String, Vec<String>) {
    let candidates: Vec<String> = match completion {
        Completion::None => return (input.to_string(), String::new(), Vec::new()),
        Completion::Candidates(items) => {
            let prefixed: Vec<String> = items
                .iter()
                .filter(|c| c.starts_with(input))
                .cloned()
                .collect();
            if prefixed.is_empty() && !input.is_empty() {
                let partial: Vec<String> = items
                    .iter()
                    .filter(|c| partial_match(input, c))
                    .cloned()
                    .collect();
                if partial.len() != 1 {
                    return match partial.len() {
                        0 => (input.to_string(), "[No match]".to_string(), partial),
                        _ => {
                            let shown: Vec<&str> =
                                partial.iter().take(8).map(String::as_str).collect();
                            (input.to_string(), shown.join(" "), partial)
                        }
                    };
                }
                partial
            } else {
                prefixed
            }
        }
        Completion::Files => file_candidates(substitute_file_name(input)),
    };
    // ファイル名の `//` と `/~` より前は, 残したまま補完する
    let kept = match completion {
        Completion::Files => &input[..input.len() - substitute_file_name(input).len()],
        _ => "",
    };
    match candidates.len() {
        0 => (input.to_string(), "[No match]".to_string(), candidates),
        1 => (
            format!("{kept}{}", candidates[0]),
            "[Sole completion]".to_string(),
            candidates,
        ),
        _ => {
            let prefix = format!("{kept}{}", common_prefix(&candidates));
            let shown: Vec<&str> = candidates.iter().take(8).map(String::as_str).collect();
            let shown = shown.join(" ");
            (prefix, shown, candidates)
        }
    }
}

/// パスの, 最後の名前 (ディレクトリは, 後ろの `/` を付けたまま).
fn base_name(path: &str) -> String {
    let start = path.trim_end_matches('/').rfind('/').map_or(0, |i| i + 1);
    path[start..].to_string()
}

/// ファイルの名前の補完の候補 (ディレクトリには `/` を付ける).
fn file_candidates(input: &str) -> Vec<String> {
    let (dir, name) = match input.rfind('/') {
        Some(i) => (&input[..=i], &input[i + 1..]),
        None => ("", input),
    };
    // `~/` はホームのディレクトリを読む (入力の書き方は変えない)
    let read = match (dir.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => std::path::Path::new(&home).join(rest),
        _ if dir.is_empty() => std::path::PathBuf::from("."),
        _ => std::path::PathBuf::from(dir),
    };
    let listing = std::fs::read_dir(read);
    let mut found: Vec<String> = listing
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.path().is_dir();
            file.starts_with(name)
                .then(|| format!("{dir}{file}{}", if is_dir { "/" } else { "" }))
        })
        .collect();
    found.sort();
    found
}

/// 文字列の引数.
pub(crate) fn text(args: &[Value], i: usize) -> String {
    match args.get(i) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

impl UiHost {
    /// ミニバッファで答えを読む手続き (`read-string`, `read-file-name`, `completing-read`).
    /// `eval` は, 候補の一覧と, 入力の変化の知らせに使う.
    fn ask(
        &self,
        op: &str,
        args: &[Value],
        eval: &dyn Fn(&str) -> Result<String, Error>,
    ) -> Result<Value, Error> {
        let run = |code: &str| {
            if let Err(e) = eval(code) {
                self.state().message = e.to_string();
            }
        };
        // 入力が変わったことは, `read-string` だけが知らせる
        let changed = |input: &str| {
            if op == "read-string" {
                run(&minibuffer_changed(input));
            }
        };
        let listed = std::cell::Cell::new(false);
        let list = |items: &[String], selected: Option<usize>| {
            if !items.is_empty() || listed.get() {
                let width = self.state().screen.size().1;
                run(&completions_code(items, selected, width));
                listed.set(!items.is_empty());
            }
        };
        let (initial, completion, history) = match op {
            "read-string" => (1, Completion::None, HistoryArgs::from_args(args, 2)),
            "read-file-name" => (1, Completion::Files, HistoryArgs::from_args(args, 2)),
            _ => {
                let candidates = match args.get(1) {
                    Some(Value::List(items)) => items
                        .iter()
                        .filter_map(|v| match v {
                            Value::String(s) => Some(s.clone()),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                (
                    2,
                    Completion::Candidates(candidates),
                    HistoryArgs::named("minibuffer", Vec::new()),
                )
            }
        };
        let answer = self.read_line_watching(
            &text(args, 0),
            &text(args, initial),
            completion,
            &history,
            &Watch {
                changed: &changed,
                list: &list,
            },
        );
        // 答えたら, 一覧を閉じる
        list(&[], None);
        answer.map(Value::String)
    }
}

impl Host for UiHost {
    fn call_waiting(
        &self,
        op: &str,
        args: Vec<Value>,
        eval: &dyn Fn(&str) -> Result<String, Error>,
    ) -> Result<Value, Error> {
        match op {
            "read-string" | "read-file-name" | "completing-read" => self.ask(op, &args, eval),
            _ => self.call(op, args),
        }
    }

    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, Error> {
        match op {
            "message" => {
                self.show_message(&text(&args, 0));
                Ok(Value::Nil)
            }
            // 評価できない呼び出しでは, 候補の一覧は出さない
            "read-file-name" | "completing-read" => self.ask(op, &args, &|_| Ok(String::new())),
            "read-key" => {
                self.state().message = String::new();
                self.draw(Some(&Minibuffer {
                    prompt: &text(&args, 0),
                    input: "",
                    cursor: 0,
                }));
                let key = self.read_key()?;
                let allow_quit = text(&args, 1) == "allow-quit";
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
                        .filter_map(|v| match v {
                            Value::String(s) => Some(s.clone()),
                            _ => None,
                        })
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
                    // 今のマクロのキーより先に打つ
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
                Ok(Value::Boolean(
                    state.executing_macro && !state.macro_suspended,
                ))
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
                self.state().message = String::new();
                self.draw(Some(&Minibuffer {
                    prompt: &text(&args, 0),
                    input: "",
                    cursor: 0,
                }));
                let key = self
                    .state()
                    .screen
                    .read_key()
                    .ok_or_else(|| Error::bare("quit"))?;
                let go = key == "y" || key == "SPC";
                if !go {
                    self.state().stop_macro();
                }
                Ok(Value::Boolean(go))
            }
            // 長い仕事の途中で, 画面を描き直し, `C-g` を押したか確かめる (押したことは忘れる)
            "redisplay" => {
                self.draw(None);
                Ok(Value::Nil)
            }
            "quit-requested-p" => Ok(Value::Boolean(self.state().screen.interrupted())),
            "window-body-height" => {
                let editor = self.editor.lock_recover();
                let state = self.state();
                Ok(Value::Number(body_height(&editor, &state) as f64))
            }
            "term--window-size" => {
                let editor = self.editor.lock_recover();
                let state = self.state();
                let rows = body_height(&editor, &state);
                let columns = body_width(&editor, &state);
                Ok(Value::List(
                    vec![Value::Number(rows as f64), Value::Number(columns as f64)].into(),
                ))
            }
            "move-to-window-line" => {
                let mut editor = self.editor.lock_recover();
                let state = self.state();
                let height = body_height(&editor, &state);
                let top = state
                    .tops
                    .get(&editor.selected_window())
                    .map_or(0, |top| top.line);
                // 行の番号は, 窓の一番上の行から. 負の数は一番下の行から数える
                let row = match args.first() {
                    Some(Value::Number(n)) if *n >= 0.0 => *n as usize,
                    Some(Value::Number(n)) => height.saturating_sub((-n) as usize),
                    _ => height / 2,
                }
                .min(height.saturating_sub(1));
                let buffer = editor.current_buffer_mut();
                let last = buffer.line_count().saturating_sub(1);
                let line = (top + row).min(last);
                let current = buffer.line_of_position(buffer.point());
                buffer.forward_line(line as i64 - current as i64);
                Ok(Value::Number((line - top.min(line)) as f64))
            }
            // ターミナルは, 一番上の行を自分で持つので, 表示をずらせる
            "window--scrolls-view" => Ok(Value::Boolean(true)),
            "scroll-up" | "scroll-down" => {
                let mut editor = self.editor.lock_recover();
                let mut state = self.state();
                let display = state.display.for_window(&editor, editor.current_buffer());
                let window = editor.selected_window();
                // 描くときと同じ大きさで数える (違うと, 描くときに一番上の行が戻る)
                let (rows, cols) = state.screen.size();
                let (height, width) =
                    crate::render::text_area(&editor, window, rows, cols).unwrap_or((1, 1));
                let width = if display.truncate_lines {
                    usize::MAX / 2
                } else {
                    width
                };
                let top = state.tops.get(&window).copied().unwrap_or_default();
                let lines = scroll_amount(args.first(), height, op == "scroll-down");
                let buffer = editor.current_buffer_mut();
                // まだ描いていなければ, 描くときと同じに, カーソルの行が見えるように直してから動かす
                let pane = Pane {
                    rows: height,
                    width,
                    display,
                };
                let top = place_top(buffer, top, &pane, true);
                let top = scrolled_top(buffer, top, &pane, lines)?;
                state.tops.insert(window, top);
                keep_point_visible(buffer, top, &pane);
                Ok(Value::Nil)
            }
            "recenter" => {
                let editor = self.editor.lock_recover();
                let mut state = self.state();
                let rows = state.screen.size().0;
                // 引数があれば, その行 (負の数は一番下から) にカーソルの行を置く
                let row = match args.first() {
                    Some(Value::Number(n)) if *n >= 0.0 => *n as usize,
                    Some(Value::Number(n)) => {
                        body_height(&editor, &state).saturating_sub((-n) as usize)
                    }
                    _ => rows.saturating_sub(2) / 2,
                };
                let line = editor
                    .current_buffer()
                    .line_of_position(editor.current_buffer().point());
                state.tops.insert(
                    editor.selected_window(),
                    Top::line(line.saturating_sub(row)),
                );
                Ok(Value::Nil)
            }
            "frame--suspend" => {
                self.state().screen.suspend();
                Ok(Value::Nil)
            }
            "kill-emacs" => {
                self.state().quit = true;
                Ok(Value::Nil)
            }
            "where-is-internal" => {
                let keys = self.keymap.lock_recover().keys_for(&text(&args, 0));
                Ok(Value::List(keys.into_iter().map(Value::String).collect()))
            }
            // キーの並び ("C-x C-f") の割り当て: コマンドの名前, 続きがあれば #t, 無ければ #f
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
            // 全ての割り当て: (キー コマンド) のリスト
            "all-key-bindings" => Ok(Value::List(
                self.keymap
                    .lock_recover()
                    .bindings()
                    .into_iter()
                    .map(|(keys, command)| {
                        Value::List(
                            vec![Value::String(keys), Value::String(command)]
                                .into_iter()
                                .collect(),
                        )
                    })
                    .collect(),
            )),
            // 最近のキー (古いものから)
            "recent-keys" => Ok(Value::List(
                self.state()
                    .recent_keys
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            )),
            "editor-command-names" => Ok(Value::List(Vec::new().into())),
            "command" => Err(format!("Undefined command: {}", text(&args, 0)).into()),
            // 色, 下線, 隠すこと: 端末では何もしない
            "highlight-regexp"
            | "unhighlight-regexp"
            | "set-current-match"
            | "set-buffer-directory"
            | "set-background-color"
            | "set-foreground-color"
            | "set-font"
            | "frame--set-visible"
            | "frame--set-text-scale" => Ok(Value::Nil),
            other => Err(format!("The terminal does not support {other}").into()),
        }
    }
}

impl LoopUi for UiHost {
    fn echo(&self, text: &str) {
        let mut state = self.state();
        state.message = text.to_string();
        // 空の文は消すだけなので, 出したことにしない
        state.echoed |= !text.is_empty();
    }

    fn say(&self, text: &str) {
        self.show_message(text);
    }

    fn stop_macro(&self) {
        self.state().stop_macro();
    }

    fn set_display(&self, truncate_lines: bool, selective_display: Option<usize>) {
        self.state().display = Display {
            truncate_lines,
            selective_display,
            whitespace: false,
            word_wrap: false,
        };
    }
}

/// 選んでいる窓の, 本文の行の数 (モードラインは含まない).
/// 選んでいるウィンドウの本文の桁数 (最後の 1 桁は, 右の区切りと折り返しの印に空ける).
fn body_width(editor: &Editor, state: &UiState) -> usize {
    let columns = state.screen.size().1;
    let width = editor
        .layout()
        .rects(rseditor_core::window::FULL)
        .into_iter()
        .find(|r| r.id == editor.selected_window())
        .map_or(columns, |r| {
            (r.width / 100.0 * columns as f64).round() as usize
        });
    width.saturating_sub(1)
}

fn body_height(editor: &Editor, state: &UiState) -> usize {
    let size = state.screen.size().0;
    let rows = size.saturating_sub(1 + crate::render::tab_rows(editor, size));
    let height = editor
        .layout()
        .rects(rseditor_core::window::FULL)
        .into_iter()
        .find(|r| r.id == editor.selected_window())
        .map_or(rows, |r| (r.height / 100.0 * rows as f64).round() as usize);
    height.saturating_sub(1)
}
