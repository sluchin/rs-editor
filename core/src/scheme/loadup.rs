//! 起動のときに読む Lisp (Emacs の loadup.el に当たる). ビルドのときに埋め込み, 評価器を作るときに, この順で評価します.

use crate::error::Error;
use crate::scheme::evaluator::Evaluator;
use crate::scheme::host::Host;

/// 読むファイル (`lisp/` からのパスと, 中身).
pub const FILES: &[(&str, &str)] = &[
    ("lisp/subr.scm", include_str!("../../../lisp/subr.scm")),
    ("lisp/window.scm", include_str!("../../../lisp/window.scm")),
    ("lisp/files.scm", include_str!("../../../lisp/files.scm")),
    (
        "lisp/help-fns.scm",
        include_str!("../../../lisp/help-fns.scm"),
    ),
    (
        "lisp/compile.scm",
        include_str!("../../../lisp/compile.scm"),
    ),
    ("lisp/help.scm", include_str!("../../../lisp/help.scm")),
    (
        "lisp/tutorial.scm",
        include_str!("../../../lisp/tutorial.scm"),
    ),
    ("lisp/dired.scm", include_str!("../../../lisp/dired.scm")),
    ("lisp/shell.scm", include_str!("../../../lisp/shell.scm")),
    ("lisp/eshell.scm", include_str!("../../../lisp/eshell.scm")),
    ("lisp/term.scm", include_str!("../../../lisp/term.scm")),
    (
        "lisp/dired-aux.scm",
        include_str!("../../../lisp/dired-aux.scm"),
    ),
    ("lisp/wdired.scm", include_str!("../../../lisp/wdired.scm")),
    (
        "lisp/autorevert.scm",
        include_str!("../../../lisp/autorevert.scm"),
    ),
    (
        "lisp/bookmark.scm",
        include_str!("../../../lisp/bookmark.scm"),
    ),
    (
        "lisp/recentf.scm",
        include_str!("../../../lisp/recentf.scm"),
    ),
    (
        "lisp/desktop.scm",
        include_str!("../../../lisp/desktop.scm"),
    ),
    (
        "lisp/buff-menu.scm",
        include_str!("../../../lisp/buff-menu.scm"),
    ),
    (
        "lisp/ibuffer.scm",
        include_str!("../../../lisp/ibuffer.scm"),
    ),
    (
        "lisp/iso-transl.scm",
        include_str!("../../../lisp/iso-transl.scm"),
    ),
];

/// エディタの基本のコマンド (Emacs の `simple.el` などに当たる). 画面とターミナルのアプリが, コマンドループを作るときに,
/// この順で読む ([`load_editor_files`]). 評価器だけを使うテストでは読まない.
pub const EDITOR_FILES: &[(&str, &str)] = &[
    ("lisp/simple.scm", include_str!("../../../lisp/simple.scm")),
    (
        "lisp/replace.scm",
        include_str!("../../../lisp/replace.scm"),
    ),
    (
        "lisp/isearch.scm",
        include_str!("../../../lisp/isearch.scm"),
    ),
    (
        "lisp/uniquify.scm",
        include_str!("../../../lisp/uniquify.scm"),
    ),
    (
        "lisp/windmove.scm",
        include_str!("../../../lisp/windmove.scm"),
    ),
    ("lisp/winner.scm", include_str!("../../../lisp/winner.scm")),
    ("lisp/modes.scm", include_str!("../../../lisp/modes.scm")),
    ("lisp/imenu.scm", include_str!("../../../lisp/imenu.scm")),
    ("lisp/eldoc.scm", include_str!("../../../lisp/eldoc.scm")),
    ("lisp/ielm.scm", include_str!("../../../lisp/ielm.scm")),
    (
        "lisp/paredit.scm",
        include_str!("../../../lisp/paredit.scm"),
    ),
    (
        "lisp/markdown.scm",
        include_str!("../../../lisp/markdown.scm"),
    ),
    ("lisp/skk.scm", include_str!("../../../lisp/skk.scm")),
    ("lisp/kmacro.scm", include_str!("../../../lisp/kmacro.scm")),
    (
        "lisp/tab-bar.scm",
        include_str!("../../../lisp/tab-bar.scm"),
    ),
    (
        "lisp/add-log.scm",
        include_str!("../../../lisp/add-log.scm"),
    ),
    ("lisp/frames.scm", include_str!("../../../lisp/frames.scm")),
    ("lisp/server.scm", include_str!("../../../lisp/server.scm")),
    ("lisp/etags.scm", include_str!("../../../lisp/etags.scm")),
    (
        "lisp/diff-mode.scm",
        include_str!("../../../lisp/diff-mode.scm"),
    ),
    ("lisp/vc.scm", include_str!("../../../lisp/vc.scm")),
    ("lisp/ispell.scm", include_str!("../../../lisp/ispell.scm")),
    (
        "lisp/diff-hl.scm",
        include_str!("../../../lisp/diff-hl.scm"),
    ),
    ("lisp/ediff.scm", include_str!("../../../lisp/ediff.scm")),
    (
        "lisp/two-column.scm",
        include_str!("../../../lisp/two-column.scm"),
    ),
    (
        "lisp/project-tree.scm",
        include_str!("../../../lisp/project-tree.scm"),
    ),
    ("lisp/rect.scm", include_str!("../../../lisp/rect.scm")),
    ("lisp/sort.scm", include_str!("../../../lisp/sort.scm")),
    (
        "lisp/register.scm",
        include_str!("../../../lisp/register.scm"),
    ),
    ("lisp/abbrev.scm", include_str!("../../../lisp/abbrev.scm")),
    (
        "lisp/minibuffer.scm",
        include_str!("../../../lisp/minibuffer.scm"),
    ),
    (
        "lisp/dabbrev.scm",
        include_str!("../../../lisp/dabbrev.scm"),
    ),
    (
        "lisp/hippie-exp.scm",
        include_str!("../../../lisp/hippie-exp.scm"),
    ),
    ("lisp/xref.scm", include_str!("../../../lisp/xref.scm")),
    ("lisp/info.scm", include_str!("../../../lisp/info.scm")),
    ("lisp/view.scm", include_str!("../../../lisp/view.scm")),
    (
        "lisp/project.scm",
        include_str!("../../../lisp/project.scm"),
    ),
    (
        "lisp/filecache.scm",
        include_str!("../../../lisp/filecache.scm"),
    ),
    (
        "lisp/user-commands.scm",
        include_str!("../../../lisp/user-commands.scm"),
    ),
    ("lisp/emoji.scm", include_str!("../../../lisp/emoji.scm")),
    ("lisp/calc.scm", include_str!("../../../lisp/calc.scm")),
    (
        "lisp/calendar.scm",
        include_str!("../../../lisp/calendar.scm"),
    ),
    (
        "lisp/message.scm",
        include_str!("../../../lisp/message.scm"),
    ),
    ("lisp/eww.scm", include_str!("../../../lisp/eww.scm")),
    (
        "lisp/agent-shell.scm",
        include_str!("../../../lisp/agent-shell.scm"),
    ),
    (
        "lisp/agent-shell-markdown.scm",
        include_str!("../../../lisp/agent-shell-markdown.scm"),
    ),
    (
        "lisp/agent-shell-viewport.scm",
        include_str!("../../../lisp/agent-shell-viewport.scm"),
    ),
    (
        "lisp/agent-terminal.scm",
        include_str!("../../../lisp/agent-terminal.scm"),
    ),
    ("lisp/mcp.scm", include_str!("../../../lisp/mcp.scm")),
    ("lisp/lookup.scm", include_str!("../../../lisp/lookup.scm")),
    ("lisp/cscope.scm", include_str!("../../../lisp/cscope.scm")),
    ("lisp/custom.scm", include_str!("../../../lisp/custom.scm")),
    (
        "lisp/startup-screen.scm",
        include_str!("../../../lisp/startup-screen.scm"),
    ),
];

/// 起動のときに読む Lisp ([`FILES`]) を読んだ評価器を作ります.
///
/// # Returns
///
/// 評価器.
pub fn evaluator() -> Evaluator {
    Evaluator::with_files(FILES)
}

/// エディタの基本のコマンド ([`EDITOR_FILES`]) を読みます.
///
/// # Arguments
///
/// * `evaluator` - 評価器.
/// * `host` - エディタ.
///
/// # Errors
///
/// 読めないとき.
pub fn load_editor_files(evaluator: &Evaluator, host: &dyn Host) -> Result<(), Error> {
    evaluator.load_files(EDITOR_FILES, host)
}
