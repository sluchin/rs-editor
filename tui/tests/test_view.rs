//! View モード (`lisp/view.scm`) と, 起動の引数のファイル, ibuffer の名前の幅, `M-x` のキーの案内, isearch の貼り付けの試験.

mod common;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

#[test]
fn test_view_keeps_read_only_and_local_keys() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("v.txt");
    std::fs::write(&file, "text\n").unwrap();
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, &format!("(view-file {file:?}) (view-file {file:?})"));
    eval(&fx, "(view-exit)");
    assert_eq!(eval(&fx, "(buffer-read-only)"), "#f");

    eval(&fx, "(local-set-key \"q\" 'what-line) (view-mode)");
    assert_eq!(eval(&fx, "(local-key-binding \"q\")"), "\"view-quit\"");
    eval(&fx, "(view-mode)");
    assert_eq!(eval(&fx, "(local-key-binding \"q\")"), "\"what-line\"");
    assert_eq!(eval(&fx, "(local-key-binding \"RET\")"), "#f");
}

#[test]
fn test_view_line_keys_scroll_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("v.txt");
    let text: String = (1..=60).map(|n| format!("line {n}\n")).collect();
    std::fs::write(&file, text).unwrap();
    let mut fx = Fixture::sized(12, 40, &[]).unwrap();
    eval(&fx, &format!("(view-file {file:?}) (goto-line 5)"));
    // RET と y は, 点を動かさず, 窓を 1 行送る
    fx.press("RET");
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), "line 2");
    assert_eq!(eval(&fx, "(line-number-at-pos)"), "5");
    fx.press("y");
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), "line 1");
    fx.press("C-u 3 RET");
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), "line 4");
    // d と u は, 半画面
    let half: usize = eval(&fx, "(quotient (window-body-height) 2)")
        .parse()
        .unwrap();
    fx.press("d");
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), format!("line {}", 4 + half));
    fx.press("u");
    fx.app.draw();
    assert_eq!(fx.screen()[0].trim_end(), "line 4");
}

#[test]
fn test_startup_files_are_relative_to_the_same_directory() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join("tests")).unwrap();
    eval(&fx, &format!("(set-buffer-directory {:?})", dir.path()));
    fx.app
        .open_files(&["src/a.rs".to_string(), "tests/b.rs".to_string()])
        .unwrap();
    let name = eval(&fx, "(buffer-file-name)");
    assert!(name.ends_with("/tests/b.rs\""), "{name}");
    assert!(!name.contains("src/tests"), "{name}");
}

#[test]
fn test_ibuffer_shortens_wide_names() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, "(switch-to-buffer \"会議議事録二〇二六年\") (ibuffer)");
    assert!(fx.text().contains("会議議事録二〇..."), "{}", fx.text());
}

#[test]
fn test_key_hint_keeps_the_message_of_the_command() {
    let mut fx = Fixture::sized(30, 120, &[]).unwrap();
    for key in "w h a t - l i n e RET".split(' ') {
        fx.feed(key);
    }
    fx.press("M-x");
    let message = fx.app.message();
    assert!(message.starts_with("Line 1"), "{message}");
}

#[test]
fn test_yank_into_regexp_isearch_is_literal() {
    let mut fx = Fixture::sized(30, 100, &[]).unwrap();
    eval(&fx, "(insert \"a.c abc a.c\") (goto-char (point-min))");
    eval(&fx, "(kill-new \"a.c\") (forward-char 1)");
    for key in ["C-y", "RET"] {
        fx.feed(key);
    }
    fx.press("C-M-s");
    // "abc" ではなく, 後ろの "a.c" に合う
    assert_eq!(eval(&fx, "(point)"), "12");
}

#[test]
fn test_rust_regexp_quote_escapes_parentheses() {
    let fx = Fixture::sized(30, 100, &[]).unwrap();
    assert_eq!(
        eval(
            &fx,
            "(regexp-match (rust-regexp-quote \"f(a|b)\") \"x f(a|b)\")"
        ),
        "(\"f(a|b)\")"
    );
}

#[test]
fn test_define_derived_mode() {
    let fx = Fixture::sized(12, 60, &[]).unwrap();
    eval(&fx, "(define log '())");
    eval(
        &fx,
        "(define-derived-mode my-mode text-mode \"Mine\" \"My mode.\" (set! log (cons 'body log)))",
    );
    eval(
        &fx,
        "(add-hook 'my-mode-hook (lambda () (set! log (cons 'hook log))))",
    );
    eval(&fx, "(my-mode)");
    assert_eq!(
        eval(
            &fx,
            "(list major-mode (derived-mode-p 'text-mode) (reverse log))"
        ),
        "(my-mode text-mode (body hook))"
    );
    fx.app.draw();
    assert!(fx.screen()[10].contains("(Mine)"), "{:?}", fx.screen());
    // 孫は親のモードを通り, docstring と本体は省ける. 親の無いモードも作れる
    eval(
        &fx,
        "(define-derived-mode sub-mode my-mode \"Sub\") (sub-mode)",
    );
    assert_eq!(
        eval(
            &fx,
            "(list (derived-mode-p 'text-mode) (documentation 'sub-mode))"
        ),
        "(text-mode \"Major mode derived from `my-mode'.\")"
    );
    eval(
        &fx,
        "(define-derived-mode bare-mode #f \"Bare\") (bare-mode)",
    );
    assert_eq!(
        eval(&fx, "(list major-mode (derived-mode-p 'text-mode))"),
        "(bare-mode #f)"
    );
    // ほかのモードにすれば, 派生の名前は残らない
    eval(&fx, "(prog-mode)");
    assert_eq!(eval(&fx, "major-mode"), "prog-mode");
    assert!(fx.app.eval("(define-derived-mode 1 2 3)").is_err());
}

#[test]
fn test_visual_line_mode_wraps_at_words_and_moves_by_screen_lines() {
    let mut fx = Fixture::sized(12, 12, &[]).unwrap();
    eval(
        &fx,
        "(insert \"alpha bravo charlie delta\\nabcdefghijklmnop\") (goto-char 1)",
    );
    eval(&fx, "(visual-line-mode 1)");
    fx.app.draw();
    let rows = |fx: &Fixture| {
        fx.screen()[..6]
            .iter()
            .map(|r| r.trim_end().to_string())
            .collect::<Vec<_>>()
    };
    // 語の切れ目で折り返し, 長い語は文字で折り返す
    assert_eq!(
        rows(&fx),
        [
            "alpha bravo",
            "charlie",
            "delta",
            "abcdefghijkl",
            "mnop",
            ""
        ]
    );
    let point = |fx: &Fixture| fx.point();
    fx.press("C-f C-f C-n");
    assert_eq!(point(&fx), 14);
    fx.press("C-n C-n");
    assert_eq!(point(&fx), 28);
    fx.press("C-p");
    assert_eq!(point(&fx), 22);
    fx.press("C-a");
    assert_eq!(point(&fx), 20);
    fx.press("C-e");
    assert_eq!(point(&fx), 25);
    fx.press("C-p C-a C-k");
    assert_eq!(fx.text(), "alpha bravo delta\nabcdefghijklmnop");
}

#[test]
fn test_display_settings_of_one_buffer() {
    let fx = common::Fixture::new();
    let eval = |code: &str| fx.app.eval(code).unwrap();
    for (setting, value, shown) in [
        ("truncate-lines", "#t", "#t"),
        ("selective-display", "2", "2"),
        ("selective-display", "#f", "#f"),
    ] {
        eval(&format!("(set-buffer-display-setting '{setting} {value})"));
        assert_eq!(
            eval(&format!("(buffer-display-setting '{setting} 7)")),
            shown
        );
    }
    // このバッファに値がある設定は, `set!` がその値を変える
    eval("(set! truncate-lines #f)");
    assert_eq!(eval("(buffer-display-setting 'truncate-lines 7)"), "#f");
    for code in [
        "(buffer-display-setting 'other 1)",
        "(set-buffer-display-setting 'other 1)",
        "(visual-row-starts 0)",
    ] {
        assert!(fx.app.eval(code).is_err(), "{code}");
    }
}
