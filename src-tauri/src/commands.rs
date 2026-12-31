//! 画面 (フロントエンド) から呼ぶコマンド. Tauri に依存する部分は薄くして, 本体は普通の関数にします.
//! エディタの入力は `front::session_input` で受けます. ここは, 画面だけで使うもの (ファイル名の補完, サイドバーのツリー) と,
//! 画面に頼んだ操作の返事です.

use std::collections::BTreeMap;
use std::path::Path;

use rseditor_core::kill_ring::KillRing;
use rseditor_core::line_edit::{line_edit, Edited, Line, LineState};
use rseditor_core::startup::Options;
use serde::{Deserialize, Serialize};
#[cfg(not(tarpaulin_include))]
use std::sync::Arc;

#[cfg(not(tarpaulin_include))]
use tauri::State;

#[cfg(not(tarpaulin_include))]
use crate::scheme::host::Bridge;

/// 画面へ, エディタの操作を頼むイベントの名前.
pub const EDITOR_REQUEST_EVENT: &str = "editor-request";

pub use rseditor_core::startup::{choose_init_file, init_file_candidates, init_file_path};

/// 起動の引数を返します (初めに呼んだときに, 環境の引数から読む. 読めなければ引数は無いものとする).
///
/// # Returns
///
/// 起動の引数.
// 実際のプロセスの引数を読むため, カバレッジの対象外にする (読み方は `rseditor_core::startup::parse` で検証する).
#[cfg(not(tarpaulin_include))]
pub fn startup_options() -> &'static Options {
    static OPTIONS: std::sync::OnceLock<Options> = std::sync::OnceLock::new();
    OPTIONS.get_or_init(|| {
        let args: Vec<String> = std::env::args().skip(1).collect();
        rseditor_core::startup::parse(&args).unwrap_or_else(|error| {
            log::warn!("Could not read the arguments: {error}");
            Options::default()
        })
    })
}

/// 画面からの, エディタの操作の返事を受け取ります.
///
/// # Arguments
///
/// * `id` - 頼みの番号.
/// * `value` - 結果.
/// * `error` - 失敗の内容 (成功したときは `None`).
/// * `bridge` - 画面に頼む仕組み.
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn editor_reply(
    id: u64,
    value: serde_json::Value,
    error: Option<String>,
    bridge: State<'_, Arc<Bridge>>,
) {
    if !bridge.reply(id, value, error) {
        log::warn!("No request is waiting for the reply {}", id);
    }
}

/// ディレクトリの中の名前を, 名前の順に返します (ファイル名の補完). ディレクトリには, 後ろに `/` を付けます.
///
/// # Arguments
///
/// * `path` - ディレクトリのパス.
///
/// # Returns
///
/// 名前. 読めなければ, 理由の文字列の [`Err`].
#[tauri::command]
pub fn list_directory(path: String) -> Result<Vec<String>, String> {
    let entries = std::fs::read_dir(&path).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            // シンボリックリンクは, 指す先で決める
            if entry.path().is_dir() {
                name + "/"
            } else {
                name
            }
        })
        .collect();
    names.sort();
    Ok(names)
}

/// ファイルかディレクトリを作ります (サイドバーのツリーから). 同じ名前があれば失敗します.
///
/// # Arguments
///
/// * `path` - 作るパス (上のディレクトリは, あること).
/// * `directory` - ディレクトリを作るなら真, 空のファイルを作るなら偽.
///
/// # Returns
///
/// 作れなければ, 理由の文字列の [`Err`].
#[tauri::command]
pub fn create_path(path: String, directory: bool) -> Result<(), String> {
    if directory {
        std::fs::create_dir(&path)
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map(|_| ())
    }
    .map_err(|e| format!("{path}: {e}"))
}

/// ファイルかディレクトリの名前を変えます (サイドバーのツリーから). 変え先に同じ名前があれば失敗します (上書きしない).
///
/// # Arguments
///
/// * `from` - 今のパス.
/// * `to` - 変えたあとのパス.
///
/// # Returns
///
/// 変えられなければ, 理由の文字列の [`Err`].
#[tauri::command]
pub fn rename_path(from: String, to: String) -> Result<(), String> {
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err(format!("{to}: File exists"));
    }
    std::fs::rename(&from, &to).map_err(|e| format!("{from}: {e}"))
}

/// ファイルか, ディレクトリ (中身ごと) を消します (サイドバーのツリーから. 確かめるのは画面の側).
///
/// # Arguments
///
/// * `path` - 消すパス. シンボリックリンクは, リンクだけを消す.
///
/// # Returns
///
/// 消せなければ, 理由の文字列の [`Err`].
#[tauri::command]
pub fn delete_path(path: String) -> Result<(), String> {
    let result = match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&path),
        Ok(_) => std::fs::remove_file(&path),
        Err(e) => Err(e),
    };
    result.map_err(|e| format!("{path}: {e}"))
}

/// コードの一片 (色の付く所と, 付かない所).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CodeSegment {
    /// 文字.
    pub text: String,
    /// 種類の名前 (CSS のクラスは `cm-tok-<名前>`). 色が付かなければ `None`.
    pub kind: Option<String>,
}

/// コードを, 言語に合わせた色付けで, 一片ずつに分けます (Markdown のビューアが使う).
///
/// # Arguments
///
/// * `language` - コードブロックの言語の名前 (` ```rust ` の `rust`).
/// * `text` - コード.
///
/// # Returns
///
/// 続けて並べると `text` になる, 一片の並び. 知らない言語なら, 空.
#[tauri::command]
pub fn highlight_code(language: String, text: String) -> Vec<CodeSegment> {
    use rseditor_core::highlight::{tokenize, Language};
    let Some(language) = Language::from_fence_name(&language) else {
        return Vec::new();
    };
    let chars: Vec<char> = text.chars().collect();
    let mut segments = Vec::new();
    let mut at = 0;
    let mut push = |from: usize, to: usize, kind: Option<&str>| {
        if from < to {
            segments.push(CodeSegment {
                text: chars[from..to].iter().collect(),
                kind: kind.map(str::to_string),
            });
        }
    };
    for span in tokenize(language, &text) {
        push(at, span.start, None);
        push(span.start, span.end, Some(span.kind.name()));
        at = span.end;
    }
    push(at, chars.len(), None);
    segments
}

/// 画像の最大の大きさ (バイト).
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// 画像のファイルを, `data:` の URL にします (Markdown のビューアの相対パスの画像に使う).
///
/// # Arguments
///
/// * `path` - 画像のファイルのパス.
///
/// # Returns
///
/// `data:image/...;base64,...`. 画像の拡張子でないか, 大きすぎるか, 読めなければ, エラー.
#[tauri::command]
pub fn read_image(path: String) -> Result<String, String> {
    use base64::Engine;
    let extension = Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let mime = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        _ => return Err(format!("{path}: Not an image")),
    };
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > MAX_IMAGE_BYTES {
        return Err(format!("{path}: File too large"));
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// 画面の表示の言語を返します (環境変数 `LC_ALL`, `LC_MESSAGES`, `LANG`, 無ければ OS の表示言語から).
///
/// # Returns
///
/// 言語の符号 (`ja`, `en` など). 分からなければ [`None`] (画面は, ブラウザーの言語を使う).
#[tauri::command]
pub fn ui_language() -> Option<String> {
    rseditor_core::startup::language_with_os(
        |name| std::env::var(name).ok(),
        sys_locale::get_locale(),
    )
}

/// ホームディレクトリを返します (Unix は環境変数 `HOME`, 無ければ passwd. Windows はユーザーのプロファイル).
///
/// # Returns
///
/// ホームディレクトリ. 分からなければ, 理由の文字列の [`Err`].
#[tauri::command]
pub fn home_dir() -> Result<String, String> {
    dirs::home_dir()
        .map(|home| rseditor_core::scheme::system::path_string(&home))
        .ok_or_else(|| "No home directory".to_string())
}

/// クリップボードの文字を返します. WebKitGTK は画面からの読み取りを拒むので, GTK で読みます.
///
/// # Returns
///
/// 文字. 文字が無いとき, Linux でないときは `None` (画面は WebView で読む).
// GTK とディスプレイが要るため, カバレッジの対象外にする.
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub fn read_clipboard() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD)
            .wait_for_text()
            .map(|text| text.to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// プロジェクトの根 (`.git` のある, 上のディレクトリ. 無ければそのディレクトリ) を返します.
///
/// # Arguments
///
/// * `directory` - ディレクトリ.
///
/// # Returns
///
/// プロジェクトの根.
#[tauri::command]
pub fn project_root(directory: String) -> String {
    rseditor_core::scheme::system::path_string(&crate::search::project_root(Path::new(&directory)))
}

/// プロジェクトの根の下の, git の状態を返します (`git status`). 大きいリポジトリで画面が止まらないように, 別のスレッドで調べます.
///
/// # Arguments
///
/// * `root` - プロジェクトの根.
///
/// # Returns
///
/// 絶対パスと状態. 調べられなければ, 空.
#[tauri::command]
pub async fn git_status(root: String) -> BTreeMap<String, &'static str> {
    tauri::async_runtime::spawn_blocking(move || crate::search::git_status(&root))
        .await
        .unwrap_or_default()
}

/// ミニバッファの行の編集の頼み.
#[derive(Debug, Clone, Deserialize)]
pub struct LineRequest {
    /// キー (Emacs の書き方).
    pub key: String,
    /// 入力した文字.
    pub text: String,
    /// カーソルの位置 (文字で数える).
    pub cursor: usize,
    /// 直前の編集.
    pub last: LineState,
    /// クリップボードの文字 (`C-y` のときだけ. ほかのアプリが書いた文字を貼るため).
    pub clipboard: Option<String>,
}

/// ミニバッファの行の編集の結果.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineReply {
    /// 編集の後の文字.
    pub text: String,
    /// カーソルの位置 (文字で数える).
    pub cursor: usize,
    /// 次の頼みに渡す, 直前の編集.
    pub last: LineState,
    /// クリップボードに書く文字 (切ったとき).
    pub killed: Option<String>,
}

/// ミニバッファの行の編集をします ([`line_edit`]).
///
/// # Arguments
///
/// * `request` - 頼み.
/// * `kill_ring` - エディタの kill-ring.
///
/// # Returns
///
/// 行の編集のキーでなければ `None`.
pub fn edit_line(request: &LineRequest, kill_ring: &mut KillRing) -> Option<LineReply> {
    // kill-ring の先頭と違う文字がクリップボードにあれば, ほかのアプリが書いたものとして入れる
    if let Some(text) = request.clipboard.as_deref() {
        if !text.is_empty() && kill_ring.head() != Some(text) {
            kill_ring.kill_new(text, false);
        }
    }
    let line = Line {
        text: request.text.clone(),
        cursor: request.cursor,
        state: request.last.clone(),
    };
    let Edited { line, killed } = line_edit(&request.key, &line, kill_ring)?;
    Some(LineReply {
        text: line.text,
        cursor: line.cursor,
        last: line.state,
        killed,
    })
}
