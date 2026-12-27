//! docstring とメッセージの翻訳 (gettext の PO 形式のファイル. `po/*.po`).
//!
//! 翻訳のファイルは, `tools/po/update.py` が作る `po/rseditor.pot` から作ります.
//! docstring の `msgctxt` は `function:名前` か `variable:名前`, `msgid` は英語の docstring, `msgstr` は翻訳です.
//! メッセージ (`message`, `error`, `user-error` の書式) は, `msgctxt` が無く, `msgid` が英語の書式です.
//! `po/*.po` は, ビルドのとき (`scheme/build.rs`) に `.mo` に変えて埋め込み, ここで `gettext` の crate で読みます.
//! 翻訳の無いものと, `fuzzy` (元の docstring が変わった) の翻訳は, `.mo` に入らないので, 使いません.

use std::collections::HashMap;
use std::sync::OnceLock;

use gettext::Catalog;

/// 言語と, その `.mo` のファイルの中身. `scheme/build.rs` の `LANGUAGES` と同じ並びにする.
pub const LANGUAGES: &[(&str, &[u8])] =
    &[("ja", include_bytes!(concat!(env!("OUT_DIR"), "/ja.mo")))];

/// 言語と, 値を埋め込む文の一覧 (`scheme/build.rs` の `write_templates`). `LANGUAGES` と同じ並びにする.
const TEMPLATES: &[(&str, &str)] = &[("ja", include_str!(concat!(env!("OUT_DIR"), "/ja.fmt")))];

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
    // 空の項目 (msgid が空) は, PO のヘッダー. 空の文は, 訳さない
    if format.is_empty() {
        return None;
    }
    let translated = catalogs().get(language)?.gettext(format);
    (translated != format).then(|| translated.to_string())
}

/// 値を埋め込んだ後の文を, 書式の形で訳します.
///
/// 一覧の書式 (`No such buffer: %s` など) のうち, 文に当てはまるもの (書式の固定の部分が, 順に現れるもの) を探し,
/// `%s` に当たる値を取り出して, 訳の書式に順に入れます.
/// 当てはまるものが複数あれば, 固定の部分が長い (より具体的な) ものを使います.
/// 固定の部分に文字が無い書式 (`%s: %s.` など) は, 使いません.
///
/// # Arguments
///
/// * `language` - 言語 (`ja` など).
/// * `text` - 値を埋め込んだ後の文 (英語).
///
/// # Returns
///
/// 訳した文. 言語が無いか, 当てはまる書式が無ければ [`None`].
pub fn translate_formatted(language: &str, text: &str) -> Option<String> {
    let (_, list) = TEMPLATES.iter().find(|(name, _)| *name == language)?;
    let mut best: Option<(usize, String)> = None;
    for (id, translated) in list.lines().filter_map(|line| line.split_once('\u{1}')) {
        // 固定の部分に文字が無い書式 (`%s: %s.` など) は, どんな文にも当てはまるので, 使わない
        if !id
            .split("%s")
            .any(|part| part.chars().any(char::is_alphabetic))
        {
            continue;
        }
        let Some(values) = capture(id, text) else {
            continue;
        };
        let fixed = id.len() - 2 * values.len();
        if best.as_ref().is_none_or(|(length, _)| fixed > *length) {
            let mut parts = translated.split("%s");
            let mut result = parts.next().unwrap_or("").to_string();
            for (value, part) in values.iter().zip(parts) {
                result.push_str(value);
                result.push_str(part);
            }
            best = Some((fixed, result));
        }
    }
    best.map(|(_, result)| result)
}

/// 書式の固定の部分に当てはめて, `%s` に当たる値を取り出します.
///
/// # Arguments
///
/// * `format` - 書式 (`%s` を含む).
/// * `text` - 値を埋め込んだ後の文.
///
/// # Returns
///
/// 値 (`%s` の順). 当てはまらなければ [`None`].
fn capture<'a>(format: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let parts: Vec<&str> = format.split("%s").collect();
    let (first, rest) = parts.split_first()?;
    let (last, middle) = rest.split_last()?;
    let mut remain = text.strip_prefix(first)?.strip_suffix(last)?;
    let mut values = Vec::new();
    for part in middle {
        let at = remain.find(part)?;
        values.push(&remain[..at]);
        remain = &remain[at + part.len()..];
    }
    values.push(remain);
    Some(values)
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
