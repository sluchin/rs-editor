//! `M-X`, `C-x 4 a`, `align`, タブの前置き, `C-x 8 RET` の補完の試験.

mod common;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

#[test]
fn test_align_matches_emacs() {
    let fx = Fixture::new();
    // Emacs 30 の c-mode の `align' の結果 (空行で区切った部分ごと)
    let align = |text: &str| {
        eval(
            &fx,
            &format!("(erase-buffer) (insert {text:?}) (align (point-min) (point-max))"),
        );
        fx.text()
    };
    assert_eq!(
        align("int a = 1;\nint bbbb = 22;\nchar *c = \"x\";\nx += 2;\n"),
        "int   a     = 1;\nint   bbbb  = 22;\nchar *c     = \"x\";\nx          += 2;\n"
    );
    assert_eq!(
        align("  y=3;\n  longer_name =4;\n\nz = 1;\n"),
        "  y           = 3;\n  longer_name = 4;\n\nz = 1;\n"
    );
}

#[test]
fn test_add_change_log_entry() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(
        dir.path().join("sub/a.el"),
        "(defun foo ()\n  1)\n\n(defun bar ()\n  2)\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("sub/b.txt"), "x\n").unwrap();
    let mut fx = Fixture::new();
    eval(
        &fx,
        "(set! user-full-name \"Taro Test\") (set! user-mail-address \"t@example.com\")",
    );
    let add = |fx: &mut Fixture, file: &str, line: usize| {
        let path = dir.path().join("sub").join(file);
        eval(fx, &format!("(delete-other-windows) (find-file {:?}) (goto-char (point-min)) (forward-line {line})", path));
        fx.press("C-x 4 a x");
    };
    add(&mut fx, "a.el", 1);
    let header = eval(&fx, "(format-time-string \"%Y-%m-%d\")").replace('"', "")
        + "  Taro Test  <t@example.com>\n\n";
    assert_eq!(fx.text(), format!("{header}\t* a.el (foo): x\n\n"));
    add(&mut fx, "a.el", 4);
    assert_eq!(
        fx.text(),
        format!("{header}\t* a.el (foo): x\n\t(bar): x\n\n")
    );
    add(&mut fx, "b.txt", 0);
    assert_eq!(
        fx.text(),
        format!("{header}\t* b.txt: x\n\n\t* a.el (foo): x\n\t(bar): x\n\n")
    );
    // 上のディレクトリの ChangeLog を使う
    assert!(
        eval(&fx, "(buffer-file-name)").ends_with("sub/ChangeLog\""),
        "{}",
        eval(&fx, "(list (buffer-file-name) (buffer-name))")
    );
    std::fs::write(dir.path().join("ChangeLog"), "").unwrap();
    add(&mut fx, "b.txt", 0);
    assert!(!eval(&fx, "(buffer-file-name)").ends_with("sub/ChangeLog\""));
}

#[test]
fn test_commands_for_the_buffer() {
    let dir = tempfile::tempdir().unwrap();
    let mut fx = Fixture::new();
    eval(&fx, &format!("(dired {:?})", dir.path()));
    let names = eval(&fx, "(simple--commands-for-buffer)");
    assert!(names.contains("\"dired-up-directory\""), "{names}");
    assert!(!names.contains("\"find-file\""), "{names}");
    eval(&fx, "(switch-to-buffer \"*scratch*\")");
    fx.feed("e v a l - p r i n t - l a s t - s e x p RET");
    fx.press("M-X");
}

#[test]
fn test_tab_prefixes_group_and_recent_tab() {
    let mut fx = Fixture::new();
    let tabs = |fx: &Fixture| eval(fx, "(list (tab-bar--names) tab-bar--current)");
    fx.feed("o n e RET");
    fx.press("C-x t t C-x b");
    assert_eq!(tabs(&fx), "((\"*scratch*\" \"one\") 1)");
    fx.press("C-x t 2");
    // 初めのタブを選んでから閉じると, 直前のタブ (3 番目) へ戻る
    eval(&fx, "(tab-bar-select-tab 1)");
    fx.press("C-x t 0");
    assert_eq!(eval(&fx, "tab-bar--current"), "1");
    fx.feed("w o r k RET");
    fx.press("C-x t G");
    assert_eq!(
        eval(
            &fx,
            "(tab-bar--group (list-ref tab-bar--tabs tab-bar--current))"
        ),
        "\"work\""
    );
    fx.feed("RET");
    fx.press("C-x t G");
    assert_eq!(
        eval(
            &fx,
            "(tab-bar--group (list-ref tab-bar--tabs tab-bar--current))"
        ),
        "#f"
    );
    let before = eval(&fx, "(length tab-bar--tabs)");
    fx.press("C-x t p b");
    fx.feed("RET");
    assert!(eval(&fx, "(length tab-bar--tabs)") >= before);
}

#[test]
fn test_insert_char_completes_names() {
    let mut fx = Fixture::new();
    assert_eq!(
        eval(
            &fx,
            "(if (member \"greek small letter alpha\" (unicode-character-names)) 1 0)"
        ),
        "1"
    );
    fx.feed("g r e e k SPC s m a l l SPC l e t t e r SPC a l p h TAB RET");
    fx.press("C-x 8 RET");
    assert_eq!(fx.text(), "α");
}

#[test]
fn test_whitespace_mode() {
    let fx = Fixture::sized(6, 30, &[]).unwrap();
    eval(&fx, "(insert \"a\\tb  \\nc d\")");
    eval(&fx, "(whitespace-mode)");
    fx.app.draw();
    let screen = fx.screen().join("\n");
    assert!(screen.contains("a»      b··$"), "{screen}");
    assert!(screen.contains("c·d"), "{screen}");
    eval(&fx, "(whitespace-mode 0) (global-whitespace-mode 1)");
    fx.app.draw();
    assert!(fx.screen().join("\n").contains("c·d"));
    eval(&fx, "(global-whitespace-mode 0)");
    fx.app.draw();
    assert!(fx.screen().join("\n").contains("c d"));
}

#[test]
fn test_whitespace_mode_on_a_wrapped_line() {
    let fx = Fixture::sized(6, 10, &[]).unwrap();
    eval(&fx, "(insert \"abcdefghi j k\\n\") (whitespace-mode 1)");
    fx.app.draw();
    let screen = fx.screen().join("\n");
    assert!(screen.contains("·k$"), "{screen}");
}
