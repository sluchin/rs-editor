//! フレーム (`C-x 5`), `tab-detach`, `ibuffer` の複数のバッファの検索とタグの表の試験.

mod common;

use common::Fixture;

fn eval(fx: &Fixture, code: &str) -> String {
    fx.app.eval(code).unwrap()
}

fn name(fx: &Fixture) -> String {
    eval(fx, "(buffer-name)")
}

#[test]
fn test_frames_keep_their_windows_and_tabs() {
    let mut fx = Fixture::sized(20, 80, &[]).unwrap();
    eval(&fx, "(switch-to-buffer \"one\")");
    fx.press("C-x 5 2");
    assert_eq!(fx.app.message(), "Frame F2");
    eval(&fx, "(switch-to-buffer \"two\")");
    eval(&fx, "(split-window 'right)");
    fx.press("C-x 5 o");
    assert_eq!(name(&fx), "\"one\"");
    assert_eq!(eval(&fx, "(length (window-list))"), "1");
    fx.press("C-x 5 o");
    assert_eq!(eval(&fx, "(length (window-list))"), "2");
    fx.press("C-x 5 0");
    assert_eq!(name(&fx), "\"one\"");
    fx.press("C-x 5 u");
    assert_eq!(name(&fx), "\"two\"");
    fx.press("C-x 5 1");
    fx.press("C-x 5 0");
    assert!(fx.app.message().contains("sole"), "{}", fx.app.message());
}

#[test]
fn test_tab_detach_moves_the_tab_to_a_new_frame() {
    let mut fx = Fixture::sized(20, 80, &[]).unwrap();
    fx.press("C-x t 2");
    eval(&fx, "(switch-to-buffer \"moved\")");
    fx.press("C-x t ^ f");
    assert_eq!(name(&fx), "\"moved\"");
    assert_eq!(eval(&fx, "(length tab-bar--tabs)"), "0");
    fx.press("C-x 5 o");
    assert_eq!(name(&fx), "\"*scratch*\"");
}

#[test]
fn test_ibuffer_searches_the_marked_buffers() {
    let mut fx = Fixture::sized(20, 80, &[]).unwrap();
    eval(&fx, "(switch-to-buffer \"first\") (insert \"nothing\\n\")");
    eval(&fx, "(switch-to-buffer \"second\") (insert \"needle\\n\")");
    eval(&fx, "(ibuffer)");
    eval(
        &fx,
        "(ibuffer-jump-to-buffer \"first\") (ibuffer-mark-forward)",
    );
    eval(
        &fx,
        "(ibuffer-jump-to-buffer \"second\") (ibuffer-mark-forward)",
    );
    fx.press("M-s a C-s n e e d l e C-s C-s RET");
    assert_eq!(name(&fx), "\"second\"");
}

#[test]
fn test_find_definitions_in_a_tags_table() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("t.el"), ";; x\n(defun foo ()\n  1)\n").unwrap();
    std::fs::write(
        dir.path().join("TAGS"),
        "\x0c\nt.el,16\n(defun foo \x7f2,5\n",
    )
    .unwrap();
    let mut fx = Fixture::sized(20, 80, &[]).unwrap();
    eval(&fx, &format!("(visit-tags-table {:?})", dir.path()));
    eval(&fx, "(switch-to-buffer \"x\") (insert \"foo\")");
    fx.press("M-.");
    assert_eq!(name(&fx), "\"t.el\"");
    assert_eq!(eval(&fx, "(line-number-at-pos)"), "2");
}
