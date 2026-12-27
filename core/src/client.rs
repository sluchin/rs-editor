//! 動いているエディタに頼む側 (Emacs の `emacsclient`). `rseditor --client` で動かします.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::server::{default_socket_path, parse_position, quote};

/// サーバーの既定の名前 (Emacs と同じ).
pub const DEFAULT_SERVER: &str = "server";

/// 使い方.
const USAGE: &str = "Usage: rseditor --client [OPTIONS] FILE...
Tell the running rseditor to visit the specified files.
Every FILE can be either just a FILENAME or [+LINE[:COLUMN]] FILENAME.

-V, --version           Print the version and exit
-H, --help              Print this message
-c, --create-frame      Open a new window
-r, --reuse-frame       Use the current window
-e, --eval              Evaluate the FILE arguments as Lisp expressions
-n, --no-wait           Do not wait until the files are edited (C-x #)
-w, --timeout=SECONDS   Seconds to wait before timing out
-q, --quiet             Do not display messages on success
-u, --suppress-output   Do not display the values of -e
-s, --socket-name=NAME  Name or path of the socket of the server
-a, --alternate-editor=EDITOR
                        Editor to run if the server is not running;
                        if it is empty, start rseditor --daemon and try again
";

/// 引数を読んだ結果.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientOptions {
    /// 版を出して終える.
    pub version: bool,
    /// 使い方を出して終える.
    pub help: bool,
    /// 新しいフレームを作る.
    pub create_frame: bool,
    /// 引数を式として評価する.
    pub eval: bool,
    /// 済むのを待たない.
    pub no_wait: bool,
    /// 知らせを出さない.
    pub quiet: bool,
    /// 評価の値を出さない.
    pub suppress_output: bool,
    /// 待つ時間.
    pub timeout: Option<Duration>,
    /// サーバーの名前かパス.
    pub socket: Option<String>,
    /// サーバーが無いときに動かすエディタ.
    pub alternate: Option<String>,
    /// ファイルか式.
    pub args: Vec<String>,
}

/// クライアントの引数を読みます (`--client` は除く).
///
/// # Errors
///
/// 知らない引数のとき, 値が無いとき, 待つ時間が数でないとき.
pub fn parse_args(args: &[String]) -> Result<ClientOptions, String> {
    let mut options = ClientOptions::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        // `--名前=値` は, 名前と値に分ける
        let (name, attached) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = || {
            attached
                .clone()
                .or_else(|| rest.next().cloned())
                .ok_or_else(|| format!("option '{name}' requires an argument"))
        };
        match name {
            "-V" | "--version" => options.version = true,
            "-H" | "--help" => options.help = true,
            "-c" | "--create-frame" => options.create_frame = true,
            "-r" | "--reuse-frame" => options.create_frame = false,
            "-e" | "--eval" => options.eval = true,
            "-n" | "--no-wait" => options.no_wait = true,
            "-q" | "--quiet" => options.quiet = true,
            "-u" | "--suppress-output" => options.suppress_output = true,
            "-s" | "--socket-name" => options.socket = Some(value()?),
            "-a" | "--alternate-editor" => options.alternate = Some(value()?),
            "-w" | "--timeout" => {
                let text = value()?;
                let seconds = text.parse().ok().filter(|n| *n > 0);
                let seconds = seconds.ok_or_else(|| format!("Invalid timeout: \"{text}\""))?;
                options.timeout = Some(Duration::from_secs(seconds));
            }
            "--" => options.args.extend(rest.by_ref().cloned()),
            _ if arg.starts_with('-') && arg.len() > 1 => {
                return Err(format!("unrecognized option '{arg}'"));
            }
            _ => options.args.push(arg.clone()),
        }
    }
    Ok(options)
}

/// サーバーに送る 1 行を作ります.
///
/// # Arguments
///
/// * `options` - 引数.
/// * `dir` - 今のディレクトリ.
pub fn request_line(options: &ClientOptions, dir: &Path) -> String {
    let mut line = format!(
        "-dir {}/ ",
        quote(dir.to_string_lossy().trim_end_matches('/'))
    );
    if options.no_wait {
        line.push_str("-nowait ");
    }
    line.push_str(if options.create_frame {
        "-window-system "
    } else {
        "-current-frame "
    });
    for arg in &options.args {
        let word = if options.eval {
            "-eval"
        } else if parse_position(arg).is_some() {
            "-position"
        } else {
            "-file"
        };
        line.push_str(&format!("{word} {} ", quote(arg)));
    }
    line.push('\n');
    line
}

/// クライアントの外とのやり取り.
pub struct ClientIo<'a> {
    /// 標準出力.
    pub out: &'a mut dyn std::io::Write,
    /// 標準エラー出力.
    pub err: &'a mut dyn std::io::Write,
    /// 環境変数を読む関数.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// 今のディレクトリ.
    pub dir: PathBuf,
    /// `rseditor --daemon=名前` を動かして, 始まるまで待つ関数.
    pub start_daemon: &'a dyn Fn(&str) -> Result<(), String>,
}

/// クライアントを動かします.
///
/// # Arguments
///
/// * `args` - 引数 (`--client` は除く).
/// * `version` - 版.
/// * `io` - 外とのやり取り.
///
/// # Returns
///
/// 終了コード.
pub fn run(args: &[String], version: &str, io: &mut ClientIo) -> i32 {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(error) => {
            let _ = writeln!(io.err, "rseditor: {error}\nTry 'rseditor --client --help'");
            return 1;
        }
    };
    if options.version {
        let _ = writeln!(io.out, "rseditor {version}");
        return 0;
    }
    if options.help {
        let _ = write!(io.out, "{USAGE}");
        return 0;
    }
    if options.args.is_empty() && !options.create_frame {
        let _ = writeln!(
            io.err,
            "rseditor: file name or argument required\nTry 'rseditor --client --help'"
        );
        return 1;
    }
    let name = (options.socket.clone())
        .or_else(|| (io.env)("RSEDITOR_SOCKET_NAME"))
        .unwrap_or_else(|| DEFAULT_SERVER.to_string());
    let alternate = (options.alternate.clone()).or_else(|| (io.env)("ALTERNATE_EDITOR"));
    let path = default_socket_path(&name);
    match converse(&path, &options, io) {
        Ok(code) => code,
        Err(error) => match alternate.as_deref() {
            Some("") => {
                let retried = (io.start_daemon)(&name).and_then(|()| converse(&path, &options, io));
                retried.unwrap_or_else(|error| {
                    let _ = writeln!(io.err, "rseditor: {error}");
                    1
                })
            }
            Some(editor) => run_alternate(editor, &options.args, io),
            None => {
                let _ = writeln!(
                    io.err,
                    "rseditor: can't find socket; have you started the server?\nrseditor: {error}\nTo start the server in rseditor, type \"M-x server-start\"."
                );
                1
            }
        },
    }
}

/// サーバーの代わりのエディタを動かします. 名前には引数も書ける (`emacs -nw`).
fn run_alternate(editor: &str, args: &[String], io: &mut ClientIo) -> i32 {
    let mut words = editor.split_whitespace();
    let status = std::process::Command::new(words.next().unwrap_or_default())
        .args(words)
        .args(args)
        .status();
    match status {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            let _ = writeln!(io.err, "rseditor: {editor}: {error}");
            1
        }
    }
}

/// サーバーに頼み, 済むまで待ちます.
///
/// # Returns
///
/// 終了コード. サーバーにつなげなければ [`Err`].
#[cfg(unix)]
fn converse(path: &Path, options: &ClientOptions, io: &mut ClientIo) -> Result<i32, String> {
    use crate::server::unquote;
    use std::io::{BufRead, BufReader, Write};
    let failure = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut stream = std::os::unix::net::UnixStream::connect(path).map_err(failure)?;
    stream.set_read_timeout(options.timeout).map_err(failure)?;
    let line = request_line(options, &io.dir);
    stream.write_all(line.as_bytes()).map_err(failure)?;
    if !options.no_wait && !options.quiet && !options.eval && !options.args.is_empty() {
        let _ = writeln!(io.err, "Waiting for rseditor...");
    }
    let mut reader = BufReader::new(stream);
    let mut buffer = Vec::new();
    // 前の `-print` のあとに, 改行を書いたか (`-print-nonl` は, 続きを書く)
    let mut printed = false;
    let mut code = 0;
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => {
                // ほかの失敗は, 頼みを読み終える前にサーバーが終わったとき
                if error.kind() == std::io::ErrorKind::WouldBlock {
                    let _ = writeln!(io.err, "rseditor: Server not responding; timed out");
                    code = 1;
                }
                break;
            }
        }
        let text = String::from_utf8_lossy(&buffer);
        let (word, value) = text
            .trim_end()
            .split_once(' ')
            .unwrap_or((text.trim_end(), ""));
        match word {
            "-print" | "-print-nonl" if !options.suppress_output => {
                let start = if printed && word == "-print" {
                    "\n"
                } else {
                    ""
                };
                let _ = write!(io.out, "{start}{}", unquote(value));
                printed = true;
            }
            "-error" => {
                let _ = writeln!(io.err, "*ERROR*: {}", unquote(value));
                code = 1;
            }
            _ => {}
        }
    }
    if printed {
        let _ = writeln!(io.out);
    }
    Ok(code)
}

/// Unix のソケットが無い OS では, つなげません.
#[cfg(not(unix))]
fn converse(_path: &Path, _options: &ClientOptions, _io: &mut ClientIo) -> Result<i32, String> {
    Err("The server is not supported on this system".to_string())
}

/// サーバーが頼みを受けられるか.
#[cfg(unix)]
pub fn server_running(name: &str) -> bool {
    std::os::unix::net::UnixStream::connect(default_socket_path(name)).is_ok()
}

/// Unix のソケットが無い OS では, サーバーは動かない.
#[cfg(not(unix))]
pub fn server_running(_name: &str) -> bool {
    false
}

/// 画面の無いエディタ (`--fg-daemon`) を, 端末から切り離して動かし, 頼みを受けられるまで待ちます.
///
/// # Arguments
///
/// * `exe` - エディタのプログラム.
/// * `args` - ほかの引数.
/// * `name` - サーバーの名前.
///
/// # Errors
///
/// 同じ名前のサーバーが動いているとき, エディタを動かせないとき, 始まる前にエディタが終わったとき.
pub fn spawn_daemon(exe: &Path, args: &[String], name: &str) -> Result<(), String> {
    if server_running(name) {
        return Err(format!("the daemon named {name} is already running"));
    }
    let mut command = std::process::Command::new(exe);
    command
        .arg(format!("--fg-daemon={name}"))
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // 端末の `C-c` で終わらないようにする
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let failure = |e: std::io::Error| format!("{}: {e}", exe.display());
    let mut child = command.spawn().map_err(failure)?;
    while !server_running(name) {
        if let Some(status) = child.try_wait().map_err(failure)? {
            return Err(format!("the daemon exited ({status})"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// 自分と同じプログラムを, 端末から切り離したエディタとして動かします ([`spawn_daemon`]).
///
/// # Errors
///
/// [`spawn_daemon`] と同じとき, 自分のプログラムのパスが分からないとき.
#[cfg(not(tarpaulin_include))]
pub fn spawn_own_daemon(args: &[String], name: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    spawn_daemon(&exe, args, name)
}

/// 自分の標準出力と環境変数で, クライアントを動かします ([`run`]).
#[cfg(not(tarpaulin_include))]
pub fn run_process(args: &[String], version: &str) -> i32 {
    let mut io = ClientIo {
        out: &mut std::io::stdout(),
        err: &mut std::io::stderr(),
        env: &|name| std::env::var(name).ok(),
        dir: std::env::current_dir().unwrap_or_default(),
        start_daemon: &|name| spawn_own_daemon(&[], name),
    };
    run(args, version, &mut io)
}
