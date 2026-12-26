//! 画面の下のターミナル. 疑似端末 (PTY) は共通の crate (`rs-pty`) が持ち, ここは Tauri のコマンドと, 起動するシェルと
//! ディレクトリの決め方だけを受け持つ.

use std::path::{Path, PathBuf};

use rs_pty::shell::{MingwShell, Shell};
use serde::Serialize;

use crate::session_log::{open_log_file, LogState, SessionLog};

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
    Ok(rs_pty::shell::resolve(None, &[], detected, default_shell)?)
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
    use tauri::{Emitter, Manager};
    let mut shell = terminal_shell(
        &rs_pty::shell::detect_mingw_shells(),
        &rs_pty::pty::default_shell(),
    )?;
    // アプリが XWayland にした設定を, シェルから起動するアプリに引き継がない
    shell.env.extend(crate::window_state::child_gdk_backend(
        crate::window_state::forced_x11(),
    ));
    let output_app = app.clone();
    let exit_app = app.clone();
    let session = rs_pty::pty::PtySession::spawn(
        &shell,
        terminal_cwd(cwd.as_deref()).as_deref(),
        rows,
        cols,
        move |data| {
            if let Some(logs) = output_app.try_state::<LogState>() {
                logs.record(id, &data);
            }
            // 画面が閉じたあとの送信の失敗は、捨てて構わない
            let _ = output_app.emit(EVENT_OUTPUT, TerminalOutput { id, data });
        },
        move || {
            if let Some(logs) = exit_app.try_state::<LogState>() {
                logs.stop(id);
            }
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
    Ok(state.write(id, &data)?)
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
    Ok(state.resize(id, rows, cols)?)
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

/// ターミナルの出力の記録の置き場所 (ディレクトリ) を返します.
///
/// # Arguments
///
/// * `data_dir` - OS のデータディレクトリ.
///
/// # Returns
///
/// `<データディレクトリ>/rseditor/terminal-logs`.
pub fn terminal_log_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("rseditor").join("terminal-logs")
}

/// 記録するファイルの名前を決めます.
///
/// # Arguments
///
/// * `id` - 疑似端末の ID.
/// * `stamp` - 開始した日時の文字列 (`20261219-093000`).
///
/// # Returns
///
/// `terminal-<ID>-<日時>.log`.
pub fn terminal_log_name(id: u32, stamp: &str) -> String {
    format!("terminal-{id}-{stamp}.log")
}

/// 疑似端末の出力を, 新しいファイルへ記録し始めます. 同じ疑似端末を記録中なら, 新しいファイルに切り替えます.
///
/// 制御文字は取り除きます (読める文字だけを記録する).
///
/// # Arguments
///
/// * `state` - 記録の状態.
/// * `dir` - ファイルを置くディレクトリ. 無ければ作る.
/// * `id` - 疑似端末の ID.
/// * `stamp` - 開始した日時の文字列 (ファイル名に使う).
///
/// # Returns
///
/// 記録するファイルのパス. ディレクトリやファイルを作れなかった場合は, 理由の文字列.
pub fn begin_log(state: &LogState, dir: &Path, id: u32, stamp: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Could not create the directory ({}): {e}", dir.display()))?;
    let path = dir.join(terminal_log_name(id, stamp));
    let file = open_log_file(&path, true)?;
    state.start(id, SessionLog::new(Box::new(file), true, None));
    Ok(path)
}

/// 疑似端末の出力を, ファイルへ記録し始めます.
///
/// # Arguments
///
/// * `state` - 記録の状態.
/// * `id` - 疑似端末の ID.
///
/// # Returns
///
/// 記録するファイルのパス. 始められなかった場合は, 理由の文字列.
// 現在の日時とデータディレクトリを渡すだけなので, カバレッジの対象外にする (begin_log で検証する).
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn start_terminal_log(state: tauri::State<'_, LogState>, id: u32) -> Result<String, String> {
    let data_dir = dirs::data_local_dir().ok_or("Could not find the data directory")?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let path = begin_log(&state, &terminal_log_dir(&data_dir), id, &stamp)?;
    log::info!(
        "Started recording the terminal: id={id} path={}",
        path.display()
    );
    Ok(path.to_string_lossy().into_owned())
}

/// 疑似端末の出力の記録を止めます. 記録していなければ, 何もしません.
///
/// # Arguments
///
/// * `state` - 記録の状態.
/// * `id` - 疑似端末の ID.
// 状態を呼ぶだけなので, カバレッジの対象外にする (LogState で検証する).
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn stop_terminal_log(state: tauri::State<'_, LogState>, id: u32) {
    if state.stop(id) {
        log::info!("Stopped recording the terminal: id={id}");
    }
}
