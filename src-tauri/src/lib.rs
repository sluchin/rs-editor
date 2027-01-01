//! rseditor: Emacs のように使えるエディタ (Scheme の評価器付き) のバックエンド.
//!
//! 画面のエディタ ([`session`]. 画面への窓口は `front`), 画面だけで使うコマンド ([`commands`]), Scheme の評価 ([`scheme`]), ディレクトリの中の検索 ([`search`]), ログ ([`logging`]) を受け持ちます.

pub mod commands;
#[cfg(not(tarpaulin_include))]
pub mod front;
pub mod ime;
pub mod logging;
pub mod search;
pub mod session;
pub mod session_log;
pub mod terminal;
pub mod updater;
/// ウィンドウの大きさ・位置・最大化の状態を保存して復元するモジュール.
pub mod window_state;

pub use rseditor_core::{atomic, scheme};

use std::sync::Arc;
use std::time::Duration;

use scheme::host::Bridge;

/// 画面の返事を待つ長さ (エディタの操作 1 つごと).
const EDITOR_TIMEOUT: Duration = Duration::from_secs(5);

/// ウィンドウを出さずに, 端末の中で動かします (`-nw`, `--batch`).
///
/// # Returns
///
/// プロセスの終了コード.
#[cfg(not(tarpaulin_include))]
#[cfg(unix)]
fn run_in_terminal(args: &[String]) -> i32 {
    rseditor_tui::run::run("rseditor", args)
}

/// 端末の画面 (ncurses) は, Windows では使えません.
#[cfg(not(tarpaulin_include))]
#[cfg(not(unix))]
fn run_in_terminal(_args: &[String]) -> i32 {
    eprintln!("rseditor: -nw, --terminal and --batch are not supported on this system");
    1
}

/// アプリケーションを起動します.
///
/// # Panics
///
/// Tauri の起動に失敗したとき.
#[cfg(not(tarpaulin_include))]
pub fn run() {
    use tauri::Manager;

    // 引数の誤りは, ログを始めたあとの `commands::startup_options` が知らせる
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--client") {
        let version = env!("CARGO_PKG_VERSION");
        std::process::exit(rseditor_core::client::run_process(&args[1..], version));
    }
    if args.first().is_some_and(|arg| arg == "--mcp") {
        std::process::exit(rseditor_core::mcp::run_process(&args[1..]));
    }
    if rseditor_core::startup::wants_terminal(&args) {
        std::process::exit(run_in_terminal(&args));
    }
    let options = rseditor_core::startup::parse(&args).unwrap_or_default();
    let version = env!("CARGO_PKG_VERSION");
    if let Some(text) = rseditor_core::startup::information(&options, "rseditor", version, true) {
        print!("{text}");
        return;
    }
    if let Some(name) = &options.daemon {
        let others = args
            .iter()
            .filter(|arg| rseditor_core::startup::daemon_argument(arg).is_none());
        if rseditor_core::client::server_running(name) {
            eprintln!("rseditor: the daemon named {name} is already running");
            std::process::exit(1);
        }
        if !options.foreground {
            let others: Vec<String> = others.cloned().collect();
            let started = rseditor_core::client::spawn_own_daemon(&others, name);
            if let Err(error) = &started {
                eprintln!("rseditor: {error}");
            }
            std::process::exit(i32::from(started.is_err()));
        }
    }
    // Wayland では, ウィンドウの位置を扱えない. 位置を記憶できるよう, XWayland (X11) で動かす.
    // GTK の初期化の前 (スレッドを作る前) に設定する.
    #[cfg(target_os = "linux")]
    window_state::prefer_x11(options.display.as_deref());
    logging::init_logging();
    log::info!("Started rseditor {}", env!("CARGO_PKG_VERSION"));
    let mut context: tauri::Context = tauri::generate_context!();
    if options.daemon.is_some() {
        // 画面を出さずに始める (頼みが来たら出す)
        for window in &mut context.config_mut().app.windows {
            window.visible = false;
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Arc::new(Bridge::new(EDITOR_TIMEOUT)))
        .manage(front::Inputs::default())
        .manage(rs_pty::pty::PtyState::default())
        .manage(session_log::LogState::default())
        .manage(updater::PendingUpdate::default())
        .manage(window_state::NormalState::default())
        .invoke_handler(tauri::generate_handler![
            logging::log_frontend_message,
            commands::editor_reply,
            front::session_input,
            front::minibuffer_edit,
            commands::list_directory,
            commands::create_path,
            commands::rename_path,
            commands::delete_path,
            commands::home_dir,
            commands::read_clipboard,
            commands::ui_language,
            commands::project_root,
            commands::git_status,
            commands::highlight_code,
            commands::read_image,
            terminal::start_terminal,
            terminal::write_terminal,
            terminal::resize_terminal,
            terminal::stop_terminal,
            terminal::start_terminal_log,
            terminal::stop_terminal_log,
            updater::download_update
        ])
        .on_page_load(|webview, _| ime::show_preedit(webview))
        .setup(|app| {
            if let Some(window) = window_state::main_window(app) {
                window_state::restore(&window);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let Some(main) = window_state::main_window(window) else {
                return;
            };
            let normal = window.state::<window_state::NormalState>();
            match event {
                tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_)
                    if window.label() == main.label() =>
                {
                    normal.note(&main, &window_state::env_var, std::time::Instant::now());
                }
                tauri::WindowEvent::CloseRequested { .. } => window_state::save(&main, &normal),
                _ => {}
            }
        })
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            // 終了のときに, ファイルの錠を消す.
            if let tauri::RunEvent::Exit = event {
                rseditor_core::filelock::release_all();
                rseditor_core::files::delete_session_lists();
                // 後始末の後に入れ替える. Windows では, ここでプロセスが終わる.
                app.state::<updater::PendingUpdate>().install();
            }
            // macOS の Cmd+Q のように, ウィンドウを閉じる操作を経ずに終了する場合も保存する.
            if let tauri::RunEvent::ExitRequested { .. } = event {
                if let Some(window) = window_state::main_window(app) {
                    window_state::save(&window, &app.state::<window_state::NormalState>());
                }
            }
        });
}
