//! calendar (`lisp/calendar.scm`) のテスト. 表示と動きは, Emacs 30.2 の calendar と同じ.

#[path = "common/loop.rs"]
mod screen;
use screen::{answer, message, name, press, setup, text, Ui};

use rseditor_core::command_loop::CommandLoop;

/// calendar を開いて, 日付に移る.
fn open(year: &str, month: &str, day: &str) -> CommandLoop<Ui> {
    let mut commands = setup();
    commands.execute("calendar");
    // 今日の月から見えている日付へ移ると, 月の並びが変わらない. 今日によらないように, 遠くへ移ってから
    for date in [["1900", "January", "1"], [year, month, day]] {
        answer(&commands, &date);
        press(&mut commands, "g d");
    }
    commands
}

/// カーソルのある日 (カーソルは, 日の 2 桁目).
fn day(commands: &CommandLoop<Ui>) -> String {
    let editor = commands.host().editor();
    let buffer = editor.current_buffer();
    let point = buffer.point();
    let text: Vec<char> = buffer.text().chars().collect();
    text[point - 1..=point]
        .iter()
        .collect::<String>()
        .trim()
        .to_string()
}

#[test]
fn test_calendar_layout_matches_emacs() {
    let commands = open("2026", "December", "30");
    assert_eq!(name(&commands), "*Calendar*");
    let expected = [
        "        November 2026            December 2026             January 2027",
        "     Su Mo Tu We Th Fr Sa     Su Mo Tu We Th Fr Sa     Su Mo Tu We Th Fr Sa",
        "      1  2  3  4  5  6  7            1  2  3  4  5                     1  2",
        "      8  9 10 11 12 13 14      6  7  8  9 10 11 12      3  4  5  6  7  8  9",
        "     15 16 17 18 19 20 21     13 14 15 16 17 18 19     10 11 12 13 14 15 16",
        "     22 23 24 25 26 27 28     20 21 22 23 24 25 26     17 18 19 20 21 22 23",
        "     29 30                    27 28 29 30 31           24 25 26 27 28 29 30",
        "                                                       31",
    ];
    assert_eq!(text(&commands), expected.join("\n"));
    assert_eq!(day(&commands), "30");
}

#[test]
fn test_calendar_motion() {
    let mut commands = open("2026", "December", "30");
    for (keys, expected, title) in [
        ("C-f", "31", "December 2026"),
        ("C-b", "30", "December 2026"),
        ("C-p", "23", "December 2026"),
        ("C-n", "30", "December 2026"),
        ("C-a", "27", "December 2026"),
        ("C-e", "2", "December 2026"),
        ("M-a", "1", "December 2026"),
        ("M-e", "31", "January 2027"),
        ("M-}", "28", "January 2027"),
        ("M-{", "28", "January 2027"),
        ("C-x ]", "28", "January 2028"),
        ("C-x [", "28", "January 2027"),
        ("M-<", "1", "January 2027"),
        ("M->", "31", "December 2027"),
        ("C-u 3 C-f", "3", "December 2027"),
    ] {
        press(&mut commands, keys);
        assert_eq!(day(&commands), expected, "{keys}");
        assert!(
            text(&commands).contains(title),
            "{keys}\n{}",
            text(&commands)
        );
    }
}

#[test]
fn test_calendar_scroll_and_today() {
    let mut commands = open("2026", "June", "15");
    let middle = |commands: &CommandLoop<Ui>| {
        let line = text(commands).lines().next().unwrap().to_string();
        line[25..50].trim().to_string()
    };
    press(&mut commands, ">");
    assert_eq!(
        (middle(&commands), day(&commands)),
        ("July 2026".into(), "15".into())
    );
    press(&mut commands, "<");
    press(&mut commands, "C-v");
    assert_eq!(
        (middle(&commands), day(&commands)),
        ("September 2026".into(), "1".into())
    );
    press(&mut commands, "M-v");
    assert_eq!(middle(&commands), "June 2026");
    answer(&commands, &["2000", "February"]);
    press(&mut commands, "o");
    assert_eq!(
        (middle(&commands), day(&commands)),
        ("February 2000".into(), "1".into())
    );
    press(&mut commands, ".");
    let year = chrono::Local::now().format("%Y").to_string();
    assert!(middle(&commands).ends_with(&year));
    press(&mut commands, "q");
    assert_eq!(name(&commands), "*scratch*");
}

#[test]
fn test_calendar_days() {
    let mut commands = open("2026", "December", "30");
    press(&mut commands, "p d");
    assert_eq!(
        message(&commands),
        "December 30, 2026 is the 364th day of the year; 1 day remaining in the year"
    );
    press(&mut commands, "M-=");
    assert!(message(&commands).contains("No mark set"));
    press(&mut commands, "C-SPC C-p M-=");
    assert_eq!(message(&commands), "Region has 8 days (inclusive)");
    for (date, expected) in [
        ("1", "1st day of the year; 364 days"),
        ("2", "2nd day"),
        ("3", "3rd day"),
        ("11", "11th day"),
    ] {
        answer(&commands, &["2027", "January", date]);
        press(&mut commands, "g d p d");
        assert!(
            message(&commands).contains(expected),
            "{}",
            message(&commands)
        );
    }
    answer(&commands, &["2024", "March", "1"]);
    press(&mut commands, "g d C-b");
    assert_eq!(day(&commands), "29");
}

#[test]
fn test_calendar_errors() {
    let mut commands = open("2026", "December", "30");
    press(&mut commands, "M-< C-p C-a");
    answer(&commands, &["1"]);
    press(&mut commands, "g d");
    assert!(message(&commands).contains("Out of range"));
    // 一致しない名前は, 聞き直す
    answer(&commands, &["2026", "Smarch", "May", "5"]);
    press(&mut commands, "g d");
    assert_eq!(day(&commands), "5");
    answer(&commands, &["2", "January", "1"]);
    press(&mut commands, "g d C-p");
    assert!(
        message(&commands).contains("out of range"),
        "{}",
        message(&commands)
    );
    answer(&commands, &["2", "January"]);
    press(&mut commands, "o");
    press(&mut commands, "M-v M-v M-v M-v M-v M-v M-v M-v M-v");
    assert!(message(&commands).contains("out of range"));
    // 日付でない所 (見出し) では, 動けない
    commands.execute("beginning-of-buffer");
    press(&mut commands, "C-f");
    assert_eq!(message(&commands), "Not on a date!");
}
