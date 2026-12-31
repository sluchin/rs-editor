//! `M-x agent-shell` の, Agent Client Protocol (ACP) のクライアント. エージェントを子プロセスで動かし,
//! 標準入出力の JSON-RPC 2.0 (1 行に 1 つ) でやり取りする. 受けた行は溜めておき, エディタのスレッドが取り出す.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use rseditor_scheme::sync::LockExt;
use serde_json::{json, Value as Json};

use crate::server::Wake;

const INITIALIZE: u64 = 0;
const NEW_SESSION: u64 = 1;
const SET_MODE: u64 = 2;
/// この番号から後は, プロンプトとモードの切り替えに使う.
const FIRST_FREE: u64 = 3;

/// 覚えておく標準エラー出力の大きさ (終了の理由に出す).
const STDERR_TAIL: usize = 2000;

/// ツールの呼び出しが書き換える内容.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub path: String,
    pub old: String,
    pub new: String,
}

/// ツールの呼び出し.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tool {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    /// `rawInput` の `command` と `description`.
    pub command: String,
    pub description: String,
    /// 中身の文章.
    pub output: String,
    pub diffs: Vec<Diff>,
}

/// モード.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mode {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// 設定の項目の値.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub name: String,
    pub description: String,
    /// 値のまとまりの名前.
    pub group: String,
}

/// セッションの設定の項目 (モデル, 思考の深さ, モードなど).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigOption {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub kind: String,
    pub current: String,
    pub choices: Vec<Choice>,
    /// 旧形式の `models` から作ったもの (`session/set_model` で切り替える).
    pub legacy: bool,
}

/// コンテキストの使用量と費用.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub used: Option<f64>,
    pub size: Option<f64>,
    pub cost: Option<f64>,
    pub currency: String,
}

/// エディタに知らせる出来事.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// セッションができた (今のモード).
    Ready(String),
    Message(String),
    Thought(String),
    /// ツールの呼び出しと, その更新.
    Tool(Tool),
    /// 許可の問い. 選択肢は (種類, 名前).
    Permission(Tool, Vec<(String, String)>),
    /// 計画の (状態, 内容).
    Plan(Vec<(String, String)>),
    Mode(String),
    /// 設定の項目か, 使用量が変わった.
    Status,
    /// 頼んだ切り替えができた.
    Changed,
    /// 頼んだ切り替えに失敗した (理由).
    Failed(String),
    /// 応答が終わった (理由).
    Done(String),
    Error(String),
    /// エージェントの標準エラー出力.
    Log(String),
    /// エージェントが終了した (標準エラー出力の終わり).
    Exit(String),
    /// `fs/read_text_file` の頼み (返事の番号, パス, 始めの行, 行の数).
    ReadFile(u64, String, Option<u64>, Option<u64>),
    /// `fs/write_text_file` の頼み (返事の番号, パス, 中身).
    WriteFile(u64, String, String),
    /// 応答の途中に足した指示の結果 (`injected`, `promptRequired` など. 失敗は `failed`) と, 指示.
    Steered(String, String),
}

/// エージェントのコマンド (`/名前`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: String,
    pub description: String,
}

/// 契約の利用枠の 1 行.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meter {
    pub name: String,
    pub used_percent: Option<f64>,
    /// 元に戻る時刻 (RFC 3339).
    pub resets_at: String,
    /// `ok`, `warning`, `exceeded` など.
    pub status: String,
    pub description: String,
}

/// セッションの始め方.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// `authenticate` の方法の番号 (空なら, 認証しない).
    pub auth: String,
    /// `fs/read_text_file` と `fs/write_text_file` を受けるか.
    pub files: bool,
    /// `fs/read_text_file` で, セッションのディレクトリの外も読ませるか.
    pub read_anywhere: bool,
    /// `session/new` の `_meta` (JSON. 空なら, 送らない).
    pub meta: String,
}

/// 端末の制御の文字は, 表示しない.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

fn field(value: &Json, key: &str) -> String {
    value
        .get(key)
        .and_then(Json::as_str)
        .map_or_else(String::new, clean)
}

fn items<'a>(value: &'a Json, key: &str) -> &'a [Json] {
    value
        .get(key)
        .and_then(Json::as_array)
        .map_or(&[], Vec::as_slice)
}

/// ツールの呼び出しの, 知らされた項目を `tool` に重ねます.
fn merge(tool: &mut Tool, update: &Json) {
    for (key, target) in [
        ("title", &mut tool.title),
        ("kind", &mut tool.kind),
        ("status", &mut tool.status),
    ] {
        let value = field(update, key);
        if !value.is_empty() {
            *target = value;
        }
    }
    let input = update.get("rawInput").unwrap_or(&Json::Null);
    for (key, target) in [
        ("command", &mut tool.command),
        ("description", &mut tool.description),
    ] {
        let value = field(input, key);
        if !value.is_empty() {
            *target = value;
        }
    }
    let output: Vec<String> = items(update, "content")
        .iter()
        .filter_map(|content| content.get("content"))
        .map(|content| field(content, "text"))
        .filter(|text| !text.is_empty())
        .collect();
    if !output.is_empty() {
        tool.output = output.join("\n\n");
    }
    let diffs: Vec<Diff> = items(update, "content")
        .iter()
        .filter(|content| field(content, "type") == "diff")
        .map(|content| Diff {
            path: field(content, "path"),
            old: field(content, "oldText"),
            new: field(content, "newText"),
        })
        .collect();
    if !diffs.is_empty() {
        tool.diffs = diffs;
    }
}

fn config_option(option: &Json) -> ConfigOption {
    let choice = |value: &Json, group: &str| Choice {
        value: field(value, "value"),
        name: field(value, "name"),
        description: field(value, "description"),
        group: group.to_string(),
    };
    let mut choices = Vec::new();
    for entry in items(option, "options") {
        if entry.get("group").is_some() {
            let group = field(entry, "name");
            choices.extend(items(entry, "options").iter().map(|v| choice(v, &group)));
        } else {
            choices.push(choice(entry, ""));
        }
    }
    ConfigOption {
        id: field(option, "id"),
        name: field(option, "name"),
        description: field(option, "description"),
        category: field(option, "category"),
        kind: field(option, "type"),
        current: field(option, "currentValue"),
        choices,
        legacy: false,
    }
}

/// `session/new` の旧形式の `models` を, 設定の項目にします.
fn legacy_models(models: &Json) -> Option<ConfigOption> {
    let choices: Vec<Choice> = items(models, "availableModels")
        .iter()
        .map(|model| Choice {
            value: field(model, "modelId"),
            name: field(model, "name"),
            description: field(model, "description"),
            group: String::new(),
        })
        .collect();
    (!choices.is_empty()).then(|| ConfigOption {
        id: "model".to_string(),
        name: "Model".to_string(),
        category: "model".to_string(),
        kind: "select".to_string(),
        current: field(models, "currentModelId"),
        choices,
        legacy: true,
        ..ConfigOption::default()
    })
}

/// 応答を待っている切り替え.
#[derive(Debug)]
enum Switch {
    Mode(String),
    /// (項目, 値).
    Option(String, String),
}

/// 答えを待っている許可の問い.
#[derive(Debug)]
struct Ask {
    id: Json,
    tool: Tool,
    /// (種類, 名前, 番号).
    options: Vec<(String, String, String)>,
}

impl Ask {
    fn event(&self) -> Event {
        let options = self
            .options
            .iter()
            .map(|(kind, name, _)| (kind.clone(), name.clone()))
            .collect();
        Event::Permission(self.tool.clone(), options)
    }
}

/// プロトコルの状態. 入出力は持たない: 送る行は `out` に, 出来事は `events` に溜める.
#[derive(Debug)]
pub struct Protocol {
    directory: String,
    /// 使いたいモード.
    mode: String,
    current_mode: String,
    modes: Vec<Mode>,
    options: Vec<ConfigOption>,
    models: Option<ConfigOption>,
    usage: Usage,
    session: Option<String>,
    ready: bool,
    /// 応答を待っているプロンプトの番号.
    prompt: Option<u64>,
    /// セッションができる前に頼まれたプロンプト.
    queued: Option<String>,
    next_id: u64,
    /// 切り替えの番号と, 切り替え先.
    switching: HashMap<u64, Switch>,
    tools: HashMap<String, Tool>,
    asks: VecDeque<Ask>,
    how: Options,
    /// 応答を待っている `authenticate` の番号.
    authenticating: Option<u64>,
    /// `authenticate` の方法 (番号と名前).
    auth_methods: Vec<(String, String)>,
    /// 応答の途中に指示を足せるか.
    steering: bool,
    /// 応答を待っている, 足した指示 (番号と指示).
    steers: HashMap<u64, String>,
    commands: Vec<SlashCommand>,
    quota: Vec<Meter>,
    /// エージェントが `quota/status` に答えるか.
    has_quota: bool,
    /// 応答を待っている `quota/status` の番号.
    quota_request: Option<u64>,
    /// 返事を待たせているファイルの頼み (こちらの番号, 頼みの番号, 読みか).
    files: HashMap<u64, (Json, bool)>,
    pub out: Vec<String>,
    pub events: Vec<Event>,
}

/// 利用枠の知らせ (`quota/status_update`) を, 行にします.
fn meters(params: &Json) -> Vec<Meter> {
    let mut meters = Vec::new();
    for pool in items(params, "pools") {
        let label = |value: &Json, id: &str| {
            let label = field(value, "label");
            if label.is_empty() {
                field(value, id)
            } else {
                label
            }
        };
        let rows = items(pool, "meters");
        if rows.is_empty() {
            let description = field(pool, "description");
            if !description.is_empty() {
                meters.push(Meter {
                    name: label(pool, "poolId"),
                    description,
                    ..Meter::default()
                });
            }
        }
        for meter in rows {
            let name = if field(pool, "poolId") == "plan" {
                label(meter, "meterId")
            } else if rows.len() == 1 {
                label(pool, "poolId")
            } else {
                format!("{}, {}", label(pool, "poolId"), label(meter, "meterId"))
            };
            meters.push(Meter {
                name,
                used_percent: meter.get("usedPercent").and_then(Json::as_f64),
                resets_at: field(meter, "resetsAt"),
                status: field(meter, "status"),
                description: String::new(),
            });
        }
    }
    meters
}

/// `path` が `directory` の中か (リンクをたどった先で比べる. まだ無いファイルは, ある親で比べる).
#[must_use]
pub fn inside(directory: &str, path: &str) -> bool {
    let path = Path::new(path);
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    let real = |path: &Path| {
        path.ancestors()
            .find_map(|a| a.canonicalize().ok().map(|c| (a.to_path_buf(), c)))
            .map(|(a, c)| c.join(path.strip_prefix(a).unwrap_or(Path::new(""))))
    };
    // 壊れたリンクは, 先が分からない
    let dangling = path.symlink_metadata().is_ok() && path.canonicalize().is_err();
    real(Path::new(directory))
        .zip(real(path))
        .is_some_and(|(directory, path)| !dangling && path.starts_with(directory))
}

impl Protocol {
    /// `directory` のセッションを始めます. `mode` があれば, そのモードに切り替えます.
    #[must_use]
    pub fn new(directory: &str, mode: &str) -> Self {
        Self::with_options(directory, mode, Options::default())
    }

    /// [`Protocol::new`] と同じです. 認証やファイルの扱いを指定できます.
    #[must_use]
    pub fn with_options(directory: &str, mode: &str, how: Options) -> Self {
        let capabilities = if how.files {
            json!({"fs": {"readTextFile": true, "writeTextFile": true}})
        } else {
            json!({})
        };
        let mut protocol = Self {
            directory: directory.to_string(),
            mode: mode.to_string(),
            current_mode: String::new(),
            modes: Vec::new(),
            options: Vec::new(),
            models: None,
            usage: Usage::default(),
            session: None,
            ready: false,
            prompt: None,
            queued: None,
            next_id: FIRST_FREE,
            switching: HashMap::new(),
            tools: HashMap::new(),
            asks: VecDeque::new(),
            how,
            authenticating: None,
            auth_methods: Vec::new(),
            steering: false,
            steers: HashMap::new(),
            commands: Vec::new(),
            quota: Vec::new(),
            has_quota: false,
            quota_request: None,
            files: HashMap::new(),
            out: Vec::new(),
            events: Vec::new(),
        };
        protocol.request(
            INITIALIZE,
            "initialize",
            &json!({
                "protocolVersion": 1,
                "clientCapabilities": capabilities,
                "clientInfo": {"name": "rseditor", "version": env!("CARGO_PKG_VERSION")},
            }),
        );
        protocol
    }

    fn send(&mut self, message: &Json) {
        self.out.push(message.to_string());
    }

    fn request(&mut self, id: u64, method: &str, params: &Json) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
    }

    /// モードの一覧.
    #[must_use]
    pub fn modes(&self) -> &[Mode] {
        &self.modes
    }

    /// 設定の項目. モデルの項目が無ければ, 旧形式の `models` を足します.
    #[must_use]
    pub fn options(&self) -> Vec<ConfigOption> {
        let mut options = self.options.clone();
        if !options.iter().any(|o| o.category == "model") {
            options.extend(self.models.clone());
        }
        options
    }

    /// 使用量.
    #[must_use]
    pub fn usage(&self) -> &Usage {
        &self.usage
    }

    /// エージェントのコマンド.
    #[must_use]
    pub fn commands(&self) -> &[SlashCommand] {
        &self.commands
    }

    /// 契約の利用枠 (知らされていなければ空).
    #[must_use]
    pub fn quota(&self) -> &[Meter] {
        &self.quota
    }

    /// 応答の途中に指示を足せるか.
    #[must_use]
    pub fn steering(&self) -> bool {
        self.steering
    }

    /// 動いている応答に, 指示を足します (`_session/steering`). 結果は [`Event::Steered`].
    ///
    /// # Errors
    ///
    /// エージェントが対応していないか, 応答が動いていないとき.
    pub fn steer(&mut self, text: &str) -> Result<(), String> {
        if !self.steering {
            return Err("This agent does not support steering".to_string());
        }
        if self.prompt.is_none() {
            return Err("No turn is running".to_string());
        }
        let id = self.take_id();
        self.steers.insert(id, text.to_string());
        let params = json!({
            "sessionId": self.session,
            "prompt": [{"type": "text", "text": text}],
            "_meta": {"steering": {"idleBehavior": "promptRequired"}},
        });
        self.request(id, "_session/steering", &params);
        Ok(())
    }

    /// ファイルの頼み `token` に返事をします. 読みは中身を, 書きは空の文字列を返す.
    ///
    /// # Errors
    ///
    /// その番号の頼みが無いとき.
    pub fn respond_file(
        &mut self,
        token: u64,
        result: Result<String, (i64, String)>,
    ) -> Result<(), String> {
        let (id, read) = self
            .files
            .remove(&token)
            .ok_or("No such file request is waiting")?;
        let message = match result {
            Ok(content) if read => {
                json!({"jsonrpc": "2.0", "id": id, "result": {"content": content}})
            }
            Ok(_) => json!({"jsonrpc": "2.0", "id": id, "result": null}),
            Err((code, message)) => {
                let error = json!({"code": code, "message": message});
                json!({"jsonrpc": "2.0", "id": id, "error": error})
            }
        };
        self.send(&message);
        Ok(())
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn new_session(&mut self) {
        let mut params = json!({"cwd": self.directory, "mcpServers": []});
        if let Ok(meta) = serde_json::from_str::<Json>(&self.how.meta) {
            params["_meta"] = meta;
        }
        self.request(NEW_SESSION, "session/new", &params);
    }

    /// エージェントからの, ファイルの頼み.
    fn file_request(&mut self, id: Json, method: &str, params: &Json) {
        let read = method == "fs/read_text_file";
        let path = field(params, "path");
        let anywhere = read && self.how.read_anywhere;
        if !self.how.files || (!anywhere && !inside(&self.directory, &path)) {
            let (code, message) = if self.how.files {
                (-32603, format!("Not inside the session directory: {path}"))
            } else {
                (-32601, format!("Unsupported: {method}"))
            };
            let error = json!({"code": code, "message": message});
            self.send(&json!({"jsonrpc": "2.0", "id": id, "error": error}));
            return;
        }
        let token = self.take_id();
        self.files.insert(token, (id, read));
        let number = |key| params.get(key).and_then(Json::as_u64);
        self.events.push(if read {
            Event::ReadFile(token, path, number("line"), number("limit"))
        } else {
            // 中身は, 制御の文字も含めて, そのまま書く
            let content = params.get("content").and_then(Json::as_str).unwrap_or("");
            Event::WriteFile(token, path, content.to_string())
        });
    }

    /// 応答を待っているか.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.prompt.is_some() || self.queued.is_some()
    }

    /// プロンプトを送ります.
    ///
    /// # Errors
    ///
    /// 前の応答が終わっていないとき.
    pub fn prompt(&mut self, text: &str) -> Result<(), String> {
        if self.busy() {
            return Err("The agent is still working".to_string());
        }
        if self.ready {
            self.send_prompt(text);
        } else {
            self.queued = Some(text.to_string());
        }
        Ok(())
    }

    fn send_prompt(&mut self, text: &str) {
        let id = self.next_id;
        self.next_id += 1;
        self.prompt = Some(id);
        let params = json!({
            "sessionId": self.session,
            "prompt": [{"type": "text", "text": text}],
        });
        self.request(id, "session/prompt", &params);
    }

    /// 応答を中断します. 待っている許可の問いには, `cancelled` を返します.
    pub fn cancel(&mut self) {
        if self.queued.take().is_some() {
            self.events.push(Event::Done("cancelled".to_string()));
        }
        while let Some(ask) = self.asks.pop_front() {
            let result = json!({"outcome": {"outcome": "cancelled"}});
            self.send(&json!({"jsonrpc": "2.0", "id": ask.id, "result": result}));
        }
        if self.prompt.is_some() {
            let params = json!({"sessionId": self.session});
            self.send(&json!({"jsonrpc": "2.0", "method": "session/cancel", "params": params}));
        }
    }

    /// 一番古い許可の問いに, `kind` の選択肢で答えます.
    ///
    /// # Errors
    ///
    /// 問いか, その種類の選択肢が無いとき.
    pub fn answer(&mut self, kind: &str) -> Result<(), String> {
        let ask = self.asks.front().ok_or("No permission is being asked")?;
        let option = ask
            .options
            .iter()
            .find(|(k, _, _)| k == kind)
            .map(|(_, _, id)| id.clone())
            .ok_or_else(|| format!("The agent does not offer {kind}"))?;
        let result = json!({"outcome": {"outcome": "selected", "optionId": option}});
        let message = json!({"jsonrpc": "2.0", "id": ask.id, "result": result});
        self.send(&message);
        self.asks.pop_front();
        if let Some(next) = self.asks.front() {
            let event = next.event();
            self.events.push(event);
        }
        Ok(())
    }

    /// モードを切り替えます.
    ///
    /// # Errors
    ///
    /// セッションが無いか, そのモードが無いとき.
    pub fn set_mode(&mut self, mode: &str) -> Result<(), String> {
        if !self.ready || !self.modes.iter().any(|m| m.id == mode) {
            return Err(format!("No such mode: {mode}"));
        }
        let id = self.next_id;
        self.next_id += 1;
        self.switching.insert(id, Switch::Mode(mode.to_string()));
        let params = json!({"sessionId": self.session, "modeId": mode});
        self.request(id, "session/set_mode", &params);
        Ok(())
    }

    /// 設定の項目 `option` を `value` にします.
    ///
    /// # Errors
    ///
    /// セッションが無いか, その項目が無いとき.
    pub fn set_option(&mut self, option: &str, value: &str) -> Result<(), String> {
        let legacy = self
            .options()
            .iter()
            .find(|o| o.id == option)
            .filter(|_| self.ready)
            .map(|o| o.legacy)
            .ok_or_else(|| format!("No such option: {option}"))?;
        let id = self.next_id;
        self.next_id += 1;
        let switch = Switch::Option(option.to_string(), value.to_string());
        self.switching.insert(id, switch);
        if legacy {
            let params = json!({"sessionId": self.session, "modelId": value});
            self.request(id, "session/set_model", &params);
        } else {
            let params = json!({"sessionId": self.session, "configId": option, "value": value});
            self.request(id, "session/set_config_option", &params);
        }
        Ok(())
    }

    /// 設定の項目を覚えます. モードの項目があれば, 今のモードもそこから取ります.
    fn save_options(&mut self, result: &Json) {
        self.options = items(result, "configOptions")
            .iter()
            .map(config_option)
            .collect();
        if let Some(mode) = self.options.iter().find(|o| o.category == "mode") {
            self.current_mode.clone_from(&mode.current);
        }
    }

    /// 切り替えができたときに, 覚えている値を直します.
    fn switched(&mut self, switch: Switch, result: &Json) {
        match switch {
            Switch::Mode(mode) => {
                self.current_mode.clone_from(&mode);
                self.events.push(Event::Mode(mode));
            }
            Switch::Option(id, value) => {
                if result.get("configOptions").is_some() {
                    self.save_options(result);
                } else if let Some(option) = self
                    .options
                    .iter_mut()
                    .chain(self.models.as_mut())
                    .find(|o| o.id == id)
                {
                    option.current = value;
                }
                self.events.push(Event::Changed);
            }
        }
    }

    /// エージェントから受けた 1 行を読みます.
    pub fn receive(&mut self, line: &str) {
        let Ok(message) = serde_json::from_str::<Json>(line) else {
            // JSON でない行 (起動のときの表示など)
            self.events.push(Event::Log(clean(line) + "\n"));
            return;
        };
        let params = message.get("params").cloned().unwrap_or(Json::Null);
        match (
            message.get("method").and_then(Json::as_str),
            message.get("id"),
        ) {
            (Some("session/update"), None) => {
                self.update(params.get("update").unwrap_or(&Json::Null));
            }
            (Some("session/request_permission"), Some(id)) => self.ask(id.clone(), &params),
            (Some(method @ ("fs/read_text_file" | "fs/write_text_file")), Some(id)) => {
                self.file_request(id.clone(), method, &params);
            }
            (Some("quota/status_update"), None) => {
                self.quota = meters(&params);
                self.events.push(Event::Status);
            }
            (Some(method), Some(id)) => {
                let error = json!({"code": -32601, "message": format!("Unsupported: {method}")});
                self.send(&json!({"jsonrpc": "2.0", "id": id, "error": error}));
            }
            (None, Some(id)) => {
                if let Some(id) = id.as_u64() {
                    self.response(id, &message);
                }
            }
            (_, None) => {}
        }
    }

    fn response(&mut self, id: u64, message: &Json) {
        let result = message.get("result").unwrap_or(&Json::Null);
        let error = message.get("error").map(|error| field(error, "message"));
        if let Some(switch) = self.switching.remove(&id) {
            match error {
                Some(error) => self.events.push(Event::Failed(error)),
                None => self.switched(switch, result),
            }
            return;
        }
        if self.quota_request == Some(id) {
            self.quota_request = None;
            // 答えられなくても, 利用者には知らせない
            if error.is_none() {
                self.quota = meters(result);
                self.events.push(Event::Status);
            }
            return;
        }
        if let Some(text) = self.steers.remove(&id) {
            let outcome = match error {
                Some(_) => "failed".to_string(),
                None => field(result, "outcome"),
            };
            self.events.push(Event::Steered(outcome, text));
            return;
        }
        if let Some(error) = &error {
            let mut error = error.clone();
            // 認証が要るときは, 選べる方法を添える
            if id == NEW_SESSION && !self.auth_methods.is_empty() {
                let methods: Vec<String> = self
                    .auth_methods
                    .iter()
                    .map(|(id, name)| format!("{id} ({name})"))
                    .collect();
                error = format!("{error}\nAuthentication methods: {}", methods.join(", "));
            }
            self.events.push(Event::Error(error));
        }
        if self.authenticating == Some(id) {
            self.authenticating = None;
            if error.is_none() {
                self.new_session();
            } else {
                self.queued = None;
            }
            return;
        }
        match id {
            INITIALIZE | NEW_SESSION if error.is_some() => self.queued = None,
            INITIALIZE => {
                let steering = result.pointer("/_meta/steering/supported");
                self.steering = steering.and_then(Json::as_bool) == Some(true);
                self.has_quota = result.pointer("/agentCapabilities/quota").is_some();
                self.auth_methods = items(result, "authMethods")
                    .iter()
                    .map(|method| (field(method, "id"), field(method, "name")))
                    .collect();
                if self.how.auth.is_empty() {
                    self.new_session();
                } else {
                    let id = self.take_id();
                    self.authenticating = Some(id);
                    let params = json!({"methodId": self.how.auth});
                    self.request(id, "authenticate", &params);
                }
            }
            NEW_SESSION => self.started(result),
            SET_MODE => {
                if error.is_none() {
                    if result.get("configOptions").is_some() {
                        self.save_options(result);
                    }
                    self.current_mode.clone_from(&self.mode);
                } else {
                    // 許可を聞くモードにできなければ, 待っているプロンプトは送らない
                    self.queued = None;
                }
                self.become_ready();
            }
            id if self.prompt == Some(id) => {
                self.prompt = None;
                self.tools.clear();
                if error.is_none() {
                    self.events.push(Event::Done(field(result, "stopReason")));
                }
            }
            _ => {}
        }
    }

    fn started(&mut self, result: &Json) {
        self.session = Some(field(result, "sessionId"));
        let modes = result.get("modes").unwrap_or(&Json::Null);
        self.current_mode = field(modes, "currentModeId");
        self.modes = items(modes, "availableModes")
            .iter()
            .map(|mode| Mode {
                id: field(mode, "id"),
                name: field(mode, "name"),
                description: field(mode, "description"),
            })
            .collect();
        self.models = legacy_models(result.get("models").unwrap_or(&Json::Null));
        self.save_options(result);
        let option = self.options.iter().find(|o| o.category == "mode");
        // モードの項目があれば, `modes` の代わりに使う
        if let Some(option) = option {
            self.modes = option
                .choices
                .iter()
                .map(|choice| Mode {
                    id: choice.value.clone(),
                    name: choice.name.clone(),
                    description: choice.description.clone(),
                })
                .collect();
        }
        let option = option.map(|o| o.id.clone());
        if self.mode != self.current_mode && self.modes.iter().any(|m| m.id == self.mode) {
            if let Some(option) = option {
                let params =
                    json!({"sessionId": self.session, "configId": option, "value": self.mode});
                self.request(SET_MODE, "session/set_config_option", &params);
            } else {
                let params = json!({"sessionId": self.session, "modeId": self.mode});
                self.request(SET_MODE, "session/set_mode", &params);
            }
        } else {
            self.become_ready();
        }
    }

    fn become_ready(&mut self) {
        self.ready = true;
        self.events.push(Event::Ready(self.current_mode.clone()));
        if self.has_quota {
            let id = self.take_id();
            self.quota_request = Some(id);
            self.request(id, "quota/status", &json!({}));
        }
        if let Some(text) = self.queued.take() {
            self.send_prompt(&text);
        }
    }

    fn update(&mut self, update: &Json) {
        let text = || field(update.get("content").unwrap_or(&Json::Null), "text");
        match field(update, "sessionUpdate").as_str() {
            "agent_message_chunk" => self.events.push(Event::Message(text())),
            "agent_thought_chunk" => self.events.push(Event::Thought(text())),
            "tool_call" | "tool_call_update" => {
                let id = field(update, "toolCallId");
                let tool = self.tools.entry(id.clone()).or_default();
                tool.id = id;
                merge(tool, update);
                self.events.push(Event::Tool(tool.clone()));
            }
            "plan" => {
                let entries = items(update, "entries")
                    .iter()
                    .map(|entry| (field(entry, "status"), field(entry, "content")))
                    .collect();
                self.events.push(Event::Plan(entries));
            }
            "available_commands_update" => {
                self.commands = items(update, "availableCommands")
                    .iter()
                    .map(|command| SlashCommand {
                        name: field(command, "name"),
                        description: field(command, "description"),
                    })
                    .collect();
            }
            "current_mode_update" => {
                self.current_mode = field(update, "currentModeId");
                self.events.push(Event::Mode(self.current_mode.clone()));
            }
            "config_option_update" => {
                self.save_options(update);
                self.events.push(Event::Status);
            }
            "usage_update" => {
                let cost = update.get("cost").unwrap_or(&Json::Null);
                let number = |value: &Json, key| value.get(key).and_then(Json::as_f64);
                self.usage.used = number(update, "used").or(self.usage.used);
                self.usage.size = number(update, "size").or(self.usage.size);
                self.usage.cost = number(cost, "amount").or(self.usage.cost);
                if cost.get("currency").is_some() {
                    self.usage.currency = field(cost, "currency");
                }
                self.events.push(Event::Status);
            }
            _ => {}
        }
    }

    fn ask(&mut self, id: Json, params: &Json) {
        let call = params.get("toolCall").unwrap_or(&Json::Null);
        let id_of_call = field(call, "toolCallId");
        let mut tool = self.tools.get(&id_of_call).cloned().unwrap_or_default();
        tool.id = id_of_call;
        merge(&mut tool, call);
        self.tools.insert(tool.id.clone(), tool.clone());
        let options = items(params, "options")
            .iter()
            .map(|option| {
                let id = option.get("optionId").and_then(Json::as_str).unwrap_or("");
                (field(option, "kind"), field(option, "name"), id.to_string())
            })
            .collect();
        self.asks.push_back(Ask { id, tool, options });
        if self.asks.len() == 1 {
            let event = self.asks[0].event();
            self.events.push(event);
        }
    }
}

/// まだ読んでいない出力.
#[derive(Debug, Default)]
struct Pending {
    lines: Vec<String>,
    errors: String,
    exited: bool,
}

/// 動いているエージェント.
#[derive(Debug)]
struct Client {
    child: Child,
    /// 書くスレッドへの口 (エディタのスレッドは, 待たない).
    input: Sender<String>,
    pending: Arc<Mutex<Pending>>,
    /// 標準エラー出力の終わり.
    tail: String,
    protocol: Protocol,
}

impl Client {
    fn flush(&mut self) {
        for line in self.protocol.out.drain(..) {
            // 書けなければ, エージェントは終了していて, 読むスレッドが知らせる
            let _ = self.input.send(line);
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // エージェントは, 子のプロセスで動くことがある (`gemini` など). グループごと終了する
        #[cfg(unix)]
        let _ = Command::new("kill")
            .args(["-s", "KILL", "--", &format!("-{}", self.child.id())])
            .stderr(Stdio::null())
            .status();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `program` を `PATH` から探し, 無ければ `~/.local/bin` も探します (`npm --prefix ~/.local` の置き場所).
fn find_program(program: &str) -> PathBuf {
    let plain = PathBuf::from(program);
    if plain.components().count() > 1 {
        return plain;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    if std::env::split_paths(&path).any(|dir| dir.join(program).is_file()) {
        return plain;
    }
    dirs::home_dir()
        .map(|home| home.join(".local/bin").join(program))
        .filter(|local| local.is_file())
        .unwrap_or(plain)
}

/// 出力を `pending` に足し, 読み終わっていれば, 知らせます.
fn push(pending: &Mutex<Pending>, wake: Option<&Wake>, add: impl FnOnce(&mut Pending)) {
    let mut pending = pending.lock_recover();
    let first = pending.lines.is_empty() && pending.errors.is_empty();
    add(&mut pending);
    drop(pending);
    if let (true, Some(Wake(wake))) = (first, wake) {
        wake();
    }
}

/// エージェントの状態. エージェントは, シェルのバッファの名前 (`key`) ごとに動かす.
/// エディタの写しは, 同じエージェントを指す (シェルと同じ).
#[derive(Debug, Default, Clone)]
pub struct AcpState {
    clients: HashMap<String, Arc<Mutex<Client>>>,
}

impl AcpState {
    /// `key` のエージェントを起動します. 動いていれば, 終了させて置き換えます.
    ///
    /// # Arguments
    ///
    /// * `command` - コマンドと引数 (空白で区切る. シェルは通さない).
    /// * `directory` - セッションのディレクトリ.
    /// * `mode` - 使うモード.
    /// * `wake` - 出力があることを知らせる関数.
    ///
    /// # Errors
    ///
    /// 起動できないとき.
    pub fn start(
        &mut self,
        key: &str,
        command: &str,
        directory: &str,
        mode: &str,
        how: Options,
        wake: Option<Wake>,
    ) -> Result<(), String> {
        let mut words = command.split_whitespace();
        let program = words.next().ok_or("The agent command is empty")?;
        self.clients.remove(key);
        let mut agent = Command::new(find_program(program));
        agent
            .args(words)
            .current_dir(Path::new(directory))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut agent, 0);
        let mut child = agent
            .spawn()
            .map_err(|error| format!("{program}: {error}"))?;
        let pending = Arc::new(Mutex::new(Pending::default()));
        let (input, lines) = channel::<String>();
        if let Some(mut stdin) = child.stdin.take() {
            std::thread::spawn(move || {
                for line in lines {
                    if writeln!(stdin, "{line}").is_err() {
                        break;
                    }
                }
            });
        }
        if let Some(mut stderr) = child.stderr.take() {
            let (pending, wake) = (Arc::clone(&pending), wake.clone());
            std::thread::spawn(move || {
                let mut buffer = [0; 4096];
                while let Ok(n @ 1..) = stderr.read(&mut buffer) {
                    let text = clean(&String::from_utf8_lossy(&buffer[..n]));
                    push(&pending, wake.as_ref(), |p| p.errors.push_str(&text));
                }
            });
        }
        if let Some(stdout) = child.stdout.take() {
            let pending = Arc::clone(&pending);
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok) {
                    let line = String::from_utf8_lossy(&line).into_owned();
                    push(&pending, wake.as_ref(), |p| p.lines.push(line));
                }
                pending.lock_recover().exited = true;
                if let Some(Wake(wake)) = &wake {
                    wake();
                }
            });
        }
        let mut client = Client {
            child,
            input,
            pending,
            tail: String::new(),
            protocol: Protocol::with_options(directory, mode, how),
        };
        client.flush();
        self.clients
            .insert(key.to_string(), Arc::new(Mutex::new(client)));
        Ok(())
    }

    /// どれかのエージェントが動いているか.
    #[must_use]
    pub fn is_running(&self) -> bool {
        !self.clients.is_empty()
    }

    /// `key` のエージェントが動いているか.
    #[must_use]
    pub fn running(&self, key: &str) -> bool {
        self.clients.contains_key(key)
    }

    /// `key` のエージェントのプロトコルを操作して, 送る行を書きます.
    ///
    /// # Errors
    ///
    /// エージェントが動いていないか, 操作できないとき.
    pub fn with<T>(
        &mut self,
        key: &str,
        operate: impl FnOnce(&mut Protocol) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut client = self
            .clients
            .get(key)
            .ok_or("No agent is running")?
            .lock_recover();
        let result = operate(&mut client.protocol);
        client.flush();
        result
    }

    /// `key` のエージェントの溜まった出力を読み, 出来事を返します.
    pub fn take(&mut self, key: &str) -> Vec<Event> {
        let Some(shared) = self.clients.get(key).cloned() else {
            return Vec::new();
        };
        let mut client = shared.lock_recover();
        let (lines, errors, exited) = {
            let mut pending = client.pending.lock_recover();
            (
                std::mem::take(&mut pending.lines),
                std::mem::take(&mut pending.errors),
                pending.exited,
            )
        };
        if !errors.is_empty() {
            client.tail.push_str(&errors);
            let mut start = client.tail.len().saturating_sub(STDERR_TAIL);
            while !client.tail.is_char_boundary(start) {
                start += 1;
            }
            client.tail.drain(..start);
            client.protocol.events.push(Event::Log(errors));
        }
        for line in lines {
            client.protocol.receive(&line);
        }
        client.flush();
        let mut events = std::mem::take(&mut client.protocol.events);
        if exited {
            events.push(Event::Exit(client.tail.trim().to_string()));
            self.clients.remove(key);
        }
        events
    }

    /// バッファの名前を変えたときに, エージェントも付け替えます.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(client) = self.clients.remove(old) {
            self.clients.insert(new.to_string(), client);
        }
    }

    /// `key` のエージェントを終了させます.
    pub fn stop(&mut self, key: &str) {
        self.clients.remove(key);
    }
}
