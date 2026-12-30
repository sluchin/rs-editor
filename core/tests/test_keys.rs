//! `scheme::keys` のテスト.

use rseditor_core::scheme::keys::*;
#[test]
fn converts_modifiers_and_sequences() {
    assert_eq!(to_dom_keys("C-c a").unwrap(), "Ctrl-c a");
    assert_eq!(to_dom_keys("C-M-f").unwrap(), "Ctrl-Alt-f");
    assert_eq!(to_dom_keys("M-x").unwrap(), "Alt-x");
    assert_eq!(to_dom_keys("S-<left>").unwrap(), "Shift-ArrowLeft");
    assert_eq!(to_dom_keys("s-a").unwrap(), "Meta-a");
    assert_eq!(to_dom_keys("C--").unwrap(), "Ctrl--");
    assert_eq!(to_dom_keys(" C-x  C-f ").unwrap(), "Ctrl-x Ctrl-f");
}

#[test]
fn converts_named_keys() {
    assert_eq!(to_dom_keys("C-SPC").unwrap(), "Ctrl-Space");
    assert_eq!(to_dom_keys("RET").unwrap(), "Enter");
    assert_eq!(to_dom_keys("<f5>").unwrap(), "F5");
    assert_eq!(to_dom_keys("<f12>").unwrap(), "F12");
    assert_eq!(to_dom_keys("<prior>").unwrap(), "PageUp");
    assert_eq!(to_dom_keys("あ").unwrap(), "あ");
}

#[test]
fn rejects_invalid_keys() {
    for keys in [
        "", "  ", "C-", "C-foo", "<f13>", "<f0>", "<fx>", "<f5", "f5>",
    ] {
        assert_eq!(
            to_dom_keys(keys).map_err(|e| e.to_string()),
            Err(format!("Invalid key: {:?}", keys)),
            "{}",
            keys
        );
    }
}
