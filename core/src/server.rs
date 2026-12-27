//! 動いているエディタに, ほかのプログラムからファイルを開かせるサーバー (Emacs の `server.el` の, ソケットの部分).
//!
//! やり取りは Emacs と同じ書き方なので, `emacsclient -s <ソケット>` からも使えます. 1 つの頼みは 1 行で,
//! `-file 名前` のような語を空白で区切ります. 語の中の空白などは `&` で書きます ([`quote`]).
//! 頼みを読むのはソケットごとのスレッドで, エディタは [`Server::next_event`] で取り出します.
//! ファイルを開くことと, 済んだことを知らせることは, Lisp (`lisp/server.scm`) が受け持ちます.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::sync::LockExt;

/// 1 つの頼みの長さの上限 (バイト). 環境変数の全てを送る `emacsclient` にも足りる大きさ.
const MAX_REQUEST: u64 = 16 * 1024 * 1024;

/// クライアントに送る 1 行の文の長さの上限 (バイト. Emacs の `server-msg-size` より小さくする).
const MAX_LINE: usize = 1000;

/// 開くファイル.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileRequest {
    /// 名前 (相対なら, 頼みの `dir` から).
    pub name: String,
    /// カーソルを置く行 (1 から).
    pub line: Option<usize>,
    /// カーソルを置く桁 (1 から).
    pub column: Option<usize>,
}

/// クライアントの頼み.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// クライアントのディレクトリ.
    pub dir: Option<String>,
    /// 開くファイル.
    pub files: Vec<FileRequest>,
    /// 評価する式.
    pub evals: Vec<String>,
    /// 新しいフレームを作るか.
    pub create_frame: bool,
    /// 済むのを待たないか.
    pub nowait: bool,
    /// クライアントの端末にフレームを出すよう頼んだか (できないので, 断る).
    pub tty: bool,
}

/// サーバーに起きたこと.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// クライアント (番号) の頼み.
    Request(u64, Request),
    /// クライアントが, 済む前にいなくなった.
    Gone(u64),
}

/// 語を, やり取りの書き方にします (`server-quote-arg`).
pub fn quote(text: &str) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        match c {
            '&' => out.push_str("&&"),
            '-' if i == 0 => out.push_str("&-"),
            '\n' => out.push_str("&n"),
            ' ' => out.push_str("&_"),
            c => out.push(c),
        }
    }
    out
}

/// クライアントに送る行を作ります. `emacsclient` は長い行を読めないので, `-print` の文は, 続きを `-print-nonl` の行に分けます.
pub fn message_lines(word: &str, text: &str) -> String {
    let mut out = format!("{word} ");
    let mut length = 0;
    for c in quote(text).split_inclusive(|c| c != '&') {
        if length + c.len() > MAX_LINE && word == "-print" {
            out.push_str("\n-print-nonl ");
            length = 0;
        }
        out.push_str(c);
        length += c.len();
    }
    out.push('\n');
    out
}

/// [`quote`] した語を元に戻します.
pub fn unquote(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('_') => out.push(' '),
            Some('n') => out.push('\n'),
            other => out.extend(other),
        }
    }
    out
}

/// `+行[:桁]` を読みます (読めなければ `None`).
pub fn parse_position(text: &str) -> Option<(usize, Option<usize>)> {
    let (line, column) = match text.strip_prefix('+')?.split_once(':') {
        Some((line, column)) => (line, Some(column.parse().ok()?)),
        None => (&text[1..], None),
    };
    Some((line.parse().ok()?, column))
}

/// 頼みの 1 行を読みます. 知らない語は, 読み飛ばします.
pub fn parse(line: &str) -> Request {
    let mut request = Request::default();
    let mut position = (None, None);
    let mut current_frame = false;
    let mut words = line.split_whitespace();
    while let Some(word) = words.next() {
        match word {
            "-window-system" => request.create_frame = true,
            "-current-frame" => current_frame = true,
            "-nowait" => request.nowait = true,
            "-tty" => request.tty = true,
            "-dir" => request.dir = words.next().map(unquote),
            "-eval" => request.evals.extend(words.next().map(unquote)),
            "-position" => {
                if let Some((line, column)) = words
                    .next()
                    .map(unquote)
                    .as_deref()
                    .and_then(parse_position)
                {
                    position = (Some(line), column);
                }
            }
            "-file" => {
                let (line, column) = std::mem::take(&mut position);
                #[rustfmt::skip]
                request.files.extend(words.next().map(|name| FileRequest { name: unquote(name), line, column }));
            }
            "-env" | "-display" | "-parent-id" | "-frame-parameters" | "-ignore" | "-auth" => {
                words.next();
            }
            _ => {}
        }
    }
    // `emacsclient` は, 今のフレームを使うときにも, 端末の名前を送る
    request.tty &= !current_frame && !request.create_frame;
    request
}

/// サーバーの名前から, ソケットのパスを決めます.
///
/// # Arguments
///
/// * `name` - 名前 (`/` を含めば, パスそのもの).
/// * `runtime` - 実行時のディレクトリ (`$XDG_RUNTIME_DIR`. 分からなければ `None`).
/// * `home` - ホームディレクトリ.
///
/// # Returns
///
/// `<runtime>/rseditor/<name>`. `runtime` が無ければ `<home>/.rseditor.d/server/<name>`.
pub fn socket_path(name: &str, runtime: Option<PathBuf>, home: &Path) -> PathBuf {
    if name.contains('/') {
        return PathBuf::from(name);
    }
    runtime
        .map_or_else(
            || home.join(".rseditor.d").join("server"),
            |dir| dir.join("rseditor"),
        )
        .join(name)
}

/// サーバーの名前から, この利用者のソケットのパスを決めます ([`socket_path`]).
pub fn default_socket_path(name: &str) -> PathBuf {
    socket_path(
        name,
        dirs::runtime_dir(),
        &dirs::home_dir().unwrap_or_default(),
    )
}

/// 頼みが届いたことを, エディタに知らせる関数.
#[derive(Clone)]
pub struct Wake(pub Arc<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for Wake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wake")
    }
}

/// エディタのサーバー.
#[derive(Debug, Clone, Default)]
pub struct ServerState {
    /// 動いているサーバー.
    pub running: Option<Arc<Server>>,
    /// 頼みが届いたことを知らせる関数 (無ければ, エディタが時々見に行く).
    pub wake: Option<Wake>,
}

/// クライアントへの送り口.
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
/// クライアントへの送り口 (Unix のソケットの無い OS では使わない).
#[cfg(not(unix))]
type Stream = std::net::TcpStream;

/// クライアントと, まだ取り出していないこと.
#[derive(Debug, Default)]
struct Shared {
    /// つながっているクライアント.
    clients: HashMap<u64, Stream>,
    /// 起きたこと (古いものから).
    events: VecDeque<Event>,
    /// 最後のクライアントの番号.
    last: u64,
}

/// 動いているサーバー. 捨てると, ソケットを消して終わります.
#[derive(Debug)]
pub struct Server {
    /// ソケットのパス.
    path: PathBuf,
    /// 受けるスレッドと分け合うもの.
    shared: Arc<Mutex<Shared>>,
}

impl Server {
    /// ソケットのパス.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 次に起きたことを取り出します (無ければ `None`).
    pub fn next_event(&self) -> Option<Event> {
        self.shared.lock_recover().events.pop_front()
    }

    /// クライアントに, 語 `word` (`-print`, `-error`) と文を送ります. いなければ, 何もしない.
    pub fn send(&self, client: u64, word: &str, text: &str) {
        use std::io::Write;
        if let Some(stream) = self.shared.lock_recover().clients.get_mut(&client) {
            // いなくなったことは, 読むスレッドが気付く
            let _ = stream.write_all(message_lines(word, text).as_bytes());
        }
    }

    /// クライアントとのつながりを切ります (クライアントは終わる).
    pub fn disconnect(&self, client: u64) {
        if let Some(stream) = self.shared.lock_recover().clients.remove(&client) {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

#[cfg(unix)]
impl Server {
    /// サーバーを始めます. 前に落ちたエディタが残したソケットは, 消して作り直します.
    ///
    /// # Arguments
    ///
    /// * `path` - ソケットのパス.
    /// * `wake` - 頼みが届いたことを知らせる関数.
    ///
    /// # Errors
    ///
    /// ほかのエディタが同じソケットで動いているとき, ソケットを作れないとき.
    pub fn start(path: &Path, wake: Option<Wake>) -> Result<Server, String> {
        use std::os::unix::fs::{DirBuilderExt, FileTypeExt, PermissionsExt};
        use std::os::unix::net::{UnixListener, UnixStream};
        let failure = |e: std::io::Error| format!("{}: {e}", path.display());
        if UnixStream::connect(path).is_ok() {
            return Err(format!(
                "There is an existing server, named {}",
                path.display()
            ));
        }
        if let Some(dir) = path.parent().filter(|dir| !dir.exists()) {
            // ほかの利用者が頼めないように, 自分だけのディレクトリに置く
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(failure)?;
        }
        // ソケットでないファイルは消さない (`bind` が失敗する)
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket()) {
            std::fs::remove_file(path).map_err(failure)?;
        }
        let listener = UnixListener::bind(path).map_err(failure)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(failure)?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let server = Server {
            path: path.to_path_buf(),
            shared: shared.clone(),
        };
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // サーバーを捨てたら, `Drop` がつないで起こすので, 終わる
                if Arc::strong_count(&shared) == 1 {
                    return;
                }
                let (shared, wake) = (Arc::downgrade(&shared), wake.clone());
                std::thread::spawn(move || serve(stream, &shared, wake.as_ref()));
            }
        });
        Ok(server)
    }
}

#[cfg(not(unix))]
impl Server {
    /// Unix のソケットが無い OS では, 始められません.
    pub fn start(_path: &Path, _wake: Option<Wake>) -> Result<Server, String> {
        Err("The server is not supported on this system".to_string())
    }
}

#[cfg(unix)]
impl Drop for Server {
    fn drop(&mut self) {
        let clients = std::mem::take(&mut self.shared.lock_recover().clients);
        for stream in clients.values() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        self.shared = Arc::default();
        // 受けるスレッドを起こして, 終わらせる
        let _ = std::os::unix::net::UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }
}

/// クライアント 1 つの頼みを読んで, エディタに知らせます. つながりが切れるまで待ちます.
#[cfg(unix)]
fn serve(stream: Stream, shared: &std::sync::Weak<Mutex<Shared>>, wake: Option<&Wake>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let notify = |event: Event| {
        if let Some(shared) = shared.upgrade() {
            shared.lock_recover().events.push_back(event);
            if let Some(Wake(wake)) = wake {
                wake();
            }
        }
    };
    // 頼みを読む前に, クライアントかサーバーが終わっていれば, 何もしない
    let accept = |stream: Stream| -> Option<(u64, BufReader<Stream>)> {
        let mut writer = stream.try_clone().ok()?;
        let _ = writer.write_all(format!("-emacs-pid {}\n", std::process::id()).as_bytes());
        let mut reader = BufReader::new(stream);
        let mut line = Vec::new();
        let mut start = reader.by_ref().take(MAX_REQUEST);
        start.read_until(b'\n', &mut line).ok()?;
        let line = line.strip_suffix(b"\n")?;
        let shared = shared.upgrade()?;
        let mut shared = shared.lock_recover();
        shared.last += 1;
        let id = shared.last;
        shared.clients.insert(id, writer);
        drop(shared);
        notify(Event::Request(id, parse(&String::from_utf8_lossy(line))));
        Some((id, reader))
    };
    let Some((id, mut reader)) = accept(stream) else {
        return;
    };
    // 切れるまで読む (あとから届くものは使わない)
    let _ = std::io::copy(&mut reader, &mut std::io::sink());
    let waiting = shared
        .upgrade()
        .is_some_and(|shared| shared.lock_recover().clients.remove(&id).is_some());
    if waiting {
        notify(Event::Gone(id));
    }
}
