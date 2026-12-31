//! `Editor` (バッファ, マーク, undo, kill-ring, ウィンドウ, 前置引数) を直接動かす [`Host`].
//!
//! 評価器が頼む操作 (`point`, `insert`, `re-search-forward`, `split-window` など) を, 画面に頼まずに, [`Editor`] に対して行います.
//! 画面の要る操作 (`message`, `read-string`, `highlight-regexp` など) は, 下位の [`Host`] (`ui`) に渡します.
//! ターミナルのアプリは, 画面の要る操作だけを自分で受ければ, エディタの操作は全てここで動きます.
//!
//! 位置は Emacs と同じく 1 から数えます (核の [`Buffer`] は 0 から数えるので, ここで 1 を足し引きします).

use crate::acp;
use crate::error::Error;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::buffer::{Buffer, ChangeKind, UndoEntry};
use crate::casefiddle::{self, Case};
use crate::editor::{prefix_numeric_value, Editor, FrameInfo, PrefixArg, GLOBAL_MARK_RING_MAX};
use crate::files;
use crate::indent::{self, Config as IndentConfig, Plan};
use crate::paragraph::{forward_paragraph, forward_sentence};
use crate::scheme::host::Host;
use crate::scheme::value::Value;
use crate::search::{CharSet, Pattern};
use crate::server::{default_socket_path, Event, Server};
use crate::sexp::{
    beginning_of_defun, end_of_defun_scanning, forward_sexp, mark_defun, up_list, MotionError,
};
use crate::spell::SpellWord;
use crate::sync::LockExt;
use crate::syntax::{class_of_designator, syntax_of, Class, Dialect, Source};
use crate::window::{Direction, Layout};
use crate::word::forward_word;
use crate::{comment, fill, replace};

/// 覚えておく正規表現の数の上限.
const PATTERN_CACHE_SIZE: usize = 64;

/// エディタを直接動かす [`Host`].
pub struct EditorHost<U: Host> {
    /// エディタの状態.
    editor: Arc<Mutex<Editor>>,
    /// 画面の要る操作を受けるもの.
    ui: U,
    /// 作った正規表現 (正規表現, 大文字と小文字を区別しないか).
    patterns: Mutex<HashMap<(String, bool, bool, Dialect), Pattern>>,
    /// `princ` などの出力先 (無ければエコー領域に出す. バッチモードは標準出力).
    output: Mutex<Option<Output>>,
}

/// `princ` などの出力先.
pub type Output = Box<dyn Fn(&str) + Send + Sync>;

impl<U: Host> EditorHost<U> {
    /// エディタと, 画面の要る操作を受けるものから作ります.
    pub fn new(editor: Editor, ui: U) -> Self {
        Self::shared(Arc::new(Mutex::new(editor)), ui)
    }

    /// 共有するエディタから作ります (画面の要る操作を受けるものが, 描くためにエディタを読めるように).
    /// 画面の要る操作を頼むときは, エディタを閉じているので, 受けるものはエディタを読んでよい.
    pub fn shared(editor: Arc<Mutex<Editor>>, ui: U) -> Self {
        EditorHost {
            editor,
            ui,
            patterns: Mutex::new(HashMap::new()),
            output: Mutex::new(None),
        }
    }

    /// `princ`, `prin1`, `print`, `terpri` の出力先を決めます (バッチモードは標準出力).
    /// 決めなければ, エコー領域 (`message`) に出す. 決めると, バッチモードとして, `write-region` が `Wrote ...` を出さない (Emacs と同じ).
    pub fn set_output(&self, output: Output) {
        *self.output.lock_recover() = Some(output);
    }

    /// エディタ (描くときや, キーを処理するときに使う).
    pub fn editor(&self) -> MutexGuard<'_, Editor> {
        self.editor.lock_recover()
    }

    /// 画面の要る操作を受けるもの.
    pub fn ui(&self) -> &U {
        &self.ui
    }

    /// 正規表現を作ります (作ったものは覚える).
    fn pattern(
        &self,
        text: &str,
        regexp: bool,
        fold: bool,
        dialect: Dialect,
    ) -> Result<Pattern, Error> {
        let mut cache = self.patterns.lock_recover();
        let key = (text.to_string(), regexp, fold, dialect);
        if let Some(p) = cache.get(&key) {
            return Ok(p.clone());
        }
        let pattern = if regexp {
            Pattern::new(text, fold, dialect)?
        } else {
            Pattern::literal(text, fold)
        };
        if cache.len() >= PATTERN_CACHE_SIZE {
            cache.clear();
        }
        cache.insert(key, pattern.clone());
        Ok(pattern)
    }
}

impl<U: Host> Host for EditorHost<U> {
    fn call_waiting(
        &self,
        op: &str,
        args: Vec<Value>,
        eval: &dyn Fn(&str) -> Result<String, Error>,
    ) -> Result<Value, Error> {
        // 問いは、画面が受け持つ (エディタは、受け持たない)
        let value = self.ui.call_waiting(op, args, eval)?;
        Ok(match value {
            Value::String(input) if op == "read-file-name" => {
                Value::String(crate::line_edit::substitute_file_name(&input).to_string())
            }
            value => value,
        })
    }

    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, Error> {
        if op == "standard-output" {
            let Some(Value::String(text)) = args.first() else {
                return Err("standard-output expects a string".to_string().into());
            };
            return match &*self.output.lock_recover() {
                Some(output) => {
                    output(text);
                    Ok(Value::Nil)
                }
                None => self
                    .ui
                    .call("message", vec![Value::String(text.trim_end().to_string())]),
            };
        }
        if op == "scroll-up" || op == "scroll-down" {
            return self.scroll(op, args);
        }
        let outcome = loop {
            let result = {
                let mut editor = self.editor.lock_recover();
                self.dispatch(&mut editor, op, &args)
            };
            match result {
                // 外で書き換わったファイルのバッファを, 初めて書き換えるときは, 聞いてから (yes なら) やり直す
                Err(error) if error.kind() == "file-supersession-threat" => {
                    self.resolve_supersession(&error)?;
                }
                // ほかのプロセスが錠を持つファイルは, 聞いてから (s か p なら) やり直す
                Err(error) if error.kind() == "file-locked" => {
                    self.resolve_lock(&error)?;
                }
                result => break result?,
            }
        };
        match outcome {
            Some(Outcome::Value(value)) => Ok(value),
            // 操作が出すメッセージ (ファイルに書いたこと, マークを置いたこと) は, 画面に知らせる
            Some(Outcome::Message(text, value)) => {
                self.ui.call("message", vec![Value::String(text)])?;
                Ok(value)
            }
            // 受け持たない操作は, 画面に頼む
            None => self.ui.call(op, args),
        }
    }
}

impl<U: Host> EditorHost<U> {
    /// ほかのプロセスが錠を持つファイルを書き換えるかを, 使う人に聞きます (Emacs の `ask-user-about-lock`).
    ///
    /// # Errors
    ///
    /// `q` と答えたとき (`file-locked`), バッチモードのとき, 答えるキーを読めないとき.
    fn resolve_lock(&self, locked: &Error) -> Result<(), Error> {
        #[rustfmt::skip]
        let text = |index: usize| match locked.data().get(index) { Some(Value::String(text)) => text.clone(), _ => String::new() };
        let (path, owner) = (text(0), text(1));
        if self.output.lock_recover().is_some() {
            return Err(Error::new(
                "file-locked",
                vec![
                    Value::String(path),
                    Value::String(owner),
                    Value::String("Cannot resolve lock conflict in batch mode".to_string()),
                ],
            ));
        }
        let name = path.rsplit('/').next().unwrap_or(&path);
        let question = format!("{name} locked by {owner}: (s, q, p, ?)? ");
        let mut prompt = question.clone();
        loop {
            let key = self
                .ui
                .call("read-key", vec![Value::String(prompt.clone())])?;
            #[rustfmt::skip]
            let key = match key { Value::String(key) => key.to_lowercase(), _ => String::new() };
            match key.as_str() {
                "s" => self.editor.lock_recover().current_buffer_mut().steal_lock(),
                "p" => self
                    .editor
                    .lock_recover()
                    .current_buffer_mut()
                    .ignore_lock(),
                "q" | "c-g" => return Err(locked.clone()),
                _ => {
                    let help = "s: steal the lock, p: proceed anyway, q: quit. ";
                    prompt = format!("{help}{question}");
                    continue;
                }
            }
            return Ok(());
        }
    }

    /// 外で書き換わったファイルのバッファを書き換えてよいか, 使う人に聞きます (Emacs の `ask-user-about-supersession-threat`).
    ///
    /// # Errors
    ///
    /// `n` と答えたとき (`file-supersession`), `r` と答えて読み直したとき (`file-supersession`),
    /// バッチモードのとき, 答えるキーを読めないとき.
    fn resolve_supersession(&self, threat: &Error) -> Result<(), Error> {
        #[rustfmt::skip]
        let path = match threat.data().get(1) { Some(Value::String(path)) => path.clone(), _ => String::new() };
        let name = path.rsplit('/').next().unwrap_or(&path);
        let prompt = format!("{name} changed on disk; really edit the buffer? (y, n, r or C-h) ");
        if self.output.lock_recover().is_some() {
            self.ui.call("message", vec![Value::String(prompt)])?;
            return Err(Error::plain("Cannot resolve conflict in batch mode"));
        }
        let supersession = |reason: &str| {
            Error::new(
                "file-supersession",
                vec![
                    Value::String(reason.to_string()),
                    Value::String(path.clone()),
                ],
            )
        };
        loop {
            let key = self
                .ui
                .call("read-key", vec![Value::String(prompt.clone())])?;
            match key {
                Value::String(key) if key == "y" => {
                    let mut editor = self.editor.lock_recover();
                    let buffer = editor.current_buffer_mut();
                    buffer.allow_supersession();
                    // 保存すると, 今のファイルは, バックアップになる
                    buffer.set_backed_up(false);
                    drop(editor);
                    return self
                        .ui
                        .call(
                            "message",
                            vec![Value::String(
                            "File on disk now will become a backup file if you save these changes."
                                .to_string(),
                        )],
                        )
                        .map(|_| ());
                }
                Value::String(key) if key == "n" => {
                    return Err(supersession("File changed on disk"))
                }
                Value::String(key) if key == "r" => {
                    let text =
                        std::fs::read_to_string(&path).map_err(|e| Error::open_input(&e, &path))?;
                    let mut editor = self.editor.lock_recover();
                    let buffer = editor.current_buffer_mut();
                    // 読み直すのは, 確かめずに (更新時刻を合わせてから)
                    files::set_visited_file_modtime(buffer);
                    replace_text(buffer, &text);
                    buffer.set_modified(false);
                    return Err(supersession("File reverted"));
                }
                Value::String(key) if key == "?" || key == "C-h" => {
                    self.ui.call(
                        "message",
                        vec![Value::String(
                            "y: edit the buffer anyway, n: do not edit, r: revert the buffer from the file"
                                .to_string(),
                        )],
                    )?;
                }
                _ => {}
            }
        }
    }
}

/// 操作の結果.
enum Outcome {
    /// 評価器に返す値.
    Value(Value),
    /// 画面に出すメッセージと, 評価器に返す値.
    Message(String, Value),
}

/// 偽の値 (Emacs の nil).
fn nil() -> Value {
    Value::Boolean(false)
}

/// 位置の値 (1 から数える) を返します.
fn at(pos: usize) -> Value {
    Value::Number(pos as f64 + 1.0)
}

/// `indent-sexp` で字下げする式の終わり: 点の後ろの式の終わり. 終わりが行の途中で, 行の終わりが式の中なら, 行の終わりを越える式まで.
fn sexp_end_for_indent(source: &Source, point: usize) -> Result<usize, Error> {
    // 点が, `(` の直後の文字の途中で, そのシンボルの後ろに式が無ければ (行末かコメントまで), Emacs はエラーにする
    let symbol = |c: Option<char>| c.is_some_and(|c| !indent::delimiter(c));
    if point > 0 && symbol(source.char_at(point - 1)) && symbol(source.char_at(point)) {
        let mut start = point;
        while start > 0 && symbol(source.char_at(start - 1)) {
            start -= 1;
        }
        let mut stop = point;
        while symbol(source.char_at(stop)) {
            stop += 1;
        }
        let mut rest = stop;
        while matches!(source.char_at(rest), Some(' ' | '\t')) {
            rest += 1;
        }
        if start > 0
            && source.char_at(start - 1) == Some('(')
            && matches!(source.char_at(rest), None | Some('\n' | ';'))
        {
            return Err("End position is smaller than start position"
                .to_string()
                .into());
        }
    }
    let mut end = forward_sexp(source, point).map_err(Error::from)?;
    let mut eol = end;
    while eol < source.size() && source.char_at(eol) != Some('\n') {
        eol += 1;
    }
    // 行の終わりが式の中にあれば, 行の終わりを越えるまで, 式を読み続ける (読めなければそこまで)
    if end < eol && source.parse_state(eol).depth > source.parse_state(end).depth {
        while end < eol {
            match forward_sexp(source, end) {
                Ok(next) if next > end => end = next,
                _ => break,
            }
        }
    }
    Ok(end)
}

/// 字下げの計画を, バッファに行います (後ろの変更から). カーソルは, 計画にあればそこへ, 無ければ変更から写す.
fn apply_plan(b: &mut Buffer, point: usize, plan: Plan) -> Result<(), Error> {
    let cursor = plan
        .cursor
        .unwrap_or_else(|| indent::map_pos(&plan.edits, point, true));
    for e in plan.edits.iter().rev() {
        b.delete_region(e.from, e.to)?;
        b.insert_at(e.from, &e.insert)?;
    }
    b.set_point(cursor);
    Ok(())
}

/// 動いた先の位置の値. 失敗したら, Emacs と同じに, 動いた所にカーソルを置いて, 失敗にする.
fn moved(b: &mut Buffer, result: Result<usize, MotionError>) -> Result<Value, Error> {
    match result {
        Ok(found) => Ok(at(found)),
        Err(e) => {
            b.set_point(e.point);
            Err(e.error)
        }
    }
}

/// 位置の数を Lisp の値にする関数.
type Position = fn(usize) -> Value;

/// 直前に合った所を見る: 文字列を探した後は文字列の中の位置 (0 から), 本文を探した後はバッファの位置 (1 から).
fn match_view(ed: &Editor) -> (Vec<Option<(usize, usize)>>, Position) {
    match ed.latest_match() {
        (data, true) => (data, |p| Value::Number(p as f64)),
        (data, false) => (data, at),
    }
}

/// 位置があれば位置の値. 無ければ nil.
fn at_opt(pos: Option<usize>) -> Value {
    pos.map_or_else(nil, at)
}

/// 引数の数を取り出します.
fn number(_op: &str, args: &[Value], i: usize) -> Result<f64, Error> {
    match args.get(i) {
        Some(Value::Number(n)) => Ok(*n),
        other => Err(Error::wrong_type(
            "integer-or-marker-p",
            other.unwrap_or(&Value::Nil),
        )),
    }
}

/// `frame--publish` のフレーム 1 つ (`(NAME CONFIGURATION TABS TAB)`) を読みます.
fn frame_info(op: &str, item: &Value) -> Result<FrameInfo, Error> {
    let fields = match item {
        Value::List(fields) if fields.len() == 4 => fields.to_vec(),
        _ => return Err(format!("{op}: a frame must be (NAME CONFIGURATION TABS TAB)").into()),
    };
    Ok(FrameInfo {
        name: text(op, &fields, 0)?.to_string(),
        configuration: match fields[1] {
            Value::Number(id) => Some(id as usize),
            _ => None,
        },
        tabs: match &fields[2] {
            Value::List(names) => names
                .iter()
                .map(|name| text(op, std::slice::from_ref(name), 0).map(str::to_string))
                .collect::<Result<_, _>>()?,
            _ => Vec::new(),
        },
        tab: int(op, &fields, 3)?.max(0) as usize,
    })
}

/// 綴りを確かめる語を `(BEGIN END WORD)` にします (無ければ `#f`).
fn spell_place(word: Option<SpellWord>) -> Value {
    word.map_or(Value::Boolean(false), |word| {
        Value::List(vec![at(word.from), at(word.to), Value::String(word.text)].into())
    })
}

/// サーバーに起きたことを, Lisp のリストにします (`server--next-event`).
fn server_event(event: Event) -> Value {
    let list = |items: Vec<Value>| Value::List(items.into());
    let (id, request) = match event {
        Event::Gone(id) => return list(vec![Value::Number(id as f64)]),
        Event::Request(id, request) => (id, request),
    };
    let place = |n: Option<usize>| n.map_or(Value::Boolean(false), |n| Value::Number(n as f64));
    let files = request.files.into_iter().map(|file| {
        list(vec![
            Value::String(file.name),
            place(file.line),
            place(file.column),
        ])
    });
    list(vec![
        Value::Number(id as f64),
        request.dir.map_or(Value::Boolean(false), Value::String),
        list(files.collect()),
        list(request.evals.into_iter().map(Value::String).collect()),
        Value::Boolean(request.create_frame),
        Value::Boolean(request.nowait),
        Value::Boolean(request.tty),
    ])
}

/// `set-line-changes` の変わった所 1 つ (`(LINE COUNT KIND)`) を読みます.
fn line_change(op: &str, item: &Value) -> Result<(usize, usize, ChangeKind), Error> {
    if let Value::List(fields) = item {
        if let [Value::Number(line), Value::Number(count), Value::Symbol(kind)] = &fields[..] {
            if let Some(kind) = ChangeKind::from_name(kind) {
                return Ok((*line as usize, *count as usize, kind));
            }
        }
    }
    Err(format!("{op}: a change must be (LINE COUNT KIND)").into())
}

/// 整数を取り出します (小数は切り捨てる).
fn int(op: &str, args: &[Value], i: usize) -> Result<i64, Error> {
    number(op, args, i).map(|n| n as i64)
}

/// 省ける整数 (無いか nil なら既定の値).
fn int_or(op: &str, args: &[Value], i: usize, default: i64) -> Result<i64, Error> {
    match args.get(i) {
        Some(v) if v.is_non_nil() => int(op, args, i),
        _ => Ok(default),
    }
}

/// 端末の行数か桁数 (2 以上, 1000 まで).
fn term_size(op: &str, args: &[Value], index: usize) -> Result<u16, Error> {
    Ok(int(op, args, index)?.clamp(2, 1000) as u16)
}

/// 位置の引数 (1 から数える) を, 0 から数える位置にします (1 より小さければ 0).
fn pos(op: &str, args: &[Value], i: usize) -> Result<usize, Error> {
    number(op, args, i).map(|n| (n as i64 - 1).max(0) as usize)
}

/// 使えないテキストプロパティのエラー.
fn unsupported_property(property: &str) -> Error {
    Error::new(
        "error",
        vec![Value::String(format!(
            "Unsupported text property: {property}"
        ))],
    )
}

/// 範囲の 2 つの位置の引数 (1 から数える) を, 小さい順に, 0 から数える位置にします.
/// `limit` (0 から数える, 始めと終わり) の外なら, Emacs と同じく `args-out-of-range`
/// (引数の順のまま. `buffer` があれば, バッファの名前を添える).
fn region(
    buffer: Option<&str>,
    limit: (usize, usize),
    op: &str,
    args: &[Value],
    i: usize,
) -> Result<(usize, usize), Error> {
    let (a, b) = (int(op, args, i)?, int(op, args, i + 1)?);
    let (from, to) = (a.min(b), a.max(b));
    if from < limit.0 as i64 + 1 || to > limit.1 as i64 + 1 {
        let mut data = Vec::new();
        if let Some(name) = buffer {
            data.push(Value::Symbol(format!("#<buffer {name}>")));
        }
        data.extend([Value::Number(a as f64), Value::Number(b as f64)]);
        return Err(Error::args_out_of_range(data));
    }
    Ok((from as usize - 1, to as usize - 1))
}

/// 省ける位置の引数.
fn pos_opt(op: &str, args: &[Value], i: usize) -> Result<Option<usize>, Error> {
    match args.get(i) {
        Some(v) if v.is_non_nil() => pos(op, args, i).map(Some),
        _ => Ok(None),
    }
}

/// 文字列の引数.
fn text<'a>(_op: &str, args: &'a [Value], i: usize) -> Result<&'a str, Error> {
    match args.get(i) {
        Some(Value::String(s)) => Ok(s),
        other => Err(Error::wrong_type("stringp", other.unwrap_or(&Value::Nil))),
    }
}

/// 省ける文字列の引数 (無いか nil なら `None`).
fn text_opt<'a>(op: &str, args: &'a [Value], i: usize) -> Result<Option<&'a str>, Error> {
    match args.get(i) {
        Some(v) if v.is_non_nil() => text(op, args, i).map(Some),
        _ => Ok(None),
    }
}

/// 名前か記号の引数.
fn name<'a>(op: &str, args: &'a [Value], i: usize) -> Result<&'a str, Error> {
    match args.get(i) {
        Some(Value::String(s) | Value::Symbol(s)) => Ok(s),
        _ => Err(format!("{op} expects a name").into()),
    }
}

/// バッファの引数 (名前. 無いか nil なら今のバッファ) を, 名前にします.
fn buffer_name(editor: &Editor, op: &str, args: &[Value], i: usize) -> Result<String, Error> {
    Ok(match text_opt(op, args, i)? {
        Some(name) => name.to_string(),
        None => editor.current_buffer_name().to_string(),
    })
}

/// ウィンドウの引数 (無いか nil なら選んでいるウィンドウ).
fn window(editor: &Editor, op: &str, args: &[Value], i: usize) -> Result<usize, Error> {
    match args.get(i) {
        Some(v) if v.is_non_nil() => Ok(int(op, args, i)? as usize),
        _ => Ok(editor.selected_window()),
    }
}

/// 文字の引数 (1 文字の文字列か, 文字の番号).
fn character(op: &str, args: &[Value], i: usize) -> Result<char, Error> {
    match args.get(i) {
        Some(Value::String(s)) if s.chars().count() == 1 => Ok(s.chars().next().unwrap()),
        Some(Value::Number(n)) => {
            char::from_u32(*n as u32).ok_or(format!("{op}: invalid character").into())
        }
        _ => Err(format!("{op} expects a character").into()),
    }
}

/// 構文の種類の文字 (Emacs の `char-syntax`).
fn class_char(class: Class) -> &'static str {
    match class {
        Class::Space => " ",
        Class::Punct => ".",
        Class::Word => "w",
        Class::Symbol => "_",
        Class::Open => "(",
        Class::Close => ")",
        Class::Str => "\"",
        Class::Escape => "\\",
        Class::Prefix => "'",
        Class::CommentStart => "<",
        Class::CommentEnd => ">",
    }
}

/// 元に戻す記録を, 評価器の値にします (Emacs の `buffer-undo-list`. ドット対は無いので 2 つの要素のリスト).
/// 入れた文字は `(開始 終了)`, 消した文字は `(文字 位置)` (カーソルが終わりにあったときは, 位置が負), 区切りは nil.
fn entry_value(entry: &UndoEntry) -> Value {
    match entry {
        UndoEntry::Insert { pos, len } => {
            Value::List(vec![at(*pos), at(pos + len)].into_iter().collect())
        }
        UndoEntry::Delete {
            pos,
            text,
            point_at_end,
        } => {
            let position = (*pos as f64 + 1.0) * if *point_at_end { -1.0 } else { 1.0 };
            Value::List(
                vec![Value::String(text.clone()), Value::Number(position)]
                    .into_iter()
                    .collect(),
            )
        }
        UndoEntry::Point(pos) => at(*pos),
        UndoEntry::Boundary => nil(),
    }
}

/// 評価器の値を, 元に戻す記録にします.
fn value_entry(value: &Value) -> Result<UndoEntry, Error> {
    let invalid = || "primitive-undo: invalid undo entry".to_string();
    match value {
        Value::Boolean(false) | Value::Nil => Ok(UndoEntry::Boundary),
        Value::Number(n) if *n >= 1.0 => Ok(UndoEntry::Point(*n as usize - 1)),
        Value::List(items) => match &items[..] {
            [Value::Number(a), Value::Number(b)] if *a >= 1.0 && b >= a => Ok(UndoEntry::Insert {
                pos: *a as usize - 1,
                len: (*b - *a) as usize,
            }),
            [Value::String(text), Value::Number(p)] if *p != 0.0 => Ok(UndoEntry::Delete {
                pos: p.abs() as usize - 1,
                text: text.clone(),
                point_at_end: *p < 0.0,
            }),
            _ => Err(invalid().into()),
        },
        _ => Err(invalid().into()),
    }
}

impl<U: Host> EditorHost<U> {
    /// 受け持つ操作を動かします. 受け持たない操作なら `None`.
    fn dispatch(
        &self,
        ed: &mut Editor,
        op: &str,
        args: &[Value],
    ) -> Result<Option<Outcome>, Error> {
        // 窓, バッファの一覧, kill-ring, 前置引数, ファイル
        if let Some(outcome) = self.editor_op(ed, op, args)? {
            return Ok(Some(outcome));
        }
        // 今のバッファ
        Ok(self.buffer_op(ed, op, args)?.map(Outcome::Value))
    }

    /// エディタ全体に対する操作. 当たらなければ `None`.
    fn editor_op(
        &self,
        ed: &mut Editor,
        op: &str,
        args: &[Value],
    ) -> Result<Option<Outcome>, Error> {
        let value = match op {
            "buffer-list" => Value::List(ed.buffer_list().into_iter().map(Value::String).collect()),
            "buffer-list-by-creation" => Value::List(
                ed.buffer_list_by_creation()
                    .into_iter()
                    .map(Value::String)
                    .collect(),
            ),
            "get-buffer" => ed
                .get_buffer(text(op, args, 0)?)
                .map_or_else(nil, |b| Value::String(b.name().to_string())),
            "get-buffer-create" => {
                Value::String(ed.get_buffer_create(text(op, args, 0)?).name().to_string())
            }
            "generate-new-buffer-name" => Value::String(ed.generate_new_buffer_name(
                text(op, args, 0)?,
                args.get(1).and_then(|v| match v {
                    Value::String(s) => Some(s.as_str()),
                    _ => None,
                }),
            )),
            "rename-buffer" => Value::String(
                ed.rename_buffer(text(op, args, 0)?, args.get(1).is_some_and(Value::is_true))?,
            ),
            "barf-if-buffer-read-only" => {
                ed.current_buffer().ensure_writable()?;
                Value::Nil
            }
            "buffer-read-only" => Value::Boolean(ed.current_buffer().read_only()),
            "local-key-binding" => {
                let keys = crate::keymap::from_dom_keys(&crate::scheme::keys::to_dom_keys(text(
                    op, args, 0,
                )?)?);
                ed.current_buffer()
                    .local_keys()
                    .iter()
                    .find(|(k, _)| *k == keys)
                    .map_or(Value::Boolean(false), |(_, command)| {
                        Value::String(command.clone())
                    })
            }
            "local-key-commands" => Value::List(
                crate::keymap::buffer_keymap(ed.current_buffer())
                    .bindings()
                    .into_iter()
                    .map(|(_, command)| Value::String(command))
                    .collect(),
            ),
            "set-preview-overlays" => {
                let mut previews = Vec::new();
                if let Some(Value::List(items)) = args.first() {
                    for item in items.iter() {
                        let Value::List(entry) = item else {
                            continue;
                        };
                        if let [Value::Number(from), Value::Number(to), Value::String(text)] =
                            &**entry
                        {
                            // 位置は 1 から
                            let start = (*from as usize).saturating_sub(1);
                            let end = (*to as usize).saturating_sub(1);
                            previews.push((start, end, text.clone()));
                        }
                    }
                }
                ed.current_buffer_mut().set_previews(previews);
                Value::Nil
            }
            "text-scale--amount" => Value::Number(f64::from(ed.current_buffer().text_scale())),
            "text-scale--set" => {
                let amount = number(op, args, 0)? as i32;
                ed.current_buffer_mut().set_text_scale(amount);
                Value::Nil
            }
            "set-buffer-read-only" => {
                ed.current_buffer_mut()
                    .set_read_only(args.first().is_some_and(Value::is_true));
                Value::Nil
            }
            "buffer-minor-mode-p" => {
                Value::Boolean(ed.current_buffer().minor_mode(name(op, args, 0)?))
            }
            "set-buffer-minor-mode" => {
                let mode = name(op, args, 0)?.to_string();
                ed.current_buffer_mut()
                    .set_minor_mode(&mode, args.get(1).is_some_and(Value::is_non_nil));
                Value::Nil
            }
            "buffer-display-setting" => {
                let local = ed.current_buffer().local_display();
                let found = match name(op, args, 0)? {
                    "truncate-lines" => local.truncate_lines.map(Value::Boolean),
                    "selective-display" => local.selective_display.map(|n| match n {
                        Some(n) => Value::Number(n as f64),
                        None => Value::Boolean(false),
                    }),
                    other => return Err(format!("{op}: unknown setting {other}").into()),
                };
                found.unwrap_or_else(|| args.get(1).cloned().unwrap_or(Value::Nil))
            }
            "set-buffer-display-setting" => {
                let mut local = ed.current_buffer().local_display();
                let value = args.get(1).cloned().unwrap_or(Value::Nil);
                match name(op, args, 0)? {
                    "truncate-lines" => local.truncate_lines = Some(value.is_non_nil()),
                    "selective-display" => {
                        local.selective_display = Some(match value {
                            Value::Number(n) if n >= 0.0 => Some(n as usize),
                            _ => None,
                        })
                    }
                    other => return Err(format!("{op}: unknown setting {other}").into()),
                }
                ed.current_buffer_mut().set_local_display(local);
                Value::Nil
            }
            "visual-row-starts" => {
                let width = match args.first() {
                    Some(Value::Number(n)) if *n >= 1.0 => *n as usize,
                    _ => return Err(format!("{op}: the width must be positive").into()),
                };
                let word =
                    ed.global_mode("visual-line") || ed.current_buffer().minor_mode("visual-line");
                let b = ed.current_buffer();
                let line = b.line_of_position(b.point());
                // Lisp の位置は 1 から
                let start = b.line_start_position(line) + 1;
                let starts = std::iter::once(0)
                    .chain(crate::view::wrap_starts(&b.line_text(line), width, word))
                    .map(|n| Value::Number((start + n) as f64))
                    .collect::<Vec<_>>();
                Value::List(starts.into())
            }
            "global-minor-mode-p" => Value::Boolean(ed.global_mode(name(op, args, 0)?)),
            "set-global-minor-mode" => {
                let mode = name(op, args, 0)?.to_string();
                ed.set_global_mode(&mode, args.get(1).is_some_and(Value::is_non_nil));
                Value::Nil
            }
            "generate-new-buffer" => Value::String(ed.generate_new_buffer(text(op, args, 0)?)),
            "set-buffer" => {
                let name = text(op, args, 0)?;
                ed.set_buffer(name)?;
                Value::String(name.to_string())
            }
            "current-buffer" => Value::String(ed.current_buffer_name().to_string()),
            "kill-buffer" => {
                let name = buffer_name(ed, op, args, 0)?;
                let buffer = ed
                    .get_buffer(&name)
                    .ok_or_else(|| format!("No such buffer: {name}"))?;
                if buffer.file().is_some() && buffer.modified() {
                    return Err(format!("Buffer {name} is modified").into());
                }
                ed.kill_buffer(&name)?;
                Value::Boolean(true)
            }
            "kill-new" => {
                ed.kill_ring.kill_new(
                    text(op, args, 0)?,
                    args.get(1).is_some_and(Value::is_non_nil),
                );
                Value::Nil
            }
            "kill-append" => {
                ed.kill_ring.kill_append(
                    text(op, args, 0)?,
                    args.get(1).is_some_and(Value::is_non_nil),
                );
                Value::Nil
            }
            "start-kbd-macro" => {
                ed.kbd_macro
                    .start(args.first().is_some_and(Value::is_non_nil))?;
                // マクロを動かしている間は, 知らせない (Emacs と同じ)
                if ed.executing_kbd_macro {
                    return Ok(Some(Outcome::Value(Value::Nil)));
                }
                let text = "Defining kbd macro...".to_string();
                return Ok(Some(Outcome::Message(text, Value::Nil)));
            }
            "end-kbd-macro" => {
                ed.kbd_macro.end()?;
                if ed.executing_kbd_macro {
                    return Ok(Some(Outcome::Value(Value::Nil)));
                }
                let text = "Keyboard macro defined".to_string();
                return Ok(Some(Outcome::Message(text, Value::Nil)));
            }
            "kbd-macro-last" => Value::List(
                ed.kbd_macro
                    .last()
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
            "kbd-macro-defining-p" => Value::Boolean(ed.kbd_macro.defining()),
            "kill-ring-length" => Value::Number(ed.kill_ring.len() as f64),
            "current-kill" => {
                let n = int(op, args, 0)?;
                let keep = args.get(1).is_some_and(Value::is_non_nil);
                Value::String(ed.kill_ring.current_kill(n, keep)?)
            }
            "current-prefix-arg" => match ed.prefix_arg {
                None => nil(),
                Some(PrefixArg::Minus) => Value::Symbol("-".to_string()),
                Some(PrefixArg::Universal(n)) => {
                    Value::List(vec![Value::Number(n as f64)].into_iter().collect())
                }
                Some(PrefixArg::Number(n)) => Value::Number(n as f64),
            },
            "set-current-prefix-arg" => {
                ed.prefix_arg = prefix_arg_of(op, args.first())?;
                Value::Nil
            }
            "prefix-numeric-value" => {
                Value::Number(prefix_numeric_value(prefix_arg_of(op, args.first())?) as f64)
            }
            "selected-window" => Value::Number(ed.selected_window() as f64),
            "window-screen-list" => Value::List(
                ed.window_list()
                    .into_iter()
                    .map(|w| Value::Number(w as f64))
                    .collect(),
            ),
            "split-window" | "split-root-window" => {
                let direction = match args.first() {
                    Some(v) if v.is_non_nil() => match name(op, args, 0)? {
                        "below" | "below-sides" => Direction::Below,
                        "right" | "right-sides" => Direction::Right,
                        other => return Err(format!("{op}: unknown direction {other}").into()),
                    },
                    _ => Direction::Below,
                };
                let new = if op == "split-window" {
                    ed.split_window(direction)
                } else {
                    ed.split_root_window(direction)
                };
                Value::Number(new as f64)
            }
            "window-balance" => {
                ed.balance_windows();
                Value::Nil
            }
            "window-resize" => {
                let w = window(ed, op, args, 0)?;
                let horizontal = args.get(2).is_some_and(Value::is_non_nil);
                ed.resize_window(w, int(op, args, 1)?, horizontal)?;
                Value::Nil
            }
            "window-total-height" | "window-total-width" => {
                let w = window(ed, op, args, 0)?;
                let size = if op == "window-total-height" {
                    ed.window_total_height(w)
                } else {
                    ed.window_total_width(w)
                };
                Value::Number(size.ok_or_else(|| format!("No such window: {w}"))? as f64)
            }
            "window-dedicated-p" => {
                let w = window(ed, op, args, 0)?;
                match ed.dedicated.get(&w).map(String::as_str) {
                    None => Value::Boolean(false),
                    Some("t") => Value::Boolean(true),
                    Some(flag) => Value::Symbol(flag.to_string()),
                }
            }
            "set-window-dedicated-p" => {
                let w = window(ed, op, args, 0)?;
                match args.get(1) {
                    None | Some(Value::Nil) | Some(Value::Boolean(false)) => {
                        ed.dedicated.remove(&w);
                    }
                    Some(Value::Symbol(flag)) if flag != "t" => {
                        ed.dedicated.insert(w, flag.clone());
                    }
                    Some(_) => {
                        ed.dedicated.insert(w, "t".to_string());
                    }
                }
                args.get(1).cloned().unwrap_or(Value::Nil)
            }
            "window-edges" => {
                let w = window(ed, op, args, 0)?;
                let edges = ed
                    .window_edges(w)
                    .ok_or_else(|| format!("No such window: {w}"))?;
                Value::List(edges.iter().map(|&n| Value::Number(n as f64)).collect())
            }
            "delete-window" => {
                let w = window(ed, op, args, 0)?;
                ed.delete_window(w)?;
                Value::Nil
            }
            "set-tab-bar" => {
                let names = match args.first() {
                    Some(Value::List(items)) => items
                        .iter()
                        .map(|item| match item {
                            Value::String(name) => Ok(name.clone()),
                            _ => Err(format!("{op}: tab names must be strings")),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => Vec::new(),
                };
                ed.set_tab_bar(names, int(op, args, 1)?.max(0) as usize);
                Value::Nil
            }
            // フレームの一覧 ((名前 設定 タブの名前 タブの番号) のリスト) と, 選んでいるフレームの位置
            "frame--publish" => {
                let frames = match args.first() {
                    Some(Value::List(items)) => items
                        .iter()
                        .map(|item| frame_info(op, item))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => Vec::new(),
                };
                ed.set_frames(frames, int(op, args, 1)?.max(0) as usize);
                Value::Nil
            }
            "current-window-configuration" => Value::Number(ed.save_window_configuration() as f64),
            "window-state-get" => window_state(ed, ed.layout()),
            "window-state-put" => {
                let mut buffers = std::collections::BTreeMap::new();
                let mut selected = None;
                let state = args.first().cloned().unwrap_or(Value::Nil);
                let layout = window_layout(ed, &state, &mut buffers, &mut selected)?;
                let selected = selected.unwrap_or_else(|| layout.window_ids()[0]);
                ed.set_layout(layout, buffers, selected)?;
                Value::Nil
            }
            "set-window-configuration" => {
                ed.restore_window_configuration(int(op, args, 0)?.max(0) as usize)?;
                nil()
            }
            "delete-other-windows" => {
                ed.delete_other_windows();
                Value::Nil
            }
            "other-window" => {
                ed.other_window(int_or(op, args, 0, 1)?);
                Value::Nil
            }
            "select-window" => {
                ed.select_window(int(op, args, 0)? as usize)?;
                Value::Nil
            }
            "set-window-buffer" => {
                let w = window(ed, op, args, 0)?;
                ed.set_window_buffer(w, text(op, args, 1)?)?;
                Value::Nil
            }
            "window-buffer" => {
                let w = window(ed, op, args, 0)?;
                ed.window_buffer(w)
                    .map(|b| Value::String(b.to_string()))
                    .ok_or_else(|| format!("No such window: {w}"))?
            }
            "window-prev-buffers" => {
                let w = window(ed, op, args, 0)?;
                Value::List(
                    ed.window_prev_buffers(w)
                        .into_iter()
                        .map(Value::String)
                        .collect(),
                )
            }
            "window-hscroll" => {
                let w = window(ed, op, args, 0)?;
                Value::Number(ed.window_hscroll(w) as f64)
            }
            "set-window-hscroll" => {
                let w = window(ed, op, args, 0)?;
                let columns = int(op, args, 1)?.max(0) as usize;
                ed.set_window_hscroll(w, columns);
                Value::Number(columns as f64)
            }
            "window-next-buffers" => {
                let w = window(ed, op, args, 0)?;
                Value::List(
                    ed.window_next_buffers(w)
                        .into_iter()
                        .map(Value::String)
                        .collect(),
                )
            }
            "window-show-history-buffer" => {
                let w = window(ed, op, args, 0)?;
                let forward = args.get(2).is_some_and(Value::is_non_nil);
                ed.show_history_buffer(w, text(op, args, 1)?, forward)?;
                Value::Nil
            }
            "window-display-created-p" => {
                let w = window(ed, op, args, 0)?;
                Value::Boolean(ed.window_display_created(w))
            }
            "bury-buffer-internal" => {
                ed.bury_buffer(text(op, args, 0)?);
                Value::Nil
            }
            "window-forget-prev-buffer" => {
                let w = window(ed, op, args, 0)?;
                ed.forget_prev_buffer(w, text(op, args, 1)?);
                Value::Nil
            }
            "pop-to-buffer-same-window" => {
                let name = text(op, args, 0)?;
                ed.get_buffer_create(name);
                let w = ed.selected_window();
                ed.set_window_buffer(w, name)?;
                ed.select_window(w)?;
                Value::Nil
            }
            "display-buffer" => {
                let name = text(op, args, 0)?.to_string();
                ed.get_buffer_create(&name);
                // 別のウィンドウ (専用でないもの) に出す. 無ければ, 分ける
                let before = ed.window_list().len();
                let target = ed.window_for_display();
                ed.set_window_buffer(target, &name)?;
                if ed.window_list().len() > before {
                    ed.note_display_created(target, &name);
                }
                if let Some(line) = pos_opt(op, args, 1)? {
                    let buffer = ed.get_buffer_mut(&name).unwrap();
                    buffer.set_point(0);
                    buffer.forward_line(line as i64);
                }
                Value::Nil
            }
            "insert-file-contents" => {
                // (insert-file-contents FILENAME [VISIT]): 返すのは (FILENAME 文字の数)
                let path = text(op, args, 0)?.to_string();
                let visit = args.get(1).is_some_and(Value::is_non_nil);
                let b = ed.current_buffer_mut();
                b.ensure_writable()?;
                let count = files::insert_file_contents(b, &path, visit)?;
                Value::List(
                    vec![Value::String(path), Value::Number(count as f64)]
                        .into_iter()
                        .collect(),
                )
            }
            "write-region" => {
                // (write-region START END FILENAME [APPEND VISIT]): START が nil なら全て, 文字列なら, その文字列
                let path = text(op, args, 2)?.to_string();
                let append = args.get(3).is_some_and(Value::is_non_nil);
                let visit = match args.get(4) {
                    Some(Value::String(file)) => Some(file.clone()),
                    Some(v) if v.is_non_nil() => Some(path.clone()),
                    _ => None,
                };
                let region = match args.first() {
                    Some(Value::String(s)) => files::Region::Text(s),
                    Some(v) if v.is_non_nil() => {
                        files::Region::Range(pos(op, args, 0)?, pos(op, args, 1)?)
                    }
                    _ => files::Region::Whole,
                };
                files::write_region(
                    ed.current_buffer_mut(),
                    region,
                    &path,
                    append,
                    visit.as_deref(),
                )?;
                // Emacs は, 訪れるファイルの名前を出す (バッチモードでは出さない)
                if self.output.lock_recover().is_some() {
                    return Ok(Some(Outcome::Value(Value::Nil)));
                }
                return Ok(Some(Outcome::Message(
                    format!("Wrote {}", visit.unwrap_or(path)),
                    Value::Nil,
                )));
            }
            "files--set-buffer-file-name" => {
                // (files--set-buffer-file-name FILENAME): バッファが訪れるファイルを変える (Emacs の (setq buffer-file-name ...)).
                // nil なら訪れない. 変えたら, バックアップを作り直せるようにする
                let file = text_opt(op, args, 0)?.map(str::to_string);
                let b = ed.current_buffer_mut();
                if b.file() != file.as_deref() {
                    b.set_backed_up(false);
                    // 別のファイルの更新時刻とは, 比べない
                    b.set_visited_modtime(None);
                }
                b.set_file(file);
                Value::Nil
            }
            "verify-visited-file-modtime" => {
                Value::Boolean(files::verify_visited_file_modtime(ed.current_buffer()))
            }
            "set-visited-file-modtime" => {
                files::set_visited_file_modtime(ed.current_buffer_mut());
                Value::Nil
            }
            "files--buffer-backed-up-p" => Value::Boolean(ed.current_buffer().backed_up()),
            "files--set-buffer-backed-up" => {
                let flag = args.first().is_some_and(Value::is_non_nil);
                ed.current_buffer_mut().set_backed_up(flag);
                Value::Nil
            }
            // 書いたバッファの数を返す (知らせるのは, Lisp の do-auto-save)
            "do-auto-save" => Value::Number(files::auto_save(ed) as f64),
            "files--set-auto-save-list" => {
                let list = files::session_list_name(text(op, args, 0)?);
                ed.auto_save_list = Some(std::path::PathBuf::from(&list));
                Value::String(list)
            }
            "push-mark" => {
                let name = ed.current_buffer_name().to_string();
                let b = ed.current_buffer_mut();
                let p = pos_opt(op, args, 0)?.unwrap_or(b.point());
                b.push_mark(p, args.get(2).is_some_and(Value::is_non_nil));
                // 前に履歴に入れたマークが同じバッファでなければ, バッファをまたぐ履歴にも入れる
                if ed
                    .global_mark_ring
                    .first()
                    .is_none_or(|(top, _)| *top != name)
                {
                    let b = ed.current_buffer_mut();
                    let id = b.marker_new(p);
                    ed.global_mark_ring.insert(0, (name, id));
                    ed.global_mark_ring.truncate(GLOBAL_MARK_RING_MAX);
                }
                // 第 2 引数 (NOMSG) が無ければ, Emacs は "Mark set" と出す
                if !args.get(1).is_some_and(Value::is_non_nil) && !ed.executing_kbd_macro {
                    return Ok(Some(Outcome::Message("Mark set".to_string(), Value::Nil)));
                }
                Value::Nil
            }
            "global-mark-pop" => {
                // 先頭のマークの場所を返し, 履歴の最後に回す (消えたバッファのマークは, 捨てる)
                let ring = std::mem::take(&mut ed.global_mark_ring);
                let mut ring: Vec<(String, usize)> = ring
                    .into_iter()
                    .filter(|(name, id)| {
                        ed.get_buffer(name)
                            .is_some_and(|b| b.marker_position(*id).is_some())
                    })
                    .collect();
                if ring.is_empty() {
                    return Err("No global mark set".to_string().into());
                }
                let (name, id) = ring.remove(0);
                let position = ed.get_buffer(&name).unwrap().marker_position(id).unwrap();
                ring.push((name.clone(), id));
                ed.global_mark_ring = ring;
                Value::List(
                    vec![Value::String(name), at(position)]
                        .into_iter()
                        .collect(),
                )
            }
            _ => return Ok(None),
        };
        Ok(Some(Outcome::Value(value)))
    }

    /// 今のバッファに対する操作.
    fn buffer_op(&self, ed: &mut Editor, op: &str, args: &[Value]) -> Result<Option<Value>, Error> {
        // 名前でバッファを引く操作は, ここで先に済ませる
        match op {
            "spelling-unknown-words" => {
                let (from, to) = (pos(op, args, 0)?, pos(op, args, 1)?);
                let prog = args.get(2).is_some_and(Value::is_non_nil);
                // 打っている途中の語は除く
                let skip = match args.get(3) {
                    Some(Value::Number(_)) => Some(pos(op, args, 3)?),
                    _ => None,
                };
                let mut seen = HashSet::new();
                let words = ed.current_buffer().spell_words(from, to, prog);
                let unknown = words
                    .into_iter()
                    .filter(|word| Some(word.to) != skip)
                    .filter(|word| ed.spelling.status(&word.text).is_none())
                    .filter(|word| seen.insert(word.text.clone()))
                    .map(|word| Value::String(word.text))
                    .collect();
                return Ok(Some(Value::List(unknown)));
            }
            "spelling-next-error" => {
                let (from, to) = (pos(op, args, 0)?, pos(op, args, 1)?);
                let prog = args.get(2).is_some_and(Value::is_non_nil);
                let words = ed.current_buffer().spell_words(from, to, prog);
                let wrong = words
                    .into_iter()
                    .find(|word| ed.spelling.status(&word.text) == Some(false));
                return Ok(Some(spell_place(wrong)));
            }
            "spelling-word-at" => {
                let at = pos(op, args, 0)?;
                let buffer = ed.current_buffer();
                let words = buffer.spell_words(buffer.begv(), buffer.zv(), false);
                let word = words.into_iter().take_while(|word| word.from <= at).last();
                return Ok(Some(spell_place(word)));
            }
            "spelling-record" => {
                let words: Vec<String> = match &args[0] {
                    Value::List(items) => items
                        .iter()
                        .map(|word| text(op, std::slice::from_ref(word), 0).map(str::to_string))
                        .collect::<Result<_, _>>()?,
                    _ => Vec::new(),
                };
                ed.spelling
                    .record(words, args.get(1).is_some_and(Value::is_non_nil));
                return Ok(Some(Value::Nil));
            }
            "server--listen" => {
                let path = default_socket_path(text(op, args, 0)?);
                ed.server.running = None;
                let server = Server::start(&path, ed.server.wake.clone())?;
                ed.server.running = Some(Arc::new(server));
                return Ok(Some(Value::String(path.to_string_lossy().into_owned())));
            }
            "mcp--listen" => {
                let path = crate::mcp::socket_path(text(op, args, 0)?);
                ed.mcp.running = None;
                let server = crate::mcp::McpServer::start(&path, ed.server.wake.clone())?;
                ed.mcp.running = Some(Arc::new(server));
                return Ok(Some(Value::String(path.to_string_lossy().into_owned())));
            }
            "mcp--close" => {
                ed.mcp.running = None;
                return Ok(Some(Value::Nil));
            }
            "mcp--next" => {
                let next = crate::mcp::next_file(ed);
                return Ok(Some(next.map_or(Value::Boolean(false), |(file, line)| {
                    let line = line.map_or(Value::Boolean(false), |n| Value::Number(n as f64));
                    Value::List(vec![Value::String(file), line].into())
                })));
            }
            "mcp--reply" => {
                let message = text(op, args, 1)?.to_string();
                let ok = args.first().is_some_and(Value::is_non_nil);
                crate::mcp::opened(ed, if ok { Ok(message) } else { Err(message) });
                return Ok(Some(Value::Nil));
            }
            "server--close" => {
                ed.server.running = None;
                return Ok(Some(Value::Nil));
            }
            "server--next-event" => {
                let server = ed.server.running.as_ref();
                let event = server.and_then(|server| server.next_event());
                return Ok(Some(event.map_or(Value::Boolean(false), server_event)));
            }
            "server--send" => {
                let (word, message) = (text(op, args, 1)?, text(op, args, 2)?);
                if let Some(server) = &ed.server.running {
                    server.send(number(op, args, 0)? as u64, word, message);
                }
                return Ok(Some(Value::Nil));
            }
            "server--disconnect" => {
                if let Some(server) = &ed.server.running {
                    server.disconnect(number(op, args, 0)? as u64);
                }
                return Ok(Some(Value::Nil));
            }
            "shell--start" => {
                let (directory, program) = (text(op, args, 0)?, text(op, args, 1)?);
                let buffer = ed.current_buffer_name().to_string();
                let wake = ed.server.wake.clone();
                ed.processes.start(&buffer, directory, program, wake)?;
                return Ok(Some(Value::Nil));
            }
            "term--start" => {
                let (directory, program) = (text(op, args, 0)?, text(op, args, 1)?);
                let size = (term_size(op, args, 2)?, term_size(op, args, 3)?);
                let wake = ed.server.wake.clone();
                let name = ed.current_buffer_name().to_string();
                let mut processes = std::mem::take(&mut ed.processes);
                let started =
                    processes.start_term(ed.current_buffer(), directory, program, size, wake);
                ed.processes = processes;
                started.map_err(|error| format!("{name}: {error}"))?;
                return Ok(Some(Value::Nil));
            }
            "term--output" | "term--resize" => {
                let name = ed.current_buffer_name().to_string();
                let data = if op == "term--output" {
                    text(op, args, 0)?
                } else {
                    let (rows, cols) = (term_size(op, args, 0)?, term_size(op, args, 1)?);
                    let size = (usize::from(rows), usize::from(cols));
                    let unchanged = ed
                        .processes
                        .term(&name)
                        .is_some_and(|term| term.lock_recover().terminal.size() == size);
                    if unchanged {
                        return Ok(Some(Value::Boolean(false)));
                    }
                    ed.processes.resize_term(&name, rows, cols);
                    ""
                };
                let Some(term) = ed.processes.term(&name) else {
                    return Ok(Some(Value::Boolean(false)));
                };
                let mut term = term.lock_recover();
                term.redisplay(ed.current_buffer_mut(), data);
                let reply = term.terminal.take_reply();
                if !reply.is_empty() {
                    ed.processes.send(&name, &reply);
                }
                // 全画面のプログラムの画面は, ウィンドウの上の端に合わせる
                let top = term.terminal.alternate_screen();
                let value = if top {
                    Value::Number(term.start() as f64 + 1.0)
                } else {
                    Value::Boolean(false)
                };
                return Ok(Some(value));
            }
            "term--line-mode" | "term--take-input" => {
                let name = ed.current_buffer_name().to_string();
                let term = ed
                    .processes
                    .term(&name)
                    .ok_or_else(|| "Current buffer has no terminal".to_string())?;
                let mut term = term.lock_recover();
                let input = if op == "term--line-mode" {
                    let on = args.first().is_some_and(Value::is_non_nil);
                    term.set_line_mode(ed.current_buffer_mut(), on)
                } else {
                    term.take_input(ed.current_buffer_mut())
                };
                return Ok(Some(Value::String(input)));
            }
            "eshell--start" => {
                let (directory, line) = (text(op, args, 0)?, text(op, args, 1)?);
                let buffer = ed.current_buffer_name().to_string();
                let wake = ed.server.wake.clone();
                ed.processes.run(&buffer, directory, line, wake)?;
                return Ok(Some(Value::Nil));
            }
            "set-background-work" => {
                ed.background_work = args.first().is_some_and(Value::is_true);
                // 画面のアプリは, 知らせを受けると, `shell-tick` を呼ぶ
                if let (true, Some(crate::server::Wake(wake))) =
                    (ed.background_work, ed.server.wake.clone())
                {
                    wake();
                }
                return Ok(Some(Value::Nil));
            }
            "eshell--mark" => {
                let mark = ed.processes.input_mark(ed.current_buffer_name());
                let value = mark.map_or(Value::Boolean(false), |m| Value::Number(m as f64));
                return Ok(Some(value));
            }
            "eshell--set-mark" => {
                let mark = int(op, args, 0)?.max(0) as usize;
                let buffer = ed.current_buffer_name().to_string();
                ed.processes.set_input_mark(&buffer, mark);
                return Ok(Some(Value::Nil));
            }
            "shell--send" => {
                let data = text(op, args, 0)?;
                let buffer = ed.current_buffer_name().to_string();
                return Ok(Some(Value::Boolean(ed.processes.send(&buffer, data))));
            }
            "shell--mark" => {
                let mark = ed.processes.mark(ed.current_buffer_name());
                let value = mark.map_or(Value::Boolean(false), |m| Value::Number(m as f64));
                return Ok(Some(value));
            }
            "shell--set-mark" => {
                let mark = int(op, args, 0)?.max(0) as usize;
                let buffer = ed.current_buffer_name().to_string();
                ed.processes.set_mark(&buffer, mark);
                return Ok(Some(Value::Nil));
            }
            "acp--start-agent" => {
                // (acp--start-agent COMMAND DIRECTORY MODE AUTH FILES META)
                let (command, directory) = (text(op, args, 0)?, text(op, args, 1)?);
                let how = acp::Options {
                    auth: text(op, args, 3)?.to_string(),
                    files: args.get(4).is_some_and(Value::is_true),
                    read_anywhere: matches!(args.get(4), Some(Value::Symbol(s)) if s == "read-anywhere"),
                    meta: text(op, args, 5)?.to_string(),
                };
                let wake = ed.server.wake.clone();
                let key = ed.current_buffer_name().to_string();
                let mode = text(op, args, 2)?;
                ed.acp.start(&key, command, directory, mode, how, wake)?;
                return Ok(Some(Value::Nil));
            }
            "acp--stop" => {
                // (acp--stop &optional BUFFER)
                let key = buffer_or_current(ed, args);
                ed.acp.stop(&key);
                return Ok(Some(Value::Nil));
            }
            "acp--running-p" => {
                // (acp--running-p &optional BUFFER)
                let running = ed.acp.running(&buffer_or_current(ed, args));
                return Ok(Some(Value::Boolean(running)));
            }
            _ if op.starts_with("acp--") => return acp_op(ed, op, args).map(Some),
            "shell--read" => {
                let taken = ed.processes.take().into_iter().map(|output| {
                    let mark = output.mark.map(|m| Value::Number(m as f64));
                    let items = vec![
                        Value::String(output.buffer),
                        mark.unwrap_or(Value::Boolean(false)),
                        Value::String(output.text),
                        Value::Boolean(output.exited),
                        output
                            .status
                            .map_or(Value::Boolean(false), |s| Value::Number(s.into())),
                    ];
                    Value::List(items.into())
                });
                return Ok(Some(Value::List(taken.collect::<Vec<_>>().into())));
            }
            "spelling-clear" => {
                ed.spelling.clear();
                return Ok(Some(Value::Nil));
            }
            // 隠すこと
            "outline-flag-region" => {
                let buffer = ed.current_buffer_mut();
                let (from, to) = (pos(op, args, 0)?, pos(op, args, 1)?);
                buffer.set_invisible(from, to, args.get(2).is_some_and(Value::is_non_nil), true);
                return Ok(Some(Value::Nil));
            }
            "outline-invisible-p" => {
                let at = pos(op, args, 0)?;
                return Ok(Some(Value::Boolean(ed.current_buffer().invisible_at(at))));
            }
            "buffer-file-name" | "buffer-modified-p" => {
                let name = buffer_name(ed, op, args, 0)?;
                let buffer = ed
                    .get_buffer(&name)
                    .ok_or_else(|| format!("No such buffer: {name}"))?;
                return Ok(Some(if op == "buffer-modified-p" {
                    Value::Boolean(buffer.modified())
                } else {
                    buffer
                        .file()
                        .map_or(Value::Nil, |f| Value::String(f.to_string()))
                }));
            }
            "match-beginning" | "match-end" => {
                // 文字列を探した後は, 文字列の中の位置 (0 から)
                let (data, to_value) = match_view(ed);
                let group = data
                    .get(int(op, args, 0)?.max(0) as usize)
                    .copied()
                    .flatten();
                let begin = op == "match-beginning";
                let value = group.map_or_else(nil, |(s, e)| to_value(if begin { s } else { e }));
                return Ok(Some(value));
            }
            "match-data" => {
                let (data, to_value) = match_view(ed);
                let mut items = Vec::new();
                for group in data {
                    let (start, end) =
                        group.map_or((nil(), nil()), |(s, e)| (to_value(s), to_value(e)));
                    items.push(start);
                    items.push(end);
                }
                return Ok(Some(Value::List(items.into())));
            }
            "string-match--op" => {
                // (string-match REGEXP STRING START FOLD INHIBIT-MODIFY): 最初に合う所の位置 (0 から). 無ければ nil
                let fold = args.get(3).is_some_and(|v| v.is_non_nil());
                let dialect = ed.current_buffer().dialect();
                let pattern = self.pattern(text(op, args, 0)?, true, fold, dialect)?;
                let string = text(op, args, 1)?;
                let length = string.chars().count() as i64;
                // 負の始めは, 文字列の終わりから数える
                let start = int(op, args, 2)?;
                let start = if start < 0 { start + length } else { start };
                if start < 0 || start > length {
                    return Err(Error::args_out_of_range(vec![
                        args[1].clone(),
                        args[2].clone(),
                    ]));
                }
                return Ok(Some(match pattern.captures_from(string, start as usize) {
                    Some(data) => {
                        let first = data[0].map_or(0, |(s, _)| s);
                        if !args.get(4).is_some_and(Value::is_non_nil) {
                            ed.string_match = Some((data, crate::buffer::next_match_seq()));
                        }
                        Value::Number(first as f64)
                    }
                    None => nil(),
                }));
            }
            "match-string" => {
                // (match-string N [STRING]): 文字列を探した後は, その文字列の部分. 本文を探した後は, 本文の部分
                let n = int(op, args, 0)?.max(0) as usize;
                let (data, _) = match_view(ed);
                let group = data.get(n).copied().flatten();
                return Ok(Some(match (group, args.get(1)) {
                    (None, _) => nil(),
                    (Some((s, e)), Some(Value::String(string))) => {
                        Value::String(string.chars().skip(s).take(e - s).collect())
                    }
                    (Some((s, e)), _) => Value::String(ed.current_buffer().substring(s, e)?),
                }));
            }
            "kill-region" => {
                let (from, to) = region(
                    Some(ed.current_buffer_name()),
                    (ed.current_buffer().begv(), ed.current_buffer().zv()),
                    op,
                    args,
                    0,
                )?;
                let killed = match ed.current_buffer_mut().delete_region(from, to) {
                    Ok(killed) => killed,
                    Err(error) if error.kind() == "text-read-only" => {
                        // 書き換えられない文字は, kill-ring に写してから, バッファの名前を添えて知らせる (Emacs の `kill-region`)
                        let copy = ed.current_buffer().substring(from, to)?;
                        ed.kill_ring.kill_new(&copy, false);
                        return Err(Error::new(
                            "text-read-only",
                            vec![Value::Symbol(format!(
                                "#<buffer {}>",
                                ed.current_buffer_name()
                            ))],
                        ));
                    }
                    Err(error) => return Err(error),
                };
                ed.kill_ring.kill_new(&killed, false);
                return Ok(Some(Value::Nil));
            }
            "insert-for-yank" => {
                let buffer = ed.current_buffer_mut();
                if !text(op, args, 0)?.is_empty() {
                    buffer.ensure_insertable()?;
                }
                buffer.insert(text(op, args, 0)?);
                return Ok(Some(Value::Nil));
            }
            _ => {}
        }
        let fold = args
            .last()
            .is_some_and(|v| matches!(v, Value::Boolean(true)));
        let b = ed.current_buffer_mut();
        Ok(Some(match op {
            "point" => at(b.point()),
            "point-min" => at(b.begv()),
            "point-max" => at(b.zv()),
            "goto-char" => {
                b.set_point(pos(op, args, 0)?);
                at(b.point())
            }
            "insert" => {
                for i in 0..args.len() {
                    let piece = text(op, args, i)?;
                    if !piece.is_empty() {
                        b.ensure_insertable()?;
                    }
                    b.insert(piece);
                }
                Value::Nil
            }
            "insert-before-markers" => {
                let piece = text(op, args, 0)?;
                if !piece.is_empty() {
                    b.ensure_insertable()?;
                }
                b.insert_before_markers(piece);
                Value::Nil
            }
            "delete-region" => {
                let (from, to) = region(Some(b.name()), (b.begv(), b.zv()), op, args, 0)?;
                b.delete_region(from, to)?;
                Value::Nil
            }
            "put-text-property" => {
                let (from, to) = region(Some(b.name()), (b.begv(), b.zv()), op, args, 0)?;
                let property = name(op, args, 2)?;
                let value = args.get(3).is_some_and(Value::is_non_nil);
                match property {
                    "read-only" => b.set_text_read_only(from, to, value),
                    "invisible" => b.set_invisible(from, to, value, false),
                    _ => return Err(unsupported_property(property)),
                }
                Value::Nil
            }
            "remove-text-properties" => {
                let (from, to) = region(Some(b.name()), (b.begv(), b.zv()), op, args, 0)?;
                // 外すのは, 性質の並び (`(read-only nil)`) に書いてあるものだけ
                let listed = |property: &str| match args.get(2) {
                    Some(Value::List(items)) => items
                        .iter()
                        .any(|item| matches!(item, Value::Symbol(s) if s == property)),
                    _ => false,
                };
                if listed("read-only") {
                    b.set_text_read_only(from, to, false);
                }
                if listed("invisible") {
                    b.set_invisible(from, to, false, false);
                }
                Value::Nil
            }
            "put-read-only-text" => {
                // (put-read-only-text START END [FRONT-STICKY [REAR-NONSTICKY [LAZY]]])
                let (from, to) = region(Some(b.name()), (b.begv(), b.zv()), op, args, 0)?;
                let flag = |i: usize| args.get(i).is_some_and(Value::is_non_nil);
                b.put_text_read_only(from, to, true, flag(2), !flag(3), flag(4));
                Value::Nil
            }
            "set-inhibit-read-only" => {
                b.set_inhibit_text_read_only(args.first().is_some_and(Value::is_non_nil));
                Value::Nil
            }
            "get-text-property" => {
                let at = pos(op, args, 0)?;
                Value::Boolean(match name(op, args, 1)? {
                    "read-only" => b.text_read_only_at(at),
                    "invisible" => b.invisible_at(at),
                    _ => false,
                })
            }
            "invisible-p" => Value::Boolean(b.invisible_at(pos(op, args, 0)?)),
            "erase-buffer" => {
                // 絞り込んでいても, 全てを消す (Emacs の `erase-buffer` は, 先に `widen` する)
                b.widen();
                let len = b.len();
                b.delete_region(0, len)?;
                Value::Nil
            }
            "buffer-string" => Value::String(b.visible_text()),
            "buffer-substring" => {
                let (from, to) = region(Some(b.name()), (b.begv(), b.zv()), op, args, 0)?;
                Value::String(b.substring(from, to)?)
            }
            "buffer-name" => Value::String(b.name().to_string()),
            "buffer-size" => Value::Number(b.len() as f64),
            "set-buffer-modified-p" => {
                b.set_modified(args.first().is_some_and(Value::is_true));
                Value::Nil
            }
            "files--set-buffer-text" => {
                replace_text(b, text(op, args, 0)?);
                b.set_modified(args.get(1).is_some_and(Value::is_true));
                Value::Nil
            }
            "char-after" => {
                let p = pos_opt(op, args, 0)?.unwrap_or(b.point());
                b.char_after(p)
                    .map_or_else(nil, |c| Value::String(c.to_string()))
            }
            "char-before" => {
                let p = pos_opt(op, args, 0)?.unwrap_or(b.point());
                b.char_before(p)
                    .map_or_else(nil, |c| Value::String(c.to_string()))
            }
            "forward-char" => {
                b.forward_char(int_or(op, args, 0, 1)?)?;
                Value::Nil
            }
            "backward-char" => {
                b.forward_char(-int_or(op, args, 0, 1)?)?;
                Value::Nil
            }
            "forward-line" => Value::Number(b.forward_line(int_or(op, args, 0, 1)?) as f64),
            "line-beginning-position" => at(b.line_beginning_position(int_or(op, args, 0, 1)?)),
            "line-end-position" => at(b.line_end_position(int_or(op, args, 0, 1)?)),
            "bobp" => Value::Boolean(b.bobp()),
            "eobp" => Value::Boolean(b.eobp()),
            "bolp" => Value::Boolean(b.bolp()),
            "eolp" => Value::Boolean(b.eolp()),
            "delete-char" => {
                let n = int(op, args, 0)?;
                let target = b.point() as i64 + n;
                if target < b.begv() as i64 {
                    return Err(Error::bare("beginning-of-buffer"));
                }
                if target > b.zv() as i64 {
                    return Err(Error::bare("end-of-buffer"));
                }
                b.delete_region(b.point(), target as usize)?;
                Value::Nil
            }
            "casify-region" => {
                let case = Case::parse(text(op, args, 0)?).ok_or_else(|| {
                    format!("{op}: unknown case {}", text(op, args, 0).unwrap_or(""))
                })?;
                let (from, to) = region(Some(b.name()), (b.begv(), b.zv()), op, args, 1)?;
                let source = Source::from_buffer(b, b.dialect());
                let converted = casefiddle::convert(&b.substring(from, to)?, case, |i| {
                    source.class_of(from + i) == Class::Word
                });
                b.replace_region(from, to, &converted)?;
                at(from + converted.chars().count())
            }
            "current-column" => Value::Number(b.current_column() as f64),
            "skip-chars-forward" | "skip-chars-backward" => {
                let set = CharSet::parse(text(op, args, 0)?)?;
                let limit = pos_opt(op, args, 1)?;
                Value::Number(b.skip_chars(&set, op.ends_with("forward"), limit) as f64)
            }
            "skip-syntax-forward" | "skip-syntax-backward" => {
                let spec = text(op, args, 0)?;
                let (negate, designators) = match spec.strip_prefix('^') {
                    Some(rest) => (true, rest),
                    None => (false, spec),
                };
                let classes = designators
                    .chars()
                    .map(|c| {
                        class_of_designator(c)
                            .ok_or_else(|| format!("Invalid syntax description letter: {c}"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let forward = op.ends_with("forward");
                let source = Source::from_buffer(b, b.dialect());
                let limit =
                    pos_opt(op, args, 1)?.unwrap_or(if forward { source.size() } else { 0 });
                let from = b.point();
                let to = source.skip_syntax(from, &classes, negate, forward, limit);
                b.set_point(to);
                Value::Number(to as f64 - from as f64)
            }
            "move-to-column" => {
                Value::Number(b.move_to_column(int(op, args, 0)?.max(0) as usize) as f64)
            }
            "search-forward" | "search-backward" | "re-search-forward" | "re-search-backward" => {
                self.search(b, op, args, fold)?
            }
            "looking-at" => {
                let pattern = self.pattern(text(op, args, 0)?, true, fold, b.dialect())?;
                Value::Boolean(b.looking_at(&pattern))
            }
            "replace-match" | "match-substitute-replacement" => {
                let fixed = args.get(1).is_some_and(Value::is_non_nil);
                let literal = args.get(2).is_some_and(Value::is_non_nil);
                // 引数は Emacs と同じ (NEWTEXT FIXEDCASE LITERAL STRING SUBEXP). 文字列の中の置き換え (STRING) は, まだ無い
                if args.get(3).is_some_and(Value::is_non_nil) {
                    return Err(format!("{op}: STRING is not supported").into());
                }
                let sub = int_or(op, args, 4, 0)?.max(0) as usize;
                let data = b.match_data().to_vec();
                let Some((from, to)) = data.get(sub).copied().flatten() else {
                    return Err("replace-match subexpression does not exist"
                        .to_string()
                        .into());
                };
                let newtext = text(op, args, 0)?;
                let matched = b.substring(from, to)?;
                let mut new = if literal {
                    newtext.to_string()
                } else {
                    let groups: Vec<Option<String>> = data
                        .iter()
                        .map(|g| g.and_then(|(s, e)| b.substring(s, e).ok()))
                        .collect();
                    replace::expand(newtext, &groups)?
                };
                if !fixed {
                    new = replace::apply_case(&new, replace::case_action(&matched));
                }
                if op == "match-substitute-replacement" {
                    return Ok(Some(Value::String(new)));
                }
                b.delete_region(from, to)?;
                // 空の範囲を置き換えるときは, そこにある記録 (マークなど) も後ろへずらす (Emacs の `replace_range`)
                b.insert_at_with(from, &new, from == to)?;
                let end = from + new.chars().count();
                b.set_point(end);
                // 合った範囲は, 置き換えた分だけ変わる (括弧の範囲は, 捨てる)
                let delta = end as i64 - to as i64;
                let (start0, end0) = data[0].unwrap_or((from, to));
                b.set_match_data(vec![Some((start0, (end0 as i64 + delta) as usize))]);
                Value::Nil
            }
            "set-match-data" => {
                let items = match args.first() {
                    Some(Value::List(items)) => items.to_vec(),
                    // Emacs の nil (`#f`) は, 空のリストと同じ
                    Some(v) if !v.is_non_nil() => Vec::new(),
                    _ => return Err("set-match-data expects a list".to_string().into()),
                };
                // (始め 終わり) の組ごと. 合わなかった括弧は #f の組. 余った要素は捨てる (Emacs と同じ)
                let position = |n: f64| (n as i64 - 1).max(0) as usize;
                let mut data = Vec::new();
                for [s, e] in items.as_chunks::<2>().0 {
                    data.push(match (s, e) {
                        (Value::Number(s), Value::Number(e)) => Some((position(*s), position(*e))),
                        (s, e) if !s.is_non_nil() && !e.is_non_nil() => None,
                        _ => return Err("set-match-data expects a number".to_string().into()),
                    });
                }
                // 終わりの合わなかった括弧は, 持たない (Emacs の `match-data` は返さない)
                while data.last() == Some(&None) {
                    data.pop();
                }
                b.set_match_data(data);
                Value::Nil
            }
            "set-buffer-directory" => {
                b.set_directory(Some(text(op, args, 0)?.trim_end_matches('/').to_string()));
                Value::Nil
            }
            "local-set-key" => {
                let keys = crate::keymap::from_dom_keys(text(op, args, 0)?);
                b.set_local_key(&keys, text(op, args, 1)?);
                Value::Nil
            }
            "highlight-regexp" => {
                let regexp = text(op, args, 0)?.to_string();
                let face = text_opt(op, args, 1)?.unwrap_or("hi-yellow").to_string();
                let group = int_or(op, args, 2, 0)?.max(0) as usize;
                // 指定が無ければ, 正規表現に大文字が無いときに区別しない (hi-lock と同じ)
                let fold = match args.get(4) {
                    Some(Value::Boolean(fold)) => *fold,
                    _ => regexp == regexp.to_lowercase(),
                };
                let js = matches!(args.get(3), Some(Value::Boolean(true)));
                if js {
                    Pattern::from_rust(&regexp, fold)?;
                } else {
                    Pattern::new(&regexp, fold, b.dialect())?;
                }
                b.add_highlight(crate::buffer::Highlight {
                    regexp,
                    face,
                    group,
                    fold,
                    js,
                });
                Value::Nil
            }
            "unhighlight-regexp" => {
                match args.first() {
                    Some(Value::String(regexp)) => b.remove_highlight(Some(regexp)),
                    _ => b.remove_highlight(None),
                };
                Value::Nil
            }
            "set-range-faces" => {
                // (set-range-faces ((START END FACE) ...)). 位置は 1 から数える
                let b = ed.current_buffer_mut();
                let limit = b.len();
                let position = |value: &Value| match value {
                    Value::Number(n) => Some((*n as usize).saturating_sub(1).min(limit)),
                    _ => None,
                };
                let range = |item: &Value| {
                    let Value::List(item) = item else {
                        return None;
                    };
                    let mut parts = item.iter();
                    let from = position(parts.next()?)?;
                    let to = position(parts.next()?)?;
                    let Value::String(face) = parts.next()? else {
                        return None;
                    };
                    Some((from, to, face.clone()))
                };
                let faces = match args.first() {
                    Some(Value::List(items)) => items.iter().filter_map(range).collect(),
                    _ => Vec::new(),
                };
                b.set_range_faces(faces);
                Value::Nil
            }
            "display-images-p" => Value::Boolean(ed.displays_images),
            "set-buffer-images" => {
                // (set-buffer-images ((START ROWS FILE) ...))
                let limit = (0, ed.current_buffer().text.len_chars());
                let b = ed.current_buffer_mut();
                let image = |item: &Value| {
                    let Value::List(item) = item else {
                        return None;
                    };
                    match item.iter().cloned().collect::<Vec<_>>().as_slice() {
                        [Value::Number(start), Value::Number(rows), Value::String(file)] => {
                            let start = (start.max(1.0) as usize - 1).min(limit.1);
                            Some((start, rows.max(1.0) as usize, file.to_string()))
                        }
                        _ => None,
                    }
                };
                let images = match args.first() {
                    Some(Value::List(items)) => items.iter().map(image).collect(),
                    _ => Some(Vec::new()),
                };
                let images = images.ok_or(format!("{op}: each image must be (START ROWS FILE)"))?;
                b.set_images(images);
                Value::Nil
            }
            "set-current-match" => {
                let range = match (args.first(), args.get(1)) {
                    (Some(Value::Number(start)), Some(Value::Number(end))) => {
                        // Lisp の位置は 1 から
                        let at = |n: f64| (n.max(1.0) as usize) - 1;
                        Some((at(start.min(*end)), at(start.max(*end))))
                    }
                    _ => None,
                };
                b.set_current_match(range);
                Value::Nil
            }
            "highlighted-regexps" => Value::List(
                b.highlights()
                    .iter()
                    .map(|h| Value::String(h.regexp.clone()))
                    .collect(),
            ),
            "token-spans" => Value::List(
                b.token_spans_full()
                    .iter()
                    .map(|span| {
                        Value::List(
                            vec![
                                at(span.start),
                                at(span.end),
                                Value::Symbol(span.kind.name().to_string()),
                            ]
                            .into(),
                        )
                    })
                    .collect(),
            ),
            "mark" => at_opt(b.mark()),
            "set-mark" => {
                match pos_opt(op, args, 0)? {
                    Some(p) => b.set_mark(p),
                    None => b.deactivate_mark(),
                }
                Value::Nil
            }
            "set-mark-position" => {
                b.set_mark_position(pos(op, args, 0)?);
                Value::Nil
            }
            "delete-mark-ring-position" => {
                let p = match args.first() {
                    Some(Value::Boolean(false)) => None,
                    _ => Some(pos(op, args, 0)?),
                };
                Value::Number(b.delete_mark_ring(p) as f64)
            }
            "set-mode-line-info" => {
                b.set_mode_line_info(text(op, args, 0)?);
                Value::Nil
            }
            "set-vc-mode" => {
                b.set_vc_mode(text(op, args, 0)?);
                Value::Nil
            }
            "toggle-line-mark" => {
                let p = pos(op, args, 0)?;
                Value::Boolean(b.toggle_line_mark(p))
            }
            "line-marks" => Value::List(b.line_marks().into_iter().map(at).collect()),
            "line-changes" => Value::List(
                b.line_changes()
                    .into_iter()
                    .map(|change| {
                        Value::List(
                            vec![
                                at(change.from),
                                at(change.to),
                                Value::Symbol(change.kind.name().to_string()),
                            ]
                            .into(),
                        )
                    })
                    .collect(),
            ),
            "line-changes-key" => b
                .line_changes_key()
                .map_or(Value::Boolean(false), |key| Value::String(key.to_string())),
            "set-line-changes" => {
                let key = text_opt(op, args, 0)?.map(str::to_string);
                let changes = match &args[1] {
                    Value::List(items) => items
                        .iter()
                        .map(|item| line_change(op, item))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => Vec::new(),
                };
                Value::Boolean(b.set_line_changes(key, &changes))
            }
            "pop-mark" => {
                b.pop_mark();
                Value::Nil
            }
            "deactivate-mark" => {
                b.deactivate_mark();
                Value::Nil
            }
            "region-beginning" => at(b.region_beginning()?),
            "region-end" => at(b.region_end()?),
            "use-region-p" => Value::Boolean(b.use_region_p()),
            "region-active-p" => Value::Boolean(b.region_active()),
            "activate-mark" => {
                b.activate_mark();
                Value::Nil
            }
            "rectangle-mark-p" => Value::Boolean(b.rectangle_mark()),
            "set-rectangle-mark" => {
                b.set_rectangle_mark(args.first().is_some_and(Value::is_non_nil));
                Value::Nil
            }
            "set-overlay-arrow" => {
                let arrow = match args.first() {
                    Some(value) if value.is_non_nil() => Some(pos(op, args, 0)?),
                    _ => None,
                };
                b.set_overlay_arrow(arrow);
                Value::Nil
            }
            "overlay-arrow-position" => b.overlay_arrow().map_or(Value::Boolean(false), at),
            "deactivate-mark-requested" => Value::Boolean(b.deactivate_requested()),
            "set-deactivate-mark" => {
                b.set_deactivate_requested(args.first().is_some_and(Value::is_non_nil));
                Value::Nil
            }
            "point-marker" => Value::Number(b.marker_new(b.point()) as f64),
            "marker-position" => at_opt(b.marker_position(int(op, args, 0)?.max(0) as usize)),
            "marker-set" => {
                Value::Boolean(b.marker_set(int(op, args, 0)?.max(0) as usize, pos(op, args, 1)?))
            }
            "marker-release" => {
                b.marker_release(int(op, args, 0)?.max(0) as usize);
                Value::Nil
            }
            "narrow-to-region" => {
                let (from, to) = region(None, (0, b.len()), op, args, 0)?;
                b.narrow_to_region(from, to)?;
                Value::Nil
            }
            "widen" => {
                b.widen();
                Value::Nil
            }
            "buffer-narrowed-p" => Value::Boolean(b.narrowed()),
            "restriction-save" => Value::Number(b.save_restriction() as f64),
            "restriction-restore" => {
                b.restore_restriction(int(op, args, 0)?.max(0) as usize);
                Value::Nil
            }
            "undo-boundary" => {
                b.undo_boundary();
                Value::Nil
            }
            "buffer-undo-list" => {
                Value::List(b.undo_list().iter().rev().map(entry_value).collect())
            }
            "primitive-undo" => primitive_undo(b, op, args)?,
            "set-buffer-undo-list" => {
                let Some(Value::List(items)) = args.first() else {
                    return Err(format!("{op} expects a list").into());
                };
                let mut entries = items
                    .iter()
                    .map(value_entry)
                    .collect::<Result<Vec<_>, _>>()?;
                // 評価器の値は新しいものが先, 履歴は古いものが先
                entries.reverse();
                b.set_undo_list(entries);
                Value::Nil
            }
            "scan-lists" | "scan-sexps" => {
                let sexp = op == "scan-sexps";
                let from = pos(op, args, 0)?;
                let count = int(op, args, 1)?;
                let depth = if sexp { 0 } else { int(op, args, 2)? };
                let source = Source::from_buffer(b, b.dialect());
                let found = source
                    .scan_lists(from, count, depth, sexp)
                    .map_err(Error::from)?;
                at_opt(found)
            }
            "up-list-position" => {
                let source = Source::from_buffer(b, b.dialect());
                moved(b, up_list(&source, pos(op, args, 0)?, int(op, args, 1)?))?
            }
            "beginning-of-defun-position" => {
                let source = Source::from_buffer(b, b.dialect());
                at(beginning_of_defun(&source, pos(op, args, 0)?))
            }
            "end-of-defun-position" => {
                let source = Source::from_buffer(b, b.dialect());
                moved(
                    b,
                    end_of_defun_scanning(
                        &source,
                        pos(op, args, 0)?,
                        int_or(op, args, 1, 1)?,
                        args.get(2).is_some_and(Value::is_non_nil),
                    ),
                )?
            }
            "mark-defun-range" => {
                let source = Source::from_buffer(b, b.dialect());
                let range = mark_defun(
                    &source,
                    pos(op, args, 0)?,
                    pos_opt(op, args, 1)?,
                    int_or(op, args, 2, 1)?,
                );
                match range {
                    Ok((head, mark)) => Value::List(vec![at(head), at(mark)].into_iter().collect()),
                    Err(e) => {
                        b.set_point(e.point);
                        return Err(e.error);
                    }
                }
            }
            "forward-word-position" => {
                let chars: Vec<char> = b.text().chars().collect();
                at(forward_word(
                    &chars,
                    pos(op, args, 0)?,
                    int(op, args, 1)?,
                    b.begv(),
                    b.zv(),
                ))
            }
            "forward-paragraph-position" => {
                let chars: Vec<char> = b.text().chars().collect();
                at(forward_paragraph(
                    &chars,
                    pos(op, args, 0)?,
                    int(op, args, 1)?,
                    b.dialect(),
                ))
            }
            "forward-sentence-position" => {
                let chars: Vec<char> = b.text().chars().collect();
                let found =
                    forward_sentence(&chars, pos(op, args, 0)?, int(op, args, 1)?, b.dialect());
                moved(b, found)?
            }
            "indent-for-tab-op"
            | "indent-region-op"
            | "indent-sexp-op"
            | "newline-and-indent-op"
            | "plain-newline-and-indent-op"
            | "fill-paragraph-op"
            | "comment-dwim-op"
            | "comment-region-op"
            | "comment-force-op" => {
                let tabs = args.last().is_some_and(Value::is_non_nil);
                let config = IndentConfig {
                    dialect: b.dialect(),
                    indent_tabs: tabs,
                    tab_width: crate::buffer::TAB_WIDTH,
                    project_forms: false,
                };
                let text = b.text();
                let lines: Vec<Vec<char>> = text.split('\n').map(|l| l.chars().collect()).collect();
                let point = b.point();
                let plan = match op {
                    "fill-paragraph-op" => {
                        let column = usize::try_from(int(op, args, 0)?).unwrap_or(0);
                        match fill::fill_paragraph(
                            &lines,
                            point,
                            &config,
                            column,
                            text_opt(op, args, 1)?,
                        ) {
                            Some(plan) => plan,
                            None => return Ok(Some(Value::Nil)),
                        }
                    }
                    "comment-dwim-op" => comment::comment_dwim(
                        &lines,
                        point,
                        pos_opt(op, args, 0)?,
                        usize::try_from(int(op, args, 1)?).unwrap_or(0),
                        &config,
                    )?,
                    "comment-region-op" => comment::comment_region(
                        &lines,
                        pos(op, args, 0)?,
                        pos(op, args, 1)?,
                        point,
                        &config,
                    ),
                    "comment-force-op" => comment::set_region_comment(
                        &lines,
                        pos(op, args, 0)?,
                        pos(op, args, 1)?,
                        point,
                        &config,
                        Some(args.get(2).is_some_and(Value::is_true)),
                    ),
                    "indent-for-tab-op" => indent::indent_for_tab(&lines, point, &config),
                    "indent-region-op" => indent::indent_region(
                        &lines,
                        pos(op, args, 0)?,
                        pos(op, args, 1)?,
                        point,
                        &config,
                    ),
                    "indent-sexp-op" => {
                        let source = Source::from_buffer(b, b.dialect());
                        let end = sexp_end_for_indent(&source, point)?;
                        indent::indent_sexp(&lines, point, end, &config)
                    }
                    _ => indent::newline_and_indent(
                        &lines,
                        point,
                        &config,
                        op == "newline-and-indent-op",
                    ),
                };
                apply_plan(b, point, plan)?;
                Value::Nil
            }
            "fill-text-op" => {
                // 範囲の本文を 1 つの文章として, カーソルの段落を詰める (Lisp の文字列の中など)
                let (from, to) = (pos(op, args, 0)?, pos(op, args, 1)?);
                let column = usize::try_from(int(op, args, 2)?).unwrap_or(0);
                let config = IndentConfig {
                    dialect: Dialect::Fundamental,
                    indent_tabs: args.get(4).is_some_and(Value::is_non_nil),
                    tab_width: crate::buffer::TAB_WIDTH,
                    project_forms: false,
                };
                let chars: Vec<char> = b
                    .text()
                    .chars()
                    .skip(from)
                    .take(to.saturating_sub(from))
                    .collect();
                let lines: Vec<Vec<char>> =
                    chars.split(|c| *c == '\n').map(<[char]>::to_vec).collect();
                let point = b.point();
                let relative = point.clamp(from, from + chars.len()) - from;
                if let Some(mut plan) =
                    fill::fill_paragraph(&lines, relative, &config, column, text_opt(op, args, 3)?)
                {
                    for edit in &mut plan.edits {
                        edit.from += from;
                        edit.to += from;
                    }
                    plan.cursor = plan.cursor.map(|c| c + from);
                    apply_plan(b, point, plan)?;
                }
                Value::Nil
            }
            "syntax-ppss" => {
                let p = pos_opt(op, args, 0)?.unwrap_or(b.point());
                let state = Source::from_buffer(b, b.dialect()).parse_state(p);
                let opens: Vec<Value> = state.opens.iter().map(|o| at(*o)).collect();
                let fields = vec![
                    Value::Number(state.depth as f64),
                    at_opt(state.opens.last().copied()),
                    nil(),
                    Value::Boolean(state.in_string),
                    Value::Boolean(state.in_comment),
                    nil(),
                    Value::Number(0.0),
                    Value::Boolean(state.nested),
                    at_opt(state.start),
                    Value::List(opens.into()),
                    nil(),
                ];
                Value::List(fields.into())
            }
            "char-syntax" => {
                let c = character(op, args, 0)?;
                Value::String(class_char(syntax_of(c, b.dialect()).class).to_string())
            }
            "syntax-class-at" => {
                let source = Source::from_buffer(b, b.dialect());
                Value::String(class_char(source.class_of(pos(op, args, 0)?)).to_string())
            }
            "forward-comment" => {
                let source = Source::from_buffer(b, b.dialect());
                let (to, done) = source.skip_comments(b.point(), int(op, args, 0)?);
                b.set_point(to);
                Value::Boolean(done)
            }
            "backward-prefix-chars" => {
                let source = Source::from_buffer(b, b.dialect());
                let to = source.backward_prefix_chars(b.point());
                b.set_point(to);
                Value::Nil
            }
            "syntax-dialect" => Value::Symbol(
                match b.dialect() {
                    Dialect::Fundamental => "fundamental",
                    Dialect::Elisp => "elisp",
                    Dialect::Scheme => "scheme",
                }
                .to_string(),
            ),
            "major-mode-name" => Value::Symbol(b.major_mode()),
            "mode-name" => Value::String(b.mode_line_name()),
            // Emacs の `default-directory`: dired なら, そのディレクトリ. ファイルを訪れていれば, そのディレクトリ. 無ければ #f
            // Emacs の `buffer-display-time`: 最後にウィンドウに出した時刻 (エポックからの秒. 無ければ #f)
            "buffer-display-time-internal" => b
                .display_time()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(Value::Boolean(false), |since| {
                    Value::Number(since.as_secs_f64())
                }),
            "buffer-default-directory" => b
                .default_directory()
                .map_or(Value::Boolean(false), Value::String),
            "set-default-directory" => {
                b.set_default_directory(text(op, args, 0)?.to_string());
                Value::Nil
            }
            // 1 行目の `-*- mode: NAME -*-` の NAME (無ければ #f)
            "file-local-mode" => match b.file_variables().mode {
                Some(mode) => Value::String(mode),
                None => Value::Boolean(false),
            },
            "set-link-faces" => {
                // (set-link-faces ((START END [FACE]) ...)): 位置の順の範囲に色を付ける
                let limit = (0, b.text.len_chars());
                let mut spans = Vec::new();
                let ranges = match args.first() {
                    Some(Value::List(items)) => &items[..],
                    _ => &[],
                };
                for range in ranges {
                    let Value::List(range) = range else {
                        return Err(format!("{op}: each range must be (START END)").into());
                    };
                    let (start, end) = region(Some(b.name()), limit, op, range, 0)?;
                    let kind = match range.get(2) {
                        None => crate::highlight::TokenKind::FunctionName,
                        Some(Value::String(face)) => {
                            crate::highlight::TokenKind::from_face(face)
                                .ok_or_else(|| format!("{op}: unknown face {face}"))?
                        }
                        Some(_) => return Err(format!("{op}: FACE must be a string").into()),
                    };
                    spans.push(crate::highlight::Span { start, end, kind });
                }
                b.set_faces(0, spans);
                Value::Nil
            }
            "set-major-mode-name" => {
                b.set_mode_name(name(op, args, 0)?);
                Value::Nil
            }
            "set-derived-mode" => {
                b.set_derived_mode(name(op, args, 0)?, text(op, args, 1)?);
                Value::Nil
            }
            "set-syntax-dialect" => {
                b.set_dialect(match name(op, args, 0)? {
                    "fundamental" => Dialect::Fundamental,
                    "elisp" => Dialect::Elisp,
                    "scheme" => Dialect::Scheme,
                    other => {
                        return Err(format!("set-syntax-dialect: unknown dialect {other}").into())
                    }
                });
                Value::Nil
            }
            _ => return Ok(None),
        }))
    }

    /// 探します (`search-forward`, `re-search-backward` など).
    /// 引数は, 探す文字, 限り, 見つからないときの扱い, 回数, 最後に, 大文字と小文字を区別しないか.
    fn search(&self, b: &mut Buffer, op: &str, args: &[Value], fold: bool) -> Result<Value, Error> {
        let regexp = op.starts_with("re-");
        let mut forward = op.ends_with("forward");
        let needle = text(op, args, 0)?;
        let bound = pos_opt(op, args, 1)?;
        let noerror = args.get(2).cloned().unwrap_or(Value::Boolean(false));
        let mut count = int_or(op, args, 3, 1)?;
        if count < 0 {
            forward = !forward;
            count = -count;
        }
        if count == 0 {
            return Ok(at(b.point()));
        }
        if bound.is_some_and(|limit| {
            if forward {
                limit < b.point()
            } else {
                limit > b.point()
            }
        }) {
            return Err("Invalid search bound (wrong side of point)"
                .to_string()
                .into());
        }
        let pattern = self.pattern(needle, regexp, fold, b.dialect())?;
        let found = if forward {
            b.re_search_forward(&pattern, bound, count as usize)
        } else {
            b.re_search_backward(&pattern, bound, count as usize)
        };
        match found {
            // 文字を探すときは, 後ろ向きでも, 合った所の始めに止まる (Emacs と同じ)
            Some(p) => Ok(at(p)),
            None => match noerror {
                Value::Boolean(false) | Value::Nil => Err(Error::search_failed(needle)),
                Value::Boolean(true) => Ok(nil()),
                _ => {
                    b.set_point(bound.unwrap_or(if forward { b.zv() } else { b.begv() }));
                    Ok(nil())
                }
            },
        }
    }
}

/// 前置引数の値 (nil, `-`, `(4)`, 数) を, 前置引数にします.
fn prefix_arg_of(op: &str, v: Option<&Value>) -> Result<Option<PrefixArg>, Error> {
    Ok(match v {
        None | Some(Value::Boolean(false) | Value::Nil) => None,
        Some(Value::Symbol(s)) if s == "-" => Some(PrefixArg::Minus),
        Some(Value::Number(n)) => Some(PrefixArg::Number(*n as i64)),
        Some(Value::List(items)) => match &items[..] {
            [Value::Number(n)] => Some(PrefixArg::Universal(*n as i64)),
            _ => return Err(format!("{op}: invalid prefix argument").into()),
        },
        Some(_) => return Err(format!("{op}: invalid prefix argument").into()),
    })
}

/// 元に戻します (Emacs の `primitive-undo`): `(primitive-undo N LIST)`. 区切りまでを 1 つのまとまりとして N 回元に戻し,
/// 残りの記録のリストを返す.
fn primitive_undo(b: &mut Buffer, op: &str, args: &[Value]) -> Result<Value, Error> {
    let mut groups = int(op, args, 0)?;
    let Some(Value::List(list)) = args.get(1) else {
        return Err(format!("{op} expects a list").into());
    };
    let mut rest: &[Value] = &list[..];
    while groups > 0 {
        let mut group = Vec::new();
        while let Some((first, tail)) = rest.split_first() {
            rest = tail;
            match value_entry(first)? {
                UndoEntry::Boundary => break,
                entry => group.push(entry),
            }
        }
        b.primitive_undo(&group)?;
        groups -= 1;
    }
    Ok(Value::List(rest.iter().cloned().collect()))
}

/// バッファの本文を置き換えます. 前と後ろの同じ所は残すので, カーソルは同じ文字の所に残る.
fn replace_text(b: &mut Buffer, new: &str) {
    // 読み取り専用のバッファも書き換える (Emacs の `inhibit-read-only`)
    let read_only = b.read_only();
    b.set_read_only(false);
    replace_text_inner(b, new);
    b.set_read_only(read_only);
}

/// `replace_text` の本体.
fn replace_text_inner(b: &mut Buffer, new: &str) {
    b.widen();
    let old: Vec<char> = b.text().chars().collect();
    let new: Vec<char> = new.chars().collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if old.len() == new.len() && start + end >= old.len() {
        return;
    }
    // 範囲は本文の中にあるので, 失敗しない
    let _ = b.delete_region(start, old.len() - end);
    let inserted: String = new[start..new.len() - end].iter().collect();
    let _ = b.insert_at(start, &inserted);
}

impl<U: Host> EditorHost<U> {
    /// `scroll-up` と `scroll-down`. 画面が表示をずらせるなら (`window--scrolls-view` が真), 画面に頼む. ずらせない
    /// 画面 (バッチ, テストの偽物) では, カーソルを行の単位で動かす.
    fn scroll(&self, op: &str, args: Vec<Value>) -> Result<Value, Error> {
        if self
            .ui
            .call("window--scrolls-view", vec![])
            .is_ok_and(|v| v.is_true())
        {
            return self.ui.call(op, args);
        }
        let height = match self.ui.call("window-body-height", vec![]) {
            Ok(Value::Number(n)) => n as usize,
            _ => 20,
        };
        let lines = crate::view::scroll_amount(args.first(), height, op == "scroll-down");
        let mut editor = self.editor.lock_recover();
        let buffer = editor.current_buffer_mut();
        if lines > 0 && buffer.point() == buffer.zv() {
            return Err("End of buffer".to_string().into());
        }
        if lines < 0 && buffer.point() == buffer.begv() {
            return Err("Beginning of buffer".to_string().into());
        }
        buffer.forward_line(lines);
        Ok(Value::Nil)
    }
}

fn strings(items: impl IntoIterator<Item = String>) -> Value {
    Value::List(
        items
            .into_iter()
            .map(Value::String)
            .collect::<Vec<_>>()
            .into(),
    )
}

/// 組 (2 つか 3 つの文字列) の一覧.
fn rows(items: impl IntoIterator<Item = Vec<String>>) -> Value {
    Value::List(items.into_iter().map(strings).collect::<Vec<_>>().into())
}

/// 省ける引数のバッファの名前. 無ければ, 今のバッファ.
fn buffer_or_current(ed: &Editor, args: &[Value]) -> String {
    let name = args.first().and_then(|value| match value {
        Value::String(buffer) => Some(buffer.to_string()),
        _ => None,
    });
    name.unwrap_or_else(|| ed.current_buffer_name().to_string())
}

/// 今のバッファのエージェントへの操作 (`acp--`).
fn acp_op(ed: &mut Editor, op: &str, args: &[Value]) -> Result<Value, Error> {
    let key = ed.current_buffer_name().to_string();
    let list = |items: Vec<Value>| Value::List(items.into());
    let number = |n: Option<f64>| n.map_or(Value::Boolean(false), Value::Number);
    Ok(match op {
        "acp--prompt" => {
            let prompt = text(op, args, 0)?;
            ed.acp.with(&key, |p| p.prompt(prompt))?;
            Value::Nil
        }
        "acp--steer" => {
            let prompt = text(op, args, 0)?;
            ed.acp.with(&key, |p| p.steer(prompt))?;
            Value::Nil
        }
        "acp--steering-p" => {
            let steering = ed.acp.with(&key, |p| Ok(p.steering()));
            Value::Boolean(steering.unwrap_or(false))
        }
        "acp--cancel" => {
            ed.acp.with(&key, |p| {
                p.cancel();
                Ok(())
            })?;
            Value::Nil
        }
        "acp--answer" => {
            let kind = text(op, args, 0)?;
            ed.acp.with(&key, |p| p.answer(kind))?;
            Value::Nil
        }
        "acp--set-mode" => {
            let mode = text(op, args, 0)?;
            ed.acp.with(&key, |p| p.set_mode(mode))?;
            Value::Nil
        }
        "acp--modes" => {
            let modes = ed.acp.with(&key, |p| Ok(p.modes().to_vec()))?;
            rows(modes.into_iter().map(|m| vec![m.id, m.name, m.description]))
        }
        "acp--config-options" => {
            let options = ed.acp.with(&key, |p| Ok(p.options())).unwrap_or_default();
            list(options.into_iter().map(config_option).collect())
        }
        "acp--set-config-option" => {
            let (option, value) = (text(op, args, 0)?, text(op, args, 1)?);
            ed.acp.with(&key, |p| p.set_option(option, value))?;
            Value::Nil
        }
        "acp--usage" => {
            let usage = ed.acp.with(&key, |p| Ok(p.usage().clone()));
            let usage = usage.unwrap_or_default();
            list(vec![
                number(usage.used),
                number(usage.size),
                number(usage.cost),
                Value::String(usage.currency),
            ])
        }
        "acp--commands" => {
            let commands = ed.acp.with(&key, |p| Ok(p.commands().to_vec()));
            let commands = commands.unwrap_or_default().into_iter();
            rows(commands.map(|c| vec![c.name, c.description]))
        }
        "acp--quota" => {
            let quota = ed.acp.with(&key, |p| Ok(p.quota().to_vec()));
            let meters = quota.unwrap_or_default().into_iter().map(|m| {
                list(vec![
                    Value::String(m.name),
                    number(m.used_percent),
                    Value::String(m.resets_at),
                    Value::String(m.status),
                    Value::String(m.description),
                ])
            });
            list(meters.collect())
        }
        "acp--respond-file" => {
            // (acp--respond-file TOKEN OK TEXT &optional CODE)
            let token = int(op, args, 0)?.max(0) as u64;
            let answer = text(op, args, 2)?.to_string();
            let result = if args.get(1).is_some_and(Value::is_true) {
                Ok(answer)
            } else {
                Err((int(op, args, 3).unwrap_or(-32603), answer))
            };
            ed.acp.with(&key, |p| p.respond_file(token, result))?;
            Value::Nil
        }
        "acp--read" => list(ed.acp.take(&key).into_iter().map(acp_event).collect()),
        // 残りは `acp--busy-p`
        _ => {
            let busy = ed.acp.with(&key, |p| Ok(p.busy())).unwrap_or(false);
            Value::Boolean(busy)
        }
    })
}

/// ACP の出来事を, (種類 引数...) の形にします.
/// (ID 題名 種類 状態 コマンド 説明 出力 差分)
fn tool_fields(tool: acp::Tool) -> Vec<Value> {
    let diffs = rows(tool.diffs.into_iter().map(|d| vec![d.path, d.old, d.new]));
    let mut fields: Vec<Value> = [
        tool.id,
        tool.title,
        tool.kind,
        tool.status,
        tool.command,
        tool.description,
        tool.output,
    ]
    .into_iter()
    .map(Value::String)
    .collect();
    fields.push(diffs);
    fields
}

/// (id 名前 説明 分類 種類 今の値 ((値 名前 説明 まとまり)...) 旧形式か).
fn config_option(option: acp::ConfigOption) -> Value {
    let choices = option
        .choices
        .into_iter()
        .map(|c| vec![c.value, c.name, c.description, c.group]);
    let mut items: Vec<Value> = [
        option.id,
        option.name,
        option.description,
        option.category,
        option.kind,
        option.current,
    ]
    .into_iter()
    .map(Value::String)
    .collect();
    items.push(rows(choices));
    items.push(Value::Boolean(option.legacy));
    Value::List(items.into())
}

fn acp_event(event: acp::Event) -> Value {
    let (kind, args) = match event {
        acp::Event::Ready(mode) => ("ready", vec![Value::String(mode)]),
        acp::Event::Message(text) => ("message", vec![Value::String(text)]),
        acp::Event::Thought(text) => ("thought", vec![Value::String(text)]),
        acp::Event::Tool(tool) => ("tool", tool_fields(tool)),
        acp::Event::Permission(tool, options) => {
            let mut fields = tool_fields(tool);
            fields.push(rows(
                options.into_iter().map(|(kind, name)| vec![kind, name]),
            ));
            ("permission", fields)
        }
        acp::Event::Plan(entries) => (
            "plan",
            vec![rows(entries.into_iter().map(|(s, c)| vec![s, c]))],
        ),
        acp::Event::Mode(mode) => ("mode", vec![Value::String(mode)]),
        acp::Event::Status => ("status", Vec::new()),
        acp::Event::Changed => ("changed", Vec::new()),
        acp::Event::Failed(text) => ("failed", vec![Value::String(text)]),
        acp::Event::Done(reason) => ("done", vec![Value::String(reason)]),
        acp::Event::Error(text) => ("error", vec![Value::String(text)]),
        acp::Event::Log(text) => ("log", vec![Value::String(text)]),
        acp::Event::Exit(text) => ("exit", vec![Value::String(text)]),
        acp::Event::ReadFile(token, path, line, limit) => {
            let number =
                |n: Option<u64>| n.map_or(Value::Boolean(false), |n| Value::Number(n as f64));
            let fields = vec![
                Value::Number(token as f64),
                Value::String(path),
                number(line),
                number(limit),
            ];
            ("read-file", fields)
        }
        acp::Event::WriteFile(token, path, content) => (
            "write-file",
            vec![
                Value::Number(token as f64),
                Value::String(path),
                Value::String(content),
            ],
        ),
        acp::Event::Steered(outcome, prompt) => (
            "steered",
            vec![Value::String(outcome), Value::String(prompt)],
        ),
    };
    let mut items = vec![Value::String(kind.to_string())];
    items.extend(args);
    Value::List(items.into())
}

/// ウィンドウの分け方を, Lisp の値にします. ウィンドウは `(window バッファの名前 選んでいるか)`, 分けた所は
/// `(below|right 割合 上か左 下か右)`.
fn window_state(ed: &Editor, layout: &Layout) -> Value {
    let list = |items: Vec<Value>| Value::List(items.into());
    match layout {
        Layout::Window(id) => list(vec![
            Value::Symbol("window".to_string()),
            Value::String(ed.window_buffer(*id).unwrap_or_default().to_string()),
            Value::Boolean(*id == ed.selected_window()),
        ]),
        Layout::Split {
            direction,
            ratio,
            first,
            second,
        } => list(vec![
            Value::Symbol(
                match direction {
                    Direction::Below => "below",
                    Direction::Right => "right",
                }
                .to_string(),
            ),
            Value::Number(*ratio),
            window_state(ed, first),
            window_state(ed, second),
        ]),
    }
}

/// `window_state` の値から, ウィンドウの分け方を作ります.
fn window_layout(
    ed: &mut Editor,
    state: &Value,
    buffers: &mut std::collections::BTreeMap<usize, String>,
    selected: &mut Option<usize>,
) -> Result<Layout, String> {
    let invalid = || "Invalid window state".to_string();
    let Value::List(items) = state else {
        return Err(invalid());
    };
    let items: Vec<Value> = items.iter().cloned().collect();
    match items.as_slice() {
        [Value::Symbol(kind), Value::String(name), current] if kind == "window" => {
            let id = ed.new_window_id();
            buffers.insert(id, name.to_string());
            // 保存して読み直すと, 真偽値は記号 `t` と `nil` になる
            if matches!(current, Value::Boolean(true))
                || matches!(current, Value::Symbol(s) if s == "t")
            {
                *selected = Some(id);
            }
            Ok(Layout::Window(id))
        }
        [Value::Symbol(kind), Value::Number(ratio), first, second]
            if kind == "below" || kind == "right" =>
        {
            Ok(Layout::Split {
                direction: if kind == "below" {
                    Direction::Below
                } else {
                    Direction::Right
                },
                ratio: ratio.clamp(0.05, 0.95),
                first: Box::new(window_layout(ed, first, buffers, selected)?),
                second: Box::new(window_layout(ed, second, buffers, selected)?),
            })
        }
        _ => Err(invalid()),
    }
}
