//! ほかのプログラムからファイルを開かせるサーバー (`lisp/server.scm`) の試験.
#![cfg(unix)]

mod common;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

use common::Fixture;

/// サーバーを動かしているエディタ.
struct Setup {
    fx: Fixture,
    dir: tempfile::TempDir,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let fx = Fixture::sized(24, 80, &[]).unwrap();
    let s = Setup { fx, dir };
    let socket = s.path("socket");
    s.eval(&format!("(set! server-name {socket:?})"));
    for name in ["a", "b", "c"] {
        std::fs::write(s.path(name), "one\ntwo\nthree\n").unwrap();
    }
    s.eval("(server-start)");
    s
}

impl Setup {
    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).to_str().unwrap().to_string()
    }

    fn eval(&self, code: &str) -> String {
        self.fx.app.eval(code).unwrap()
    }

    /// 頼みを送り, エディタに処理させる.
    fn ask(&self, words: &str) -> UnixStream {
        let mut client = UnixStream::connect(self.path("socket")).unwrap();
        let dir = self.dir.path().display();
        writeln!(client, "-dir {dir}/ {words}").unwrap();
        self.tick();
        client
    }

    /// 起きたことが届くまで待って, 処理させる.
    fn tick(&self) {
        for _ in 0..1000 {
            if self.eval("(server-tick)") != "0" {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("no event");
    }

    fn buffer(&self) -> String {
        self.eval("(buffer-name)")
    }

    /// 選んでいるフレームの名前と, フレームの数.
    fn frames(&self) -> (String, String) {
        let count = self.eval("(length frame--list)");
        (self.eval("(server--frame-name)"), count)
    }

    /// キーを順に処理する. 2 つ目からは, 前のコマンドが読むキー.
    fn press(&mut self, keys: &str, answers: &str) {
        self.fx.feed(answers);
        self.fx.press(keys);
    }
}

/// つながりが切れるまで読む (初めの行は除く).
fn reply(mut client: UnixStream) -> String {
    let timeout = Some(std::time::Duration::from_secs(5));
    client.set_read_timeout(timeout).unwrap();
    let mut text = String::new();
    client
        .read_to_string(&mut text)
        .expect("the client is done");
    text.split_once('\n').unwrap().1.to_string()
}

/// まだつながっているか.
fn waiting(s: &Setup) -> usize {
    s.eval("(length server-clients)").parse().unwrap()
}

#[test]
fn test_client_waits_until_its_files_are_edited() {
    let mut s = setup();
    let client = s.ask("-current-frame -position +2:3 -file a -file b");
    assert_eq!((s.buffer().as_str(), waiting(&s)), ("\"a\"", 1));
    assert_eq!(s.eval("(point)"), "7");
    // 直してから C-x #: 保存を聞き, 開いたバッファを消して, 次のファイルへ移る
    s.eval("(insert \"X\")");
    s.press("C-x #", "y");
    assert_eq!(
        std::fs::read_to_string(s.path("a")).unwrap(),
        "one\ntwXo\nthree\n"
    );
    assert_eq!((s.buffer().as_str(), waiting(&s)), ("\"b\"", 1));
    assert_eq!(s.eval("(get-buffer \"a\")"), "#f");
    // 保存しないと答えても, 済んだことになる
    s.eval("(insert \"X\")");
    s.press("C-x #", "n");
    assert_eq!(
        std::fs::read_to_string(s.path("b")).unwrap(),
        "one\ntwo\nthree\n"
    );
    assert_eq!((reply(client), waiting(&s)), (String::new(), 0));
    s.press("C-x #", "");
    assert_eq!(s.eval("server--new-buffers"), "()");
}

#[test]
fn test_buffers_that_were_open_are_kept_and_read_again() {
    let mut s = setup();
    s.eval(&format!(
        "(find-file {:?}) (switch-to-buffer \"*scratch*\")",
        s.path("a")
    ));
    s.eval("(define done #f) (add-hook 'server-done-hook (lambda () (set! done (buffer-name))))");
    std::fs::write(s.path("a"), "changed").unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(9);
    let file = std::fs::File::options()
        .write(true)
        .open(s.path("a"))
        .unwrap();
    file.set_modified(later).unwrap();
    let client = s.ask("-current-frame -file a");
    assert_eq!(s.eval("(buffer-string)"), "\"changed\"");
    s.press("C-x #", "");
    assert_eq!(s.eval("done"), "\"a\"");
    assert_eq!(s.eval("(and (get-buffer \"a\") #t)"), "#t");
    // 残すバッファは, Emacs と同じく, 出したままにする
    assert_eq!(s.buffer(), "\"a\"");
    reply(client);
    // ファイルが消えていたら, 書くか聞く
    std::fs::remove_file(s.path("a")).unwrap();
    s.fx.feed("y");
    let client = s.ask("-current-frame -file a");
    assert_eq!(std::fs::read_to_string(s.path("a")).unwrap(), "changed\n");
    // 出ているウィンドウがあれば, それを選ぶ
    s.eval("(split-window) (other-window 1) (switch-to-buffer \"*scratch*\")");
    let second = s.ask("-current-frame -file a");
    assert_eq!((s.buffer().as_str(), waiting(&s)), ("\"a\"", 2));
    assert_eq!(s.eval("(length (window-list))"), "2");
    // バッファを消しても, 済んだことになる
    s.eval("(kill-buffer \"a\")");
    assert_eq!(
        (reply(client), reply(second)),
        (String::new(), String::new())
    );
}

#[test]
fn test_other_requests() {
    let mut s = setup();
    // 式の値を返す. 値の無い式は失敗
    let value = reply(s.ask("-current-frame -eval (+&_1&_2) -eval (list&_\"a&_b\")"));
    assert_eq!(value, "-print 3\n-print (\"a&_b\")\n");
    let error = reply(s.ask("-current-frame -eval (car&_1)"));
    assert!(error.starts_with("-error "), "{error}");
    let error = reply(s.ask("-current-frame -eval (signal&_'quit&_'())"));
    assert_eq!(error, "-error Quit\n");
    let error = reply(s.ask("-tty /dev/pts/1 xterm"));
    assert!(error.starts_with("-error Frames&_on"), "{error}");
    // 待たない
    assert_eq!(reply(s.ask("-nowait -current-frame -file a")), "");
    assert_eq!((s.buffer().as_str(), waiting(&s)), ("\"a\"", 0));
    // ディレクトリも開ける
    let client = s.ask("-current-frame -file .");
    s.press("C-x #", "");
    reply(client);
    // やめる
    s.press("M-x", "s e r v e r - e d i t - a b o r t RET");
    let client = s.ask("-current-frame -file b");
    s.eval("(server-edit-abort)");
    assert_eq!(reply(client), "-error Aborted&_by&_the&_user\n");
    // クライアントが先にいなくなった
    drop(s.ask("-current-frame -file b"));
    s.tick();
    assert_eq!(waiting(&s), 0);
}

#[test]
fn test_temporary_files_are_saved_and_killed() {
    let mut s = setup();
    s.eval("(set! server-kill-new-buffers #f) (set! server-client-instructions #f)");
    let client = s.ask("-current-frame -file draft -file c");
    s.eval("(insert \"mail\")");
    s.press("C-x #", "");
    assert_eq!(std::fs::read_to_string(s.path("draft")).unwrap(), "mail\n");
    assert_eq!(s.eval("(get-buffer \"draft\")"), "#f");
    // 普通のファイルのバッファは, 残す設定なら残る
    s.press("C-x #", "");
    assert_eq!(s.eval("(and (get-buffer \"c\") #t)"), "#t");
    reply(client);
    // 済んだあとは, 別のクライアントのバッファへ移る
    let first = s.ask("-current-frame -file a");
    let second = s.ask("-current-frame -file b");
    s.press("C-x #", "");
    assert_eq!(s.buffer(), "\"a\"");
    reply(second);
    s.press("C-x #", "");
    reply(first);
}

#[test]
fn test_client_frames_are_closed_when_done() {
    let mut s = setup();
    let client = s.ask("-window-system -file a");
    assert_eq!(s.frames(), ("\"F2\"".to_string(), "2".to_string()));
    s.press("C-x #", "");
    reply(client);
    assert_eq!(s.frames(), ("\"F1\"".to_string(), "1".to_string()));
    // ファイルの無い頼みは, フレームを閉じるまで待つ
    let client = s.ask("-window-system");
    assert_eq!(s.buffer(), "\"*scratch*\"");
    s.eval("(delete-frame)");
    reply(client);
    let client = s.ask("-window-system");
    s.press("C-x C-c", "");
    reply(client);
    let client = s.ask("-window-system");
    s.eval("(other-frame 1) (delete-other-frames)");
    reply(client);
    assert_eq!(reply(s.ask("-nowait -window-system -file a")), "");
    s.press("C-x C-c", "");
    assert_eq!(s.frames().1, "1");
    // 最後の 1 つは閉じない
    let client = s.ask("-window-system -file b");
    s.eval("(other-frame 1) (delete-frame)");
    assert_eq!((s.frames().1.as_str(), waiting(&s)), ("1", 1));
    s.press("C-x #", "");
    reply(client);
    assert_eq!(s.frames().1, "1");
}

#[test]
fn test_daemon_hides_the_last_frame() {
    let mut s = setup();
    assert_eq!(s.eval("(daemonp)"), "#f");
    let name = s.path("daemon");
    s.eval(&format!(
        "(set! server--daemon {name:?}) (server--start-daemon)"
    ));
    // 同じ名前で始めていれば, 始め直さない (届いた頼みを残す)
    let mut early = UnixStream::connect(&name).unwrap();
    writeln!(early, "-current-frame -eval 7").unwrap();
    s.eval("(server--start-daemon)");
    s.tick();
    assert_eq!(reply(early), "-print 7\n");
    assert_eq!(s.eval("server--hidden"), "#t");
    let ask = |words: &str| {
        let mut client = UnixStream::connect(&name).unwrap();
        writeln!(client, "-dir {}/ {words}", s.dir.path().display()).unwrap();
        s.tick();
        client
    };
    // 式だけなら, 出さない
    reply(ask("-current-frame -eval 1"));
    assert_eq!(s.eval("server--hidden"), "#t");
    let client = ask("-window-system -file a");
    assert_eq!(
        (s.frames().1.as_str(), s.eval("server--hidden").as_str()),
        ("1", "#f")
    );
    s.eval("(server-edit)");
    reply(client);
    assert_eq!(s.eval("server--hidden"), "#t");
    let client = ask("-current-frame -file a");
    s.eval("(save-buffers-kill-terminal)");
    reply(client);
    let client = ask("-current-frame -file a");
    s.eval("(delete-frame)");
    reply(client);
    assert_eq!(s.eval("server--hidden"), "#t");
    // 使われている名前では始められず, 終わる
    let other = Fixture::new();
    let code = format!("(set! server--daemon {name:?}) (server--start-daemon)");
    other.app.eval(&code).unwrap();
    assert_eq!(other.app.eval("server-process").unwrap(), "#f");
    s.press("M-x", "s a v e - b u f f e r s - k i l l - e m a c s RET");
    assert!(!std::path::Path::new(&name).exists());
}

#[test]
fn test_server_is_started_and_stopped() {
    let mut s = setup();
    let running = |s: &Setup| s.eval("(and server-process #t)") == "#t";
    s.eval("(server-mode 0)");
    assert!(!running(&s) && !std::path::Path::new(&s.path("socket")).exists());
    assert_eq!(s.eval("(server-tick)"), "0");
    assert_eq!(s.eval("(server--send 1 \"-print\" \"a\")"), "nil");
    assert_eq!(s.eval("(server--disconnect 1)"), "nil");
    assert_eq!(s.eval("(server--next-event)"), "#f");
    // 動いていなければ, C-x # で始まる
    s.press("C-x #", "");
    assert!(running(&s));
    s.press("C-u M-x", "s e r v e r - s t a r t RET");
    assert!(!running(&s));
    s.eval("(server-mode)");
    assert!(running(&s));
    // 待っているクライアントがいれば, 終わる前に聞く
    let client = s.ask("-current-frame -file a");
    s.press("C-x C-c", "n o RET");
    assert_eq!(waiting(&s), 1);
    s.press("C-x C-c", "y e s RET");
    assert!(!running(&s));
    reply(client);
}
