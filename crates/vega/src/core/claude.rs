use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Agent, Error, Event, Options, Result, tool_detail};

type Asked = Arc<Mutex<HashMap<String, Value>>>;

const KEPT_STDERR: usize = 2000;
const CLOSE_WAIT: Duration = Duration::from_secs(2);
const LAST_WORDS_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug)]
struct Claude {
    child: Arc<Mutex<Child>>,
    stdin: Option<ChildStdin>,
    asked: Asked,
}

pub(super) fn start(options: Options) -> Result<(Box<dyn Agent>, Receiver<Event>)> {
    let mut command = Command::new(options.program("claude"));
    command.args([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
    ]);
    for (flag, value) in [
        ("--resume", &options.resume),
        ("--model", &options.model),
        ("--permission-mode", &options.mode),
        ("--append-system-prompt", &options.system),
    ] {
        if !value.is_empty() {
            command.args([flag, value]);
        }
    }
    command.args(&options.extra);
    if !options.dir.as_os_str().is_empty() {
        command.current_dir(&options.dir);
    }
    options.apply_env(&mut command);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let child = Arc::new(Mutex::new(child));
    let asked: Asked = Arc::default();
    let (events, receiver) = mpsc::channel();

    let (last_words, said) = mpsc::channel();
    thread::spawn(move || {
        let mut tail = Vec::new();
        let mut chunk = [0u8; 4096];
        while let Some(mut read) = stderr
            .as_mut()
            .and_then(|e| e.read(&mut chunk).ok())
            .filter(|n| *n > 0)
        {
            read = read.min(chunk.len());
            tail.extend_from_slice(&chunk[..read]);
            let over = tail.len().saturating_sub(KEPT_STDERR);
            tail.drain(..over);
        }
        let _ = last_words.send(String::from_utf8_lossy(&tail).trim().to_owned());
    });
    let reader_asked = Arc::clone(&asked);
    let reader_child = Arc::clone(&child);
    thread::spawn(move || {
        if let Some(stdout) = stdout {
            read_lines(stdout, &reader_asked, &events);
        }
        let failed = wait(&reader_child).is_some_and(|ok| !ok);
        let why = if failed {
            said.recv_timeout(LAST_WORDS_WAIT).unwrap_or_default()
        } else {
            String::new()
        };
        let _ = events.send(Event::Closed { why });
    });
    Ok((
        Box::new(Claude {
            child,
            stdin,
            asked,
        }),
        receiver,
    ))
}

fn read_lines(stdout: impl Read, asked: &Asked, events: &Sender<Event>) {
    let mut reader = BufReader::with_capacity(1 << 20, stdout);
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        for event in parse(&line, asked) {
            if events.send(event).is_err() {
                return;
            }
        }
    }
}

fn wait(child: &Arc<Mutex<Child>>) -> Option<bool> {
    loop {
        let status = child.lock().ok()?.try_wait().ok()?;
        match status {
            Some(status) => return Some(status.success()),
            None => thread::sleep(Duration::from_millis(20)),
        }
    }
}

pub fn parse(line: &[u8], asked: &Mutex<HashMap<String, Value>>) -> Vec<Event> {
    let Ok(message) = serde_json::from_slice::<Value>(line) else {
        return Vec::new();
    };
    let text = |pointer: &str| {
        message
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    match text("/type").as_str() {
        "system" if text("/subtype") == "init" => {
            vec![Event::Ready {
                session: text("/session_id"),
                model: text("/model"),
                mode: text("/permissionMode"),
            }]
        }
        "stream_event" if text("/event/delta/type") == "text_delta" => {
            vec![Event::Text(text("/event/delta/text"))]
        }
        "assistant" => message
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("tool_use"))
            .map(|part| Event::Tool {
                tool: part
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                detail: tool_detail(part.get("input").unwrap_or(&Value::Null)),
            })
            .collect(),
        "control_request" if text("/request/subtype") == "can_use_tool" => {
            let id = text("/request_id");
            let input = message
                .pointer("/request/input")
                .cloned()
                .unwrap_or(Value::Null);
            let detail = tool_detail(&input);
            if let Ok(mut asked) = asked.lock() {
                asked.insert(id.clone(), input);
            }
            vec![Event::Permission {
                id,
                tool: text("/request/tool_name"),
                detail,
            }]
        }
        "result" => {
            let session = text("/session_id");
            if message.get("is_error").and_then(Value::as_bool) == Some(true) {
                vec![Event::Failed {
                    text: text("/result"),
                    session,
                }]
            } else {
                vec![Event::Done { session }]
            }
        }
        _ => Vec::new(),
    }
}

impl Claude {
    fn write(&mut self, message: &Value) -> Result<()> {
        let stdin = self.stdin.as_mut().ok_or(Error::Stopped)?;
        let mut raw = message.to_string().into_bytes();
        raw.push(b'\n');
        stdin.write_all(&raw)?;
        stdin.flush()?;
        Ok(())
    }
}

impl Agent for Claude {
    fn name(&self) -> &'static str {
        "claude"
    }

    fn send(&mut self, text: &str) -> Result<()> {
        self.write(&json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": text}]}}))
    }

    fn decide(&mut self, id: &str, allow: bool) -> Result<()> {
        let input = self
            .asked
            .lock()
            .ok()
            .and_then(|mut asked| asked.remove(id));
        let input = input.ok_or_else(|| Error::NotAsked(id.to_owned()))?;
        let response = if allow {
            json!({"behavior": "allow", "updatedInput": input})
        } else {
            json!({"behavior": "deny", "message": "The user denied this action."})
        };
        self.write(&json!({"type": "control_response",
            "response": {"subtype": "success", "request_id": id, "response": response}}))
    }

    fn close(&mut self) {
        self.stdin = None;
        let deadline = Instant::now() + CLOSE_WAIT;
        loop {
            let Ok(mut child) = self.child.lock() else {
                return;
            };
            match child.try_wait() {
                Ok(None) if Instant::now() < deadline => {}
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                _ => return,
            }
            drop(child);
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Claude {
    fn drop(&mut self) {
        self.close();
    }
}
