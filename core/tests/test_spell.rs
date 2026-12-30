//! 綴りの確認の語の切り出しと, 語の表 (`spell`) のテスト.

use rseditor_core::buffer::Buffer;
use rseditor_core::editor::Editor;
use rseditor_core::frame::FrameBuilder;
use rseditor_core::spell::{spell_words, SpellTable};
use rseditor_core::syntax::Dialect;

fn words(text: &str) -> Vec<(usize, usize, String)> {
    spell_words(text.chars(), 0)
        .into_iter()
        .map(|word| (word.from, word.to, word.text))
        .collect()
}

#[test]
fn test_spell_words_splits_the_text() {
    let word = |from, to, text: &str| (from, to, text.to_string());
    assert_eq!(
        words("a don't isn’t 'quoted' Café"),
        [
            word(2, 7, "don't"),
            word(8, 13, "isn't"),
            word(15, 21, "quoted"),
            word(23, 27, "Café")
        ]
    );
    // 漢字と仮名は, 語にしない
    assert_eq!(words("これはEmacsです"), [word(3, 8, "Emacs")]);
    assert_eq!(words("rock''n x' "), [word(0, 4, "rock")]);
    assert!(words("").is_empty());
}

#[test]
fn test_spell_table_records_and_forgets() {
    let mut table = SpellTable::default();
    table.record(["good".to_string()], true);
    table.record(["baad".to_string()], false);
    assert_eq!(table.status("good"), Some(true));
    assert_eq!(table.status("baad"), Some(false));
    assert_eq!(table.status("other"), None);
    let before = table.generation();
    table.clear();
    assert_eq!(table.status("good"), None);
    assert_ne!(table.generation(), before);
}

#[test]
fn test_buffer_words_and_misspellings() {
    let mut buffer = Buffer::with_text("a", "one baad\n(baad \"baad\") ; baad\n");
    let places = |list: Vec<rseditor_core::spell::SpellWord>| {
        list.iter().map(|w| (w.from, w.to)).collect::<Vec<_>>()
    };
    // 端にかかる語は除く
    assert_eq!(places(buffer.spell_words(1, 8, false)), [(4, 8)]);
    assert_eq!(places(buffer.spell_words(0, 7, false)), [(0, 3)]);
    let mut table = SpellTable::default();
    table.record(["baad".to_string()], false);
    assert!(buffer.misspellings(&table).is_empty());
    buffer.set_minor_mode("flyspell", true);
    assert_eq!(buffer.misspellings(&table).len(), 4);
    // 注釈と文字列の中だけ
    buffer.set_dialect(Dialect::Scheme);
    buffer.set_minor_mode("flyspell-prog", true);
    assert_eq!(*buffer.misspellings(&table), [(16, 20), (25, 29)]);
    assert_eq!(*buffer.misspellings(&table), [(16, 20), (25, 29)]);
    table.record(["baad".to_string()], true);
    assert!(buffer.misspellings(&table).is_empty());
}

#[test]
fn test_frame_underlines_the_misspelled_words() {
    let mut editor = Editor::new();
    let buffer = editor.current_buffer_mut();
    buffer.insert("😀 baad");
    buffer.set_minor_mode("flyspell", true);
    editor.spelling.record(["baad".to_string()], false);
    let mut frames = FrameBuilder::new();
    let words = |frames: &mut FrameBuilder, editor: &mut Editor| {
        frames.build(editor, "").windows[0].rows[0]
            .underline
            .clone()
    };
    // 位置は, 見えている行の文字の位置
    assert_eq!(words(&mut frames, &mut editor), [(2, 6)]);
    editor.current_buffer_mut().insert_at(0, "a ").unwrap();
    assert_eq!(words(&mut frames, &mut editor), [(4, 8)]);
}
