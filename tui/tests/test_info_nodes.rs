//! Info の節の移動と, dired の空き容量の表示の試験.

mod common;

use common::Fixture;
use rseditor_core::scheme::system::iec_size;

#[test]
fn test_info_moves_between_nodes() {
    let dir = tempfile::tempdir().unwrap();
    let manual = "This is m.\n\nFile: m.info,  Node: Top,  Next: One,  Up: (dir)\n\ntop\n\n\
File: m.info,  Node: One,  Next: Two,  Prev: Top,  Up: Top\n\none\n\n\
File: m.info,  Node: Two,  Prev: One,  Up: Gone\n\ntwo\n";
    std::fs::write(dir.path().join("m.info"), manual).unwrap();
    let mut fx = Fixture::new();
    fx.app
        .eval(&format!(
            "(set! Info-directory-list '(\"{}\")) (info \"m\")",
            dir.path().display()
        ))
        .unwrap();
    let line = |fx: &Fixture| {
        fx.app
            .eval("(buffer-substring (point) (line-end-position))")
            .unwrap()
    };
    fx.press("n");
    let message = fx.app.message();
    let at = line(&fx);
    let name = fx.app.host().editor().current_buffer_name().to_string();
    eprintln!("{message} | {at} | {name}");
    assert!(line(&fx).contains("Node: One"));
    fx.press("n");
    assert!(line(&fx).contains("Node: Two"));
    fx.press("n");
    assert_eq!(fx.app.message(), "Node has no Next");
    fx.press("p");
    assert!(line(&fx).contains("Node: One"));
    fx.press("u");
    assert!(line(&fx).contains("Node: Top"));
    fx.press("u");
    assert_eq!(fx.app.message(), "No such node: (dir)");
    fx.press("q");
    assert_ne!(fx.app.host().editor().current_buffer_name(), "*info*");
    // 節の無い所では, 失敗する
    fx.app.eval("(switch-to-buffer \"*scratch*\")").unwrap();
    let error = fx.app.eval("(Info-next)").unwrap_err().to_string();
    assert!(error.contains("No Info node here"), "{error}");
}

#[test]
fn test_dired_shows_the_free_space() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a"), "a").unwrap();
    let mut fx = Fixture::sized(12, 200, &[]).unwrap();
    fx.app
        .eval(&format!("(dired \"{}\")", dir.path().display()))
        .unwrap();
    fx.press("C-f");
    fx.app.draw();
    assert!(
        fx.screen()[0].contains(" available)"),
        "{:?}",
        fx.screen()[0]
    );
    // 本文は変えない
    assert!(!fx.text().contains("available"));
    assert_eq!(
        fx.app
            .eval("(get-free-disk-space \"/no/such/dir\")")
            .unwrap(),
        "#f"
    );
    assert!(fx.app.eval("(get-free-disk-space 1)").is_err());
}

#[test]
fn test_iec_size() {
    assert_eq!(iec_size(0), "0 B");
    assert_eq!(iec_size(1536), "1.5 KiB");
    assert_eq!(iec_size(2048), "2 KiB");
    assert_eq!(iec_size(100 * 1024 * 1024 * 1024), "100 GiB");
}
