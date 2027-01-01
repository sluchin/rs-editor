//! 画面のエディタ (`session`) のテスト. 画面は偽物 (描く内容を覚え, 問いに決めておいた答えを返す).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rseditor::scheme::value::Value;
use rseditor::session::{
    append_message, run, Front, Input, Session, AUTO_SAVE_TIMEOUT, MESSAGES_BUFFER, SCRATCH_TEXT,
};
use rseditor_core::editor::Editor;
use rseditor_core::frame::Frame;
use rseditor_core::startup::Options;

/// 偽の画面.
#[derive(Default)]
struct FakeFront {
    /// 自動保存のファイルの一覧を書くか.
    records: bool,
    /// 描いた内容 (最後が最新).
    frames: Mutex<Vec<Frame>>,
    /// 頼まれた操作.
    requests: Mutex<Vec<String>>,
    /// 問いの答え (無ければ Quit).
    answers: Mutex<VecDeque<Value>>,
    /// `C-g` を押したか (`interrupted` が, 1 度だけ真を返す).
    interrupt: std::sync::atomic::AtomicBool,
    /// 答えを待つ間に届く入力 (`request_idle` が, 待つ間に取り出させる).
    waiting: Mutex<Vec<Input>>,
    /// 選んでいないフレームに描いた内容.
    others: Mutex<Vec<(String, Frame)>>,
    /// 知らされたフレームの一覧と, 選んでいるフレーム (最後のもの).
    shown: Mutex<(Vec<String>, String)>,
    /// 使う人が選んだフレーム.
    focused: Mutex<Vec<String>>,
}

impl Front for FakeFront {
    fn records_session(&self) -> bool {
        self.records
    }

    fn frame(&self, frame: &Frame) {
        self.frames.lock().unwrap().push(frame.clone());
    }

    fn other_frame(&self, name: &str, frame: &Frame) {
        let mut others = self.others.lock().unwrap();
        others.push((name.to_string(), frame.clone()));
    }

    fn show_frames(&self, names: &[String], selected: &str) {
        *self.shown.lock().unwrap() = (names.to_vec(), selected.to_string());
    }

    fn frame_focused(&self, name: &str) {
        self.focused.lock().unwrap().push(name.to_string());
    }

    fn request_idle(
        &self,
        op: &str,
        args: Vec<Value>,
        idle: &dyn Fn(),
    ) -> Result<Value, rseditor_core::error::Error> {
        idle();
        self.request(op, args)
    }

    fn take_waiting_inputs(&self) -> Vec<Input> {
        std::mem::take(&mut *self.waiting.lock().unwrap())
    }

    fn interrupted(&self) -> bool {
        self.interrupt
            .swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    fn request(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        self.requests.lock().unwrap().push(op.to_string());
        if op.starts_with("read-") || op == "completing-read" {
            return self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| rseditor_core::error::Error::bare("quit"));
        }
        Ok(Value::Nil)
    }
}

fn setup() -> (Session<FakeFront>, Arc<FakeFront>) {
    let front = Arc::new(FakeFront::default());
    (Session::new(front.clone()).unwrap(), front)
}

fn key(session: &mut Session<FakeFront>, keys: &str) {
    for key in keys.split(' ') {
        session.handle(Input::Key {
            key: key.to_string(),
        });
    }
}

fn last(front: &FakeFront) -> Frame {
    front.frames.lock().unwrap().last().unwrap().clone()
}

fn text(session: &Session<FakeFront>) -> String {
    session.host().editor().current_buffer().text()
}

#[test]
fn test_startup_buffers() {
    let (session, _) = setup();
    let editor = session.host().editor();
    assert_eq!(editor.buffer_list(), vec!["*scratch*", MESSAGES_BUFFER]);
    assert_eq!(editor.current_buffer().text(), SCRATCH_TEXT);
    assert!(!editor.current_buffer().modified());
    assert!(editor.get_buffer(MESSAGES_BUFFER).unwrap().read_only());
    assert_eq!(
        editor.current_buffer().major_mode(),
        "lisp-interaction-mode"
    );
}

#[test]
fn test_keys_text_and_frames() {
    let (mut session, front) = setup();
    session.eval("(erase-buffer)").unwrap();
    key(&mut session, "a b C-b");
    let frame = last(&front);
    assert_eq!(frame.windows[0].point, 1);
    session.handle(Input::Text {
        text: "日本".to_string(),
    });
    assert_eq!(text(&session), "a日本b");
    // 本文は, 頼まれたバッファだけを送る. 送り直すときも
    assert_eq!(last(&front).buffers[0].text, None);
    session.handle(Input::Viewer {
        names: vec!["*scratch*".to_string()],
    });
    assert_eq!(last(&front).buffers[0].text.as_deref(), Some("a日本b"));
    key(&mut session, "C-f");
    assert_eq!(last(&front).buffers[0].text, None);
    session.handle(Input::Redraw);
    assert_eq!(last(&front).buffers[0].text.as_deref(), Some("a日本b"));
    // クリックで, カーソルを動かす (知らないウィンドウは, 何もしない)
    let click = |session: &mut Session<FakeFront>, window, column, anchor| {
        session.handle(Input::Click {
            window,
            row: 0,
            column,
            anchor,
            count: 1,
        });
        session.host().editor().current_buffer().point()
    };
    assert_eq!(click(&mut session, 1, 1, None), 1);
    assert_eq!(click(&mut session, 9, 0, None), 1);
    // ドラッグで選ぶと, 始めにマークを置く. 始めに戻すと, 外す
    click(&mut session, 1, 3, Some((0, 1)));
    assert_eq!(last(&front).windows[0].rows[0].region, [(1, 3)]);
    click(&mut session, 1, 1, Some((0, 1)));
    assert!(last(&front).windows[0].rows[0].region.is_empty());
    // コマンドを名前で動かす
    session.handle(Input::Command {
        name: "beginning-of-buffer".to_string(),
    });
    assert_eq!(session.host().editor().current_buffer().point(), 0);
    // 割り当ての無いキー
    key(&mut session, "C-x C-y");
    assert_eq!(last(&front).message, "C-x C-y is undefined");
}

#[test]
fn test_messages_questions_and_screen_requests() {
    let (mut session, front) = setup();
    session.eval("(message \"one\") (message \"\")").unwrap();
    assert_eq!(last(&front).message, "");
    let messages = session
        .host()
        .editor()
        .get_buffer(MESSAGES_BUFFER)
        .unwrap()
        .text();
    assert_eq!(messages, "one\n");
    // 失敗はエコー領域と *Messages* に出す
    assert!(session.eval("(car 1)").is_err());
    assert!(last(&front).message.starts_with("Wrong type argument"));
    // 問いの前に描く. 答えを返す
    front
        .answers
        .lock()
        .unwrap()
        .push_back(Value::String("typed".into()));
    let frames = front.frames.lock().unwrap().len();
    assert_eq!(
        session.eval("(read-string \"Name: \")").unwrap(),
        "\"typed\""
    );
    assert!(front.frames.lock().unwrap().len() > frames + 1);
    // C-g
    assert_eq!(
        session.eval("(read-string \"Name: \")").unwrap_err(),
        "Quit"
    );
    // 画面だけの操作は, 画面に頼む
    session.eval("(set-background-color \"black\")").unwrap();
    assert!(front
        .requests
        .lock()
        .unwrap()
        .contains(&"set-background-color".to_string()));
    // 読み取り専用の *Messages* にも書ける. カーソルが終わりでなければ, そのまま
    let mut editor = Editor::new();
    append_message(&mut editor, "a");
    editor.get_buffer_mut(MESSAGES_BUFFER).unwrap().set_point(0);
    append_message(&mut editor, "b");
    let buffer = editor.get_buffer(MESSAGES_BUFFER).unwrap();
    assert_eq!(buffer.text(), "a\nb\n");
    assert_eq!(buffer.point(), 0);
}

#[test]
fn test_keys_bindings_heights_and_macros() {
    let (mut session, front) = setup();
    assert_eq!(
        session.eval("(where-is-internal 'find-file)").unwrap(),
        "(\"C-x C-f\")"
    );
    assert_eq!(
        session
            .eval(
                "(list (key-binding \"C-x\") (key-binding \"C-x C-f\") (key-binding \"C-x C-y\"))"
            )
            .unwrap(),
        "(#t \"find-file\" #f)"
    );
    assert!(
        session
            .eval("(length (all-key-bindings))")
            .unwrap()
            .parse::<usize>()
            .unwrap()
            > 100
    );
    key(&mut session, "C-f");
    assert!(session.eval("(recent-keys)").unwrap().contains("\"C-f\""));
    assert_eq!(session.eval("(editor-command-names)").unwrap(), "()");
    assert!(session.eval("(command \"x\")").is_err());
    // 見えている行の数 (知らなければ 20)
    assert_eq!(session.eval("(window-body-height)").unwrap(), "20");
    session.handle(Input::Resize {
        heights: vec![(1, 7)],
    });
    assert_eq!(session.eval("(window-body-height)").unwrap(), "7");
    // キーボードマクロ
    session.eval("(erase-buffer)").unwrap();
    key(&mut session, "C-x ( a b C-x ) C-x e");
    assert_eq!(text(&session), "abab");
    session.eval("(execute-kbd-macro '(\"c\") 2)").unwrap();
    // 打ったキーが失敗すると, 待っているマクロのキーは捨てる. 失敗しないキーで流す
    key(&mut session, "C-e");
    assert_eq!(text(&session), "ababcc");
    assert_eq!(session.eval("(executing-kbd-macro-p)").unwrap(), "#f");
    // 繰り返すマクロは, 失敗するまで (ここでは, 打ったことにするキーが尽きるまで止める)
    session.eval("(execute-kbd-macro '(\"C-b\") 0)").unwrap();
    key(&mut session, "C-e");
    assert_eq!(session.host().editor().current_buffer().point(), 0);
    assert_eq!(last(&front).message, "Beginning of buffer");
}

#[test]
fn test_c_g_stops_a_macro_that_never_fails() {
    let (mut session, front) = setup();
    session.eval("(erase-buffer)").unwrap();
    // 失敗しないマクロを, 失敗するまで繰り返す. 繰り返している間に C-g を押すと, 止める
    front
        .interrupt
        .store(true, std::sync::atomic::Ordering::SeqCst);
    session.eval("(execute-kbd-macro '(\"x\") 0)").unwrap();
    key(&mut session, "a");
    assert_eq!(text(&session), "a");
    assert_eq!(last(&front).message, "Quit");
    // 止めたあとは, 続けて打てる
    key(&mut session, "b");
    assert_eq!(text(&session), "ab");
    // C-g の順番が来たら, 押したことは忘れる (次のマクロを, 止めない)
    front
        .interrupt
        .store(true, std::sync::atomic::Ordering::SeqCst);
    key(&mut session, "C-g");
    session.eval("(execute-kbd-macro '(\"c\") 2)").unwrap();
    key(&mut session, "C-e");
    assert_eq!(text(&session), "abcc");
}

#[test]
fn test_find_file_and_read_key_in_a_macro() {
    let (mut session, front) = setup();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "note").unwrap();
    session.handle(Input::FindFile {
        path: path.to_string_lossy().into_owned(),
    });
    assert_eq!(text(&session), "note");
    assert_eq!(last(&front).windows[0].buffer, "a.txt");
    // 開けないファイル (UTF-8 でない) は, エコー領域に出す
    let bad = dir.path().join("bad.bin");
    std::fs::write(&bad, [0xff, 0xfe]).unwrap();
    session.handle(Input::FindFile {
        path: bad.to_string_lossy().into_owned(),
    });
    assert!(!last(&front).message.is_empty());
    // マクロの中の read-key は, マクロのキーを読む
    session
        .eval("(define-command (ask) (insert (read-key \"Key: \")))")
        .unwrap();
    session.eval("(global-set-key \"C-c a\" 'ask)").unwrap();
    session
        .eval("(execute-kbd-macro '(\"C-c\" \"a\" \"z\"))")
        .unwrap();
    key(&mut session, "C-e");
    assert!(text(&session).contains('z'));
    // マクロでないときは, 画面に聞き, 最近のキーに覚える
    front
        .answers
        .lock()
        .unwrap()
        .push_back(Value::String("q".into()));
    key(&mut session, "C-c a");
    assert!(text(&session).contains('q'));
    assert!(session.eval("(recent-keys)").unwrap().contains("\"q\""));
}

#[test]
fn test_read_key_names_and_quit() {
    let (mut session, front) = setup();
    let answer = |key: &str| {
        front
            .answers
            .lock()
            .unwrap()
            .push_back(Value::String(key.into()))
    };
    answer("RET");
    assert_eq!(session.eval("(read-key \"Key: \")").unwrap(), "\"Enter\"");
    // C-g は, 許されていなければ, やめる
    answer("C-g");
    assert_eq!(session.eval("(read-key \"Key: \")").unwrap_err(), "Quit");
    answer("C-g");
    assert_eq!(session.eval("(read-key \"Key: \" #t)").unwrap(), "\"C-g\"");
    // まとめて届いた文字 (日本語の入力で確定した文字) は, 1 つずつ読む
    let typed = |keys: &[&str]| {
        let keys = keys.iter().map(|key| Value::String(key.to_string()));
        front
            .answers
            .lock()
            .unwrap()
            .push_back(Value::List(keys.collect()))
    };
    typed(&["日", "本", "語"]);
    assert_eq!(
        session
            .eval("(let* ((a (read-key)) (b (read-key)) (c (read-key))) (string-append a b c))")
            .unwrap(),
        "\"日本語\""
    );
    // 余った文字は, 次の入力には残さない
    typed(&["は", "い"]);
    assert_eq!(session.eval("(read-key)").unwrap(), "\"は\"");
    key(&mut session, "C-f");
    answer("x");
    assert_eq!(session.eval("(read-key)").unwrap(), "\"x\"");
    // 画面に聞いたキーは, マクロに覚える
    key(&mut session, "C-x (");
    answer("SPC");
    assert_eq!(session.eval("(read-key)").unwrap(), "\" \"");
    key(&mut session, "C-x )");
    assert!(session
        .host()
        .editor()
        .kbd_macro
        .last()
        .contains(&"SPC".to_string()));
}

#[test]
fn test_move_to_window_line() {
    let (mut session, front) = setup();
    session.eval("(erase-buffer)").unwrap();
    session
        .eval(
            "(let loop ((i 0)) (when (< i 30) (insert (format \"line %d\\n\" i)) (loop (+ i 1))))",
        )
        .unwrap();
    session.handle(Input::Resize {
        heights: vec![(1, 10)],
    });
    let point = |session: &mut Session<FakeFront>| session.eval("(point)").unwrap();
    // 一番上の行 (核が決める. カーソルが最後の行なので, 21 行目) から数える
    assert_eq!(session.eval("(move-to-window-line 0)").unwrap(), "0");
    assert_eq!(point(&mut session), "159");
    assert_eq!(session.eval("(move-to-window-line -1)").unwrap(), "9");
    assert_eq!(point(&mut session), "231");
    session.eval("(move-to-window-line)").unwrap();
    assert_eq!(point(&mut session), "199");
    assert!(front.requests.lock().unwrap().is_empty());
}

#[test]
fn test_init_file_and_run() {
    let dir = tempfile::tempdir().unwrap();
    let init = dir.path().join("init.scm");
    std::fs::write(&init, "(global-set-key \"C-c z\" 'end-of-buffer)").unwrap();
    let (mut session, front) = setup();
    session.load_init(Some(&init));
    assert_eq!(
        session.eval("user-init-file").unwrap(),
        format!("{:?}", init.to_string_lossy())
    );
    assert_eq!(
        session.eval("(key-binding \"C-c z\")").unwrap(),
        "\"end-of-buffer\""
    );
    // 無いファイルは, 読まない
    session.load_init(None);
    session.load_init(Some(&dir.path().join("none.scm")));
    // 失敗は, エコー領域と *Warnings* に出す
    std::fs::write(&init, "(car 1)").unwrap();
    session.load_init(Some(&init));
    session.handle(Input::Redraw);
    assert!(last(&front).message.contains("init.scm"));
    let warnings = session
        .host()
        .editor()
        .get_buffer("*Warnings*")
        .unwrap()
        .text();
    assert!(warnings.contains("An error occurred while loading the init file"));
    // 入力を順に処理し, 送り手が無くなったら終わる
    let front = Arc::new(FakeFront::default());
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(Input::Text {
            text: "x".to_string(),
        })
        .unwrap();
    drop(sender);
    run(
        front.clone(),
        None,
        &Options::default(),
        receiver,
        AUTO_SAVE_TIMEOUT,
    )
    .unwrap();
    let frames = front.frames.lock().unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[1].windows[0]
        .rows
        .iter()
        .any(|row| row.text.contains('x')));
    // 前のセッションのバッファを戻せなければ, 知らせる
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rseditor.desktop"), "(").unwrap();
    let init = home.path().join("init.scm");
    std::fs::write(&init, "(desktop-save-mode 1)").unwrap();
    let options = Options {
        init_directory: Some(home.path().display().to_string()),
        ..Options::default()
    };
    let front = Arc::new(FakeFront {
        records: true,
        ..FakeFront::default()
    });
    let (_, receiver) = std::sync::mpsc::channel();
    run(
        front.clone(),
        Some(&init),
        &options,
        receiver,
        AUTO_SAVE_TIMEOUT,
    )
    .unwrap();
    let frames = front.frames.lock().unwrap();
    let messages: Vec<&str> = frames.iter().map(|f| f.message.as_str()).collect();
    assert!(
        messages.iter().any(|m| m.starts_with("Desktop: ")),
        "{messages:?}"
    );
}

#[test]
fn test_auto_save_every_300_keys() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let path = file.to_string_lossy().into_owned();
    std::fs::write(&file, "hi\n").unwrap();
    let (mut session, front) = setup();
    session.eval(&format!("(find-file {path:?})")).unwrap();
    let auto = dir.path().join("#a.txt#");
    // 299 個目までは書かない
    key(&mut session, "x");
    for _ in 1..299 {
        key(&mut session, "C-f");
    }
    assert!(!auto.exists());
    // 300 個目で書く
    key(&mut session, "C-b");
    assert_eq!(std::fs::read_to_string(&auto).unwrap(), "xhi\n");
    assert_eq!(last(&front).message, "Auto-saving...done");
}

#[test]
fn test_auto_save_and_backup() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let path = file.to_string_lossy().into_owned();
    std::fs::write(&file, "hi\n").unwrap();
    let (mut session, front) = setup();
    session.eval(&format!("(find-file {path:?})")).unwrap();
    session.handle(Input::Text {
        text: "x".to_string(),
    });
    // 書き換えたバッファを, #名前# に書く
    session.auto_save();
    let auto = dir.path().join("#a.txt#");
    assert_eq!(std::fs::read_to_string(&auto).unwrap(), "xhi\n");
    assert_eq!(last(&front).message, "Auto-saving...done");
    // 書き換えていなければ, 書かない (描かない)
    let count = front.frames.lock().unwrap().len();
    session.auto_save();
    assert_eq!(front.frames.lock().unwrap().len(), count);
    // 保存すると, バックアップを残し, 自動保存のファイルを消す
    key(&mut session, "C-x C-s");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "xhi\n");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt~")).unwrap(),
        "hi\n"
    );
    assert!(!auto.exists());
    // 入力が無いまま時間が経つと, 自動保存する
    let front = Arc::new(FakeFront::default());
    let (sender, receiver) = std::sync::mpsc::channel();
    let watcher = front.clone();
    let thread = std::thread::spawn(move || {
        // 始めの描画 (エディタを作り終えた) を待ってから, 入力の無い時間を置く
        while watcher.frames.lock().unwrap().is_empty() {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(50));
        drop(sender);
    });
    run(
        front.clone(),
        None,
        &Options::default(),
        receiver,
        Duration::from_millis(5),
    )
    .unwrap();
    thread.join().unwrap();
}

#[test]
fn test_find_file_and_save_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt").to_string_lossy().into_owned();
    let (mut session, front) = setup();
    session
        .eval(
            "(define found '()) (define saved '())
             (add-hook 'find-file-hook (lambda () (set! found (cons (buffer-name) found))))
             (add-hook 'after-save-hook (lambda () (set! saved (cons (buffer-name) saved))))",
        )
        .unwrap();
    // 新しいバッファだけ, find-file-hook を動かす (そのバッファで)
    session.eval(&format!("(find-file {path:?})")).unwrap();
    session.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    session.eval(&format!("(find-file {path:?})")).unwrap();
    assert_eq!(session.eval("found").unwrap(), "(\"a.txt\")");
    // 保存したら, after-save-hook を動かす. "Wrote" の知らせは残す
    session.handle(Input::Text {
        text: "x".to_string(),
    });
    key(&mut session, "C-x C-s");
    assert_eq!(session.eval("saved").unwrap(), "(\"a.txt\")");
    assert_eq!(last(&front).message, format!("Wrote {path}"));
    // 別のバッファから保存しても (save-some-buffers など), そのバッファで動かす
    session
        .eval("(switch-to-buffer \"*scratch*\") (with-current-buffer \"a.txt\" (set-buffer-modified-p #t) (basic-save-buffer))")
        .unwrap();
    assert_eq!(session.eval("saved").unwrap(), "(\"a.txt\" \"a.txt\")");
}

#[test]
fn test_screen_answers_and_recent_keys() {
    let (mut session, front) = setup();
    // 画面の一番上の行が分からなければ (0 や nil), 本文の始めから数える
    for top in [Value::Number(0.0), Value::Nil] {
        front.answers.lock().unwrap().push_back(top);
        session.eval("(move-to-window-line 0)").unwrap();
        assert_eq!(session.host().editor().current_buffer().point(), 0);
    }
    // キーの並びでないものは, 何もしない. 回数が数でなければ 1 回
    session.eval("(execute-kbd-macro \"x\")").unwrap();
    session.eval("(execute-kbd-macro '(\"a\") \"n\")").unwrap();
    // 最近のキー (C-h l) は, 300 個まで覚える
    for _ in 0..301 {
        key(&mut session, "C-f");
    }
    assert_eq!(session.eval("(length (recent-keys))").unwrap(), "300");
}

#[test]
fn test_apply_startup_sets_the_directories_and_the_debug_flag() {
    let (mut session, _front) = setup();
    assert_eq!(session.eval("init-file-debug").unwrap(), "#f");
    assert_eq!(
        session.eval("user-emacs-directory").unwrap(),
        "\"~/.rseditor.d/\""
    );

    session.apply_startup(&Options {
        debug_init: true,
        chdir: Some("/tmp".to_string()),
        init_directory: Some("/tmp/conf".to_string()),
        ..Options::default()
    });

    assert_eq!(session.eval("init-file-debug").unwrap(), "#t");
    assert_eq!(
        session.eval("user-emacs-directory").unwrap(),
        "\"/tmp/conf/\""
    );
    assert_eq!(
        session.eval("(expand-file-name \"x\")").unwrap(),
        "\"/tmp/x\""
    );
    // 末尾に `/` があれば, そのまま
    session.apply_startup(&Options {
        init_directory: Some("/tmp/conf2/".to_string()),
        ..Options::default()
    });
    assert_eq!(
        session.eval("user-emacs-directory").unwrap(),
        "\"/tmp/conf2/\""
    );
}

#[test]
fn test_open_files_visits_each_file_and_shows_the_last() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.txt");
    let b = dir.path().join("b.txt");
    std::fs::write(&a, "A").unwrap();
    std::fs::write(&b, "B").unwrap();
    let (mut session, _front) = setup();

    session.open_files(&[
        a.to_string_lossy().into_owned(),
        b.to_string_lossy().into_owned(),
    ]);

    assert_eq!(session.eval("(buffer-name)").unwrap(), "\"b.txt\"");
    assert_eq!(session.eval("(buffer-string)").unwrap(), "\"B\"");
}

#[test]
fn test_tabs_are_created_switched_renamed_moved_and_closed() {
    let (mut session, front) = setup();
    // タブが 1 つの間は, タブの行を出さない
    key(&mut session, "C-x t 2");
    let frame = last(&front);
    assert_eq!(frame.tabs, vec!["*scratch*", "*scratch*"]);
    assert_eq!(frame.tab, 1);
    // 2 つめのタブで窓を分けて, 別のバッファを出す
    key(&mut session, "C-x 2");
    session.eval("(switch-to-buffer \"other\")").unwrap();
    key(&mut session, "C-x t r");
    session.eval("(tab-rename \"work\")").unwrap();
    assert_eq!(last(&front).tabs, vec!["*scratch*", "work"]);
    // 番号で切り替えると, 窓の配置が戻る
    session.handle(Input::SelectTab { number: 1 });
    let frame = last(&front);
    assert_eq!((frame.tab, frame.windows.len()), (0, 1));
    session.handle(Input::SelectTab { number: 2 });
    assert_eq!(last(&front).windows.len(), 2);
    // 範囲の外の番号は, エコー領域に出す
    session.handle(Input::SelectTab { number: 9 });
    assert_eq!(last(&front).message, "No such tab");
    // 次, 前, 移動
    key(&mut session, "C-x t o");
    assert_eq!(last(&front).tab, 0);
    key(&mut session, "C-x t O");
    assert_eq!(last(&front).tab, 1);
    session.eval("(tab-move 1)").unwrap();
    let frame = last(&front);
    assert_eq!((frame.tabs[0].as_str(), frame.tab), ("work", 0));
    // 名前で切り替える
    session.eval("(tab-switch \"*scratch*\")").unwrap();
    assert_eq!(last(&front).tab, 1);
    session.handle(Input::Command {
        name: "tab-new".to_string(),
    });
    assert_eq!(last(&front).tabs.len(), 3);
    session.eval("(tab-switch \"nothing\")").unwrap_err();
    // 閉じる: 他を閉じ，残りの 1 つは閉じられない
    key(&mut session, "C-x t 0");
    assert_eq!(last(&front).tabs.len(), 2);
    session.eval("(tab-close 1)").unwrap();
    assert!(last(&front).tabs.is_empty());
    session.eval("(tab-close)").unwrap_err();
    session.eval("(tab-close 7)").unwrap_err();
    key(&mut session, "C-x t 2");
    key(&mut session, "C-x t 2");
    key(&mut session, "C-x t 1");
    assert!(last(&front).tabs.is_empty());
    // 閉じたタブより後ろを選んでいたとき, 番号がずれない
    key(&mut session, "C-x t 2");
    key(&mut session, "C-x t 2");
    session.eval("(tab-close 1)").unwrap();
    assert_eq!(last(&front).tab, 1);
}

#[test]
fn test_debug_init_shows_the_failing_forms() {
    let dir = tempfile::tempdir().unwrap();
    let init = dir.path().join("init.scm");
    std::fs::write(&init, "(define (f) (car 1))\n(f)").unwrap();
    macro_rules! warnings {
        ($session:expr) => {
            $session
                .host()
                .editor()
                .get_buffer("*Warnings*")
                .unwrap()
                .text()
        };
    }
    // 普通は, 失敗の文だけ
    let (mut session, _front) = setup();
    session.load_init(Some(&init));
    assert!(!warnings!(session).contains("Backtrace:"));
    // --debug-init なら, 失敗した式を内側から並べる
    let (mut session, _front) = setup();
    session.apply_startup(&Options {
        debug_init: true,
        ..Options::default()
    });
    session.load_init(Some(&init));
    let text = warnings!(session);
    let at = text.find("Backtrace:").expect(&text);
    let trace: Vec<&str> = text[at..].lines().skip(1).map(str::trim).collect();
    assert_eq!(trace[0], "(car 1)");
    assert!(trace.contains(&"(f)"));
    // 跡が無い失敗 (読めないファイルなど) は, 文だけ
    assert_eq!(
        rseditor::session::init_error_text(&"plain".into(), true),
        "plain"
    );
}

#[test]
fn test_redisplay_draws_and_quit_requested_reads_c_g() {
    let (mut session, front) = setup();
    let before = front.frames.lock().unwrap().len();
    assert_eq!(session.eval("(redisplay)").unwrap(), "nil");
    // `redisplay` と, `eval` が終わりに描く分
    assert_eq!(front.frames.lock().unwrap().len(), before + 2);
    // C-g を押していなければ偽. 押していれば真で, 押したことは忘れる
    assert_eq!(session.eval("(quit-requested-p)").unwrap(), "#f");
    front
        .interrupt
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(session.eval("(quit-requested-p)").unwrap(), "#t");
    assert_eq!(session.eval("(quit-requested-p)").unwrap(), "#f");
}

#[test]
fn test_kbd_macro_query_reads_the_keyboard_and_stops_the_macro() {
    let (mut session, front) = setup();
    let answer = |key: &str| {
        front
            .answers
            .lock()
            .unwrap()
            .push_back(Value::String(key.into()))
    };
    // y と SPC は, マクロを続ける (キーは, マクロからでなく, 画面から読む)
    answer("y");
    assert_eq!(session.eval("(kbd-macro--ask \"Go? \")").unwrap(), "#t");
    answer("SPC");
    assert_eq!(session.eval("(kbd-macro--ask \"Go? \")").unwrap(), "#t");
    // IME で打つと, リストで届く. 余った文字は, 次の問いに残さない
    let keys = ["y", "z"].map(|key| Value::String(key.into()));
    front
        .answers
        .lock()
        .unwrap()
        .push_back(Value::List(keys.into_iter().collect()));
    assert_eq!(session.eval("(kbd-macro--ask \"Go? \")").unwrap(), "#t");
    answer("x");
    assert_eq!(session.eval("(read-key)").unwrap(), "\"x\"");
    // それ以外は, 残りのマクロを捨てる
    session
        .eval("(execute-kbd-macro '(\"a\" \"b\" \"c\"))")
        .unwrap();
    answer("n");
    assert_eq!(session.eval("(kbd-macro--ask \"Go? \")").unwrap(), "#f");
    key(&mut session, "x");
    assert!(text(&session).ends_with("buffer.\nx"));
}

#[test]
fn test_kbd_macro_query_with_prefix_enters_a_recursive_edit() {
    let (mut session, front) = setup();
    let answer = |keys: &str| {
        for key in keys.split(' ') {
            front
                .answers
                .lock()
                .unwrap()
                .push_back(Value::String(key.into()));
        }
    };
    session.eval("(erase-buffer)").unwrap();
    // 覚えている間の C-u C-x q は, 再帰編集に入る. その間のキー (Z) は, マクロに入れない
    answer("Z C-M-c");
    key(&mut session, "C-x ( a C-u C-x q b C-x )");
    assert_eq!(text(&session), "aZb");
    assert_eq!(
        session.eval("(kbd-macro-last)").unwrap(),
        "(\"a\" \"C-u\" \"C-x\" \"q\" \"b\")"
    );
    // 動かすと, 再帰編集でキーを画面から読み, C-M-c で続ける. C-] は, マクロを止める
    answer("Y C-M-c");
    key(&mut session, "C-x e");
    answer("W C-]");
    key(&mut session, "C-x e");
    assert_eq!(text(&session), "aZbaYbaW");
    assert_eq!(
        session
            .eval("(list (kbd-macro--suspend #t) (executing-kbd-macro-p) (kbd-macro--suspend #f))")
            .unwrap(),
        "(#f #f #t)"
    );
}

#[test]
fn test_step_edit_macro_goes_on_after_a_command_that_reads_a_key() {
    let (mut session, front) = setup();
    let answer = |keys: &str| {
        let keys = keys.split(' ').map(|key| Value::String(key.into()));
        front.answers.lock().unwrap().extend(keys);
    };
    session.eval("(erase-buffer)").unwrap();
    session
        .eval("(set! last-kbd-macro '(\"C-q\" \"x\" \"b\" \"c\"))")
        .unwrap();
    // C-q は, 印のキーを飛ばして, マクロの x を読む
    answer("y n y");
    key(&mut session, "C-x C-k SPC");
    assert_eq!(text(&session), "xc");
}

#[test]
fn test_eldoc_replaces_the_old_message_after_a_click() {
    let (mut session, front) = setup();
    session
        .eval("(begin (define (my-fn a b) a) (insert \"(my-fn 1)\") (eldoc-mode 1))")
        .unwrap();
    key(&mut session, "C-SPC");
    assert_eq!(last(&front).message, "Mark set");
    session.handle(Input::Command {
        name: "backward-char".to_string(),
    });
    assert_eq!(last(&front).message, "(my-fn A B)");
}

#[test]
fn test_tabs_are_closed_by_number() {
    let (mut session, front) = setup();
    key(&mut session, "C-x t 2");
    assert_eq!(last(&front).tabs.len(), 2);
    // 範囲の外の番号は、エコー領域に出す
    session.handle(Input::CloseTab { number: 9 });
    assert_eq!(last(&front).message, "No such tab");
    // 番号で閉じる
    session.handle(Input::CloseTab { number: 1 });
    // 1 つになると、核は名前を送らない (画面が、選んでいるバッファの名前を出す)
    assert!(last(&front).tabs.is_empty());
    // 最後の 1 つは閉じられない
    session.handle(Input::CloseTab { number: 1 });
    assert_eq!(
        last(&front).message,
        "Attempt to delete the sole tab in a frame"
    );
}

#[test]
fn test_tabs_are_moved_by_number_and_the_current_tab_follows() {
    let (mut session, front) = setup();
    key(&mut session, "C-x t 2");
    session.eval("(tab-rename \"b\")").unwrap();
    key(&mut session, "C-x t 2");
    session.eval("(tab-rename \"c\")").unwrap();
    session.eval("(tab-switch \"*scratch*\")").unwrap();
    let frame = last(&front);
    assert_eq!(
        (frame.tabs.clone(), frame.tab),
        (vec!["*scratch*".to_string(), "b".into(), "c".into()], 0)
    );
    // 選んでいるタブを動かすと、それについていく
    session.handle(Input::MoveTab { from: 1, to: 3 });
    let frame = last(&front);
    assert_eq!((frame.tabs[2].as_str(), frame.tab), ("*scratch*", 2));
    // 前のタブを後ろへ動かすと、選んでいるタブの番号が 1 つ減る
    session.handle(Input::MoveTab { from: 1, to: 3 });
    assert_eq!(last(&front).tab, 1);
    // 後ろのタブを前へ動かすと、選んでいるタブの番号が 1 つ増える
    session.handle(Input::MoveTab { from: 3, to: 1 });
    assert_eq!(last(&front).tab, 2);
    // 選んでいるタブと関係のない動きは、番号を変えない
    session.handle(Input::MoveTab { from: 1, to: 2 });
    assert_eq!(last(&front).tab, 2);
    // 範囲の外は、エコー領域に出す
    session.handle(Input::MoveTab { from: 1, to: 9 });
    assert_eq!(last(&front).message, "No such tab");
}

#[test]
fn test_screen_view_sends_rows_and_handles_clicks_scrolls_and_recenter() {
    let (mut session, front) = setup();
    let text: String = (0..100).map(|i| format!("line {i}\n")).collect();
    {
        let mut editor = session.host().editor();
        editor.current_buffer_mut().load(&text);
    }
    // 自前の表示を使うと知らせ, 窓の行と桁の数を送ると, 見えている行が届く
    session.handle(Input::Resize {
        heights: vec![(1, 10)],
    });
    session.handle(Input::Widths {
        widths: vec![(1, 40)],
    });
    let window = |front: &FakeFront| last(front).windows[0].clone();
    assert_eq!(window(&front).rows.len(), 10);
    assert_eq!(window(&front).rows[0].text, "line 0");
    // クリックとドラッグ (知らないウィンドウは, 何もしない)
    session.handle(Input::Click {
        window: 1,
        row: 2,
        column: 3,
        anchor: None,
        count: 1,
    });
    assert_eq!(session.host().editor().current_buffer().point(), 17);
    session.handle(Input::Click {
        window: 1,
        row: 3,
        column: 1,
        anchor: Some((2, 3)),
        count: 1,
    });
    assert_eq!(window(&front).rows[2].region, [(3, 6)]);
    session.handle(Input::Click {
        window: 9,
        row: 0,
        column: 0,
        anchor: None,
        count: 1,
    });
    assert_eq!(session.host().editor().current_buffer().point(), 22);
    // ダブルクリックで語を, トリプルクリックで行 (改行を含む) を選ぶ
    let click = |session: &mut rseditor::session::Session<FakeFront>, count| {
        session.handle(Input::Click {
            window: 1,
            row: 4,
            column: 1,
            anchor: None,
            count,
        });
        let editor = session.host().editor();
        let buffer = editor.current_buffer();
        (buffer.mark(), buffer.point(), buffer.mark_active())
    };
    assert_eq!(click(&mut session, 2), (Some(28), 32, true));
    assert_eq!(click(&mut session, 3), (Some(28), 35, true));
    // ホイールで下へ. カーソルは, 見えている行へ動く
    session.handle(Input::Scroll {
        window: 1,
        lines: 30,
    });
    assert_eq!(window(&front).top_line, 30);
    // recenter と move-to-window-line は, 核が持つ一番上の行で動く
    session.eval("(recenter 0)").unwrap();
    session.handle(Input::Redraw);
    assert_eq!(window(&front).top_line, 30);
    session.eval("(recenter)").unwrap();
    session.handle(Input::Redraw);
    assert_eq!(window(&front).top_line, 25);
    session.eval("(move-to-window-line 0)").unwrap();
    let editor = session.host().editor();
    let buffer = editor.current_buffer();
    assert_eq!(buffer.line_of_position(buffer.point()), 25);
}

#[test]
fn test_scroll_up_and_down_move_the_view() {
    let (mut session, front) = setup();
    let text: String = (0..100).map(|i| format!("line {i}\n")).collect();
    session.host().editor().current_buffer_mut().load(&text);
    let line = |session: &rseditor::session::Session<FakeFront>| {
        let editor = session.host().editor();
        let buffer = editor.current_buffer();
        buffer.line_of_position(buffer.point())
    };
    session.handle(Input::Resize {
        heights: vec![(1, 10)],
    });
    // 一番上の行を動かし, カーソルは窓の中に入れる. 本文の終わりが見えていれば, エラー
    session.eval("(scroll-up)").unwrap();
    session.handle(Input::Redraw);
    assert_eq!(last(&front).windows[0].top_line, 8);
    assert_eq!(line(&session), 8);
    session.eval("(scroll-down 3)").unwrap();
    session.handle(Input::Redraw);
    assert_eq!(last(&front).windows[0].top_line, 5);
    assert_eq!(line(&session), 8);
    session.eval("(goto-char (point-max))").unwrap();
    assert!(session.eval("(scroll-up)").is_err());
}

#[test]
fn test_viewport_limits_the_rule_colors_to_the_shown_lines() {
    let (mut session, _front) = setup();
    let text: String = (0..200).map(|i| format!("const a{i} = 1;\n")).collect();
    {
        let mut editor = session.host().editor();
        let buffer = editor.current_buffer_mut();
        buffer.load(&text);
        buffer.set_mode_name("js-mode");
    }
    let keywords = |session: &mut rseditor::session::Session<FakeFront>| {
        let editor = session.host().editor();
        let spans = editor.current_buffer().token_spans();
        spans
            .iter()
            .filter(|s| s.kind == rseditor_core::highlight::TokenKind::Keyword)
            .count()
    };
    assert_eq!(keywords(&mut session), 200);
    // 描くと, 見えている行 (と前後の余裕の行) だけに, 規則の色を付ける
    session.handle(Input::Resize {
        heights: vec![(1, 10)],
    });
    assert!(keywords(&mut session) < 200);
}

#[test]
fn test_tabs_and_windows_are_handled_while_the_minibuffer_waits_for_an_answer() {
    let (mut session, front) = setup();
    key(&mut session, "C-x t 2");
    session.eval("(tab-rename \"b\")").unwrap();
    assert_eq!(last(&front).tab, 1);
    // 答えを待つ間に、タブを選ぶ・動かす・閉じる・作る、ウィンドウを押す、効かない操作 (範囲の外) が届く
    *front.waiting.lock().unwrap() = vec![
        Input::SelectTab { number: 1 },
        Input::Click {
            window: 9,
            row: 0,
            column: 0,
            anchor: None,
            count: 1,
        },
        Input::MoveTab { from: 1, to: 2 },
        Input::CloseTab { number: 9 },
        Input::Command {
            name: "tab-new".to_string(),
        },
    ];
    front
        .answers
        .lock()
        .unwrap()
        .push_back(Value::String("typed".to_string()));
    let answer = session.eval("(read-string \"Name: \")").unwrap();
    assert!(answer.contains("typed"));
    let frame = last(&front);
    // 3 つのタブ (新しいタブを作った). 動かしたので、先頭は b
    assert_eq!(frame.tabs.len(), 3);
    assert_eq!(frame.tabs[0], "b");
    assert_eq!(frame.message, "No such tab");
    // 答えが済んだあとは、待つ入力は残らない
    assert!(front.waiting.lock().unwrap().is_empty());
}

#[test]
fn test_a_new_tab_shows_the_scratch_buffer() {
    let (mut session, front) = setup();
    session.eval("(switch-to-buffer \"other\")").unwrap();
    key(&mut session, "C-x t 2");
    let frame = last(&front);
    assert_eq!(frame.tabs, vec!["other", "*scratch*"]);
    assert_eq!(session.eval("(buffer-name)").unwrap(), "\"*scratch*\"");
    // 元のタブは、元のバッファのまま
    session.handle(Input::SelectTab { number: 1 });
    assert_eq!(session.eval("(buffer-name)").unwrap(), "\"other\"");
}

#[test]
fn test_loading_files_is_recorded_in_the_messages_buffer() {
    let dir = tempfile::tempdir().unwrap();
    let init = dir.path().join("init.scm");
    let lib = dir.path().join("lib.scm");
    std::fs::write(&init, "(define init-ran #t)").unwrap();
    std::fs::write(&lib, "(define lib-ran #t) (provide 'mylib)").unwrap();
    let (mut session, _front) = setup();
    session.load_init(Some(&init));
    session
        .eval(&format!("(load {:?}) (require 'mylib {:?})", lib, lib))
        .unwrap();
    let messages = session
        .host()
        .editor()
        .get_buffer(MESSAGES_BUFFER)
        .unwrap()
        .text();
    // 読んだファイルが、読んだ順に残る (読み込み済みの `require` は、読み直さない)
    assert_eq!(
        messages,
        format!(
            "Loading {0} (source)...done\nLoading {1} (source)...done\n",
            init.display(),
            lib.display()
        )
    );
}

#[test]
fn test_send_project_root_asks_the_screen_only_when_the_root_is_configured() {
    let (mut session, front) = setup();
    let asked = |front: &FakeFront| {
        front
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|op| *op == "project-root")
            .count()
    };
    session.send_project_root();
    assert_eq!(asked(&front), 0);
    session.eval("(set! project-default-root \"\")").unwrap();
    session.send_project_root();
    assert_eq!(asked(&front), 0);
    session
        .eval("(set! project-default-root \"/work/src\")")
        .unwrap();
    session.send_project_root();
    assert_eq!(asked(&front), 1);
}

#[test]
fn test_configured_root_takes_the_directory_out_of_the_printed_value() {
    use rseditor::session::configured_root;
    assert_eq!(
        configured_root("\"/work/src/\""),
        Some("/work/src".to_string())
    );
    assert_eq!(configured_root("\"/\""), Some("/".to_string()));
    // 出力で escape した `\` と `"` は, 元に戻す
    assert_eq!(
        configured_root(r#""C:\\work\\a\"b/""#),
        Some(r#"C:\work\a"b"#.to_string())
    );
    // ドライブの根は, `C:` にしない
    assert_eq!(configured_root("\"C:/\""), Some("C:/".to_string()));
    assert_eq!(configured_root("\"c:\""), Some("c:/".to_string()));
    assert_eq!(configured_root("#f"), None);
}

/// `*Completions*` のバッファを, ウィンドウに出しているか.
fn shows_completions(frame: &Frame) -> bool {
    frame.windows.iter().any(|w| w.buffer == "*Completions*")
}

#[test]
fn test_completions_are_listed_in_a_window_while_the_minibuffer_waits_and_closed_after() {
    let (mut session, front) = setup();
    session.handle(Input::Redraw);
    let before = last(&front).windows.len();
    *front.waiting.lock().unwrap() = vec![Input::Completions {
        items: vec!["a\"b/".to_string(), "c\\d\n".to_string(), "e".to_string()],
        selected: Some(1),
        width: 20,
    }];
    front
        .answers
        .lock()
        .unwrap()
        .push_back(Value::String("typed".to_string()));
    let answer = session.eval("(read-string \"Name: \")").unwrap();
    assert!(answer.contains("typed"));
    // 待つ間は、ウィンドウを分けて出した
    let shown = front
        .frames
        .lock()
        .unwrap()
        .iter()
        .any(|f| f.windows.len() == before + 1 && shows_completions(f));
    let messages: Vec<String> = front
        .frames
        .lock()
        .unwrap()
        .iter()
        .map(|f| f.message.clone())
        .collect();
    assert!(shown, "{messages:?}");
    // 問いが済んだら、閉じる
    assert_eq!(last(&front).windows.len(), before);
}

#[test]
fn test_completions_reuse_the_window_that_exists_and_give_it_back() {
    let (mut session, front) = setup();
    key(&mut session, "C-x 2");
    let before = last(&front).windows.len();
    session.handle(Input::Completions {
        items: vec!["x".to_string()],
        selected: None,
        width: 80,
    });
    assert_eq!(last(&front).windows.len(), before);
    assert!(shows_completions(&last(&front)));
    // 候補が空なら閉じる. 分けていないウィンドウは、残して、元のバッファに戻す
    session.handle(Input::Completions {
        items: Vec::new(),
        selected: None,
        width: 80,
    });
    assert_eq!(last(&front).windows.len(), before);
    assert!(!shows_completions(&last(&front)));
    // 何も出していないときに閉じても、何も起きない
    session.handle(Input::Completions {
        items: Vec::new(),
        selected: None,
        width: 80,
    });
    assert_eq!(last(&front).windows.len(), before);
}

#[test]
fn test_completions_input_defaults_the_width_and_the_selection() {
    let input: Input = serde_json::from_str(r#"{"kind":"completions","items":["a","b"]}"#).unwrap();
    assert_eq!(
        input,
        Input::Completions {
            items: vec!["a".to_string(), "b".to_string()],
            selected: None,
            width: 80,
        }
    );
}

#[test]
fn test_the_selected_completion_is_highlighted_with_a_javascript_regexp() {
    let (mut session, _front) = setup();
    session.handle(Input::Redraw);
    let items: Vec<String> = [
        "kill-line",
        "kill-word",
        "kill-region",
        "kill-ring",
        "a.b(c)",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut highlights = |selected: Option<usize>| {
        session.handle(Input::Completions {
            items: items.clone(),
            selected,
            width: 80,
        });
        let editor = session.host().editor();
        let buffer = editor.get_buffer("*Completions*").unwrap();
        buffer
            .highlights()
            .iter()
            .map(|h| (h.regexp.clone(), h.face.clone(), h.group))
            .collect::<Vec<_>>()
    };
    // 3 つ目: 80 桁に 2 列. 2 行目の 1 列目. 後ろは, 空白 2 つか行末 (`kill-region` が, 前が同じ別の候補に当たらない)
    assert_eq!(
        highlights(Some(2)),
        vec![(
            "^(kill-region)(?= {2}|$)".to_string(),
            "completions-highlight".to_string(),
            1
        )]
    );
    // 4 つ目は, 2 行目の 2 列目 (前の列の分の空白が先に付く). 記号は, 正規表現の意味を消す
    let column = highlights(Some(3));
    assert_eq!(column.len(), 1);
    assert!(
        column[0].0.starts_with("^kill-region") && column[0].0.ends_with("(kill-ring)(?= {2}|$)")
    );
    assert!(highlights(Some(4))[0]
        .0
        .ends_with("(a\\.b\\(c\\))(?= {2}|$)"));
    // 選んでいなければ, 強調しない
    assert!(highlights(None).is_empty());
}

#[test]
fn test_auto_revert_reads_the_changed_file_and_draws() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let path = file.to_string_lossy().into_owned();
    std::fs::write(&file, "old\n").unwrap();
    let (mut session, front) = setup();
    session.eval(&format!("(find-file {path:?})")).unwrap();
    session.eval("(auto-revert-mode 1)").unwrap();
    // 外で書き換わると, 読み直して描く
    std::fs::write(&file, "new\n").unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(10);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(later)
        .unwrap();
    session.auto_revert();
    let frame = last(&front);
    assert_eq!(frame.message, "Reverting buffer `a.txt'.");
    assert_eq!(frame.windows[0].rows[0].text, "new");
    // 変わっていなければ, 描かない (`auto-revert-interval` の間も, 見ない)
    let count = front.frames.lock().unwrap().len();
    session.auto_revert();
    assert_eq!(front.frames.lock().unwrap().len(), count);
}

#[test]
fn test_a_click_while_the_minibuffer_waits_moves_point() {
    let (mut session, front) = setup();
    session.handle(Input::Text {
        text: "hello".to_string(),
    });
    *front.waiting.lock().unwrap() = vec![Input::Click {
        window: 1,
        row: 0,
        column: 2,
        anchor: None,
        count: 1,
    }];
    front
        .answers
        .lock()
        .unwrap()
        .push_back(Value::String("typed".to_string()));
    session.eval("(read-string \"Name: \")").unwrap();
    assert_eq!(session.eval("(point)").unwrap(), "3");
}

#[test]
fn test_frame_carries_truncate_lines_and_selective_display() {
    let (mut session, front) = setup();
    key(&mut session, "C-x x t");
    let frame = last(&front);
    assert!(frame.truncate_lines);
    assert_eq!(frame.selective_display, None);
    key(&mut session, "C-u 2 C-x $");
    assert_eq!(last(&front).selective_display, Some(2));
}

#[test]
fn test_string_rectangle_previews_what_is_typed() {
    let (mut session, front) = setup();
    for c in ["a", "b", "c", "d"] {
        key(&mut session, c);
    }
    key(&mut session, "C-a C-SPC C-f C-f");
    front
        .answers
        .lock()
        .unwrap()
        .push_back(Value::String("XYZ".to_string()));
    // 問いを待つ間に, 入力が届く
    front.waiting.lock().unwrap().push(Input::Minibuffer {
        input: "X\"\\".to_string(),
    });
    let before = front.frames.lock().unwrap().len();
    key(&mut session, "C-x r t");
    let frames = front.frames.lock().unwrap()[before..].to_vec();
    // カーソルの行
    let row = |frame: &Frame| {
        let window = &frame.windows[0];
        window.rows[window.cursor.unwrap().0].text.clone()
    };
    assert!(frames.iter().any(|frame| row(frame) == "X\"\\cd"));
    // 答えた後は, 置き換えを残さない
    assert_eq!(row(&last(&front)), "XYZcd");
    // 答えた後に届いた入力は, 捨てる
    session.handle(Input::Minibuffer {
        input: "late".to_string(),
    });
}

/// フレームのウィンドウからの入力.
fn from_frame(session: &mut Session<FakeFront>, frame: &str, input: Input) {
    session.handle(Input::InFrame {
        frame: frame.to_string(),
        input: Box::new(input),
    });
}

/// 知らされたフレームの名前と, 選んでいるフレーム.
fn shown(front: &FakeFront) -> (Vec<String>, String) {
    front.shown.lock().unwrap().clone()
}

#[test]
fn test_frames_are_windows_of_the_screen() {
    let (mut session, front) = setup();
    from_frame(&mut session, "F1", Input::Redraw);
    assert_eq!(shown(&front), (vec!["F1".to_string()], "F1".to_string()));
    key(&mut session, "C-x 5 2");
    let both = vec!["F1".to_string(), "F2".to_string()];
    assert_eq!(shown(&front), (both.clone(), "F2".to_string()));
    let (name, frame) = front.others.lock().unwrap().last().unwrap().clone();
    assert_eq!(name, "F1");
    assert_eq!(frame.windows[0].buffer, "*scratch*");

    // F1 で打つと, F1 を選ぶ. 同じバッファなので, F2 にも変更が届く
    let text_input = |text: &str| Input::Text {
        text: text.to_string(),
    };
    from_frame(&mut session, "F1", text_input("x"));
    assert_eq!(shown(&front), (both, "F1".to_string()));
    assert_eq!(*front.focused.lock().unwrap(), ["F1"]);
    let (name, _) = front.others.lock().unwrap().last().unwrap().clone();
    assert_eq!(name, "F2");
    assert_eq!(text(&session), format!("{SCRATCH_TEXT}x"));

    // 変わらないフレームには, 送り直さない. 作り直したウィンドウには, 全体を送る
    let count = front.others.lock().unwrap().len();
    from_frame(&mut session, "F1", Input::Focus);
    let settled = front.others.lock().unwrap().len();
    from_frame(&mut session, "F1", Input::Focus);
    assert_eq!(front.others.lock().unwrap().len(), settled);
    assert!(settled <= count + 1);
    from_frame(&mut session, "F2", Input::Redraw);
    let (_, frame) = front.others.lock().unwrap().last().unwrap().clone();
    assert!(!frame.windows[0].rows.is_empty());

    // 閉じる. 閉じた後に届いた入力は, 捨てる
    from_frame(&mut session, "F2", Input::CloseWindow);
    assert_eq!(shown(&front).0, ["F1"]);
    from_frame(&mut session, "F2", text_input("y"));
    assert_eq!(text(&session), format!("{SCRATCH_TEXT}x"));
}

#[test]
fn test_closing_the_last_window_quits() {
    let (mut session, front) = setup();
    from_frame(&mut session, "F1", Input::CloseWindow);
    let quits = |front: &FakeFront| {
        let requests = front.requests.lock().unwrap();
        requests.iter().filter(|op| *op == "kill-emacs").count()
    };
    assert_eq!(quits(&front), 1);
    session.handle(Input::CloseWindow);
    assert_eq!(quits(&front), 2);
}

#[test]
fn test_every_frame_has_its_window_heights() {
    let (mut session, _) = setup();
    key(&mut session, "C-x 5 2");
    let window = session.host().editor().selected_window();
    let resize = |height| Input::Resize {
        heights: vec![(window, height)],
    };
    from_frame(&mut session, "F1", resize(11));
    from_frame(&mut session, "F2", resize(22));
    assert_eq!(session.eval("(window-body-height)").unwrap(), "22");
    from_frame(&mut session, "F1", Input::Focus);
    assert_eq!(session.eval("(window-body-height)").unwrap(), "11");
    // 端末の大きさは, 行の数と桁の数
    assert_eq!(session.eval("(term--window-size)").unwrap(), "(11 80)");
    let widths = |width| Input::Widths {
        widths: vec![(window, width)],
    };
    from_frame(&mut session, "F1", widths(70));
    from_frame(&mut session, "F2", widths(90));
    assert_eq!(session.eval("(term--window-size)").unwrap(), "(11 70)");
    from_frame(&mut session, "F2", Input::Focus);
    assert_eq!(session.eval("(term--window-size)").unwrap(), "(22 90)");
    session.handle(widths(60));
    assert_eq!(session.eval("(term--window-size)").unwrap(), "(22 60)");
}

#[cfg(unix)]
#[test]
fn test_requests_to_the_server_are_drawn_and_a_daemon_hides_its_last_window() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let (socket, file) = (dir.path().join("socket"), dir.path().join("a"));
    std::fs::write(&file, "served").unwrap();
    let front = Arc::new(FakeFront::default());
    let (tx, rx) = std::sync::mpsc::channel();
    let name = format!("--daemon={}", socket.display());
    let options = rseditor_core::startup::parse(&["-Q".to_string(), name]).unwrap();
    let shared = front.clone();
    let editor = std::thread::spawn(move || {
        rseditor::session::run(
            shared,
            None,
            &options,
            rx,
            rseditor::session::AUTO_SAVE_TIMEOUT,
        )
        .unwrap();
    });
    let shown = |text: &str| {
        for _ in 0..1000 {
            let frames = front.frames.lock().unwrap();
            let rows = frames.iter().flat_map(|f| f.windows.iter());
            if format!("{:?}", rows.collect::<Vec<_>>()).contains(text) {
                return true;
            }
            drop(frames);
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    };
    while !rseditor_core::client::server_running(socket.to_str().unwrap()) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut client = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    writeln!(client, "-current-frame -file {}", file.display()).unwrap();
    tx.send(Input::Server).unwrap();
    assert!(shown("served"), "{:?}", front.frames.lock().unwrap().last());
    // 最後のウィンドウを閉じても, 終わらずに隠れる
    tx.send(Input::CloseWindow).unwrap();
    drop(tx);
    editor.join().unwrap();
    let requests = front.requests.lock().unwrap();
    let count = |op: &str| requests.iter().filter(|r| *r == op).count();
    assert_eq!((count("frame--set-visible"), count("kill-emacs")), (2, 0));
}

#[cfg(unix)]
#[test]
fn test_term_takes_composed_text_and_answers_the_program() {
    let (mut session, _front) = setup();
    let wait = |session: &mut Session<FakeFront>, end: &str| {
        for _ in 0..500 {
            session.eval("(shell-tick)").unwrap();
            if text(session).contains(end) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no {end:?} in {:?}", text(session));
    };
    session.eval("(term \"/bin/cat\")").unwrap();
    // 文字をまとめて入れても (IME, 貼り付け), プログラムに送る
    session.handle(Input::Text {
        text: "日本語".to_string(),
    });
    key(&mut session, "RET");
    wait(&mut session, "日本語\n日本語");
    // 端末で表せないキーは, エディタのキーとして扱う
    key(&mut session, "<f13>");
    // 名前を変えても, 消しても, 端末はバッファについていく
    session.eval("(rename-buffer \"renamed\")").unwrap();
    session.handle(Input::Text {
        text: "again\n".to_string(),
    });
    wait(&mut session, "again");
    session.eval("(kill-buffer \"renamed\")").unwrap();
    assert_eq!(session.eval("(term--resize 5 5)").unwrap(), "#f");

    // 端末への問い合わせには, 端末が答える
    session.eval("(term \"/bin/sh\")").unwrap();
    session.handle(Input::Text {
        text: "stty -icanon -echo; printf '\\033[6n'; head -c 4 | od -c\n".to_string(),
    });
    wait(&mut session, "0000000 033   [");
    session.eval("(kill-buffer \"*terminal*\")").unwrap();

    // プログラムを省くと, シェルを動かす
    session.eval("(term \"\")").unwrap();
    session.handle(Input::Text {
        text: "echo ok-$((1+2))\n".to_string(),
    });
    wait(&mut session, "ok-3");
    session.eval("(kill-buffer \"*terminal*\")").unwrap();
}

#[test]
fn test_a_click_splits_the_typed_characters_for_undo() {
    let (mut session, _front) = setup();
    session.handle(Input::Resize {
        heights: vec![(1, 10)],
    });
    session.handle(Input::Widths {
        widths: vec![(1, 40)],
    });
    let key = |session: &mut rseditor::session::Session<FakeFront>, key: &str| {
        session.handle(Input::Key {
            key: key.to_string(),
        });
    };
    session.eval("(erase-buffer)").unwrap();
    key(&mut session, "a");
    key(&mut session, "b");
    // クリックの前と後に入れた文字は, 別々に戻す
    session.handle(Input::Click {
        window: 1,
        row: 0,
        column: 0,
        anchor: None,
        count: 1,
    });
    key(&mut session, "c");
    key(&mut session, "d");
    let text = |session: &rseditor::session::Session<FakeFront>| {
        session.host().editor().current_buffer().text()
    };
    assert_eq!(text(&session), "cdab");
    key(&mut session, "C-x");
    key(&mut session, "u");
    assert_eq!(text(&session), "ab");
}

#[test]
fn test_frame_marks_the_current_isearch_match() {
    let (mut session, front) = setup();
    session
        .eval("(insert \"ab ab ab\") (set-current-match 6 4)")
        .unwrap();
    let faces = |front: &FakeFront| {
        last(front).windows[0].rows[0]
            .faces
            .iter()
            .filter(|(_, _, names)| names.iter().any(|n| n == "isearch"))
            .map(|&(from, to, _)| (from, to))
            .collect::<Vec<_>>()
    };
    assert_eq!(faces(&front), [(3, 5)]);
    // やめると, 消える
    session.eval("(set-current-match #f)").unwrap();
    assert!(faces(&front).is_empty());
}

#[test]
fn test_command_errors_are_logged_but_key_echoes_are_not() {
    let (mut session, _) = setup();
    key(&mut session, "C-x C-g");
    key(&mut session, "<f2>");
    let log = session
        .eval("(with-current-buffer \"*Messages*\" (buffer-string))")
        .unwrap();
    assert_eq!(log, "\"Quit\\n<f2> is undefined\\n\"");
}
