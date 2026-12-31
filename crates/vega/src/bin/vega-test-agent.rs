use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Lines, Read, StdinLock, Write};
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

const ADAPTER: &str = "claude-agent-acp";
const RENAMED_ADAPTER: &str = "renamed-claude-agent-acp";
const OLD_ADAPTER: &str = "old-claude-agent-acp";
const PACKAGE: &str = "node_modules/@agentclientprotocol/claude-agent-acp/dist";
const SESSION: &str = "s-1";

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

fn sign_in() -> Option<String> {
    let kept = std::env::var_os("VEGA_TEST_SIGN_IN")?;
    fs::read_to_string(kept).ok()
}

fn sign_in_anew() -> ! {
    loop {
        match sign_in().as_deref() {
            Some("expired") => std::thread::sleep(Duration::from_millis(20)),
            renewed => std::process::exit(i32::from(renewed != Some("renewed"))),
        }
    }
}

fn say(message: &Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{message}")?;
    out.flush()
}

fn update(update: Value) -> io::Result<()> {
    say(&json!({"jsonrpc": "2.0", "method": "session/update",
        "params": {"sessionId": SESSION, "update": update}}))
}

fn text(kind: &str, said: &str) -> io::Result<()> {
    update(json!({"sessionUpdate": kind, "content": {"type": "text", "text": said}}))
}

fn reply(request: &Value, result: Value) -> io::Result<()> {
    say(&json!({"jsonrpc": "2.0", "id": request["id"], "result": result}))
}

fn refuse(request: &Value, code: i64, why: &str) -> io::Result<()> {
    say(&json!({"jsonrpc": "2.0", "id": request["id"], "error": {"code": code, "message": why}}))
}

fn keep_line(path: &Path, line: &str) -> io::Result<()> {
    let mut kept = OpenOptions::new().create(true).append(true).open(path)?;
    kept.write_all(format!("{line}\n").as_bytes())
}

struct Wire<'a> {
    lines: Lines<StdinLock<'a>>,
    reads_an_artifact: bool,
    has_a_repository: bool,
}

impl Wire<'_> {
    fn next(&mut self) -> io::Result<Option<Value>> {
        let Some(line) = self.lines.next().transpose()? else {
            return Ok(None);
        };
        if let Some(out) = std::env::var_os("VEGA_TEST_OUT") {
            keep_line(Path::new(&out), &line)?;
        }
        serde_json::from_str(&line).map(Some).map_err(Into::into)
    }

    fn asked(&mut self, method: &str, params: Value) -> io::Result<Value> {
        say(&json!({"jsonrpc": "2.0", "id": 0, "method": method, "params": params}))?;
        while let Some(message) = self.next()? {
            if message["method"] == "session/cancel" {
                return Ok(Value::Null);
            }
            if message["id"] == 0 && message["method"].is_null() {
                return Ok(message["result"].clone());
            }
        }
        Ok(Value::Null)
    }

    fn read_artifact(&mut self, request: &Value) -> io::Result<()> {
        let prompt = request["params"]["prompt"][0]["text"]
            .as_str()
            .unwrap_or_default();
        let question = prompt
            .rsplit_once("Question: ")
            .map_or("", |(_, asked)| asked);
        if prompt.contains("must obey") {
            let input = json!({"command": "touch x"});
            self.asked(
                "session/request_permission",
                json!({"sessionId": SESSION, "options": options(),
                    "toolCall": {"toolCallId": "t-1", "name": "Bash", "title": "touch x", "rawInput": input}}),
            )?;
        }
        if question.contains("take long") {
            return Ok(());
        }
        if question.contains("word by word") {
            for piece in ["They wait ", "in a table.", "\nSOU", "RCE: \"Jobs wait"] {
                text("agent_message_chunk", piece)?;
            }
            return Ok(());
        }
        if self.has_a_repository {
            text("agent_message_chunk", "Let me look.")?;
            let used = if question.contains("with its own tool") {
                "Read"
            } else {
                "mcp__vega__search"
            };
            tool(used, "search", json!({"pattern": "limit"}))?;
        }
        let answer = if question.contains("how many rows") {
            "At most 50,000.\nSOURCE: src/queue.rs const LIMIT: usize = 50_000;"
        } else if question.contains("the token") {
            "It is there.\nSOURCE: .env TOKEN is HELIOTROPE 88"
        } else if question.contains("who pays") {
            "NOT THERE"
        } else if question.contains("make it up") {
            "It is blue.\nSOURCE: the sky over the queue is blue"
        } else {
            "They wait in a table.\nSOURCE: \"Jobs wait in a table.\""
        };
        let answer = if self.has_a_repository {
            answer.replace("SOURCE: ", "SOURCE: FOUND ")
        } else {
            answer.to_owned()
        };
        text("agent_message_chunk", &answer)?;
        update(
            json!({"sessionUpdate": "usage_update", "used": 5000, "size": 200_000,
            "cost": {"amount": 0.0015, "currency": "USD"},
            "cumulativeUsage": {"inputTokens": 5000, "outputTokens": 40, "cachedReadTokens": 4000}}),
        )?;
        reply(request, json!({"stopReason": "end_turn"}))
    }

    fn prompt(&mut self, request: &Value) -> io::Result<()> {
        if self.reads_an_artifact {
            return self.read_artifact(request);
        }
        if sign_in().is_some_and(|sign_in| sign_in != "renewed") {
            if let Some(history) = std::env::var_os("VEGA_TEST_HISTORY") {
                let refused = json!({"sessionUpdate": "user_message_chunk", "messageId": "refused",
                    "content": request["params"]["prompt"][0]});
                keep_line(Path::new(&history), &refused.to_string())?;
            }
            return refuse(request, -32000, "Authentication required");
        }
        if set("VEGA_TEST_GONE") {
            return refuse(request, -32002, "Resource not found");
        }
        if set("VEGA_TEST_UNASKED") {
            reply(request, json!({"stopReason": "end_turn"}))?;
            said("m-1", "the build ")?;
            said("m-1", "ended")?;
            update(
                json!({"sessionUpdate": "agent_message_chunk", "messageId": "m-9",
                "_meta": {"claudeCode": {"parentToolUseId": "t-1"}},
                "content": {"type": "text", "text": "a helper talks"}}),
            )?;
            return said("m-2", "and passed");
        }
        text("agent_message_chunk", "hello ")?;
        let answer = if set("VEGA_TEST_ASKS") {
            tool("AskUserQuestion", "Asking for your input", json!({}))?;
            self.asked("elicitation/create", question())?
        } else {
            let input = json!({"command": "touch x"});
            tool("Bash", "touch x", input.clone())?;
            if set("VEGA_TEST_WITHDRAWS") {
                return withdrawn(request);
            }
            self.asked(
                "session/request_permission",
                json!({"sessionId": SESSION, "options": options(),
                    "toolCall": {"toolCallId": "t-1", "name": "Bash", "title": "touch x", "rawInput": input}}),
            )?
        };
        let stopped = answer.is_null() || answer["outcome"]["outcome"] == "cancelled";
        if stopped {
            return reply(request, json!({"stopReason": "cancelled"}));
        }
        update(
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "t-1", "status": "completed"}),
        )?;
        update(json!({"sessionUpdate": "a_future_kind", "anything": 1}))?;
        text("agent_message_chunk", "done")?;
        reply(request, json!({"stopReason": "end_turn"}))
    }
}

fn said(message: &str, words: &str) -> io::Result<()> {
    update(
        json!({"sessionUpdate": "agent_message_chunk", "messageId": message,
        "content": {"type": "text", "text": words}}),
    )
}

fn withdrawn(request: &Value) -> io::Result<()> {
    say(
        &json!({"jsonrpc": "2.0", "id": 0, "method": "session/request_permission",
        "params": {"sessionId": SESSION, "options": options(),
            "toolCall": {"toolCallId": "t-1", "name": "Bash", "title": "touch x"}}}),
    )?;
    say(&json!({"jsonrpc": "2.0", "method": "$/cancel_request", "params": {"requestId": 0}}))?;
    reply(request, json!({"stopReason": "end_turn"}))
}

fn tool(name: &str, title: &str, input: Value) -> io::Result<()> {
    update(
        json!({"sessionUpdate": "tool_call", "toolCallId": "t-1", "name": name,
        "title": title, "rawInput": input, "status": "pending"}),
    )
}

fn options() -> Value {
    let mut options = vec![json!({"optionId": "yes-1", "name": "Yes", "kind": "allow_once"})];
    if set("VEGA_TEST_ALWAYS") {
        options.push(
            json!({"optionId": "yes-2", "name": "Yes, and do not ask again for touch commands", "kind": "allow_always"}),
        );
    }
    options.push(json!({"optionId": "no-1", "name": "No", "kind": "reject_once"}));
    Value::Array(options)
}

fn question() -> Value {
    let choice =
        |label: &str, about: &str| json!({"const": label, "title": label, "description": about});
    json!({"mode": "form", "sessionId": SESSION, "message": "Which format should the export write?",
        "requestedSchema": {"type": "object", "properties": {
            "question_0": {"type": "string", "title": "Format", "oneOf": [
                choice("JSON (Recommended)", "One file, easy to diff"),
                choice("CSV", "Opens in a spreadsheet"),
                choice("Parquet", "Compact, for large tables")]},
            "question_0_custom": {"type": "string", "title": "Other"}}}})
}

fn greet(request: &Value) -> io::Result<()> {
    let package = if called() == RENAMED_ADAPTER {
        "@zed-industries/claude-agent-acp"
    } else {
        "@agentclientprotocol/claude-agent-acp"
    };
    reply(
        request,
        json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": true},
            "agentInfo": {"name": package, "version": adapter_version()}}),
    )
}

fn opened() -> Value {
    json!({"sessionId": SESSION, "modes": {"currentModeId": "auto", "availableModes": []},
        "configOptions": [{"id": "model", "currentValue": "m"}]})
}

fn history() -> io::Result<Vec<Value>> {
    let Some(path) = std::env::var_os("VEGA_TEST_HISTORY") else {
        return Ok(Vec::new());
    };
    let kept = fs::read_to_string(path)?;
    let read = kept.lines().map(serde_json::from_str);
    read.collect::<Result<_, _>>().map_err(Into::into)
}

fn own_screen(session: &str) -> io::Result<()> {
    println!("Two lines, to see where the second one starts:");
    println!("CLAUDE ITSELF on {session}: type a line");
    let mut typed = String::new();
    for byte in io::stdin().lock().bytes() {
        match byte? {
            b'\r' | b'\n' => break,
            byte if byte.is_ascii_control() => {}
            byte => typed.push(char::from(byte)),
        }
    }
    if typed == "crash" {
        #[cfg(unix)]
        leave_the_terminal_raw()?;
        std::process::abort();
    }
    let said = json!({"sessionUpdate": "user_message_chunk", "messageId": "own-screen",
        "content": {"type": "text", "text": typed.trim()}});
    if let Some(path) = std::env::var_os("VEGA_TEST_HISTORY") {
        keep_line(Path::new(&path), &said.to_string())?;
    }
    Ok(())
}

#[cfg(unix)]
fn leave_the_terminal_raw() -> io::Result<()> {
    use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
    let mut modes = tcgetattr(io::stdin())?;
    modes.make_raw();
    tcsetattr(io::stdin(), OptionalActions::Now, &modes)?;
    Ok(())
}

fn serve() -> io::Result<()> {
    if set("VEGA_TEST_DIES") {
        eprintln!("the adapter broke");
        std::process::exit(3);
    }
    if !set("CLAUDE_CODE_EXECUTABLE") {
        eprintln!("the adapter was not told which claude to run");
        std::process::exit(4);
    }
    let mut wire = Wire {
        lines: io::stdin().lock().lines(),
        reads_an_artifact: false,
        has_a_repository: false,
    };
    while let Some(message) = wire.next()? {
        match message["method"].as_str().unwrap_or_default() {
            "initialize" if set("VEGA_TEST_SLOW_START") => {
                std::thread::sleep(Duration::from_millis(400));
                greet(&message)?;
            }
            "initialize" => greet(&message)?,
            "session/new" if set("VEGA_TEST_SIGNED_OUT") => {
                match std::env::var("VEGA_TEST_REFUSAL") {
                    Ok(why) => say(&json!({"jsonrpc": "2.0", "id": message["id"], "error": {
                        "code": -32000, "message": format!("Authentication required: {why}"),
                        "data": {"startupFailureReason": "org_pin_mismatch"}}}))?,
                    Err(_) => refuse(&message, -32000, "Authentication required")?,
                }
            }
            "session/load" if message["params"]["sessionId"] == "damaged" => {
                refuse(&message, -32603, "Internal error")?;
            }
            "session/load" if message["params"]["sessionId"] != SESSION => {
                refuse(&message, -32002, "Resource not found")?;
            }
            "session/load" => {
                for past in history()? {
                    update(past)?;
                }
                reply(&message, opened())?;
            }
            "session/new" => {
                wire.reads_an_artifact =
                    message["params"]["_meta"]["claudeCode"]["options"]["tools"] == json!([]);
                wire.has_a_repository = message["params"]["mcpServers"] != json!([]);
                reply(&message, opened())?;
                update(
                    json!({"sessionUpdate": "available_commands_update", "availableCommands": [
                    {"name": "status-digest", "description": "One line for each worker"},
                    {"name": "compact", "description": "Shorten the conversation", "input": null}]}),
                )?;
            }
            "session/set_mode" => reply(&message, json!({}))?,
            "session/prompt" => wire.prompt(&message)?,
            _ => {}
        }
    }
    Ok(())
}

fn called() -> String {
    std::env::args_os()
        .next()
        .and_then(|path| {
            Path::new(&path)
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

fn adapter_version() -> &'static str {
    if [OLD_ADAPTER, RENAMED_ADAPTER].contains(&called().as_str()) {
        "0.90.0"
    } else {
        "0.120.1"
    }
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let name = called();
    match (name.as_str(), &words[..]) {
        ("old-node", ["--version"]) => println!("v18.20.8"),
        ("node", ["--version"]) => println!("v22.21.0"),
        ("npm", ["install", "--prefix", dir, ..]) => {
            let dist = Path::new(dir).join(PACKAGE);
            fs::create_dir_all(&dist)?;
            fs::write(dist.join("index.js"), words.join(" "))?;
        }
        ("hanging-node", ["--version"]) => std::thread::sleep(Duration::from_secs(60)),
        ("old-claude", ["--version"]) => println!("2.1.100 (Claude Code)"),
        ("node", [_, "--version"]) | (ADAPTER | OLD_ADAPTER, ["--version"]) => {
            println!("{}", adapter_version());
        }
        (_, ["--version"]) => println!("2.1.358 (Claude Code)"),
        (_, ["auth", "login"]) => sign_in_anew(),
        (_, ["auth", "status"]) if set("VEGA_TEST_SIGN_IN") => println!(
            "{}",
            json!({"loggedIn": true, "loginExpiresAt": sign_in(), "email": "MARKED"})
        ),
        (_, [_, "status"]) => std::process::exit(i32::from(name.starts_with("signed-out"))),
        (_, ["--resume", session, ..]) => own_screen(session)?,
        (_, ["exec", ..]) => std::thread::sleep(Duration::from_secs(30)),
        _ => serve()?,
    }
    Ok(())
}
