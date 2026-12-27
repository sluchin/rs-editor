//! プロジェクトの根のテスト.

use std::fs;

use rseditor::commands::project_root;
use tempfile::tempdir;

#[test]
fn test_project_root() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("proj");
    let deep = root.join("src/lib");
    fs::create_dir_all(&deep).unwrap();
    // .git が無ければ, そのまま
    assert_eq!(
        project_root(deep.to_string_lossy().into_owned()),
        deep.to_string_lossy()
    );
    fs::create_dir_all(root.join(".git")).unwrap();
    assert_eq!(
        project_root(deep.to_string_lossy().into_owned()),
        root.to_string_lossy()
    );
}

#[test]
fn test_parse_status() {
    let output =
        " M sub/a.rs\0?? sub/new/\0R  sub/b\0sub/old\0A  sub/c\0 D sub/d\0UU sub/e\0 M other\0";
    let states = rseditor::search::parse_status(output, "sub/", "/p/");
    for (path, state) in [
        ("/p/a.rs", "modified"),
        ("/p/new", "untracked"),
        ("/p/b", "modified"),
        ("/p/c", "added"),
        ("/p/d", "deleted"),
        ("/p/e", "conflict"),
    ] {
        assert_eq!(states.get(path), Some(&state), "{path}");
    }
    assert_eq!(states.len(), 6);
    let nested = rseditor::search::parse_status("?? x/y/z\0", "", "/p");
    assert_eq!(nested.get("/p/x"), Some(&"modified"));
    assert_eq!(nested.get("/p/x/y/z"), Some(&"untracked"));
}

#[test]
fn test_git_status() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    assert!(rseditor::search::git_status(root).is_empty());
    std::process::Command::new("git")
        .args(["init", "-q", root])
        .status()
        .unwrap();
    std::fs::write(dir.path().join("a"), "").unwrap();
    let states = rseditor::search::git_status(root);
    assert_eq!(states.get(&format!("{root}/a")), Some(&"untracked"));
}
