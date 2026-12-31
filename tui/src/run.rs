//! ターミナルのエディタを起動して, 終わるまで動かす. `rseditor-tui` と, 画面のアプリの `rseditor -nw` が使う.

use rseditor_core::startup;

use crate::app::App;
use crate::ncurses_screen::NcursesScreen;

/// 端末の中でエディタを動かします.
///
/// # Arguments
///
/// * `program` - 知らせに付けるプログラムの名前.
/// * `args` - 引数 (プログラムの名前は含めない).
///
/// # Returns
///
/// プロセスの終了コード.
pub fn run(program: &str, args: &[String]) -> i32 {
    // 画面のアプリからは, `rseditor` の名前で呼ばれる
    let window = program == "rseditor";
    if args.first().is_some_and(|arg| arg == "--mcp") {
        return rseditor_core::mcp::run_process(&args[1..]);
    }
    let information = startup::parse(args).ok().and_then(|options| {
        startup::information(&options, program, env!("CARGO_PKG_VERSION"), window)
    });
    if let Some(text) = information {
        print!("{text}");
        return 0;
    }
    if startup::is_batch(args) {
        let io = crate::batch::Io {
            out: Box::new(std::io::stdout()),
            err: Box::new(std::io::stderr()),
            input: Box::new(std::io::BufReader::new(std::io::stdin())),
        };
        return crate::batch::run(args, io);
    }
    let options = match startup::parse(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{program}: {error}");
            return 1;
        }
    };
    if options.daemon.is_some() {
        eprintln!("{program}: --daemon is supported only by rseditor");
        return 1;
    }
    if let Some(dir) = &options.chdir {
        if let Err(error) = std::env::set_current_dir(dir) {
            eprintln!("{program}: {dir}: {error}");
            return 1;
        }
    }
    let screen = match NcursesScreen::start(options.terminal.as_deref()) {
        Ok(screen) => screen,
        Err(error) => {
            eprintln!("{program}: {error}");
            return 1;
        }
    };
    let init_file = startup::choose_init_file(&options, startup::init_file_path());
    let outcome = App::new(Box::new(screen), &[]).and_then(|mut app| {
        app.apply_startup(&options);
        app.load_init(init_file.as_deref());
        app.start_auto_save_list();
        app.restore_desktop(&options);
        app.open_files(&options.files)?;
        app.show_startup_screen(&options);
        app.run();
        rseditor_core::files::delete_session_lists();
        Ok(())
    });
    NcursesScreen::stop();
    if let Err(error) = outcome {
        eprintln!("{program}: {error}");
        return 1;
    }
    0
}
