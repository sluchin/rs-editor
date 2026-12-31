//! 画面の組み立て (`render`) と, ホストの細かい操作のテスト.

mod common;
use common::Fixture;

use std::collections::BTreeMap;

use rseditor_core::editor::Editor;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;
use rseditor_core::window::Direction;
use rseditor_tui::render::{render, render_with, Display, Minibuffer};

/// 本文のあるエディタを描く.
fn draw(text: &str, rows: usize, cols: usize) -> (Vec<String>, (usize, usize)) {
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert(text);
    let mut tops = BTreeMap::new();
    let frame = render(&editor, &mut tops, rows, cols, "", None);
    (frame.lines(), frame.cursor)
}

#[test]
fn test_wrapping_tabs_controls_and_wide_characters() {
    // 折り返す: カーソルは, 折り返した行の中
    let (lines, cursor) = draw("abcdefghij", 6, 4);
    assert_eq!(&lines[..3], ["abcd", "efgh", "ij"]);
    assert_eq!(cursor, (2, 2));
    // タブは桁に合わせて空白に, 制御文字は ^X に, DEL は ^?
    let (lines, _) = draw("a\tb\n\x01\x7f", 6, 20);
    assert_eq!(lines[0], "a       b");
    assert_eq!(lines[1], "^A^?");
    // 幅の広い文字は 2 マス. 端で割らずに, 次の行へ
    let (lines, cursor) = draw("あいう", 6, 5);
    assert_eq!(lines[0], "あい");
    assert_eq!(lines[1], "う");
    assert_eq!(cursor, (1, 2));
    // 幅 1 の窓でも壊れない
    let (lines, _) = draw("あb", 6, 1);
    assert_eq!(lines.len(), 6);
}

#[test]
fn test_scrolling_keeps_the_cursor_visible() {
    let text: String = (0..20).map(|i| format!("line{i}\n")).collect();
    // 末尾にカーソルがあれば, 末尾が見える
    let (lines, cursor) = draw(&text, 6, 10);
    assert_eq!(lines[3], "");
    assert!(lines[..4].contains(&"line19".to_string()));
    assert_eq!(cursor.1, 0);
    // 前に戻ると, 一番上の行も戻る
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert(&text);
    let mut tops = BTreeMap::new();
    render(&editor, &mut tops, 6, 10, "", None);
    assert!(tops[&1].line > 0);
    editor.current_buffer_mut().set_point(0);
    let frame = render(&editor, &mut tops, 6, 10, "", None);
    assert_eq!(tops[&1].line, 0);
    assert_eq!(frame.line(0), "line0");
    // 折り返した行が多くても, カーソルの行が見える
    let long = format!("{}\nx", "a".repeat(40));
    let (lines, _) = draw(&long, 4, 5);
    assert_eq!(lines[0], "x");
}

#[test]
fn test_line_number_mode_off_hides_the_line_in_the_mode_line() {
    let mut fx = Fixture::new();
    fx.press("a");
    fx.app
        .eval("(line-number-mode 0)")
        .expect("turn the line number off");
    fx.app.draw();
    let screen = fx.screen();
    assert!(screen[10].starts_with("-:**-  *scratch*   (Lisp"));
}

#[test]
fn test_mode_line_and_echo_area() {
    let mut fx = Fixture::new();
    fx.press("a");
    fx.app.draw();
    let screen = fx.screen();
    assert!(screen[10].starts_with("-:**-  *scratch*   L1"));
    // `*scratch*` は Lisp Interaction (幅を越えたら切る)
    assert!(screen[10].starts_with("-:**-  *scratch*   L1   (Lisp"));
    assert!(screen[10].chars().count() <= 30);
    let frames = fx.frames.lock().unwrap();
    let mode_row = &frames.last().unwrap().cells[10];
    assert!(mode_row.iter().all(|c| c.reverse));
    drop(frames);
    // メッセージは, 最後の行. 幅を越えたら切る
    fx.press("C-x C-y");
    fx.app.draw();
    assert_eq!(fx.screen()[11], "C-x C-y is undefined");
    fx.app
        .eval("(message \"あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほ\")")
        .unwrap();
    fx.app.draw();
    assert!(fx.screen()[11].chars().count() <= 15);
}

#[test]
fn test_mode_names_and_the_file_dialects() {
    let dir = tempfile::tempdir().unwrap();
    let el = dir.path().join("a.el");
    let scm = dir.path().join("b.scm");
    let c = dir.path().join("c.c");
    let cpp = dir.path().join("d.cpp");
    let rs = dir.path().join("e.rs");
    std::fs::write(&rs, "fn e() {}").unwrap();
    let ts = dir.path().join("f.ts");
    std::fs::write(&ts, "let f = 1;").unwrap();
    std::fs::write(&el, "(a)").unwrap();
    std::fs::write(&scm, "(b)").unwrap();
    std::fs::write(&c, "int c;").unwrap();
    std::fs::write(&cpp, "int d;").unwrap();
    let files = [
        el.to_str().unwrap().to_string(),
        scm.to_str().unwrap().to_string(),
        c.to_str().unwrap().to_string(),
        cpp.to_str().unwrap().to_string(),
        rs.to_str().unwrap().to_string(),
        ts.to_str().unwrap().to_string(),
    ];
    let fx = Fixture::sized(12, 50, &files).unwrap();
    fx.app.draw();
    assert!(fx.screen()[10].contains("(TypeScript)"));
    fx.app.host().editor().set_buffer("e.rs").unwrap();
    let w = fx.app.host().editor().selected_window();
    fx.app.host().editor().set_window_buffer(w, "e.rs").unwrap();
    fx.app.draw();
    assert!(fx.screen()[10].contains("(Rust)"));
    fx.app.host().editor().set_buffer("d.cpp").unwrap();
    let w = fx.app.host().editor().selected_window();
    fx.app
        .host()
        .editor()
        .set_window_buffer(w, "d.cpp")
        .unwrap();
    fx.app.draw();
    assert!(fx.screen()[10].contains("(C++)"));
    fx.app.host().editor().set_buffer("c.c").unwrap();
    let w = fx.app.host().editor().selected_window();
    fx.app.host().editor().set_window_buffer(w, "c.c").unwrap();
    fx.app.draw();
    assert!(fx.screen()[10].contains("(C)"));
    fx.app.host().editor().set_buffer("b.scm").unwrap();
    let w = fx.app.host().editor().selected_window();
    fx.app
        .host()
        .editor()
        .set_window_buffer(w, "b.scm")
        .unwrap();
    fx.app.draw();
    assert!(fx.screen()[10].contains("(Scheme)"));
    fx.app.host().editor().set_buffer("a.el").unwrap();
    let w = fx.app.host().editor().selected_window();
    fx.app.host().editor().set_window_buffer(w, "a.el").unwrap();
    fx.app.draw();
    assert!(fx.screen()[10].contains("(ELisp/d)"));
}

#[test]
fn test_split_windows_are_drawn_side_by_side_and_stacked() {
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert("one");
    editor.split_window(Direction::Right);
    let mut tops = BTreeMap::new();
    let frame = render(&editor, &mut tops, 6, 20, "", None);
    let lines = frame.lines();
    assert_eq!(lines[0], "one       one");
    assert_eq!(lines[4], "-:**-  *sc-:**-  *sc");
    // 上下に分ける. 小さすぎる窓は描かない
    let mut editor = Editor::new();
    editor.split_window(Direction::Below);
    let frame = render(&editor, &mut BTreeMap::new(), 4, 10, "", None);
    assert_eq!(
        frame.lines().iter().filter(|l| l.starts_with("-:")).count(),
        1
    );
    // 行が 0 や 1 でも壊れない
    for rows in [0, 1, 2] {
        let frame = render(&Editor::new(), &mut BTreeMap::new(), rows, 10, "", None);
        assert_eq!(frame.cells.len(), rows);
    }
}

#[test]
fn test_minibuffer_cursor() {
    let editor = Editor::new();
    let minibuffer = Minibuffer {
        prompt: "名前: ",
        input: "abc",
        cursor: 2,
    };
    let frame = render(&editor, &mut BTreeMap::new(), 6, 20, "", Some(&minibuffer));
    assert_eq!(frame.line(5), "名前: abc");
    assert_eq!(frame.cursor, (5, 8));
}

#[test]
fn test_host_operations_of_the_terminal() {
    let mut fx = Fixture::new();
    let host = fx.app.host();
    let list =
        |names: &[&str]| Value::List(names.iter().map(|n| Value::String(n.to_string())).collect());
    // キーの割り当て
    let keys = host
        .call("where-is-internal", vec![Value::String("find-file".into())])
        .unwrap();
    assert_eq!(keys.to_string(), "(\"C-x C-f\")");
    assert_eq!(
        host.call("editor-command-names", vec![])
            .unwrap()
            .to_string(),
        "()"
    );
    // 端末では何もしないもの
    for op in ["set-background-color", "set-foreground-color", "set-font"] {
        assert!(host.call(op, vec![]).is_ok(), "{op}");
    }
    // 受けないもの, 動かせないコマンド
    assert_eq!(
        host.call("no-such-op", vec![]).unwrap_err(),
        "The terminal does not support no-such-op"
    );
    assert_eq!(
        fx.app
            .eval("(call-interactively 'no-such-command)")
            .unwrap_err(),
        "Undefined command: no-such-command"
    );
    // 画面の高さ: 窓が 1 つなら行 - 2. 分けると半分
    assert_eq!(fx.app.eval("(window-body-height)").unwrap(), "10");
    fx.press("C-x 2");
    assert_eq!(fx.app.eval("(window-body-height)").unwrap(), "5");
    let _ = list;
    // 描き直し, `C-g` を押したか (押していなければ偽. 押していれば真で押したことは忘れる)
    assert_eq!(fx.app.eval("(redisplay)").unwrap(), "nil");
    assert_eq!(fx.app.eval("(quit-requested-p)").unwrap(), "#f");
    fx.keys.lock().unwrap().push_back("C-g".to_string());
    assert_eq!(fx.app.eval("(quit-requested-p)").unwrap(), "#t");
    assert_eq!(fx.app.eval("(quit-requested-p)").unwrap(), "#f");
    // 中央に置く
    fx.press("C-x 1 C-l");
    assert_eq!(fx.app.message(), "");
}

#[test]
fn test_a_long_line_is_cut_at_the_bottom_of_the_window() {
    let (lines, _) = draw(&"a".repeat(40), 4, 5);
    assert_eq!(lines[0], "aaaaa");
    assert_eq!(lines[1], "aaaaa");
    assert!(lines[2].starts_with("-:"));
}

#[test]
fn test_missing_arguments_and_odd_candidates() {
    let fx = Fixture::new();
    let host = fx.app.host();
    // 文字列でない引数は, 空の文字列として扱う
    assert!(host.call("message", vec![]).is_ok());
    assert_eq!(fx.app.message(), "");
    fx.feed("RET");
    let list = Value::List(
        vec![Value::Number(1.0), Value::String("a".into())]
            .into_iter()
            .collect(),
    );
    let answer = fx
        .app
        .host()
        .call(
            "completing-read",
            vec![Value::String("P: ".into()), list, Value::String("x".into())],
        )
        .unwrap();
    assert_eq!(answer.to_string(), "\"x\"");
    fx.feed("RET");
    let answer = fx
        .app
        .host()
        .call(
            "completing-read",
            vec![Value::String("P: ".into()), Value::Number(1.0)],
        )
        .unwrap();
    assert_eq!(answer.to_string(), "\"\"");
}

/// 出し方の設定を使って, 本文のあるエディタを描く.
fn draw_with(
    text: &str,
    rows: usize,
    cols: usize,
    display: Display,
) -> (Vec<String>, (usize, usize)) {
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert(text);
    let frame = render_with(&editor, &mut BTreeMap::new(), rows, cols, "", None, display);
    (frame.lines(), frame.cursor)
}

#[test]
fn test_truncate_lines_and_selective_display() {
    // 切る: 1 行を 1 行で出し, カーソルは窓の端
    let truncate = Display {
        truncate_lines: true,
        ..Display::default()
    };
    let (lines, cursor) = draw_with("abcdefghij\nxy", 6, 4, truncate);
    assert_eq!(&lines[..2], ["abcd", "xy"]);
    assert_eq!(cursor, (1, 2));
    let (_, cursor) = draw_with("abcdefghij", 6, 4, truncate);
    assert_eq!(cursor, (0, 3));
    // 字下げした行を出さない (空の行は出す)
    let selective = Display {
        selective_display: Some(2),
        ..Display::default()
    };
    let (lines, _) = draw_with("a\n  b\n\tc\n\nd", 8, 10, selective);
    assert_eq!(&lines[..3], ["a", "", "d"]);
}

#[test]
fn test_narrowed_buffer_shows_only_the_accessible_part() {
    let mut editor = Editor::new();
    editor
        .current_buffer_mut()
        .insert("zero\none\ntwo\nthree\n");
    editor.current_buffer_mut().narrow_to_region(7, 12).unwrap();
    let mut tops = BTreeMap::new();
    let frame = render(&editor, &mut tops, 6, 20, "", None);
    // 始めと終わりが行の途中: 見える範囲だけを出す. 窓の上の行は, 見える範囲の最初の行
    assert_eq!(&frame.lines()[..3], ["e", "two", ""]);
    assert_eq!(tops.values().map(|top| top.line).collect::<Vec<_>>(), [1]);
    assert_eq!(frame.cursor, (1, 3));
}

/// C のバッファを描いて, 行 0 のマスの字句の種類を, 文字ごとに文字列にする (無ければ `.`).
fn token_letters(text: &str, rows: usize, cols: usize, row: usize) -> String {
    use rseditor_core::highlight::TokenKind;
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert(text);
    editor.current_buffer_mut().set_mode_name("c-mode");
    let mut tops = BTreeMap::new();
    let frame = render(&editor, &mut tops, rows, cols, "", None);
    frame.cells[row]
        .iter()
        .take(text.lines().nth(row).map_or(0, |l| l.chars().count()))
        .map(|cell| match cell.token {
            None => '.',
            Some(TokenKind::Comment) => 'c',
            Some(TokenKind::CommentDelimiter) => 'd',
            Some(TokenKind::String) => 's',
            Some(TokenKind::Keyword) => 'k',
            Some(TokenKind::Type) => 't',
            Some(TokenKind::Preprocessor) => 'p',
            Some(TokenKind::VariableName) => 'v',
            Some(_) => '?',
        })
        .collect()
}

#[test]
fn test_cells_carry_the_syntax_token_kinds() {
    assert_eq!(
        token_letters("int x; // hi\nreturn \"s\";", 6, 30, 0),
        "ttt.v..dddcc"
    );
    assert_eq!(
        token_letters("int x; // hi\nreturn \"s\";", 6, 30, 1),
        "kkkkkk.sss."
    );
    // 複数行のコメントは, 次の行も
    assert_eq!(token_letters("/* a\nb */ int", 6, 30, 1), "cddd.ttt");
    // 折り返した行と, 幅の広い文字の 2 マス目も, 同じ種類
    assert_eq!(token_letters("int あ; /* い */", 6, 8, 0), "ttt.vv..");
    // 言語が無ければ, 種類は無い
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert("int x;");
    editor.current_buffer_mut().set_mode_name("text-mode");
    let mut tops = BTreeMap::new();
    let frame = render(&editor, &mut tops, 6, 30, "", None);
    assert!(frame.cells[0].iter().all(|cell| cell.token.is_none()));
}

#[test]
fn test_token_styles_and_color_pairs() {
    use rseditor_core::highlight::{TermStyle, TokenKind};
    use rseditor_tui::screen::{token_pair, token_style, TokenStyle};
    // 暗い背景の Emacs (8 色) に合わせる. 数値には色が無い
    assert_eq!(token_style(TokenKind::Number, 8), None);
    assert_eq!(
        token_style(TokenKind::Keyword, 8),
        Some(TokenStyle {
            color: 6,
            bold: true,
            background: -1
        })
    );
    assert_eq!(
        token_style(TokenKind::Comment, 8),
        token_style(TokenKind::CommentDelimiter, 8)
    );
    assert_eq!(
        token_style(TokenKind::String, 8),
        token_style(TokenKind::DocComment, 8)
    );
    assert_eq!(
        token_style(TokenKind::Constant, 8).map(|s| s.color),
        Some(5)
    );
    assert_eq!(
        token_style(TokenKind::Preprocessor, 8).map(|s| s.color),
        Some(4)
    );
    // 関数の名前は青の太字 (プリプロセッサと同じ), 変数の名前は黄の太字
    assert_eq!(
        token_style(TokenKind::FunctionName, 8),
        token_style(TokenKind::Preprocessor, 8)
    );
    assert_eq!(
        token_style(TokenKind::VariableName, 8),
        Some(TokenStyle {
            color: 3,
            bold: true,
            background: -1
        })
    );
    // 組み込みの名前はプリプロセッサと同じ青の太字, 警告は赤の太字, 正規表現のグループは文字列と同じ緑の太字
    assert_eq!(
        token_style(TokenKind::Builtin, 8),
        token_style(TokenKind::Preprocessor, 8)
    );
    assert_eq!(
        token_style(TokenKind::Warning, 8),
        Some(TokenStyle {
            color: 1,
            bold: true,
            background: -1
        })
    );
    assert_eq!(
        token_style(TokenKind::RegexpGroup, 8),
        Some(TokenStyle {
            color: 2,
            bold: true,
            background: -1
        })
    );
    // JSDoc のタグはコメントと同じ色, 型は青, 値は黄の太字
    assert_eq!(
        token_style(TokenKind::DocTag, 8),
        token_style(TokenKind::Comment, 8)
    );
    assert_eq!(
        token_style(TokenKind::DocType, 8),
        Some(TokenStyle {
            color: 4,
            bold: false,
            background: -1
        })
    );
    assert_eq!(
        token_style(TokenKind::DocValue, 8),
        token_style(TokenKind::VariableName, 8)
    );
    // 対の番号は, 1 から, 種類ごとに違う
    let pairs: Vec<i16> = TokenKind::ALL.iter().map(|k| token_pair(*k)).collect();
    assert_eq!(pairs, (1..=18).collect::<Vec<i16>>());
    let color = |colors| token_style(TokenKind::EscapeGlyph, colors).unwrap().color;
    assert_eq!((color(8), color(256)), (6, 51));
    // 端末の飾りは, 前景と背景の色を持つ. 8 色の端末では, 8 色にする
    let style = TokenKind::Term(TermStyle {
        fg: Some(9),
        bg: Some(200),
        bold: true,
        ..TermStyle::default()
    });
    assert_eq!(
        token_style(style, 8),
        Some(TokenStyle {
            color: 1,
            bold: true,
            background: 0
        })
    );
    assert_eq!(
        token_style(style, 256),
        Some(TokenStyle {
            color: 9,
            bold: true,
            background: 200
        })
    );
    assert_eq!(
        token_style(TokenKind::Term(TermStyle::default()), 8),
        Some(TokenStyle {
            color: -1,
            bold: false,
            background: -1
        })
    );
}

#[test]
fn test_token_styles_in_256_colors() {
    use rseditor_core::highlight::TokenKind;
    use rseditor_tui::screen::{token_style, RICH_COLORS};
    // 数値には色が無い
    assert_eq!(token_style(TokenKind::Number, RICH_COLORS), None);
    // 8 色より多くても 256 色に満たなければ, 8 色の色を使う
    assert_eq!(
        token_style(TokenKind::Keyword, 16),
        token_style(TokenKind::Keyword, 8)
    );
    // ほかの全ての種類 (数値以外) は, 16 以上の番号の色を持つ
    for kind in TokenKind::ALL {
        if kind != TokenKind::Number {
            let style = token_style(kind, RICH_COLORS).unwrap();
            assert!(style.color >= 16, "{kind:?}");
        }
    }
    let color = |kind| token_style(kind, RICH_COLORS).unwrap().color;
    // Emacs の顔の色: コメントは chocolate1, 文字列は LightSalmon, キーワードは Cyan1
    assert_eq!(color(TokenKind::Comment), 208);
    assert_eq!(color(TokenKind::CommentDelimiter), 208);
    assert_eq!(color(TokenKind::String), 216);
    assert_eq!(color(TokenKind::DocComment), 216);
    assert_eq!(color(TokenKind::Keyword), 51);
    // 警告と正規表現のグループだけが太字
    for kind in TokenKind::ALL {
        let bold = token_style(kind, RICH_COLORS).is_some_and(|s| s.bold);
        assert_eq!(
            bold,
            matches!(kind, TokenKind::Warning | TokenKind::RegexpGroup),
            "{kind:?}"
        );
    }
}

#[test]
fn test_truncated_lines_are_shown_from_the_hscroll_column() {
    let truncate = Display {
        truncate_lines: true,
        ..Display::default()
    };
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert("abcdefghij\nあいうえお");
    editor.set_window_hscroll(1, 3);
    let frame = render_with(&editor, &mut BTreeMap::new(), 6, 4, "", None, truncate);
    assert_eq!(&frame.lines()[..2], ["defg", " うえ"]);
    // 切らない設定では, ずらさない
    let frame = render_with(
        &editor,
        &mut BTreeMap::new(),
        6,
        4,
        "",
        None,
        Display::default(),
    );
    assert_eq!(&frame.lines()[..2], ["あい", "うえ"]);
}

/// 範囲を隠した (`outline-flag-region` の `...` を出す隠し方か, `invisible` のテキストプロパティの隠し方か) 本文を描く.
fn draw_hidden(
    text: &str,
    hidden: &[(usize, usize, bool)],
    point: usize,
    rows: usize,
    cols: usize,
) -> (Vec<String>, (usize, usize)) {
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert(text);
    for &(from, to, ellipsis) in hidden {
        editor
            .current_buffer_mut()
            .set_invisible(from, to, true, ellipsis);
    }
    editor.current_buffer_mut().set_point(point);
    let frame = render(&editor, &mut BTreeMap::new(), rows, cols, "", None);
    (frame.lines(), frame.cursor)
}

#[test]
fn test_hidden_text_is_not_drawn_and_an_ellipsis_marks_it() {
    // 行の途中を隠す: 文字は出さず, `...` を出す設定なら 1 つだけ出す
    let (lines, cursor) = draw_hidden("abcdefg\nxyz", &[(2, 4, true)], 6, 6, 12);
    assert_eq!(&lines[..2], ["ab...efg", "xyz"]);
    assert_eq!(cursor, (0, 7));
    // 隠した所のカーソルは, `...` の後ろ
    let (_, cursor) = draw_hidden("abcdefg\nxyz", &[(2, 4, true)], 3, 6, 12);
    assert_eq!(cursor, (0, 5));
    // 行の終わりにカーソルがあるとき
    let (_, cursor) = draw_hidden("abcdefg\nxyz", &[(2, 4, true)], 7, 6, 12);
    assert_eq!(cursor, (0, 8));
    // `...` を出さない隠し方
    let (lines, _) = draw_hidden("abcdefg\nxyz", &[(2, 4, false)], 0, 6, 12);
    assert_eq!(&lines[..2], ["abefg", "xyz"]);
    // 改行を隠すと, 次の行がつながり, 続く行は 1 行になる
    let (lines, cursor) = draw_hidden("ab\ncd\nef\ngh", &[(2, 3, true)], 7, 6, 12);
    assert_eq!(&lines[..3], ["ab...cd", "ef", "gh"]);
    assert_eq!(cursor, (1, 1));
    // つながった行の中にカーソルがあるとき
    let (_, cursor) = draw_hidden("ab\ncd\nef", &[(2, 3, true)], 4, 6, 12);
    assert_eq!(cursor, (0, 6));
    // 複数の行をまとめて隠す (見出しの下の畳み): 隠した行は出ず, `...` は 1 つ
    let (lines, _) = draw_hidden("h\nb1\nb2\nnext", &[(1, 7, true)], 0, 6, 12);
    assert_eq!(&lines[..2], ["h...", "next"]);
}

#[test]
fn test_scrolling_counts_a_joined_line_once() {
    // 画面の高さが足りないとき, つながった行は 1 行として数え, カーソルの行が見える
    let mut text = String::new();
    for i in 0..10 {
        text.push_str(&format!("l{i}\n"));
    }
    let (lines, _) = draw_hidden(&text, &[(2, 3, true), (5, 6, true)], 28, 5, 20);
    assert!(lines.iter().any(|l| l.starts_with("l9")), "{lines:?}");
}

#[test]
fn test_next_line_treats_lines_joined_by_a_hidden_newline_as_one() {
    let mut fx = Fixture::new();
    let run = |fx: &mut Fixture, code: &str| fx.app.eval(code).unwrap();
    run(
        &mut fx,
        "(insert \"a\\nb\\nc\\nd\\ne\\n\") (put-text-property 3 6 'invisible #t) (goto-char 1)",
    );
    assert_eq!(run(&mut fx, "(begin (next-line 1) (point))"), "3");
    assert_eq!(run(&mut fx, "(begin (next-line 1) (point))"), "7");
    assert_eq!(run(&mut fx, "(begin (previous-line 1) (point))"), "3");
}

#[test]
fn test_the_overlay_arrow_covers_the_start_of_its_line() {
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert("abcd\nあい\n\nz");
    let draw = |editor: &Editor, cols: usize| {
        render(editor, &mut BTreeMap::new(), 7, cols, "", None).lines()
    };
    editor.current_buffer_mut().set_overlay_arrow(Some(0));
    assert_eq!(draw(&editor, 10)[0], "=>cd");
    // 幅の広い文字の行, 空の行
    editor.current_buffer_mut().set_overlay_arrow(Some(5));
    assert_eq!(draw(&editor, 10)[1], "=>い");
    editor.current_buffer_mut().set_overlay_arrow(Some(8));
    assert_eq!(draw(&editor, 10)[2], "=>");
    // 印が全角の前半だけを消すときは, 後半を空白にする
    let mut wide = Editor::new();
    wide.current_buffer_mut().insert("aあb");
    wide.current_buffer_mut().set_overlay_arrow(Some(0));
    assert_eq!(draw(&wide, 10)[0], "=> b");
    // 幅が足りなければ出さない
    editor.current_buffer_mut().set_point(0);
    editor.current_buffer_mut().set_overlay_arrow(Some(0));
    assert_eq!(draw(&editor, 1)[0], "a");
}

#[test]
fn test_display_settings_are_local_to_the_buffer() {
    let mut fx = Fixture::sized(8, 20, &[]).unwrap();
    let long = "x".repeat(30);
    fx.app
        .eval(&format!("(insert \"{long}\\n  indented\")"))
        .unwrap();
    fx.press("C-x x t");
    fx.press("C-u 2 C-x $");
    fx.app.draw();
    // このバッファは, 長い行を切り, 字下げした行を出さない
    assert!(!fx.screen()[1].contains("indented"));
    assert!(fx.screen()[1].trim().is_empty(), "{:?}", fx.screen());
    // ほかのバッファは, 既定のまま
    fx.app
        .eval(&format!(
            "(switch-to-buffer \"other\") (insert \"{long}\\n  indented\")"
        ))
        .unwrap();
    fx.app.draw();
    assert!(fx.screen()[1].starts_with('x'), "{:?}", fx.screen());
    assert!(fx.screen()[2].contains("indented"), "{:?}", fx.screen());
    assert_eq!(
        fx.app
            .eval("(list (buffer-display-setting 'truncate-lines 1) (buffer-display-setting 'selective-display 1))")
            .unwrap(),
        "(1 1)"
    );
}

#[test]
fn test_terminal_reverse_and_underline_are_drawn() {
    use rseditor_core::highlight::{Span, TermStyle, TokenKind};
    let mut editor = Editor::new();
    editor.current_buffer_mut().insert("abc");
    let span = |start, reverse, underline| Span {
        start,
        end: start + 1,
        kind: TokenKind::Term(TermStyle {
            reverse,
            underline,
            ..TermStyle::default()
        }),
    };
    editor
        .current_buffer_mut()
        .set_faces(0, vec![span(0, true, false), span(1, false, true)]);
    let frame = render_with(
        &editor,
        &mut BTreeMap::new(),
        6,
        10,
        "",
        None,
        Display::default(),
    );
    let styles: Vec<_> = frame.cells[0][..3]
        .iter()
        .map(|cell| (cell.reverse, cell.underline))
        .collect();
    assert_eq!(styles, [(true, false), (false, true), (false, false)]);
}
