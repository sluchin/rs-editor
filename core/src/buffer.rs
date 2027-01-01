//! バッファ: 本文 (rope), カーソル (point), マーク, 元に戻す履歴 (undo).
//!
//! Emacs の C の関数に当たるもの (`insert`, `delete-region`, `forward-line`, `current-column` など) を持ちます.
//! 位置は 0 から数える文字の位置です (Lisp の位置は 1 から数えるので, Lisp との間で 1 を足し引きします).
//! 画面 (Tauri) にもターミナルにも頼らないので, どちらからも同じように使えます.

use crate::error::Error;
use crate::scheme::value::Value;
use crate::spell::{spell_words, SpellTable, SpellWord};
use ropey::Rope;
use std::collections::BTreeSet;

use crate::scheme::builtins::char_width;
use crate::syntax::Dialect;

/// 括弧ごとの合った範囲 (文字の位置). 合わなかった括弧は `None`.
pub type Groups = Vec<Option<(usize, usize)>>;

/// タブの幅 (Emacs の `tab-width` の始めの値).
pub const TAB_WIDTH: usize = 8;

/// マークの履歴 (Emacs の `mark-ring`) の長さの上限 (Emacs の `mark-ring-max`).
pub const MARK_RING_MAX: usize = 16;

/// 探すための文字列を, 探さずに書き換えてよい回数 (1 つの置き換えは, 消すのと入れるのの 2 回).
const HAYSTACK_EDITS: usize = 4;

/// 元に戻す履歴の 1 つ (Emacs の `buffer-undo-list` の要素に当たる).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoEntry {
    /// 本文を入れた (始めの位置と長さ). 続けて入れたものは 1 つにまとめる.
    Insert {
        /// 始めの位置.
        pos: usize,
        /// 入れた文字の数.
        len: usize,
    },
    /// 本文を消した.
    Delete {
        /// 消した所の位置.
        pos: usize,
        /// 消した文字.
        text: String,
        /// 消す前のカーソルが, 消した所の終わりにあったか (元に戻すと, カーソルをそこへ置く).
        point_at_end: bool,
    },
    /// 元に戻したときに, カーソルを置く位置 (Emacs の履歴の, 位置だけの要素).
    /// 区切りの直後の変更の前に, カーソルが変更の所になかったとき, 前の区切りでのカーソルを覚える.
    Point(usize),
    /// まとまりの区切り (Emacs の `nil`. 元に戻すのは, 区切りまでを 1 回とする).
    Boundary,
}

/// 書き換えられない文字の範囲 (Emacs のテキストプロパティ `read-only`. 0 から数え, 終わりは含まない).
#[derive(Debug, Clone, Copy)]
struct ReadOnlyRange {
    from: usize,
    to: usize,
    /// 前の端での挿入も断るか (Emacs の `front-sticky`).
    front_sticky: bool,
    /// 後ろの端での挿入を断るか (Emacs の既定. `rear-nonsticky` なら偽).
    rear_sticky: bool,
}

/// バッファ.
#[derive(Debug, Clone)]
pub struct Buffer {
    /// バッファの名前.
    name: String,
    /// 最後にウィンドウに出した時刻 (Emacs の `buffer-display-time`. 出したことが無ければ `None`).
    display_time: Option<std::time::SystemTime>,
    /// 本文.
    pub(crate) text: Rope,
    /// カーソルの位置.
    pub(crate) point: usize,
    /// マークの位置 (無ければ `None`).
    mark: Option<usize>,
    /// マークを使うか (Emacs の `mark-active`).
    mark_active: bool,
    /// 領域を矩形として扱うか (Emacs の `rectangle-mark-mode`. マークを使わなくなると, 偽に戻る).
    rectangle_mark: bool,
    /// 行の印 `=>` を出す位置 (Emacs の `overlay-arrow-position`).
    overlay_arrow: Option<usize>,
    /// モードラインに足す文字 (`which-function-mode` の関数の名前).
    mode_line_info: String,
    /// 派生したメジャーモード (`define-derived-mode`) の名前と, モードラインに出す名前.
    derived_mode: Option<(String, String)>,
    /// モードラインに出す版管理の状態 (`Git-main` など. Emacs の `vc-mode`).
    vc_mode: String,
    /// 目印を付けた行の位置 (`bm-toggle`. 行の始めの位置. 本文を書き換えると追う).
    line_marks: Vec<usize>,
    /// 最後のコミットから変わった所 (`diff-hl-mode`. 本文を書き換えると追う).
    line_changes: Vec<LineChange>,
    /// `line_changes` を決めたときの, 本文の版と鍵 (Lisp が, 決め直すかを見る).
    line_changes_key: Option<(u64, String)>,
    /// 文字の大きさの段 (Emacs の `text-scale-mode-amount`. 0 は元の大きさ).
    text_scale: i32,
    /// 探すために 1 本の文字列にした本文と, その後に書き換えた回数 (探すたびに写さない. [`Buffer::take_haystack`]).
    haystack: Option<(String, usize)>,
    /// 範囲に付けた色 (始め, 終わり, face. `set-range-faces`). 書き換えに合わせて動く.
    range_faces: Vec<(usize, usize, String)>,
    /// バッファだけで入れている副モード (`visual-line`, `overwrite` など).
    minor_modes: BTreeSet<String>,
    /// このバッファだけの出し方の設定.
    local_display: crate::view::LocalDisplay,
    /// マークの履歴 (新しいものが先).
    mark_ring: Vec<usize>,
    /// 書き換えたか.
    modified: bool,
    /// ファイルのパス (ファイルを訪れていなければ `None`).
    file: Option<String>,
    /// 元に戻す履歴 (古いものが先).
    undo: Vec<UndoEntry>,
    /// 最後に合った所 (全体と, 括弧ごと. Emacs の `match-data`). 位置は文字の位置.
    pub(crate) match_data: Vec<Option<(usize, usize)>>,
    /// `match_data` を決めた順番 (全体で増える番号. `Editor::latest_match` が, 一番新しいものを選ぶ).
    pub(crate) match_seq: u64,
    /// 構文の方言 (メジャーモードに当たる).
    dialect: Dialect,
    /// `major-mode` の名前 (方言だけでは決まらないモード: text-mode など). 無ければ方言から決める.
    pub(crate) mode_name: Option<String>,
    /// マーカー (位置を覚えておいて, 本文を書き換えると, 位置を追う. 解いたものは `None`).
    markers: Vec<Option<usize>>,
    /// 最後の区切りを入れたときのカーソル (Emacs の `point_before_last_command_or_undo`).
    point_at_boundary: Option<usize>,
    /// コマンドの終わりにマークを外すよう頼まれているか (Emacs の変数 `deactivate-mark`. 本文を書き換えると, 真になる).
    deactivate_requested: bool,
    /// 強調する正規表現 (Emacs の `highlight-regexp`).
    highlights: Vec<Highlight>,
    /// isearch の今の一致の範囲 (文字の位置). 強調の番号は, `highlights` の次.
    current_match: Option<(usize, usize)>,
    /// 本文に重ねて出す画像 (決めたときの本文の版と, (始まりの位置, 行の数, ファイル)).
    images: (u64, Vec<(usize, usize, String)>),
    /// 絞り込んだ範囲 (Emacs の `BEGV` と `ZV`. 絞り込んでいなければ `None`).
    restriction: Option<(usize, usize)>,
    /// `save-restriction` が覚えている絞り込み (解いたものは `None`. 絞り込んでいなかったときは `Some(None)`).
    saved_restrictions: Vec<Option<Option<(usize, usize)>>>,
    /// 読み取り専用か (Emacs の `buffer-read-only`).
    read_only: bool,
    /// 書き換えられない文字の範囲 (Emacs のテキストプロパティ `read-only`. 0 から数え, 終わりは含まない).
    read_only_text: Vec<ReadOnlyRange>,
    /// 見えない文字の範囲 (Emacs のテキストプロパティ `invisible`. 0 から数え, 終わりは含まない. 小さい順で重ならない).
    /// 3 つ目は, 隠した所に `...` を出すか (`outline-flag-region` は出し, テキストプロパティは出さない).
    invisible: Vec<(usize, usize, bool)>,
    /// 本文を書き換えずに, 表示だけを置き換える範囲 (1 行の中. 始め, 終わり, 出す文字. 小さい順).
    previews: Vec<(usize, usize, String)>,
    /// 行を変えるまで効かない, 書き換えられない範囲 (Emacs の wdired は, 変更の前に呼ぶ `before-change-functions` で,
    /// その行の保護を付けるので, 行の最初の変更だけは通る).
    read_only_lazy: Vec<ReadOnlyRange>,
    /// 書き換えられない文字も書き換えるか (Emacs の変数 `inhibit-read-only`).
    inhibit_text_read_only: bool,
    /// バッファだけのキー (Emacs の `local-set-key`. キーの並び (`C-c C-c`) と, コマンドの名前).
    local_keys: Vec<(String, String)>,
    /// dired のディレクトリ (Lisp の `set-buffer-directory`. dired でなければ `None`).
    directory: Option<String>,
    /// Lisp で決めた `default-directory` (`setq` と `cd`).
    default_directory: Option<String>,
    /// 作ったときに, 今のバッファから受け継いだディレクトリ (ファイルも dired も無いときに使う).
    inherited_directory: Option<String>,
    /// 本文の版 (書き換えるたびに増える).
    version: u64,
    /// 訪れてから, 保存の前のファイルをバックアップ (`名前~`) に残したか.
    backed_up: bool,
    /// 最後に自動保存した本文の版.
    auto_saved_version: u64,
    /// 訪れたとき, または最後に保存したときの, ファイルの更新時刻 (Emacs の `visited-file-modtime`. 無ければ `None`).
    visited_modtime: Option<std::time::SystemTime>,
    /// 外で書き換わったファイルを, 書き換えてよいと答えたか (保存, 読み直し, 訪れ直しで偽に戻る).
    supersession_ok: bool,
    /// 訪れているファイルの錠 (持っていなければ `None`).
    lock: std::cell::RefCell<Option<std::sync::Arc<crate::filelock::FileLock>>>,
    /// ほかのプロセスの錠があっても, 書き換えてよいと答えたか (保存, 読み直しで偽に戻る).
    lock_ignored: bool,
    /// 字句の範囲の覚え (本文の版, 言語, 結果). 本文を書き換えると, 版が変わって使わなくなる.
    token_cache: std::cell::RefCell<Option<TokenCache>>,
    /// 字句を読み直すべき, 一番手前の位置 (文字の位置. 読み直した後は, 本文の長さにする).
    token_dirty_from: std::cell::Cell<usize>,
    /// 前に字句を読んでから書き換えた範囲 (今の本文の, 始まりと終わりの文字の位置) と, 本文の長さの差.
    token_edit: std::cell::Cell<Option<(usize, usize, isize)>>,
    /// ウィンドウ (フレームの名前と, ウィンドウの番号) ごとの, 見えている範囲 (文字の位置).
    shown: std::cell::RefCell<std::collections::HashMap<(String, usize), (usize, usize)>>,
    /// 言語の字句の代わりの色 (`M-x term` の端末の色).
    faces: Option<std::sync::Arc<Vec<crate::highlight::Span>>>,
    /// 誤りの語の範囲の覚え.
    spell_cache: std::cell::RefCell<Option<SpellCache>>,
}

/// 誤りの語の範囲の覚え (本文の版, 語の表を変えた回数, 注釈と文字列だけか, 結果).
type SpellCache = (u64, u64, bool, std::sync::Arc<Vec<(usize, usize)>>);

/// 字句の範囲の覚え.
#[derive(Debug, Clone)]
struct TokenCache {
    /// 本文の版.
    version: u64,
    /// 言語.
    language: crate::highlight::Language,
    /// 正規表現の規則を当てた範囲 (`None` は, 本文の全体).
    ranges: Option<Vec<(usize, usize)>>,
    /// 結果.
    spans: std::sync::Arc<Vec<crate::highlight::Span>>,
    /// 増分で再解析するための状態.
    incremental: crate::highlight::Incremental,
    /// 規則を当てた範囲と, その色 (範囲を絞ったとき. 始まりの順で, 重ならない). 見えなくなった範囲も,
    /// 書き換えに合わせてずらして残す (Emacs が, 一度付けた色を文字と一緒に動かすのと同じ).
    painted: Vec<Painted>,
}

/// 規則を当てた範囲と, その色.
#[derive(Debug, Clone)]
struct Painted {
    /// 始まり (文字の位置. 行の始まり).
    from: usize,
    /// 終わり (文字の位置. 行の始まりか, 本文の終わり).
    to: usize,
    /// 範囲の中の字句.
    spans: Vec<crate::highlight::Span>,
}

/// 見えている範囲の前と後ろに足して, 規則を当てる行の数 (範囲の端にかかる, 改行をまたぐ規則を減らすため).
const RULE_MARGIN_LINES: usize = 20;

/// 規則を当てた範囲を, 書き換え (`Buffer::token_edit`. 範囲, 本文の長さの差) に合わせてずらします.
/// 書き換えより前の範囲は, そのまま. 後ろの範囲は, 長さの差だけずらす. 書き換えに触れた範囲は, 捨てる.
fn moved_painted(painted: Vec<Painted>, edit: Option<(usize, usize, isize)>) -> Vec<Painted> {
    let Some((lo, hi, delta)) = edit else {
        return painted;
    };
    let old_hi = hi.saturating_add_signed(-delta);
    let shift = |pos: usize| pos.saturating_add_signed(delta);
    painted
        .into_iter()
        .filter_map(|p| {
            if p.to <= lo {
                Some(p)
            } else if p.from >= old_hi {
                Some(Painted {
                    from: shift(p.from),
                    to: shift(p.to),
                    spans: p
                        .spans
                        .into_iter()
                        .map(|span| crate::highlight::Span {
                            start: shift(span.start),
                            end: shift(span.end),
                            kind: span.kind,
                        })
                        .collect(),
                })
            } else {
                None
            }
        })
        .collect()
}

/// 規則を `ranges` だけに当てた結果 (`spans`. 範囲の外は構文の色だけ) に, 前に規則を当てた範囲 (`painted`. 今回の
/// 範囲と重ならないもの) の色を戻します.
///
/// # Returns
///
/// 字句の範囲と, 規則を当てた範囲 (今回の範囲を足し, 接するものはまとめる).
fn merge_painted(
    spans: Vec<crate::highlight::Span>,
    ranges: &[(usize, usize)],
    painted: Vec<Painted>,
) -> (Vec<crate::highlight::Span>, Vec<Painted>) {
    let kept: Vec<Painted> = painted
        .into_iter()
        .filter(|p| !ranges.iter().any(|&(from, to)| p.from < to && from < p.to))
        .collect();
    // 字句は行をまたがず, 範囲の端は行の始まりなので, 範囲の中の字句だけを入れ替えられる
    let mut out = Vec::with_capacity(spans.len());
    let mut i = 0;
    for p in &kept {
        while i < spans.len() && spans[i].start < p.from {
            out.push(spans[i]);
            i += 1;
        }
        while i < spans.len() && spans[i].start < p.to {
            i += 1;
        }
        out.extend_from_slice(&p.spans);
    }
    out.extend_from_slice(&spans[i..]);
    let fresh = ranges.iter().map(|&(from, to)| {
        let first = out.partition_point(|span| span.start < from);
        let last = out.partition_point(|span| span.start < to);
        Painted {
            from,
            to,
            spans: out[first..last].to_vec(),
        }
    });
    let mut all: Vec<Painted> = kept.into_iter().chain(fresh).collect();
    all.sort_by_key(|p| p.from);
    let mut merged: Vec<Painted> = Vec::new();
    for p in all {
        match merged.last_mut() {
            Some(last) if last.to == p.from => {
                last.to = p.to;
                last.spans.extend(p.spans);
            }
            _ => merged.push(p),
        }
    }
    (out, merged)
}

/// 最後のコミットからの, 行の変わり方.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// 足した行.
    Insert,
    /// 書き換えた行.
    Change,
    /// この行の前の行を消した.
    Delete,
}

impl ChangeKind {
    /// 名前から作ります (知らない名前なら `None`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "insert" => Some(Self::Insert),
            "change" => Some(Self::Change),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }

    /// 名前 (Lisp の記号と, 画面の CSS のクラスに使う).
    pub fn name(self) -> &'static str {
        match self {
            Self::Insert => "insert",
            Self::Change => "change",
            Self::Delete => "delete",
        }
    }
}

/// 最後のコミットから変わった所 (`diff-hl-mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineChange {
    /// 始めの行の位置.
    pub from: usize,
    /// 終わりの行の位置 (この行も含む).
    pub to: usize,
    /// 変わり方.
    pub kind: ChangeKind,
}

/// 強調する正規表現 (Emacs の hi-lock).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    /// 正規表現.
    pub regexp: String,
    /// 色の名前 (face).
    pub face: String,
    /// 強調する括弧の番号 (0 は, 合った所の全て).
    pub group: usize,
    /// 大文字と小文字を区別しないか.
    pub fold: bool,
    /// 正規表現が, Emacs の書き方でなく, 画面の JavaScript と同じ書き方 (Rust の `regex` と同じ) か.
    pub js: bool,
}

impl Buffer {
    /// 空のバッファを作ります.
    ///
    /// # Arguments
    ///
    /// * `name` - バッファの名前.
    pub fn new(name: &str) -> Self {
        Buffer {
            name: name.to_string(),
            display_time: None,
            text: Rope::new(),
            point: 0,
            mark: None,
            mark_active: false,
            rectangle_mark: false,
            overlay_arrow: None,
            mode_line_info: String::new(),
            vc_mode: String::new(),
            derived_mode: None,
            line_marks: Vec::new(),
            line_changes: Vec::new(),
            line_changes_key: None,
            text_scale: 0,
            haystack: None,
            range_faces: Vec::new(),
            minor_modes: BTreeSet::new(),
            local_display: Default::default(),
            mark_ring: Vec::new(),
            modified: false,
            file: None,
            undo: Vec::new(),
            match_data: Vec::new(),
            match_seq: 0,
            dialect: Dialect::Fundamental,
            mode_name: if name == crate::editor::SCRATCH {
                Some("lisp-interaction-mode".to_string())
            } else {
                None
            },
            markers: Vec::new(),
            read_only_text: Vec::new(),
            invisible: Vec::new(),
            previews: Vec::new(),
            read_only_lazy: Vec::new(),
            inhibit_text_read_only: false,
            point_at_boundary: None,
            deactivate_requested: false,
            highlights: Vec::new(),
            current_match: None,
            images: (0, Vec::new()),
            restriction: None,
            saved_restrictions: Vec::new(),
            read_only: false,
            local_keys: Vec::new(),
            directory: None,
            default_directory: None,
            inherited_directory: None,
            version: 0,
            backed_up: false,
            auto_saved_version: 0,
            visited_modtime: None,
            supersession_ok: false,
            lock: std::cell::RefCell::new(None),
            lock_ignored: false,
            token_cache: std::cell::RefCell::new(None),
            token_dirty_from: std::cell::Cell::new(0),
            token_edit: std::cell::Cell::new(None),
            shown: std::cell::RefCell::new(std::collections::HashMap::new()),
            faces: None,
            spell_cache: std::cell::RefCell::new(None),
        }
    }

    /// 最後にウィンドウに出した時刻 (出したことが無ければ `None`).
    pub fn display_time(&self) -> Option<std::time::SystemTime> {
        self.display_time
    }

    /// 今ウィンドウに出したことを覚えます.
    pub fn note_displayed(&mut self) {
        self.display_time = Some(std::time::SystemTime::now());
    }

    /// dired のディレクトリ (dired でなければ `None`).
    pub fn directory(&self) -> Option<&str> {
        self.directory.as_deref()
    }

    /// dired のディレクトリを決めます (Lisp の `set-buffer-directory`).
    pub fn set_directory(&mut self, directory: Option<String>) {
        self.directory = directory;
    }

    /// Emacs の `default-directory`: Lisp で決めた値, dired のディレクトリ, 訪れたファイルのディレクトリ,
    /// 作ったときに受け継いだ値の順に選びます. どれも無ければ `None`. Lisp で決めた値のほかは, `/` で終わります.
    pub fn default_directory(&self) -> Option<String> {
        if let Some(directory) = &self.default_directory {
            return Some(directory.clone());
        }
        let parent = || {
            self.file()
                .and_then(|file| std::path::Path::new(file).parent())
                .map(|parent| parent.to_string_lossy().into_owned())
                .filter(|parent| !parent.is_empty())
        };
        self.directory
            .clone()
            .or_else(parent)
            .map(|dir| format!("{}/", dir.trim_end_matches('/')))
            .or_else(|| self.inherited_directory.clone())
    }

    /// Lisp の `default-directory` を決めます.
    pub fn set_default_directory(&mut self, directory: String) {
        self.default_directory = Some(directory);
    }

    /// 作ったバッファに, 作った側のディレクトリを受け継ぎます.
    pub fn inherit_directory(&mut self, directory: Option<String>) {
        self.inherited_directory = directory;
    }

    /// 本文の版 (書き換えるたびに増える).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// 訪れてから, 保存の前のファイルをバックアップ (`名前~`) に残したか.
    pub fn backed_up(&self) -> bool {
        self.backed_up
    }

    /// バックアップを残したかを決めます.
    pub fn set_backed_up(&mut self, backed_up: bool) {
        self.backed_up = backed_up;
    }

    /// 最後に自動保存した本文の版.
    pub fn auto_saved_version(&self) -> u64 {
        self.auto_saved_version
    }

    /// 訪れたとき, または最後に保存したときの, ファイルの更新時刻.
    pub fn visited_modtime(&self) -> Option<std::time::SystemTime> {
        self.visited_modtime
    }

    /// ファイルの更新時刻を覚えます (`None` なら, 覚えていないことにする).
    pub fn set_visited_modtime(&mut self, modtime: Option<std::time::SystemTime>) {
        self.visited_modtime = modtime;
        self.supersession_ok = false;
    }

    /// 自動保存した本文の版を覚えます.
    pub fn set_auto_saved_version(&mut self, version: u64) {
        self.auto_saved_version = version;
    }

    /// 本文の変更を覚えます (書き換える前に呼ぶ. 位置は文字の位置).
    fn note_change(&mut self, from: usize, to: usize, insert: &str) {
        self.version += 1;
        self.token_dirty_from
            .set(self.token_dirty_from.get().min(from));
        let inserted = insert.chars().count();
        let end = from + inserted;
        let map = |pos: usize| {
            if pos <= from {
                pos
            } else if pos >= to {
                (pos - (to - from)).saturating_add(inserted)
            } else {
                end
            }
        };
        let delta = inserted as isize - (to - from) as isize;
        self.token_edit.set(Some(match self.token_edit.get() {
            None => (from, end, delta),
            Some((lo, hi, old)) => (map(lo).min(from), map(hi).max(end), old + delta),
        }));
    }

    /// 本文を全て読み直したことにします.
    fn note_reload(&mut self) {
        self.version += 1;
        self.token_dirty_from.set(0);
        // 規則を当てた範囲は, 全て捨てる
        self.token_edit.set(Some((0, usize::MAX, 0)));
    }

    /// バッファだけのキー (割り当てた順).
    pub fn local_keys(&self) -> &[(String, String)] {
        &self.local_keys
    }

    /// バッファだけのキーを割り当てます (同じキーは置き換える).
    ///
    /// # Arguments
    ///
    /// * `keys` - キーの並び (Emacs の書き方. `C-c C-c`).
    /// * `command` - コマンドの名前 (空なら, 割り当てを外す).
    pub fn set_local_key(&mut self, keys: &str, command: &str) {
        self.local_keys.retain(|(k, _)| k != keys);
        if !command.is_empty() {
            self.local_keys
                .push((keys.to_string(), command.to_string()));
        }
    }

    /// 強調する正規表現の並び.
    pub fn highlights(&self) -> &[Highlight] {
        &self.highlights
    }

    /// 文字の大きさの段 (0 は元の大きさ).
    pub fn text_scale(&self) -> i32 {
        self.text_scale
    }

    /// 文字の大きさの段を決めます.
    pub fn set_text_scale(&mut self, amount: i32) {
        self.text_scale = amount;
    }

    /// 行の印を出す位置. 本文が短くなって位置が無ければ `None`.
    pub fn overlay_arrow(&self) -> Option<usize> {
        self.overlay_arrow
            .filter(|&pos| pos < self.text.len_chars())
    }

    /// 行の印を出す位置を決めます (`None` なら出さない).
    pub fn set_overlay_arrow(&mut self, pos: Option<usize>) {
        self.overlay_arrow = pos;
    }

    /// モードラインに足す文字.
    pub fn mode_line_info(&self) -> &str {
        &self.mode_line_info
    }

    /// モードラインに足す文字を決めます.
    pub fn set_mode_line_info(&mut self, text: &str) {
        self.mode_line_info = text.to_string();
    }

    /// モードラインに出す版管理の状態 (無ければ空).
    pub fn vc_mode(&self) -> &str {
        &self.vc_mode
    }

    /// 版管理の状態を決めます.
    pub fn set_vc_mode(&mut self, text: &str) {
        self.vc_mode = text.to_string();
    }

    /// 目印を付けた行の位置 (前からの順. 同じ行は 1 つ).
    pub fn line_marks(&self) -> Vec<usize> {
        let mut marks: Vec<usize> = self
            .line_marks
            .iter()
            .map(|&pos| {
                let line = self.text.char_to_line(pos.min(self.text.len_chars()));
                self.text.line_to_char(line)
            })
            .collect();
        marks.sort_unstable();
        marks.dedup();
        marks
    }

    /// 位置 `pos` の行の目印を付けるか, 外します. 付けたら `true`.
    pub fn toggle_line_mark(&mut self, pos: usize) -> bool {
        let text = &self.text;
        let line = |p: usize| text.char_to_line(p.min(text.len_chars()));
        let target = line(pos);
        let before = self.line_marks.len();
        self.line_marks.retain(|&p| line(p) != target);
        if self.line_marks.len() != before {
            return false;
        }
        self.line_marks.push(self.text.line_to_char(target));
        true
    }

    /// 最後のコミットから変わった所を決めます. 印が変わったら `true`.
    ///
    /// # Arguments
    ///
    /// * `key` - 決めたときの状態を表す文字列 ([`Buffer::line_changes_key`] が返す).
    /// * `changes` - 変わった所 (始めの行 (1 から数える), 行の数, 種類).
    pub fn set_line_changes(
        &mut self,
        key: Option<String>,
        changes: &[(usize, usize, ChangeKind)],
    ) -> bool {
        let before = self.line_changes();
        let last = self.text.len_lines() - 1;
        let start = |line: usize| self.text.line_to_char(line.min(last));
        self.line_changes = changes
            .iter()
            .map(|&(line, count, kind)| {
                let first = line.saturating_sub(1);
                LineChange {
                    from: start(first),
                    to: start(first + count.saturating_sub(1)),
                    kind,
                }
            })
            .collect();
        self.line_changes_key = key.map(|key| (self.version(), key));
        self.line_changes() != before
    }

    /// 範囲に色を付けます (前に付けた範囲は, 置き換える).
    ///
    /// # Arguments
    ///
    /// * `faces` - 始め, 終わり, face.
    pub fn set_range_faces(&mut self, faces: Vec<(usize, usize, String)>) {
        self.range_faces = faces;
    }

    /// 色を付けた範囲 (始め, 終わり, face).
    pub fn range_faces(&self) -> &[(usize, usize, String)] {
        &self.range_faces
    }

    /// 色を付けた範囲の face の名前 (重ねず, 始めに出た順).
    pub fn range_face_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for (_, _, face) in &self.range_faces {
            if !names.contains(&face.as_str()) {
                names.push(face);
            }
        }
        names
    }

    /// 本文に重ねて出す画像を決めます (`(始まりの位置, 行の数, ファイル)`). 本文を書き換えると, 出さなくなる.
    pub fn set_images(&mut self, images: Vec<(usize, usize, String)>) {
        self.images = (self.version, images);
    }

    /// 画像の, 始めの行と, 行の数と, ファイル.
    pub fn image_lines(&self) -> Vec<(usize, usize, &str)> {
        if self.images.0 != self.version {
            return Vec::new();
        }
        self.images
            .1
            .iter()
            .map(|(start, rows, file)| {
                let line = self.text.char_to_line((*start).min(self.text.len_chars()));
                (line, *rows, file.as_str())
            })
            .collect()
    }

    /// 最後のコミットから変わった所 (前からの順. 位置は行の始め).
    pub fn line_changes(&self) -> Vec<LineChange> {
        let start = |pos: usize| {
            let line = self.text.char_to_line(pos.min(self.text.len_chars()));
            self.text.line_to_char(line)
        };
        self.line_changes
            .iter()
            .map(|change| LineChange {
                from: start(change.from),
                to: start(change.to),
                kind: change.kind,
            })
            .collect()
    }

    /// 変わった所を決めたときの鍵. 決めたあとで本文を書き換えていれば `None`.
    pub fn line_changes_key(&self) -> Option<&str> {
        self.line_changes_key
            .as_ref()
            .filter(|(version, _)| *version == self.version())
            .map(|(_, key)| key.as_str())
    }

    /// マークの履歴から, 位置 `pos` を消します (`None` なら全て). 消した数を返す.
    pub fn delete_mark_ring(&mut self, pos: Option<usize>) -> usize {
        let before = self.mark_ring.len();
        self.mark_ring.retain(|&p| pos.is_some_and(|pos| p != pos));
        before - self.mark_ring.len()
    }

    /// isearch の今の一致の範囲 (文字の位置).
    pub fn current_match(&self) -> Option<(usize, usize)> {
        self.current_match
    }

    /// isearch の今の一致の範囲を決めます.
    pub fn set_current_match(&mut self, range: Option<(usize, usize)>) {
        self.current_match = range;
    }

    /// 強調する正規表現を足します (同じ正規表現があれば置き換える).
    pub fn add_highlight(&mut self, highlight: Highlight) {
        self.highlights.retain(|h| h.regexp != highlight.regexp);
        self.highlights.push(highlight);
    }

    /// 強調をやめます. `regexp` が `None` なら全て. やめたものがあれば `true`.
    pub fn remove_highlight(&mut self, regexp: Option<&str>) -> bool {
        let before = self.highlights.len();
        self.highlights
            .retain(|h| regexp.is_some_and(|r| h.regexp != r));
        self.highlights.len() != before
    }

    /// 本文のあるバッファを作ります (書き換えていない, 履歴は空, カーソルは始め).
    ///
    /// # Arguments
    ///
    /// * `name` - バッファの名前.
    /// * `text` - 本文.
    pub fn with_text(name: &str, text: &str) -> Self {
        let mut buffer = Buffer::new(name);
        buffer.text = Rope::from_str(text);
        buffer
    }

    /// 本文を読み込みます (ファイルを開いたとき). カーソルは始め, 書き換えていない状態で, 履歴は空にする.
    pub fn load(&mut self, text: &str) {
        self.note_reload();
        self.read_only_text.clear();
        self.read_only_lazy.clear();
        self.invisible.clear();
        self.haystack = None;
        self.text = Rope::from_str(text);
        self.point = 0;
        self.mark = None;
        self.mark_active = false;
        self.rectangle_mark = false;
        self.overlay_arrow = None;
        self.mark_ring.clear();
        self.line_marks.clear();
        self.modified = false;
        self.unlock();
        self.undo.clear();
        self.restriction = None;
    }

    /// バッファの名前.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// ファイルのパス.
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }

    /// ファイルのパスを決めます.
    pub fn set_file(&mut self, file: Option<String>) {
        // ファイルを訪れ直したら, `default-directory` はそのファイルのディレクトリ (Emacs と同じ)
        self.default_directory = None;
        if self.file != file {
            self.unlock();
        }
        self.file = file;
    }

    /// 最後に合った所を決めます (決めた順番も新しくする).
    ///
    /// # Arguments
    ///
    /// * `data` - 括弧ごとの範囲 (文字の位置).
    pub fn set_match_data(&mut self, data: Groups) {
        self.match_data = data;
        self.match_seq = next_match_seq();
    }

    /// `match_data` を決めた順番.
    pub fn match_seq(&self) -> u64 {
        self.match_seq
    }

    /// `major-mode` の名前 (決めていなければ, 構文の方言から: `fundamental-mode`, `emacs-lisp-mode`, `scheme-mode`).
    pub fn major_mode(&self) -> String {
        if let Some((name, _)) = &self.derived_mode {
            return name.clone();
        }
        self.mode_name.clone().unwrap_or_else(|| {
            match self.dialect {
                Dialect::Fundamental => "fundamental-mode",
                Dialect::Elisp => "emacs-lisp-mode",
                Dialect::Scheme => "scheme-mode",
            }
            .to_string()
        })
    }

    /// `major-mode` の名前を決めます (Lisp の `set-major-mode-name`. 方言だけでは決まらないモード用).
    pub fn set_mode_name(&mut self, name: &str) {
        self.mode_name = Some(name.to_string());
        self.derived_mode = None;
    }

    /// 親のモードを整えた後で, 派生したモードの名前を決めます. 色分けや字下げ, モードのキーは, 親のまま.
    pub fn set_derived_mode(&mut self, name: &str, label: &str) {
        self.derived_mode = Some((name.to_string(), label.to_string()));
    }

    /// モードラインに出すメジャーモードの名前.
    pub fn mode_line_name(&self) -> String {
        match &self.derived_mode {
            Some((_, label)) => label.clone(),
            None => self.mode_info().name,
        }
    }

    /// シンタックスハイライトの言語 (`major-mode` が `c-mode` なら C, `lisp-interaction-mode` なら Scheme. 構文の方言が Lisp なら, その Lisp. 無ければ `None`).
    pub fn highlight_language(&self) -> Option<crate::highlight::Language> {
        use crate::highlight::Language;
        self.mode_name
            .as_deref()
            .and_then(Language::from_mode_name)
            .or(match self.dialect {
                Dialect::Fundamental => None,
                Dialect::Elisp => Some(Language::Elisp),
                Dialect::Scheme => Some(Language::Scheme),
            })
    }

    /// 本文の字句の範囲 (言語が無ければ空). 本文と見えている範囲が変わるまでは, 覚えた結果を返す.
    ///
    /// ウィンドウが見えている範囲を知らせていれば (`show_range`), 正規表現の規則を当てる言語は, その範囲 (と前後の
    /// `RULE_MARGIN_LINES` 行) だけに規則を当てる (`tokenize_incremental` の `ranges`). 前に当てた範囲の色は,
    /// 書き換えに合わせてずらして残す. 本文の全体の結果が要るときは, `token_spans_full`.
    pub fn token_spans(&self) -> std::sync::Arc<Vec<crate::highlight::Span>> {
        if let Some(faces) = &self.faces {
            return faces.clone();
        }
        let Some(language) = self.highlight_language() else {
            return std::sync::Arc::default();
        };
        let ranges = self.rule_ranges(language);
        let mut cache = self.token_cache.borrow_mut();
        if let Some(c) = cache.as_ref() {
            if c.version == self.version && c.language == language && c.ranges == ranges {
                return c.spans.clone();
            }
        }
        // 言語が変わっていなければ, 増分の結果を (複製せずに) 取り出して使い, 書き換えた所から先だけ読み直す
        let previous = cache.take().filter(|c| c.language == language);
        let edit = self.token_edit.take();
        let (painted, incremental) = match previous {
            Some(c) => (moved_painted(c.painted, edit), Some(c.incremental)),
            None => (Vec::new(), None),
        };
        let (spans, incremental) = crate::highlight::tokenize_incremental(
            language,
            &self.text(),
            self.token_dirty_from.get(),
            incremental,
            ranges.as_deref(),
        );
        let (spans, painted) = match &ranges {
            Some(ranges) => merge_painted(spans, ranges, painted),
            None => (spans, Vec::new()),
        };
        let spans = std::sync::Arc::new(spans);
        *cache = Some(TokenCache {
            version: self.version,
            language,
            ranges,
            spans: spans.clone(),
            incremental,
            painted,
        });
        self.token_dirty_from.set(self.text.len_chars());
        spans
    }

    /// 本文の全体に規則を当てた, 字句の範囲 (言語が無ければ空. Lisp の `token-spans`). 見えている範囲によらない.
    pub fn token_spans_full(&self) -> std::sync::Arc<Vec<crate::highlight::Span>> {
        match self.highlight_language() {
            Some(language) if self.faces.is_none() && self.rule_ranges(language).is_some() => {
                let previous = self
                    .token_cache
                    .borrow()
                    .as_ref()
                    .filter(|c| c.language == language)
                    .map(|c| c.incremental.clone());
                let (spans, _) = crate::highlight::tokenize_incremental(
                    language,
                    &self.text(),
                    self.token_dirty_from.get(),
                    previous,
                    None,
                );
                std::sync::Arc::new(spans)
            }
            _ => self.token_spans(),
        }
    }

    /// ウィンドウ (フレームの名前 `frame` と, ウィンドウの番号 `window`) が, 本文の `from..to` (文字の位置) を
    /// 見せていることを覚えます (正規表現の規則を, 見えている所だけに当てるため).
    pub fn show_range(&self, frame: &str, window: usize, from: usize, to: usize) {
        self.shown
            .borrow_mut()
            .insert((frame.to_string(), window), (from, to));
    }

    /// 見えている範囲のうち, `keep` (フレームの名前と, ウィンドウの番号) が真のものだけを残します
    /// (このバッファを出さなくなったウィンドウの分を忘れるため).
    pub fn retain_shown(&self, keep: impl Fn(&str, usize) -> bool) {
        self.shown
            .borrow_mut()
            .retain(|(frame, window), _| keep(frame, *window));
    }

    /// 正規表現の規則を当てる範囲 (見えている範囲を, 行の単位に広げ, 前後に `RULE_MARGIN_LINES` 行を足して,
    /// 重なるものをまとめたもの). 見えている範囲が無いか, 全体に規則を当てる言語なら `None`.
    fn rule_ranges(&self, language: crate::highlight::Language) -> Option<Vec<(usize, usize)>> {
        let shown = self.shown.borrow();
        if shown.is_empty() || !language.colors_by_ranges() {
            return None;
        }
        let len = self.text.len_chars();
        let lines = self.text.len_lines();
        let mut shown: Vec<(usize, usize)> = shown.values().copied().collect();
        shown.sort();
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for (from, to) in shown {
            let first = self
                .text
                .char_to_line(from.min(len))
                .saturating_sub(RULE_MARGIN_LINES);
            let last = self.text.char_to_line(to.min(len)) + RULE_MARGIN_LINES + 1;
            let range = (
                self.text.line_to_char(first),
                self.text.line_to_char(last.min(lines)),
            );
            match ranges.last_mut() {
                Some(prev) if prev.1 >= range.0 => prev.1 = prev.1.max(range.1),
                _ => ranges.push(range),
            }
        }
        Some(ranges)
    }

    /// `from` から後ろの色を, `spans` (位置は `from` から数える) にします. それより前の色は残す.
    pub fn set_faces(&mut self, from: usize, spans: Vec<crate::highlight::Span>) {
        let faces = std::sync::Arc::make_mut(self.faces.get_or_insert_with(Default::default));
        faces.truncate(faces.partition_point(|span| span.end <= from));
        faces.extend(spans.into_iter().map(|span| crate::highlight::Span {
            start: span.start + from,
            end: span.end + from,
            kind: span.kind,
        }));
    }

    /// 範囲の中の, 綴りを確かめる語 (端にかかる語は除く).
    ///
    /// # Arguments
    ///
    /// * `from` - 始まり (文字の位置).
    /// * `to` - 終わり.
    /// * `prog` - 注釈と文字列の中だけにするか (`flyspell-prog-mode`).
    pub fn spell_words(&self, from: usize, to: usize, prog: bool) -> Vec<SpellWord> {
        let to = to.min(self.text.len_chars());
        let from = from.min(to);
        // 端にかかる語は, 途中から切り出さないように, 行ごと読んで, 範囲で除く
        let start = self.text.line_to_char(self.text.char_to_line(from));
        let end_line = (self.text.char_to_line(to) + 1).min(self.text.len_lines());
        let end = self.text.line_to_char(end_line);
        let mut words = spell_words(self.text.slice(start..end).chars(), start);
        words.retain(|word| from <= word.from && word.to <= to);
        if prog {
            use crate::highlight::TokenKind::{Comment, DocComment, String};
            let spans = self.token_spans();
            words.retain(|word| {
                let next = spans.partition_point(|span| span.end <= word.from);
                spans.get(next).is_some_and(|span| {
                    span.start <= word.from && matches!(span.kind, Comment | DocComment | String)
                })
            });
        }
        words
    }

    /// 誤りと分かっている語の範囲 (`flyspell-mode` でなければ空). 本文と表が変わるまでは, 覚えた結果を返す.
    pub fn misspellings(&self, table: &SpellTable) -> std::sync::Arc<Vec<(usize, usize)>> {
        if !self.minor_mode("flyspell") {
            return std::sync::Arc::default();
        }
        let prog = self.minor_mode("flyspell-prog");
        let mut cache = self.spell_cache.borrow_mut();
        if let Some((version, generation, cached_prog, spans)) = cache.as_ref() {
            if (*version, *generation, *cached_prog) == (self.version, table.generation(), prog) {
                return spans.clone();
            }
        }
        let spans: Vec<_> = self
            .spell_words(0, self.text.len_chars(), prog)
            .into_iter()
            .filter(|word| table.status(&word.text) == Some(false))
            .map(|word| (word.from, word.to))
            .collect();
        let spans = std::sync::Arc::new(spans);
        *cache = Some((self.version, table.generation(), prog, spans.clone()));
        spans
    }

    /// 行の字句の範囲 (行の中の文字の位置. `highlighted_spans` と同じ単位. 言語が無ければ空).
    pub fn line_token_spans(
        &self,
        line: usize,
    ) -> Vec<(usize, usize, crate::highlight::TokenKind)> {
        let spans = self.token_spans();
        let start = self.line_start(line);
        if spans.is_empty() {
            return Vec::new();
        }
        let end = start + self.line_text(line).chars().count();
        let first = spans.partition_point(|span| span.end <= start);
        spans[first..]
            .iter()
            .take_while(|span| span.start < end)
            .map(|span| {
                (
                    span.start.max(start) - start,
                    span.end.min(end) - start,
                    span.kind,
                )
            })
            .collect()
    }

    /// 構文の方言 (Fundamental, emacs-lisp-mode, scheme-mode に当たる).
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// 構文の方言を決めます.
    pub fn set_dialect(&mut self, dialect: Dialect) {
        self.dialect = dialect;
        self.mode_name = None;
        self.derived_mode = None;
    }

    /// バッファの名前を変えます (呼ぶのは `Editor::rename_buffer`. 他のバッファとの重なりは調べない).
    pub(crate) fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    /// 読み取り専用か (Emacs の `buffer-read-only`).
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// 読み取り専用かを決めます.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// 範囲の文字を, 書き換えられなくします (`read_only` が偽なら, 書き換えられるように戻します).
    /// Emacs のテキストプロパティ `read-only` に当たります. 粘りは Emacs の既定と同じで,
    /// 範囲の後ろの端での挿入は断り, 前の端では許します. 範囲は, 逆でもよく, 位置は 0 から数えます.
    pub fn set_text_read_only(&mut self, from: usize, to: usize, read_only: bool) {
        self.put_text_read_only(from, to, read_only, false, true, false);
    }

    /// `set_text_read_only` に加えて, 粘りと遅らせるかを決めます.
    /// `front_sticky` が真なら, 範囲の前の端での挿入も断る (Emacs の `front-sticky`).
    /// `rear_sticky` が偽なら, 後ろの端での挿入を許す (Emacs の `rear-nonsticky`).
    /// `lazy` が真なら, 範囲を含む行を初めて変えた後から効く (その変更は通る).
    pub fn put_text_read_only(
        &mut self,
        from: usize,
        to: usize,
        read_only: bool,
        front_sticky: bool,
        rear_sticky: bool,
        lazy: bool,
    ) {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        let to = to.min(self.len());
        let target = if lazy {
            &mut self.read_only_lazy
        } else {
            &mut self.read_only_text
        };
        // 重なる範囲は, 外してから, 足す (足すときは, 粘りが同じならつなげる)
        let mut kept = Vec::new();
        let mut merged = ReadOnlyRange {
            from,
            to,
            front_sticky,
            rear_sticky,
        };
        for range in std::mem::take(target) {
            if range.to < from || range.from > to {
                kept.push(range);
            } else if read_only {
                if range.front_sticky == front_sticky && range.rear_sticky == rear_sticky {
                    merged.from = merged.from.min(range.from);
                    merged.to = merged.to.max(range.to);
                } else {
                    kept.push(range);
                }
            } else {
                if range.from < from {
                    kept.push(ReadOnlyRange { to: from, ..range });
                }
                if range.to > to {
                    kept.push(ReadOnlyRange { from: to, ..range });
                }
            }
        }
        if read_only && merged.from < merged.to {
            kept.push(merged);
        }
        kept.sort_by_key(|r| (r.from, r.to));
        *target = kept;
        if !read_only {
            // 外すときは, 遅らせている範囲からも外す
            let other = if lazy {
                &mut self.read_only_text
            } else {
                &mut self.read_only_lazy
            };
            let rest = std::mem::take(other);
            *other = rest
                .into_iter()
                .flat_map(|range| {
                    if range.to <= from || range.from >= to {
                        vec![range]
                    } else {
                        let mut parts = Vec::new();
                        if range.from < from {
                            parts.push(ReadOnlyRange { to: from, ..range });
                        }
                        if range.to > to {
                            parts.push(ReadOnlyRange { from: to, ..range });
                        }
                        parts
                    }
                })
                .collect();
        }
    }

    /// 範囲の文字を, 見えなくします (`invisible` が偽なら, 見えるように戻します).
    /// Emacs のテキストプロパティ `invisible` に当たります. `ellipsis` が真なら, 隠した所に `...` を出します.
    /// 範囲は, 逆でもよく, 位置は 0 から数えます.
    pub fn set_invisible(&mut self, from: usize, to: usize, invisible: bool, ellipsis: bool) {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        let to = to.min(self.len());
        // 重なる所は, 先に外す
        let mut kept = Vec::new();
        for (a, z, e) in std::mem::take(&mut self.invisible) {
            if z <= from || a >= to {
                kept.push((a, z, e));
            } else {
                if a < from {
                    kept.push((a, from, e));
                }
                if z > to {
                    kept.push((to, z, e));
                }
            }
        }
        if invisible && from < to {
            kept.push((from, to, ellipsis));
        }
        kept.sort_unstable();
        // つながる同じ種類の範囲は, 1 つにする
        let mut merged: Vec<(usize, usize, bool)> = Vec::new();
        for range in kept {
            match merged.last_mut() {
                Some(last) if last.1 >= range.0 && last.2 == range.2 => {
                    last.1 = last.1.max(range.1)
                }
                _ => merged.push(range),
            }
        }
        self.invisible = merged;
    }

    /// 表示だけを置き換える範囲を決めます (空なら, 置き換えをやめる).
    pub fn set_previews(&mut self, previews: Vec<(usize, usize, String)>) {
        self.previews = previews;
    }

    /// 表示だけを置き換える範囲.
    pub fn previews(&self) -> &[(usize, usize, String)] {
        &self.previews
    }

    /// 位置の文字が, 見えないか (Emacs の `invisible-p`).
    pub fn invisible_at(&self, pos: usize) -> bool {
        self.invisible.iter().any(|&(a, z, _)| a <= pos && pos < z)
    }

    /// 位置の文字が, `...` を出して隠されているか.
    pub fn ellipsis_at(&self, pos: usize) -> bool {
        self.invisible
            .iter()
            .any(|&(a, z, e)| e && a <= pos && pos < z)
    }

    /// 見えない範囲 (小さい順. 0 から数え, 終わりは含まない. 3 つ目は, `...` を出すか).
    pub fn invisible_ranges(&self) -> &[(usize, usize, bool)] {
        &self.invisible
    }

    /// 見えない範囲があるか.
    pub fn has_invisible(&self) -> bool {
        !self.invisible.is_empty()
    }

    /// 行の始めの位置 (絞り込みの外には出ない).
    pub fn line_start_position(&self, line: usize) -> usize {
        self.line_start(line).max(self.begv())
    }

    /// 位置の文字が, 書き換えられないか (Emacs の `get-text-property` の `read-only`).
    pub fn text_read_only_at(&self, pos: usize) -> bool {
        self.read_only_text
            .iter()
            .any(|r| r.from <= pos && pos < r.to)
    }

    /// 書き換えられない文字を書き換えるか決めます (Emacs の変数 `inhibit-read-only`).
    pub fn set_inhibit_text_read_only(&mut self, inhibit: bool) {
        self.inhibit_text_read_only = inhibit;
    }

    /// 書き換えられない範囲を, 遅らせているものも含めて, 全て外します.
    pub fn clear_text_read_only(&mut self) {
        self.read_only_text.clear();
        self.read_only_lazy.clear();
    }

    /// 書き換えられない文字を, 書き換えようとしていないか調べます.
    /// 挿入は, 範囲の中と, 粘る端で断る. 削除は, 範囲と重なれば断る.
    fn ensure_text_writable(&self, from: usize, to: usize) -> Result<(), Error> {
        if self.inhibit_text_read_only {
            return Ok(());
        }
        let blocked = self.read_only_text.iter().any(|r| {
            if from == to {
                (r.from < from && from < r.to)
                    || (from == r.from && r.front_sticky)
                    || (from == r.to && r.rear_sticky)
            } else {
                from < r.to && r.from < to
            }
        });
        if blocked {
            Err(Error::new("text-read-only", Vec::new()))
        } else {
            Ok(())
        }
    }

    /// 変更が触る行 (`from` の行の始めから, `to` の行の終わりまで) にある, 遅らせていた範囲を, 効くようにします.
    fn activate_lazy_text_read_only(&mut self, from: usize, to: usize) {
        if self.read_only_lazy.is_empty() {
            return;
        }
        let len = self.len();
        let first = self.text.char_to_line(from.min(len));
        let last = self.text.char_to_line(to.min(len));
        let start = self.text.line_to_char(first);
        let end = if last + 1 < self.text.len_lines() {
            self.text.line_to_char(last + 1) - 1
        } else {
            len
        };
        let (touched, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.read_only_lazy)
            .into_iter()
            .partition(|r| (start <= r.from && r.from <= end) || (end == len && r.to == len));
        self.read_only_lazy = rest;
        self.read_only_text.extend(touched);
        self.read_only_text.sort_by_key(|r| (r.from, r.to));
    }

    /// カーソルの所に文字を入れられるか調べます (`ensure_writable` に加えて, 書き換えられない文字の中でないか).
    ///
    /// # Errors
    ///
    /// 読み取り専用のとき, 書き換えられない文字の中のとき.
    pub fn ensure_insertable(&self) -> Result<(), Error> {
        self.ensure_writable()?;
        self.ensure_text_writable(self.point, self.point)
    }

    /// 書き換えられるか調べます (Emacs の `barf-if-buffer-read-only`).
    ///
    /// # Errors
    ///
    /// 読み取り専用のとき.
    pub fn ensure_writable(&self) -> Result<(), Error> {
        if self.read_only {
            return Err(Error::new(
                "buffer-read-only",
                vec![Value::Symbol(format!("#<buffer {}>", self.name))],
            ));
        }
        // 書き換えていないバッファを, 初めて書き換えるとき, 訪れてからファイルが外で書き換わっていれば, 知らせる
        if !self.modified && !self.supersession_ok {
            if let Some(path) = self.changed_on_disk() {
                return Err(Error::new(
                    "file-supersession-threat",
                    vec![
                        Value::String("File changed on disk".to_string()),
                        Value::String(path.to_string()),
                    ],
                ));
            }
        }
        self.lock_file()
    }

    /// 書き換えていないバッファを初めて書き換えるときに, 訪れているファイルの錠を取ります.
    ///
    /// # Errors
    ///
    /// ほかのプロセスが錠を持っているとき (`file-locked`).
    fn lock_file(&self) -> Result<(), Error> {
        let Some(file) = self.file.as_deref() else {
            return Ok(());
        };
        if self.modified || self.lock_ignored || self.lock.borrow().is_some() {
            return Ok(());
        }
        match crate::filelock::acquire(std::path::Path::new(file)) {
            Ok(lock) => {
                *self.lock.borrow_mut() = lock.map(std::sync::Arc::new);
                Ok(())
            }
            Err(owner) => Err(Error::new(
                "file-locked",
                vec![Value::String(file.to_string()), Value::String(owner)],
            )),
        }
    }

    /// 持っている錠を消します.
    pub fn unlock(&mut self) {
        *self.lock.borrow_mut() = None;
        self.lock_ignored = false;
    }

    /// ほかのプロセスの錠を奪います (`ask-user-about-lock` の `s`).
    pub fn steal_lock(&mut self) {
        if let Some(file) = self.file.as_deref() {
            *self.lock.borrow_mut() =
                crate::filelock::steal(std::path::Path::new(file)).map(std::sync::Arc::new);
        }
        // 錠を作れなくても, 聞き直さない
        self.lock_ignored = true;
    }

    /// 錠を取らずに, 書き換えてよいことにします (`ask-user-about-lock` の `p`).
    pub fn ignore_lock(&mut self) {
        self.lock_ignored = true;
    }

    /// 訪れているファイルが, 訪れてから (最後に保存してから) 外で書き換わっていれば, そのパス.
    /// ファイルが無いとき, 更新時刻を覚えていないときは, `None`.
    pub fn changed_on_disk(&self) -> Option<&str> {
        let path = self.file.as_deref()?;
        let recorded = self.visited_modtime?;
        let now = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
        (now != recorded).then_some(path)
    }

    /// 外で書き換わったファイルを, 書き換えてよいと答えたことにします (保存, 読み直しなどで忘れる).
    pub fn allow_supersession(&mut self) {
        self.supersession_ok = true;
    }

    /// 書き換えたか.
    pub fn modified(&self) -> bool {
        self.modified
    }

    /// 書き換えたかを決めます (保存したときは `false`).
    pub fn set_modified(&mut self, modified: bool) {
        self.modified = modified;
        if !modified {
            self.supersession_ok = false;
            self.unlock();
        }
    }

    /// 本文の長さ (文字の数. Emacs の `buffer-size`).
    pub fn len(&self) -> usize {
        self.text.len_chars()
    }

    /// 本文が空か.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 見える範囲の始め (Emacs の `point-min`. 絞り込んでいなければ 0).
    pub fn begv(&self) -> usize {
        self.restriction.map_or(0, |(from, _)| from)
    }

    /// 見える範囲の終わり (Emacs の `point-max`. 絞り込んでいなければ本文の長さ).
    pub fn zv(&self) -> usize {
        self.restriction.map_or_else(|| self.len(), |(_, to)| to)
    }

    /// 絞り込んでいるか (Emacs の `buffer-narrowed-p`).
    pub fn narrowed(&self) -> bool {
        self.restriction.is_some()
    }

    /// 範囲に絞り込みます (Emacs の `narrow-to-region`). 始めと終わりは, 逆でもよい.
    /// カーソルは, 見える範囲の中に収める.
    ///
    /// # Errors
    ///
    /// 範囲が本文の外のとき.
    pub fn narrow_to_region(&mut self, from: usize, to: usize) -> Result<(), Error> {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        if to > self.len() {
            return Err(Error::args_out_of_range(vec![
                number(from + 1),
                number(to + 1),
            ]));
        }
        self.restriction = Some((from, to));
        self.point = self.point.clamp(from, to);
        Ok(())
    }

    /// 絞り込みをやめます (Emacs の `widen`).
    pub fn widen(&mut self) {
        self.restriction = None;
    }

    /// 今の絞り込みを覚えます (Emacs の `save-restriction`). 本文を書き換えると, 覚えた範囲も追う.
    ///
    /// # Returns
    ///
    /// 覚えたものの番号.
    pub fn save_restriction(&mut self) -> usize {
        let saved = Some(self.restriction);
        if let Some(free) = self.saved_restrictions.iter().position(Option::is_none) {
            self.saved_restrictions[free] = saved;
            return free;
        }
        self.saved_restrictions.push(saved);
        self.saved_restrictions.len() - 1
    }

    /// 覚えた絞り込みに戻して, 覚えたものを解きます. 番号が合わなければ何もしない.
    pub fn restore_restriction(&mut self, id: usize) {
        let Some(slot) = self.saved_restrictions.get_mut(id) else {
            return;
        };
        if let Some(restriction) = slot.take() {
            self.restriction = restriction;
            let (from, to) = (self.begv(), self.zv());
            self.point = self.point.clamp(from, to);
        }
    }

    /// 本文の全体.
    pub fn text(&self) -> String {
        self.text.to_string()
    }

    /// 見える範囲の本文 (Emacs の `buffer-string`).
    pub fn visible_text(&self) -> String {
        self.text.slice(self.begv()..self.zv()).to_string()
    }

    /// 範囲の本文 (Emacs の `buffer-substring`). 始めと終わりは, 逆でもよい.
    ///
    /// # Errors
    ///
    /// 範囲がバッファの外のとき.
    pub fn substring(&self, from: usize, to: usize) -> Result<String, Error> {
        let (from, to) = self.range(from, to)?;
        Ok(self.text.slice(from..to).to_string())
    }

    /// カーソルの位置.
    pub fn point(&self) -> usize {
        self.point
    }

    /// カーソルを置きます (バッファの外なら端に置く).
    pub fn set_point(&mut self, pos: usize) {
        self.point = pos.clamp(self.begv(), self.zv());
    }

    /// 範囲を, 始めが小さい順にして, 見える範囲の中か確かめます.
    fn range(&self, from: usize, to: usize) -> Result<(usize, usize), Error> {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        if from < self.begv() || to > self.zv() {
            return Err(Error::args_out_of_range(vec![
                Value::Symbol(format!("#<buffer {}>", self.name)),
                number(from + 1),
                number(to + 1),
            ]));
        }
        Ok((from, to))
    }

    /// 見える範囲の行の数 (最後の改行の後ろの, 空の行も 1 行とする). 数えるのは, 本文の始めの行から見える範囲の終わりの行まで.
    pub fn line_count(&self) -> usize {
        self.line_of(self.zv()) + 1
    }

    /// 見える範囲の, 最初の行の番号 (0 から数える).
    pub fn first_line(&self) -> usize {
        self.line_of(self.begv())
    }

    /// 行 (0 から数える) の文字. 終わりの改行は含めない. 行が無ければ空. 絞り込んでいれば見える範囲だけ.
    pub fn line_text(&self, line: usize) -> String {
        if line >= self.line_count() {
            return String::new();
        }
        let start = self.line_start(line).max(self.begv());
        let text = self
            .text
            .slice(start..self.line_start(line + 1).min(self.zv()));
        let mut text = text.to_string();
        if text.ends_with('\n') {
            text.pop();
        }
        text
    }

    /// 位置のある行の番号 (0 から数える).
    pub fn line_of_position(&self, pos: usize) -> usize {
        self.line_of(pos.min(self.len()))
    }

    /// 位置の文字 (Emacs の `char-after`). バッファの外なら `None`.
    pub fn char_after(&self, pos: usize) -> Option<char> {
        (pos >= self.begv() && pos < self.zv()).then(|| self.text.char(pos))
    }

    /// 位置の前の文字 (Emacs の `char-before`). 無ければ `None`.
    pub fn char_before(&self, pos: usize) -> Option<char> {
        (pos > self.begv() && pos <= self.zv()).then(|| self.text.char(pos - 1))
    }

    /// カーソルがバッファの始めか (Emacs の `bobp`).
    pub fn bobp(&self) -> bool {
        self.point == self.begv()
    }

    /// カーソルがバッファの終わりか (Emacs の `eobp`).
    pub fn eobp(&self) -> bool {
        self.point == self.zv()
    }

    /// カーソルが行の始めか (Emacs の `bolp`).
    pub fn bolp(&self) -> bool {
        self.point == self.begv() || self.char_before(self.point) == Some('\n')
    }

    /// カーソルが行の終わりか (Emacs の `eolp`).
    pub fn eolp(&self) -> bool {
        self.eobp() || self.char_after(self.point) == Some('\n')
    }

    /// カーソルを文字の数だけ動かします (Emacs の `forward-char`). 負なら後ろへ.
    ///
    /// # Errors
    ///
    /// 端を越えるとき. カーソルは端まで動かしてから, 失敗にする ("Beginning of buffer" か "End of buffer").
    pub fn forward_char(&mut self, n: i64) -> Result<(), Error> {
        let target = self.point as i64 + n;
        if target < self.begv() as i64 {
            self.point = self.begv();
            return Err(Error::bare("beginning-of-buffer"));
        }
        if target > self.zv() as i64 {
            self.point = self.zv();
            return Err(Error::bare("end-of-buffer"));
        }
        self.point = target as usize;
        Ok(())
    }

    /// 位置のある行の番号 (0 から).
    fn line_of(&self, pos: usize) -> usize {
        self.text.char_to_line(pos)
    }

    /// 行の始めの位置 (番号が行の数以上ならバッファの終わり).
    fn line_start(&self, line: usize) -> usize {
        if line >= self.text.len_lines() {
            self.len()
        } else {
            self.text.line_to_char(line)
        }
    }

    /// 今の行から `n - 1` 行先の行の番号 (行の外の前なら `None`).
    fn relative_line(&self, n: i64) -> Option<usize> {
        let line = self.line_of(self.point) as i64 + n - 1;
        (line >= 0).then_some(line as usize)
    }

    /// 行の始めの位置 (Emacs の `line-beginning-position`). `n` が 1 なら今の行, 2 なら次の行, 0 なら前の行.
    /// 前に行が無ければバッファの始め, 後ろに行が無ければバッファの終わり.
    pub fn line_beginning_position(&self, n: i64) -> usize {
        self.relative_line(n)
            .map_or(0, |line| self.line_start(line))
            .clamp(self.begv(), self.zv())
    }

    /// 行の終わりの位置 (Emacs の `line-end-position`). `n` の数え方は `line_beginning_position` と同じ.
    pub fn line_end_position(&self, n: i64) -> usize {
        let end = match self.relative_line(n) {
            None => 0,
            Some(line) if line + 1 >= self.text.len_lines() => self.len(),
            Some(line) => self.line_start(line + 1) - 1,
        };
        end.clamp(self.begv(), self.zv())
    }

    /// 行を動きます (Emacs の `forward-line`). カーソルは行の始めに置きます.
    ///
    /// # Returns
    ///
    /// 動けなかった行の数 (前へ動けなかったときは負). 終わりに改行の無い行は, 動けた 1 行と数える.
    pub fn forward_line(&mut self, n: i64) -> i64 {
        if n <= 0 {
            let line = self.line_of(self.line_beginning_position(1));
            let moved = (n.unsigned_abs() as usize).min(line - self.first_line());
            self.point = self.line_start(line - moved).max(self.begv());
            return n + moved as i64;
        }
        let line = self.line_of(self.point);
        let after = self.line_of(self.zv()) - line;
        if n as usize <= after {
            self.point = self.line_start(line + n as usize);
            return 0;
        }
        // 終わりに改行の無い行に文字があれば, 1 行動いたと数える
        let start = self.line_start(line + after).max(self.point);
        let moved = after + usize::from(start < self.zv());
        self.point = self.zv();
        n - moved as i64
    }

    /// 探すための, 1 本の文字列にした本文を取り出します. 使い終えたら [`Buffer::keep_haystack`] で戻す.
    pub(crate) fn take_haystack(&mut self) -> String {
        match self.haystack.take() {
            Some((text, _)) => text,
            None => self.text.to_string(),
        }
    }

    /// 取り出した文字列を, 次に探すときのために覚えます.
    pub(crate) fn keep_haystack(&mut self, text: String) {
        self.haystack = Some((text, 0));
    }

    /// 覚えている文字列も, 本文と同じに書き換えます (本文を書き換える前に呼ぶ).
    /// 探さずに書き換えが続いたら, 忘れる (打つたびに, 長い文字列を動かさない).
    fn edit_haystack(&mut self, from: usize, to: usize, text: &str) {
        let Some((mut haystack, edits)) = self.haystack.take() else {
            return;
        };
        if edits < HAYSTACK_EDITS {
            let bytes = self.text.char_to_byte(from)..self.text.char_to_byte(to);
            haystack.replace_range(bytes, text);
            self.haystack = Some((haystack, edits + 1));
        }
    }

    /// カーソルの桁 (Emacs の `current-column`). タブは `TAB_WIDTH` の倍数まで幅の広い文字は 2.
    pub fn current_column(&self) -> usize {
        self.column_of(self.point)
    }

    /// 位置の桁.
    fn column_of(&self, pos: usize) -> usize {
        let start = self.line_start(self.line_of(pos)).max(self.begv());
        self.text
            .slice(start..pos)
            .chars()
            .fold(0, Self::advance_column)
    }

    /// 文字を 1 つ進めた後の桁.
    fn advance_column(column: usize, c: char) -> usize {
        if c == '\t' {
            (column / TAB_WIDTH + 1) * TAB_WIDTH
        } else {
            column + char_width(c)
        }
    }

    /// 桁まで動きます (Emacs の `move-to-column`). 行の終わりを越えては動かない.
    ///
    /// # Returns
    ///
    /// 動いた先の桁 (タブや幅の広い文字で, 指定の桁を越えることがある).
    pub fn move_to_column(&mut self, column: usize) -> usize {
        let mut pos = self.line_beginning_position(1);
        let mut current = 0;
        while current < column {
            match self.char_after(pos) {
                Some(c) if c != '\n' => {
                    current = Self::advance_column(current, c);
                    pos += 1;
                }
                _ => break,
            }
        }
        self.point = pos;
        current
    }

    /// 位置の記録 (カーソル, マーク, マークの履歴) を, 入れた文字の分だけずらします.
    /// `before_markers` が真なら, 入れた所にある記録も後ろへずらす (Emacs の `insert-before-markers`).
    fn shift_for_insert(&mut self, pos: usize, len: usize, before_markers: bool) {
        let shift = |p: &mut usize| {
            if *p > pos || (before_markers && *p == pos) {
                *p += len;
            }
        };
        shift(&mut self.point);
        self.mark.iter_mut().for_each(shift);
        self.mark_ring.iter_mut().for_each(shift);
        self.line_marks.iter_mut().for_each(shift);
        for change in &mut self.line_changes {
            shift(&mut change.from);
            shift(&mut change.to);
        }
        self.markers.iter_mut().flatten().for_each(shift);
        for range in self
            .read_only_text
            .iter_mut()
            .chain(&mut self.read_only_lazy)
        {
            if range.from >= pos {
                range.from += len;
            }
            if range.to > pos {
                range.to += len;
            }
        }
        // 入れた文字は見える (Emacs の `insert` は, 性質を引き継がない). 範囲の中に入れたら, 範囲を 2 つに分ける
        // 表示の置き換えは, 書き換えた所より前のものだけ残す
        self.previews.retain(|p| p.1 <= pos);
        for (from, to, _) in &mut self.range_faces {
            if *from >= pos {
                *from += len;
            }
            if *to > pos {
                *to += len;
            }
        }
        self.invisible = std::mem::take(&mut self.invisible)
            .into_iter()
            .flat_map(|(from, to, e)| {
                if from < pos && pos < to {
                    vec![(from, pos, e), (pos + len, to + len, e)]
                } else if from >= pos {
                    vec![(from + len, to + len, e)]
                } else {
                    vec![(from, to, e)]
                }
            })
            .collect();
        // 絞り込みの始めは動かず, 終わりは, 終わりに入れた文字も含める
        let grow = |to: &mut usize| {
            if *to >= pos {
                *to += len;
            }
        };
        let begin = |from: &mut usize| {
            if *from > pos {
                *from += len;
            }
        };
        for (from, to) in self
            .restriction
            .iter_mut()
            .chain(self.saved_restrictions.iter_mut().flatten().flatten())
        {
            begin(from);
            grow(to);
        }
    }

    /// 位置の記録を, 消した範囲の分だけずらします.
    fn shift_for_delete(&mut self, from: usize, to: usize) {
        let shift = |p: &mut usize| {
            if *p >= to {
                *p -= to - from;
            } else if *p > from {
                *p = from;
            }
        };
        shift(&mut self.point);
        self.mark.iter_mut().for_each(shift);
        self.mark_ring.iter_mut().for_each(shift);
        self.line_marks.iter_mut().for_each(shift);
        for change in &mut self.line_changes {
            shift(&mut change.from);
            shift(&mut change.to);
        }
        self.markers.iter_mut().flatten().for_each(shift);
        self.previews.retain(|p| p.1 <= from);
        for (range_from, range_to, _) in &mut self.range_faces {
            shift(range_from);
            shift(range_to);
        }
        for range in self
            .read_only_text
            .iter_mut()
            .chain(&mut self.read_only_lazy)
        {
            shift(&mut range.from);
            shift(&mut range.to);
        }
        self.read_only_text.retain(|r| r.from < r.to);
        self.read_only_lazy.retain(|r| r.from < r.to);
        for (range_from, range_to, _) in &mut self.invisible {
            shift(range_from);
            shift(range_to);
        }
        self.invisible.retain(|(a, z, _)| a < z);
        for (restricted_from, restricted_to) in self
            .restriction
            .iter_mut()
            .chain(self.saved_restrictions.iter_mut().flatten().flatten())
        {
            shift(restricted_from);
            shift(restricted_to);
        }
    }

    /// 区切りの直後の変更の前に, 区切りでのカーソルを履歴に覚えます (変更の所と同じなら要らない).
    fn record_point(&mut self, beginning: usize) {
        let at_boundary = matches!(self.undo.last(), None | Some(UndoEntry::Boundary));
        if let (true, Some(point)) = (at_boundary, self.point_at_boundary) {
            if point != beginning {
                self.undo.push(UndoEntry::Point(point));
            }
        }
    }

    /// 履歴に, 入れた文字を記録します (続けて入れたら 1 つにまとめる).
    fn record_insert(&mut self, pos: usize, len: usize) {
        if let Some(UndoEntry::Insert { pos: last, len: n }) = self.undo.last_mut() {
            if *last + *n == pos {
                *n += len;
                return;
            }
        }
        self.record_point(pos);
        self.undo.push(UndoEntry::Insert { pos, len });
    }

    /// 位置に文字を入れます. 位置より後ろのカーソルとマークはずれ, 履歴に記録します.
    /// カーソルが位置と同じなら動かしません.
    ///
    /// # Errors
    ///
    /// 位置がバッファの外のとき.
    pub fn insert_at(&mut self, pos: usize, text: &str) -> Result<(), Error> {
        self.insert_at_with(pos, text, false)
    }

    /// `insert_at` で, `before_markers` が真なら, 入れた所のマークとマーカーを後ろへずらす.
    pub(crate) fn insert_at_with(
        &mut self,
        pos: usize,
        text: &str,
        before_markers: bool,
    ) -> Result<(), Error> {
        if pos < self.begv() || pos > self.zv() {
            return Err(Error::args_out_of_range(Vec::new()));
        }
        let len = text.chars().count();
        if len == 0 {
            return Ok(());
        }
        self.ensure_writable()?;
        self.ensure_text_writable(pos, pos)?;
        self.activate_lazy_text_read_only(pos, pos);
        self.note_change(pos, pos, text);
        self.edit_haystack(pos, pos, text);
        self.text.insert(pos, text);
        self.deactivate_requested = true;
        self.shift_for_insert(pos, len, before_markers);
        self.record_insert(pos, len);
        self.modified = true;
        Ok(())
    }

    /// カーソルの位置に文字を入れて, カーソルを入れた文字の後ろへ動かします (Emacs の `insert`).
    pub fn insert(&mut self, text: &str) {
        let pos = self.point;
        // カーソルの位置は, バッファの中にある
        let _ = self.insert_at(pos, text);
        self.point = pos + text.chars().count();
    }

    /// カーソルの位置に文字を入れて, その所にあるマークとマーカーも後ろへずらします (Emacs の `insert-before-markers`).
    pub fn insert_before_markers(&mut self, text: &str) {
        let pos = self.point;
        // カーソルの位置は, バッファの中にある
        let _ = self.insert_at_with(pos, text, true);
        self.point = pos + text.chars().count();
    }

    /// 範囲を消して, 消した文字を返します (Emacs の `delete-region`). 始めと終わりは, 逆でもよい.
    ///
    /// # Errors
    ///
    /// 範囲がバッファの外のとき.
    pub fn delete_region(&mut self, from: usize, to: usize) -> Result<String, Error> {
        let (from, to) = self.range(from, to)?;
        if from == to {
            return Ok(String::new());
        }
        self.ensure_writable()?;
        self.ensure_text_writable(from, to)?;
        self.activate_lazy_text_read_only(from, to);
        let text = self.text.slice(from..to).to_string();
        self.note_change(from, to, "");
        self.edit_haystack(from, to, "");
        self.text.remove(from..to);
        self.deactivate_requested = true;
        self.record_point(from);
        self.undo.push(UndoEntry::Delete {
            pos: from,
            text: text.clone(),
            point_at_end: self.point == to,
        });
        self.shift_for_delete(from, to);
        self.modified = true;
        Ok(text)
    }

    /// 範囲の文字を置き換えます. カーソル, マーク, マーカーは, 範囲の外ならずらし, 範囲の中なら動かさない
    /// (Emacs の `casify_region` の `replace_range_2`. 大文字と小文字の変換で使う). 範囲は, 逆でもよい.
    ///
    /// # Errors
    ///
    /// 範囲がバッファの外のとき.
    pub fn replace_region(&mut self, from: usize, to: usize, text: &str) -> Result<(), Error> {
        let (from, to) = self.range(from, to)?;
        if from == to && text.is_empty() {
            return Ok(());
        }
        self.ensure_writable()?;
        // 変えなくても, 変えようとしたことは覚える (Emacs の `modify_text`)
        self.deactivate_requested = true;
        if self.text.slice(from..to) == text {
            return Ok(());
        }
        let new_len = text.chars().count();
        let mut saved = Vec::new();
        self.for_each_position(|p| saved.push(*p));
        self.delete_region(from, to)?;
        self.insert_at(from, text)?;
        let mut saved = saved.into_iter();
        self.for_each_position(|p| {
            let old = saved.next().unwrap_or(*p);
            *p = if old <= from {
                old
            } else if old >= to {
                old - (to - from) + new_len
            } else {
                old.min(from + new_len)
            };
        });
        Ok(())
    }

    /// カーソル, マーク, マークの履歴, マーカーの位置を, 順に `f` で書き換えます.
    fn for_each_position(&mut self, mut f: impl FnMut(&mut usize)) {
        f(&mut self.point);
        self.mark.iter_mut().for_each(&mut f);
        self.mark_ring.iter_mut().for_each(&mut f);
        self.line_marks.iter_mut().for_each(&mut f);
        for change in &mut self.line_changes {
            f(&mut change.from);
            f(&mut change.to);
        }
        self.markers.iter_mut().flatten().for_each(&mut f);
    }

    /// 位置を覚えるマーカーを作ります (Emacs の `point-marker`). 本文を書き換えると, 位置を追う
    /// (入れた所と同じ位置なら, 動かない. 消した範囲の中なら消した所の始め).
    ///
    /// # Returns
    ///
    /// マーカーの番号.
    pub fn marker_new(&mut self, pos: usize) -> usize {
        let pos = pos.min(self.len());
        if let Some(free) = self.markers.iter().position(Option::is_none) {
            self.markers[free] = Some(pos);
            return free;
        }
        self.markers.push(Some(pos));
        self.markers.len() - 1
    }

    /// マーカーの位置. 解いたマーカーか, 無いマーカーなら `None`.
    pub fn marker_position(&self, id: usize) -> Option<usize> {
        self.markers.get(id).copied().flatten()
    }

    /// マーカーの位置を変えます (Emacs の `set-marker`). 解いたマーカーや, 無いマーカーは変えない.
    ///
    /// # Returns
    ///
    /// 変えたら `true`.
    pub fn marker_set(&mut self, id: usize, pos: usize) -> bool {
        let pos = pos.min(self.len());
        match self.markers.get_mut(id) {
            Some(slot @ Some(_)) => {
                *slot = Some(pos);
                true
            }
            _ => false,
        }
    }

    /// マーカーを解きます.
    pub fn marker_release(&mut self, id: usize) {
        if let Some(slot) = self.markers.get_mut(id) {
            *slot = None;
        }
    }

    /// マークの位置 (Emacs の `mark`).
    pub fn mark(&self) -> Option<usize> {
        self.mark
    }

    /// マークを置いて, 使う状態にします (Emacs の `set-mark`).
    pub fn set_mark(&mut self, pos: usize) {
        self.mark = Some(pos.min(self.len()));
        self.mark_active = true;
    }

    /// マークの位置だけを決めます (Emacs の `(set-marker (mark-marker) POS)`. 使う状態は変えない).
    pub fn set_mark_position(&mut self, pos: usize) {
        self.mark = Some(pos.min(self.len()));
    }

    /// マークを使う状態にします (Emacs の `activate-mark`). マークが無ければ何もしない.
    pub fn activate_mark(&mut self) {
        self.mark_active = self.mark.is_some();
    }

    /// マークを使う状態か (Emacs の変数 `mark-active`).
    pub fn mark_active(&self) -> bool {
        self.mark_active
    }

    /// コマンドの終わりにマークを外すよう頼まれているか (Emacs の変数 `deactivate-mark`).
    pub fn deactivate_requested(&self) -> bool {
        self.deactivate_requested
    }

    /// コマンドの終わりにマークを外すよう頼みます (Emacs の `(setq deactivate-mark t)`. 外す印は, nil で消す).
    pub fn set_deactivate_requested(&mut self, requested: bool) {
        self.deactivate_requested = requested;
    }

    /// マークを使わない状態にします (Emacs の `deactivate-mark`). マークの位置は残す.
    pub fn deactivate_mark(&mut self) {
        self.mark_active = false;
        self.rectangle_mark = false;
    }

    /// バッファだけの副モードが入っているか.
    pub fn minor_mode(&self, name: &str) -> bool {
        self.minor_modes.contains(name)
    }

    /// バッファだけの副モードを入れる・切る.
    pub fn set_minor_mode(&mut self, name: &str, on: bool) {
        if on {
            self.minor_modes.insert(name.to_string());
        } else {
            self.minor_modes.remove(name);
        }
    }

    /// このバッファだけの出し方の設定.
    pub fn local_display(&self) -> crate::view::LocalDisplay {
        self.local_display
    }

    /// このバッファだけの出し方の設定を変えます.
    pub fn set_local_display(&mut self, display: crate::view::LocalDisplay) {
        self.local_display = display;
    }

    /// バッファだけで入れている副モードの名前 (名前の順).
    pub fn minor_modes(&self) -> Vec<String> {
        self.minor_modes.iter().cloned().collect()
    }

    /// 領域を矩形として扱っているか (Emacs の `rectangle-mark-mode`).
    pub fn rectangle_mark(&self) -> bool {
        self.rectangle_mark
    }

    /// 領域を矩形として扱うかを決めます.
    pub fn set_rectangle_mark(&mut self, on: bool) {
        self.rectangle_mark = on;
    }

    /// 矩形の領域 (カーソルとマークを角にする) の, 行ごとの範囲を返します (文字の位置. 桁は `current-column` と同じ数え方).
    /// 矩形の領域でなければ空. 矩形に届かない短い行と, 幅の無い矩形は出さない.
    pub fn rectangle_spans(&self) -> Vec<(usize, usize)> {
        let Some(mark) = self
            .mark
            .filter(|_| self.mark_active && self.rectangle_mark)
        else {
            return Vec::new();
        };
        let (a, b) = (self.column_of(mark), self.column_of(self.point));
        let (left, right) = (a.min(b), a.max(b));
        let first = self.line_of(mark.min(self.point));
        let last = self.line_of(mark.max(self.point));
        (first..=last)
            .filter_map(|line| {
                let mut pos = self.line_start(line);
                let (mut column, mut from) = (0, None);
                while let Some(c) = self.char_after(pos).filter(|c| *c != '\n') {
                    if from.is_none() && column >= left {
                        from = Some(pos);
                    }
                    if column >= right {
                        break;
                    }
                    column = Self::advance_column(column, c);
                    pos += 1;
                }
                from.filter(|from| *from < pos).map(|from| (from, pos))
            })
            .collect()
    }

    /// 今のマークを履歴に入れて, 新しいマークを置きます (Emacs の `push-mark`).
    ///
    /// # Arguments
    ///
    /// * `pos` - 新しいマークの位置.
    /// * `activate` - マークを使う状態にするか.
    pub fn push_mark(&mut self, pos: usize, activate: bool) {
        if let Some(old) = self.mark {
            self.mark_ring.insert(0, old);
            self.mark_ring.truncate(MARK_RING_MAX);
        }
        self.mark = Some(pos.min(self.len()));
        // 使っているマークは, そのまま使う (Emacs の `push-mark` は `set-marker` で, `mark-active` を変えない)
        self.mark_active |= activate;
    }

    /// マークの履歴の先頭を, マークにします (Emacs の `pop-mark`). 今のマークは履歴の最後に回す.
    /// 履歴が空なら何もしない. マークは使わない状態になる.
    pub fn pop_mark(&mut self) {
        if self.mark_ring.is_empty() {
            return;
        }
        let top = self.mark_ring.remove(0);
        if let Some(old) = self.mark {
            self.mark_ring.push(old);
        }
        self.mark = Some(top);
        self.mark_active = false;
    }

    /// リージョンの始め (Emacs の `region-beginning`).
    ///
    /// # Errors
    ///
    /// マークが無いとき.
    pub fn region_beginning(&self) -> Result<usize, Error> {
        self.region().map(|(from, _)| from)
    }

    /// リージョンの終わり (Emacs の `region-end`).
    ///
    /// # Errors
    ///
    /// マークが無いとき.
    pub fn region_end(&self) -> Result<usize, Error> {
        self.region().map(|(_, to)| to)
    }

    /// リージョン (カーソルとマークの間).
    fn region(&self) -> Result<(usize, usize), Error> {
        let mark = self
            .mark
            .ok_or("The mark is not set now, so there is no region")?;
        Ok((self.point.min(mark), self.point.max(mark)))
    }

    /// マークを使う状態か (Emacs の `region-active-p`. リージョンが空でもよい).
    pub fn region_active(&self) -> bool {
        self.mark_active && self.mark.is_some()
    }

    /// リージョンを使うか (Emacs の `use-region-p`). マークを使う状態で, リージョンが空でないとき.
    pub fn use_region_p(&self) -> bool {
        self.mark_active && self.mark.is_some_and(|mark| mark != self.point)
    }

    /// 元に戻す履歴.
    pub fn undo_list(&self) -> &[UndoEntry] {
        &self.undo
    }

    /// 元に戻す履歴を置き換えます (Emacs の `(setq buffer-undo-list ...)`. `undo-redo` が履歴を巻き戻すときに使う).
    pub fn set_undo_list(&mut self, list: Vec<UndoEntry>) {
        self.undo = list;
    }

    /// 元に戻すまとまりの区切りを入れます (Emacs の `undo-boundary`). 履歴が空か, 既に区切りなら入れない.
    pub fn undo_boundary(&mut self) {
        // 区切りでのカーソルは, 履歴が空でも覚える
        self.point_at_boundary = Some(self.point);
        if !matches!(self.undo.last(), None | Some(UndoEntry::Boundary)) {
            self.undo.push(UndoEntry::Boundary);
        }
    }

    /// 最後の区切りを外して, 次の変更を前のまとまりに入れます (Emacs の `undo-auto-amalgamate`).
    pub fn amalgamate_undo(&mut self) {
        if self.undo.last() == Some(&UndoEntry::Boundary) {
            self.undo.pop();
        }
    }

    /// 履歴の `end` (その手前まで) から前へ, `n` つのまとまりを取り出します.
    ///
    /// # Arguments
    ///
    /// * `end` - 取り出す範囲の終わり (履歴の長さから始めて, 続けて元に戻すときは, 前に返した値).
    /// * `n` - まとまりの数.
    ///
    /// # Returns
    ///
    /// 取り出した記録 (新しいものが先. 区切りは除く) と, 次の `end`.
    pub fn undo_groups(&self, end: usize, n: usize) -> (Vec<UndoEntry>, usize) {
        let mut end = end.min(self.undo.len());
        let mut entries = Vec::new();
        for _ in 0..n {
            while end > 0 && self.undo[end - 1] == UndoEntry::Boundary {
                end -= 1;
            }
            while end > 0 && self.undo[end - 1] != UndoEntry::Boundary {
                end -= 1;
                entries.push(self.undo[end].clone());
            }
        }
        (entries, end)
    }

    /// 記録を元に戻します (Emacs の `primitive-undo`). 記録は新しいものが先の順に渡す.
    /// 元に戻すことも, 履歴に記録する (元に戻すことを, 元に戻せる).
    ///
    /// # Errors
    ///
    /// 記録の位置が, 今の本文に合わないとき.
    pub fn primitive_undo(&mut self, entries: &[UndoEntry]) -> Result<(), Error> {
        for entry in entries {
            match entry {
                UndoEntry::Boundary => {}
                UndoEntry::Point(pos) => self.point = (*pos).min(self.len()),
                UndoEntry::Insert { pos, len } => {
                    // Emacs は, 先にカーソルを置く (消した記録の, カーソルの印が, 始めになる)
                    self.point = (*pos).min(self.len());
                    self.delete_region(*pos, pos + len)?;
                    self.point = *pos;
                }
                UndoEntry::Delete {
                    pos,
                    text,
                    point_at_end,
                } => {
                    self.insert_at(*pos, text)?;
                    self.point = if *point_at_end {
                        pos + text.chars().count()
                    } else {
                        *pos
                    };
                }
            }
        }
        Ok(())
    }
}

/// 最後に合った所を決めた順番の番号を, 新しく取る (バッファと文字列で共通).
pub fn next_match_seq() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// 位置などの数を Lisp の値にする.
fn number(n: usize) -> Value {
    Value::Number(n as f64)
}
