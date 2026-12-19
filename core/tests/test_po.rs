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
    // `%s` が 2 つあれば, 間の固定の部分で分ける
    assert_eq!(
        translate_formatted("ja", "bookmark locus from here").as_deref(),
        Some("bookmark の位置 (here から)")
    );
    // 固定の部分が合わなければ None. 末尾が違うのも None
    assert_eq!(translate_formatted("ja", "No such window"), None);
    assert_eq!(
        translate_formatted("ja", "Window is dedicated to ‘a’ x"),
        None
    );
    assert_eq!(translate_formatted("xx", "No such window: 3"), None);
}

#[test]
fn test_an_empty_message_is_not_translated() {
    // 空の msgid は PO のヘッダー. 空の文を, ヘッダーにしない
    assert_eq!(translate_message("ja", ""), None);
}

#[test]
fn test_a_format_without_words_does_not_match_any_text() {
    // `%s: %s.` は, 英字が無いので, 関係の無い文を訳さない
    assert_eq!(translate_formatted("ja", "Invalid value: 3."), None);
    assert_eq!(translate_formatted("ja", ""), None);
}
