//! コマンドループを動かすテストの画面. エコー領域を覚え, `read-key` などには, 用意した答えを順に返す.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use rseditor_core::command_loop::{read_key_name, CommandLoop, LoopUi};
use rseditor_core::editor::Editor;
use rseditor_core::keymap::Keymap;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

/// 偽の画面.
#[derive(Default)]
pub struct Ui {
    /// エコー領域.
    message: Mutex<String>,
    /// `read-key`, `read-string`, `completing-read` の答え.
    answers: Mutex<VecDeque<String>>,
}

impl Ui {
    fn answer(&self) -> Result<Value, rseditor_core::error::Error> {
        match self.answers.lock().unwrap().pop_front() {
            Some(text) => Ok(Value::String(text)),
            None => Err("no answer".into()),
        }
    }
}

impl Host for Ui {
    fn call(&self, op: &str, args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        match op {
            "message" => {
                if let Some(Value::String(s)) = args.first() {
                    self.say(s);
                }
                Ok(Value::Nil)
            }
            "read-key" | "read-string" | "read-file-name" | "completing-read" => self.answer(),
            "gui-set-selection" => Ok(Value::Nil),
            other => Err(format!("ui: {other}").into()),
        }
    }
}

impl LoopUi for Ui {
    fn say(&self, text: &str) {
        *self.message.lock().unwrap() = text.to_string();
    }

    fn stop_macro(&self) {}

    fn set_display(&self, _: bool, _: Option<usize>) {}
}

/// コマンドループを作る.
pub fn setup() -> CommandLoop<Ui> {
    CommandLoop::new(
        EditorHost::new(Editor::new(), Ui::default()),
        rseditor_core::scheme::loadup::evaluator(),
        Arc::new(Mutex::new(Keymap::default())),
    )
    .unwrap()
}

/// 空白で区切ったキーを打つ.
pub fn press(commands: &mut CommandLoop<Ui>, keys: &str) {
    for key in keys.split(' ') {
        commands.handle_key(key);
    }
}

/// `read-key` などの答えを足す (キーの名前は, `read-key` の返す名前にする).
pub fn answer(commands: &CommandLoop<Ui>, answers: &[&str]) {
    let mut queue = commands.host().ui().answers.lock().unwrap();
    queue.extend(answers.iter().map(|a| read_key_name(a)));
}

pub fn message(commands: &CommandLoop<Ui>) -> String {
    commands.host().ui().message.lock().unwrap().clone()
}

pub fn text(commands: &CommandLoop<Ui>) -> String {
    commands.host().editor().current_buffer().text()
}

pub fn name(commands: &CommandLoop<Ui>) -> String {
    commands.host().editor().current_buffer().name().to_string()
}
