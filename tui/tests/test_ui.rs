//! 画面の要る操作 (`ui`): ミニバッファの入力, 補完, キーの問い, スクロールなどのテスト.

mod common;
use common::Fixture;

/// 文字列を, キーの並び (空白で区切る) にする.
fn keys_of(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c == ' ' {
                "SPC".to_string()
            } else {
                c.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn test_read_string_editing_keys() {
    let fx = Fixture::new();
    // 初めの入力に, 書き足し, 動かし, 消す
    fx.feed("a b c C-a X C-e Y C-b C-b Z C-f C-k RET");
    assert_eq!(
        fx.app.eval("(read-string \"Q: \" \"ini\")").unwrap(),
        "\"XiniabZc\""
    );
    // 後ろへ消す, 前へ消す, 行の先頭と終わり, 矢印, 文字でないキーは無視する
    fx.feed("a b c d e DEL <left> <left> C-d <delete> <home> <right> C-q <end> f RET");
    assert_eq!(fx.app.eval("(read-string \"Q: \")").unwrap(), "\"abf\"");
    // 画面の最後の行に, 問いと入力を出す
    fx.feed("x y");
    let _ = fx.app.eval("(read-string \"Prompt: \")");
    let screen = fx.screen();
    assert_eq!(screen.last().unwrap(), "Prompt: xy");
    assert_eq!(fx.cursor(), (11, 10));
    // C-g でやめる. 入力が終わっても, やめる
    fx.feed("a C-g");
    assert_eq!(fx.app.eval("(read-string \"Q: \")").unwrap_err(), "Quit");
    fx.feed("a");
    assert_eq!(fx.app.eval("(read-string \"Q: \")").unwrap_err(), "Quit");
    // 幅の広い文字の問い
    fx.feed("RET");
    fx.app.eval("(read-string \"名前: \")").unwrap();
    assert_eq!(fx.cursor(), (11, 6));
}

#[test]
fn test_read_key_names() {
    let fx = Fixture::new();
    for (key, name) in [
        ("y", "\"y\""),
        ("SPC", "\" \""),
        ("RET", "\"Enter\""),
        ("DEL", "\"Backspace\""),
        ("<delete>", "\"Delete\""),
        ("ESC", "\"Escape\""),
        ("!", "\"!\""),
    ] {
        fx.feed(key);
        assert_eq!(fx.app.eval("(read-key \"Save? \")").unwrap(), name, "{key}");
    }
    assert_eq!(fx.screen().last().unwrap(), "Save?");
    fx.feed("C-g");
    assert_eq!(fx.app.eval("(read-key)").unwrap_err(), "Quit");
}

#[test]
fn test_completing_read() {
    let fx = Fixture::new();
    let ask = "(completing-read \"Pick: \" '(\"apple\" \"apricot\" \"banana\"))";
    // 1 つに決まる
    fx.feed("b TAB RET");
    assert_eq!(fx.app.eval(ask).unwrap(), "\"banana\"");
    assert_eq!(fx.app.message(), "[Sole completion]");
    // 共通の前の部分まで補い, 候補を出す
    fx.feed("a TAB RET");
    assert_eq!(fx.app.eval(ask).unwrap(), "\"ap\"");
    assert_eq!(fx.app.message(), "apple apricot");
    // 合うものが無い
    fx.feed("z TAB RET");
    assert_eq!(fx.app.eval(ask).unwrap(), "\"z\"");
    assert_eq!(fx.app.message(), "[No match]");
    // 補完しない入力では, 何も変えない
    fx.feed("q TAB RET");
    assert_eq!(fx.app.eval("(read-string \"Q: \")").unwrap(), "\"q\"");
    // 候補に無い入力は, 聞き直す
    fx.feed("z RET DEL a p p l e RET");
    let strict = "(completing-read \"Pick: \" '(\"apple\" \"apricot\") #f #t)";
    assert_eq!(fx.app.eval(strict).unwrap(), "\"apple\"");
}

#[test]
fn test_completing_read_partial_completion() {
    let fx = Fixture::new();
    // 前方一致が無ければ, 単語の頭文字で探す (f-f は find-file)
    let ask = "(completing-read \"Pick: \" '(\"find-file\" \"forward-char\" \"fill-file\"))";
    fx.feed("f - c TAB RET");
    assert_eq!(fx.app.eval(ask).unwrap(), "\"forward-char\"");
    assert_eq!(fx.app.message(), "[Sole completion]");
    // 複数に当たれば, 入力のまま候補の一覧 (*Completions*) を出す
    fx.feed("f - f TAB RET");
    assert_eq!(fx.app.eval(ask).unwrap(), "\"f-f\"");
    assert_eq!(fx.app.message(), "");
    // 区切りが違えば, 当たらない
    fx.feed("f _ f TAB RET");
    assert_eq!(fx.app.eval(ask).unwrap(), "\"f_f\"");
    assert_eq!(fx.app.message(), "[No match]");
}

#[test]
fn test_file_name_completion() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), "").unwrap();
    std::fs::write(dir.path().join("alps.txt"), "").unwrap();
    std::fs::create_dir(dir.path().join("beta")).unwrap();
    let base = dir.path().to_str().unwrap();
    let mut fx = Fixture::new();
    let ask = |fx: &mut Fixture, typed: &str| {
        fx.feed(&format!("{} TAB RET", keys_of(typed)));
        fx.app.eval("(read-file-name \"File: \")").unwrap()
    };
    assert_eq!(
        ask(&mut fx, &format!("{base}/b")),
        format!("\"{base}/beta/\"")
    );
    assert_eq!(
        ask(&mut fx, &format!("{base}/al")),
        format!("\"{base}/alp\"")
    );
    assert_eq!(
        fx.app.message(),
        "alpha.txt alps.txt".replace(
            "alpha.txt alps.txt",
            &format!("{base}/alpha.txt {base}/alps.txt")
        )
    );
    assert_eq!(
        ask(&mut fx, &format!("{base}/zz")),
        format!("\"{base}/zz\"")
    );
    assert_eq!(fx.app.message(), "[No match]");
    // ディレクトリの無い名前は, 今のディレクトリから探す. 読めないディレクトリは, 候補が無い
    assert_eq!(ask(&mut fx, "no-such-file-zz"), "\"no-such-file-zz\"");
    assert_eq!(ask(&mut fx, "/no-such-dir-zz/a"), "\"/no-such-dir-zz/a\"");
}

#[test]
fn test_find_file_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.txt");
    std::fs::write(&path, "hello\n").unwrap();
    let mut fx = Fixture::new();
    fx.feed(&format!("{} RET", keys_of(path.to_str().unwrap())));
    fx.press("C-x C-f");
    assert_eq!(fx.text(), "hello\n");
    fx.press("x");
    fx.press("C-x C-s");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "xhello\n");
    assert!(fx.app.message().starts_with("Wrote "));
    // 保存するものが無い
    fx.press("C-x C-s");
    assert_eq!(fx.app.message(), "(No changes need to be saved)");
    // 別の名前に書く. 別のバッファに移る
    let other = dir.path().join("copy.txt");
    fx.feed(&format!("{} RET", keys_of(other.to_str().unwrap())));
    fx.press("C-x C-w");
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "xhello\n");
    fx.feed("*scratch* RET");
    fx.press("C-x b");
    assert_eq!(fx.app.host().editor().current_buffer_name(), "*scratch*");
}

#[test]
fn test_kill_buffer_command() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("k.txt");
    std::fs::write(&path, "k").unwrap();
    let mut fx = Fixture::new();
    fx.feed(&format!("{} RET", keys_of(path.to_str().unwrap())));
    fx.press("C-x C-f");
    // 既定は今のバッファ. 書き換えていなければ, すぐ消す
    fx.feed("RET");
    fx.press("C-x k");
    assert_eq!(
        fx.app.host().editor().buffer_list(),
        vec!["*scratch*", "*Messages*"]
    );
    // 書き換えたファイルのバッファは, 聞いてから消す. no なら, 何も言わずに残す
    fx.feed(&format!("{} RET", keys_of(path.to_str().unwrap())));
    fx.press("C-x C-f");
    fx.press("x");
    fx.feed("RET n o RET");
    fx.press("C-x k");
    assert_ne!(fx.app.message(), "Quit");
    assert_eq!(fx.app.host().editor().buffer_list().len(), 3);
    fx.feed("RET y e s RET");
    fx.press("C-x k");
    assert_eq!(
        fx.app.host().editor().buffer_list(),
        vec!["*scratch*", "*Messages*"]
    );
}

#[test]
fn test_exit_flows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("e.txt");
    std::fs::write(&path, "e").unwrap();
    // 変更が無ければ, すぐ終わる
    let mut fx = Fixture::sized(12, 30, &[path.to_str().unwrap().to_string()]).unwrap();
    fx.press("C-x C-c");
    assert!(fx.app.quit());
    // 変更があれば保存するか聞く. y で保存して, 終わる
    let mut fx = Fixture::sized(12, 30, &[path.to_str().unwrap().to_string()]).unwrap();
    fx.press("x");
    fx.feed("y");
    fx.press("C-x C-c");
    assert!(fx.app.quit());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "xe\n");
    // 保存せずに, 終わらない
    let mut fx = Fixture::sized(12, 30, &[path.to_str().unwrap().to_string()]).unwrap();
    fx.press("x");
    fx.feed("n n o RET");
    fx.press("C-x C-c");
    assert!(!fx.app.quit());
    // 保存せずに, 終わる
    fx.feed("n y e s RET");
    fx.press("C-x C-c");
    assert!(fx.app.quit());
}

#[test]
fn test_windows_commands() {
    let mut fx = Fixture::new();
    fx.press("a b c");
    fx.press("C-x 2");
    assert_eq!(fx.app.host().editor().window_list(), vec![1, 2]);
    fx.press("C-x o");
    assert_eq!(fx.app.host().editor().selected_window(), 2);
    fx.press("C-x 3");
    assert_eq!(fx.app.host().editor().window_list().len(), 3);
    fx.press("C-x 0");
    assert_eq!(fx.app.host().editor().window_list().len(), 2);
    fx.press("M-2 C-x o");
    assert_eq!(fx.app.host().editor().window_list().len(), 2);
    fx.press("C-x 1");
    assert_eq!(fx.app.host().editor().window_list().len(), 1);
    fx.press("C-x 0");
    assert_eq!(
        fx.app.message(),
        "Attempt to delete minibuffer or sole ordinary window"
    );
}

#[test]
fn test_scrolling() {
    let mut fx = Fixture::sized(8, 20, &[]).unwrap();
    // 画面より長い本文
    for i in 0..30 {
        fx.press(&format!("l {} {}", i / 10, i % 10));
        fx.press("RET");
    }
    fx.press("M-<");
    // 画面の高さ - 2 行ずつ進む. 窓の外に出たカーソルは, 一番上の行へ動く
    fx.press("C-v");
    assert_eq!(fx.point(), 16);
    // 戻しても, カーソルが窓の中に残るなら, 動かない (Emacs と同じ)
    fx.press("M-v");
    assert_eq!(fx.point(), 16);
    fx.app.draw();
    assert_eq!(fx.screen()[0], "l00");
    fx.press("M-<");
    fx.press("C-v C-l");
    fx.app.draw();
    let screen = fx.screen();
    assert_eq!(screen[0], "l01");
    // `recenter` の引数は, カーソルを置く行 (負の数は一番下から)
    for (arg, top) in [("0", "l06"), ("1", "l05"), ("-1", "l01")] {
        fx.press("M-<");
        fx.app
            .eval(&format!("(begin (forward-line 6) (recenter {arg}))"))
            .unwrap();
        fx.app.draw();
        assert_eq!(fx.screen()[0], top, "{arg}");
    }
    // 最後まで進むと, エラー
    fx.press("M->");
    fx.press("C-v");
    assert_eq!(fx.app.message(), "End of buffer");
    fx.press("M-<");
    fx.press("<prior>");
    assert_eq!(fx.app.message(), "Beginning of buffer");
    // 長い行を切る設定でも, 同じ行の数だけ進む
    fx.press("C-x x t");
    fx.press("C-v");
    assert_eq!(fx.point(), 16);
}

#[test]
fn test_kbd_macro_ask_reads_the_keyboard_and_stops_the_macro() {
    let fx = Fixture::new();
    fx.feed("y");
    assert_eq!(fx.app.eval("(kbd-macro--ask \"Go? \")").unwrap(), "#t");
    fx.feed("SPC");
    assert_eq!(fx.app.eval("(kbd-macro--ask \"Go? \")").unwrap(), "#t");
    assert_eq!(fx.screen().last().unwrap(), "Go?");
    // それ以外のキーは, マクロを止める
    fx.feed("n");
    assert_eq!(fx.app.eval("(kbd-macro--ask \"Go? \")").unwrap(), "#f");
    // 入力が終わっていれば, やめる
    assert_eq!(
        fx.app.eval("(kbd-macro--ask \"Go? \")").unwrap_err(),
        "Quit"
    );
}

#[test]
fn test_read_string_kills_and_yanks_with_the_kill_ring() {
    let fx = Fixture::new();
    // 単語の移動と, 切って貼る (エディタと同じ kill-ring)
    fx.feed("o n e SPC t w o C-a M-f M-d C-y C-y RET");
    assert_eq!(
        fx.app.eval("(read-string \"Q: \")").unwrap(),
        "\"one two two\""
    );
    fx.feed("C-y RET");
    assert_eq!(fx.app.eval("(read-string \"Q: \")").unwrap(), "\" two\"");
}

#[test]
fn test_recenter_top_bottom_cycles_and_scroll_takes_arguments() {
    let mut fx = Fixture::sized(8, 20, &[]).unwrap();
    for i in 0..30 {
        fx.press(&format!("l {} {}", i / 10, i % 10));
        fx.press("RET");
    }
    fx.press("M-<");
    fx.app.eval("(forward-line 10)").unwrap();
    let top = |fx: &mut Fixture| {
        fx.app.draw();
        fx.screen()[0].clone()
    };
    // C-l: 真ん中, 上, 下の順に置き, また真ん中
    fx.press("C-l");
    assert_eq!(top(&mut fx), "l07");
    fx.press("C-l");
    assert_eq!(top(&mut fx), "l10");
    fx.press("C-l");
    assert_eq!(top(&mut fx), "l05");
    fx.press("C-l");
    assert_eq!(top(&mut fx), "l07");
    // 前置引数があれば, その行に置く. 置き場所の並びに, 行の数も書ける
    fx.press("C-u 2 C-l");
    assert_eq!(top(&mut fx), "l08");
    fx.app.eval("(set! recenter-positions '(1 top))").unwrap();
    fx.press("C-l");
    assert_eq!(top(&mut fx), "l09");
    fx.press("C-l");
    assert_eq!(top(&mut fx), "l10");
    // C-v の前置引数は, スクロールする行の数. `-` は逆向き
    fx.press("C-u 3 C-v");
    assert_eq!(top(&mut fx), "l13");
    fx.press("M-- C-v");
    assert_eq!(top(&mut fx), "l09");
    fx.press("C-u 2 M-v");
    assert_eq!(top(&mut fx), "l07");
}

#[test]
fn test_scrolling_a_wrapped_line_uses_the_drawn_width() {
    let mut fx = Fixture::sized(8, 20, &[]).unwrap();
    // 1 行に, 画面より長い本文 (20 桁で 1 つずつ折り返す)
    let line: String = (0..30).map(|i| format!("{i:<20}")).collect();
    fx.app.eval(&format!("(insert \"{line}\")")).unwrap();
    fx.press("M-<");
    fx.app.draw();
    fx.press("C-v");
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), "4");
    fx.press("C-v");
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), "8");
}

#[test]
fn test_messages_are_logged_but_key_echoes_are_not() {
    let mut fx = Fixture::new();
    fx.app.eval("(message \"hello\")").unwrap();
    fx.app.eval("(message \"\")").unwrap();
    fx.press("C-x");
    assert_eq!(fx.app.message(), "C-x-");
    fx.press("C-g");
    let log = fx
        .app
        .eval("(with-current-buffer \"*Messages*\" (list (buffer-string) (buffer-read-only)))")
        .unwrap();
    assert_eq!(log, "(\"hello\\nQuit\\n\" #t)");
}

#[test]
fn test_completion_list_of_the_minibuffer() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), "").unwrap();
    std::fs::write(dir.path().join("alps.txt"), "").unwrap();
    std::fs::create_dir(dir.path().join("alpine")).unwrap();
    let base = dir.path().to_str().unwrap();
    let fx = Fixture::new();
    // 見せた候補を覚える
    fx.app
        .eval(
            "(define shown '()) (define (completion--list-show items . _) (set! shown items)) \
             (define (completion--list-hide) (set! shown (cons 'hidden shown)))",
        )
        .unwrap();
    // それ以上補完できないときに, 名前だけの一覧を出し, 答えたら閉じる
    fx.feed(&format!("{} TAB RET", keys_of(&format!("{base}/alp"))));
    fx.app.eval("(read-file-name \"File: \")").unwrap();
    assert_eq!(
        fx.app.eval("shown").unwrap(),
        "(hidden \"alpha.txt\" \"alpine/\" \"alps.txt\")"
    );
    // 入力が変わったら閉じる
    fx.feed("a TAB x RET");
    fx.app
        .eval("(completing-read \"Pick: \" '(\"apple\" \"avocado\"))")
        .unwrap();
    assert_eq!(
        fx.app.eval("shown").unwrap(),
        "(hidden \"apple\" \"avocado\")"
    );
}

#[test]
fn test_file_name_after_the_default_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("only.txt"), "").unwrap();
    let base = dir.path().to_str().unwrap();
    let fx = Fixture::new();
    // 既定の入力の後ろに, `/` から打ち直す
    fx.feed(&format!("{} TAB RET", keys_of(&format!("{base}/on"))));
    assert_eq!(
        fx.app
            .eval("(read-file-name \"File: \" \"/tmp/\")")
            .unwrap(),
        format!("\"{base}/only.txt\"")
    );
    // `~/` はホームのディレクトリから補完し, 書き方は変えない
    fx.feed("~ / TAB RET");
    let answer = fx.app.eval("(read-file-name \"File: \" \"x/\")").unwrap();
    assert!(answer.starts_with("\"~/"), "{answer}");
}

#[test]
fn test_line_numbers_are_drawn() {
    let fx = Fixture::sized(8, 20, &[]).unwrap();
    fx.app.eval("(insert \"one\\ntwo\")").unwrap();
    fx.app.eval("(display-line-numbers-mode 1)").unwrap();
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), "  1 one");
    assert_eq!(fx.screen()[1].trim_end(), "  2 two");
    assert_eq!(fx.cursor(), (1, 7));
    // 番号の分, 折り返しは早くなる
    fx.app.eval("(insert \"0123456789abcdefg\")").unwrap();
    fx.app.draw();
    assert_eq!(fx.screen()[1].trim_end(), "  2 two0123456789abc");
    assert_eq!(fx.screen()[2].trim_end(), "    defg");
    // 番号を出せないほど狭ければ, 出さない
    let narrow = Fixture::sized(6, 3, &[]).unwrap();
    narrow.app.eval("(insert \"ab\")").unwrap();
    narrow.app.eval("(display-line-numbers-mode 1)").unwrap();
    narrow.app.draw();
    assert_eq!(narrow.screen()[0].trim_end(), "ab");
}

#[test]
fn test_modified_keys_of_terminals() {
    use rseditor_tui::ncurses_screen::decode_sequence;
    for (sequence, key) in [
        ("1;5C", "C-<right>"),
        ("1;3D", "M-<left>"),
        ("1;2A", "S-<up>"),
        ("1;8B", "C-M-S-<down>"),
        ("H", "<home>"),
        ("F", "<end>"),
        ("1~", "<home>"),
        ("4~", "<end>"),
        ("3;5~", "C-<delete>"),
        ("5~", "<prior>"),
        ("6~", "<next>"),
        ("P", "<f1>"),
        ("1;5Q", "C-<f2>"),
        ("1;5R", "C-<f3>"),
        ("1;2S", "S-<f4>"),
        ("11~", "<f1>"),
        ("12~", "<f2>"),
        ("13~", "<f3>"),
        ("14~", "<f4>"),
        ("15;5~", "C-<f5>"),
        ("17;5~", "C-<f6>"),
        ("18;5~", "C-<f7>"),
        ("19;5~", "C-<f8>"),
        ("20;3~", "M-<f9>"),
        ("21;5~", "C-<f10>"),
        ("23;5~", "C-<f11>"),
        ("24;5~", "C-<f12>"),
    ] {
        assert_eq!(
            decode_sequence(sequence).as_deref(),
            Some(key),
            "{sequence}"
        );
    }
    for unknown in ["", "Z", "16~", "99~", "1;0C"] {
        assert_eq!(decode_sequence(unknown), None, "{unknown}");
    }
}

#[test]
fn test_keys_read_by_ncurses() {
    use ncurses::{WchResult, KEY_F0, KEY_UP};
    use rseditor_tui::ncurses_screen::describe;
    for (code, key) in [
        // RET は CR だけ. LF は C-j
        (13, "RET"),
        (10, "C-j"),
        (0, "C-SPC"),
        (8, "C-h"),
        (9, "TAB"),
        (27, "ESC"),
        (127, "DEL"),
        (0x3042, "あ"),
    ] {
        let read = describe(WchResult::Char(code));
        assert_eq!(read.as_deref(), Some(key), "{code}");
    }
    for (code, key) in [
        (KEY_UP, "<up>"),
        (KEY_F0 + 1, "<f1>"),
        (KEY_F0 + 29, "C-<f5>"),
        (KEY_F0 + 63, "M-S-<f3>"),
        // 使わないキーは, 空
        (KEY_F0, ""),
    ] {
        let read = describe(WchResult::KeyCode(code));
        assert_eq!(read.as_deref(), Some(key), "{code}");
    }
}
