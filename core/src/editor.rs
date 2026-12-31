//! エディタの状態: バッファの一覧, 今のバッファ, ウィンドウ, kill-ring, 前置引数.
//!
//! Emacs の C の関数に当たるもの (`get-buffer`, `set-buffer`, `generate-new-buffer`, `split-window`,
//! `select-window`, `set-window-buffer`, `kill-buffer`, `prefix-numeric-value` など) を持ちます.
//! バッファは名前で引きます (名前は重ならない). 画面にもターミナルにも頼みません.

use std::collections::{BTreeMap, BTreeSet};

use crate::acp::AcpState;
use crate::buffer::{Buffer, Groups};
use crate::kbd_macro::KbdMacro;
use crate::kill_ring::KillRing;
use crate::mcp::McpState;
use crate::process::ProcessState;
use crate::server::ServerState;
use crate::spell::SpellTable;
use crate::window::{Direction, Layout, FULL};

/// 前置引数 (Emacs の `current-prefix-arg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixArg {
    /// `C-u -` の `-`.
    Minus,
    /// `C-u` を押した回数に応じた 4 のべき乗 (`(4)`, `(16)`).
    Universal(i64),
    /// 数 (`C-u 5`, `M-5`).
    Number(i64),
}

/// 前置引数の数としての値 (Emacs の `prefix-numeric-value`). 無ければ 1.
pub fn prefix_numeric_value(arg: Option<PrefixArg>) -> i64 {
    match arg {
        None => 1,
        Some(PrefixArg::Minus) => -1,
        Some(PrefixArg::Universal(n) | PrefixArg::Number(n)) => n,
    }
}

/// メッセージを残すバッファの名前.
pub const MESSAGES_BUFFER: &str = "*Messages*";

/// エディタ.
#[derive(Debug, Clone)]
pub struct Editor {
    /// セッションの一覧のファイル (決めていなければ, 書かない).
    pub auto_save_list: Option<std::path::PathBuf>,
    /// バッファ (開いた順).
    buffers: Vec<Buffer>,
    /// バッファの名前 (作った順. `buffers` は, 使った新しい順に並べ替える).
    created: Vec<String>,
    /// 今のバッファの名前 (Emacs の `current-buffer`. 選んだウィンドウのバッファと違うことがある).
    current: String,
    /// ウィンドウの分け方.
    layout: Layout,
    /// ウィンドウごとのバッファの名前.
    window_buffers: BTreeMap<usize, String>,
    /// 選んでいるウィンドウ.
    selected: usize,
    /// 次に作るウィンドウの番号.
    next_window: usize,
    /// 画面の大きさ (行, 桁). 窓の大きさの計算に使う.
    screen: (usize, usize),
    /// kill-ring.
    pub kill_ring: KillRing,
    /// キーボードマクロ.
    pub kbd_macro: KbdMacro,
    /// キーボードマクロを動かしているか (`executing-kbd-macro`. 動かしている間は, "Mark set" などを知らせない).
    pub executing_kbd_macro: bool,
    /// 前に自動保存してから読んだキーの数 (`files::note_key` が数える).
    pub keys_since_auto_save: usize,
    /// 前置引数.
    pub prefix_arg: Option<PrefixArg>,
    /// バッファをまたぐマークの履歴 (Emacs の `global-mark-ring`. 新しいものが先. バッファの名前と, そのバッファのマーカー).
    pub global_mark_ring: Vec<(String, usize)>,
    /// 覚えたウィンドウの設定 (Emacs の `current-window-configuration`. 番号で引く).
    window_configurations: Vec<WindowConfiguration>,
    /// タブの名前 (タブが 2 つ未満なら空. 画面がタブの行を出す)と, 選んでいるタブの番号.
    tab_bar: (Vec<String>, usize),
    /// 文字列に `string-match` した結果の括弧の範囲 (文字の位置. 0 から)と, 決めた順番.
    pub string_match: Option<(Groups, u64)>,
    /// バッファに専用のウィンドウ (Emacs の `window-dedicated-p`). 値は `t` (強く専用) か, 記号の名前.
    pub dedicated: BTreeMap<usize, String>,
    /// ウィンドウごとの, 前に出していたバッファの名前 (Emacs の `window-prev-buffers`. 新しいものが先).
    window_prev: BTreeMap<usize, Vec<String>>,
    /// ウィンドウごとの, `previous-buffer` で戻った先から進める, 次のバッファの履歴 (Emacs の `window-next-buffers`).
    window_next: BTreeMap<usize, Vec<String>>,
    /// ウィンドウごとの, 横にずらした桁の数 (Emacs の `window-hscroll`).
    window_hscroll: BTreeMap<usize, usize>,
    /// `display-buffer` が分けて作ったウィンドウと, そこに出したバッファの名前 (Emacs の `quit-restore` ウィンドウパラメーター).
    display_created: BTreeMap<usize, String>,
    /// 全てのバッファで入れている副モード (`line-number`, `column-number`, `global-hl-line` の `hl-line` など).
    global_modes: BTreeSet<String>,
    /// 綴りを確かめた語の表 (`flyspell-mode`).
    pub spelling: SpellTable,
    /// ほかのプログラムの頼みを受けるサーバー (`server-start`).
    pub server: ServerState,
    /// `M-x mcp-server-start` のサーバー.
    pub mcp: McpState,
    /// `M-x shell` のシェル.
    pub processes: ProcessState,
    /// 入力の合間に進める仕事 (裏で動く `grep`) があるか. ターミナルは, ある間は短く待つ.
    pub background_work: bool,
    /// 画像を出せるか (画面のアプリ).
    pub displays_images: bool,
    /// `M-x agent-shell` のエージェント.
    pub acp: AcpState,
    /// フレーム (Lisp の `frame--publish`. 知らせを受けるまでは空で, 始めのフレームだけがある).
    frames: Vec<FrameInfo>,
    /// 選んでいるフレームの位置.
    selected_frame: usize,
}

/// 始めのフレームの名前 (Emacs の端末のフレームと同じ).
pub const FIRST_FRAME: &str = "F1";

/// フレーム (ウィンドウの配置とタブの組). 選んでいるフレームは, 名前だけが正しい.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameInfo {
    /// 名前 (`F1`, `F2`).
    pub name: String,
    /// 覚えたウィンドウの設定の番号.
    pub configuration: Option<usize>,
    /// タブの名前.
    pub tabs: Vec<String>,
    /// 選んでいるタブの番号.
    pub tab: usize,
}

/// ウィンドウの設定: 分け方と, ウィンドウごとのバッファと, 選んでいるウィンドウ.
#[derive(Debug, Clone)]
pub struct WindowConfiguration {
    /// ウィンドウの分け方.
    pub layout: Layout,
    /// ウィンドウごとのバッファの名前.
    pub window_buffers: BTreeMap<usize, String>,
    /// 選んでいるウィンドウ.
    pub selected: usize,
}

/// `global-mark-ring` の長さの上限 (Emacs の `global-mark-ring-max`).
pub const GLOBAL_MARK_RING_MAX: usize = 16;

/// 始めのバッファの名前.
pub const SCRATCH: &str = "*scratch*";

impl Default for Editor {
    fn default() -> Self {
        Editor::new()
    }
}

impl Editor {
    /// `*scratch*` だけを開いた, ウィンドウが 1 つのエディタを作ります.
    pub fn new() -> Self {
        Editor {
            buffers: vec![Buffer::new(SCRATCH)],
            created: vec![SCRATCH.to_string()],
            current: SCRATCH.to_string(),
            layout: Layout::Window(1),
            window_buffers: BTreeMap::from([(1, SCRATCH.to_string())]),
            selected: 1,
            next_window: 2,
            screen: (24, 80),
            kill_ring: KillRing::new(),
            kbd_macro: KbdMacro::default(),
            executing_kbd_macro: false,
            auto_save_list: None,
            keys_since_auto_save: 0,
            prefix_arg: None,
            global_mark_ring: Vec::new(),
            window_configurations: Vec::new(),
            frames: Vec::new(),
            selected_frame: 0,
            tab_bar: (Vec::new(), 0),
            string_match: None,
            dedicated: BTreeMap::new(),
            window_prev: BTreeMap::new(),
            window_next: BTreeMap::new(),
            window_hscroll: BTreeMap::new(),
            display_created: BTreeMap::new(),
            spelling: SpellTable::default(),
            server: ServerState::default(),
            mcp: McpState::default(),
            processes: ProcessState::default(),
            background_work: false,
            displays_images: false,
            acp: AcpState::default(),
            global_modes: BTreeSet::from(
                [
                    "line-number",
                    "column-number",
                    "electric-indent",
                    "show-paren",
                    "diff-hl",
                ]
                .map(str::to_string),
            ),
        }
    }

    /// バッファの, 誤りと分かっている語の範囲 (文字の位置. `flyspell-mode` でなければ空).
    pub fn misspellings(&self, buffer: &Buffer) -> std::sync::Arc<Vec<(usize, usize)>> {
        buffer.misspellings(&self.spelling)
    }

    /// 全てのバッファの副モードが入っているか.
    pub fn global_mode(&self, name: &str) -> bool {
        self.global_modes.contains(name)
    }

    /// 全てのバッファの副モードを入れる・切る.
    pub fn set_global_mode(&mut self, name: &str, on: bool) {
        if on {
            self.global_modes.insert(name.to_string());
        } else {
            self.global_modes.remove(name);
        }
    }

    /// 全てのバッファの副モードの名前 (名前の順).
    pub fn global_modes(&self) -> Vec<String> {
        self.global_modes.iter().cloned().collect()
    }

    /// 直前に合った所 (Emacs の `match-data`. 全体で 1 つ): 文字列を探した結果と, バッファごとの結果のうち, 一番新しいもの.
    ///
    /// # Returns
    ///
    /// 括弧ごとの範囲 (文字の位置, 0 から) と, 文字列の結果なら `true`.
    pub fn latest_match(&self) -> (Groups, bool) {
        let current = self.current_buffer();
        let newest = self.buffers.iter().max_by_key(|b| b.match_seq());
        let newest = newest.unwrap_or(current);
        match &self.string_match {
            Some((data, seq)) if *seq > newest.match_seq() => (data.clone(), true),
            _ => (newest.match_data().to_vec(), false),
        }
    }

    /// バッファの名前 (使った新しい順. Emacs の `buffer-list`).
    pub fn buffer_list(&self) -> Vec<String> {
        self.buffers.iter().map(|b| b.name().to_string()).collect()
    }

    /// バッファの名前 (作った順).
    pub fn buffer_list_by_creation(&self) -> Vec<String> {
        self.created.clone()
    }

    /// バッファを, 使った新しい順の先頭に移します (Emacs の `record-buffer`). バッファが無ければ, 何もしない.
    pub fn record_buffer(&mut self, name: &str) {
        if let Some(index) = self.buffers.iter().position(|b| b.name() == name) {
            let buffer = self.buffers.remove(index);
            self.buffers.insert(0, buffer);
        }
    }

    /// バッファを, 使った順の一覧の最後に回します (Emacs の `bury-buffer-internal`).
    pub fn bury_buffer(&mut self, name: &str) {
        if let Some(index) = self.buffers.iter().position(|b| b.name() == name) {
            let buffer = self.buffers.remove(index);
            self.buffers.push(buffer);
        }
    }

    /// 名前のバッファ (Emacs の `get-buffer`).
    pub fn get_buffer(&self, name: &str) -> Option<&Buffer> {
        self.buffers.iter().find(|b| b.name() == name)
    }

    /// 名前のバッファ (書き換える).
    pub fn get_buffer_mut(&mut self, name: &str) -> Option<&mut Buffer> {
        self.buffers.iter_mut().find(|b| b.name() == name)
    }

    /// バッファを作ります. `default-directory` は, 今のバッファから受け継ぐ (Emacs と同じ).
    fn push_new_buffer(&mut self, name: &str) {
        let mut buffer = Buffer::new(name);
        buffer.inherit_directory(self.current_buffer().default_directory());
        self.buffers.push(buffer);
        self.created.push(name.to_string());
    }

    /// 名前のバッファを返します. 無ければ作ります (Emacs の `get-buffer-create`).
    pub fn get_buffer_create(&mut self, name: &str) -> &mut Buffer {
        if self.get_buffer(name).is_none() {
            self.push_new_buffer(name);
        }
        self.get_buffer_mut(name).unwrap()
    }

    /// 重ならない名前のバッファを作ります (Emacs の `generate-new-buffer`). 重なれば `<2>`, `<3>` を付ける.
    ///
    /// # Returns
    ///
    /// 作ったバッファの名前.
    pub fn generate_new_buffer(&mut self, name: &str) -> String {
        let mut candidate = name.to_string();
        let mut n = 2;
        while self.get_buffer(&candidate).is_some() {
            candidate = format!("{name}<{n}>");
            n += 1;
        }
        self.push_new_buffer(&candidate);
        candidate
    }

    /// 使われていないバッファの名前を返します (Emacs の `generate-new-buffer-name`). 使われていれば `<2>`, `<3>` を付ける.
    ///
    /// # Arguments
    ///
    /// * `name` - 欲しい名前.
    /// * `ignore` - 使われていないものとして扱う名前.
    pub fn generate_new_buffer_name(&self, name: &str, ignore: Option<&str>) -> String {
        let free =
            |candidate: &str| Some(candidate) == ignore || self.get_buffer(candidate).is_none();
        let mut candidate = name.to_string();
        let mut n = 2;
        while !free(&candidate) {
            candidate = format!("{name}<{n}>");
            n += 1;
        }
        candidate
    }

    /// *Messages* の終わりに 1 行書きます (無ければ読み取り専用で作る. 利用者が外した読み取り専用は, 戻さない).
    pub fn append_message(&mut self, message: &str) {
        let is_new = self.get_buffer(MESSAGES_BUFFER).is_none();
        let buffer = self.get_buffer_create(MESSAGES_BUFFER);
        let read_only = is_new || buffer.read_only();
        buffer.set_read_only(false);
        let point = buffer.point();
        let end = buffer.len();
        buffer.set_point(end);
        buffer.insert(&format!("{message}\n"));
        if point != end {
            buffer.set_point(point);
        }
        buffer.set_modified(false);
        buffer.set_read_only(read_only);
    }

    /// 今のバッファの名前を変えます (Emacs の `rename-buffer`).
    ///
    /// # Arguments
    ///
    /// * `new` - 新しい名前.
    /// * `unique` - 真なら, 使われていれば `<2>` などを付ける. 偽なら失敗する.
    ///
    /// # Returns
    ///
    /// 付けた名前.
    ///
    /// # Errors
    ///
    /// 名前が空のとき, または使われているとき.
    pub fn rename_buffer(&mut self, new: &str, unique: bool) -> Result<String, String> {
        if new.is_empty() {
            return Err("Empty string is invalid as a buffer name".to_string());
        }
        let old = self.current.clone();
        let new = if unique {
            self.generate_new_buffer_name(new, Some(&old))
        } else {
            new.to_string()
        };
        if new != old && self.get_buffer(&new).is_some() {
            return Err(format!("Buffer name ‘{new}’ is in use"));
        }
        let rename = |name: &mut String| {
            if *name == old {
                *name = new.clone();
            }
        };
        self.current_buffer_mut().set_name(&new);
        self.processes.rename(&old, &new);
        self.acp.rename(&old, &new);
        self.current = new.clone();
        self.created.iter_mut().for_each(rename);
        self.window_buffers.values_mut().for_each(rename);
        self.window_prev
            .values_mut()
            .chain(self.window_next.values_mut())
            .for_each(|names| names.iter_mut().for_each(rename));
        for configuration in &mut self.window_configurations {
            configuration.window_buffers.values_mut().for_each(rename);
        }
        for (name, _) in &mut self.global_mark_ring {
            rename(name);
        }
        Ok(new)
    }

    /// 今のバッファの名前.
    pub fn current_buffer_name(&self) -> &str {
        &self.current
    }

    /// 今のバッファ.
    pub fn current_buffer(&self) -> &Buffer {
        // 今のバッファは, 必ず開いている
        self.get_buffer(&self.current).unwrap()
    }

    /// 今のバッファ (書き換える).
    pub fn current_buffer_mut(&mut self) -> &mut Buffer {
        let name = self.current.clone();
        self.get_buffer_mut(&name).unwrap()
    }

    /// 今のバッファを変えます (Emacs の `set-buffer`). ウィンドウは変えない.
    ///
    /// # Errors
    ///
    /// バッファが無いとき.
    pub fn set_buffer(&mut self, name: &str) -> Result<(), String> {
        if self.get_buffer(name).is_none() {
            return Err(format!("No such buffer: {name}"));
        }
        self.current = name.to_string();
        Ok(())
    }

    /// バッファを今のバッファにして, `f` を動かします (Emacs の `with-current-buffer`). 動かした後は, 元の今のバッファに戻す.
    ///
    /// # Errors
    ///
    /// バッファが無いとき.
    pub fn with_buffer<T>(
        &mut self,
        name: &str,
        f: impl FnOnce(&mut Editor) -> T,
    ) -> Result<T, String> {
        let saved = self.current.clone();
        self.set_buffer(name)?;
        let result = f(self);
        // 動かしている間に消えていたら, 戻さない
        if self.get_buffer(&saved).is_some() {
            self.current = saved;
        }
        Ok(result)
    }

    /// バッファを消します (Emacs の `kill-buffer`). 出していたウィンドウには, 別のバッファを出す.
    /// 最後のバッファなら, `*scratch*` を作る.
    ///
    /// # Errors
    ///
    /// バッファが無いとき.
    pub fn kill_buffer(&mut self, name: &str) -> Result<(), String> {
        let index = self
            .buffers
            .iter()
            .position(|b| b.name() == name)
            .ok_or_else(|| format!("No such buffer: {name}"))?;
        self.buffers.remove(index);
        self.processes.kill(name);
        self.acp.stop(name);
        self.created.retain(|n| n != name);
        if self.buffers.is_empty() {
            self.buffers.push(Buffer::new(SCRATCH));
            self.created.push(SCRATCH.to_string());
        }
        // 使った最も新しいバッファを, 代わりに出す (Emacs の `other-buffer`)
        let other = self.buffers[0].name().to_string();
        for names in self
            .window_prev
            .values_mut()
            .chain(self.window_next.values_mut())
        {
            names.retain(|n| n != name);
        }
        for shown in self.window_buffers.values_mut() {
            if shown == name {
                *shown = other.clone();
            }
        }
        if self.current == name {
            self.current = other;
        }
        Ok(())
    }

    /// 選んでいるウィンドウ (Emacs の `selected-window`).
    pub fn selected_window(&self) -> usize {
        self.selected
    }

    /// ウィンドウを左上から順に返します (Emacs の `window-list`).
    pub fn window_list(&self) -> Vec<usize> {
        self.layout.window_ids()
    }

    /// ウィンドウの分け方.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// ウィンドウが出しているバッファの名前 (Emacs の `window-buffer`).
    pub fn window_buffer(&self, window: usize) -> Option<&str> {
        self.window_buffers.get(&window).map(String::as_str)
    }

    /// ウィンドウにバッファを出します (Emacs の `set-window-buffer`). 今のバッファは変えない.
    ///
    /// # Errors
    ///
    /// ウィンドウかバッファが無いとき. 強く専用のウィンドウ (`t`) に, 別のバッファを出そうとしたとき
    /// (ほかの専用は, 外す).
    pub fn set_window_buffer(&mut self, window: usize, name: &str) -> Result<(), String> {
        if self.get_buffer(name).is_none() {
            return Err(format!("No such buffer: {name}"));
        }
        let shown = self
            .window_buffers
            .get_mut(&window)
            .ok_or_else(|| format!("No such window: {window}"))?;
        if shown != name {
            match self.dedicated.get(&window).map(String::as_str) {
                Some("t") => return Err(format!("Window is dedicated to ‘{shown}’")),
                Some(_) => {
                    self.dedicated.remove(&window);
                }
                None => {}
            }
        }
        if shown != name {
            let previous = std::mem::replace(shown, name.to_string());
            // 別のバッファを出し直したら, `display-buffer` が作った印は, 無くなる
            self.display_created.remove(&window);
            let names = self.window_prev.entry(window).or_default();
            names.retain(|n| *n != previous && n != name);
            names.insert(0, previous);
            self.window_next.remove(&window);
        }
        if let Some(buffer) = self.get_buffer_mut(name) {
            buffer.note_displayed();
        }
        Ok(())
    }

    /// 履歴のバッファを出します (`previous-buffer` と `next-buffer`). 使った順 (`buffer-list`) は変えない.
    /// `forward` なら, 次の履歴から取って, 今のバッファを前の履歴に入れる. そうでなければ, 前の履歴から取って, 今のバッファを次の履歴に入れる.
    pub fn show_history_buffer(
        &mut self,
        window: usize,
        name: &str,
        forward: bool,
    ) -> Result<(), String> {
        if self.get_buffer(name).is_none() {
            return Err(format!("No such buffer: {name}"));
        }
        let shown = self
            .window_buffers
            .get_mut(&window)
            .ok_or_else(|| format!("No such window: {window}"))?;
        let previous = std::mem::replace(shown, name.to_string());
        self.display_created.remove(&window);
        let (from, to) = if forward {
            (&mut self.window_next, &mut self.window_prev)
        } else {
            (&mut self.window_prev, &mut self.window_next)
        };
        from.entry(window).or_default().retain(|n| n != name);
        let names = to.entry(window).or_default();
        names.retain(|n| *n != previous);
        names.insert(0, previous);
        if let Some(buffer) = self.get_buffer_mut(name) {
            buffer.note_displayed();
        }
        Ok(())
    }

    /// ウィンドウの次のバッファの履歴 (Emacs の `window-next-buffers`. 近いものが先).
    pub fn window_next_buffers(&self, window: usize) -> Vec<String> {
        self.window_next.get(&window).cloned().unwrap_or_default()
    }

    /// `display-buffer` が分けて作ったウィンドウに, 出したバッファを覚えます.
    pub fn note_display_created(&mut self, window: usize, name: &str) {
        self.display_created.insert(window, name.to_string());
    }

    /// ウィンドウが, `display-buffer` が分けて作ったもので, まだそのバッファを出しているか.
    pub fn window_display_created(&self, window: usize) -> bool {
        self.display_created
            .get(&window)
            .is_some_and(|name| Some(name.as_str()) == self.window_buffer(window))
    }

    /// ウィンドウの前のバッファの履歴から, バッファを外します (`quit-window` で隠したバッファ).
    pub fn forget_prev_buffer(&mut self, window: usize, name: &str) {
        if let Some(names) = self.window_prev.get_mut(&window) {
            names.retain(|n| n != name);
        }
    }

    /// ウィンドウを横にずらした桁の数 (Emacs の `window-hscroll`).
    pub fn window_hscroll(&self, window: usize) -> usize {
        self.window_hscroll.get(&window).copied().unwrap_or(0)
    }

    /// ウィンドウを横にずらす桁の数を決めます.
    pub fn set_window_hscroll(&mut self, window: usize, columns: usize) {
        if columns == 0 {
            self.window_hscroll.remove(&window);
        } else {
            self.window_hscroll.insert(window, columns);
        }
    }

    /// 選んでいるウィンドウを, カーソルが見えるように横にずらします (長い行を切る設定のとき. Emacs の `auto-hscroll-mode`).
    /// カーソルが端から `hscroll-margin` (5) 桁より内に入ったら, カーソルを真ん中に置く (`hscroll-step` が 0 のとき).
    pub fn auto_hscroll(&mut self) {
        const MARGIN: usize = 5;
        let window = self.selected;
        let width = self.window_total_width(window).unwrap_or(usize::MAX / 2);
        let column = self.current_buffer().current_column();
        let left = self.window_hscroll(window);
        let off_right = column + MARGIN >= left + width;
        let off_left = left > 0 && column < left + MARGIN;
        if off_right || off_left {
            self.set_window_hscroll(window, column.saturating_sub(width / 2));
        }
    }

    /// ウィンドウが前に出していたバッファの名前 (Emacs の `window-prev-buffers`. 新しいものが先).
    pub fn window_prev_buffers(&self, window: usize) -> Vec<String> {
        self.window_prev.get(&window).cloned().unwrap_or_default()
    }

    /// 別のバッファを出すのに使うウィンドウ (`display-buffer`): 選んでいないウィンドウのうち, 専用でない最初のもの.
    /// 無ければ, 選んでいるウィンドウを分ける.
    pub fn window_for_display(&mut self) -> usize {
        let selected = self.selected;
        let found = self
            .window_list()
            .into_iter()
            .find(|w| *w != selected && !self.dedicated.contains_key(w));
        match found {
            Some(window) => window,
            None => self.split_window(Direction::Below),
        }
    }

    /// ウィンドウを選びます (Emacs の `select-window`). 今のバッファは, そのウィンドウのバッファになる.
    ///
    /// # Errors
    ///
    /// ウィンドウが無いとき.
    pub fn select_window(&mut self, window: usize) -> Result<(), String> {
        let name = self
            .window_buffers
            .get(&window)
            .ok_or_else(|| format!("No such window: {window}"))?
            .clone();
        self.selected = window;
        self.record_buffer(&name);
        self.current = name;
        Ok(())
    }

    /// 選んでいるウィンドウを 2 つに分けます (Emacs の `split-window`). 新しいウィンドウは, 同じバッファを出す.
    /// 選んでいるウィンドウは変わらない.
    ///
    /// # Returns
    ///
    /// 新しいウィンドウ.
    pub fn split_window(&mut self, direction: Direction) -> usize {
        let new = self.next_window;
        self.next_window += 1;
        let layout = std::mem::replace(&mut self.layout, Layout::Window(0));
        self.layout = layout.split(self.selected, new, direction);
        let shown = self.window_buffers[&self.selected].clone();
        self.window_buffers.insert(new, shown);
        if let Some(names) = self.window_prev.get(&self.selected).cloned() {
            self.window_prev.insert(new, names);
        }
        new
    }

    /// ウィンドウを消します (Emacs の `delete-window`). 選んでいたウィンドウなら, 隣を選ぶ.
    ///
    /// # Errors
    ///
    /// ウィンドウが 1 つだけのとき, またはウィンドウが無いとき.
    pub fn delete_window(&mut self, window: usize) -> Result<(), String> {
        if !self.window_buffers.contains_key(&window) {
            return Err(format!("No such window: {window}"));
        }
        let ids = self.layout.window_ids();
        let layout = std::mem::replace(&mut self.layout, Layout::Window(0));
        match layout.delete(window) {
            None => {
                self.layout = Layout::Window(window);
                Err("Attempt to delete minibuffer or sole ordinary window".to_string())
            }
            Some(layout) => {
                self.layout = layout;
                self.window_buffers.remove(&window);
                self.window_prev.remove(&window);
                self.window_next.remove(&window);
                self.window_hscroll.remove(&window);
                self.display_created.remove(&window);
                if self.selected == window {
                    // 消したウィンドウの前 (無ければ次) のウィンドウを選ぶ
                    let index = ids.iter().position(|w| *w == window).unwrap_or(0);
                    let next = ids[if index > 0 { index - 1 } else { 1 }];
                    self.select_window(next)?;
                }
                Ok(())
            }
        }
    }

    /// 選んでいるウィンドウだけにします (Emacs の `delete-other-windows`).
    pub fn delete_other_windows(&mut self) {
        self.layout = Layout::Window(self.selected);
        let shown = self.window_buffers[&self.selected].clone();
        self.window_buffers = BTreeMap::from([(self.selected, shown)]);
        let selected = self.selected;
        self.window_prev.retain(|window, _| *window == selected);
        self.window_next.retain(|window, _| *window == selected);
        self.window_hscroll.retain(|window, _| *window == selected);
        self.display_created.retain(|window, _| *window == selected);
    }

    /// 次に作るウィンドウの番号を取ります.
    pub fn new_window_id(&mut self) -> usize {
        self.next_window += 1;
        self.next_window - 1
    }

    /// ウィンドウの分け方を, 保存しておいたもの (`window-state-get`) に替えます.
    ///
    /// # Arguments
    ///
    /// * `layout` - 分け方 (番号は, `new_window_id` で取ったもの).
    /// * `buffers` - ウィンドウごとのバッファの名前 (無いバッファは, 今のバッファにする).
    /// * `selected` - 選ぶウィンドウ.
    ///
    /// # Errors
    ///
    /// 選ぶウィンドウが, `buffers` に無いとき.
    pub fn set_layout(
        &mut self,
        layout: Layout,
        mut buffers: BTreeMap<usize, String>,
        selected: usize,
    ) -> Result<(), String> {
        for name in buffers.values_mut() {
            if self.get_buffer(name).is_none() {
                *name = self.current.clone();
            }
        }
        self.delete_other_windows();
        self.layout = layout;
        self.window_buffers = buffers;
        self.window_prev.clear();
        self.window_next.clear();
        self.window_hscroll.clear();
        self.display_created.clear();
        self.dedicated.clear();
        self.select_window(selected)
    }

    /// 画面の大きさ (行, 桁) を知らせます. 窓の大きさを, 行と桁で数えるのに使う.
    pub fn set_screen_size(&mut self, rows: usize, cols: usize) {
        self.screen = (rows, cols);
    }

    /// ウィンドウの全体の高さ (行. モードラインを含む. 画面の最後の 1 行は, ミニバッファ).
    pub fn window_total_height(&self, window: usize) -> Option<usize> {
        let rows = self.screen.0.saturating_sub(1);
        self.layout
            .rects(FULL)
            .into_iter()
            .find(|r| r.id == window)
            .map(|r| to_cells(r.top + r.height, rows) - to_cells(r.top, rows))
    }

    /// ウィンドウの端 (Emacs の `window-edges`. 左の桁, 上の行, 右の桁, 下の行. 右と下は, 含まない).
    pub fn window_edges(&self, window: usize) -> Option<[usize; 4]> {
        let rows = self.screen.0.saturating_sub(1);
        let cols = self.screen.1;
        self.layout
            .rects(FULL)
            .into_iter()
            .find(|r| r.id == window)
            .map(|r| {
                [
                    to_cells(r.left, cols),
                    to_cells(r.top, rows),
                    to_cells(r.left + r.width, cols),
                    to_cells(r.top + r.height, rows),
                ]
            })
    }

    /// ウィンドウの全体の幅 (桁).
    pub fn window_total_width(&self, window: usize) -> Option<usize> {
        let cols = self.screen.1;
        self.layout
            .rects(FULL)
            .into_iter()
            .find(|r| r.id == window)
            .map(|r| to_cells(r.left + r.width, cols) - to_cells(r.left, cols))
    }

    /// 画面の全体を 2 つに分けます (Emacs の `split-root-window`). 新しいウィンドウは, 下か右で, 選んでいるウィンドウと同じバッファを出す.
    /// 選んでいるウィンドウは変わらない.
    ///
    /// # Returns
    ///
    /// 新しいウィンドウ.
    pub fn split_root_window(&mut self, direction: Direction) -> usize {
        let new = self.next_window;
        self.next_window += 1;
        let layout = std::mem::replace(&mut self.layout, Layout::Window(0));
        self.layout = layout.split_root(new, direction);
        let shown = self.window_buffers[&self.selected].clone();
        self.window_buffers.insert(new, shown);
        new
    }

    /// 全てのウィンドウを同じ大きさにします (Emacs の `balance-windows`).
    pub fn balance_windows(&mut self) {
        self.layout.balance();
    }

    /// ウィンドウの大きさを変えます (Emacs の `enlarge-window`. 負の数なら小さくする).
    ///
    /// # Arguments
    ///
    /// * `window` - 大きさを変えるウィンドウ.
    /// * `delta` - 変える行数 (`horizontal` なら桁数).
    /// * `horizontal` - 幅を変えるか.
    ///
    /// # Errors
    ///
    /// ウィンドウが無いとき, またはその向きに変えられないとき.
    pub fn resize_window(
        &mut self,
        window: usize,
        delta: i64,
        horizontal: bool,
    ) -> Result<(), String> {
        if !self.window_buffers.contains_key(&window) {
            return Err(format!("No such window: {window}"));
        }
        let (direction, total) = if horizontal {
            (Direction::Right, self.screen.1)
        } else {
            (Direction::Below, self.screen.0.saturating_sub(1))
        };
        let percent = delta as f64 * 100.0 / total.max(1) as f64;
        if self.layout.resize(window, direction, percent, FULL) {
            Ok(())
        } else {
            Err(format!("Cannot resize window {window}"))
        }
    }

    /// タブの名前と, 選んでいるタブの番号を決めます (Lisp の `set-tab-bar`. 名前が空ならタブの行を出さない).
    pub fn set_tab_bar(&mut self, names: Vec<String>, current: usize) {
        self.tab_bar = (names, current);
    }

    /// タブの名前と, 選んでいるタブの番号を返します.
    pub fn tab_bar(&self) -> (&[String], usize) {
        (&self.tab_bar.0, self.tab_bar.1)
    }

    /// 今のウィンドウの設定を覚えます (Emacs の `current-window-configuration`).
    ///
    /// # Returns
    ///
    /// 覚えた設定の番号.
    pub fn save_window_configuration(&mut self) -> usize {
        self.window_configurations.push(WindowConfiguration {
            layout: self.layout.clone(),
            window_buffers: self.window_buffers.clone(),
            selected: self.selected,
        });
        self.window_configurations.len() - 1
    }

    /// 覚えたウィンドウの設定を返します. その後に消したバッファを出していたウィンドウは, 今のバッファを出す.
    ///
    /// # Returns
    ///
    /// 設定. 番号の設定が無ければ [`None`].
    pub fn window_configuration(&self, id: usize) -> Option<WindowConfiguration> {
        let mut config = self.window_configurations.get(id)?.clone();
        for name in config.window_buffers.values_mut() {
            if self.get_buffer(name).is_none() {
                *name = self.current.clone();
            }
        }
        Some(config)
    }

    /// フレームの一覧と, 選んでいるフレームの位置を決めます (Lisp の `frame--publish`).
    pub fn set_frames(&mut self, frames: Vec<FrameInfo>, selected: usize) {
        self.selected_frame = selected.min(frames.len().saturating_sub(1));
        self.frames = frames;
    }

    /// 選んでいないフレーム.
    pub fn other_frames(&self) -> Vec<FrameInfo> {
        let selected = self.selected_frame;
        let others = self.frames.iter().enumerate();
        others
            .filter(|(i, _)| *i != selected)
            .map(|(_, frame)| frame.clone())
            .collect()
    }

    /// フレームの名前 (順に. 知らせを受けるまでは, 始めのフレームだけ).
    pub fn frame_names(&self) -> Vec<String> {
        if self.frames.is_empty() {
            return vec![FIRST_FRAME.to_string()];
        }
        self.frames.iter().map(|frame| frame.name.clone()).collect()
    }

    /// 選んでいるフレームの名前.
    pub fn selected_frame(&self) -> String {
        self.frame_names().swap_remove(self.selected_frame)
    }

    /// 覚えたウィンドウの設定に戻します (Emacs の `set-window-configuration`). 選ぶウィンドウのバッファが, 今のバッファになる.
    /// その後に消したバッファを出していたウィンドウは, 今のバッファを出す.
    ///
    /// # Errors
    ///
    /// 番号の設定が無いとき.
    pub fn restore_window_configuration(&mut self, id: usize) -> Result<(), String> {
        let config = self
            .window_configuration(id)
            .ok_or("Wrong type argument: window-configuration-p")?;
        self.layout = config.layout;
        self.window_buffers = config.window_buffers;
        // 設定を覚えた後に作ったウィンドウの番号と, 重ならない
        self.next_window = self
            .next_window
            .max(self.window_buffers.keys().max().map_or(1, |m| m + 1));
        self.select_window(config.selected)
    }

    /// 次のウィンドウを選びます (Emacs の `other-window` の 1). 最後の次は, 最初.
    pub fn other_window(&mut self, count: i64) {
        let ids = self.layout.window_ids();
        let index = ids.iter().position(|w| *w == self.selected).unwrap_or(0) as i64;
        let next = ids[(index + count).rem_euclid(ids.len() as i64) as usize];
        // 分け方にあるウィンドウは, 必ず出している
        let _ = self.select_window(next);
    }
}

/// 窓の枠の位置 (割合 %) を, 画面のマスにします.
fn to_cells(percent: f64, total: usize) -> usize {
    (percent / 100.0 * total as f64).round() as usize
}
