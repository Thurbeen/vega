use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::fleet::Client;
use crate::text::clean;

pub const SCRATCH_STORE: &str =
    "version = 1\n[data]\ndir = \"data\"\n[runtime]\nkind = \"fake\"\ndir = \"fake-host\"\n";
const AGENTS: [&str; 2] = ["claude", "codex"];
const STATUS_WAIT: Duration = Duration::from_secs(15);
const INSTALL_FLEET: &str = if cfg!(windows) {
    "& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Thurbeen/thurbox/main/scripts/install.ps1))) -FleetOnly (run it yourself: VEGA installs nothing)"
} else {
    "curl -fsSL https://raw.githubusercontent.com/Thurbeen/thurbox/main/scripts/install.sh | sh -s -- --fleet-only (run it yourself: VEGA installs nothing)"
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gap {
    Fleet,
    Store,
    Agent,
    SignIn,
    Forge,
    Vega,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub gap: Gap,
    pub title: String,
    pub detail: String,
    pub command: String,
    pub ok: bool,
    pub can_fix: bool,
}

impl Check {
    pub fn lack(&self) -> String {
        let how = if self.can_fix {
            "To fix it, run `vega setup` and say yes to:"
        } else {
            "To fix it, run:"
        };
        format!(
            "Still missing: {}. {} {how} {}",
            self.title, self.detail, self.command
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub checks: Vec<Check>,
    pub agents: Vec<String>,
    pub scratch: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Programs {
    pub named: BTreeMap<String, PathBuf>,
    pub on_path: bool,
}

impl Programs {
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        if let Some(named) = self.named.get(name) {
            return Some(named.clone());
        }
        if !self.on_path {
            return None;
        }
        let path = std::env::var_os("PATH")?;
        let endings: &[&str] = if cfg!(windows) {
            &[".exe", ".cmd", ".bat", ""]
        } else {
            &[""]
        };
        std::env::split_paths(&path)
            .filter(|dir| !dir.as_os_str().is_empty())
            .flat_map(|dir| {
                endings
                    .iter()
                    .map(move |end| dir.join(format!("{name}{end}")))
            })
            .find(|candidate| runs(candidate))
    }
}

fn runs(path: &Path) -> bool {
    let Ok(info) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        info.is_file() && info.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        info.is_file()
    }
}

fn answers_yes(program: &Path, args: &[&str]) -> bool {
    let started = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = started else {
        return false;
    };
    let deadline = Instant::now() + STATUS_WAIT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

fn check(gap: Gap, title: &str, ok: bool, detail: String, command: &str) -> Check {
    Check {
        gap,
        title: title.to_owned(),
        detail: clean(&detail),
        command: command.to_owned(),
        ok,
        can_fix: false,
    }
}

fn shown(config: &Path) -> String {
    let name = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    clean(&format!(
        "…/{}/{}",
        name(config.parent()),
        name(Some(config))
    ))
}

pub fn look(client: &Client, parent: &str, guessed: bool, programs: &Programs) -> Found {
    let mut checks = Vec::new();
    let version = client.version().unwrap_or_default();
    checks.push(check(
        Gap::Fleet,
        "Fleet",
        version.starts_with("fleet 3."),
        if version.is_empty() {
            "Fleet runs your workers, each in its own session. It is not installed.".to_owned()
        } else {
            version
        },
        INSTALL_FLEET,
    ));

    let tasks = client.tasks();
    let scratch = client.fake();
    let shown = shown(client.config());
    let mut store = check(
        Gap::Store,
        "Fleet store",
        tasks.is_ok(),
        format!("The store is where Fleet keeps every Task. {shown} does not exist yet."),
        "",
    );
    store.command = format!("write {shown} (scratch, fake runtime: no agent starts)");
    let missing = !client.config().exists();
    match &tasks {
        Ok(tasks) => {
            store.detail = format!(
                "{shown} holds {}",
                crate::text::count(tasks.len(), "Task", "Tasks")
            )
        }
        Err(_) if missing && guessed => {
            store.command =
                "fleet init (run it yourself: this is Fleet's own config, VEGA does not write it)"
                    .to_owned();
        }
        Err(_) if missing => store.can_fix = true,
        Err(why) => {
            store.detail = clean(&format!("Fleet could not read the store: {why}"));
            store.command = "fleet doctor (run it yourself)".to_owned();
        }
    }
    checks.push(store);

    let found: Vec<(String, PathBuf)> = AGENTS
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), programs.find(name)?)))
        .collect();
    let agents: Vec<String> = found.iter().map(|(name, _)| name.clone()).collect();
    checks.push(check(
        Gap::Agent,
        "An agent",
        !found.is_empty(),
        if found.is_empty() {
            "VEGA needs one coding agent, such as Claude Code or Codex. None is on PATH.".to_owned()
        } else {
            format!("{} on this machine", agents.join(" and "))
        },
        "the agent's own installer (run it yourself: VEGA installs nothing)",
    ));

    let mut sign_in = check(
        Gap::SignIn,
        "Its sign-in",
        true,
        "signed in; VEGA asked the agent's own status command and read no secret".to_owned(),
        "",
    );
    match found.first() {
        Some((name, program)) => {
            let (status, login): (&[&str], &str) = if name == "codex" {
                (&["login", "status"], "codex login")
            } else {
                (&["auth", "status"], "claude auth login")
            };
            if !answers_yes(program, status) {
                sign_in.ok = false;
                sign_in.detail = format!(
                    "{name} is not signed in. Sign-in stays with its own command; VEGA never sees the secret."
                );
                sign_in.command = format!("{login} (run it yourself in another terminal)");
            }
        }
        None => {
            sign_in.ok = false;
            sign_in.detail = "No agent to ask yet.".to_owned();
            sign_in.command = "install an agent first, then press r".to_owned();
        }
    }
    checks.push(sign_in);

    let forge = programs
        .find("gh")
        .is_some_and(|gh| answers_yes(&gh, &["auth", "status"]));
    checks.push(check(
        Gap::Forge,
        "Forge access",
        forge,
        if forge {
            "gh is signed in, so workers can open draft pull requests".to_owned()
        } else {
            "Workers open pull requests with gh. It is missing or not signed in.".to_owned()
        },
        "gh auth login (run it yourself in another terminal)",
    ));

    let mut vega = check(
        Gap::Vega,
        "Your VEGA",
        false,
        "VEGA is itself one Task in Fleet. This store has none yet.".to_owned(),
        "",
    );
    vega.command = format!("fleet apply the Task {} in this store", clean(parent));
    if let Ok(tasks) = &tasks {
        vega.can_fix = scratch;
        if !scratch {
            vega.command = "the VEGA installer (run it yourself: here VEGA creates its Task only in a scratch store)".to_owned();
        }
        if tasks.iter().any(|task| task.name() == parent) {
            vega.ok = true;
            vega.detail = format!(
                "Already here: its instructions, private files and {} stay as they are",
                crate::text::count(tasks.len() - 1, "Task", "Tasks")
            );
        }
    }
    checks.push(vega);

    Found {
        checks,
        agents,
        scratch,
    }
}

fn write_store(config: &Path) -> io::Result<()> {
    if let Some(dir) = config.parent() {
        let mut private = fs::DirBuilder::new();
        private.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            private.mode(0o700);
        }
        private.create(dir)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(config)?.write_all(SCRATCH_STORE.as_bytes())
}

pub fn fix(
    client: &Client,
    parent: &str,
    gap: Gap,
    guessed: bool,
    harness: &str,
) -> Result<(), String> {
    match gap {
        Gap::Store if guessed => {
            Err("VEGA does not write Fleet's own config: run fleet init".to_owned())
        }
        Gap::Store => write_store(client.config()).map_err(|why| why.to_string()),
        Gap::Vega if !client.fake() => {
            Err("VEGA creates its Task only in a scratch store on the fake runtime".to_owned())
        }
        Gap::Vega => {
            let harness = if harness == "stand-in" {
                "claude"
            } else {
                harness
            };
            client
                .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
                    "metadata": {"name": parent},
                    "spec": {"harness": harness, "brief": "You are VEGA (scratch store).",
                        "workspace": [], "dispatch": true}}))
                .and_then(|()| client.reconcile())
                .map_err(|why| why.to_string())
        }
        _ => Err("VEGA does not run that fix".to_owned()),
    }
}
