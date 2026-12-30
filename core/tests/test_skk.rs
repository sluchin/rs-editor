//! `skk-mode` (`lisp/skk.scm`) のテスト.

use std::sync::{Arc, Mutex};

use rseditor_core::command_loop::{CommandLoop, LoopUi};
use rseditor_core::editor::Editor;
use rseditor_core::keymap::Keymap;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

/// 偽の画面 (何も頼まない).
#[derive(Default)]
struct Ui {
    /// `read-string` の答え (後ろから使う).
    answers: Mutex<Vec<String>>,
}

impl Host for Ui {
    fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        if op == "read-string" {
            return Ok(Value::String(
                self.answers.lock().unwrap().pop().unwrap_or_default(),
            ));
        }
        Ok(Value::Nil)
    }
}

impl LoopUi for Ui {
    fn say(&self, _text: &str) {}

    fn stop_macro(&self) {}

    fn set_display(&self, _truncate_lines: bool, _selective_display: Option<usize>) {}
}

fn setup() -> CommandLoop<Ui> {
    let host = EditorHost::new(Editor::new(), Ui::default());
    CommandLoop::new(
        host,
        rseditor_core::scheme::loadup::evaluator(),
        Arc::new(Mutex::new(Keymap::default())),
    )
    .unwrap()
}

fn eval(commands: &CommandLoop<Ui>, code: &str) -> String {
    commands
        .evaluator()
        .eval_with(code, commands.host())
        .unwrap()
        .to_string()
}

/// 辞書を一時のディレクトリに作って, 変数に入れる. 戻り値は, 利用者の辞書のパス.
fn dictionaries(commands: &CommandLoop<Ui>, dir: &std::path::Path) -> std::path::PathBuf {
    let large = dir.join("large");
    let user = dir.join("user");
    std::fs::write(
        &large,
        ";; okuri-ari entries.\nかんじ /漢字/幹事;note/(concat \"x\")/\nあい /愛/藍/\n",
    )
    .unwrap();
    std::fs::write(&user, "ひと /人/\n").unwrap();
    eval(
        commands,
        &format!(
            "(set! skk-large-jisyo {:?}) (set! skk-jisyo {:?}) (set! skk--dictionary #f)",
            large.to_str().unwrap(),
            user.to_str().unwrap()
        ),
    );
    user
}

/// 文字を 1 つずつ打つ.
fn type_text(commands: &CommandLoop<Ui>, text: &str) {
    for c in text.chars() {
        commands.self_insert(&c.to_string());
    }
}

fn buffer(commands: &CommandLoop<Ui>) -> String {
    eval(commands, "(buffer-string)")
        .trim_matches('"')
        .to_string()
}

fn fresh(commands: &CommandLoop<Ui>) {
    eval(commands, "(erase-buffer) (skk--reset)");
}

#[test]
fn test_skk_romaji_to_kana() {
    let commands = setup();
    assert_eq!(eval(&commands, "(skk-mode 1)"), "#t");
    for (typed, kana) in [
        ("ka", "か"),
        ("kka", "っか"),
        ("nka", "んか"),
        ("nna", "んあ"),
        ("kya", "きゃ"),
        ("shi", "し"),
        ("tsu", "つ"),
        ("chi", "ち"),
        ("xtu", "っ"),
        ("ja", "じゃ"),
        ("fu", "ふ"),
        ("wo", "を"),
        ("-", "ー"),
        (",.", "、。"),
        ("[a]", "「あ」"),
        ("zh", "←"),
        ("n'a", "んあ"),
        ("kqa", "qあ"),
        ("k1", "k1"),
        ("ng", "んg"),
        ("1", "1"),
        ("a b", "あ b"),
    ] {
        fresh(&commands);
        type_text(&commands, typed);
        assert_eq!(buffer(&commands), kana, "{typed}");
    }
}

#[test]
fn test_skk_katakana_and_latin() {
    let commands = setup();
    eval(&commands, "(skk-mode 1)");
    fresh(&commands);
    type_text(&commands, "qkaq");
    type_text(&commands, "ka");
    assert_eq!(buffer(&commands), "カか");
    // latin
    type_text(&commands, "lka");
    assert_eq!(buffer(&commands), "カかka");
    eval(&commands, "(skk-kakutei)");
    type_text(&commands, "a");
    assert_eq!(buffer(&commands), "カかkaあ");
    // 切ると, 何もしない
    eval(&commands, "(skk-mode 0)");
    type_text(&commands, "ka");
    assert_eq!(buffer(&commands), "カかkaあka");
}

#[test]
fn test_skk_conversion() {
    let commands = setup();
    let dir = tempfile::tempdir().unwrap();
    let user = dictionaries(&commands, dir.path());
    eval(&commands, "(skk-mode 1)");
    fresh(&commands);
    type_text(&commands, "Kanji");
    assert_eq!(buffer(&commands), "▽かんじ");
    type_text(&commands, " ");
    assert_eq!(buffer(&commands), "▼漢字");
    type_text(&commands, " ");
    assert_eq!(buffer(&commands), "▼幹事");
    // 最後の候補の次は, 辞書に登録する語を聞く. 空なら, そのまま (注釈と, 式の候補は, 除く)
    type_text(&commands, " ");
    assert_eq!(buffer(&commands), "▼幹事");
    type_text(&commands, "x");
    assert_eq!(buffer(&commands), "▼漢字");
    type_text(&commands, " ");
    assert_eq!(buffer(&commands), "▼幹事");
    // 別の文字で, 確定して, その文字を打つ
    type_text(&commands, "a");
    assert_eq!(buffer(&commands), "幹事あ");
    // 利用者の辞書も引く
    fresh(&commands);
    type_text(&commands, "Hito n");
    assert_eq!(buffer(&commands), "人n");
    fresh(&commands);
    type_text(&commands, "Ai ");
    eval(&commands, "(skk-kakutei)");
    assert_eq!(buffer(&commands), "愛");
    // ▽ のまま確定, q でカタカナ
    fresh(&commands);
    type_text(&commands, "Ka");
    eval(&commands, "(skk-kakutei)");
    assert_eq!(buffer(&commands), "か");
    fresh(&commands);
    type_text(&commands, "Kaq");
    assert_eq!(buffer(&commands), "カ");
    // 読みの終わりの n は ん になる (辞書に無く, 答えも空なら, そのまま確定する)
    fresh(&commands);
    type_text(&commands, "Kan");
    type_text(&commands, " ");
    assert_eq!(buffer(&commands), "かん");
    // 辞書に無い読みは, 聞いて, 登録する
    fresh(&commands);
    commands
        .host()
        .ui()
        .answers
        .lock()
        .unwrap()
        .push("無".to_string());
    type_text(&commands, "Nai ");
    assert_eq!(buffer(&commands), "無");
    assert!(std::fs::read_to_string(&user)
        .unwrap()
        .ends_with("ない /無/\n"));
    // 答えが空なら, 登録しない
    fresh(&commands);
    type_text(&commands, "Kore ");
    assert_eq!(buffer(&commands), "これ");
    // 本文が変わって, 印が消えたら, 状態を捨てる
    fresh(&commands);
    type_text(&commands, "Ka");
    eval(&commands, "(erase-buffer)");
    type_text(&commands, "ka");
    assert_eq!(buffer(&commands), "か");
}

#[test]
fn test_skk_return_and_kakutei_without_conversion() {
    let commands = setup();
    let dir = tempfile::tempdir().unwrap();
    dictionaries(&commands, dir.path());
    eval(&commands, "(skk-mode 1)");
    fresh(&commands);
    type_text(&commands, "Ai ");
    eval(&commands, "(skk-return)");
    assert_eq!(buffer(&commands), "愛\\n");
    eval(&commands, "(skk-return)");
    assert_eq!(buffer(&commands), "愛\\n\\n");
    eval(&commands, "(skk-kakutei)");
    assert_eq!(buffer(&commands), "愛\\n\\n\\n");
    // 切ると, ふつうの改行
    eval(&commands, "(skk-mode 0) (skk-kakutei)");
    assert_eq!(buffer(&commands), "愛\\n\\n\\n\\n");
    // 辞書が無くても, かなは打てる
    eval(&commands, "(skk-mode 1) (set! skk-large-jisyo \"/no/such\") (set! skk-jisyo \"/no/such/user\") (set! skk--dictionary #f)");
    fresh(&commands);
    type_text(&commands, "Ka");
    assert_eq!(eval(&commands, "(skk--candidates-of \"か\")"), "()");
}

#[test]
fn test_skk_okurigana_and_learning() {
    let commands = setup();
    let dir = tempfile::tempdir().unwrap();
    let user = dictionaries(&commands, dir.path());
    std::fs::write(
        dir.path().join("large"),
        "かk /書/欠/[く/書/]/\nいt /行/言/\nあい /愛/藍/\nだい#かい /第#1回/第#3回/第#0回/\nfile /ファイル/\n",
    )
    .unwrap();
    eval(&commands, "(skk-mode 1)");
    for (typed, text) in [
        ("KaKu", "▼書く"),
        ("KakU", "▼書く"),
        ("ItTa", "▼行った"),
        ("Dai123kai ", "▼第１２３回"),
        ("Dai123kai  ", "▼第百二十三回"),
        ("Dai10023kai   ", "▼第10023回"),
        ("/file ", "▼ファイル"),
    ] {
        fresh(&commands);
        type_text(&commands, typed);
        assert_eq!(buffer(&commands), text, "{typed}");
    }
    // 選んだ候補は, 次は先頭に出る
    fresh(&commands);
    type_text(&commands, "Ai  ");
    eval(&commands, "(skk-kakutei)");
    assert_eq!(buffer(&commands), "藍");
    fresh(&commands);
    type_text(&commands, "Ai ");
    assert_eq!(buffer(&commands), "▼藍");
    type_text(&commands, " ");
    eval(&commands, "(skk-kakutei)");
    let saved = std::fs::read_to_string(&user).unwrap();
    assert!(saved.contains("あい /愛/藍/\n"), "{saved}");
    // 辞書に無い送りありの読みは, 聞いて登録し, 送り仮名を付ける
    fresh(&commands);
    commands
        .host()
        .ui()
        .answers
        .lock()
        .unwrap()
        .push("読".to_string());
    type_text(&commands, "YoMu");
    assert_eq!(buffer(&commands), "読む");
    fresh(&commands);
    type_text(&commands, "NoMu");
    assert_eq!(buffer(&commands), "のむ");
    // n の後の大文字
    fresh(&commands);
    type_text(&commands, "SinDa");
    assert_eq!(buffer(&commands), "しんだ");
    assert_eq!(eval(&commands, "(skk--kanji-number \"0\")"), "\"〇\"");
    assert_eq!(
        eval(&commands, "(skk--kanji-number \"110000\")"),
        "\"十一万\""
    );
}

#[test]
fn test_skk_zenkaku_and_completion() {
    let commands = setup();
    let dir = tempfile::tempdir().unwrap();
    dictionaries(&commands, dir.path());
    eval(&commands, "(skk-mode 1)");
    fresh(&commands);
    type_text(&commands, "Labc 1!");
    assert_eq!(buffer(&commands), "ａｂｃ\\u{3000}１！");
    eval(&commands, "(skk-kakutei)");
    type_text(&commands, "a");
    assert_eq!(buffer(&commands), "ａｂｃ\\u{3000}１！あ");
    fresh(&commands);
    type_text(&commands, "Hi");
    eval(&commands, "(skk-tab)");
    assert_eq!(buffer(&commands), "▽ひと");
    fresh(&commands);
    type_text(&commands, "Nu");
    eval(&commands, "(skk-tab)");
    assert_eq!(buffer(&commands), "▽ぬ");
    fresh(&commands);
    eval(&commands, "(skk-tab)");
}

#[test]
fn test_skk_edge_cases_of_okurigana_and_the_user_dictionary() {
    let commands = setup();
    let dir = tempfile::tempdir().unwrap();
    let user = dictionaries(&commands, dir.path());
    std::fs::write(
        dir.path().join("large"),
        "まt /待/\nかk /書/\nだい#かい /第#2回/第#9回/\n#がつ /#1月/\n",
    )
    .unwrap();
    std::fs::write(
        &user,
        ";; okuri-nasi entries.\nかく /各;おのおの/核/[く/角/]/\n",
    )
    .unwrap();
    eval(&commands, "(skk-mode 1)");
    for (typed, text) in [
        // Shift を押したままの 2 文字目は, 送り仮名ではない
        ("KAku", "▽かく"),
        ("MaChi", "▼待ち"),
        ("Dai12kai ", "▼第一二回"),
        ("Dai12kai  ", "▼第一二回"),
        ("Q3gatsu ", "▼３月"),
    ] {
        fresh(&commands);
        type_text(&commands, typed);
        assert_eq!(buffer(&commands), text, "{typed}");
    }
    // 送り仮名の途中で確定すると, 印の * も消える
    fresh(&commands);
    type_text(&commands, "KaK");
    assert_eq!(buffer(&commands), "▽か*k");
    eval(&commands, "(skk-kakutei)");
    assert_eq!(buffer(&commands), "かk");
    // * を消したら, 送り仮名の無い読みに戻る
    fresh(&commands);
    type_text(&commands, "KaK");
    eval(&commands, "(delete-char -2) (set! skk--pending 0)");
    type_text(&commands, "ku");
    assert_eq!(buffer(&commands), "▽かく");
    // 注釈と, 送りのブロックは, 残す
    type_text(&commands, "  ");
    eval(&commands, "(skk-kakutei)");
    assert_eq!(buffer(&commands), "核");
    assert_eq!(
        std::fs::read_to_string(&user).unwrap(),
        ";; okuri-nasi entries.\nかく /核/各;おのおの/[く/角/]/\n"
    );
    // UTF-8 でない利用者の辞書 (EUC-JP) は, 読めるが書かない
    let euc = b"\xa4\xab\xa4\xaf /\xb3\xc6/\xb3\xcb/\n";
    std::fs::write(&user, euc).unwrap();
    fresh(&commands);
    type_text(&commands, "Kaku  ");
    eval(&commands, "(skk-kakutei)");
    assert_eq!(buffer(&commands), "核");
    assert_eq!(std::fs::read(&user).unwrap(), euc);
}

/// 候補が 12 ある辞書.
const MANY: &str = "あ /亜/阿/吾/唖/娃/哀/愛/挨/姶/逢/葵/茜/\nだい> /第/\n>てき /的/\n";

#[test]
fn test_skk_candidate_list_cancel_purge_affixes_and_hankaku() {
    let commands = setup();
    let dir = tempfile::tempdir().unwrap();
    let user = dictionaries(&commands, dir.path());
    std::fs::write(dir.path().join("large"), MANY).unwrap();
    eval(&commands, "(skk-mode 1)");
    let check = |typed: &str, text: &str| {
        // 学習で候補の順が変わらないように, 利用者の辞書を空にする
        std::fs::write(&user, "").unwrap();
        fresh(&commands);
        type_text(&commands, typed);
        assert_eq!(buffer(&commands), text, "{typed:?}");
    };
    // 5 つ目からは, 一覧から選ぶ (本文は 4 つ目のまま)
    check("A     ", "▼唖");
    check("A     s", "哀");
    // 次の一覧と, 前の一覧
    check("A      a", "茜");
    check("A      xa", "娃");
    check("A     x", "▼唖");
    // 一覧に無いキーは, 4 つ目の候補を確定して打つ
    check("A     i", "唖い");
    // 一覧の最後の次は, 登録 (空なら, そのまま)
    check("A       a", "茜");
    // ▼ の先頭で x を打つと, 読みに戻る
    check("A x", "▽あ");
    // 接頭辞と接尾辞
    check("Dai>", "▼第");
    check("A >teki ", "亜▼的");
    // C-g は, ▼ を読みに, ▽ を消し, 打ちかけのローマ字を消す
    for (typed, keys, text) in [
        ("A ", 1, "▽あ"),
        ("A ", 2, ""),
        ("k", 1, ""),
    ] {
        fresh(&commands);
        type_text(&commands, typed);
        for _ in 0..keys {
            eval(&commands, "(skk-keyboard-quit)");
        }
        assert_eq!(buffer(&commands), text, "{typed} {keys}");
    }
    // 半角カナ
    check("Gakko-", "▽がっこー");
    eval(&commands, "(skk-toggle-hankaku)");
    assert_eq!(eval(&commands, "(equal? (buffer-string) \"ｶﾞｯｺｰ\")"), "#t");
    // 変換していないときは, 元のコマンド
    fresh(&commands);
    assert!(commands
        .evaluator()
        .eval_with("(skk-keyboard-quit)", commands.host())
        .is_err());
    // 利用者の辞書から消す (偽の画面は, y-or-n-p に nil を返すので, 直接消す)
    std::fs::write(&user, "ひと /人;a/一/\nか /蚊/\n").unwrap();
    eval(&commands, "(skk--forget \"ひと\" \"人\")");
    assert_eq!(
        std::fs::read_to_string(&user).unwrap(),
        "ひと /一/\nか /蚊/\n"
    );
    eval(&commands, "(skk--forget \"か\" \"蚊\")");
    assert_eq!(std::fs::read_to_string(&user).unwrap(), "ひと /一/\n");
}
