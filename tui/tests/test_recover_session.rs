//! `recover-file` と `recover-session` のテスト.

mod common;

use common::Fixture;
use std::fs;
use std::path::Path;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

/// 単語を打って, `RET` を押すキーの並び.
fn word(word: &str) -> String {
    let keys: Vec<String> = word.chars().map(String::from).collect();
    format!("{} RET", keys.join(" "))
}

/// `dir` の下にセッションの一覧を書く設定にする.
fn record(fx: &Fixture, dir: &Path) {
    let prefix = format!("{}/list/.saves-", dir.display());
    eval(fx, &format!("(set! auto-save-list-file-prefix {prefix:?})"));
    eval(fx, "(files--start-auto-save-list)");
}

/// 2 つのファイルを書き換えて自動保存し, 保存せずに終えたセッションを作る.
fn crashed(dir: &Path) {
    let mut fx = Fixture::sized(30, 200, &[]).unwrap();
    record(&fx, dir);
    for name in ["a", "b"] {
        let file = dir.join(name);
        fs::write(&file, "old\n").unwrap();
        eval(&fx, &format!("(find-file {:?})", file.to_string_lossy()));
        std::thread::sleep(std::time::Duration::from_millis(50));
        eval(&fx, "(insert \"new \")");
    }
    fx.app.auto_save();
    fx.feed("");
}

/// 一覧のファイル.
fn lists(dir: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(dir.join("list"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect()
}

/// 一覧を dired で開き, その行で `recover-session-finish` を `keys` で動かす.
fn finish(dir: &Path, keys: &str) -> Fixture {
    let mut fx = Fixture::sized(30, 200, &[]).unwrap();
    record(&fx, dir);
    eval(&fx, "(recover-session)");
    let list = lists(dir)[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    eval(&fx, &format!("(dired-goto-file {list:?})"));
    fx.feed(keys);
    fx.press("C-c C-c");
    fx
}

/// ファイルのバッファの本文 (開いていなければ, ファイルを開く).
fn text(fx: &Fixture, dir: &Path, name: &str) -> String {
    eval(
        fx,
        &format!(
            "(with-current-buffer (find-file-noselect {:?}) (buffer-string))",
            dir.join(name).to_string_lossy()
        ),
    )
}

#[test]
fn test_recover_session() {
    let dir = tempfile::tempdir().unwrap();
    crashed(dir.path());
    let list = fs::read_to_string(&lists(dir.path())[0]).unwrap();
    assert!(list.contains("/a\n") && list.contains("/#b#\n"), "{list}");
    let keys = |answers: &[&str]| answers.join(" ");
    // y は聞いて戻し, n は飛ばす. ほかのキーは, 聞き直す
    let fx = finish(dir.path(), &keys(&["z", "y", &word("yes"), "n"]));
    let both = [text(&fx, dir.path(), "a"), text(&fx, dir.path(), "b")];
    assert_eq!(
        both.iter().filter(|t| *t == "\"new old\\n\"").count(),
        1,
        "{both:?}"
    );
    // ! は残りを全て, . はその 1 つだけ戻して終える. q はやめる
    for (answers, count) in [
        (keys(&["!", &word("yes"), &word("yes")]), 2),
        (keys(&[".", &word("yes")]), 1),
        (keys(&["q"]), 0),
    ] {
        let fx = finish(dir.path(), &answers);
        let both = [text(&fx, dir.path(), "a"), text(&fx, dir.path(), "b")];
        let recovered = both.iter().filter(|t| *t == "\"new old\\n\"").count();
        assert_eq!(recovered, count, "{answers}");
    }
    // 自動保存のファイルが無くなれば, 戻すものは無い
    fs::remove_file(dir.path().join("#a#")).unwrap();
    fs::remove_file(dir.path().join("#b#")).unwrap();
    let fx = finish(dir.path(), "");
    assert!(fx.app.message().contains("No files can be recovered"));
    // 正常に終えるときは, このプロセスの一覧を消す
    rseditor_core::files::delete_session_lists();
    assert!(lists(dir.path()).is_empty());
}

#[test]
fn test_no_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let fx = Fixture::sized(30, 200, &[]).unwrap();
    eval(
        &fx,
        &format!("(set! user-emacs-directory \"{}/\")", dir.path().display()),
    );
    let error = fx.app.eval("(recover-session)").unwrap_err();
    assert!(error.contains("No previous sessions"), "{error}");
    eval(&fx, "(set! auto-save-list-file-prefix #f)");
    eval(&fx, "(files--start-auto-save-list)");
    assert!(fx.app.eval("(recover-session)").is_err());
    fx.app.start_auto_save_list();
}
