//! 新しいリリースをダウンロードして, アプリが終わるときに入れ替えます.
//!
//! 入れ替えをアプリの終了まで待つのは, 編集中の本文を失わないためです
//! (Windows では, 入れ替えがアプリを終わらせる).

use std::sync::{Mutex, MutexGuard, PoisonError};

/// 更新を入れ替える処理. 失敗したら, その理由を返す.
pub type Install = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// ダウンロードを終えて, 入れ替えを待っている更新 (版と, 入れ替える処理).
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<(String, Install)>>);

impl PendingUpdate {
    fn lock(&self) -> MutexGuard<'_, Option<(String, Install)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 同じ版を, すでにダウンロードしたかを返します.
    ///
    /// # Arguments
    ///
    /// * `version` - 調べる版.
    ///
    /// # Returns
    ///
    /// ダウンロードしてあれば `true`.
    pub fn has(&self, version: &str) -> bool {
        self.lock().as_ref().is_some_and(|(v, _)| v == version)
    }

    /// ダウンロードした更新を覚えます. 前の更新は捨てます.
    ///
    /// # Arguments
    ///
    /// * `version` - 更新の版.
    /// * `install` - 入れ替える処理.
    pub fn set(&self, version: String, install: Install) {
        *self.lock() = Some((version, install));
    }

    /// 覚えた更新があれば, 入れ替えます. 失敗しても, ログに残すだけで, 終了は止めません.
    pub fn install(&self) {
        let Some((version, install)) = self.lock().take() else {
            return;
        };
        log::info!("Installing the update: version={version}");
        match install() {
            Ok(()) => log::info!("Installed the update: version={version}"),
            Err(e) => log::error!("Failed to install the update {version}: {e}"),
        }
    }
}

/// 新しいリリースをダウンロードして, 署名を確かめます. 入れ替えは, アプリが終わるときに行います.
///
/// # Arguments
///
/// * `app` - アプリケーションのハンドル.
/// * `pending` - 入れ替えを待つ更新.
///
/// # Returns
///
/// 更新が見つからないとき, ダウンロードできないとき, 署名が合わないときは, その理由.
// 通信と, updater のプラグインが要るので, cargo test では検証できない.
#[cfg(not(tarpaulin_include))]
#[tauri::command]
pub async fn download_update(
    app: tauri::AppHandle,
    pending: tauri::State<'_, PendingUpdate>,
) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;

    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No update is available".to_string())?
        // 終わるときに入れ替えるので, Windows のインストーラーに起動し直させない
        .restart_after_install(false);
    let version = update.version.clone();
    if pending.has(&version) {
        return Ok(());
    }
    log::info!("Downloading the update: version={version}");
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    pending.set(
        version,
        Box::new(move || update.install(bytes).map_err(|e| e.to_string())),
    );
    Ok(())
}
