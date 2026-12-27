//! 綴りの確認 (`lisp/ispell.scm`) の試験. 外のプログラムの代わりに, 決まった答えを返すシェルのスクリプトを使う.

mod common;

use std::os::unix::fs::PermissionsExt;

use common::Fixture;

/// `aspell` のように答えるスクリプト. `baad` と `wrold` と `zzz` が誤り. 足した語は `added` に書く.
/// 辞書は `en` と `fr` だけで, 省くと失敗する.
const CHECKER: &str = r#"#!/bin/sh
dir=$(dirname "$0")
case "$*" in
  dicts) echo en; echo fr; exit 0;;
  *"-d en"*|*"-d fr"*) ;;
  *) echo 'No word lists can be found for the language "xx".'; exit 1;;
esac
case "$*" in
  *list) grep -xE 'baad|wrold|zzz'; exit 0;;
esac
echo '@(#) International Ispell'
while read -r line; do
  case "$line" in
    '^baad') echo '& baad 3 1: bad, bead, bald';;
    '^wrold') echo '& wrold 1 1: world';;
    '^zzz') echo '# zzz 1';;
    '*'*) echo "$line" >> "$dir/added"; continue;;
    '#') continue;;
    *) echo '*';;
  esac
  echo
done
"#;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

/// 偽のプログラムを使い, 本文 `text` のあるバッファを出したエディタ.
fn setup(text: &str) -> (Fixture, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("aspell");
    std::fs::write(&program, CHECKER).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let fx = Fixture::sized(24, 80, &[]).unwrap();
    eval(&fx, &format!("(set! ispell-program-name {program:?})"));
    eval(&fx, &format!("(switch-to-buffer \"t\") (insert {text:?})"));
    (fx, dir)
}

/// `keys` の始めのキーを押し, 残りを, そのコマンドが読むキーにする.
fn ask(fx: &mut Fixture, keys: &str) {
    let (first, rest) = keys.split_once(' ').unwrap();
    fx.feed(rest);
    fx.press(first);
}

/// 入力が 1 秒止まったことにする.
fn idle(fx: &mut Fixture) {
    fx.feed("<idle>");
    fx.app.run();
}

fn text(fx: &Fixture) -> String {
    eval(fx, "(buffer-string)")
}

#[test]
fn test_ispell_word_replaces_with_the_chosen_word() {
    let (mut fx, dir) = setup("good baad x");
    // カーソルの前の語. 1 文字の語は飛ばす
    ask(&mut fx, "M-$ 1");
    assert_eq!(text(&fx), "\"good bead x\"");
    assert_eq!(eval(&fx, "(point)"), "12");
    assert_eq!(eval(&fx, "(length (window-list))"), "1");
    fx.press("M-$");
    assert_eq!(fx.app.message(), "bead is correct");
    // 打った語, 変えない, 分からないキー, ヘルプ, 途中でやめる
    eval(&fx, "(erase-buffer) (insert \"baad\")");
    ask(&mut fx, "M-$ SPC");
    ask(&mut fx, "M-$ ~ ? C-g");
    ask(&mut fx, "M-$ x");
    assert_eq!(text(&fx), "\"baad\"");
    ask(&mut fx, "M-$ r C-a C-k f i n e RET");
    assert_eq!(text(&fx), "\"fine\"");
    // 候補の無い語. 辞書に足す
    eval(&fx, "(erase-buffer) (insert \"Zzz zzz\")");
    ask(&mut fx, "M-$ i");
    ask(&mut fx, "M-$ u");
    ask(&mut fx, "M-$ m RET");
    let added = std::fs::read_to_string(dir.path().join("added")).unwrap();
    assert_eq!(added, "*zzz\n*zzz\n*zzz\n");
    // この間だけ受け入れる
    ask(&mut fx, "M-$ a");
    fx.press("M-$");
    assert_eq!(fx.app.message(), "zzz is correct");
    eval(&fx, "(erase-buffer)");
    fx.press("M-$");
    assert_eq!(fx.app.message(), "No word found to check!");
}

#[test]
fn test_ispell_region_and_buffer() {
    let (mut fx, _dir) = setup("baad good wrold baad zzz");
    eval(&fx, "(goto-char 6)");
    fx.feed("0 0 SPC SPC");
    eval(&fx, "(ispell)");
    assert_eq!(text(&fx), "\"bad good world baad zzz\"");
    assert_eq!(eval(&fx, "(point)"), "5");
    assert_eq!(fx.app.message(), "Spell-checking t...done");
    // 途中でやめると, その語に残る
    fx.feed("SPC X");
    eval(&fx, "(ispell-buffer)");
    assert_eq!(fx.app.message(), "Spell-checking stopped");
    assert_eq!(eval(&fx, "(point)"), "21");
    fx.feed("x");
    eval(&fx, "(ispell-buffer)");
    assert_eq!(fx.app.message(), "Spell-checking stopped");
    // 選んでいる範囲だけ
    eval(
        &fx,
        "(goto-char 1) (push-mark (point) #t #t) (goto-char 16)",
    );
    eval(&fx, "(ispell)");
    assert_eq!(fx.app.message(), "Spell-checking region...done");
    eval(
        &fx,
        "(goto-char 1) (push-mark (point) #t #t) (goto-char 16)",
    );
    fx.press("M-$");
    assert_eq!(fx.app.message(), "Spell-checking region...done");
    // 残りの全てを, 聞きながら置き換える
    eval(&fx, "(erase-buffer) (insert \"baad a baad b baad\")");
    fx.feed("R C-a C-k o k RET !");
    eval(&fx, "(ispell-region 1 5)");
    assert_eq!(text(&fx), "\"ok a ok b ok\"");
}

#[test]
fn test_flyspell_underlines_and_corrects() {
    let (mut fx, _dir) = setup("good baad ");
    let underlined = |fx: &Fixture| {
        fx.frames.lock().unwrap().last().unwrap().cells[0]
            .iter()
            .filter(|cell| cell.underline)
            .map(|cell| cell.ch)
            .collect::<String>()
    };
    eval(&fx, "(flyspell-mode)");
    idle(&mut fx);
    assert_eq!(underlined(&fx), "baad");
    // 打っている途中の語は, 打ち終えてから調べる
    eval(&fx, "(insert \"wrold\")");
    assert_eq!(eval(&fx, "(flyspell-tick)"), "0");
    eval(&fx, "(insert \" x\")");
    assert_eq!(eval(&fx, "(flyspell-tick)"), "1");
    idle(&mut fx);
    assert_eq!(underlined(&fx), "baadwrold");
    // 前の誤りを直す. 続けると次の候補
    fx.press("C-;");
    assert_eq!(text(&fx), "\"good baad world x\"");
    fx.press("C-,");
    assert_eq!(eval(&fx, "(point)"), "6");
    fx.press("C-.");
    assert_eq!(text(&fx), "\"good bad world x\"");
    fx.press("C-. C-.");
    assert_eq!(text(&fx), "\"good bald world x\"");
    fx.press("C-.");
    assert_eq!(text(&fx), "\"good baad world x\"");
    fx.feed("SPC");
    fx.press("C-e C-c $");
    eval(&fx, "(erase-buffer) (insert \"good\")");
    fx.press("C-,");
    assert_eq!(fx.app.message(), "No more miss-spelled word!");
    fx.press("C-;");
    assert_eq!(fx.app.message(), "No more miss-spelled word!");
    fx.press("C-.");
    assert_eq!(fx.app.message(), "good is correct");
    eval(&fx, "(erase-buffer) (insert \"zzz\")");
    fx.press("C-.");
    assert_eq!(fx.app.message(), "No corrections for zzz");
    eval(&fx, "(flyspell-mode)");
    idle(&mut fx);
    assert_eq!(underlined(&fx), "");
    eval(&fx, "(flyspell-buffer)");
    assert_eq!(fx.app.message(), "Spell checking completed.");
}

#[test]
fn test_flyspell_prog_mode_and_dictionaries() {
    let (fx, _dir) = setup("(baad \"baad\") ; wrold\n");
    eval(&fx, "(scheme-mode) (flyspell-prog-mode)");
    assert_eq!(
        eval(&fx, "(spelling-next-error 1 (point-max) #t)"),
        "(8 12 \"baad\")"
    );
    assert_eq!(eval(&fx, "(flyspell-prog-mode)"), "#f");
    assert_eq!(eval(&fx, "(ispell--dictionaries)"), "(\"en\" \"fr\")");
    eval(&fx, "(ispell-change-dictionary \"fr\")");
    assert_eq!(fx.app.message(), "Ispell dictionary set to fr");
    fx.feed("RET");
    eval(&fx, "(ispell-change-dictionary)");
    assert_eq!(fx.app.message(), "Ispell dictionary set to default");
    // 辞書が無ければ, モードを切って知らせる
    eval(
        &fx,
        "(flyspell-mode 1) (ispell-change-dictionary \"no\") (flyspell-tick)",
    );
    assert!(
        fx.app.message().starts_with("Flyspell mode disabled: "),
        "{}",
        fx.app.message()
    );
    assert_eq!(eval(&fx, "(buffer-minor-mode-p 'flyspell)"), "#f");
    // `en` も無ければ, 始めの失敗を出す
    eval(
        &fx,
        "(set! ispell-dictionary #f) (set! ispell--fallback-dictionary #f) (set! ispell-program-name \"false\")",
    );
    assert!(fx.app.eval("(ispell-buffer)").is_err());
    // 入っているプログラムを探す
    eval(&fx, "(set! ispell-program-name \"/x/hunspell\")");
    assert_eq!(eval(&fx, "(ispell--kind)"), "\"hunspell\"");
    assert_eq!(eval(&fx, "(ispell--dictionaries)"), "()");
    assert!(fx.app.eval("(spelling-record '(1) #t)").is_err());
    eval(&fx, "(spelling-record #f #t)");
}
