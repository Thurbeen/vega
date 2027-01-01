use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::SystemTime;

use serde_json::{Map, Value, json};

use super::adapter::Adapter;
use super::process::{Input, Process, spawn};
use super::programs::Version;
use super::replay::Replay;
use super::{
    Agent, Answer, Ask, Choice, Command, Error, Event, OWN_SERVER, Options, Result, Usage, Verdict,
    tool_detail,
};

const PROTOCOL: u64 = 1;
pub(super) const ASK_TOOL: &str = "AskUserQuestion";
const TYPED: &str = "_custom";
const NOT_FOUND: i64 = -32002;
const SIGN_IN_NEEDED: i64 = -32000;
const SHORTEST_SECRET: usize = 20;
const SDK_PREFIX: &str = "Authentication required: ";
const REASON_WITHHELD: &str = "Claude Code gave a reason that may hold a key, so VEGA does not show it. Run `claude` in a terminal to read it.";
const NO_SUCH_METHOD: i64 = -32601;
const CANCELLED: i64 = -32800;
const SESSION_ENDED: &str = "session has ended";
const OPENS_A_FILE: char = '@';
const OPENS_NOTHING: char = '\u{ff20}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Call {
    Initialize,
    Open,
    Load,
    Mode,
    Prompt,
}

#[derive(Debug)]
struct Offered {
    once: Option<String>,
    always: Option<String>,
    no: Option<String>,
}

#[derive(Debug)]
struct Field {
    key: String,
    several: bool,
    typed: Option<String>,
}

#[derive(Debug)]
enum Asked {
    Permission(Value, Offered),
    Question(Value, Vec<Field>),
}

#[derive(Debug)]
struct Client {
    adapter: &'static Adapter,
    options: Options,
    connection: String,
    calls: HashMap<u64, Call>,
    last_call: u64,
    session: String,
    model: String,
    mode: String,
    open: bool,
    replay: Replay,
    held: Option<Value>,
    message: String,
    asked: HashMap<String, Asked>,
    out: Vec<Value>,
}

#[derive(Debug)]
struct Shared {
    client: Client,
    input: Option<Input>,
}

#[derive(Debug)]
struct Acp {
    agent: &'static str,
    shared: Arc<Mutex<Shared>>,
    process: Process,
    events: Sender<Event>,
}

pub(super) fn start(
    adapter: &'static Adapter,
    options: Options,
) -> Result<(Box<dyn Agent>, Receiver<Event>)> {
    let found = adapter
        .find(&options.programs)
        .ok_or_else(|| Error::Unready(adapter.missing()))?;
    let runs = options
        .programs
        .find(adapter.agent)
        .ok_or_else(|| Error::Unready(format!("{} is not on PATH", adapter.agent)))?;
    let mut command = found.command();
    if !options.dir.as_os_str().is_empty() {
        command.current_dir(&options.dir);
    }
    options.apply_env(&mut command);
    command.env(adapter.agent_env, runs);
    let (process, input, lines) = spawn(&mut command)?;
    let mut client = Client::new(adapter, options);
    client.greet();
    let shared = Arc::new(Mutex::new(Shared {
        client,
        input: Some(input),
    }));
    let (events, receiver) = mpsc::channel();
    let _ = held(&shared).flush();
    let (reader, said) = (Arc::clone(&shared), events.clone());
    thread::spawn(move || {
        let why = lines.read(|line| {
            let mut shared = held(&reader);
            let heard = shared.client.hear(line);
            let _ = shared.flush();
            drop(shared);
            heard.into_iter().all(|event| said.send(event).is_ok())
        });
        if held(&reader).input.is_some() {
            let _ = said.send(Event::Closed { why });
        }
    });
    Ok((
        Box::new(Acp {
            agent: adapter.agent,
            shared,
            process,
            events,
        }),
        receiver,
    ))
}

fn held(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|held| held.into_inner())
}

pub(super) fn text(value: &Value, pointer: &str) -> String {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn first_text(value: &Value, pointers: &[&str]) -> String {
    pointers
        .iter()
        .map(|pointer| text(value, pointer))
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}

pub(super) fn tool_name(call: &Value) -> String {
    first_text(
        call,
        &["/name", "/_meta/claudeCode/toolName", "/kind", "/title"],
    )
}

fn commands(update: &Value) -> Vec<Command> {
    let offered = update.get("availableCommands").and_then(Value::as_array);
    let offered = offered.into_iter().flatten().map(|command| Command {
        name: text(command, "/name"),
        about: text(command, "/description"),
    });
    offered.filter(|command| !command.name.is_empty()).collect()
}

fn call_detail(call: &Value) -> String {
    let detail = tool_detail(call.get("rawInput").unwrap_or(&Value::Null));
    if detail.is_empty() {
        text(call, "/title")
    } else {
        detail
    }
}

fn used(update: &Value) -> Option<Usage> {
    let all = update.get("cumulativeUsage")?;
    let count = |name: &str| all.get(name).and_then(Value::as_u64).unwrap_or_default();
    let cost = update.pointer("/cost/amount").and_then(Value::as_f64);
    Some(Usage {
        read: count("inputTokens"),
        cached: count("cachedReadTokens"),
        written: count("outputTokens"),
        micro_dollars: (cost.unwrap_or_default() * 1e6).round() as u64,
    })
}

fn refusal(error: &Value) -> String {
    let said = text(error, "/message");
    if text(error, "/data/startupFailureReason").is_empty() {
        String::new()
    } else if may_hold_a_secret(&said) {
        REASON_WITHHELD.to_owned()
    } else {
        said.strip_prefix(SDK_PREFIX).unwrap_or(&said).to_owned()
    }
}

fn may_hold_a_secret(said: &str) -> bool {
    let is_key =
        |word: &str| word.len() >= SHORTEST_SECRET && word.contains(|c: char| c.is_ascii_digit());
    let names_a_user = |word: &str| {
        word.split_once("://")
            .is_some_and(|(_, address)| address.contains('@'))
    };
    said.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(is_key)
        || said.split_whitespace().any(names_a_user)
}

fn why(error: &Value) -> String {
    let message = text(error, "/message");
    let more = first_text(error, &["/data/details", "/data/message", "/data"]);
    if more.is_empty() || message.contains(&more) {
        message
    } else {
        format!("{message}: {more}")
    }
}

impl Shared {
    fn flush(&mut self) -> Result<()> {
        let input = self.input.as_ref().ok_or(Error::Stopped)?;
        for message in self.client.out.drain(..) {
            input
                .send(format!("{message}\n"))
                .map_err(|_| Error::Stopped)?;
        }
        Ok(())
    }
}

fn connection() -> String {
    let since = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
    format!("{:x}", since.as_nanos())
}

impl Client {
    fn new(adapter: &'static Adapter, options: Options) -> Self {
        Self {
            adapter,
            options,
            connection: connection(),
            calls: HashMap::new(),
            last_call: 0,
            session: String::new(),
            model: String::new(),
            mode: String::new(),
            open: false,
            replay: Replay::default(),
            held: None,
            message: String::new(),
            asked: HashMap::new(),
            out: Vec::new(),
        }
    }

    fn key(&self, id: &Value) -> String {
        format!("{}-{id}", self.connection)
    }

    fn call(&mut self, call: Call, method: &str, params: &Value) {
        self.last_call += 1;
        self.calls.insert(self.last_call, call);
        self.out.push(
            json!({"jsonrpc": "2.0", "id": self.last_call, "method": method, "params": params}),
        );
    }

    fn respond(&mut self, id: &Value, result: &Value) {
        self.out
            .push(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    fn greet(&mut self) {
        self.call(
            Call::Initialize,
            "initialize",
            &json!({"protocolVersion": PROTOCOL,
                "clientInfo": {"name": "vega", "version": crate::version()},
                "clientCapabilities": {"elicitation": {"form": {}},
                    "fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false}}),
        );
    }

    fn sealed_params(&self) -> Value {
        let mut servers = Vec::new();
        let mut options = json!({"model": self.options.model, "title": "Quick question", "tools": [],
            "strictMcpConfig": true, "settingSources": [], "persistSession": false,
            "thinking": {"type": "disabled"}, "effort": "low"});
        if let Some(own) = &self.options.own_tools {
            servers.push(
                json!({"name": OWN_SERVER, "command": own.program.to_string_lossy(),
                "args": own.args, "env": []}),
            );
            options["allowedTools"] = own.full_names().collect::<Vec<_>>().into();
        } else {
            options["extraArgs"] = json!({"safe-mode": null});
        }
        json!({"cwd": self.options.dir.to_string_lossy(), "mcpServers": servers, "_meta": {
            "systemPrompt": self.options.system, "claudeCode": {"options": options}}})
    }

    fn session_params(&self) -> Value {
        if self.options.sealed {
            return self.sealed_params();
        }
        let mut own = Map::new();
        if !self.options.model.is_empty() {
            own.insert("model".to_owned(), self.options.model.clone().into());
        }
        if !self.options.tools.is_empty() {
            own.insert("tools".to_owned(), self.options.tools.clone().into());
            own.insert("strictMcpConfig".to_owned(), true.into());
        }
        let may_read = self
            .options
            .may_read
            .iter()
            .map(|dir| dir.to_string_lossy());
        json!({"cwd": self.options.dir.to_string_lossy(), "mcpServers": [],
            "additionalDirectories": may_read.collect::<Vec<_>>(),
            "_meta": {"claudeCode": {"options": own}, "systemPrompt": {"append": self.options.system}}})
    }

    fn open_session(&mut self) {
        let mut params = self.session_params();
        let resumed = std::mem::take(&mut self.options.resume);
        if resumed.is_empty() {
            self.call(Call::Open, "session/new", &params);
        } else {
            params["sessionId"] = resumed.clone().into();
            self.session = resumed;
            self.call(Call::Load, "session/load", &params);
        }
    }

    fn hear(&mut self, line: &[u8]) -> Vec<Event> {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            return Vec::new();
        };
        let method = text(&message, "/method");
        match message.get("id") {
            Some(id) if !method.is_empty() => {
                let params = message.get("params").unwrap_or(&Value::Null);
                self.requested(id, &method, params)
            }
            Some(id) => {
                let call = id.as_u64().and_then(|id| self.calls.remove(&id));
                call.map_or_else(Vec::new, |call| self.answered(call, &message))
            }
            None if method == "session/update" => {
                self.updated(message.get("params").unwrap_or(&Value::Null))
            }
            None if method == "$/cancel_request" => {
                self.withdrawn(message.pointer("/params/requestId"))
            }
            None => Vec::new(),
        }
    }

    fn answered(&mut self, call: Call, message: &Value) -> Vec<Event> {
        if let Some(error) = message.get("error") {
            return self.failed(call, error);
        }
        let result = message.get("result").unwrap_or(&Value::Null);
        match call {
            Call::Initialize => self.met(result),
            Call::Open | Call::Load => {
                if call == Call::Open {
                    self.session = text(result, "/sessionId");
                }
                self.mode = text(result, "/modes/currentModeId");
                self.model = result
                    .get("configOptions")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .find(|option| text(option, "/id") == "model")
                    .map(|option| text(option, "/currentValue"))
                    .unwrap_or_default();
                let mut events = Vec::new();
                if call == Call::Load {
                    events.push(Event::Past(std::mem::take(&mut self.replay).told()));
                }
                let wanted = self.options.mode.clone();
                if wanted.is_empty() || wanted == self.mode {
                    events.extend(self.ready());
                } else {
                    let params = json!({"sessionId": self.session, "modeId": wanted});
                    self.call(Call::Mode, "session/set_mode", &params);
                }
                events
            }
            Call::Mode => {
                self.mode.clone_from(&self.options.mode);
                self.ready()
            }
            Call::Prompt => {
                self.cancel_asked();
                let session = self.session.clone();
                match text(result, "/stopReason").as_str() {
                    "refusal" => vec![Event::Failed {
                        text: "The agent refused to go on with this turn.".to_owned(),
                        session,
                    }],
                    "max_tokens" | "max_turn_requests" => vec![Event::Failed {
                        text: "The turn reached the agent's limit and stopped early.".to_owned(),
                        session,
                    }],
                    _ => vec![Event::Done { session }],
                }
            }
        }
    }

    fn failed(&mut self, call: Call, error: &Value) -> Vec<Event> {
        let code = error.get("code").and_then(Value::as_i64);
        if code == Some(SIGN_IN_NEEDED) {
            self.cancel_asked();
            return vec![Event::SignedOut {
                why: refusal(error),
            }];
        }
        let said = why(error);
        match call {
            Call::Prompt if code == Some(NOT_FOUND) || said.contains(SESSION_ENDED) => {
                vec![Event::Closed {
                    why: format!("{} ended while VEGA was running.", self.adapter.agent),
                }]
            }
            Call::Prompt => {
                self.cancel_asked();
                vec![Event::Failed {
                    text: said,
                    session: self.session.clone(),
                }]
            }
            Call::Load => {
                let session = std::mem::take(&mut self.session);
                self.open_session();
                vec![Event::Lost { session, why: said }]
            }
            _ => vec![Event::Unready { why: said }],
        }
    }

    fn met(&mut self, result: &Value) -> Vec<Event> {
        let spoken = result.get("protocolVersion").and_then(Value::as_u64);
        let version = text(result, "/agentInfo/version");
        let known = text(result, "/agentInfo/name").ends_with(&format!("/{}", self.adapter.name));
        let old = known && Version::read(&version).is_some_and(|found| found < self.adapter.tested);
        if old {
            return vec![Event::Unready {
                why: self.adapter.too_old(&version),
            }];
        }
        if spoken != Some(PROTOCOL) {
            return vec![Event::Unready {
                why: format!(
                    "{} does not speak version {PROTOCOL} of the Agent Client Protocol",
                    self.adapter.name
                ),
            }];
        }
        self.open_session();
        Vec::new()
    }

    fn ready(&mut self) -> Vec<Event> {
        self.open = true;
        if let Some(prompt) = self.held.take() {
            self.prompt(prompt);
        }
        vec![Event::Ready {
            session: self.session.clone(),
            model: self.model.clone(),
            mode: self.mode.clone(),
        }]
    }

    fn said(&self, said: &str) -> Value {
        let said = if self.options.sealed {
            said.replace(OPENS_A_FILE, &OPENS_NOTHING.to_string())
        } else {
            said.to_owned()
        };
        json!({"type": "text", "text": said})
    }

    fn prompt(&mut self, blocks: Value) {
        let mut params = json!({"sessionId": self.session});
        params["prompt"] = blocks;
        self.call(Call::Prompt, "session/prompt", &params);
    }

    fn prompt_when_open(&mut self, blocks: Value) {
        if self.open {
            self.prompt(blocks);
        } else {
            self.held = Some(blocks);
        }
    }

    fn updated(&mut self, params: &Value) -> Vec<Event> {
        if text(params, "/sessionId") != self.session {
            return Vec::new();
        }
        let update = params.get("update").unwrap_or(&Value::Null);
        if !text(update, "/_meta/claudeCode/parentToolUseId").is_empty() {
            return Vec::new();
        }
        if text(update, "/sessionUpdate") == "available_commands_update" {
            return vec![Event::Commands(commands(update))];
        }
        if !self.open {
            self.replay.take(update);
            return Vec::new();
        }
        match text(update, "/sessionUpdate").as_str() {
            "agent_message_chunk" => {
                let mut said = text(update, "/content/text");
                if self.options.sealed {
                    said = said.replace(OPENS_NOTHING, &OPENS_A_FILE.to_string());
                }
                if said.is_empty() {
                    return Vec::new();
                }
                let message = text(update, "/messageId");
                let apart = message != self.message;
                self.message = message;
                apart
                    .then_some(Event::Apart)
                    .into_iter()
                    .chain([Event::Text(said)])
                    .collect()
            }
            "tool_call" if tool_name(update) != ASK_TOOL => vec![Event::Tool {
                tool: tool_name(update),
                detail: call_detail(update),
            }],
            "usage_update" => used(update).map(Event::Usage).into_iter().collect(),
            "current_mode_update" => {
                self.mode = text(update, "/currentModeId");
                vec![Event::Mode(self.mode.clone())]
            }
            _ => Vec::new(),
        }
    }

    fn requested(&mut self, id: &Value, method: &str, params: &Value) -> Vec<Event> {
        let key = self.key(id);
        match method {
            "session/request_permission" => {
                let call = params.get("toolCall").unwrap_or(&Value::Null);
                let options = params.get("options").and_then(Value::as_array);
                let of_kind = |kind: &str| {
                    options
                        .into_iter()
                        .flatten()
                        .find(|option| text(option, "/kind") == kind)
                };
                let id_of = |kind: &str| of_kind(kind).map(|option| text(option, "/optionId"));
                let offered = Offered {
                    once: id_of("allow_once"),
                    always: id_of("allow_always"),
                    no: id_of("reject_once").or_else(|| id_of("reject_always")),
                };
                let always = of_kind("allow_always").map(|option| text(option, "/name"));
                self.asked
                    .insert(key.clone(), Asked::Permission(id.clone(), offered));
                vec![Event::Permission {
                    id: key,
                    tool: tool_name(call),
                    detail: call_detail(call),
                    always,
                }]
            }
            "elicitation/create" => {
                let (fields, asks) = form(params);
                self.asked
                    .insert(key.clone(), Asked::Question(id.clone(), fields));
                vec![Event::Question { id: key, asks }]
            }
            _ => {
                self.refuse(id, NO_SUCH_METHOD, &format!("VEGA has no {method}"));
                Vec::new()
            }
        }
    }

    fn decide(&mut self, id: &str, verdict: Verdict) -> Result<()> {
        let not_asked = || Error::NotAsked(id.to_owned());
        let Some(Asked::Permission(request, offered)) = self.asked.get(id) else {
            return Err(not_asked());
        };
        let picked = match verdict {
            Verdict::Once => Some(offered.once.clone().ok_or(Error::Unsupported(
                "the agent offers no way to allow this once",
            ))?),
            Verdict::Always => Some(offered.always.clone().ok_or(Error::Unsupported(
                "the agent offers no way to always allow this",
            ))?),
            Verdict::Deny => offered.no.clone(),
        };
        let request = request.clone();
        self.asked.remove(id);
        let outcome = picked.map_or_else(
            || json!({"outcome": "cancelled"}),
            |option| json!({"outcome": "selected", "optionId": option}),
        );
        self.respond(&request, &json!({"outcome": outcome}));
        Ok(())
    }

    fn answer(&mut self, id: &str, answers: Option<Vec<Answer>>) -> Result<()> {
        let Some(Asked::Question(request, fields)) = self.asked.remove(id) else {
            return Err(Error::NotAsked(id.to_owned()));
        };
        let Some(answers) = answers else {
            self.respond(&request, &json!({"action": "decline"}));
            return Ok(());
        };
        let mut content = Map::new();
        for (field, answer) in fields.into_iter().zip(answers) {
            if field.several && !answer.picked.is_empty() {
                content.insert(field.key.clone(), answer.picked.into());
            } else if let Some(picked) = answer.picked.into_iter().next() {
                content.insert(field.key.clone(), picked.into());
            }
            if !answer.typed.is_empty() {
                content.insert(field.typed.unwrap_or(field.key), answer.typed.into());
            }
        }
        self.respond(&request, &json!({"action": "accept", "content": content}));
        Ok(())
    }

    fn cancel_asked(&mut self) {
        let open: Vec<Asked> = self.asked.drain().map(|(_, asked)| asked).collect();
        for asked in open {
            match asked {
                Asked::Permission(id, _) => {
                    self.respond(&id, &json!({"outcome": {"outcome": "cancelled"}}));
                }
                Asked::Question(id, _) => self.respond(&id, &json!({"action": "cancel"})),
            }
        }
    }

    fn refuse(&mut self, id: &Value, code: i64, why: &str) {
        self.out
            .push(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": why}}));
    }

    fn withdrawn(&mut self, id: Option<&Value>) -> Vec<Event> {
        let Some(id) = id else {
            return Vec::new();
        };
        let key = self.key(id);
        if self.asked.remove(&key).is_none() {
            return Vec::new();
        }
        self.refuse(id, CANCELLED, "withdrawn");
        vec![Event::Withdrawn { id: key }]
    }

    fn stop(&mut self) -> bool {
        if !self.open {
            return self.held.take().is_some();
        }
        self.cancel_asked();
        self.out
            .push(json!({"jsonrpc": "2.0", "method": "session/cancel",
            "params": {"sessionId": self.session}}));
        false
    }
}

fn form(params: &Value) -> (Vec<Field>, Vec<Ask>) {
    let message = text(params, "/message");
    let Some(properties) = params
        .pointer("/requestedSchema/properties")
        .and_then(Value::as_object)
    else {
        return (Vec::new(), Vec::new());
    };
    let is_typed = |key: &String| {
        key.strip_suffix(TYPED)
            .is_some_and(|asked| properties.contains_key(asked))
    };
    properties
        .iter()
        .filter(|(key, _)| !is_typed(key))
        .map(|(key, field)| {
            let several = text(field, "/type") == "array";
            let described = text(field, "/description");
            let typed = format!("{key}{TYPED}");
            (
                Field {
                    key: key.clone(),
                    several,
                    typed: properties.contains_key(&typed).then_some(typed),
                },
                Ask {
                    header: text(field, "/title"),
                    question: if described.is_empty() {
                        message.clone()
                    } else {
                        described
                    },
                    options: choices(field),
                    several,
                },
            )
        })
        .unzip()
}

fn choices(field: &Value) -> Vec<Choice> {
    let titled = ["/oneOf", "/items/anyOf", "/items/oneOf"];
    let plain = ["/enum", "/items/enum"];
    let list = |pointer: &str| field.pointer(pointer).and_then(Value::as_array);
    if let Some(options) = titled.iter().find_map(|pointer| list(pointer)) {
        return options
            .iter()
            .map(|option| Choice {
                label: text(option, "/const"),
                description: text(option, "/description"),
            })
            .collect();
    }
    plain
        .iter()
        .find_map(|pointer| list(pointer))
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|label| Choice {
            label: label.to_owned(),
            description: String::new(),
        })
        .collect()
}

impl Agent for Acp {
    fn name(&self) -> &'static str {
        self.agent
    }

    fn send(&mut self, text: &str) -> Result<()> {
        let mut shared = held(&self.shared);
        let said = shared.client.said(text);
        shared.client.prompt_when_open(json!([said]));
        shared.flush()
    }

    fn show(&mut self, picture: &str, text: &str) -> Result<()> {
        let mut shared = held(&self.shared);
        let said = shared.client.said(text);
        let shown = json!({"type": "image", "mimeType": "image/jpeg", "data": picture});
        shared.client.prompt_when_open(json!([shown, said]));
        shared.flush()
    }

    fn decide(&mut self, id: &str, verdict: Verdict) -> Result<()> {
        let mut shared = held(&self.shared);
        shared.client.decide(id, verdict)?;
        shared.flush()
    }

    fn answer(&mut self, id: &str, answers: Option<Vec<Answer>>) -> Result<()> {
        let mut shared = held(&self.shared);
        shared.client.answer(id, answers)?;
        shared.flush()
    }

    fn interrupt(&mut self) -> Result<()> {
        let mut shared = held(&self.shared);
        if shared.client.stop() {
            let _ = self.events.send(Event::Done {
                session: String::new(),
            });
        }
        shared.flush()
    }

    fn close(&mut self) {
        held(&self.shared).input = None;
        self.process.close();
    }
}

impl Drop for Acp {
    fn drop(&mut self) {
        self.close();
    }
}
