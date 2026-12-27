//! 問い (ミニバッファのプロンプト) と `translate-message` の翻訳のテスト.

use std::sync::Mutex;

use rseditor_core::editor::Editor;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

/// 問いの文を覚える画面の偽物. 答えは, 操作ごとに決まっている.
#[derive(Default)]
struct Ui {
    prompts: Mutex<Vec<(String, String)>>,
}

impl Host for Ui {
    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        match op {
            "read-string" | "read-file-name" | "completing-read" | "read-key" => {
                if let Some(Value::String(prompt)) = args.first() {
                    self.prompts
                        .lock()
                        .unwrap()
                        .push((op.to_string(), prompt.clone()));
                }
                // yes-or-no-p には "yes", read-number には "7", read-key には "y" を答える
                let answer = match (op, args.first()) {
                    ("read-key", _) => "y",
                    (_, Some(Value::String(p))) if p.ends_with("no) ") => "yes",
                    _ => "7",
                };
                Ok(Value::String(answer.to_string()))
            }
            "message" => Ok(Value::Nil),
            other => Err(format!("ui: {other}").into()),
        }
    }
}

/// 言語を決めて式を評価し, 出た問いを返す.
fn prompts(language: &str, code: &str) -> Vec<(String, String)> {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let host = EditorHost::new(Editor::new(), Ui::default());
    ev.eval_with(&format!("(set! message-language \"{language}\")"), &host)
        .unwrap();
    ev.eval_with(code, &host).unwrap();
    let asked = host.ui().prompts.lock().unwrap().clone();
    asked
}

fn only(op: &str, prompt: &str) -> Vec<(String, String)> {
    vec![(op.to_string(), prompt.to_string())]
}

#[test]
fn test_prompts_of_the_builtins_are_translated() {
    assert_eq!(
        prompts("ja", "(read-string \"Eval: \")"),
        only("read-string", "評価: ")
    );
    assert_eq!(
        prompts("ja", "(read-file-name \"Find file: \")"),
        only("read-file-name", "開くファイル: ")
    );
    assert_eq!(
        prompts("ja", "(completing-read \"Language: \" '(\"a\"))"),
        only("completing-read", "言語: ")
    );
}

#[test]
fn test_prompts_are_in_english_without_a_translation_or_a_language() {
    assert_eq!(
        prompts("en", "(read-string \"Eval: \")"),
        only("read-string", "Eval: ")
    );
    assert_eq!(
        prompts("ja", "(read-string \"No such prompt: \")"),
        only("read-string", "No such prompt: ")
    );
}

#[test]
fn test_y_or_n_p_and_yes_or_no_p_translate_the_prompt_and_the_suffix() {
    assert_eq!(
        prompts("ja", "(y-or-n-p \"Eval: \")"),
        only("read-key", "評価: (y か n) ")
    );
    assert_eq!(
        prompts("ja", "(yes-or-no-p \"Eval: \")"),
        only("read-string", "評価: (yes か no) ")
    );
    assert_eq!(
        prompts("en", "(y-or-n-p \"Eval: \")"),
        only("read-key", "Eval: (y or n) ")
    );
}

#[test]
fn test_read_number_translates_the_prompt_and_the_default() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let host = EditorHost::new(Editor::new(), Ui::default());
    ev.eval_with(include_str!("../../lisp/simple.scm"), &host)
        .unwrap();
    ev.eval_with("(set! message-language \"ja\")", &host)
        .unwrap();
    assert_eq!(
        ev.eval_with("(read-number \"Eval: \" 5)", &host).unwrap(),
        "7"
    );
    let asked = host.ui().prompts.lock().unwrap().clone();
    assert_eq!(
        asked[0],
        ("read-string".to_string(), "評価 (既定 5): ".to_string())
    );
}

#[test]
fn test_translate_message() {
    let ev = rseditor_core::scheme::loadup::evaluator();
    let host = EditorHost::new(Editor::new(), Ui::default());
    let eval = |code: &str| ev.eval_with(code, &host);
    // 言語が "en" のとき (既定) は, そのまま
    assert_eq!(
        eval("(translate-message \"Eval: \")").unwrap(),
        "\"Eval: \""
    );
    eval("(set! message-language \"ja\")").unwrap();
    assert_eq!(
        eval("(translate-message \"Eval: \")").unwrap(),
        "\"評価: \""
    );
    assert_eq!(eval("(translate-message \"x\")").unwrap(), "\"x\"");
    assert!(eval("(translate-message 1)").is_err());
    assert!(eval("(translate-message)").is_err());
}
