//! ファイルの錠 (`.#名前`. Emacs の `filelock.c` に当たる).
//!
//! ファイルを訪れたバッファを初めて書き換えるときに, 同じディレクトリに `ユーザー@ホスト.プロセス:起動の時刻`
//! を指すシンボリックリンクを作ります. 保存したとき, 書き換えを戻したとき, バッファを消すときに消します.
//! 錠は Unix だけで, ほかの OS では何もしません.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::sync::LockExt;

/// このプロセスが持っている錠 (錠のパスと中身). 終了のときにまとめて消す.
static HELD: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

thread_local! {
    /// 錠を作るか (Lisp の `create-lockfiles`. 評価器が, エディタの操作の前に決める).
    static ENABLED: Cell<bool> = const { Cell::new(true) };
}

/// 錠を作るかを決めます (`create-lockfiles`).
pub fn set_enabled(enabled: bool) {
    ENABLED.set(enabled);
}

/// 持っている錠. 捨てると, 自分の錠のままなら消します.
#[derive(Debug)]
pub struct FileLock {
    path: PathBuf,
    info: String,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        remove_own(&self.path, &self.info);
        HELD.lock_recover().retain(|(path, _)| path != &self.path);
    }
}

/// 中身が `info` の錠を消します (ほかの人に奪われていれば, 残す).
fn remove_own(path: &Path, info: &str) {
    if std::fs::read_link(path).is_ok_and(|link| link.as_os_str() == info) {
        let _ = std::fs::remove_file(path);
    }
}

/// 持っている錠を全て消します (プロセスを終える前に呼ぶ).
pub fn release_all() {
    for (path, info) in HELD.lock_recover().drain(..) {
        remove_own(&path, &info);
    }
}

/// ファイル `file` の錠のパス (`.#名前`).
pub fn lock_path(file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    file.with_file_name(format!(".#{name}"))
}

/// ホストの名前.
pub fn host() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map_or_else(|_| "localhost".to_string(), |name| name.trim().to_string())
}

/// このホストを起動した時刻 (分からなければ 0).
fn boot_time() -> u64 {
    std::fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|stat| {
            stat.lines()
                .find_map(|line| line.strip_prefix("btime ")?.parse().ok())
        })
        .unwrap_or(0)
}

/// このプロセスの錠の中身.
fn own_info() -> String {
    let user = std::env::var("USER").unwrap_or_else(|_| "unknown".to_string());
    format!("{user}@{}.{}:{}", host(), std::process::id(), boot_time())
}

/// 錠の中身 `info` を, 持ち主の名前 (`ユーザー@ホスト (pid N)`) にします.
/// このホストの, 終了したプロセスの錠か, 前の起動の錠なら `None` (取り直してよい).
/// 起動の時刻の測り方は Emacs と違うことがあるので, 時刻がずれていても, 生きているエディタの錠は残します.
fn owner(info: &str) -> Option<String> {
    let (user_host, rest) = info.rsplit_once('.')?;
    let (pid, boot) = rest.split_once(':').unwrap_or((rest, "0"));
    let pid: u32 = pid.parse().ok()?;
    let here = user_host.rsplit_once('@').is_some_and(|(_, h)| h == host());
    if here {
        let boot: u64 = boot.parse().unwrap_or(0);
        let rebooted = boot != 0 && boot.abs_diff(boot_time()) > 1;
        let dead = Path::new("/proc").is_dir() && !Path::new(&format!("/proc/{pid}")).exists();
        if dead || (rebooted && !is_editor(pid)) {
            return None;
        }
    }
    Some(format!("{user_host} (pid {pid})"))
}

/// プロセス `pid` が, Emacs かこのエディタか.
fn is_editor(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .is_ok_and(|name| name.starts_with("emacs") || name.starts_with("rseditor"))
}

/// ほかのプロセスが `file` の錠を持っていれば, その持ち主.
pub fn locked_by(file: &Path) -> Option<String> {
    let link = std::fs::read_link(lock_path(file)).ok()?;
    let info = link.to_string_lossy();
    if info == own_info() {
        return None;
    }
    // 読めない形の錠も, ほかの人のものにする
    if info.rsplit_once('.').is_none() {
        return Some(info.into_owned());
    }
    owner(&info)
}

/// このプロセスが `file` の錠を持っているか.
pub fn locked_here(file: &Path) -> bool {
    std::fs::read_link(lock_path(file)).is_ok_and(|link| link.as_os_str() == own_info().as_str())
}

/// `file` の錠を取ります. 錠を作らない設定のときと, 作れない (ディレクトリに書けないなど) ときは `Ok(None)`.
///
/// # Errors
///
/// ほかのプロセスが錠を持っているとき, その持ち主.
pub fn acquire(file: &Path) -> Result<Option<FileLock>, String> {
    if !ENABLED.get() {
        return Ok(None);
    }
    if let Some(owner) = locked_by(file) {
        return Err(owner);
    }
    Ok(steal(file))
}

/// `file` の錠を, 持ち主がいても取ります.
#[cfg(unix)]
pub fn steal(file: &Path) -> Option<FileLock> {
    let path = lock_path(file);
    let info = own_info();
    // 同じ中身か, 古いか, 奪う錠は, 置き換える (ふつうのファイルは消さない)
    if std::fs::read_link(&path).is_ok() {
        let _ = std::fs::remove_file(&path);
    }
    std::os::unix::fs::symlink(&info, &path).ok()?;
    HELD.lock_recover().push((path.clone(), info.clone()));
    Some(FileLock { path, info })
}

/// Unix でなければ, 錠は作りません.
#[cfg(not(unix))]
pub fn steal(_file: &Path) -> Option<FileLock> {
    None
}
