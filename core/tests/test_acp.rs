//! `M-x agent-shell` (`core/src/acp.rs`, `lisp/agent-shell.scm`) のテスト. 本物のエージェントは起動せず,
//! 決まった行を返す偽のエージェントを使う.

#[path = "common/loop.rs"]
mod screen;
use screen::{answer, message, name, press, setup, text, Ui};

use rseditor_core::acp::{inside, AcpState, ConfigOption, Diff, Event, Options, Protocol, Usage};
use rseditor_core::command_loop::CommandLoop;
#[cfg(unix)]
use rseditor_core::server::Wake;
use serde_json::{json, Value};

fn sent(protocol: &mut Protocol) -> Vec<Value> {
    protocol
        .out
        .drain(..)
        .map(|line| serde_json::from_str(&line).unwrap())
        .collect()
}

fn events(protocol: &mut Protocol) -> Vec<Event> {
    std::mem::take(&mut protocol.events)
}

fn receive(protocol: &mut Protocol, message: &Value) {
    protocol.receive(&message.to_string());
}

fn update(protocol: &mut Protocol, update: &Value) {
    receive(
        protocol,
        &json!({"method": "session/update", "params": {"update": update}}),
    );
}

fn mode_ids(protocol: &Protocol) -> Vec<String> {
    protocol.modes().iter().map(|m| m.id.clone()).collect()
}

fn current(protocol: &Protocol, id: &str) -> String {
    let option: Option<ConfigOption> = protocol.options().into_iter().find(|o| o.id == id);
    option.unwrap().current
}

/// モデル, 思考の深さ, モードの項目. モデルは, まとまりに分かれている.
fn config_options(model: &str, mode: &str) -> Value {
    json!([
        {"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": mode,
         "options": [{"value": "default", "name": "Ask"}, {"value": "plan", "name": "Plan Mode"}]},
        {"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": model,
         "options": [
            {"group": "a", "name": "A", "options": [{"value": "a/s", "name": "Sonnet"}]},
            {"group": "b", "name": "B", "options": [{"value": "b/s", "name": "Sonnet"}]},
         ]},
        {"id": "effort", "name": "Effort", "category": "thought_level", "type": "select",
         "currentValue": "high",
         "options": [{"value": "low", "name": "Low"}, {"value": "high", "name": "High"}]},
        {"id": "fast", "name": "Fast", "category": "model", "type": "select", "currentValue": "off",
         "description": "Fast mode", "options": [{"value": "off", "name": "Off"}, {"value": "on", "name": "On"}]},
    ])
}

#[test]
fn test_config_options_and_usage() {
    let mut protocol = Protocol::new("/work", "plan");
    receive(&mut protocol, &json!({"id": 0, "result": {}}));
    protocol.out.clear();
    assert!(protocol.set_option("model", "a/s").is_err());
    receive(
        &mut protocol,
        &json!({"id": 1, "result": {"sessionId": "s",
            "modes": {"currentModeId": "default", "availableModes": [{"id": "old"}]},
            "configOptions": config_options("a/s", "default")}}),
    );
    // 始めのモードは, モードの項目で切り替える
    let out = sent(&mut protocol);
    assert_eq!(out[0]["method"], "session/set_config_option");
    assert_eq!(out[0]["params"]["configId"], "mode");
    assert_eq!(out[0]["params"]["value"], "plan");
    assert_eq!(mode_ids(&protocol), ["default", "plan"]);
    receive(
        &mut protocol,
        &json!({"id": 2, "result": {"configOptions": config_options("a/s", "plan")}}),
    );
    assert_eq!(events(&mut protocol), [Event::Ready("plan".into())]);
    assert_eq!(protocol.options()[1].choices[1].group, "B");

    // 応答に項目が無ければ, 頼んだ値にする
    protocol.set_option("effort", "low").unwrap();
    assert_eq!(sent(&mut protocol)[0]["params"]["value"], "low");
    receive(&mut protocol, &json!({"id": 3, "result": {}}));
    assert_eq!(events(&mut protocol), [Event::Changed]);
    assert_eq!(current(&protocol, "effort"), "low");

    protocol.set_option("model", "b/s").unwrap();
    receive(
        &mut protocol,
        &json!({"id": 4, "result": {"configOptions": config_options("b/s", "plan")}}),
    );
    assert_eq!(events(&mut protocol), [Event::Changed]);
    assert_eq!(current(&protocol, "model"), "b/s");

    protocol.set_option("model", "a/s").unwrap();
    receive(&mut protocol, &json!({"id": 5, "error": {"message": "no"}}));
    assert_eq!(events(&mut protocol), [Event::Failed("no".into())]);
    assert_eq!(current(&protocol, "model"), "b/s");
    assert!(protocol.set_option("none", "x").is_err());

    update(
        &mut protocol,
        &json!({"sessionUpdate": "config_option_update",
            "configOptions": config_options("a/s", "default")}),
    );
    update(
        &mut protocol,
        &json!({"sessionUpdate": "usage_update", "used": 6000, "size": 1_000_000,
            "cost": {"amount": 0.5, "currency": "USD"}}),
    );
    update(
        &mut protocol,
        &json!({"sessionUpdate": "usage_update", "used": 7000}),
    );
    assert_eq!(
        events(&mut protocol),
        [Event::Status, Event::Status, Event::Status]
    );
    assert_eq!(current(&protocol, "mode"), "default");
    let usage = Usage {
        used: Some(7000.0),
        size: Some(1_000_000.0),
        cost: Some(0.5),
        currency: "USD".into(),
    };
    assert_eq!(*protocol.usage(), usage);
}

#[test]
fn test_legacy_models() {
    let mut protocol = Protocol::new("/work", "");
    receive(&mut protocol, &json!({"id": 0, "result": {}}));
    receive(
        &mut protocol,
        &json!({"id": 1, "result": {"sessionId": "s", "models": {
            "currentModelId": "pro",
            "availableModels": [{"modelId": "pro", "name": "Pro"}, {"modelId": "flash", "name": "Flash"}],
        }}}),
    );
    protocol.out.clear();
    assert!(protocol.options()[0].legacy);
    protocol.set_option("model", "flash").unwrap();
    let out = sent(&mut protocol);
    assert_eq!(out[0]["method"], "session/set_model");
    assert_eq!(out[0]["params"]["modelId"], "flash");
    receive(&mut protocol, &json!({"id": 3, "result": {}}));
    assert_eq!(current(&protocol, "model"), "flash");
}

/// セッションができたところまで進める.
fn ready(mode: &str) -> Protocol {
    let mut protocol = Protocol::new("/work", mode);
    receive(&mut protocol, &json!({"id": 0, "result": {}}));
    receive(
        &mut protocol,
        &json!({"id": 1, "result": {"sessionId": "s", "modes": {
            "currentModeId": "auto",
            "availableModes": [{"id": "default"}, {"id": "auto"}, {"id": "plan"}],
        }}}),
    );
    protocol.out.clear();
    protocol
}

#[test]
fn test_handshake_switches_the_mode_before_the_prompt() {
    let mut protocol = Protocol::new("/work", "default");
    let out = sent(&mut protocol);
    assert_eq!(out[0]["method"], "initialize");
    assert_eq!(out[0]["params"]["protocolVersion"], 1);
    protocol.prompt("hello").unwrap();
    assert!(protocol.busy());
    assert!(protocol.prompt("again").is_err());

    receive(&mut protocol, &json!({"id": 0, "result": {}}));
    let out = sent(&mut protocol);
    assert_eq!(out[0]["method"], "session/new");
    assert_eq!(out[0]["params"]["cwd"], "/work");

    receive(
        &mut protocol,
        &json!({"id": 1, "result": {"sessionId": "s", "modes": {
            "currentModeId": "auto", "availableModes": [{"id": "default"}, {"id": "auto"}],
        }}}),
    );
    let out = sent(&mut protocol);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0]["method"], "session/set_mode");
    assert_eq!(mode_ids(&protocol), ["default", "auto"]);

    receive(&mut protocol, &json!({"id": 2, "result": {}}));
    assert_eq!(events(&mut protocol), [Event::Ready("default".into())]);
    let out = sent(&mut protocol);
    assert_eq!(out[0]["method"], "session/prompt");
    assert_eq!(out[0]["params"]["sessionId"], "s");
    assert_eq!(out[0]["params"]["prompt"][0]["text"], "hello");

    receive(
        &mut protocol,
        &json!({"id": out[0]["id"], "result": {"stopReason": "end_turn"}}),
    );
    assert_eq!(events(&mut protocol), [Event::Done("end_turn".into())]);
    assert!(!protocol.busy());
}

#[test]
fn test_handshake_failures_drop_the_waiting_prompt() {
    for (ids, last) in [(&[][..], 0), (&[0][..], 1), (&[0, 1][..], 2)] {
        let mut protocol = Protocol::new("/work", "default");
        protocol.prompt("hello").unwrap();
        for id in ids {
            receive(
                &mut protocol,
                &json!({"id": id, "result": {"sessionId": "s", "modes": {
                    "currentModeId": "auto", "availableModes": [{"id": "default"}],
                }}}),
            );
        }
        protocol.out.clear();
        receive(
            &mut protocol,
            &json!({"id": last, "error": {"message": "no\u{1b}"}}),
        );
        assert_eq!(events(&mut protocol)[0], Event::Error("no".into()));
        assert!(!protocol.busy());
        assert!(sent(&mut protocol).is_empty());
    }
}

#[test]
fn test_updates_and_unknown_messages() {
    let mut protocol = ready("");
    protocol.events.clear();
    update(
        &mut protocol,
        &json!({"sessionUpdate": "agent_message_chunk", "content": {"text": "a\u{1b}\nb"}}),
    );
    update(
        &mut protocol,
        &json!({"sessionUpdate": "agent_thought_chunk", "content": {"text": "hm"}}),
    );
    update(
        &mut protocol,
        &json!({"sessionUpdate": "plan", "entries": [{"status": "pending", "content": "x"}]}),
    );
    update(
        &mut protocol,
        &json!({"sessionUpdate": "current_mode_update", "currentModeId": "plan"}),
    );
    update(&mut protocol, &json!({"sessionUpdate": "usage_update"}));
    update(
        &mut protocol,
        &json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "Edit",
                "kind": "edit", "status": "pending"}),
    );
    update(
        &mut protocol,
        &json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "title": "Edit a",
                "content": [{"type": "diff", "path": "/a", "oldText": "1", "newText": "2"}]}),
    );
    for _ in 0..2 {
        update(
            &mut protocol,
            &json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed"}),
        );
    }
    update(
        &mut protocol,
        &json!({"sessionUpdate": "user_message_chunk", "content": {"text": "echo"}}),
    );
    protocol.receive("starting...");
    receive(&mut protocol, &json!({"method": "auth/status_update"}));
    receive(&mut protocol, &json!({"id": "x", "result": {}}));
    receive(&mut protocol, &json!({"id": 99, "result": {}}));
    receive(&mut protocol, &json!({}));
    let events = events(&mut protocol);
    assert_eq!(events.len(), 10, "{events:?}");
    assert_eq!(events[0], Event::Message("a\nb".into()));
    assert_eq!(events[1], Event::Thought("hm".into()));
    assert_eq!(events[2], Event::Plan(vec![("pending".into(), "x".into())]));
    assert_eq!(events[3], Event::Mode("plan".into()));
    let Event::Tool(tool) = &events[7] else {
        panic!("{events:?}");
    };
    assert_eq!(
        (tool.title.as_str(), tool.kind.as_str()),
        ("Edit a", "edit")
    );
    assert_eq!(
        tool.diffs,
        [Diff {
            path: "/a".into(),
            old: "1".into(),
            new: "2".into()
        }]
    );
    assert_eq!(events[4], Event::Status);
    assert_eq!(events[9], Event::Log("starting...\n".into()));
    assert!(sent(&mut protocol).is_empty());

    receive(
        &mut protocol,
        &json!({"id": 7, "method": "fs/read_text_file"}),
    );
    assert_eq!(sent(&mut protocol)[0]["error"]["code"], -32601);
}

fn permission(id: u64, call: &Value) -> Value {
    json!({"id": id, "method": "session/request_permission", "params": {
        "toolCall": call,
        "options": [
            {"kind": "allow_once", "name": "Allow", "optionId": "yes"},
            {"kind": "reject_once", "name": "Reject", "optionId": "no"},
        ],
    }})
}

#[test]
fn test_permission_and_cancel() {
    let mut protocol = ready("");
    protocol.events.clear();
    assert!(protocol.answer("allow_once").is_err());
    protocol.prompt("go").unwrap();
    protocol.out.clear();
    receive(
        &mut protocol,
        &permission(
            10,
            &json!({"toolCallId": "a", "title": "List", "rawInput": {"command": "ls"}}),
        ),
    );
    receive(&mut protocol, &permission(11, &json!({"toolCallId": "b"})));
    receive(&mut protocol, &permission(12, &json!({"toolCallId": "c"})));
    let asked = events(&mut protocol);
    assert_eq!(asked.len(), 1);
    let Event::Permission(tool, options) = &asked[0] else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (tool.id.as_str(), tool.title.as_str(), tool.command.as_str()),
        ("a", "List", "ls")
    );
    assert_eq!(options.len(), 2);
    assert!(protocol.answer("allow_always").is_err());
    protocol.answer("allow_once").unwrap();
    let out = sent(&mut protocol);
    assert_eq!(out[0]["id"], 10);
    assert_eq!(out[0]["result"]["outcome"]["optionId"], "yes");
    assert_eq!(events(&mut protocol).len(), 1);

    protocol.cancel();
    let out = sent(&mut protocol);
    assert_eq!(out[0]["result"]["outcome"]["outcome"], "cancelled");
    assert_eq!(out[1]["id"], 12);
    assert_eq!(out[2]["method"], "session/cancel");
}

#[test]
fn test_cancel_before_the_session_and_set_mode() {
    let mut protocol = Protocol::new("/work", "default");
    assert!(protocol.set_mode("plan").is_err());
    protocol.prompt("go").unwrap();
    protocol.cancel();
    assert_eq!(events(&mut protocol), [Event::Done("cancelled".into())]);
    protocol.cancel();

    let mut protocol = ready("auto");
    assert_eq!(events(&mut protocol), [Event::Ready("auto".into())]);
    assert!(protocol.set_mode("nothing").is_err());
    protocol.set_mode("plan").unwrap();
    let out = sent(&mut protocol);
    receive(&mut protocol, &json!({"id": out[0]["id"], "result": {}}));
    assert_eq!(events(&mut protocol), [Event::Mode("plan".into())]);
    protocol.set_mode("default").unwrap();
    let out = sent(&mut protocol);
    receive(
        &mut protocol,
        &json!({"id": out[0]["id"], "error": {"message": "no"}}),
    );
    assert_eq!(events(&mut protocol), [Event::Failed("no".into())]);
    protocol.prompt("go").unwrap();
    let out = sent(&mut protocol);
    receive(
        &mut protocol,
        &json!({"id": out[0]["id"], "error": {"message": "login"}}),
    );
    assert_eq!(events(&mut protocol), [Event::Error("login".into())]);
}

#[test]
fn test_state_without_an_agent() {
    let mut state = AcpState::default();
    assert!(!state.is_running());
    assert!(state.take("a").is_empty());
    assert!(state.with("a", |p| Ok(p.busy())).is_err());
    assert!(state
        .start("a", " ", "/", "", Options::default(), None)
        .is_err());
    assert!(state
        .start(
            "a",
            "rseditor-no-such-agent",
            "/",
            "",
            Options::default(),
            None
        )
        .is_err());
    assert!(state
        .start("a", "/no/such/agent", "/", "", Options::default(), None)
        .is_err());
}

/// 出来事を, `done` になるまで取り込む.
#[cfg(unix)]
fn tick_until(commands: &mut CommandLoop<Ui>, done: impl Fn(&str) -> bool) -> String {
    for _ in 0..500 {
        commands.eval("(agent-shell-tick)").unwrap();
        let shown = text(commands);
        if done(&shown) {
            return shown;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timeout: {}: {:?}", text(commands), message(commands));
}

#[cfg(unix)]
fn tick_until_eval(commands: &mut CommandLoop<Ui>, form: &str) {
    for _ in 0..500 {
        commands.eval("(agent-shell-tick)").unwrap();
        if commands.eval(form).unwrap() == "#t" {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timeout: {form}: {}", text(commands));
}

/// 偽のエージェント. プロンプトを受けると, ファイルを書き換えて, 許可を聞く.
#[cfg(unix)]
const AGENT: &str = r#"
say() { printf '%s\n' "$1"; }
echo starting >&2
while read -r line; do
  case "$line" in
    *'"method":"initialize"'*) say '{"id":0,"result":{}}' ;;
    *'"method":"session/new"'*)
      say '{"id":1,"result":{"sessionId":"s","modes":{"currentModeId":"auto","availableModes":[{"id":"default"},{"id":"auto"},{"id":"plan"}]}}}' ;;
    *'"method":"session/set_mode"'*)
      id=${line#*'"id":'}; echo "{\"id\":${id%%,*},\"result\":{}}" ;;
    *'"method":"session/prompt"'*)
      id=${line#*'"id":'}; prompt=${id%%,*}
      case "$line" in *'"text":"go"'*|*'"text":"next"'*)
        echo "{\"id\":$prompt,\"result\":{\"stopReason\":\"end_turn\"}}"; continue ;;
      esac
      case "$line" in *quit*) echo broken >&2; sleep 0.1; exit 1 ;; esac
      say '{"method":"session/update","params":{"update":{"sessionUpdate":"agent_thought_chunk","content":{"text":"let me see"}}}}'
      say '{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"I will "}}}}'
      say '{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"edit."}}}}'
      say '{"method":"session/update","params":{"update":{"sessionUpdate":"plan","entries":[{"status":"completed","content":"read"},{"status":"in_progress","content":"edit"},{"status":"pending","content":"test"}]}}}'
      say '{"id":50,"method":"session/request_permission","params":{"toolCall":{"toolCallId":"t","title":"Edit a.txt","content":[{"type":"diff","path":"a.txt","oldText":"old","newText":"new\n2\n3\n4"}]},"options":[{"kind":"allow_once","name":"Allow","optionId":"y"},{"kind":"allow_always","name":"Always","optionId":"a"},{"kind":"reject_once","name":"Reject","optionId":"n"},{"kind":"other","name":"Other","optionId":"o"}]}}' ;;
    *'"id":50'*)
      printf 'new\n' > a.txt
      touch -d '2001-01-01' a.txt b.txt
      say '{"method":"session/update","params":{"update":{"sessionUpdate":"tool_call_update","toolCallId":"t","title":"Edit a.txt","status":"completed"}}}'
      echo "{\"id\":$prompt,\"result\":{\"stopReason\":\"max_tokens\"}}" ;;
  esac
done
"#;

#[cfg(unix)]
#[test]
fn test_agent_session_in_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("agent.sh");
    std::fs::write(&script, AGENT).unwrap();
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    let a = dir.path().join("a.txt");
    std::fs::write(&a, "old\n").unwrap();
    let mut commands = setup();
    commands
        .eval(&format!(
            "(set! agent-shell-anthropic-claude-acp-command \"sh {}\")",
            script.display()
        ))
        .unwrap();
    commands
        .eval(&format!("(find-file \"{}\")", a.display()))
        .unwrap();
    commands
        .eval("(set! agent-shell-show-welcome-message #f) (agent-shell)")
        .unwrap();
    let project = dir.path().file_name().unwrap().to_string_lossy();
    let shell = format!("Claude @ {project}");
    assert_eq!(name(&commands), shell);
    assert_eq!(text(&commands), "Claude> ");
    assert_eq!(
        commands.host().editor().current_buffer().mode_info().name,
        "Claude"
    );
    tick_until_eval(&mut commands, "agent-shell--ready");
    commands.eval("(insert \"fix it\")").unwrap();
    press(&mut commands, "RET");
    let shown = tick_until(&mut commands, |t| t.contains("╰─"));
    assert!(
        shown.starts_with("Claude> fix it\n\n▶ Thought\n\nI will edit.\n\n▼ Plan\n\n"),
        "{shown}"
    );
    assert!(shown.contains("✓ read\n◔ edit\n◔ test\n\n"));
    assert!(shown.contains("⚠ Tool Permission ⚠\n\n\n    Edit a.txt\n\n\n"));
    assert!(shown.contains(
        "[ View (v) ] [ Allow (y) ] [ Reject (C-c C-c) ] [ Always (!) ]\n\n\n╰─\n\nClaude> "
    ));

    // 作業中の入力は, 順番を待つ
    commands
        .eval("(goto-char (point-max)) (insert \"next\")")
        .unwrap();
    press(&mut commands, "RET");
    assert_eq!(message(&commands), "active  fix it\nqueued  next");
    // 入力の所では, キーは文字になる
    for key in ["y", "n", "p", "!", "v"] {
        press(&mut commands, key);
    }
    assert!(text(&commands).ends_with("Claude> ynp!v"));
    commands
        .eval("(delete-region (- (point-max) 5) (point-max))")
        .unwrap();

    // 許可を聞く枠の移動と, 差分
    press(&mut commands, "S-TAB");
    press(&mut commands, "S-TAB");
    press(&mut commands, "S-TAB");
    press(&mut commands, "S-TAB");
    press(&mut commands, "v");
    assert_eq!(name(&commands), "*agent-shell-diff*");
    assert_eq!(
        text(&commands),
        "--- a.txt\n+++ a.txt\n@@ -1 +1 @@\n-old\n+new\n+2\n+3\n+4\n"
    );
    press(&mut commands, "q");
    commands
        .eval(&format!("(switch-to-buffer \"{shell}\")"))
        .unwrap();

    // 折りたたみを開く
    commands.eval("(goto-char 1)").unwrap();
    press(&mut commands, "TAB");
    press(&mut commands, "TAB");
    press(&mut commands, "RET");
    assert!(text(&commands).contains("▼ Thought\n\n  ▶ ✶ Thinking\n\nI will"));
    press(&mut commands, "TAB");
    press(&mut commands, "RET");
    assert!(text(&commands).contains("  ▼ ✶ Thinking\n\n  let me see\n\nI will"));
    press(&mut commands, "RET");
    assert!(text(&commands).contains("  ▶ ✶ Thinking\n\nI will"));
    press(&mut commands, "S-TAB");
    press(&mut commands, "RET");
    assert!(text(&commands).contains("▶ Thought\n\nI will"));

    commands
        .eval("(goto-char (- (point-max) 8)) (search-backward \"Allow (y)\")")
        .unwrap();
    answer(&commands, &["y"]);
    press(&mut commands, "y");
    assert!(!text(&commands).contains("Tool Permission"));
    let shown = tick_until(&mut commands, |t| t.contains("Max token"));
    assert_eq!(message(&commands), "queued  next");
    assert!(shown.contains("▶ Edit a.txt\n\n"), "{shown}");
    commands
        .eval("(goto-char 1) (search-forward \"▶ Edit\") (beginning-of-line)")
        .unwrap();
    press(&mut commands, "RET");
    assert!(text(&commands).contains("▼ Edit a.txt\n\n  ▶ ✓ Other Edit a.txt +4 -1\n\n"));
    // 次の回が終わると, 順番待ちを送る
    commands
        .eval("(goto-char (point-max)) (insert \"go\")")
        .unwrap();
    press(&mut commands, "RET");
    tick_until(&mut commands, |t| {
        t.contains("Claude> go\n\nClaude> next\n\n")
    });

    commands
        .eval("(agent-shell-set-session-mode \"plan\")")
        .unwrap();
    tick_until_eval(&mut commands, "(equal? agent-shell--mode-id \"plan\")");
    press(&mut commands, "C-TAB");
    tick_until_eval(&mut commands, "(equal? agent-shell--mode-id \"default\")");

    // エージェントが終了する
    commands
        .eval("(goto-char (point-max)) (insert \"quit\")")
        .unwrap();
    press(&mut commands, "RET");
    let shown = tick_until(&mut commands, |t| t.contains("Agent exited"));
    assert!(shown.contains("Agent exited\nstarting\nbroken"), "{shown}");
}

/// 設定の項目と使用量を知らせる偽のエージェント. `PLAN` を含むプロンプトで, 使用量を知らせる.
#[cfg(unix)]
fn options_agent() -> String {
    let options = |model: &str| serde_json::to_string(&config_options(model, "default")).unwrap();
    format!(
        r#"
say() {{ printf '%s\n' "$1"; }}
while read -r line; do
  id=${{line#*'"id":'}}; id=${{id%%,*}}
  case "$line" in
    *'"method":"initialize"'*) say '{{"id":0,"result":{{}}}}' ;;
    *'"method":"session/new"'*) say '{{"id":1,"result":{{"sessionId":"s","configOptions":{first}}}}}' ;;
    *'"value":"on"'*) say "{{\"id\":$id,\"error\":{{\"message\":\"not now\"}}}}" ;;
    *'"configId":"model"'*) say '{{"id":'"$id"',"result":{{"configOptions":{second}}}}}' ;;
    *'"method":"session/set_config_option"'*) say "{{\"id\":$id,\"result\":{{}}}}" ;;
    *'"method":"session/prompt"'*)
      say '{{"method":"session/update","params":{{"update":{{"sessionUpdate":"usage_update","used":274000,"size":1000000,"cost":{{"amount":8.901,"currency":"USD"}}}}}}}}'
      say "{{\"id\":$id,\"result\":{{\"stopReason\":\"end_turn\"}}}}" ;;
  esac
done
"#,
        first = options("a/s"),
        second = options("b/s"),
    )
}

#[cfg(unix)]
fn mode_line(commands: &CommandLoop<Ui>) -> String {
    let editor = commands.host().editor();
    editor.current_buffer().mode_line_info().to_string()
}

#[cfg(unix)]
#[test]
fn test_model_thought_level_and_usage() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("options.sh");
    std::fs::write(&script, options_agent()).unwrap();
    let mut commands = setup();
    commands
        .eval(&format!(
            "(set! agent-shell-anthropic-claude-acp-command \"sh {}\")",
            script.display()
        ))
        .unwrap();
    commands.eval("(agent-shell)").unwrap();
    let welcome = text(&commands);
    assert!(welcome.starts_with("\n\n      ██████╗ ██╗"), "{welcome}");
    assert!(welcome.contains("\n\n       WELCOME\n\n       Type help"));
    assert!(
        welcome.ends_with("https://github.com/sponsors/xenodium\n\nClaude> "),
        "{welcome}"
    );
    tick_until_eval(&mut commands, "agent-shell--ready");
    assert_eq!(mode_line(&commands), "➤ Sonnet ➤ High ➤ Ask (+1)");
    commands
        .eval("(agent-shell-show-usage)")
        .map(|_| ())
        .unwrap_err();

    commands.eval("(insert \"go\")").unwrap();
    press(&mut commands, "RET");
    let wait = |commands: &mut CommandLoop<Ui>, expected: &str| {
        for _ in 0..500 {
            commands.eval("(agent-shell-tick)").unwrap();
            if mode_line(commands) == expected {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{} {:?}", mode_line(commands), message(commands));
    };
    wait(&mut commands, "➤ Sonnet ➤ High ➤ Ask ➤ 274k/1m (27%) (+1)");
    commands.eval("(agent-shell-show-usage)").unwrap();
    assert_eq!(
        message(&commands),
        "\nContext  27.4% ██░░░░░░\n\nCost     $8.91\n"
    );
    commands
        .eval("(set! agent-shell-show-context-usage-indicator #t) (set! agent-shell-show-cost-indicator #t) (agent-shell--update-mode-line)")
        .unwrap();
    assert_eq!(
        mode_line(&commands),
        "➤ Sonnet ➤ High ➤ Ask ➤ ▃ ➤ $8.91 (+1)"
    );
    commands
        .eval("(set! agent-shell-show-context-usage-indicator #f) (set! agent-shell-show-cost-indicator #f)")
        .unwrap();

    answer(&commands, &["Low"]);
    press(&mut commands, "C-c C-t");
    wait(&mut commands, "➤ Sonnet ➤ Low ➤ Ask (+1)");
    assert_eq!(message(&commands), "Thought level: Low");
    answer(&commands, &["Low"]);
    press(&mut commands, "C-c C-t");
    assert_eq!(message(&commands), "Thought level already Low");

    let until_message = |commands: &mut CommandLoop<Ui>, expected: &str| {
        for _ in 0..500 {
            commands.eval("(agent-shell-tick)").unwrap();
            if message(commands) == expected {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{:?}", message(commands));
    };
    answer(&commands, &["Sonnet (b/s)"]);
    press(&mut commands, "C-c C-v");
    until_message(&mut commands, "Model: Sonnet");
    answer(&commands, &["Fast", "On"]);
    press(&mut commands, "C-c C-s");
    until_message(&mut commands, "Failed to change config option: not now");
    answer(&commands, &["Effort", "Low"]);
    press(&mut commands, "C-c C-s");
    until_message(&mut commands, "Effort: Low");

    answer(&commands, &["Plan Mode"]);
    press(&mut commands, "C-c C-m");
    until_message(&mut commands, "Session mode: Plan Mode");
}

#[cfg(unix)]
#[test]
fn test_send_region_and_kill() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.txt");
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    let commands = setup();
    commands
        .eval("(set! agent-shell-show-welcome-message #f) (set! agent-shell-anthropic-claude-acp-command \"cat\")")
        .unwrap();
    commands
        .eval(&format!("(find-file \"{}\")", file.display()))
        .unwrap();
    commands
        .eval("(goto-char 5) (agent-shell-send-region)")
        .unwrap();
    assert!(name(&commands).starts_with("Claude @ "));
    assert_eq!(
        text(&commands),
        format!("Claude> {}:2\n\n```\ntwo\n```\n", file.display())
    );
    commands.eval("(kill-buffer (buffer-name))").unwrap();
    assert!(!commands.host().editor().acp.is_running());
}

#[cfg(unix)]
#[test]
fn test_long_stderr_and_closed_input() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("noisy.sh");
    std::fs::write(
        &script,
        "exec 0<&-\nsleep 0.2\ni=0\nwhile [ $i -lt 100 ]; do printf 'あいうえおかきくけこ' >&2; i=$((i+1)); done\n",
    )
    .unwrap();
    let mut state = AcpState::default();
    let command = format!("sh {}", script.display());
    state
        .start("a", &command, "/", "", Options::default(), None)
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    state
        .with("a", |p| {
            p.receive(r#"{"id":0,"result":{}}"#);
            Ok(())
        })
        .unwrap();
    let mut exit = None;
    for _ in 0..500 {
        for event in state.take("a") {
            if let Event::Exit(tail) = event {
                exit = Some(tail);
            }
        }
        if exit.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let tail = exit.unwrap();
    assert!(tail.len() <= 2000 && tail.ends_with('こ'), "{}", tail.len());
    assert!(!state.is_running());
}

#[cfg(unix)]
#[test]
fn test_wake_on_output_and_exit() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("talk.sh");
    std::fs::write(&script, "echo '{}'\n").unwrap();
    let (sender, woken) = std::sync::mpsc::channel();
    let wake = Wake(std::sync::Arc::new(move || {
        let _ = sender.send(());
    }));
    let mut state = AcpState::default();
    let command = format!("sh {}", script.display());
    state
        .start("a", &command, "/", "", Options::default(), Some(wake))
        .unwrap();
    // 出力と終了の 2 回
    for _ in 0..2 {
        woken
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
    }
}

#[cfg(unix)]
#[test]
fn test_activity_groups() {
    let mut commands = setup();
    commands
        .eval(
            r#"(get-buffer-create "shell") (switch-to-buffer "shell") (set! agent-shell--buffer "shell")
               (set! agent-shell-show-welcome-message #f) (agent-shell--setup "/")
               (set! agent-shell--states (list (agent-shell--state)))
               (define (tool id kind status paths)
                 (agent-shell--handle
                  (list "tool" id (string-append "Title " id) kind status "" "" ""
                        (map (lambda (path) (list path "a" "b")) paths))))"#,
        )
        .unwrap();
    let check = |commands: &mut CommandLoop<Ui>, form: &str, expected: &str| {
        commands.eval(form).unwrap();
        let shown = text(commands);
        assert!(shown.contains(expected), "{form}: {shown}");
    };
    check(
        &mut commands,
        r#"(tool "1" "" "pending" '())"#,
        "▼ Title 1\n\n    ◔ Other Title 1\n\n",
    );
    check(
        &mut commands,
        r#"(tool "2" "execute" "in_progress" '()) (tool "3" "execute" "completed" '())"#,
        "▼ Run a tool call, run 2 commands\n\n",
    );
    check(
        &mut commands,
        r#"(tool "1" "read" "completed" '()) (tool "2" "execute" "failed" '())"#,
        "▼ Read a file, ran 2 commands\n\n",
    );
    check(
        &mut commands,
        r#"(tool "4" "edit" "completed" '("x" "x")) (tool "5" "edit" "completed" '("x"))
           (tool "6" "think" "completed" '())"#,
        "▼ Thought, read a file, ran 2 commands, edited a file\n\n",
    );
    check(
        &mut commands,
        r#"(agent-shell--handle '("thought" "h")) (agent-shell--handle '("thought" "m"))"#,
        "▶ ✶ Thinking\n\n",
    );
    // 返事が来ると, まとまりは閉じる. 後の更新は, 閉じたまま
    check(
        &mut commands,
        r#"(agent-shell--handle '("message" "ok"))"#,
        "▶ Thought, read a file, ran 2 commands, edited a file\n\nok\n\n",
    );
    check(
        &mut commands,
        r#"(tool "3" "search" "pending" '())"#,
        "▶ Thought, read a file, ran a command, run a search, edited a file\n\nok\n\n",
    );
    check(
        &mut commands,
        r#"(tool "7" "delete" "pending" '("y")) (tool "8" "move" "completed" '())
           (tool "9" "fetch" "completed" '()) (tool "10" "fetch" "completed" '())"#,
        "ok\n\n▼ Delete a file, moved a file, fetched 2 resources\n\n",
    );
    check(
        &mut commands,
        r#"(agent-shell--handle '("done" "end_turn"))"#,
        "▶ Delete a file, moved a file, fetched 2 resources\n\n",
    );
    // #f は閉じたまま, #t は開いたまま
    check(
        &mut commands,
        r#"(set! agent-shell-activity-group-expand-by-default #f)
           (agent-shell--handle '("message" "a")) (tool "11" "read" "completed" '())"#,
        "a\n\n▶ Read a file\n\n",
    );
    check(
        &mut commands,
        r#"(set! agent-shell-activity-group-expand-by-default #t)
           (agent-shell--handle '("message" "b")) (tool "12" "read" "completed" '())
           (agent-shell--handle '("message" "c"))"#,
        "b\n\n▼ Read a file\n\n",
    );
    let error = commands
        .eval("(set-link-faces '((1 2 \"none\")))")
        .unwrap_err();
    assert!(error.to_string().contains("unknown face none"), "{error}");
    assert!(commands.eval("(set-link-faces '((1 2 3)))").is_err());
}

#[test]
fn test_tool_output_joins_the_contents() {
    let mut protocol = ready("");
    protocol.events.clear();
    update(
        &mut protocol,
        &json!({"sessionUpdate": "tool_call", "toolCallId": "t", "content": [
            {"type": "content", "content": {"text": "one"}},
            {"type": "content", "content": {"text": "two"}},
        ]}),
    );
    let events = events(&mut protocol);
    let [Event::Tool(tool)] = events.as_slice() else {
        panic!("{events:?}");
    };
    assert_eq!(tool.output, "one\n\ntwo");
}

/// `fail` のプロンプトには失敗を返し, ほかは中断されるまで返事をしない偽のエージェント.
#[cfg(unix)]
const STUBBORN_AGENT: &str = r#"
say() { printf '%s\n' "$1"; }
while read -r line; do
  id=${line#*'"id":'}; id=${id%%,*}
  case "$line" in
    *'"method":"initialize"'*) say '{"id":0,"result":{}}' ;;
    *'"method":"session/new"'*) say '{"id":1,"result":{"sessionId":"s"}}' ;;
    *'"method":"session/prompt"'*)
      case "$line" in
        *fail*) say "{\"id\":$id,\"error\":{\"message\":\"login\"}}" ;;
        *) prompt=$id ;;
      esac ;;
    *'"method":"session/cancel"'*) say "{\"id\":$prompt,\"result\":{\"stopReason\":\"cancelled\"}}" ;;
  esac
done
"#;

#[cfg(unix)]
#[test]
fn test_prompt_error_and_interrupt() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("stubborn.sh");
    std::fs::write(&script, STUBBORN_AGENT).unwrap();
    let mut commands = setup();
    commands
        .eval(&format!(
            "(set! agent-shell-show-welcome-message #f) (set! agent-shell-confirm-interrupt #f)
             (set! agent-shell-anthropic-claude-acp-command \"sh {}\") (agent-shell)",
            script.display()
        ))
        .unwrap();
    tick_until_eval(&mut commands, "agent-shell--ready");
    commands.eval("(insert \"fail\")").unwrap();
    press(&mut commands, "RET");
    tick_until(&mut commands, |t| t.contains("Error: login"));
    commands
        .eval("(goto-char (point-max)) (insert \"wait\")")
        .unwrap();
    press(&mut commands, "RET");
    press(&mut commands, "C-c C-c");
    tick_until_eval(&mut commands, "(not agent-shell--active-prompt)");
}

fn options(auth: &str, files: bool, meta: &str) -> Options {
    Options {
        auth: auth.to_string(),
        files,
        read_anywhere: false,
        meta: meta.to_string(),
    }
}

#[test]
fn test_authenticate_and_session_meta() {
    let how = options("login", true, r#"{"a":1}"#);
    let mut protocol = Protocol::with_options("/work", "", how.clone());
    let out = sent(&mut protocol);
    assert_eq!(
        out[0]["params"]["clientCapabilities"]["fs"],
        json!({"readTextFile": true, "writeTextFile": true})
    );
    receive(&mut protocol, &json!({"id": 0, "result": {}}));
    let out = sent(&mut protocol);
    assert_eq!(out[0]["method"], "authenticate");
    assert_eq!(out[0]["params"]["methodId"], "login");
    receive(&mut protocol, &json!({"id": out[0]["id"], "result": {}}));
    let out = sent(&mut protocol);
    assert_eq!(out[0]["method"], "session/new");
    assert_eq!(out[0]["params"]["_meta"], json!({"a": 1}));

    // 認証できなければ, 待っていた指示を捨てる
    let mut protocol = Protocol::with_options("/work", "", how);
    protocol.prompt("hello").unwrap();
    receive(&mut protocol, &json!({"id": 0, "result": {}}));
    let id = sent(&mut protocol).pop().unwrap()["id"].clone();
    receive(
        &mut protocol,
        &json!({"id": id, "error": {"message": "denied"}}),
    );
    assert!(sent(&mut protocol).is_empty());
    assert_eq!(events(&mut protocol), [Event::Error("denied".to_string())]);

    // session/new の失敗には, 認証の方法を添える
    let mut protocol = Protocol::new("/work", "");
    receive(
        &mut protocol,
        &json!({"id": 0, "result": {"authMethods": [{"id": "x", "name": "X login"}]}}),
    );
    receive(
        &mut protocol,
        &json!({"id": 1, "error": {"message": "auth required"}}),
    );
    assert_eq!(
        events(&mut protocol),
        [Event::Error(
            "auth required\nAuthentication methods: x (X login)".to_string()
        )]
    );
}

#[test]
fn test_steering() {
    let mut protocol = ready("");
    assert!(!protocol.steering());
    assert!(protocol.steer("more").is_err());

    let mut protocol = Protocol::new("/work", "");
    receive(
        &mut protocol,
        &json!({"id": 0, "result": {"_meta": {"steering": {"supported": true}}}}),
    );
    receive(
        &mut protocol,
        &json!({"id": 1, "result": {"sessionId": "s"}}),
    );
    assert!(protocol.steering());
    assert!(protocol.steer("early").is_err());
    protocol.prompt("go").unwrap();
    sent(&mut protocol);
    events(&mut protocol);
    for (reply, outcome) in [
        (json!({"result": {"outcome": "injected"}}), "injected"),
        (json!({"error": {"message": "no"}}), "failed"),
    ] {
        protocol.steer("more").unwrap();
        let out = sent(&mut protocol).pop().unwrap();
        assert_eq!(out["method"], "_session/steering");
        assert_eq!(out["params"]["prompt"][0]["text"], "more");
        let mut reply = reply;
        reply["id"] = out["id"].clone();
        receive(&mut protocol, &reply);
        assert_eq!(
            events(&mut protocol),
            [Event::Steered(outcome.to_string(), "more".to_string())]
        );
    }
}

#[test]
fn test_commands_and_quota() {
    let mut protocol = Protocol::new("/work", "");
    receive(
        &mut protocol,
        &json!({"id": 0, "result": {"agentCapabilities": {"quota": {}}}}),
    );
    receive(
        &mut protocol,
        &json!({"id": 1, "result": {"sessionId": "s"}}),
    );
    let request = sent(&mut protocol).pop().unwrap();
    assert_eq!(request["method"], "quota/status");
    update(
        &mut protocol,
        &json!({"sessionUpdate": "available_commands_update",
                "availableCommands": [{"name": "init", "description": "Start"}]}),
    );
    assert_eq!(protocol.commands()[0].name, "init");
    events(&mut protocol);
    let pools = json!({"pools": [
        {"poolId": "plan", "label": "Plan usage", "meters": [
            {"meterId": "five_hour", "label": "5-hour limit", "usedPercent": 5.5,
             "resetsAt": "2026-12-31T01:00:00Z"}]},
        {"poolId": "one", "label": "Extra", "meters": [{"meterId": "m", "usedPercent": 1}]},
        {"poolId": "two", "meters": [{"meterId": "a"}, {"meterId": "b", "label": "B"}]},
        {"poolId": "note", "description": "Unlimited", "meters": []},
        {"poolId": "empty", "meters": []},
    ]});
    receive(
        &mut protocol,
        &json!({"id": request["id"], "result": pools}),
    );
    assert_eq!(events(&mut protocol), [Event::Status]);
    let names: Vec<&str> = protocol.quota().iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["5-hour limit", "Extra", "two, a", "two, B", "note"]);
    assert_eq!(protocol.quota()[0].used_percent, Some(5.5));
    assert_eq!(protocol.quota()[4].description, "Unlimited");
    receive(
        &mut protocol,
        &json!({"method": "quota/status_update", "params": {"pools": []}}),
    );
    assert!(protocol.quota().is_empty());
    assert_eq!(events(&mut protocol), [Event::Status]);

    // quota/status に答えられなくても, 知らせない
    let mut protocol = Protocol::new("/work", "");
    receive(
        &mut protocol,
        &json!({"id": 0, "result": {"agentCapabilities": {"quota": {}}}}),
    );
    receive(
        &mut protocol,
        &json!({"id": 1, "result": {"sessionId": "s"}}),
    );
    let id = sent(&mut protocol).pop().unwrap()["id"].clone();
    events(&mut protocol);
    receive(
        &mut protocol,
        &json!({"id": id, "error": {"message": "no"}}),
    );
    assert!(events(&mut protocol).is_empty());
}

#[test]
fn test_file_requests() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().to_str().unwrap();
    let file = format!("{work}/a.txt");
    let mut protocol = Protocol::with_options(work, "", options("", true, ""));
    sent(&mut protocol);
    let request = |protocol: &mut Protocol, method: &str, params: Value| {
        receive(
            protocol,
            &json!({"id": 9, "method": method, "params": params}),
        );
    };
    request(
        &mut protocol,
        "fs/read_text_file",
        json!({"path": file, "line": 2, "limit": 3}),
    );
    let Some(Event::ReadFile(token, path, line, limit)) = events(&mut protocol).pop() else {
        panic!("no read request");
    };
    assert_eq!(
        (path.as_str(), line, limit),
        (file.as_str(), Some(2), Some(3))
    );
    protocol.respond_file(token, Ok("x".to_string())).unwrap();
    assert_eq!(sent(&mut protocol)[0]["result"]["content"], "x");
    assert!(protocol.respond_file(token, Ok(String::new())).is_err());

    request(
        &mut protocol,
        "fs/write_text_file",
        json!({"path": file, "content": "a\tb\n"}),
    );
    let Some(Event::WriteFile(token, _, content)) = events(&mut protocol).pop() else {
        panic!("no write request");
    };
    assert_eq!(content, "a\tb\n");
    protocol.respond_file(token, Ok(String::new())).unwrap();
    assert!(sent(&mut protocol)[0]["result"].is_null());

    request(
        &mut protocol,
        "fs/write_text_file",
        json!({"path": file, "content": ""}),
    );
    let Some(Event::WriteFile(token, ..)) = events(&mut protocol).pop() else {
        panic!("no write request");
    };
    protocol
        .respond_file(token, Err((-32002, "gone".to_string())))
        .unwrap();
    assert_eq!(sent(&mut protocol)[0]["error"]["code"], -32002);

    // ディレクトリの外は読めない (`read_anywhere` なら読める). 書くことは, いつもできない
    let outside = json!({"path": "/etc/hosts", "line": 2, "limit": 3});
    request(&mut protocol, "fs/read_text_file", outside.clone());
    assert!(events(&mut protocol).is_empty());
    assert_eq!(sent(&mut protocol)[0]["error"]["code"], -32603);
    let how = Options {
        read_anywhere: true,
        ..options("", true, "")
    };
    let mut protocol = Protocol::with_options(work, "", how);
    sent(&mut protocol);
    request(&mut protocol, "fs/read_text_file", outside);
    assert!(matches!(
        events(&mut protocol).pop(),
        Some(Event::ReadFile(..))
    ));
    request(
        &mut protocol,
        "fs/write_text_file",
        json!({"path": "/etc/hosts", "content": ""}),
    );
    assert!(events(&mut protocol).is_empty());
    assert_eq!(sent(&mut protocol)[0]["error"]["code"], -32603);
}

#[test]
fn test_inside_the_session_directory() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let work = work.to_str().unwrap();
    assert!(inside(work, &format!("{work}/new/a.txt")));
    assert!(!inside(work, "a.txt"));
    assert!(!inside(work, &format!("{work}/../a.txt")));
    assert!(!inside(work, "/etc/hosts"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path(), format!("{work}/out")).unwrap();
        std::os::unix::fs::symlink("/no/such/file", format!("{work}/broken")).unwrap();
        assert!(!inside(work, &format!("{work}/out/a.txt")));
        assert!(!inside(work, &format!("{work}/broken")));
    }
}

/// 途中の指示, ファイルの読み書き, コマンド, 利用枠を持つ偽のエージェント. 受けた行は `log` に残す.
#[cfg(unix)]
const FULL_AGENT: &str = r##"
say() { printf '%s\n' "$1"; }
while read -r line; do
  printf '%s\n' "$line" >> "$PWD/log"
  id=${line#*'"id":'}; id=${id%%,*}; id=${id%%\}*}
  case "$line" in
    *'"method":"initialize"'*) say '{"id":0,"result":{"agentCapabilities":{"quota":{}},"_meta":{"steering":{"supported":true}}}}' ;;
    *'"method":"session/new"'*)
      say '{"id":1,"result":{"sessionId":"s"}}'
      say '{"method":"session/update","params":{"update":{"sessionUpdate":"available_commands_update","availableCommands":[{"name":"review","description":"Review"}]}}}' ;;
    *'"method":"quota/status"'*) say '{"id":'"$id"',"result":{"pools":[{"poolId":"plan","meters":[{"meterId":"five_hour","label":"5-hour limit","usedPercent":25,"resetsAt":"2026-12-31T01:00:00Z"},{"meterId":"week","label":"Weekly limit","usedPercent":70,"resetsAt":"bad"}]},{"poolId":"note","description":"Unlimited","meters":[]}]}}' ;;
    *'"method":"_session/steering"'*)
      case "$line" in
        *'"text":"inj"'*) say '{"id":'"$id"',"result":{"outcome":"injected"}}' ;;
        *'"text":"req"'*) say '{"id":'"$id"',"result":{"outcome":"promptRequired"}}' ;;
        *) say '{"id":'"$id"',"error":{"message":"no"}}' ;;
      esac ;;
    *'"method":"session/cancel"'*) say '{"id":'"$turn"',"result":{"stopReason":"cancelled"}}' ;;
    *'"method":"session/prompt"'*)
      turn=$id
      case "$line" in
        *'"text":"files"'*)
          say '{"id":60,"method":"fs/read_text_file","params":{"path":"'"$PWD"'/a.txt","line":2,"limit":1}}'
          say '{"id":61,"method":"fs/read_text_file","params":{"path":"'"$PWD"'/none"}}'
          say '{"id":62,"method":"fs/write_text_file","params":{"path":"'"$PWD"'/sub/new.txt","content":"made\n"}}'
          say '{"id":63,"method":"fs/write_text_file","params":{"path":"'"$PWD"'/a.txt/x","content":""}}'
          say '{"id":'"$turn"',"result":{"stopReason":"end_turn"}}' ;;
        *'"text":"md"'*)
          say '{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"# Head\nUse `ls` and **bold** [doc](http://x)\n```sh\necho\n"}}}}'
          say '{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"```\n"}}}}'
          say '{"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"e","title":"Edit","kind":"edit","status":"completed","content":[{"type":"diff","path":"a.txt","oldText":"one","newText":"two"}]}}}'
          say '{"id":'"$turn"',"result":{"stopReason":"end_turn"}}' ;;
        *'"text":"wait'*) ;;
        *) say '{"id":'"$turn"',"result":{"stopReason":"end_turn"}}' ;;
      esac ;;
  esac
done
"##;

#[cfg(unix)]
fn full(dir: &std::path::Path) -> CommandLoop<Ui> {
    let script = dir.join("full.sh");
    std::fs::write(&script, FULL_AGENT).unwrap();
    std::fs::create_dir(dir.join(".git")).unwrap();
    std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    let mut commands = setup();
    eval(
        &mut commands,
        &format!(
            "(set! agent-shell-anthropic-claude-acp-command \"sh {}\")
             (set! agent-shell-show-welcome-message #f)
             (find-file \"{}/a.txt\")",
            script.display(),
            dir.display()
        ),
    );
    commands
}

#[cfg(unix)]
fn eval(commands: &mut CommandLoop<Ui>, form: &str) -> String {
    commands
        .eval(form)
        .unwrap_or_else(|e| panic!("{form}: {e}"))
}

/// 入力を打って, `key` を押す.
#[cfg(unix)]
fn submit(commands: &mut CommandLoop<Ui>, input: &str, key: &str) {
    eval(
        commands,
        &format!("(goto-char (point-max)) (insert \"{input}\")"),
    );
    press(commands, key);
}

#[cfg(unix)]
#[test]
fn test_help_clear_and_steering() {
    let dir = tempfile::tempdir().unwrap();
    let mut commands = full(dir.path());
    eval(&mut commands, "(agent-shell)");
    tick_until_eval(&mut commands, "agent-shell--ready");

    submit(&mut commands, "help", "RET");
    let shown = text(&commands);
    assert!(
        shown.contains("Commands: help, clear.")
            && shown.contains("  RET       agent-shell-submit"),
        "{shown}"
    );
    submit(&mut commands, "clear", "RET");
    assert_eq!(text(&commands), "Claude> ");

    // 動いていないときの M-RET は, RET と同じ
    submit(&mut commands, "hi", "M-RET");
    tick_until_eval(&mut commands, "(not (acp--busy-p))");
    submit(&mut commands, "wait", "RET");
    submit(&mut commands, "inj", "M-RET");
    tick_until(&mut commands, |t| t.contains("Claude> inj\n\n"));
    submit(&mut commands, "req", "M-RET");
    for _ in 0..500 {
        eval(&mut commands, "(agent-shell-tick)");
        if message(&commands).contains("queued  req") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(message(&commands).contains("queued  req"));
    // 断られたら, 知らせて割り込む
    eval(&mut commands, "(set! agent-shell-confirm-interrupt #f)");
    answer(&commands, &["n"]);
    submit(&mut commands, "no", "M-RET");
    let shown = tick_until(&mut commands, |t| t.contains("Cancelled"));
    assert!(shown.contains("Note: Steered prompt declined."), "{shown}");
}

#[cfg(unix)]
#[test]
fn test_files_quota_and_busy_indicator() {
    let dir = tempfile::tempdir().unwrap();
    let mut commands = full(dir.path());
    // 保存していない内容を読ませる
    eval(&mut commands, "(goto-char (point-max)) (insert \"four\")");
    eval(&mut commands, "(agent-shell)");
    tick_until_eval(&mut commands, "agent-shell--ready");
    tick_until_eval(&mut commands, "(pair? (acp--quota))");
    let mode = mode_line(&commands);
    assert!(mode.contains("Weekly limit 70%"), "{mode}");
    eval(&mut commands, "(agent-shell-show-usage)");
    let shown = message(&commands);
    assert!(
        shown.contains("5-hour limit  25.0% ██░░░░░░  resets ")
            && shown.contains("Weekly limit  70.0% ██████░░\n")
            && shown.contains("note  Unlimited"),
        "{shown}"
    );

    submit(&mut commands, "files", "RET");
    let log = dir.path().join("log");
    let written = |needle: &str| std::fs::read_to_string(&log).unwrap().contains(needle);
    for _ in 0..500 {
        eval(&mut commands, "(agent-shell-tick)");
        if written("\"id\":63") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let lines = std::fs::read_to_string(&log).unwrap();
    assert!(lines.contains(r#""content":"two""#), "{lines}");
    assert!(lines.contains("-32002"), "{lines}");
    assert!(
        lines.contains(r#""id":63,"jsonrpc":"2.0""#) || lines.contains("-32603"),
        "{lines}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("sub/new.txt")).unwrap(),
        "made\n"
    );

    // 待ちの表示は, 動いている間だけ
    submit(&mut commands, "wait", "RET");
    tick_until_eval(&mut commands, "(number? agent-shell--busy-frame)");
    for frames in ["'circle", "'wave", "'dots-block", "'dots-round", "'(\"*\")"] {
        eval(
            &mut commands,
            &format!(
                "(set! agent-shell-busy-indicator-frames {frames}) (agent-shell--update-mode-line)"
            ),
        );
    }
    assert!(mode_line(&commands).ends_with('*'));
    eval(
        &mut commands,
        "(set! agent-shell-confirm-interrupt #f) (agent-shell-interrupt)",
    );
    tick_until(&mut commands, |t| t.contains("Cancelled"));
    tick_until_eval(&mut commands, "(not agent-shell--busy-frame)");
}

#[cfg(unix)]
#[test]
fn test_markdown_diff_viewport_and_compose() {
    let dir = tempfile::tempdir().unwrap();
    let mut commands = full(dir.path());
    eval(&mut commands, "(agent-shell)");
    let shell = name(&commands);
    tick_until_eval(&mut commands, "agent-shell--ready");
    submit(&mut commands, "md", "RET");
    let shown = tick_until(&mut commands, |t| t.contains("▶ Edited a file"));
    assert!(
        shown.contains("Head\nUse ls and bold doc (http://x)\necho\n\n"),
        "{shown}"
    );
    eval(
        &mut commands,
        "(goto-char 1) (search-forward \"▶ Edited\") (beginning-of-line)",
    );
    press(&mut commands, "RET");
    eval(&mut commands, "(search-forward \"▶ ✓\")");
    press(&mut commands, "RET");
    assert!(
        text(&commands).contains("-one\n  +two"),
        "{}",
        text(&commands)
    );
    eval(&mut commands, "(set! agent-shell-render-markdown #f)");
    assert_eq!(
        eval(&mut commands, "(car (agent-shell--markdown \"# a\"))"),
        "\"# a\""
    );

    submit(&mut commands, "second", "RET");
    tick_until_eval(&mut commands, "(not (acp--busy-p))");
    eval(&mut commands, "(agent-shell-viewport)");
    assert_eq!(name(&commands), "*agent-shell viewport*");
    assert_eq!(text(&commands), "Claude> second\n");
    press(&mut commands, "p");
    assert!(text(&commands).starts_with("Claude> md\n"));
    press(&mut commands, "n");
    assert_eq!(text(&commands), "Claude> second\n");
    press(&mut commands, "r");
    assert_eq!(name(&commands), "*agent-shell compose*");
    press(&mut commands, "C-c C-k");
    eval(
        &mut commands,
        &format!("(switch-to-buffer \"{shell}\") (agent-shell-viewport)"),
    );
    press(&mut commands, "q");
    assert_eq!(name(&commands), shell);

    eval(&mut commands, "(agent-shell-prompt-compose)");
    press(&mut commands, "C-c C-c");
    assert_eq!(message(&commands), "No prompt given");
    eval(&mut commands, "(insert \"composed\")");
    press(&mut commands, "C-c C-c");
    assert_eq!(name(&commands), shell);
    tick_until(&mut commands, |t| t.contains("Claude> composed\n\n"));
}

#[cfg(unix)]
#[test]
fn test_completion_and_send_dwim() {
    let dir = tempfile::tempdir().unwrap();
    let mut commands = full(dir.path());
    eval(&mut commands, "(agent-shell)");
    let shell = name(&commands);
    tick_until_eval(&mut commands, "agent-shell--ready");
    tick_until_eval(&mut commands, "(pair? (acp--commands))");
    submit(&mut commands, "/rev", "TAB");
    assert!(
        text(&commands).ends_with("Claude> /review"),
        "{}",
        text(&commands)
    );
    // `.git` が壊れていて git が使えないときは, ディレクトリの一覧
    eval(&mut commands, "(agent-shell--clear-input)");
    submit(&mut commands, "see @a.t", "TAB");
    assert!(
        text(&commands).ends_with("see @a.txt"),
        "{}",
        text(&commands)
    );
    eval(&mut commands, "(agent-shell--clear-input)");

    eval(
        &mut commands,
        "(find-file \"a.txt\") (goto-char 1) (agent-shell-send-dwim)",
    );
    assert!(text(&commands).contains("a.txt:1\n\n```\none\n```\n"));
    eval(
        &mut commands,
        &format!(
            "(get-buffer-create \"*grep*\") (switch-to-buffer \"*grep*\")
             (insert \"{}/a.txt:2: boom\")
             (compile--set-source \"*grep*\" \"/\" 1 (point-max))
             (goto-char 1) (agent-shell-send-dwim)",
            dir.path().display()
        ),
    );
    assert_eq!(name(&commands), shell);
    let shown = text(&commands);
    assert!(
        shown.contains("a.txt:2\n\nError: ") && shown.contains("\n```\ntwo\n```\n"),
        "{shown}"
    );
}

#[cfg(unix)]
#[test]
fn test_several_shells_and_agents() {
    let dir = tempfile::tempdir().unwrap();
    let mut commands = full(dir.path());
    let script = dir.path().join("full.sh");
    eval(&mut commands, "(agent-shell)");
    let first = name(&commands);
    tick_until_eval(&mut commands, "agent-shell--ready");
    submit(&mut commands, "one", "RET");
    tick_until_eval(&mut commands, "(not (acp--busy-p))");
    eval(
        &mut commands,
        &format!(
            "(set! agent-shell-google-gemini-acp-command \"sh {}\")
             (set! agent-shell-google-authentication \"\")
             (agent-shell-google-start-gemini)",
            script.display()
        ),
    );
    let second = name(&commands);
    assert!(second.starts_with("Gemini @ "), "{second}");
    assert_eq!(text(&commands), "Gemini> ");
    // モード行には, シェルごとにエージェントの名前が出る
    assert_eq!(
        eval(&mut commands, "(list (major-mode-name) (mode-name))"),
        "(agent-shell-mode \"Gemini\")"
    );
    assert_eq!(
        eval(
            &mut commands,
            &format!("(with-current-buffer \"{first}\" (mode-name))")
        ),
        "\"Claude\""
    );
    tick_until_eval(&mut commands, "agent-shell--ready");
    // そのシェルの中では, そのシェルを使う
    eval(&mut commands, "(agent-shell)");
    assert_eq!(name(&commands), second);
    eval(&mut commands, &format!("(switch-to-buffer \"{first}\")"));
    submit(&mut commands, "again", "RET");
    tick_until_eval(&mut commands, "(not (acp--busy-p))");
    assert!(text(&commands).contains("Claude> one\n\nClaude> again\n\n"));

    answer(&commands, &["Claude"]);
    eval(&mut commands, "(agent-shell-new-shell)");
    assert_eq!(name(&commands), format!("{first}<2>"));
    eval(&mut commands, "(agent-shell-anthropic-start-claude-code)");
    assert_eq!(name(&commands), format!("{first}<3>"));
    // 閉じたシェルは忘れて, そのエージェントを止める
    eval(
        &mut commands,
        &format!("(kill-buffer \"{second}\") (agent-shell-tick)"),
    );
    assert_eq!(eval(&mut commands, "(length agent-shell--states)"), "3");
    assert_eq!(
        eval(&mut commands, &format!("(acp--running-p \"{second}\")")),
        "#f"
    );
}

#[test]
fn test_unknown_requests_are_refused() {
    let mut protocol = ready("");
    receive(
        &mut protocol,
        &json!({"id": 7, "method": "terminal/create"}),
    );
    let out = sent(&mut protocol);
    assert_eq!(out[0]["id"], 7);
    assert_eq!(out[0]["error"]["code"], -32601);
}

#[test]
fn test_stop_without_a_buffer_name() {
    let commands = setup();
    commands.eval("(acp--stop)").unwrap();
    assert_eq!(commands.eval("(acp--running-p)").unwrap(), "#f");
    // 文字列でない引数は, 今のバッファにする
    assert_eq!(commands.eval("(acp--running-p #f)").unwrap(), "#f");
}

#[cfg(unix)]
#[test]
fn test_send_to_the_agent_in_a_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "one\n").unwrap();
    let mut commands = setup();
    let send = format!(
        "(find-file \"{}\") (agent-terminal-send-file)",
        file.display()
    );
    // 端末の画面では, M-x term が要る
    let outside = commands.eval(&format!("(set! project-tree-in-window #t) {send}"));
    assert!(outside.unwrap_err().contains("M-x term"));
    // 画面のアプリでは, 下のターミナルに頼む
    let outside = commands.eval("(set! project-tree-in-window #f) (agent-terminal-send-file)");
    assert!(outside.unwrap_err().contains("terminal-send"));
    assert!(commands
        .eval("(get-buffer-create \"x\") (switch-to-buffer \"x\") (agent-terminal-send-file)")
        .is_err());

    // M-x term が動いていれば, そこへ, 貼り付けとして送る
    let script = dir.path().join("echo.sh");
    std::fs::write(&script, "#!/bin/sh\nexec cat -v\n").unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    eval(&mut commands, &format!("(term \"{}\")", script.display()));
    eval(
        &mut commands,
        &format!(
            "(find-file \"{}\") (agent-terminal-send-dwim)",
            file.display()
        ),
    );
    assert_eq!(message(&commands), "Sent to *terminal*");
    eval(&mut commands, "(switch-to-buffer \"*terminal*\")");
    for _ in 0..500 {
        eval(&mut commands, "(shell-tick)");
        if text(&commands).contains("a.txt:1") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let shown = text(&commands);
    assert!(
        shown.contains("^[[200~") && shown.contains("a.txt:1"),
        "{shown}"
    );
}

#[cfg(unix)]
#[test]
fn test_renaming_the_shell_keeps_the_agent() {
    let dir = tempfile::tempdir().unwrap();
    let mut commands = full(dir.path());
    eval(
        &mut commands,
        "(set! agent-shell-file-system-access 'read-anywhere)",
    );
    eval(&mut commands, "(agent-shell)");
    tick_until_eval(&mut commands, "agent-shell--ready");
    eval(&mut commands, "(rename-buffer \"renamed\")");
    eval(&mut commands, "(agent-shell-tick)");
    assert_eq!(eval(&mut commands, "(acp--running-p)"), "#t");
    // 新しい名前のバッファで, 続けて使える
    submit(&mut commands, "wait", "RET");
    tick_until_eval(&mut commands, "(acp--busy-p)");
    // ほかのバッファの名前を変えても, 変わらない
    eval(
        &mut commands,
        "(with-current-buffer (get-buffer-create \"other\") (rename-buffer \"another\"))",
    );
    assert_eq!(eval(&mut commands, "agent-shell--buffer"), "\"renamed\"");
}
