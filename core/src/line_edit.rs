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

/// 行の編集が, キーからキーへ持ち越す状態.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LineState {
    /// 直前の編集.
    pub last: LastEdit,
    /// マークの位置 (`C-SPC`).
    pub mark: Option<usize>,
    /// 戻せる入力とカーソル (`C-/`. 新しいものが後ろ).
    pub undo: Vec<(String, usize)>,
    /// 最後の編集の後の入力とカーソル (今の入力と違えば, その間に打った文字がある).
    pub seen: Option<(String, usize)>,
    /// 打っている前置引数 (`C-u` は `u`, ほかは `-` と数字. 無ければ空).
    pub prefix: String,
}

impl LineState {
    /// 入力を始めるときの状態.
    pub fn starting(text: &str) -> Self {
        LineState {
            seen: Some((text.to_string(), text.chars().count())),
            ..LineState::default()
        }
    }
}

/// 1 行の入力. 位置は文字で数える.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// 入力した文字.
    pub text: String,
    /// カーソルの位置.
    pub cursor: usize,
    /// 持ち越す状態.
    pub state: LineState,
}

/// 編集の結果.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    /// 編集の後の入力.
    pub line: Line,
    /// 切ったか写したときの, kill-ring の先頭 (画面がクリップボードに書く).
    pub killed: Option<String>,
}

/// キーが前置引数の続きなら, 足した後の前置引数を返します.
fn prefix_key(key: &str, prefix: &str) -> Option<String> {
    if key == "C-u" {
        return Some(format!("{prefix}u"));
    }
    // `M-5`, `C-5` は前置引数を始め, 数字だけは, 打っている前置引数に足す
    let meta = key.strip_prefix("M-").or_else(|| key.strip_prefix("C-"));
    let digit = meta.unwrap_or(key);
    let started = meta.is_some() || !prefix.is_empty();
    let mut chars = digit.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if started && c.is_ascii_digit() => Some(format!("{prefix}{c}")),
        (Some('-'), None) if started && prefix.chars().all(|c| c == 'u') => {
            Some(format!("{prefix}-"))
        }
        _ => None,
    }
}

/// 前置引数の数 (無ければ 1).
fn prefix_value(prefix: &str) -> i64 {
    let negative = prefix.contains('-');
    let digits: String = prefix.chars().filter(char::is_ascii_digit).collect();
    let magnitude = match digits.parse::<i64>() {
        // 長すぎる数は, 打ち間違いとみなして抑える
        Ok(n) => n.min(10_000),
        Err(_) if !digits.is_empty() => 10_000,
        Err(_) if negative => 1,
        Err(_) => 4i64.pow(prefix.len().min(6) as u32),
    };
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

/// キーが行の編集なら, 編集して返します. 前置引数があれば, 文字のキーも受けて, その数だけ入れます.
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
    let mut state = line.state.clone();
    // 前の編集の後に打った文字は, まとめて 1 回で戻す
    if let Some((text, at)) = state.seen.take() {
        if text != line.text {
            state.undo.push((text, at));
        }
    }
    if let Some(prefix) = prefix_key(key, &state.prefix) {
        state.prefix = prefix;
        state.seen = Some((line.text.clone(), cursor));
        return Some(Edited {
            line: Line {
                text: line.text.clone(),
                cursor,
                state,
            },
            killed: None,
        });
    }
    let prefixed = !state.prefix.is_empty();
    let n = prefix_value(&std::mem::take(&mut state.prefix));
    let mut last = LastEdit::Other;
    let mut killed = None;
    let mut undone = false;
    // 切る範囲 (始め, 終わり, 後ろ向きか)
    let mut kill = None;
    let word = |chars: &[char], n: i64| forward_word(chars, cursor, n as _, 0, len);
    let moved = |n: i64| (cursor as i64 + n).clamp(0, len as i64) as usize;
    // カーソルから `to` までの範囲
    let span = |to: usize| (cursor.min(to), cursor.max(to), to < cursor);
    match key {
        "C-a" | "<home>" => cursor = 0,
        "C-e" | "<end>" => cursor = len,
        "C-b" | "<left>" => cursor = moved(-n),
        "C-f" | "<right>" => cursor = moved(n),
        "M-b" => cursor = word(&chars, -n),
        "M-f" => cursor = word(&chars, n),
        "C-d" | "<delete>" => {
            let (start, end, _) = span(moved(n));
            chars.drain(start..end);
            cursor = start;
        }
        "DEL" => {
            let (start, end, _) = span(moved(-n));
            chars.drain(start..end);
            cursor = start;
        }
        "C-k" => kill = Some(span(if prefixed && n <= 0 { 0 } else { len })),
        "M-d" => kill = Some(span(word(&chars, n))),
        "M-DEL" => kill = Some(span(word(&chars, -n))),
        "C-SPC" | "C-@" => state.mark = Some(cursor),
        "C-w" => {
            if let Some(mark) = state.mark {
                kill = Some(span(mark.min(len)));
            }
        }
        "M-w" => {
            if let Some(mark) = state.mark {
                let (start, end, _) = span(mark.min(len));
                if start < end {
                    kill_ring.kill_new(&chars[start..end].iter().collect::<String>(), false);
                    killed = kill_ring.head().map(str::to_string);
                }
            }
        }
        "C-t" => {
            // 行の終わりでは, 前の 2 文字を入れ替える
            if len >= 2 && cursor > 0 {
                let at = cursor.min(len - 1);
                chars.swap(at - 1, at);
                cursor = at + 1;
            }
        }
        "C-/" | "C-_" => {
            if let Some((text, at)) = state.undo.pop() {
                chars = text.chars().collect();
                cursor = at;
                undone = true;
            }
        }
        "C-y" => {
            if let Ok(text) = kill_ring.current_kill(0, false) {
                last = LastEdit::Yank(cursor);
                let inserted: Vec<char> = text.chars().collect();
                chars.splice(cursor..cursor, inserted.iter().copied());
                cursor += inserted.len();
            }
        }
        "M-y" => {
            if let LastEdit::Yank(start) = line.state.last {
                if let Ok(text) = kill_ring.current_kill(1, false) {
                    let start = start.min(cursor);
                    let inserted: Vec<char> = text.chars().collect();
                    chars.splice(start..cursor, inserted.iter().copied());
                    cursor = start + inserted.len();
                    last = LastEdit::Yank(start);
                }
            }
        }
        other => {
            // 前置引数のある文字は, その数だけ入れる
            let typed = if other == "SPC" { " " } else { other };
            let mut typed = typed.chars();
            match (typed.next(), typed.next()) {
                (Some(c), None) if prefixed => {
                    let copies = vec![c; n.max(0) as usize];
                    chars.splice(cursor..cursor, copies.iter().copied());
                    cursor += copies.len();
                }
                _ => return None,
            }
        }
    }
    if let Some((start, end, backward)) = kill {
        let text: String = chars.drain(start..end).collect();
        cursor = start;
        last = LastEdit::Kill;
        if !text.is_empty() {
            if line.state.last == LastEdit::Kill {
                kill_ring.kill_append(&text, backward);
            } else {
                kill_ring.kill_new(&text, false);
            }
            killed = kill_ring.head().map(str::to_string);
        }
    }
    let text: String = chars.into_iter().collect();
    if !undone && text != line.text {
        state.undo.push((line.text.clone(), line.cursor.min(len)));
    }
    state.last = last;
    state.seen = Some((text.clone(), cursor));
    Some(Edited {
        line: Line {
            text,
            cursor,
            state,
        },
        killed,
    })
}

/// 補完の候補のウィンドウを閉じる Lisp (Lisp の側が読み込まれていない評価器では, 何もしない).
pub const COMPLETIONS_HIDE: &str = "(if (fboundp 'completion--list-hide) (completion--list-hide))";

/// 文字列を, Lisp の文字列の書き方にします.
pub fn lisp_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 補完の候補を `*Completions*` に出す (空なら閉じる) Lisp.
///
/// # Arguments
///
/// * `items` - 候補.
/// * `selected` - 選んでいる候補の位置.
/// * `width` - ウィンドウの幅 (文字の数).
pub fn completions_code(items: &[String], selected: Option<usize>, width: usize) -> String {
    if items.is_empty() {
        return COMPLETIONS_HIDE.to_string();
    }
    let list: Vec<String> = items.iter().map(|item| lisp_string(item)).collect();
    let selected = selected.map_or(-1, |n| n as i64);
    format!(
        "(if (fboundp 'completion--list-show) (completion--list-show '({}) {selected} {width}))",
        list.join(" ")
    )
}

/// ファイル名の入力の, `//` と `/~` より前を捨てます (Emacs の `substitute-in-file-name` と同じ.
/// 既定のディレクトリの後ろに `~/` や `/` から打ち始めたとき).
pub fn substitute_file_name(input: &str) -> &str {
    let mut start = 0;
    for (i, pair) in input.as_bytes().windows(2).enumerate() {
        if pair == b"//" || pair == b"/~" {
            start = i + 1;
        }
    }
    &input[start..]
}
