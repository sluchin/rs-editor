//! ffap, `which-function-mode`, `man`, Info の検索 (`lisp/lookup.scm`) と cscope (`lisp/cscope.scm`) の試験.

mod common;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

fn fixture() -> Fixture {
    Fixture::sized(30, 100, &[]).unwrap()
}

/// `*scratch*` の本文を `text` にして, カーソルを `point` に置く.
fn text(fx: &Fixture, text: &str, point: usize) {
    eval(
        fx,
        &format!(
            "(switch-to-buffer \"*scratch*\") (erase-buffer) (insert {text:?}) (goto-char {point})"
        ),
    );
}

#[test]
fn test_find_file_at_point() {
    let fx = fixture();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "1\n2\n3\n").unwrap();
    let path = file.to_str().unwrap();
    text(&fx, &format!("see {path}:3."), 8);
    eval(&fx, "(find-file-at-point-goto-line)");
    assert_eq!(eval(&fx, "(line-number-at-pos)"), "3");
    text(&fx, "x /no/such/file", 8);
    assert!(fx.app.eval("(find-file-at-point-goto-line)").is_err());
    eval(&fx, &format!("(dired-at-point {path:?})"));
    assert!(fx.text().contains(" a.txt"), "{}", fx.text());
    eval(&fx, &format!("(find-file-at-point {path:?})"));
    assert_eq!(eval(&fx, "(buffer-name)"), "\"a.txt\"");
    assert_eq!(
        eval(&fx, "(ffap--parse \"main.c:12:3\")"),
        "(\"main.c\" 12)"
    );
    text(&fx, "go to http://localhost:8080/a?b=1&c=2.", 10);
    assert_eq!(
        eval(&fx, "(ffap--string-at-point)"),
        "\"http://localhost:8080/a?b=1&c=2\""
    );
    assert_eq!(eval(&fx, "(ffap--url-p \"https://example.com/\")"), "#t");
}

#[test]
fn test_which_function() {
    let mut fx = fixture();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.scm");
    std::fs::write(&file, "(define (foo)\n  1)\n").unwrap();
    eval(&fx, &format!("(find-file {:?})", file.to_str().unwrap()));
    eval(&fx, "(goto-char (point-max))");
    assert_eq!(eval(&fx, "(which-function)"), "\"foo\"");
    assert_eq!(eval(&fx, "(which-function-mode 1)"), "#t");
    fx.press("C-l");
    fx.app.draw();
    assert!(
        fx.screen().iter().any(|line| line.contains("[foo]")),
        "{:?}",
        fx.screen()
    );
    // 切ると, 別のバッファにいても, 全てのバッファから消える
    eval(&fx, "(switch-to-buffer \"*scratch*\")");
    assert_eq!(eval(&fx, "(which-function-mode 0)"), "#f");
    eval(&fx, "(switch-to-buffer \"a.scm\")");
    fx.press("C-l");
    fx.app.draw();
    assert!(!fx.screen().iter().any(|line| line.contains("[foo]")));
}

#[test]
fn test_man_and_apropos() {
    let fx = fixture();
    eval(&fx, "(set! manual-program \"echo\") (man \"printf(3)\")");
    let page = eval(
        &fx,
        "(with-current-buffer \"*Man printf(3)*\" (buffer-string))",
    );
    assert!(page.starts_with("\"3 printf"), "{page}");
    eval(&fx, "(set! manual-program \"false\")");
    assert!(fx.app.eval("(woman \"ls\")").is_err());
    eval(&fx, "(set! info-program \"echo\") (info-apropos \"x y\")");
    let found = eval(
        &fx,
        "(with-current-buffer \"*info apropos*\" (buffer-string))",
    );
    assert!(found.contains("--apropos=x y"), "{found}");
}

#[test]
fn test_cscope() {
    let fx = fixture();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    std::fs::write(dir.path().join("cscope.out"), "").unwrap();
    std::fs::write(dir.path().join("a.c"), "int f(void);\nint g(void);\n").unwrap();
    std::fs::write(dir.path().join("b.c"), "int h(void);\n").unwrap();
    let fake = dir.path().join("fake");
    std::fs::write(
        &fake,
        "printf 'a.c f 1 int f(void);\\na.c g 2 int g(void);\\nb.c h 1 int h(void);\\n'\n",
    )
    .unwrap();
    eval(
        &fx,
        &format!(
            "(set! cscope-program {:?}) (cscope-set-initial-directory {root:?})",
            format!("sh {}", fake.to_str().unwrap())
        ),
    );
    eval(&fx, "(cscope-find-this-symbol \"f\")");
    assert_eq!(eval(&fx, "(if (get-buffer \"*xref*\") 1 0)"), "1");
    eval(&fx, "(cscope-history-forward-line)");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"a.c\"");
    eval(&fx, "(cscope-history-forward-file)");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"b.c\"");
    eval(&fx, "(cscope-history-backward-file)");
    assert_eq!(eval(&fx, "(buffer-name)"), "\"a.c\"");
    eval(
        &fx,
        "(cscope-display-buffer) (cscope-display-buffer-toggle)",
    );
    eval(&fx, "(cscope-find-global-definition \"f\")");
    eval(
        &fx,
        "(cscope-find-called-functions \"f\") (cscope-find-functions-calling-this-function \"f\")",
    );
    eval(
        &fx,
        "(cscope-find-this-text-string \"f\") (cscope-find-egrep-pattern \"f\")",
    );
    eval(
        &fx,
        "(cscope-find-this-file \"a.c\") (cscope-find-files-including-file \"a.h\")",
    );
    eval(&fx, "(cscope-pop-mark) (cscope-unset-initial-directory)");
}

#[test]
fn test_startup_screen() {
    let fx = fixture();
    let options = rseditor_core::startup::Options {
        no_splash: true,
        ..Default::default()
    };
    fx.app.show_startup_screen(&options);
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*scratch*\"");
    fx.app
        .show_startup_screen(&rseditor_core::startup::Options::default());
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*rseditor*\"");
    eval(
        &fx,
        "(switch-to-buffer \"*scratch*\") (set! inhibit-startup-screen #t)",
    );
    fx.app
        .show_startup_screen(&rseditor_core::startup::Options::default());
    assert_eq!(eval(&fx, "(buffer-name)"), "\"*scratch*\"");
}
