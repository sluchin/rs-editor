//! rseditor-core: Emacs のように使えるエディタの核. 画面 (Tauri) にもターミナルにも頼らない.
//!
//! Scheme の評価器 ([`scheme`]), ファイルの原子的な書き込み ([`atomic`]), バッファ ([`buffer`]. 本文, カーソル, マーク, 元に戻す履歴) と
//! kill-ring ([`kill_ring`]), ミニバッファの行の編集 ([`line_edit`]), ファイルの読み書きと自動保存 ([`files`]), 探す処理 ([`search`]), 構文 ([`syntax`]), ウィンドウの分け方 ([`window`]) と
//! エディタの状態 ([`editor`]. バッファの一覧, ウィンドウ, 前置引数), キーの割り当て ([`keymap`]) と
//! コマンドループ ([`command_loop`]. キーを引いてコマンドを動かす. 画面とターミナルで共通) を受け持ちます.

pub mod acp;
pub mod buffer;
pub mod casefiddle;
pub mod client;
pub mod command_loop;
pub mod comment;
pub mod editor;
pub mod files;
pub mod fill;
pub mod frame;
pub mod highlight;
pub mod indent;
pub mod indent_specs;
pub mod kbd_macro;
pub mod keymap;
pub mod kill_ring;
pub mod line_edit;
pub mod mcp;
pub mod mode;
pub mod paragraph;
pub mod paren;
pub mod process;
pub mod replace;
pub mod scheme;
pub mod scmfmt;
pub mod scmlint;
pub mod search;
pub mod server;
pub mod sexp;
pub mod spell;
pub mod startup;
pub mod syntax;
pub mod term;
pub mod view;
pub mod window;
pub mod word;

pub use rseditor_scheme::{atomic, error, filelock, sync};
