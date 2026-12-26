//! 文字の大きさを変えるコマンド (`text-scale-adjust` など) の試験.

mod common;

use common::Fixture;

fn amount(fx: &Fixture) -> String {
    fx.app.eval("(text-scale--amount)").unwrap()
}

#[test]
fn test_text_scale_adjust() {
    let mut fx = Fixture::new();
    fx.press("C-x C-+");
    assert_eq!(amount(&fx), "1");
    assert_eq!(fx.app.message(), "Use +, -, 0 for further adjustment");
    // 続けて打つ + = - 0 は, 大きさを変える
    fx.press("+ =");
    assert_eq!(amount(&fx), "3");
    fx.press("-");
    assert_eq!(amount(&fx), "2");
    fx.press("0");
    assert_eq!(amount(&fx), "0");
    // ほかのキーの後は, 文字を入れる
    fx.press("a -");
    assert_eq!(fx.text(), "a-");
    fx.press("C-u 3 C-x C--");
    assert_eq!(amount(&fx), "-3");
    fx.app.eval("(text-scale-decrease 1)").unwrap();
    assert_eq!(amount(&fx), "-4");
    for (step, error) in [(20, "increase"), (-20, "decrease")] {
        let message = fx
            .app
            .eval(&format!("(text-scale-increase {step})"))
            .unwrap_err()
            .to_string();
        assert!(message.contains(error), "{message}");
    }
    fx.press("C-g C-x C-0");
    assert_eq!(amount(&fx), "0");
    // 全体の大きさ (端末版は見た目が変わらない)
    fx.press("C-g C-x C-M-+ +");
    assert_eq!(fx.app.eval("text-scale--global").unwrap(), "2");
    fx.press("0");
    assert_eq!(fx.app.eval("text-scale--global").unwrap(), "0");
    fx.press("-");
    assert_eq!(fx.app.eval("text-scale--global").unwrap(), "-1");
}
