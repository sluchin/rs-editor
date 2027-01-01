//! 日本語などの入力 (IME) を, WebView で使うための設定.

/// 変換中の文字を, 入力欄の中 (カーソルの所) に出します.
///
/// Linux の wry は, WebView を作るときに変換中の文字の表示を切るので, IME の小窓にだけ出ます. それを戻します.
/// ほかの OS では, 初めから入力欄の中に出るので, 何もしません.
///
/// # Arguments
///
/// * `webview` - 設定する WebView.
// 実際の WebView が要るため, カバレッジの対象外にする.
#[cfg(not(tarpaulin_include))]
pub fn show_preedit(webview: &tauri::Webview) {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{InputMethodContextExt, WebViewExt};
        let result = webview.with_webview(|webview| {
            if let Some(context) = webview.inner().input_method_context() {
                context.set_enable_preedit(true);
            }
        });
        if let Err(e) = result {
            log::warn!("Failed to enable the preedit text: {}", e);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = webview;
}
