//! 括弧の強調 (Emacs の `show-paren-mode` の `show-paren--default`). カーソルの前の閉じる括弧か, 後ろの
//! 開く括弧と, 対になる括弧を探します. 対が無いか, 括弧の種類が違えば, 合わない印にします.

use crate::buffer::Buffer;
use crate::syntax::{Class, Source};

/// 強調する括弧.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShowParen {
    /// カーソルの所の括弧の位置.
    pub here: usize,
    /// 対になる括弧の位置 (無ければ `None`).
    pub there: Option<usize>,
    /// 対が無いか, 括弧の種類が違えば `true`.
    pub mismatch: bool,
}

/// 開く括弧と, 対になる閉じる括弧.
const PAIRS: &[(char, char)] = &[('(', ')'), ('[', ']'), ('{', '}')];

/// 位置の文字が, `class` の括弧で, `\` で始まる文字でなければ `true` (Emacs の `show-paren--categorize-paren`).
fn paren_at(source: &Source, pos: usize, class: Class) -> bool {
    let (min, max) = source.range();
    if pos < min || pos >= max || source.class_of(pos) != class {
        return false;
    }
    let escapes = (min..pos)
        .rev()
        .take_while(|&p| source.class_of(p) == Class::Escape)
        .count();
    escapes % 2 == 0
}

/// 2 つの括弧が, 対になる種類か (知らない括弧は, 対とする).
fn matching(open: char, close: char) -> bool {
    PAIRS
        .iter()
        .find(|(o, _)| *o == open)
        .is_none_or(|(_, c)| *c == close)
}

/// カーソルの近くの括弧と, 対になる括弧を返します. 前の閉じる括弧を先に見ます.
///
/// # Returns
///
/// 強調する括弧. カーソルの前後に括弧が無ければ `None`.
pub fn show_paren(buffer: &Buffer) -> Option<ShowParen> {
    let point = buffer.point();
    let paren = |c: Option<char>| c.is_some_and(|c| "()[]{}".contains(c));
    // 括弧でなければ, 本文を読まない
    if !paren(buffer.char_before(point)) && !paren(buffer.char_after(point)) {
        return None;
    }
    let source = Source::from_buffer(buffer, buffer.dialect());
    let (dir, here) = if point > 0 && paren_at(&source, point - 1, Class::Close) {
        (-1, point - 1)
    } else if paren_at(&source, point, Class::Open) {
        (1, point)
    } else {
        return None;
    };
    let there = match source.scan_lists(point, dir, 0, true) {
        Ok(Some(pos)) if dir < 0 => pos,
        Ok(Some(pos)) => pos - 1,
        _ => {
            return Some(ShowParen {
                here,
                there: None,
                mismatch: true,
            })
        }
    };
    let (open, close) = (here.min(there), here.max(there));
    Some(ShowParen {
        here,
        there: Some(there),
        // どちらも, 本文の中の括弧の位置
        mismatch: !matching(
            source.char_at(open).unwrap_or_default(),
            source.char_at(close).unwrap_or_default(),
        ),
    })
}
