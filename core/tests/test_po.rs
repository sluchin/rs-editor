//! `scheme::po` のテスト.

use rseditor_core::scheme::po::*;

#[test]
fn translates_with_the_embedded_files() {
    assert_eq!(
        translate(
            "ja",
            "variable:howm-directory",
            "Directory where memos are stored."
        )
        .as_deref(),
        Some("メモを置くディレクトリ")
    );
}

#[test]
fn does_not_translate_a_changed_doc_a_wrong_context_or_an_unknown_language() {
    assert_eq!(translate("ja", "variable:howm-directory", "changed"), None);
    assert_eq!(
        translate(
            "ja",
            "function:no-such",
            "Directory where memos are stored."
        ),
        None
    );
    assert_eq!(
        translate(
            "xx",
            "variable:howm-directory",
            "Directory where memos are stored."
        ),
        None
    );
}

#[test]
fn every_embedded_file_is_a_readable_catalog() {
    for (language, mo) in LANGUAGES {
        assert!(parse(mo).is_some(), "{language}");
    }
}

#[test]
fn a_broken_file_is_not_a_catalog() {
    assert!(parse(b"not a mo file").is_none());
}

#[test]
fn test_translate_formatted_takes_the_values_in_order() {
    use rseditor_core::scheme::po::translate_formatted;
    assert_eq!(
        translate_formatted("ja", "No such window: 3").as_deref(),
        Some("そのウィンドウはありません: 3")
    );
    // 固定の部分が合わなければ None. 末尾が違うのも None
    assert_eq!(translate_formatted("ja", "No such window"), None);
    assert_eq!(
        translate_formatted("ja", "Window is dedicated to ‘a’ x"),
        None
    );
    assert_eq!(translate_formatted("xx", "No such window: 3"), None);
}
