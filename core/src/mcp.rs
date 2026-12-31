//! 動いているエディタを, MCP (Model Context Protocol) のサーバーにします.
//!
//! エディタ側 ([`McpServer`]) は, 自分だけが開ける Unix のソケットで頼みを受けます. 頼みは 1 行の JSON
//! (`{"token":..,"tool":..,"arguments":..}`) で, トークン (起動のたびに作り, 権限 0600 のファイルに置く) が合うものだけを
//! 受けます. MCP のクライアント (`claude` など) は, `rseditor --mcp` ([`serve_stdio`]) を起動し, 標準入出力の
//! JSON-RPC で話します. 公開する道具は [`tools`] の 3 つだけで, 式は評価しません.

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::editor::Editor;
use crate::server::Wake;
use crate::sync::LockExt;

/// 1 つの頼みの長さの上限 (バイト).
#[cfg(unix)]
const MAX_REQUEST: u64 = 1024 * 1024;

/// クライアントが名乗らないときの, MCP の版.
const PROTOCOL_VERSION: &str = "2025-06-18";

/// クライアントへの送り口.
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
/// クライアントへの送り口 (Unix のソケットの無い OS では使わない).
#[cfg(not(unix))]
type Stream = std::net::TcpStream;

/// エディタが答える, 道具の呼び出し.
#[derive(Debug)]
pub struct Call {
    /// 道具の名前.
    pub tool: String,
    /// 引数.
    pub arguments: Value,
    /// 返事の送り口.
    stream: Stream,
}

impl Call {
    /// 返事を送って, つながりを閉じます.
    ///
    /// # Arguments
    ///
    /// * `result` - 結果の文, または失敗の内容.
    pub fn reply(mut self, result: Result<String, String>) {
        send(&mut self.stream, result);
    }
}

/// 返事の 1 行を書きます. 相手がいなければ, 何もしません.
fn send(stream: &mut Stream, result: Result<String, String>) {
    let line = match result {
        Ok(text) => json!({ "text": text }),
        Err(error) => json!({ "error": error }),
    };
    let _ = writeln!(stream, "{line}");
}

/// 動いている MCP のサーバー. 捨てると, ソケットとトークンのファイルを消して終わります.
#[derive(Debug)]
pub struct McpServer {
    /// ソケットのパス.
    path: PathBuf,
    /// まだ取り出していない呼び出し (古いものから).
    calls: Arc<Mutex<VecDeque<Call>>>,
}

/// トークンを置くファイル (`<ソケット>.token`).
pub fn token_path(socket: &Path) -> PathBuf {
    let mut path = socket.as_os_str().to_owned();
    path.push(".token");
    PathBuf::from(path)
}

impl McpServer {
    /// ソケットのパス.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 次の呼び出しを取り出します (無ければ `None`).
    pub fn next_call(&self) -> Option<Call> {
        self.calls.lock_recover().pop_front()
    }
}

#[cfg(unix)]
impl McpServer {
    /// サーバーを始めます. 前に落ちたエディタが残したソケットは, 消して作り直します.
    ///
    /// # Arguments
    ///
    /// * `path` - ソケットのパス.
    /// * `wake` - 頼みが届いたことを知らせる関数.
    ///
    /// # Errors
    ///
    /// ほかのエディタが同じソケットで動いているとき, ソケットやトークンを作れないとき.
    pub fn start(path: &Path, wake: Option<Wake>) -> Result<McpServer, String> {
        use std::io::Read;
        use std::os::unix::fs::{DirBuilderExt, FileTypeExt, OpenOptionsExt, PermissionsExt};
        use std::os::unix::net::{UnixListener, UnixStream};
        let failure = |e: std::io::Error| format!("{}: {e}", path.display());
        if UnixStream::connect(path).is_ok() {
            return Err(format!(
                "There is an existing server, named {}",
                path.display()
            ));
        }
        if let Some(dir) = path.parent().filter(|dir| !dir.exists()) {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(failure)?;
        }
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket()) {
            // 消せなければ, 下の `bind` が失敗する
            let _ = std::fs::remove_file(path);
        }
        let mut random = [0u8; 32];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(&mut random))
            .map_err(failure)?;
        let token: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let listener = UnixListener::bind(path).map_err(failure)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(failure)?;
        // 前のファイルの権限を引き継がないように, 作り直す
        let secret = token_path(path);
        let _ = std::fs::remove_file(&secret);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&secret)
            .and_then(|mut file| file.write_all(token.as_bytes()))
            .map_err(failure)?;
        let calls = Arc::new(Mutex::new(VecDeque::new()));
        let server = McpServer {
            path: path.to_path_buf(),
            calls: calls.clone(),
        };
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // サーバーを捨てたら, `Drop` がつないで起こすので, 終わる
                if Arc::strong_count(&calls) == 1 {
                    return;
                }
                let (calls, wake, token) = (Arc::downgrade(&calls), wake.clone(), token.clone());
                std::thread::spawn(move || receive(stream, &token, &calls, wake.as_ref()));
            }
        });
        Ok(server)
    }
}

#[cfg(not(unix))]
impl McpServer {
    /// Unix のソケットが無い OS では, 始められません.
    pub fn start(_path: &Path, _wake: Option<Wake>) -> Result<McpServer, String> {
        Err("The server is not supported on this system".to_string())
    }
}

#[cfg(unix)]
impl Drop for McpServer {
    fn drop(&mut self) {
        self.calls = Arc::default();
        // 受けるスレッドを起こして, 終わらせる
        let _ = std::os::unix::net::UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(token_path(&self.path));
    }
}

/// クライアントの頼み 1 行を読んで, トークンが合えば, 呼び出しに加えます.
#[cfg(unix)]
fn receive(
    mut stream: Stream,
    token: &str,
    calls: &std::sync::Weak<Mutex<VecDeque<Call>>>,
    wake: Option<&Wake>,
) {
    use std::io::{BufReader, Read};
    let mut line = String::new();
    let read = stream
        .try_clone()
        .and_then(|reader| BufReader::new(reader.take(MAX_REQUEST)).read_line(&mut line));
    // 何も送らずに閉じた (起こすためのつなぎなど) なら, 何もしない
    if !read.is_ok_and(|count| count > 0) {
        return;
    }
    let request: Value = serde_json::from_str(&line).unwrap_or_default();
    if request["token"].as_str() != Some(token) {
        send(&mut stream, Err("Invalid token".to_string()));
        return;
    }
    let Some(calls) = calls.upgrade() else {
        return;
    };
    calls.lock_recover().push_back(Call {
        tool: request["tool"].as_str().unwrap_or_default().to_string(),
        arguments: request["arguments"].clone(),
        stream,
    });
    if let Some(Wake(wake)) = wake {
        wake();
    }
}

/// エディタに道具の呼び出しを頼んで, 返事を待ちます.
///
/// # Errors
///
/// エディタのサーバーが動いていないとき, 道具が失敗したとき.
#[cfg(unix)]
pub fn call(socket: &Path, tool: &str, arguments: &Value) -> Result<String, String> {
    let stopped = |e: std::io::Error| {
        format!(
            "The editor is not serving MCP (run M-x mcp-server-start): {}: {e}",
            socket.display()
        )
    };
    let token = std::fs::read_to_string(token_path(socket)).map_err(stopped)?;
    let mut stream = Stream::connect(socket).map_err(stopped)?;
    let request = json!({ "token": token, "tool": tool, "arguments": arguments });
    writeln!(stream, "{request}").map_err(stopped)?;
    let mut line = String::new();
    std::io::BufReader::new(stream)
        .read_line(&mut line)
        .map_err(stopped)?;
    let reply: Value = serde_json::from_str(&line).unwrap_or_default();
    match (reply["text"].as_str(), reply["error"].as_str()) {
        (Some(text), _) => Ok(text.to_string()),
        (None, Some(error)) => Err(error.to_string()),
        (None, None) => Err("The editor closed the connection".to_string()),
    }
}

/// Unix のソケットが無い OS では, 呼び出せません.
#[cfg(not(unix))]
pub fn call(_socket: &Path, _tool: &str, _arguments: &Value) -> Result<String, String> {
    Err("The server is not supported on this system".to_string())
}

/// 公開する道具 (`tools/list` の答え).
pub fn tools() -> Value {
    let none = json!({ "type": "object", "properties": {} });
    json!([
        {
            "name": "open_file",
            "description": "Open a file in the running rs-editor and show it to the user.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Absolute path of the file." },
                    "line": { "type": "integer", "description": "Line to move to, from 1." }
                },
                "required": ["path"]
            }
        },
        {
            "name": "get_buffers",
            "description": "List the buffers of rs-editor with their files and whether they are modified.",
            "inputSchema": none
        },
        {
            "name": "get_selection",
            "description": "Get the text the user has selected in rs-editor, with its file and lines.",
            "inputSchema": none
        }
    ])
}

/// JSON-RPC の 1 つの頼みに答えます (知らせには, 答えない).
fn answer(request: &Value, socket: &Path) -> Option<Value> {
    let id = request.get("id")?.clone();
    let params = &request["params"];
    let result = match request["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL_VERSION),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "rseditor", "version": env!("CARGO_PKG_VERSION") }
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let (text, failed) = match call(socket, name, &params["arguments"]) {
                Ok(text) => (text, false),
                Err(error) => (error, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        method => {
            let error = json!({ "code": -32601, "message": format!("Unknown method: {method}") });
            return Some(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// MCP のクライアントと, 1 行に 1 つの JSON-RPC で話します. 入力が終わると戻ります.
///
/// # Arguments
///
/// * `input` - クライアントからの入力.
/// * `output` - クライアントへの出力.
/// * `socket` - エディタのサーバーのソケット.
///
/// # Errors
///
/// 読み書きできないとき.
pub fn serve_stdio(
    input: impl BufRead,
    mut output: impl Write,
    socket: &Path,
) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(request) => answer(&request, socket),
            Err(_) => Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": "Parse error" }
            })),
        };
        if let Some(reply) = reply {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// サーバーの名前から, ソケットのパスを決めます (`server-start` のソケットと同じ場所).
pub fn socket_path(name: &str) -> PathBuf {
    crate::server::default_socket_path(name)
}

/// `rseditor --mcp [名前]` を動かします.
///
/// # Arguments
///
/// * `args` - `--mcp` の後の引数.
///
/// # Returns
///
/// 終了コード.
#[cfg(not(tarpaulin_include))]
pub fn run_process(args: &[String]) -> i32 {
    run_with(args, std::io::stdin().lock(), std::io::stdout().lock())
}

/// [`run_process`] の, 入出力を渡す形.
///
/// # Arguments
///
/// * `args` - `--mcp` の後の引数 (始めがサーバーの名前).
/// * `input` - クライアントからの入力.
/// * `output` - クライアントへの出力.
///
/// # Returns
///
/// 終了コード.
pub fn run_with(args: &[String], input: impl BufRead, output: impl Write) -> i32 {
    let socket = socket_path(args.first().map_or("mcp", String::as_str));
    match serve_stdio(input, output, &socket) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("rseditor: {error}");
            1
        }
    }
}

/// エディタの持つ, MCP のサーバーの状態.
#[derive(Debug, Clone, Default)]
pub struct McpState {
    /// 動いているサーバー.
    pub running: Option<Arc<McpServer>>,
    /// Lisp がファイルを開くのを待っている, `open_file` の呼び出し.
    pub opening: Arc<Mutex<Option<Call>>>,
}

/// バッファの一覧 (`get_buffers` の答え).
fn buffers(ed: &Editor) -> Value {
    let current = ed.current_buffer_name();
    ed.buffer_list()
        .iter()
        .filter(|name| !name.starts_with(' '))
        .filter_map(|name| ed.get_buffer(name))
        .map(|buffer| {
            json!({
                "name": buffer.name(),
                "file": buffer.file(),
                "modified": buffer.modified(),
                "current": buffer.name() == current,
            })
        })
        .collect()
}

/// 今のバッファの選んでいる範囲 (`get_selection` の答え). 選んでいなければ, 文は空で, 行はカーソルの行.
fn selection(ed: &Editor) -> Value {
    let buffer = ed.current_buffer();
    let point = buffer.point();
    let other = buffer
        .mark()
        .filter(|_| buffer.region_active())
        .unwrap_or(point);
    let (from, to) = (point.min(other), point.max(other));
    // 行の始めで終わる範囲は, その行を含めない
    let last = if to > from { to - 1 } else { to };
    json!({
        "buffer": buffer.name(),
        "file": buffer.file(),
        "text": buffer.text.slice(from..to).to_string(),
        "start_line": buffer.text.char_to_line(from) + 1,
        "end_line": buffer.text.char_to_line(last) + 1,
    })
}

/// 届いた呼び出しに答えます. ファイルを開く呼び出しは, Lisp が開くので, ここで返します.
///
/// # Returns
///
/// 開くファイルと行. 開くものが無ければ [`None`].
pub fn next_file(ed: &Editor) -> Option<(String, Option<u64>)> {
    let server = ed.mcp.running.as_ref()?;
    while let Some(call) = server.next_call() {
        match call.tool.as_str() {
            "get_buffers" => {
                let text = buffers(ed).to_string();
                call.reply(Ok(text));
            }
            "get_selection" => {
                let text = selection(ed).to_string();
                call.reply(Ok(text));
            }
            "open_file" => {
                let path = call.arguments["path"].as_str().unwrap_or_default();
                // 相対パスは, どのディレクトリからか分からないので, 断る
                if !Path::new(path).is_absolute() {
                    call.reply(Err("path must be an absolute file name".to_string()));
                    continue;
                }
                let file = (path.to_string(), call.arguments["line"].as_u64());
                *ed.mcp.opening.lock_recover() = Some(call);
                return Some(file);
            }
            tool => {
                let error = format!("Unknown tool: {tool}");
                call.reply(Err(error));
            }
        }
    }
    None
}

/// ファイルを開いた結果を, 待っている呼び出しに返します.
///
/// # Arguments
///
/// * `ed` - エディタ.
/// * `result` - 結果の文, または失敗の内容.
pub fn opened(ed: &Editor, result: Result<String, String>) {
    if let Some(call) = ed.mcp.opening.lock_recover().take() {
        call.reply(result);
    }
}
