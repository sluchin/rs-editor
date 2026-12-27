//! プロジェクトの根 (サイドバーのツリー) を探し, git の状態を読む.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// プロジェクトの根を探します. ディレクトリから上へたどって, `.git` のある所です (Emacs の project.el の VC のプロジェクト).
///
/// # Arguments
///
/// * `dir` - ディレクトリ.
///
/// # Returns
///
/// `.git` のあるディレクトリ. 無ければ, `dir` のまま.
pub fn project_root(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .unwrap_or(dir)
        .to_path_buf()
}

/// `git status --porcelain=v1 -z` の 2 文字を, 状態の名前にします.
///
/// # Arguments
///
/// * `code` - 2 文字 (インデックスと作業ツリー).
///
/// # Returns
///
/// `conflict`, `untracked`, `added`, `deleted`, `modified` のどれか.
fn state_name(code: &str) -> &'static str {
    match code {
        "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU" => "conflict",
        "??" => "untracked",
        _ if code.starts_with('A') => "added",
        _ if code.contains('D') => "deleted",
        _ => "modified",
    }
}

/// `git status --porcelain=v1 -z` の出力を, パスと状態の組にします.
///
/// 変更のあるファイルを含むディレクトリにも, `modified` を付けます.
///
/// # Arguments
///
/// * `output` - 出力. パスは, リポジトリの根からの相対.
/// * `prefix` - リポジトリの根から `root` までの相対パス (空か, `/` で終わる).
/// * `root` - プロジェクトの根.
///
/// # Returns
///
/// `root` の下の絶対パスと, 状態.
pub fn parse_status(output: &str, prefix: &str, root: &str) -> BTreeMap<String, &'static str> {
    let root = root.trim_end_matches('/');
    let mut states = BTreeMap::new();
    let mut entries = output.split('\0');
    while let Some(entry) = entries.next() {
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        // 名前の変更と写しは, 次の項目が元の名前
        if code.contains('R') || code.contains('C') {
            entries.next();
        }
        let Some(path) = path.strip_prefix(prefix) else {
            continue;
        };
        let path = path.trim_end_matches('/');
        for (at, _) in path.match_indices('/') {
            states
                .entry(format!("{root}/{}", &path[..at]))
                .or_insert("modified");
        }
        states.insert(format!("{root}/{path}"), state_name(code));
    }
    states
}

/// `git -C DIR ARGS...` の標準出力を返します. 失敗は [`None`].
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    // 索引のロックを取らない (利用者の git の操作とぶつからないように)
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// プロジェクトの根の下の, git の状態を調べます.
///
/// # Arguments
///
/// * `root` - プロジェクトの根.
///
/// # Returns
///
/// 絶対パスと状態. git のリポジトリでなければ, 空.
pub fn git_status(root: &str) -> BTreeMap<String, &'static str> {
    let dir = Path::new(root);
    let Some(prefix) = git(dir, &["rev-parse", "--show-prefix"]) else {
        return BTreeMap::new();
    };
    let status = git(dir, &["status", "--porcelain=v1", "-z", "--", "."]).unwrap_or_default();
    parse_status(&status, prefix.trim_end_matches('\n'), root)
}
