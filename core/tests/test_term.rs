use rseditor_core::buffer::Buffer;
use rseditor_core::highlight::{TermStyle, TokenKind};
use rseditor_core::term::{encode_key, TermBuffer, Terminal};

fn screen(data: &str) -> (String, usize) {
    let mut term = Terminal::new(4, 10);
    term.feed(data);
    let (text, cursor) = term.screen();
    (text.text, cursor)
}

fn text(data: &str) -> String {
    screen(data).0
}

#[test]
fn test_prints_wraps_and_scrolls() {
    assert_eq!(screen("ab\r\ncd"), ("ab\ncd".to_string(), 5));
    assert_eq!(text("0123456789ab"), "0123456789\nab");
    // 行の末尾の文字の後は, 次の文字まで折り返さない
    assert_eq!(screen("0123456789"), ("012345678".to_string() + "9", 9));
    let mut term = Terminal::new(2, 10);
    term.feed("1\r\n2\r\n3");
    assert_eq!(term.take_scrolled().text, "1\n");
    assert_eq!(term.screen().0.text, "2\n3");
    assert!(term.take_scrolled().is_empty());
    assert_eq!(term.size(), (2, 10));
    assert!(format!("{term:?}").starts_with("Grid"));
}

#[test]
fn test_wide_and_combining_characters() {
    assert_eq!(screen("あい"), ("あい".to_string(), 2));
    assert_eq!(text("012345678あ"), "012345678\nあ");
    assert_eq!(text("a\u{0301}b"), "ab");
}

#[test]
fn test_control_characters_and_line_drawing() {
    assert_eq!(text("abc\x08\x08X"), "aXc");
    assert_eq!(text("a\tb"), "a       b");
    assert_eq!(text("\x0eqx\x0fq"), "─│q");
    assert_eq!(text("\x1b(0lk\x1b(Blk\x07"), "┌┐lk");
    assert_eq!(text("a\x0bb\x0cc"), "a\n b\n  c");
}

#[test]
fn test_moves_the_cursor() {
    assert_eq!(text("\x1b[2;3Hx"), "\n  x");
    assert_eq!(text("\x1b[2;3fx\x1b[Ay"), "   y\n  x");
    assert_eq!(text("a\x1b[Bb\x1b[2Cc\x1b[3Dd"), "a\n bd c");
    assert_eq!(text("ab\x1b[Ec\x1b[Fd"), "db\nc");
    assert_eq!(text("\x1b[4Ga\x1b[3db\x1b[2`c"), "   a\n\n c  b");
    assert_eq!(text("a\x1b[eb\x1b[ac"), "a\n b c");
    assert_eq!(text("\x1b7ab\x1b8c\x1b[sde\x1b[uf"), "cfe");
}

#[test]
fn test_erases_inserts_and_deletes() {
    let filled = "abcde\r\nfghij\r\nklmno\x1b[2;3H";
    assert_eq!(text(&format!("{filled}\x1b[J")), "abcde\nfg");
    assert_eq!(text(&format!("{filled}\x1b[1J")), "\n   ij\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[2J")), "\n  ");
    assert_eq!(text(&format!("{filled}\x1b[K")), "abcde\nfg\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[1K")), "abcde\n   ij\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[2K")), "abcde\n  \nklmno");
    assert_eq!(text(&format!("{filled}\x1b[2X")), "abcde\nfg  j\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[2P")), "abcde\nfgj\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[2@")), "abcde\nfg  hij\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[L")), "abcde\n  \nfghij\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[M")), "abcde\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[S")), "fghij\nklmno");
    assert_eq!(text(&format!("{filled}\x1b[T")), "\nabcde\nfghij\nklmno");
}

#[test]
fn test_scrolls_in_a_region() {
    let mut term = Terminal::new(4, 10);
    term.feed("1\r\n2\r\n3\r\n4\x1b[2;3r\x1b[3;1H\nx");
    assert_eq!(term.screen().0.text, "1\n3\nx\n4");
    // 範囲の中だけを流した行は, 覚えない
    assert!(term.take_scrolled().is_empty());
    term.feed("\x1b[2;1H\x1bM y");
    assert_eq!(term.screen().0.text, "1\n y\n3\n4");
    // 範囲の外では, カーソルが動くだけ
    term.feed("\x1b[r\x1b[3;1H\x1bMz\x1bD\x1bEw");
    assert_eq!(term.screen().0.text, "1\nzy\n3\nw");
    term.feed("\x1b[3;2r\x1b[1;1H\x1bMtop");
    assert_eq!(term.screen().0.text, "top\n1\nzy\n3");
}

#[test]
fn test_colors() {
    let mut term = Terminal::new(2, 40);
    term.feed("\x1b[31mr\x1b[1;92mg\x1b[39mb\x1b[22mn\x1b[7mv\x1b[27m\x1b[38;5;4mu");
    term.feed("\x1b[38;5;200mo\x1b[38;2;1;2;3mt\x1b[48;5;1mq\x1b[0;4me");
    let (text, _) = term.screen();
    let spans: Vec<_> = text
        .spans
        .iter()
        .map(|s| (s.start, s.end, s.kind))
        .collect();
    let style = |fg, bg, bold, underline, reverse| {
        TokenKind::Term(TermStyle {
            fg,
            bg,
            bold,
            underline,
            reverse,
        })
    };
    let fg = |n| style(Some(n), None, false, false, false);
    assert_eq!(
        spans,
        [
            (0, 1, fg(1)),
            (1, 2, style(Some(10), None, true, false, false)),
            (2, 3, style(None, None, true, false, false)),
            (4, 5, style(None, None, false, false, true)),
            (5, 6, fg(4)),
            (6, 7, fg(200)),
            (7, 8, fg(16)),
            (8, 9, style(Some(16), Some(1), false, false, false)),
            (9, 10, style(None, None, false, true, false)),
        ]
    );
    assert_eq!(text.len(), 10);
}

#[test]
fn test_replies_modes_and_reset() {
    let mut term = Terminal::new(3, 10);
    term.feed("ab\x1b[6n\x1b[c\x1b[?1h\x1b[?25l\x1b[>c\x1b[9z\x1b=");
    assert_eq!(term.take_reply(), "\x1b[1;3R\x1b[?1;2c");
    assert!(term.application_cursor());
    term.feed("\x1b[?1l\x1b[?1049h\x1b[Hfull");
    assert!(!term.application_cursor());
    assert!(term.alternate_screen());
    assert_eq!(term.screen().0.text, "full\n\n");
    term.feed("\x1b[?1049h\x1b[?1049l\x1b[?1049l");
    assert_eq!(term.screen().0.text, "ab");
    term.feed("\x1b[?5h\x1bc");
    assert_eq!(term.screen().0.text, "");
}

#[test]
fn test_resizes() {
    let mut term = Terminal::new(3, 10);
    term.feed("1\r\n2\r\n3\x1b[?1049h");
    term.resize(2, 4);
    term.feed("\x1b[?1049l");
    assert_eq!(term.size(), (2, 4));
    assert_eq!(term.screen().0.text, "1\n2");
    let mut term = Terminal::new(3, 10);
    term.feed("1\r\n2\r\n3");
    term.resize(2, 10);
    assert_eq!(term.take_scrolled().text, "1\n");
    assert_eq!(term.screen().0.text, "2\n3");
}

#[test]
fn test_encodes_keys() {
    let data = |key: &str| encode_key(key, false);
    for (key, expected) in [
        ("a", "a"),
        ("あ", "あ"),
        ("SPC", " "),
        ("RET", "\r"),
        ("TAB", "\t"),
        ("DEL", "\x7f"),
        ("ESC", "\x1b"),
        ("C-a", "\x01"),
        ("C-_", "\x1f"),
        ("C-SPC", "\0"),
        ("C-?", "\x7f"),
        ("M-f", "\x1bf"),
        ("C-M-a", "\x1b\x01"),
        ("S-TAB", "\x1b[Z"),
        ("<up>", "\x1b[A"),
        ("<down>", "\x1b[B"),
        ("<right>", "\x1b[C"),
        ("<left>", "\x1b[D"),
        ("<home>", "\x1b[H"),
        ("<end>", "\x1b[F"),
        ("<insert>", "\x1b[2~"),
        ("<delete>", "\x1b[3~"),
        ("<prior>", "\x1b[5~"),
        ("<next>", "\x1b[6~"),
        ("<f1>", "\x1bOP"),
        ("<f2>", "\x1bOQ"),
        ("<f3>", "\x1bOR"),
        ("<f4>", "\x1bOS"),
        ("<f5>", "\x1b[15~"),
        ("<f6>", "\x1b[17~"),
        ("<f7>", "\x1b[18~"),
        ("<f8>", "\x1b[19~"),
        ("<f9>", "\x1b[20~"),
        ("<f10>", "\x1b[21~"),
        ("<f11>", "\x1b[23~"),
        ("<f12>", "\x1b[24~"),
    ] {
        assert_eq!(data(key).as_deref(), Some(expected), "{key}");
    }
    assert_eq!(encode_key("<up>", true).as_deref(), Some("\x1bOA"));
    for key in ["<mouse-1>", "C-<up>", "C-1", "C-", "M-<f13>", ""] {
        assert_eq!(data(key), None, "{key}");
    }
}

#[test]
fn test_buffer_shows_the_terminal() {
    let mut buffer = Buffer::new("*terminal*");
    let mut term = TermBuffer::new(&buffer, 2, 10);
    term.redisplay(&mut buffer, "\x1b[31m$\x1b[m ");
    assert_eq!((buffer.text(), buffer.point()), ("$ ".to_string(), 2));
    assert!(buffer.read_only());
    term.redisplay(&mut buffer, "a\r\nb\r\n$ ");
    assert_eq!(buffer.text(), "$ a\nb\n$ ");
    assert_eq!((term.start(), buffer.point()), (4, 8));
    assert_eq!(buffer.token_spans().len(), 1);
    assert_eq!(term.take_input(&mut buffer), "");

    assert_eq!(term.set_line_mode(&mut buffer, true), "");
    assert!(term.line_mode() && !buffer.read_only());
    buffer.insert("ls");
    term.redisplay(&mut buffer, "x ");
    assert_eq!(
        (buffer.text(), buffer.point()),
        ("$ a\nb\n$ x ls".to_string(), 12)
    );
    // 出力は書き換えられないが, 入力の始まりには書ける
    assert!(buffer.delete_region(0, 1).is_err());
    buffer.set_point(0);
    term.redisplay(&mut buffer, "");
    assert_eq!(buffer.point(), 0);
    assert_eq!(term.set_line_mode(&mut buffer, false), "ls");
    assert_eq!(buffer.text(), "$ a\nb\n$ x ");
    assert!(buffer.read_only());
}

#[test]
fn test_classes_of_the_terminal_faces() {
    let class = |style: TermStyle| TokenKind::Term(style).css_class().into_owned();
    let style = TermStyle {
        fg: Some(1),
        bg: Some(200),
        bold: true,
        underline: true,
        reverse: false,
    };
    assert_eq!(TokenKind::Term(style).name(), "term");
    assert_eq!(
        class(style),
        "term term-bold term-underline term-fg-1 term-bg-200"
    );
    // 反転は, 前景と背景を入れ替える
    assert_eq!(
        class(TermStyle {
            reverse: true,
            bg: None,
            bold: false,
            underline: false,
            ..style
        }),
        "term term-reverse term-bg-1"
    );
    assert_eq!(TokenKind::Keyword.css_class(), "keyword");
}

#[test]
fn test_face_names_of_set_link_faces() {
    let class = |face| TokenKind::from_face(face).map(|kind| kind.css_class().into_owned());
    assert_eq!(class("keyword").unwrap(), "keyword");
    assert_eq!(class("term-red").unwrap(), "term term-fg-1");
    assert_eq!(class("term-bold").unwrap(), "term term-bold");
    assert_eq!(class("term-pink"), None);
    assert_eq!(class("pink"), None);
}

#[test]
fn test_bright_backgrounds_and_unknown_colors() {
    let mut term = Terminal::new(2, 10);
    // 知らない飾りは無視し, 知らない色の指定は色を解く
    term.feed("\x1b[101;5ma\x1b[31m\x1b[38;9mb");
    let (text, _) = term.screen();
    let classes: Vec<_> = text
        .spans
        .iter()
        .map(|span| span.kind.css_class().into_owned())
        .collect();
    assert_eq!(classes, ["term term-bg-9"]);
}

#[test]
fn test_underline_and_background_are_turned_off() {
    let mut term = Terminal::new(2, 10);
    term.feed("\x1b[4;41ma");
    term.feed("\x1b[24mb");
    term.feed("\x1b[49mc");
    let (text, _) = term.screen();
    let classes: Vec<_> = text
        .spans
        .iter()
        .map(|span| (span.start, span.end, span.kind.css_class().into_owned()))
        .collect();
    assert_eq!(
        classes,
        [
            (0, 1, "term term-underline term-bg-1".to_string()),
            (1, 2, "term term-bg-1".to_string()),
        ]
    );
}

#[test]
fn test_overwriting_half_of_a_wide_character_blanks_the_other_half() {
    for (data, shown) in [
        ("あいう\x1b[1;1Ha", "a いう"),
        ("あいう\x1b[1;2Hb", " bいう"),
        ("あいう\x1b[1;2Hえ", " え う"),
        // 消す, 詰める, 空ける
        ("あいう\x1b[1;2H\x1b[X", "  いう"),
        ("あいう\x1b[1;4H\x1b[1K", "    う"),
        ("あいう\x1b[1;2H\x1b[P", " いう"),
        ("あいう\x1b[1;1H\x1b[P", " いう"),
        ("あいう\x1b[1;2H\x1b[@", "   いう"),
    ] {
        assert_eq!(text(data), shown, "{data:?}");
    }
    // 右の端から押し出されるか, 狭くして切れる文字
    let mut term = Terminal::new(2, 4);
    term.feed("あい\x1b[1;1H\x1b[@");
    assert_eq!(term.screen().0.text, " あ");
    let mut term = Terminal::new(2, 4);
    term.feed("あい\r");
    term.resize(2, 3);
    assert_eq!(term.screen().0.text, "あ");
}
