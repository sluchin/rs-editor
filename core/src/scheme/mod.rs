//! Scheme (Lisp) の処理系を, エディタの核につなぐ層.
//!
//! 処理系はクレート `rseditor-scheme` にあり, ここから再公開します. この層が持つのは, 核を直接動かす窓口
//! ([`editor_host`]) と, 起動のときに読む Lisp ([`loadup`]) です.

pub mod editor_host;
pub mod loadup;

pub use rseditor_scheme::{
    builtin_docs, builtins, editor_ops, emacs_docs, env, ert, evaluator, help, hooks, host, html,
    keys, macros, parser, po, registry, system, value,
};
