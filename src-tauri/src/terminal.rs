//! 画面の下のターミナル. 疑似端末 (PTY) は共通の crate (`rs-pty`) が持ち, ここは Tauri のコマンドと, 起動するシェルと
//! ディレクトリの決め方だけを受け持つ.

use std::path::PathBuf;

use rs_pty::shell::{MingwShell, Shell};
use serde::Serialize;

/// 疑似端末の出力を, 画面に知らせるイベントの名前. ペイロードは [`TerminalOutput`].
pub const EVENT_OUTPUT: &str = "terminal-output";
/// 疑似端末の中のプロセスが終了したことを, 画面に知らせるイベントの名前. ペイロードは [`TerminalExit`].
pub const EVENT_EXIT: &str = "terminal-exit";

/// [`EVENT_OUTPUT`] のペイロード.
#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub struct TerminalOutput {
    /// 出力した疑似端末の ID.
    pub id: u32,
    /// 出力の文字列.
    pub data: String,
}

/// [`EVENT_EXIT`] のペイロード.
#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub struct TerminalExit {
    /// 終了した疑似端末の ID.
    pub id: u32,
}

/// ターミナルで起動するシェルを決めます (環境変数の `SHELL`, Windows では `COMSPEC`).
///
/// # Arguments
///
/// * `detected` - 見つかった MinGW 系のシェル.
/// * `default_shell` - 既定のシェルのパス.
///
/// # Returns
///
/// 起動するシェル. 決められなければ, 理由の文字列.
pub fn terminal_shell(detected: &[MingwShell], default_shell: &str) -> Result<Shell, String> {
    rs_pty::shell::resolve(None, &[], detected, default_shell)
}

/// シェルを起動するディレクトリを決めます.
///
/// # Arguments
///
/// * `dir` - 画面が渡したディレクトリ (今のバッファのプロジェクトの根など).
///
/// # Returns
///
/// 存在するディレクトリならそのパス. 無ければ `None` (起動したプロセスのディレクトリを引き継ぐ).
pub fn terminal_cwd(dir: Option<&str>) -> Option<PathBuf> {
    let path = PathBuf::from(dir?);
    path.is_dir().then_some(path)
}

/// シェルを疑似端末の中で起動します. 同じ ID の疑似端末が起動していれば, 終了させて置き換えます.
///
/// 出力は [`EVENT_OUTPUT`], 終了は [`EVENT_EXIT`] のイベントで知らせます.
///
/// # Arguments
///
/// * `app` - アプリケーションのハンドル (イベントの送信に使う).
/// * `state` - 疑似端末の状態.
/// * `id` - 疑似端末の ID (画面が決める).
/// * `rows` - 行数.
/// * `cols` - 桁数.
/// * `cwd` - シェルを起動するディレクトリ.
///
/// # Returns
///
/// 成功した場合は [`Ok`]. 起動に失敗した場合は, 理由の文字列.
// Tauri のイベントと疑似端末の起動をつなぐだけなので, カバレッジの対象外にする (決め方は terminal_shell と terminal_cwd で検証する).
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn start_terminal<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, rs_pty::pty::PtyState>,
    id: u32,
    rows: u16,
    cols: u16,
    cwd: Option<String>,
) -> Result<(), String> {
    use tauri::Emitter;
    let shell = terminal_shell(
        &rs_pty::shell::detect_mingw_shells(),
        &rs_pty::pty::default_shell(),
    )?;
    let output_app = app.clone();
    let session = rs_pty::pty::PtySession::spawn(
        &shell,
        terminal_cwd(cwd.as_deref()).as_deref(),
        rows,
        cols,
        move |data| {
            // 画面が閉じたあとの送信の失敗は、捨てて構わない
            let _ = output_app.emit(EVENT_OUTPUT, TerminalOutput { id, data });
        },
        move || {
            let _ = app.emit(EVENT_EXIT, TerminalExit { id });
        },
    )?;
    log::info!("Started the terminal: id={id} program={}", shell.program);
    state.replace(id, session);
    Ok(())
}

/// 疑似端末に文字列を書き込みます (キー入力の送信).
///
/// # Arguments
///
/// * `state` - 疑似端末の状態.
/// * `id` - 疑似端末の ID.
/// * `data` - 書き込む文字列.
///
/// # Returns
///
/// 成功した場合は [`Ok`]. 疑似端末が無いか, 書き込みに失敗した場合は, 理由の文字列.
// 疑似端末の状態を呼ぶだけなので, カバレッジの対象外にする (rs-pty で検証する).
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn write_terminal(
    state: tauri::State<'_, rs_pty::pty::PtyState>,
    id: u32,
    data: String,
) -> Result<(), String> {
    state.write(id, &data)
}

/// 疑似端末の大きさを変えます.
///
/// # Arguments
///
/// * `state` - 疑似端末の状態.
/// * `id` - 疑似端末の ID.
/// * `rows` - 行数.
/// * `cols` - 桁数.
///
/// # Returns
///
/// 成功した場合は [`Ok`]. 疑似端末が無いか, 失敗した場合は, 理由の文字列.
// 疑似端末の状態を呼ぶだけなので, カバレッジの対象外にする (rs-pty で検証する).
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn resize_terminal(
    state: tauri::State<'_, rs_pty::pty::PtyState>,
    id: u32,
    rows: u16,
    cols: u16,
) -> Result<(), String> {
    state.resize(id, rows, cols)
}

/// 疑似端末を終了します. 起動していなければ, 何もしません.
///
/// # Arguments
///
/// * `state` - 疑似端末の状態.
/// * `id` - 疑似端末の ID.
// 疑似端末の状態を呼ぶだけなので, カバレッジの対象外にする (rs-pty で検証する).
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn stop_terminal(state: tauri::State<'_, rs_pty::pty::PtyState>, id: u32) {
    state.stop(id);
}
