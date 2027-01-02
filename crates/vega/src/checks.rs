use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use serde_json::json;

use crate::core::{CLAUDE, NODE, Programs, Version, status_says_yes};
use crate::fleet::Client;
use crate::paths::on_store;
use crate::plans_with;
use crate::supplies::{self, Supplies};
use crate::text::clean;

pub const SCRATCH_STORE: &str =
    "version = 1\n[data]\ndir = \"data\"\n[runtime]\nkind = \"fake\"\ndir = \"fake-host\"\n";
const AGENTS: [&str; 2] = ["claude", "codex"];
const INSTALL_FLEET: &str = if cfg!(windows) {
    "& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Thurbeen/thurbox/main/scripts/install.ps1))) -FleetOnly (run it yourself)"
} else {
    "curl -fsSL https://raw.githubusercontent.com/Thurbeen/thurbox/main/scripts/install.sh | sh -s -- --fleet-only (run it yourself)"
};
const THURSTACK_SETUP: &str = "thurstack's setup script. It puts Fleet, jq, Node, gh, thurview and the skills into your home folder, adds thurstack to Fleet's config, and with a new Fleet starts it as your user service";
const FLEET_FROM: Version = Version(3, 45, 0);
const MANAGED: bool = cfg!(unix);
const SYSTEM: [&str; 3] = ["curl", "git", "tmux"];
const NO_PACKAGE_MANAGER: &str = if cfg!(target_os = "macos") {
    "Homebrew's own installer, from https://brew.sh (run it yourself, then open VEGA again)"
} else {
    "your system's package manager (run it yourself)"
};
const GIT_OF_MACOS: &str = "/usr/bin/git";
const SKILLS: [&str; 2] = ["thurstack", "fleet-worker"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Gap {
    System,
    Fleet,
    Tools,
    Plugin,
    Store,
    Service,
    Agent,
    Adapter,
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
    pub run: String,
    pub ok: bool,
    pub can_fix: bool,
    pub comes_later: bool,
    pub needed: bool,
}

impl Check {
    pub fn lack(&self) -> String {
        let how = if self.can_fix {
            "To fix it, run `vega setup` and say yes to:"
        } else if self.comes_later {
            "VEGA does it once the parts before it are there:"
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

fn check(gap: Gap, title: &str, ok: bool, detail: String, command: &str) -> Check {
    Check {
        gap,
        title: title.to_owned(),
        detail: clean(&detail),
        command: command.to_owned(),
        run: String::new(),
        ok,
        can_fix: false,
        comes_later: false,
        needed: true,
    }
}

fn without_words(command: &str) -> String {
    command.trim_end_matches(" (run it yourself)").to_owned()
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

fn system(programs: &Programs) -> Check {
    let missing = missing_packages(programs);
    let mut system = check(
        Gap::System,
        "System packages",
        missing.is_empty(),
        if missing.is_empty() {
            SYSTEM.join(", ")
        } else {
            format!(
                "VEGA and Fleet need these from your system: {}.",
                missing.join(", ")
            )
        },
        "",
    );
    if !system.ok {
        let commands = supplies::package_commands(&missing);
        let needs_no_root = commands.iter().any(|command| command[0] == "brew");
        system.can_fix = needs_no_root || (!commands.is_empty() && is_root(programs));
        let sudo = if system.can_fix { "" } else { "sudo " };
        let lines: Vec<String> = commands
            .iter()
            .map(|command| format!("{sudo}{}", command.join(" ")))
            .collect();
        system.command = if lines.is_empty() {
            NO_PACKAGE_MANAGER.to_owned()
        } else {
            lines.join(" && ")
        };
        if !lines.is_empty() {
            system.run.clone_from(&system.command);
        }
    }
    system
}

fn missing_packages(programs: &Programs) -> Vec<&'static str> {
    let node_came_alone = has_node(programs) && programs.find("npm").is_none();
    SYSTEM
        .into_iter()
        .filter(|name| {
            programs
                .find(name)
                .is_none_or(|found| only_offers_git(&found))
        })
        .chain(node_came_alone.then_some("npm"))
        .collect()
}

fn only_offers_git(found: &Path) -> bool {
    cfg!(target_os = "macos")
        && found
            .canonicalize()
            .is_ok_and(|real| real == Path::new(GIT_OF_MACOS))
        && !Command::new("xcode-select")
            .arg("-p")
            .output()
            .is_ok_and(|said| said.status.success())
}

fn has_node(programs: &Programs) -> bool {
    programs
        .find("node")
        .is_some_and(|node| has_newer_node_at(&node))
}

fn has_node_at_home() -> bool {
    std::env::home_dir().is_some_and(|home| has_newer_node_at(&home.join(".local/bin/node")))
}

fn has_newer_node_at(node: &Path) -> bool {
    Version::of(&mut Command::new(node)).is_some_and(|node| node >= NODE)
}

fn plugin(config: &Path) -> Check {
    let ok = fs::read_to_string(config)
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|config| {
            config
                .get("plugins")
                .is_some_and(|plugins| plugins.get("thurstack").is_some())
        });
    let mut plugin = check(
        Gap::Plugin,
        "thurstack in Fleet's config",
        ok,
        if ok {
            "Fleet runs thurstack's plugin".to_owned()
        } else {
            "thurstack's playbooks run as a plugin of Fleet. Your Fleet config does not name it, and VEGA leaves adding it to you.".to_owned()
        },
        &supplies::thurstack_setup(),
    );
    plugin.needed = false;
    plugin
}

fn is_root(programs: &Programs) -> bool {
    programs.find("id").is_some_and(|id| {
        Command::new(id)
            .arg("-u")
            .output()
            .is_ok_and(|said| said.stdout.trim_ascii() == b"0")
    })
}

fn tools(programs: &Programs) -> Check {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let has_skills = |folder: &str| {
        SKILLS.iter().all(|skill| {
            home.join(folder)
                .join("skills")
                .join(skill)
                .join("SKILL.md")
                .is_file()
        })
    };
    let has_thurstack = has_skills(".agents") && has_skills(".claude");
    let missing: Vec<&str> = [
        ("jq", programs.find("jq").is_some()),
        ("Node", has_node(programs)),
        ("thurstack's skills", has_thurstack),
    ]
    .into_iter()
    .filter_map(|(name, here)| (!here).then_some(name))
    .collect();
    let lacks_only_thurstack = !has_thurstack && missing.len() == 1;
    let mut tools = check(
        Gap::Tools,
        "thurstack and its tools",
        missing.is_empty(),
        if missing.is_empty() {
            "jq, Node and the skills your workers run".to_owned()
        } else if lacks_only_thurstack {
            "thurstack gives your workers playbooks to plan, build, review and publish. VEGA works without it.".to_owned()
        } else {
            format!(
                "VEGA and your workers use them. Missing: {}.",
                missing.join(", ")
            )
        },
        THURSTACK_SETUP,
    );
    tools.can_fix = !tools.ok;
    tools.needed = !lacks_only_thurstack;
    if !has_node(programs) && has_node_at_home() {
        tools.can_fix = false;
        tools.detail =
            "Node is in ~/.local/bin, and an older one comes before it on your PATH.".to_owned();
        tools.command =
            "export PATH=\"$HOME/.local/bin:$PATH\" (run it, and add it at the end of your shell's profile)"
                .to_owned();
        tools.run = "export PATH=\"$HOME/.local/bin:$PATH\"".to_owned();
    }
    tools
}

pub fn look(
    client: &Client,
    parent: &str,
    guessed: bool,
    programs: &Programs,
    supplies: &Supplies,
) -> Found {
    let mut checks = Vec::new();
    let only_a_try = client.fake() || (!guessed && !client.config().exists());
    let managed = MANAGED && !only_a_try;
    if managed {
        checks.push(system(programs));
    }
    let agent_at = checks.len();
    let version = client.version().unwrap_or_default();
    let mut fleet = check(
        Gap::Fleet,
        "Fleet",
        version.starts_with("fleet 3."),
        if version.is_empty() {
            "Fleet runs your workers, each in its own session. It is not installed.".to_owned()
        } else {
            version
        },
        INSTALL_FLEET,
    );
    if managed {
        let number = fleet.detail.strip_prefix("fleet ").and_then(Version::read);
        if number.is_some_and(|number| number < FLEET_FROM) {
            fleet.ok = false;
            fleet.detail = format!(
                "VEGA needs Fleet {FLEET_FROM} or newer. {} is installed, and updating it is yours to do: your workers run on it.",
                fleet.detail
            );
            fleet.run = without_words(INSTALL_FLEET);
        } else if number.is_some() && !fleet.ok {
            fleet.detail = format!("VEGA works with Fleet 3. {} is installed.", fleet.detail);
        } else if !fleet.ok {
            fleet.can_fix = true;
            fleet.command = THURSTACK_SETUP.to_owned();
        }
    } else if !fleet.ok {
        fleet.run = without_words(INSTALL_FLEET);
    }
    let has_fleet = fleet.ok;
    let mut brings_node = false;
    let mut runs_thurstack = false;
    let keeps_fleet = !fleet.ok && !fleet.can_fix;
    checks.push(fleet);
    if managed {
        let mut tools = tools(programs);
        runs_thurstack = tools.ok;
        tools.comes_later = tools.can_fix && keeps_fleet;
        tools.can_fix &= !keeps_fleet;
        brings_node = tools.can_fix || tools.comes_later;
        checks.push(tools);
    }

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
        Err(_) if missing && guessed && managed => {
            store.command = "fleet init".to_owned();
            store.can_fix = has_fleet;
            store.comes_later = !has_fleet && !keeps_fleet;
        }
        Err(_) if missing && guessed => {
            store.command =
                "fleet init (run it yourself: this is Fleet's own config, VEGA does not write it)"
                    .to_owned();
            store.run = "fleet init".to_owned();
        }
        Err(_) if missing => store.can_fix = true,
        Err(why) => {
            store.detail = clean(&format!("Fleet could not read the store: {why}"));
            store.command = "fleet doctor (run it yourself)".to_owned();
            store.run = "fleet doctor".to_owned();
        }
    }
    let has_store = store.ok;
    let gets_store = store.can_fix || store.comes_later;
    checks.push(store);
    if has_store && runs_thurstack {
        checks.push(plugin(client.config()));
    }

    let found: Vec<(String, PathBuf)> = AGENTS
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), programs.find(name)?)))
        .collect();
    let agents: Vec<String> = found.iter().map(|(name, _)| name.clone()).collect();
    let mut agent = check(
        Gap::Agent,
        "An agent",
        !found.is_empty(),
        if found.is_empty() {
            "VEGA needs one coding agent, such as Claude Code or Codex. None is on PATH.".to_owned()
        } else {
            format!("{} on this machine", agents.join(" and "))
        },
        "the agent's own installer (run it yourself)",
    );
    if managed && programs.find(CLAUDE.agent).is_none() {
        agent.ok = false;
        agent.can_fix = true;
        agent.detail = match agents.first() {
            Some(other) => format!(
                "VEGA itself talks through Claude Code, and {other} is here. Claude Code is not installed."
            ),
            None => "VEGA talks through Claude Code. It is not installed.".to_owned(),
        };
        agent.command = "Claude Code's own installer, from https://claude.ai/install.sh".to_owned();
    }
    checks.insert(agent_at, agent);

    if let Some(claude) = programs.find(CLAUDE.agent) {
        checks.push(adapter(programs, &claude, brings_node));
    } else if managed && adapter_version(programs).is_none_or(|found| found < CLAUDE.tested) {
        let mut adapter = check(
            Gap::Adapter,
            "Its adapter",
            false,
            "VEGA talks to Claude Code through it.".to_owned(),
            &install_adapter(),
        );
        adapter.comes_later = true;
        checks.push(adapter);
    }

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
            if !status_says_yes(program, status) {
                sign_in.ok = false;
                sign_in.detail = format!(
                    "{name} is not signed in. Sign-in stays with its own command; VEGA never sees the secret."
                );
                sign_in.command = format!("{login} (run it yourself in another terminal)");
                sign_in.run = login.to_owned();
            }
        }
        None => {
            sign_in.ok = false;
            sign_in.detail = "No agent to ask yet.".to_owned();
            sign_in.command = "install an agent first, then run `vega setup` again".to_owned();
        }
    }
    checks.push(sign_in);

    let gh = programs.find("gh");
    let no_gh = gh.is_none();
    let forge = gh.is_some_and(|gh| status_says_yes(&gh, &["auth", "status"]));
    let mut gh = check(
        Gap::Forge,
        "Forge access",
        forge,
        if forge {
            "gh is signed in, so workers can open draft pull requests".to_owned()
        } else if no_gh {
            "Workers open pull requests with gh. It is not installed.".to_owned()
        } else {
            "Workers open pull requests with gh. It is not signed in.".to_owned()
        },
        "gh auth login (run it yourself in another terminal)",
    );
    gh.needed = false;
    if managed && no_gh && !keeps_fleet && supplies::wants_github() {
        gh.can_fix = true;
        gh.command = THURSTACK_SETUP.to_owned();
    }
    checks.push(gh);

    checks.extend(service(client, programs));

    let mut vega = check(
        Gap::Vega,
        "Your VEGA",
        false,
        "VEGA is itself one Task in Fleet. This store has none yet.".to_owned(),
        "",
    );
    let installs = managed && supplies.has_installer();
    vega.comes_later = installs && gets_store;
    vega.command = if installs && tasks.is_err() && !gets_store {
        "vega setup again, once the parts before it are there".to_owned()
    } else if installs {
        format!("VEGA's installer, for the Task {}", clean(parent))
    } else {
        format!("fleet apply the Task {} in this store", clean(parent))
    };
    if installs {
        vega.detail.push_str(
            " Its installer adds [forge.hosts] to Fleet's config when that names no forge.",
        );
    }
    if let Ok(tasks) = &tasks {
        vega.can_fix = scratch || installs;
        if !vega.can_fix {
            vega.command = if managed {
                format!(
                    "./install.sh --harness vega --name {} in a checkout of VEGA, or this setup from the whole release archive, unpacked in a folder of its own (this program is without its files)",
                    clean(parent)
                )
            } else {
                "the VEGA installer (run it yourself: here VEGA creates its Task only in a scratch store)".to_owned()
            };
        }
        let own = tasks.iter().find(|task| task.name() == parent);
        if own.is_some_and(|own| own.status.is_given_up() && own.status.never_talked()) {
            vega.can_fix = false;
            vega.detail = format!(
                "Fleet tried to start its session {} several times, and it ended each time. No conversation is in it. Remove it, and VEGA makes a new one.",
                clean(parent)
            );
            let delete = format!("fleet delete task {}", clean(parent));
            vega.run = on_store(&delete, client.config());
            vega.command.clone_from(&vega.run);
        } else if let Some(own) = own {
            vega.ok = true;
            vega.detail = format!(
                "Already here: its instructions, private files and {} stay as they are",
                crate::text::count(tasks.len() - 1, "Task", "Tasks")
            );
            if let Some(plans) = own
                .metadata
                .labels
                .get(plans_with::LABEL)
                .filter(|plans| !plans.is_empty())
            {
                vega.detail.push_str(&format!(". Plans: {}", clean(plans)));
            }
        }
    }
    checks.push(vega);

    Found {
        checks,
        agents,
        scratch,
    }
}

fn vegas_profile(config: &Path) -> toml::Table {
    let file = config.with_file_name("harnesses").join("vega.toml");
    let text = fs::read_to_string(file).unwrap_or_default();
    text.parse().unwrap_or_default()
}

pub fn out_of_reach(client: &Client, programs: &Programs) -> Vec<&'static str> {
    let Some(searched) = client.manager().searches() else {
        return Vec::new();
    };
    let profile = vegas_profile(client.config());
    let launch = profile.get("launch");
    if launch.is_some_and(|launch| {
        launch
            .get("env")
            .is_some_and(|env| env.get("PATH").is_some())
    }) {
        return Vec::new();
    }
    let placed = profile
        .get("program")
        .and_then(toml::Value::as_str)
        .is_some_and(|program| Path::new(program).is_absolute());
    let needed: &[&str] = if placed {
        &[CLAUDE.agent]
    } else {
        &["vega", CLAUDE.agent]
    };
    needed
        .iter()
        .copied()
        .filter(|name| programs.find(name).is_some())
        .filter(|name| !searched.iter().any(|dir| dir.join(name).is_file()))
        .collect()
}

fn service(client: &Client, programs: &Programs) -> Option<Check> {
    let missed = out_of_reach(client, programs);
    if missed.is_empty() {
        return None;
    }
    let mut service = check(
        Gap::Service,
        "Fleet's service",
        false,
        format!(
            "Fleet runs, but it does not look in the folder of {}, so VEGA cannot run there.",
            missed.join(" and ")
        ),
        "",
    );
    service.can_fix = client.manager().has_a_service_vega_can_widen();
    if service.can_fix {
        service.detail.push_str(
            " The repair restarts Fleet. Sessions stay open, or Fleet starts them again.",
        );
    }
    service.command = if service.can_fix {
        "add your PATH to Fleet's service, then start it again".to_owned()
    } else {
        "Close thurbox, and stop `fleet up` where you started it. VEGA then starts Fleet itself."
            .to_owned()
    };
    Some(service)
}

fn adapter_version(programs: &Programs) -> Option<Version> {
    let start = CLAUDE.find(programs)?;
    Version::of(&mut start.command())
}

fn install_adapter() -> String {
    format!("npm ci of {} in VEGA's own folder", CLAUDE.wanted())
}

fn adapter(programs: &Programs, claude: &Path, brings_node: bool) -> Check {
    let mut found = check(
        Gap::Adapter,
        "Its adapter",
        false,
        String::new(),
        &install_adapter(),
    );
    let node = programs
        .find("node")
        .and_then(|node| Version::of(&mut Command::new(node)));
    if node.is_none_or(|node| node < NODE) {
        let has = node.map_or_else(
            || "It is not on PATH".to_owned(),
            |node| format!("{node} is installed"),
        );
        found.detail = format!(
            "VEGA talks to Claude through an adapter that runs on Node {} or newer. {has}.",
            NODE.0
        );
        found.comes_later = brings_node;
        if !brings_node {
            found.command = "Node's own installer (run it yourself)".to_owned();
        }
        return found;
    }
    let runs = Version::of(&mut Command::new(claude));
    if let Some(old) = runs.filter(|version| *version < CLAUDE.agent_from) {
        found.detail = format!(
            "VEGA needs claude {} or newer. {old} is installed.",
            CLAUDE.agent_from
        );
        found.command = "claude update (run it yourself in another terminal)".to_owned();
        found.run = "claude update".to_owned();
        return found;
    }
    let version = adapter_version(programs);
    found.ok = version.is_some_and(|version| version >= CLAUDE.tested);
    found.can_fix = !found.ok && programs.find("npm").is_some();
    found.detail = match version {
        Some(version) if found.ok => format!("{} {version}", CLAUDE.name),
        Some(old) => format!(
            "VEGA talks to Claude through {} {} or newer. {old} is installed.",
            CLAUDE.name, CLAUDE.tested
        ),
        None => format!(
            "VEGA talks to Claude through {}. It is not installed.",
            CLAUDE.name
        ),
    };
    found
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
    programs: &Programs,
    supplies: &Supplies,
) -> Result<String, String> {
    if gap == Gap::Vega && !client.fake() {
        return supplies.install_task(client.config(), parent);
    }
    let fixed = match gap {
        Gap::System => supplies::install_packages(&missing_packages(programs)),
        Gap::Agent => supplies.install_claude(),
        Gap::Fleet | Gap::Tools | Gap::Forge => supplies
            .install_fleet_and_tools(client.version().is_some())
            .or_else(|why| {
                match supplies::left_to_say(&why, has_node(programs) || has_node_at_home()) {
                    Some(why) => Err(why),
                    None => client
                        .doctor()
                        .map_err(|_| "Fleet reports a problem: run fleet doctor".to_owned()),
                }
            }),
        Gap::Store if guessed => client.init().map_err(|why| why.to_string()),
        Gap::Store => write_store(client.config()).map_err(|why| why.to_string()),
        Gap::Service => client.widen_service().map_err(|why| why.to_string()),
        Gap::Adapter => CLAUDE.install(programs),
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
    };
    fixed.map(|()| String::new())
}
