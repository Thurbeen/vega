use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use super::programs::{Programs, Version, answers_yes};

pub const NODE: Version = Version(22, 0, 0);
const INSTALL_WAIT: Duration = Duration::from_secs(600);

#[derive(Debug)]
pub struct Adapter {
    pub agent: &'static str,
    pub name: &'static str,
    pub package: &'static str,
    pub tested: Version,
    pub agent_from: Version,
    pub agent_env: &'static str,
    pub wants: &'static str,
    pub locked: &'static str,
}

pub const CLAUDE: Adapter = Adapter {
    agent: "claude",
    name: "claude-agent-acp",
    package: "@agentclientprotocol/claude-agent-acp",
    tested: Version(0, 120, 1),
    agent_from: Version(2, 1, 327),
    agent_env: "CLAUDE_CODE_EXECUTABLE",
    wants: include_str!("../../adapter/package.json"),
    locked: include_str!("../../adapter/package-lock.json"),
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    program: PathBuf,
    args: Vec<OsString>,
}

impl Start {
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        command
    }
}

impl Adapter {
    pub fn find(&self, programs: &Programs) -> Option<Start> {
        let plain = |program| Start {
            program,
            args: Vec::new(),
        };
        if let Some(named) = programs.named.get(self.name) {
            return Some(plain(named.clone()));
        }
        let script = programs
            .adapters
            .join("node_modules")
            .join(self.package)
            .join("dist")
            .join("index.js");
        if script.is_file()
            && let Some(node) = programs.find("node")
        {
            return Some(Start {
                program: node,
                args: vec![script.into()],
            });
        }
        programs.find(self.name).map(plain)
    }

    pub fn wanted(&self) -> String {
        format!("{}@{}", self.package, self.tested)
    }

    pub fn install(&self, programs: &Programs) -> Result<(), String> {
        let npm = programs.find("npm").ok_or("npm is not on PATH")?;
        let into = &programs.adapters;
        std::fs::create_dir_all(into).map_err(|why| why.to_string())?;
        for (name, text) in [
            ("package.json", self.wants),
            ("package-lock.json", self.locked),
        ] {
            std::fs::write(into.join(name), text).map_err(|why| why.to_string())?;
        }
        let mut command = Command::new(npm);
        command.current_dir(into).args([
            "ci",
            "--omit=optional",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
        ]);
        if answers_yes(&mut command, INSTALL_WAIT) {
            Ok(())
        } else {
            Err(format!("npm could not install {}", self.wanted()))
        }
    }

    pub fn missing(&self) -> String {
        format!(
            "{}'s adapter, {}, is not installed. `vega setup` installs it after a yes",
            self.agent, self.name
        )
    }

    pub fn too_old(&self, found: &str) -> String {
        format!(
            "{}'s adapter, {} {found}, is older than {}, the one VEGA works with. `vega setup` installs that one after a yes",
            self.agent, self.name, self.tested
        )
    }
}
