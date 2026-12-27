//! 綴りの確認 (`ispell`, `flyspell`) のための, 語の切り出しと, 確かめた語の表.
//!
//! 語が正しいかは, 外のプログラム (`aspell` など) が決めます. 動かすのは Lisp (`lisp/ispell.scm`) で,
//! ここは, 結果を覚えて, 本文の誤りの範囲を返します.

use std::collections::HashMap;

/// 確かめた語の表.
#[derive(Debug, Clone, Default)]
pub struct SpellTable {
    /// 語と, 正しいか.
    words: HashMap<String, bool>,
    /// 表を変えた回数 (覚えた範囲が古いかを見る).
    generation: u64,
}

impl SpellTable {
    /// 語を, 正しい (`correct`) か, 誤りとして覚えます.
    pub fn record(&mut self, words: impl IntoIterator<Item = String>, correct: bool) {
        self.words
            .extend(words.into_iter().map(|word| (word, correct)));
        self.generation += 1;
    }

    /// 全て忘れます (辞書を変えたとき).
    pub fn clear(&mut self) {
        self.words.clear();
        self.generation += 1;
    }

    /// 語が正しいか. 確かめていなければ `None`.
    pub fn status(&self, word: &str) -> Option<bool> {
        self.words.get(word).copied()
    }

    /// 表を変えた回数.
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// 本文の中の語.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellWord {
    /// 始まり (文字の位置).
    pub from: usize,
    /// 終わり (この位置の文字は含まない).
    pub to: usize,
    /// 語 (`’` は `'` に直す).
    pub text: String,
}

/// 綴りを確かめる語の文字か. 漢字, 仮名, ハングルなど, 綴りの辞書の無い文字は除く.
pub fn is_spell_letter(c: char) -> bool {
    c.is_alphabetic() && c < '\u{2e80}'
}

/// 語の中にあれば, 語の文字とする記号か (`don't`).
pub fn is_spell_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}')
}

/// 語を, 前から順に取り出します. 1 文字の語は除きます.
///
/// # Arguments
///
/// * `chars` - 本文.
/// * `offset` - 本文の始めの位置 (返す位置に足す).
pub fn spell_words(chars: impl IntoIterator<Item = char>, offset: usize) -> Vec<SpellWord> {
    let mut words = Vec::new();
    let mut text = String::new();
    let mut from = offset;
    let mut to = offset;
    // 語のあとの記号は, 次も語の文字なら, 語に入れる
    let mut apostrophe = false;
    for (pos, c) in (offset..).zip(chars.into_iter().chain([' '])) {
        if is_spell_letter(c) {
            if text.is_empty() {
                from = pos;
            } else if apostrophe {
                text.push('\'');
            }
            apostrophe = false;
            text.push(c);
            to = pos + 1;
        } else if is_spell_apostrophe(c) && !text.is_empty() && !apostrophe {
            apostrophe = true;
        } else {
            let text = std::mem::take(&mut text);
            apostrophe = false;
            if to > from + 1 && !text.is_empty() {
                words.push(SpellWord { from, to, text });
            }
        }
    }
    words
}
