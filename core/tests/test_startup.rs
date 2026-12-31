//! 起動の引数 (`startup`) のテスト.

use std::sync::{Arc, Mutex};

use rseditor_core::command_loop::{CommandLoop, LoopUi};
use rseditor_core::editor::Editor;
use rseditor_core::keymap::Keymap;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;
use rseditor_core::startup::{
    apply_options, choose_init_file, home_of, information, load_site_start, parse, start_directory,
    wants_terminal, Options, SITE_LISP_DIR,
};

/// 偽の画面 (何も頼まない).
struct Ui;

impl Host for Ui {
    fn call(&self, _op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        Ok(Value::Nil)
    }
}

impl LoopUi for Ui {
    fn say(&self, _text: &str) {}

    fn stop_macro(&self) {}

    fn set_display(&self, _truncate_lines: bool, _selective_display: Option<usize>) {}
}

fn setup() -> CommandLoop<Ui> {
    CommandLoop::new(
        EditorHost::new(Editor::new(), Ui),
        rseditor_core::scheme::loadup::evaluator(),
        Arc::new(Mutex::new(Keymap::default())),
    )
    .unwrap()
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn test_parse_without_arguments_is_default() {
    assert_eq!(parse(&[]).unwrap(), Options::default());
}

#[test]
fn test_parse_flags_and_files() {
    let options = parse(&args(&["a.txt", "-q", "--debug-init", "b.txt"])).unwrap();
    assert!(options.no_init_file);
    assert!(options.debug_init);
    assert!(!options.no_splash);
    assert_eq!(options.files, ["a.txt", "b.txt"]);
}

#[test]
fn test_parse_long_and_single_dash_forms() {
    for flag in ["--no-init-file", "-no-init-file", "-q"] {
        assert!(parse(&args(&[flag])).unwrap().no_init_file, "{flag}");
    }
    for flag in ["--no-splash", "-no-splash"] {
        assert!(parse(&args(&[flag])).unwrap().no_splash, "{flag}");
    }
    assert!(parse(&args(&["-debug-init"])).unwrap().debug_init);
}

#[test]
fn test_parse_quick_means_no_init_file_and_no_splash() {
    for flag in ["-Q", "--quick", "-quick"] {
        let options = parse(&args(&[flag])).unwrap();
        assert!(options.no_init_file, "{flag}");
        assert!(options.no_splash, "{flag}");
        assert!(!options.debug_init, "{flag}");
    }
}

#[test]
fn test_parse_values_in_both_forms() {
    let options = parse(&args(&["--chdir", "/tmp/a", "--init-directory=/tmp/b"])).unwrap();
    assert_eq!(options.chdir.as_deref(), Some("/tmp/a"));
    assert_eq!(options.init_directory.as_deref(), Some("/tmp/b"));
    let options = parse(&args(&["--chdir=/tmp/c", "-init-directory", "/tmp/d", "f"])).unwrap();
    assert_eq!(options.chdir.as_deref(), Some("/tmp/c"));
    assert_eq!(options.init_directory.as_deref(), Some("/tmp/d"));
    assert_eq!(options.files, ["f"]);
}

#[test]
fn test_parse_missing_value_fails() {
    assert_eq!(
        parse(&args(&["--chdir"])).unwrap_err(),
        "Option `--chdir' requires an argument"
    );
    assert!(parse(&args(&["--init-directory"])).is_err());
}

#[test]
fn test_parse_unknown_arguments_are_files() {
    assert_eq!(
        parse(&args(&["--unknown", "x"])).unwrap().files,
        ["--unknown", "x"]
    );
}

#[test]
fn test_no_desktop() {
    assert!(parse(&args(&["--no-desktop"])).unwrap().no_desktop);
}

#[test]
fn test_parse_site_and_user_options() {
    let options = parse(&args(&["--no-site-file", "-nsl", "-u", "bob"])).unwrap();
    assert!(options.no_site_file);
    assert!(options.no_site_lisp);
    assert_eq!(options.user.as_deref(), Some("bob"));
    let options = parse(&args(&["--no-site-lisp", "--user=amy"])).unwrap();
    assert!(!options.no_site_file);
    assert!(options.no_site_lisp);
    assert_eq!(options.user.as_deref(), Some("amy"));
    assert_eq!(
        parse(&args(&["-no-site-file", "-user", "x"]))
            .unwrap()
            .user
            .as_deref(),
        Some("x")
    );
    assert!(parse(&args(&["--no-site-lisp"])).unwrap().user.is_none());
    for flag in ["-Q", "--quick"] {
        let options = parse(&args(&[flag])).unwrap();
        assert!(options.no_site_file && options.no_site_lisp, "{flag}");
    }
    assert!(parse(&args(&["--user"])).is_err());
}

#[test]
fn test_home_of_reads_the_passwd_format() {
    let passwd =
        "root:x:0:0:root:/root:/bin/bash\nbob:x:1000:1000:Bob:/home/bob:/bin/zsh\nshort:x:1\n";
    assert_eq!(home_of(passwd, "bob").unwrap().to_str(), Some("/home/bob"));
    assert!(home_of(passwd, "short").is_none());
    assert!(home_of(passwd, "nobody").is_none());
}

#[test]
fn test_choose_init_file_with_a_user() {
    let default = Some(std::path::PathBuf::from("/default"));
    let options = |user: &str| Options {
        user: Some(user.to_string()),
        ..Options::default()
    };
    // 空の名前は, 今の利用者 (既定)
    assert_eq!(choose_init_file(&options(""), default.clone()), default);
    // 無い利用者と, 初期設定ファイルの無い利用者は, 読まない
    assert_eq!(
        choose_init_file(&options("no-such-user-zz"), default.clone()),
        None
    );
    assert_eq!(choose_init_file(&options("root"), default.clone()), None);
    // -q は, 利用者より強い
    let quiet = Options {
        no_init_file: true,
        ..options("root")
    };
    assert_eq!(choose_init_file(&quiet, default), None);
}

#[test]
fn test_apply_options_adds_site_lisp_to_load_path() {
    let commands = setup();
    apply_options(&commands, &Options::default());
    let path = commands.eval("load-path").unwrap();
    assert!(path.ends_with(&format!("\"{SITE_LISP_DIR}\")")), "{path}");
    let commands = setup();
    apply_options(
        &commands,
        &Options {
            no_site_lisp: true,
            ..Options::default()
        },
    );
    assert!(!commands.eval("load-path").unwrap().contains(SITE_LISP_DIR));
}

#[test]
fn test_load_site_start() {
    let dir = tempfile::tempdir().unwrap();
    let commands = setup();
    // ファイルが無ければ, 何もしない
    assert_eq!(
        load_site_start(&commands, &Options::default(), dir.path()),
        None
    );
    std::fs::write(dir.path().join("site-start.scm"), "(define site-loaded 7)").unwrap();
    // 切る引数
    for options in [
        Options {
            no_site_file: true,
            ..Options::default()
        },
        Options {
            no_site_lisp: true,
            ..Options::default()
        },
    ] {
        assert_eq!(load_site_start(&commands, &options, dir.path()), None);
    }
    assert!(commands.eval("site-loaded").is_err());
    assert_eq!(
        load_site_start(&commands, &Options::default(), dir.path()),
        None
    );
    assert_eq!(commands.eval("site-loaded").unwrap(), "7");
    // 失敗は, 知らせる
    std::fs::write(dir.path().join("site-start.scm"), "(car 1)").unwrap();
    let error = load_site_start(&commands, &Options::default(), dir.path()).unwrap();
    assert!(error.contains("site-start.scm"), "{error}");
}

#[test]
fn test_apply_options_keeps_the_message_language_english_whatever_the_help_language() {
    let commands = setup();
    commands.eval("(set! help-language \"ja\")").unwrap();

    apply_options(&commands, &Options::default());

    // ミニバッファに出す文 (問い, メッセージ, 失敗) は, Emacs と同じく英語のまま
    assert_eq!(commands.eval("message-language").unwrap(), "\"en\"");
}

#[test]
fn test_messages_and_errors_are_translated_in_the_message_language() {
    let commands = setup();
    let english = "No keyboard macro defined";
    assert_eq!(
        commands.eval(&format!("(message \"{english}\")")).unwrap(),
        format!("\"{english}\"")
    );

    commands.eval("(set! message-language \"ja\")").unwrap();
    assert_eq!(
        commands.eval(&format!("(message \"{english}\")")).unwrap(),
        "\"キーボードマクロが定義されていません\""
    );
    // 書式の % は、訳した書式に当てる
    assert_eq!(
        commands.eval("(message \"Saved: %s\" \"a.txt\")").unwrap(),
        "\"保存しました: a.txt\""
    );
    // 訳の無い書式は、そのまま
    assert_eq!(
        commands.eval("(message \"no such message %d\" 3)").unwrap(),
        "\"no such message 3\""
    );
    for call in ["error", "user-error"] {
        let error = commands
            .eval(&format!("({call} \"Nothing to undo\")"))
            .unwrap_err();
        assert!(
            error.to_string().contains("元に戻すものがありません"),
            "{call}: {error}"
        );
    }
    // 言語が文字列でないとき(消したとき)は、訳さない
    commands.eval("(set! message-language #f)").unwrap();
    assert_eq!(
        commands.eval(&format!("(message \"{english}\")")).unwrap(),
        format!("\"{english}\"")
    );
}

#[test]
fn test_locale_language_follows_the_order_of_posix() {
    use rseditor_core::startup::locale_language;
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        }
    };
    // LC_ALL が先. 空の値は飛ばす
    assert_eq!(
        locale_language(env(&[("LC_ALL", "en_US.UTF-8"), ("LANG", "ja_JP.UTF-8")])),
        Some("en".to_string())
    );
    assert_eq!(
        locale_language(env(&[
            ("LC_ALL", ""),
            ("LC_MESSAGES", "ja_JP.UTF-8"),
            ("LANG", "en_US")
        ])),
        Some("ja".to_string())
    );
    assert_eq!(
        locale_language(env(&[("LANG", "ja_JP.UTF-8")])),
        Some("ja".to_string())
    );
    assert_eq!(
        locale_language(env(&[("LANG", "de@euro")])),
        Some("de".to_string())
    );
    // C か POSIX は, 英語. 変数が無ければ, 決められない
    assert_eq!(locale_language(env(&[])), None);
    assert_eq!(locale_language(env(&[("LANG", ""), ("LC_ALL", "")])), None);
    assert_eq!(
        locale_language(env(&[("LANG", "C")])),
        Some("en".to_string())
    );
    assert_eq!(
        locale_language(env(&[("LC_ALL", "POSIX")])),
        Some("en".to_string())
    );
}

#[test]
fn test_language_with_os_falls_back_to_the_os_language() {
    use rseditor_core::startup::language_with_os;
    let os = || Some("ja-JP".to_string());
    let none = |_: &str| None;
    let lang = |value: &'static str| move |name: &str| (name == "LANG").then(|| value.to_string());
    assert_eq!(language_with_os(none, os()), Some("ja".to_string()));
    assert_eq!(language_with_os(lang(""), os()), Some("ja".to_string()));
    assert_eq!(
        language_with_os(lang("en_US.UTF-8"), os()),
        Some("en".to_string())
    );
    assert_eq!(language_with_os(none, None), None);
}

#[test]
fn test_parse_display_and_fingerprint() {
    for list in [&["--display", ":1"][..], &["-d", ":1"], &["--display=:1"]] {
        let options = parse(&args(list)).unwrap();
        assert_eq!(options.display.as_deref(), Some(":1"), "{list:?}");
        assert!(options.files.is_empty());
    }
    assert!(parse(&args(&["-d"])).is_err());
    assert!(parse(&args(&["--fingerprint"])).unwrap().fingerprint);
}

#[test]
fn test_parse_accepts_the_arguments_about_how_emacs_is_built() {
    let ignored = [
        "--no-x-resources",
        "-nl",
        "--no-loadup",
        "--no-build-details",
        "--module-assertions",
        "--dump-file=x.pdmp",
        "--dump-file",
        "y.pdmp",
    ];
    assert_eq!(parse(&args(&ignored)).unwrap(), Options::default());
    assert!(parse(&args(&["--dump-file"])).is_err());
    // 守りの働きをしない `--seccomp` は, 知らせる
    for list in [&["--seccomp", "f"][..], &["--seccomp=f"]] {
        let options = parse(&args(list)).unwrap();
        assert!(options.seccomp && options.files.is_empty());
        let commands = setup();
        apply_options(&commands, &options);
        let warnings = commands
            .eval("(with-current-buffer \"*Warnings*\" (buffer-string))")
            .unwrap();
        assert!(
            warnings.contains("--seccomp is not supported"),
            "{warnings}"
        );
    }
    assert!(parse(&args(&["--seccomp"])).is_err());
}

#[test]
fn test_start_directory_is_where_the_editor_was_started() {
    let path = |text: &str| Some(std::path::PathBuf::from(text));
    let options = Options::default();
    assert_eq!(start_directory(&options, path("/work")), path("/work"));
    assert_eq!(start_directory(&options, path("/")), None);
    let chdir = |dir: &str| Options {
        chdir: Some(dir.to_string()),
        ..Options::default()
    };
    assert_eq!(
        start_directory(&chdir("sub"), path("/work")),
        path("/work/sub")
    );
    assert_eq!(start_directory(&chdir("/x"), path("/work")), path("/x"));
    let commands = setup();
    apply_options(&commands, &options);
    let here = std::env::current_dir().unwrap().join("a.txt");
    assert_eq!(
        commands.eval("(expand-file-name \"a.txt\")").unwrap(),
        format!("{here:?}")
    );
}

#[test]
fn test_daemon_arguments() {
    let daemon = |arg: &str| {
        let options = parse(&[arg.to_string()]).unwrap();
        (options.daemon, options.foreground, options.files)
    };
    let named = |name: &str, foreground| (Some(name.to_string()), foreground, vec![]);
    assert_eq!(daemon("--daemon"), named("server", false));
    assert_eq!(daemon("-daemon=a"), named("a", false));
    assert_eq!(daemon("--bg-daemon="), named("server", false));
    assert_eq!(daemon("--fg-daemon=a"), named("a", true));
    assert_eq!(daemon("daemon"), (None, false, vec!["daemon".to_string()]));
}

#[test]
fn test_start_daemon_logs_a_failure() {
    // サーバーの Lisp の無い評価器では, 失敗をログに出すだけ
    let commands = setup();
    let options = parse(&["--daemon".to_string()]).unwrap();
    apply_options(&commands, &options);
    rseditor_core::startup::start_daemon(&commands, &Options::default());
    commands
        .eval("(define (server--start-daemon) (error \"no\"))")
        .unwrap();
    rseditor_core::startup::start_daemon(&commands, &options);
    let name = commands.evaluator().global().get("server--daemon");
    assert_eq!(name, Some(Value::String("server".to_string())));
}

#[test]
fn test_parse_no_window() {
    for flag in [
        "-nw",
        "--no-window-system",
        "-no-window-system",
        "--no-windows",
        "-no-windows",
    ] {
        let options = parse(&args(&[flag, "a.txt"])).unwrap();
        assert!(options.no_window, "{flag}");
        assert_eq!(options.terminal, None);
        assert_eq!(options.files, ["a.txt"]);
    }
    assert!(!parse(&args(&["a.txt"])).unwrap().no_window);
}

#[test]
fn test_parse_terminal_means_no_window() {
    for list in [
        &["--terminal", "/dev/pts/1"][..],
        &["-t", "/dev/pts/1"],
        &["--terminal=/dev/pts/1"],
    ] {
        let options = parse(&args(list)).unwrap();
        assert_eq!(options.terminal.as_deref(), Some("/dev/pts/1"), "{list:?}");
        assert!(options.no_window, "{list:?}");
        assert!(options.files.is_empty(), "{list:?}");
    }
    assert!(parse(&args(&["-t"])).is_err());
}

#[test]
fn test_wants_terminal() {
    let wants = |list: &[&str]| wants_terminal(&args(list));
    assert!(wants(&["-nw", "a.txt"]));
    assert!(wants(&["-t", "/dev/pts/1"]));
    assert!(!wants(&["a.txt"]));
    // バッチモードの引数は, 起動の引数としては誤りでもよい
    for flag in ["--batch", "-batch", "--script"] {
        assert!(wants(&[flag, "-l", "a.scm", "-d"]), "{flag}");
    }
    // デーモンは, 端末を使わない
    assert!(!wants(&["-nw", "--daemon"]));
    // 引数の誤りは, 端末を頼まれたときだけ, 端末に知らせる
    assert!(wants(&["-nw", "--chdir"]));
    assert!(wants(&["-t"]));
    assert!(!wants(&["--chdir"]));
}

/// `list` で起動したときに, 出して終わる文.
fn information_of(list: &[&str], window: bool) -> Option<String> {
    information(&parse(&args(list)).unwrap(), "prog", "1.2.3", window)
}

#[test]
fn test_information_version_and_fingerprint() {
    for flag in ["--version", "-version"] {
        let text = information_of(&["a.txt", flag, "--help"], true).unwrap();
        assert!(text.starts_with("prog 1.2.3\nCopyright"), "{flag}");
        assert!(text.ends_with('\n'), "{flag}");
    }
    assert_eq!(
        information_of(&["--fingerprint"], true).as_deref(),
        Some("1.2.3\n")
    );
    assert_eq!(information_of(&["a.txt"], true), None);
}

#[test]
fn test_information_help() {
    for flag in ["--help", "-help"] {
        let window = information_of(&[flag], true).unwrap();
        assert!(window.starts_with("Usage: prog [OPTION-OR-FILENAME]...\n"));
        assert!(window.contains("--daemon") && window.contains("--client"));
        assert!(window.contains("--batch"));
        let terminal = information_of(&[flag], false).unwrap();
        assert!(terminal.contains("--batch"));
        assert!(!terminal.contains("--daemon") && !terminal.contains("--client"));
    }
}

#[test]
fn test_help_lists_only_options_that_are_read() {
    let help = information_of(&["--help"], true).unwrap();
    let mut count = 0;
    // バッチモードの引数は, `rseditor_tui::batch` が読む
    let (start, rest) = help.split_once("\nBatch mode:\n").unwrap();
    let (_, end) = rest.split_once("\nOther options:\n").unwrap();
    for line in start.lines().chain(end.lines()).filter(|line| {
        line.starts_with('-') && !line.starts_with("--client") && !line.starts_with("--mcp")
    }) {
        // 説明の前まで (空白 2 つか, 長い名前では 1 つ) の, `-` で始まる語が, 引数の名前
        let names = line.split("  ").next().unwrap();
        for name in names
            .split([' ', ','])
            .filter(|word| word.starts_with('-'))
            .map(|word| word.split('[').next().unwrap())
        {
            let options = parse(&args(&[name, "value"])).unwrap();
            assert!(!options.files.contains(&name.to_string()), "{name}");
            count += 1;
        }
    }
    assert!(count > 20, "{count}");
}
