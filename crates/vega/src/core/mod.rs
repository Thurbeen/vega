mod acp;
mod adapter;
mod codex;
mod process;
mod programs;
mod replay;
mod stand_in;

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::files::Kind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Ready {
        session: String,
        model: String,
        mode: String,
    },
    Mode(String),
    Commands(Vec<Command>),
    Lost {
        session: String,
        why: String,
    },
    Withdrawn {
        id: String,
    },
    Apart,
    Past(Vec<Past>),
    Unready {
        why: String,
    },
    SignedOut {
        why: String,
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
        always: Option<String>,
    },
    Question {
        id: String,
        asks: Vec<Ask>,
    },
    Usage(Usage),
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

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Usage {
    pub read: u64,
    pub cached: u64,
    pub written: u64,
    pub micro_dollars: u64,
}

impl Usage {
    pub fn since(self, before: Self) -> Self {
        Self {
            read: self.read.saturating_sub(before.read),
            cached: self.cached.saturating_sub(before.cached),
            written: self.written.saturating_sub(before.written),
            micro_dollars: self.micro_dollars.saturating_sub(before.micro_dollars),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Past {
    Typed(String),
    Said(String),
    Tool(String),
    Answered {
        header: String,
        question: String,
        answer: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub about: String,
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

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Answer {
    pub picked: Vec<String>,
    pub typed: String,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Once,
    Always,
    Deny,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no adapter for agent {0:?} (have claude, codex, stand-in)")]
    Unknown(String),
    #[error("no open permission request {0}")]
    NotAsked(String),
    #[error("{0}")]
    Unsupported(&'static str),
    #[error("{0}")]
    Unready(String),
    #[error("the agent is not running")]
    Stopped,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub trait Agent: Send + std::fmt::Debug {
    fn name(&self) -> &'static str;
    fn send(&mut self, text: &str) -> Result<()>;
    fn send_with(&mut self, text: &str, _pictures: &[PathBuf]) -> Result<()> {
        self.send(text)
    }
    fn show(&mut self, _picture: &str, _text: &str) -> Result<()> {
        Err(Error::Unsupported("this agent sees no pictures"))
    }
    fn decide(&mut self, id: &str, verdict: Verdict) -> Result<()>;
    fn answer(&mut self, _id: &str, _answers: Option<Vec<Answer>>) -> Result<()> {
        Err(Error::Unsupported("this agent asks no questions"))
    }
    fn interrupt(&mut self) -> Result<()> {
        Err(Error::Unsupported("this agent cannot stop a turn"))
    }
    fn close(&mut self);
}

const OWN_SERVER: &str = "vega";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnTools {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub names: &'static [&'static str],
}

impl OwnTools {
    fn full_names(&self) -> impl Iterator<Item = String> {
        self.names
            .iter()
            .map(|name| format!("mcp__{OWN_SERVER}__{name}"))
    }

    pub fn holds(&self, tool: &str) -> bool {
        self.full_names().any(|name| name == tool)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir: PathBuf,
    pub resume: String,
    pub model: String,
    pub mode: String,
    pub system: String,
    pub env: Vec<(String, String)>,
    pub tools: Vec<String>,
    pub sealed: bool,
    pub own_tools: Option<OwnTools>,
    pub may_read: Vec<PathBuf>,
    pub programs: Programs,
}

impl Options {
    fn program(&self, name: &str) -> PathBuf {
        self.programs
            .find(name)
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
        "claude" => acp::start(&CLAUDE, options),
        "codex" => Ok(codex::start(options)),
        "stand-in" => Ok(stand_in::start(options)),
        other => Err(Error::Unknown(other.to_owned())),
    }
}

pub fn opens(name: &str) -> &'static [Kind] {
    match name {
        "claude" => &[Kind::Picture, Kind::Pdf, Kind::Text],
        "codex" => &[Kind::Picture, Kind::Text],
        _ => &[],
    }
}

pub fn own_screen(options: &Options) -> std::process::Command {
    let mut command = std::process::Command::new(options.program(CLAUDE.agent));
    command.args(["--resume", &options.resume]);
    if !options.model.is_empty() {
        command.args(["--model", &options.model]);
    }
    command.current_dir(&options.dir);
    options.apply_env(&mut command);
    command
}

pub use adapter::{CLAUDE, NODE};
pub use codex::parse as parse_codex;
pub use programs::{Programs, Version, finishes, output_of, status_says_yes};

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
