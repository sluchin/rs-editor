//! ターミナルのエディタ: キーを受けて, コマンドを動かし (コマンドループは核の [`CommandLoop`]), 画面を描く.

use rseditor_core::error::Error;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use rseditor_core::command_loop::CommandLoop;
use rseditor_core::editor::Editor;
use rseditor_core::files;
use rseditor_core::keymap::Keymap;
use rseditor_core::scheme::editor_host::EditorHost;

use crate::render::{render_with, Display};
use crate::screen::Screen;
use crate::ui::{next_key, wait_key, UiHost, UiState};
use rseditor_core::sync::LockExt;

/// シェルが動いている間の, 出力を見に行く間隔.
const SHELL_TICK: std::time::Duration = std::time::Duration::from_millis(50);

/// ターミナルのエディタ.
pub struct App {
    /// コマンドループ (エディタと評価器を持つ).
    commands: CommandLoop<UiHost>,
    /// 画面とその状態.
    state: Arc<Mutex<UiState>>,
}

impl App {
    /// エディタを作ります. 基本の編集のコマンド (`lisp/simple.scm` など) を読み, ファイルを開く.
    ///
    /// # Arguments
    ///
    /// * `screen` - 画面.
    /// * `files` - 開くファイル.
    ///
    /// # Errors
    ///
    /// 基本のコマンドを読めないとき.
    pub fn new(screen: Box<dyn Screen>, files: &[String]) -> Result<Self, Error> {
        let mut editor = Editor::new();
        editor
            .get_buffer_create(rseditor_core::editor::MESSAGES_BUFFER)
            .set_read_only(true);
        let editor = Arc::new(Mutex::new(editor));
        let keymap = Arc::new(Mutex::new(Keymap::default()));
        let state = Arc::new(Mutex::new(UiState {
            screen,
            message: String::new(),
            echoed: false,
            tops: BTreeMap::new(),
            quit: false,
            display: Display::default(),
            macro_keys: Default::default(),
            macro_loop: Vec::new(),
            executing_macro: false,
            macro_suspended: false,
            recent_keys: VecDeque::new(),
            histories: BTreeMap::new(),
            history_regexp: String::new(),
        }));
        let ui = UiHost::new(state.clone(), editor.clone(), keymap.clone());
        let host = EditorHost::shared(editor, ui);
        let commands = CommandLoop::new(host, rseditor_core::scheme::loadup::evaluator(), keymap)?;
        let app = App { commands, state };
        // ツリーは, サイドバーが無いので, ウィンドウに出す
        app.eval("(set! project-tree-in-window #t)")?;
        app.open_files(files)?;
        Ok(app)
    }

    /// 起動の引数のファイルを開きます (最後のファイルを出す. Emacs と同じ).
    ///
    /// # Errors
    ///
    /// 開けなかったとき.
    pub fn open_files(&self, files: &[String]) -> Result<(), Error> {
        for file in rseditor_core::startup::absolute_files(&self.commands, files) {
            // Lisp の find-file-noselect (find-file-hook を動かす)
            self.eval(&format!(
                "(pop-to-buffer-same-window (find-file-noselect {file}))"
            ))?;
        }
        Ok(())
    }

    /// 起動の引数を当てます (`--chdir`, `--init-directory`, `--debug-init`). 初期設定ファイルを読む前に呼びます.
    pub fn apply_startup(&self, options: &rseditor_core::startup::Options) {
        rseditor_core::startup::apply_options(&self.commands, options);
    }

    /// 前のセッションのバッファを戻します (`desktop-save-mode`). 初期設定ファイルのあとで呼びます.
    pub fn restore_desktop(&self, options: &rseditor_core::startup::Options) {
        if let Some(error) = rseditor_core::startup::restore_desktop(&self.commands, options) {
            self.show_error(error);
        }
    }

    /// ファイルを指定せずに起動したら, 始めの画面を出す.
    pub fn show_startup_screen(&self, options: &rseditor_core::startup::Options) {
        rseditor_core::startup::show_startup_screen(&self.commands, options);
    }

    /// このセッションの自動保存のファイルの一覧を書き始める (`recover-session` が読む).
    pub fn start_auto_save_list(&self) {
        let _ = self.commands.eval("(files--start-auto-save-list)");
    }

    /// 初期設定ファイルを読みます. 失敗したら, `*Warnings*` とエコー領域に出します.
    pub fn load_init(&self, path: Option<&std::path::Path>) {
        if let Some(error) = rseditor_core::startup::load_init(&self.commands, path) {
            self.show_error(error);
        }
    }

    /// エコー領域に出し, *Messages* にも書きます.
    fn show_error(&self, error: String) {
        self.host().editor().append_message(&error);
        self.state.lock_recover().message = error;
    }

    /// Scheme を評価します (初期設定ファイルを読むときなど).
    ///
    /// # Errors
    ///
    /// 評価に失敗したとき.
    pub fn eval(&self, code: &str) -> Result<String, Error> {
        self.commands.eval(code)
    }

    /// エディタの状態.
    pub fn host(&self) -> &EditorHost<UiHost> {
        self.commands.host()
    }

    /// 終わるか.
    pub fn quit(&self) -> bool {
        self.state.lock_recover().quit
    }

    /// エコー領域の文字.
    pub fn message(&self) -> String {
        self.state.lock_recover().message.clone()
    }

    /// 画面を描きます.
    pub fn draw(&self) {
        let mut editor = self.host().editor();
        let mut state = self.state.lock_recover();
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
            None,
            display,
        );
        state.screen.draw(&frame);
    }

    /// 画面を描いて, キーを読み, 終わるまで繰り返します.
    pub fn run(&mut self) {
        let mut idle = std::time::Duration::ZERO;
        let mut since_tick = std::time::Duration::ZERO;
        loop {
            self.draw();
            // 待つ間は, 1 秒ごとに, 外で書き換わったファイルを読み直す (`auto-revert-mode`).
            // 入力が 30 秒止まったら, 自動保存する (Emacs の `auto-save-timeout`)
            // シェルが動いている間は, 出力をすぐに出せるように, 短く待つ
            let running = {
                let editor = &self.host().editor();
                editor.processes.is_running() || editor.acp.is_running() || editor.background_work
            };
            let tick = if running {
                SHELL_TICK
            } else {
                files::IDLE_TICK
            };
            if !wait_key(&self.state, tick) {
                since_tick += tick;
                if since_tick >= files::IDLE_TICK {
                    since_tick = std::time::Duration::ZERO;
                    self.auto_revert();
                } else {
                    let _ = self.commands.eval("(shell-tick) (agent-shell-tick)");
                }
                idle += tick;
                if idle >= files::AUTO_SAVE_TIMEOUT {
                    idle = std::time::Duration::ZERO;
                    self.auto_save();
                }
                continue;
            }
            idle = std::time::Duration::ZERO;
            match next_key(&self.state) {
                Some((key, from_screen)) => {
                    // 新しいコマンドの始めのキーは, マクロを終えるコマンドのキーを除くために, 覚える前に知らせる
                    if self.commands.at_command_start() {
                        self.host().editor().kbd_macro.begin_command();
                    }
                    if from_screen {
                        self.host().editor().kbd_macro.record(&key);
                    }
                    self.handle_key(&key);
                    // 画面から読んだキーが 300 個になったら, 自動保存する (Emacs の `auto-save-interval`)
                    if from_screen && files::note_key(&mut self.host().editor()) {
                        self.auto_save();
                    }
                }
                None => break,
            }
            if self.quit() {
                break;
            }
        }
    }

    /// キーボードマクロのキーが残っていれば, 全て処理します (`run` は, キーを読むときに同じ順で処理する).
    pub fn flush_macro(&mut self) {
        loop {
            let key = self.state.lock_recover().pop_macro_key();
            match key {
                Some(key) => self.handle_key(&key),
                None => break,
            }
        }
    }

    /// ファイルが外で書き換わっていれば, `auto-revert-mode` のバッファを読み直します (`auto-revert-interval` 秒ごと).
    /// `flyspell-mode` のバッファの新しい語も確かめ, サーバーへの頼みに答えます.
    pub fn auto_revert(&mut self) {
        let _ = self.commands.eval(
            "(idle-tick auto-revert-tick flyspell-tick server-tick mcp-server-tick shell-tick agent-shell-tick)",
        );
    }

    /// 書き換えたファイルのバッファを, 自動保存のファイル (`#名前#`) に書きます (Emacs の `do-auto-save`).
    /// 書いたら, "Auto-saving...done" と出します.
    pub fn auto_save(&mut self) {
        if files::auto_save(&mut self.host().editor()) > 0 {
            self.state.lock_recover().message = "Auto-saving...done".to_string();
        }
    }

    /// キーを 1 つ処理します.
    pub fn handle_key(&mut self, key: &str) {
        self.state.lock_recover().echoed = false;
        self.commands.handle_key(key);
    }
}
