mod claude;
mod codex;
mod stand_in;

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Ready {
        session: String,
        model: String,
        mode: String,
    },
    Text(String),
    Tool {
        tool: String,
        detail: String,
    },
    Permission {
        id: String,
        tool: String,
        detail: String,
    },
    Question {
        id: String,
        asks: Vec<Ask>,
    },
    Done {
        session: String,
    },
    Failed {
        text: String,
        session: String,
    },
    Closed {
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub header: String,
    pub question: String,
    pub options: Vec<Choice>,
    pub several: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub description: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no adapter for agent {0:?} (have claude, codex, stand-in)")]
    Unknown(String),
    #[error("no open permission request {0}")]
    NotAsked(String),
    #[error("{0}")]
    Unsupported(&'static str),
    #[error("the agent is not running")]
    Stopped,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub trait Agent: Send + std::fmt::Debug {
    fn name(&self) -> &'static str;
    fn send(&mut self, text: &str) -> Result<()>;
    fn decide(&mut self, id: &str, allow: bool) -> Result<()>;
    fn answer(&mut self, _id: &str, _answers: Option<Vec<(String, String)>>) -> Result<()> {
        Err(Error::Unsupported("this agent asks no questions"))
    }
    fn interrupt(&mut self) -> Result<()> {
        Err(Error::Unsupported("this agent cannot stop a turn"))
    }
    fn close(&mut self);
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir: PathBuf,
    pub resume: String,
    pub model: String,
    pub mode: String,
    pub system: String,
    pub env: Vec<(String, String)>,
    pub extra: Vec<String>,
    pub programs: BTreeMap<String, PathBuf>,
}

impl Options {
    fn program(&self, name: &str) -> PathBuf {
        self.programs
            .get(name)
            .cloned()
            .unwrap_or_else(|| PathBuf::from(name))
    }

    fn apply_env(&self, command: &mut std::process::Command) {
        command
            .env_remove("CLAUDECODE")
            .env_remove("CLAUDE_CODE_ENTRYPOINT");
        for (key, value) in &self.env {
            command.env(key, value);
        }
    }
}

pub fn start(name: &str, options: Options) -> Result<(Box<dyn Agent>, Receiver<Event>)> {
    match name {
        "claude" => claude::start(options),
        "codex" => Ok(codex::start(options)),
        "stand-in" => Ok(stand_in::start(options)),
        other => Err(Error::Unknown(other.to_owned())),
    }
}

pub use claude::parse as parse_claude;
pub use codex::parse as parse_codex;

pub fn tool_detail(input: &Value) -> String {
    let Some(fields) = input.as_object() else {
        return String::new();
    };
    const MAIN: [&str; 7] = [
        "command",
        "file_path",
        "path",
        "pattern",
        "url",
        "query",
        "prompt",
    ];
    let main = MAIN
        .iter()
        .find(|key| fields.get(**key).is_some_and(Value::is_string));
    let mut lines: Vec<String> = main
        .and_then(|key| fields[*key].as_str())
        .map(str::to_owned)
        .into_iter()
        .collect();
    let mut rest: Vec<&String> = fields
        .keys()
        .filter(|key| Some(&key.as_str()) != main)
        .collect();
    rest.sort();
    lines.extend(
        rest.into_iter()
            .map(|key| format!("{key}: {}", fields[key])),
    );
    lines.join("\n")
}
