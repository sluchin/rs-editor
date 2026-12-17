//! `po/*.po` を, 実行ファイルに埋め込む `.mo` (gettext のバイナリ形式) に変えるビルドスクリプト.
//!
//! 翻訳の無い項目と, `fuzzy` (元の文が変わった) の項目は, `.mo` に入れません.
//! GNU の `msgfmt` は使わず, 純 Rust の `polib` で変えるので, どの OS でも, 追加の道具が要りません.

use std::path::{Path, PathBuf};

use polib::po_file::{self, POParseOptions};

/// 埋め込む言語 (`po/<言語>.po`). `src/scheme/po.rs` の `LANGUAGES` と同じ並びにする.
const LANGUAGES: &[&str] = &["ja"];

/// `.po` を読んで, 翻訳のある項目だけを `.mo` に書きます.
///
/// # Arguments
///
/// * `input` - `.po` のパス.
/// * `output` - 書き込む `.mo` のパス.
///
/// # Panics
///
/// 読み込みか書き込みに失敗したとき (ビルドを止める).
fn compile(input: &Path, output: &Path) {
    let options = POParseOptions {
        message_body_only: true,
        translated_only: true,
        unsafe_utf8_decode: false,
    };
    let mut catalog = po_file::parse_with_option(input, &options)
        .unwrap_or_else(|e| panic!("{}: {e}", input.display()));
    let fuzzy: Vec<(Option<String>, String)> = catalog
        .messages()
        .filter(|message| message.is_fuzzy())
        .map(|message| {
            (
                message.msgctxt().map(str::to_string),
                message.msgid().to_string(),
            )
        })
        .collect();
    for (context, id) in &fuzzy {
        catalog.delete_message(context.as_deref(), id, None);
    }
    polib::mo_file::write(&catalog, output).unwrap_or_else(|e| panic!("{}: {e}", output.display()));
}

/// 値を埋め込む文 (`%s` を含む 1 行のメッセージ) の一覧を書きます.
///
/// 1 行が 1 件で, 元の書式と訳の書式を, 制御文字 `\u{1}` で区切ります.
/// 失敗の文は, 値を埋め込んだ後の文しか分からないので, 実行時に, この一覧の形と照らして訳します.
///
/// # Arguments
///
/// * `input` - `.po` のパス.
/// * `output` - 書き込む一覧のパス.
///
/// # Panics
///
/// 読み込みか書き込みに失敗したとき (ビルドを止める).
fn write_templates(input: &Path, output: &Path) {
    let options = POParseOptions {
        message_body_only: true,
        translated_only: true,
        unsafe_utf8_decode: false,
    };
    let catalog = po_file::parse_with_option(input, &options)
        .unwrap_or_else(|e| panic!("{}: {e}", input.display()));
    let mut text = String::new();
    for message in catalog.messages() {
        let (id, translated) = (message.msgid(), message.msgstr().unwrap_or(""));
        let plain = message.msgctxt().is_none() && !message.is_fuzzy() && !message.is_plural();
        if plain
            && id.contains("%s")
            && !id.contains(['\n', '\u{1}'])
            && !translated.contains(['\n', '\u{1}'])
        {
            text.push_str(&format!("{id}\u{1}{translated}\n"));
        }
    }
    std::fs::write(output, text).unwrap_or_else(|e| panic!("{}: {e}", output.display()));
}

fn main() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let po_dir = Path::new("../po");
    println!("cargo:rerun-if-changed=../po");
    println!("cargo:rerun-if-changed=build.rs");
    for language in LANGUAGES {
        compile(
            &po_dir.join(format!("{language}.po")),
            &out.join(format!("{language}.mo")),
        );
        write_templates(
            &po_dir.join(format!("{language}.po")),
            &out.join(format!("{language}.fmt")),
        );
    }
}
