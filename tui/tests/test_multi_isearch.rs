//! 複数のファイルの isearch (`M-s a C-s`) のテスト. 動きは, Emacs 30 を端末で動かして確かめた.

mod common;

use common::Fixture;
use std::fs;

/// `keys` を押してから `RET` で終え, いたバッファと点を返す. 出した問いも返す.
fn search(keys: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [("a", "x foo\n"), ("b", "none\n"), ("c", "foo y foo\n")] {
        fs::write(dir.path().join(name), text).unwrap();
    }
    let path = |name: &str| format!("{:?}", dir.path().join(name).to_string_lossy());
    let fx = Fixture::sized(30, 200, &[]).unwrap();
    fx.feed(&format!("{keys} RET"));
    fx.app
        .eval(&format!(
            "(isearch-multi-files-search (list {} {} {}) #f)",
            path("a"),
            path("b"),
            path("c")
        ))
        .unwrap();
    let place = fx.app.eval("(buffer-name)").unwrap() + &fx.app.eval("(point)").unwrap();
    let lines: Vec<String> = fx
        .frames
        .lock()
        .unwrap()
        .iter()
        .flat_map(|frame| frame.lines())
        .filter(|line| line.contains("I-search"))
        .collect();
    (place, lines.last().cloned().unwrap_or_default())
}

/// `keys` の後の場所と問いを確かめる.
fn check(keys: &str, place: &str, prompt: &str) {
    let (at, shown) = search(keys);
    assert_eq!(at, place, "{keys}");
    assert!(shown.contains(prompt), "{keys}: {shown}");
}

#[test]
fn test_multi_file_isearch_goes_through_the_files() {
    let found = "f o o";
    check(found, "\"a\"6", "Multi-file I-search: foo");
    let keys = |n: usize| format!("{found}{}", " C-s".repeat(n));
    // 一致が無くなると, 一度止まる. 次の C-s は, 一致の無い b を飛ばす
    check(&keys(1), "\"a\"6", "[repeat for next buffer]");
    check(&keys(2), "\"c\"4", "Multi-file I-search: foo");
    check(&keys(3), "\"c\"10", "Multi-file I-search: foo");
    check(&keys(4), "\"c\"10", "[repeat for next buffer]");
    check(&keys(5), "\"c\"10", "[end of multi]");
    check(&keys(6), "\"a\"6", "Wrapped multi-file I-search: foo");
    check(
        &keys(7),
        "\"a\"6",
        "Failing wrapped multi-file I-search: foo",
    );
    // 次のファイルに移ると, wrapped は消える
    check(&keys(8), "\"c\"4", "Multi-file I-search: foo");
    // DEL は, 前のファイルに戻る
    check(
        &format!("{} DEL DEL", keys(2)),
        "\"a\"6",
        "Multi-file I-search: foo",
    );
}

#[test]
fn test_multi_file_isearch_backward() {
    // 後ろ向きは, 前のファイルへ移り, 先頭のファイルの後は, 最後のファイルに戻る
    check("f o o C-r C-r C-r", "\"a\"3", "[end of multi]");
    check(
        "f o o C-r C-r C-r C-r",
        "\"c\"7",
        "Wrapped multi-file I-search backward: foo",
    );
}
