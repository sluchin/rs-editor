//! docstring とメッセージの翻訳 (gettext の PO 形式のファイル. `po/*.po`).
//!
//! 翻訳のファイルは, `tools/po/update.py` が作る `po/rseditor.pot` から作ります.
//! docstring の `msgctxt` は `function:名前` か `variable:名前`, `msgid` は英語の docstring, `msgstr` は翻訳です.
//! メッセージ (`message`, `error`, `user-error` の書式) は, `msgctxt` が無く, `msgid` が英語の書式です.
//! `po/*.po` は, ビルドのとき (`core/build.rs`) に `.mo` に変えて埋め込み, ここで `gettext` の crate で読みます.
//! 翻訳の無いものと, `fuzzy` (元の docstring が変わった) の翻訳は, `.mo` に入らないので, 使いません.

use std::collections::HashMap;
use std::sync::OnceLock;

use gettext::Catalog;

/// 言語と, その `.mo` のファイルの中身. `core/build.rs` の `LANGUAGES` と同じ並びにする.
pub const LANGUAGES: &[(&str, &[u8])] =
    &[("ja", include_bytes!(concat!(env!("OUT_DIR"), "/ja.mo")))];

/// `.mo` のファイルを読んで, 翻訳の表を作ります.
///
/// # Arguments
///
/// * `mo` - `.mo` のファイルの中身.
///
/// # Returns
///
/// 翻訳の表. 読めなければ [`None`].
pub fn parse(mo: &[u8]) -> Option<Catalog> {
    Catalog::parse(mo).ok()
}

/// 埋め込んだ全ての言語の, 翻訳の表 (始めて使うときに読む).
fn catalogs() -> &'static HashMap<&'static str, Catalog> {
    static CATALOGS: OnceLock<HashMap<&'static str, Catalog>> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        LANGUAGES
            .iter()
            .filter_map(|(language, mo)| Some((*language, parse(mo)?)))
            .collect()
    })
}

/// メッセージの書式 (`message`, `error`, `user-error` の最初の引数) の翻訳を引きます.
///
/// メッセージは, `msgctxt` の無い項目です (docstring と, 同じ文でも別の項目になる).
///
/// # Arguments
///
/// * `language` - 言語 (`ja` など).
/// * `format` - 元の書式 (英語).
///
/// # Returns
///
/// 翻訳の書式. 言語か翻訳が無ければ [`None`].
pub fn translate_message(language: &str, format: &str) -> Option<String> {
    let translated = catalogs().get(language)?.gettext(format);
    (translated != format).then(|| translated.to_string())
}

/// docstring の翻訳を引きます.
///
/// # Arguments
///
/// * `language` - 言語 (`ja` など).
/// * `context` - `function:名前` か `variable:名前`.
/// * `doc` - 元の docstring (英語).
///
/// # Returns
///
/// 翻訳. 言語か翻訳が無いか, 元の docstring が変わっていれば [`None`].
pub fn translate(language: &str, context: &str, doc: &str) -> Option<String> {
    let translated = catalogs().get(language)?.pgettext(context, doc);
    // gettext は, 翻訳が無いと, 元の文をそのまま返す.
    (translated != doc).then(|| translated.to_string())
}
