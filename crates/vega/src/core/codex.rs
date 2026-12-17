use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::Value;

use super::{Agent, Error, Event, Options, Result};

const MODEL: &str = "codex default";
const MODE: &str = "sandbox read-only";

#[derive(Debug)]
struct Codex {
    options: Options,
    events: Sender<Event>,
    thread_id: Arc<Mutex<String>>,
    child: Arc<Mutex<Option<Child>>>,
}

pub(super) fn start(options: Options) -> (Box<dyn Agent>, Receiver<Event>) {
    let (events, receiver) = mpsc::channel();
    let _ = events.send(Event::Ready {
        session: options.resume.clone(),
        model: MODEL.to_owned(),
        mode: MODE.to_owned(),
    });
    let thread_id = Arc::new(Mutex::new(options.resume.clone()));
    (
        Box::new(Codex {
            options,
            events,
            thread_id,
            child: Arc::default(),
        }),
        receiver,
    )
}

pub fn parse(line: &[u8], thread_id: &Mutex<String>) -> Vec<Event> {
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
    let session = || thread_id.lock().map(|id| id.clone()).unwrap_or_default();
    match (text("/type").as_str(), text("/item/type").as_str()) {
        ("thread.started", _) => {
            let id = text("/thread_id");
            if let Ok(mut known) = thread_id.lock() {
                known.clone_from(&id);
            }
            vec![Event::Ready {
                session: id,
                model: MODEL.to_owned(),
                mode: MODE.to_owned(),
            }]
        }
        ("item.completed", "agent_message") => vec![Event::Text(text("/item/text"))],
        ("item.completed", "command_execution") => vec![Event::Tool {
            tool: "shell".to_owned(),
            detail: text("/item/command"),
        }],
        ("turn.completed", _) => vec![Event::Done { session: session() }],
        ("turn.failed", _) => vec![Event::Failed {
            text: text("/error/message"),
            session: session(),
        }],
        _ => Vec::new(),
    }
}

impl Agent for Codex {
    fn name(&self) -> &'static str {
        "codex"
    }

    fn send(&mut self, text: &str) -> Result<()> {
        let mut command = Command::new(self.options.program("codex"));
        command.args(["exec", "--json", "-s", "read-only", "--skip-git-repo-check"]);
        if !self.options.model.is_empty() {
            command.args(["-m", &self.options.model]);
        }
        let thread_id = self
            .thread_id
            .lock()
            .map(|id| id.clone())
            .unwrap_or_default();
        if !thread_id.is_empty() {
            command.args(["resume", &thread_id]);
        }
        command.args(["--", text]);
        if !self.options.dir.as_os_str().is_empty() {
            command.current_dir(&self.options.dir);
        }
        self.options.apply_env(&mut command);
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take();
        if let Ok(mut slot) = self.child.lock() {
            *slot = Some(child);
        }
        let (events, known, slot) = (
            self.events.clone(),
            Arc::clone(&self.thread_id),
            Arc::clone(&self.child),
        );
        thread::spawn(move || {
            let mut ended = false;
            for line in stdout
                .into_iter()
                .flat_map(|out| BufReader::new(out).split(b'\n'))
                .map_while(|l| l.ok())
            {
                for event in parse(&line, &known) {
                    ended |= matches!(event, Event::Done { .. } | Event::Failed { .. });
                    let _ = events.send(event);
                }
            }
            if let Some(mut child) = slot.lock().ok().and_then(|mut slot| slot.take()) {
                let _ = child.wait();
            }
            if !ended {
                let session = known.lock().map(|id| id.clone()).unwrap_or_default();
                let _ = events.send(Event::Failed {
                    text: "codex ended without finishing the turn".to_owned(),
                    session,
                });
            }
        });
        Ok(())
    }

    fn decide(&mut self, _id: &str, _allow: bool) -> Result<()> {
        Err(Error::Unsupported(
            "codex exec asks no approvals: its sandbox decides; approvals need codex app-server",
        ))
    }

    fn close(&mut self) {
        if let Some(mut child) = self.child.lock().ok().and_then(|mut slot| slot.take()) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Codex {
    fn drop(&mut self) {
        self.close();
    }
}
