//! rseditor-scheme: エディタを拡張する Scheme (Lisp) の処理系. エディタの核 (`rseditor-core`) に頼らない.
//!
//! 読み込み ([`parser`]), 評価 ([`evaluator`]), 組み込みの手続き ([`builtins`], [`system`] など) からなります.
//! エディタの操作は [`host::Host`] に頼むので, エディタが無くても ([`host::NoHost`]) 計算とファイルの手続きを使えます.
//!
//! ```
//! use rseditor_scheme::evaluator::Evaluator;
//!
//! let evaluator = Evaluator::new();
//! assert_eq!(evaluator.eval("(+ 1 2)").unwrap(), "3");
//! ```
//!
//! 処理系と核が共に使う, エラー ([`error`]), ロックの補助 ([`sync`]), 原子的な書き込み ([`atomic`]), ファイルの錠
//! ([`filelock`]) もここに置きます.

pub mod atomic;
pub mod builtin_docs;
pub mod builtins;
pub mod calc;
pub mod editor_ops;
pub mod emacs_docs;
pub mod env;
pub mod error;
pub mod ert;
pub mod evaluator;
mod fasthash;
pub mod filelock;
pub mod help;
pub mod hooks;
pub mod host;
pub mod html;
pub mod keys;
pub mod macros;
pub mod net;
pub mod parser;
pub mod po;
pub mod registry;
pub mod sync;
pub mod system;
pub mod value;
