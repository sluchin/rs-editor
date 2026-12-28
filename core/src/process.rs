//! `M-x shell` の, 裏で動くシェル. バッファごとに, 疑似端末 (`rs-pty`) で 1 つ動かし, 出力を溜めておく.
//! 溜めた出力は, エディタのスレッドが取り出してバッファに入れる.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rs_pty::pty::PtySession;
use rs_pty::shell::Shell;
use rseditor_scheme::sync::LockExt;

use crate::server::Wake;

/// 端末の大きさ (行, 桁).
const SIZE: (u16, u16) = (24, 80);

/// シェルの終了を知らせるまで待つ時間 (残りの出力を読み切るため).
const EXIT_DELAY: Duration = Duration::from_millis(50);

/// 制御の並びを読んでいる途中の状態.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Escape {
    #[default]
    None,
    Start,
    Csi,
    Osc,
    OscEnd,
    Charset,
}

/// 端末の出力から, 色やカーソルの移動の並びを取り除いて, バッファに入れる文字列にします (`TERM=dumb` でも出すプログラムがある).
#[derive(Debug, Default)]
pub struct Filter {
    escape: Escape,
}

impl Filter {
    /// `chunk` の文字を `out` に足します. 途中で切れた並びは, 次の呼び出しで続きを読む.
    pub fn push(&mut self, out: &mut String, chunk: &str) {
        for c in chunk.chars() {
            self.escape = match (self.escape, c) {
                (Escape::None, '\x1b') => Escape::Start,
                (Escape::None, '\x08') => {
                    if !out.ends_with('\n') {
                        out.pop();
                    }
                    Escape::None
                }
                (Escape::None, c) => {
                    if !c.is_control() || c == '\n' || c == '\t' {
                        out.push(c);
                    }
                    Escape::None
                }
                (Escape::Start, '[') => Escape::Csi,
                (Escape::Start, ']') => Escape::Osc,
                (Escape::Start, '(' | ')') => Escape::Charset,
                (Escape::Csi, '@'..='~') => Escape::None,
                (Escape::Csi, _) => Escape::Csi,
                (Escape::Osc, '\x07') => Escape::None,
                (Escape::Osc, '\x1b') => Escape::OscEnd,
                (Escape::Osc, _) => Escape::Osc,
                (Escape::Start | Escape::OscEnd | Escape::Charset, _) => Escape::None,
            };
        }
    }
}

/// まだバッファに入れていない出力.
#[derive(Debug, Default)]
struct Pending {
    filter: Filter,
    text: String,
    exited: bool,
}

/// 疑似端末.
struct Session(Mutex<PtySession>);

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session")
    }
}

impl Session {
    fn kill(&self) {
        self.0.lock_recover().kill();
    }
}

/// 1 つのシェル.
#[derive(Debug, Clone)]
struct Process {
    session: Arc<Session>,
    pending: Arc<Mutex<Pending>>,
    /// 出力を入れる位置のマーカー (そのバッファの).
    mark: Option<usize>,
}

/// 取り出した出力.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub buffer: String,
    /// 出力を入れる位置のマーカー.
    pub mark: Option<usize>,
    pub text: String,
    /// シェルが終了したか.
    pub exited: bool,
}

/// 動いているシェル (バッファの名前ごと).
#[derive(Debug, Default, Clone)]
pub struct ProcessState {
    running: HashMap<String, Process>,
    /// eshell のバッファの, 入力の始まりのマーカー.
    input_marks: HashMap<String, usize>,
    /// シェルに足す環境変数.
    pub env: Vec<(String, String)>,
}

/// 起動するシェルと, その引数. 端末の行の編集と, 入力の表示は止める (行はバッファで編集する).
#[cfg(unix)]
fn command(program: String) -> (String, Vec<String>) {
    let flags: &[&str] = match Path::new(&program).file_name().and_then(|n| n.to_str()) {
        Some("bash") => &["--noediting", "-i"],
        Some("zsh") => &["-i", "+Z", "+o", "promptsp"],
        _ => &["-i"],
    };
    let mut args = vec![
        "-c".to_string(),
        "stty -echo -onlcr; exec \"$0\" \"$@\"".to_string(),
        program,
    ];
    args.extend(flags.iter().map(|flag| (*flag).to_string()));
    ("/bin/sh".to_string(), args)
}

/// コマンドの行を動かすシェルと, その引数.
#[cfg(unix)]
fn command_line(line: &str) -> (String, Vec<String>) {
    let script = format!("stty -echo -onlcr\n{line}");
    ("/bin/sh".to_string(), vec!["-c".to_string(), script])
}

/// コマンドの行を動かすシェルと, その引数.
#[cfg(not(unix))]
fn command_line(line: &str) -> (String, Vec<String>) {
    ("cmd".to_string(), vec!["/C".to_string(), line.to_string()])
}

/// 起動するシェルと, その引数.
#[cfg(not(unix))]
fn command(program: String) -> (String, Vec<String>) {
    (program, Vec::new())
}

impl ProcessState {
    /// `buffer` のシェルを, `directory` で起動します. 動いていれば, 終了させて置き換えます.
    ///
    /// # Arguments
    ///
    /// * `buffer` - 出力を入れるバッファの名前.
    /// * `directory` - 起動するディレクトリ.
    /// * `program` - シェル (空なら, 環境変数 `SHELL`).
    /// * `wake` - 出力か終了があることを知らせる関数.
    ///
    /// # Errors
    ///
    /// 起動できないとき.
    pub fn start(
        &mut self,
        buffer: &str,
        directory: &str,
        program: &str,
        wake: Option<Wake>,
    ) -> Result<(), String> {
        let program = if program.is_empty() {
            rs_pty::pty::default_shell()
        } else {
            program.to_string()
        };
        let (program, args) = command(program);
        self.spawn(buffer, directory, program, args, wake)
    }

    /// `buffer` で, コマンドの行を `directory` で動かします (`M-x eshell`). 終わると, `take` が終了を返します.
    ///
    /// # Errors
    ///
    /// 起動できないとき.
    pub fn run(
        &mut self,
        buffer: &str,
        directory: &str,
        line: &str,
        wake: Option<Wake>,
    ) -> Result<(), String> {
        let (program, args) = command_line(line);
        self.spawn(buffer, directory, program, args, wake)
    }

    fn spawn(
        &mut self,
        buffer: &str,
        directory: &str,
        program: String,
        args: Vec<String>,
        wake: Option<Wake>,
    ) -> Result<(), String> {
        let mut env = vec![
            ("TERM".to_string(), "dumb".to_string()),
            ("PAGER".to_string(), "cat".to_string()),
        ];
        env.extend(self.env.iter().cloned());
        let shell = Shell { program, args, env };
        let pending = Arc::new(Mutex::new(Pending::default()));
        let (output, exit) = (Arc::clone(&pending), Arc::clone(&pending));
        let exit_wake = wake.clone();
        let session = PtySession::spawn(
            &shell,
            Some(Path::new(directory)),
            SIZE.0,
            SIZE.1,
            move |data| {
                let mut pending = output.lock_recover();
                let empty = pending.text.is_empty();
                let Pending { filter, text, .. } = &mut *pending;
                filter.push(text, &data);
                // 取り出すまでの間は, 1 回だけ知らせる
                let first = empty && !text.is_empty();
                drop(pending);
                if let (true, Some(Wake(wake))) = (first, &wake) {
                    wake();
                }
            },
            move || {
                std::thread::sleep(EXIT_DELAY);
                exit.lock_recover().exited = true;
                if let Some(Wake(wake)) = &exit_wake {
                    wake();
                }
            },
        )
        .map_err(|error| error.to_string())?;
        let process = Process {
            session: Arc::new(Session(Mutex::new(session))),
            pending,
            mark: None,
        };
        if let Some(old) = self.running.insert(buffer.to_string(), process) {
            old.session.kill();
        }
        Ok(())
    }

    /// `buffer` のシェルに文字列を送ります.
    ///
    /// # Returns
    ///
    /// 送ったか (シェルが無いか, 書けなければ偽).
    pub fn send(&mut self, buffer: &str, data: &str) -> bool {
        self.running
            .get(buffer)
            .is_some_and(|process| process.session.0.lock_recover().write(data).is_ok())
    }

    /// `buffer` のシェルの, 出力を入れる位置のマーカー. シェルが無ければ `None`.
    pub fn mark(&self, buffer: &str) -> Option<usize> {
        self.running.get(buffer).and_then(|process| process.mark)
    }

    /// `buffer` のシェルの, 出力を入れる位置のマーカーを決めます.
    pub fn set_mark(&mut self, buffer: &str, mark: usize) {
        if let Some(process) = self.running.get_mut(buffer) {
            process.mark = Some(mark);
        }
    }

    /// eshell の `buffer` の, 入力の始まりのマーカー.
    pub fn input_mark(&self, buffer: &str) -> Option<usize> {
        self.input_marks.get(buffer).copied()
    }

    /// eshell の `buffer` の, 入力の始まりのマーカーを決めます.
    pub fn set_input_mark(&mut self, buffer: &str, mark: usize) {
        self.input_marks.insert(buffer.to_string(), mark);
    }

    /// シェルが動いているか.
    pub fn is_running(&self) -> bool {
        !self.running.is_empty()
    }

    /// 溜まった出力を取り出します. 終了したシェルは, 出力を全て取り出したあとで, 一覧から除く.
    ///
    /// # Returns
    ///
    /// 出力か終了のあるシェルの分.
    pub fn take(&mut self) -> Vec<Output> {
        let mut taken = Vec::new();
        for (buffer, process) in &self.running {
            let mut pending = process.pending.lock_recover();
            let text = std::mem::take(&mut pending.text);
            if !text.is_empty() || pending.exited {
                taken.push(Output {
                    buffer: buffer.clone(),
                    mark: process.mark,
                    text,
                    exited: pending.exited,
                });
            }
        }
        for output in taken.iter().filter(|output| output.exited) {
            self.running.remove(&output.buffer);
        }
        taken
    }

    /// バッファの名前を変えたときに, シェルも付け替えます.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(process) = self.running.remove(old) {
            self.running.insert(new.to_string(), process);
        }
        if let Some(mark) = self.input_marks.remove(old) {
            self.input_marks.insert(new.to_string(), mark);
        }
    }

    /// `buffer` のシェルを終了させます (バッファを消すとき).
    pub fn kill(&mut self, buffer: &str) {
        if let Some(process) = self.running.remove(buffer) {
            process.session.kill();
        }
        self.input_marks.remove(buffer);
    }
}
