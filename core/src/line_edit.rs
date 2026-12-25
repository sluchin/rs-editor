//! ミニバッファの 1 行の入力を編集する, Emacs のキー (`C-a`, `C-k`, `M-d`, `C-y` など). 画面とターミナルで共通.

use crate::kill_ring::KillRing;
use crate::word::forward_word;

/// 直前の編集. 続けて切った文字はまとめ, `M-y` は `C-y` の後だけ効く.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "start", rename_all = "kebab-case")]
pub enum LastEdit {
    /// ほかの操作.
    #[default]
    Other,
    /// 切った.
    Kill,
    /// 貼った (値は, 貼った文字の始めの位置).
    Yank(usize),
}

/// 1 行の入力. 位置は文字で数える.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// 入力した文字.
    pub text: String,
    /// カーソルの位置.
    pub cursor: usize,
    /// 直前の編集.
    pub last: LastEdit,
}

/// 編集の結果.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    /// 編集の後の入力.
    pub line: Line,
    /// 切ったときの, kill-ring の先頭 (画面がクリップボードに書く).
    pub killed: Option<String>,
}

/// キーが行の編集なら, 編集して返します.
///
/// # Arguments
///
/// * `key` - キー (Emacs の書き方).
/// * `line` - 今の入力.
/// * `kill_ring` - 切った文字を入れ, 貼る文字を取り出す kill-ring.
///
/// # Returns
///
/// 行の編集のキーでなければ `None`.
pub fn line_edit(key: &str, line: &Line, kill_ring: &mut KillRing) -> Option<Edited> {
    let mut chars: Vec<char> = line.text.chars().collect();
    let len = chars.len();
    let mut cursor = line.cursor.min(len);
    let mut last = LastEdit::Other;
    let mut killed = None;
    // 切る範囲 (始め, 終わり, 後ろ向きか)
    let mut kill = None;
    let word = |chars: &[char], n| forward_word(chars, cursor, n, 0, len);
    match key {
        "C-a" | "<home>" => cursor = 0,
        "C-e" | "<end>" => cursor = len,
        "C-b" | "<left>" => cursor = cursor.saturating_sub(1),
        "C-f" | "<right>" => cursor = (cursor + 1).min(len),
        "M-b" => cursor = word(&chars, -1),
        "M-f" => cursor = word(&chars, 1),
        "C-d" | "<delete>" => {
            if cursor < len {
                chars.remove(cursor);
            }
        }
        "C-k" => kill = Some((cursor, len, false)),
        "M-d" => kill = Some((cursor, word(&chars, 1), false)),
        "M-DEL" => kill = Some((word(&chars, -1), cursor, true)),
        "C-y" => {
            if let Ok(text) = kill_ring.current_kill(0, false) {
                last = LastEdit::Yank(cursor);
                let inserted: Vec<char> = text.chars().collect();
                chars.splice(cursor..cursor, inserted.iter().copied());
                cursor += inserted.len();
            }
        }
        "M-y" => {
            if let LastEdit::Yank(start) = line.last {
                if let Ok(text) = kill_ring.current_kill(1, false) {
                    let start = start.min(cursor);
                    let inserted: Vec<char> = text.chars().collect();
                    chars.splice(start..cursor, inserted.iter().copied());
                    cursor = start + inserted.len();
                    last = LastEdit::Yank(start);
                }
            }
        }
        _ => return None,
    }
    if let Some((start, end, backward)) = kill {
        let text: String = chars.drain(start..end).collect();
        cursor = start;
        last = LastEdit::Kill;
        if !text.is_empty() {
            if line.last == LastEdit::Kill {
                kill_ring.kill_append(&text, backward);
            } else {
                kill_ring.kill_new(&text, false);
            }
            killed = kill_ring.head().map(str::to_string);
        }
    }
    Some(Edited {
        line: Line {
            text: chars.into_iter().collect(),
            cursor,
            last,
        },
        killed,
    })
}
