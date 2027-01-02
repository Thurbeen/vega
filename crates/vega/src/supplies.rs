use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::core::finishes;
use crate::text::clean;

const DOWNLOAD_WAIT: Duration = Duration::from_secs(120);
const WAKE_WAIT: Duration = Duration::from_secs(90);
const INSTALL_WAIT: Duration = Duration::from_secs(1800);
const THURSTACK: &str = "c0836d03269524cf9760c2e3cbbf7820f03648fd";
const THURSTACK_SETUP: &str = "c77736e32292a66ae665b86ef9da0ab4252e906b226d563871f6b0ecf85d23f4";
const NODE_THAT_NEEDS_NO_SYSTEM_LIBRARY: &str = "24.24.0";
const LIBRARY_THIS_NODE_RUNS_WITHOUT: &str = "libatomic";
const CONFIG_LEFT_ALONE: &str = "--edit-config";
const BETWEEN_FAILURES: &str = "\n";
const FILES_OF_THE_INSTALLER: [&str; 2] = ["tasks/vega.json", "crates/vega/harness/vega.toml"];
const PACMAN_LISTS: &str = "/var/lib/pacman/sync/core.db";
const INSTALLER_SAYS: &str = "install.sh: ";
const PLANS_SAID: &str = "Plans: ";
const WORDS_KEPT: u64 = 64 * 1024;

#[derive(Debug, Clone, Default)]
pub struct Script {
    pub url: String,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Supplies {
    pub thurstack: Script,
    pub claude: Script,
    pub installer: PathBuf,
    pub wake_wait: Duration,
}

impl Supplies {
    pub fn released() -> Self {
        let beside = std::env::current_exe().ok().and_then(|program| {
            let program = program.canonicalize().ok()?;
            Some(program.parent()?.join("install.sh"))
        });
        Self {
            thurstack: Script {
                url: format!(
                    "https://raw.githubusercontent.com/Thurbeen/thurstack/{THURSTACK}/skills/setup/scripts/setup.sh"
                ),
                sha256: Some(THURSTACK_SETUP.to_owned()),
            },
            claude: Script {
                url: "https://claude.ai/install.sh".to_owned(),
                sha256: None,
            },
            installer: beside.unwrap_or_default(),
            wake_wait: WAKE_WAIT,
        }
    }

    pub fn install_claude(&self) -> Result<(), String> {
        let script = self.claude.fetch()?;
        run(Command::new("bash").arg(script.path()))
    }

    pub fn has_installer(&self) -> bool {
        let folder = self.installer.parent();
        self.installer.is_file()
            && folder.is_some_and(|folder| {
                FILES_OF_THE_INSTALLER
                    .iter()
                    .all(|file| folder.join(file).is_file())
            })
    }

    pub fn install_fleet_and_tools(&self, has_fleet: bool) -> Result<(), String> {
        let script = self.thurstack.fetch()?;
        let mut command = Command::new("sh");
        command
            .arg(script.path())
            .args(["--yes", "--no-vega"])
            .env("THURSTACK_NODE_VERSION", NODE_THAT_NEEDS_NO_SYSTEM_LIBRARY);
        if !has_thurstack() {
            command.args(["--ref", THURSTACK]);
        }
        match recorded_answers() {
            None if has_fleet => {
                command.arg("--no-service");
            }
            None => {}
            Some(answers) => {
                let mut agents = answers.list("agents");
                if !agents.iter().any(|agent| agent == "claude-code") {
                    agents.push("claude-code".to_owned());
                    command.args(["--agents", &agents.join(",")]);
                }
            }
        }
        run(&mut command)
    }

    pub fn install_task(&self, config: &Path, task: &str) -> Result<String, String> {
        let said = finish(
            Command::new(&self.installer)
                .args(["--harness", "vega", "--name", task, "--config"])
                .arg(config),
            INSTALL_WAIT,
        )?;
        let plans = said.lines().find(|line| line.starts_with(PLANS_SAID));
        Ok(plans.map(clean).unwrap_or_default())
    }
}

pub fn install_packages(packages: &[&str]) -> Result<(), String> {
    let commands = package_commands(packages);
    if commands.is_empty() {
        return Err("no package manager VEGA knows is here".to_owned());
    }
    commands.iter().try_for_each(|command| {
        run(Command::new(command[0])
            .args(&command[1..])
            .env("DEBIAN_FRONTEND", "noninteractive"))
    })
}

pub fn package_commands<'a>(packages: &[&'a str]) -> Vec<Vec<&'a str>> {
    const MANAGERS: [&[&str]; 6] = [
        &["apt-get", "install", "-y"],
        &["dnf", "install", "-y"],
        &["pacman", "-S", "--needed", "--noconfirm"],
        &["zypper", "install", "-y"],
        &["apk", "add"],
        &["brew", "install"],
    ];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let here = |name: &str| std::env::split_paths(&path).any(|dir| dir.join(name).is_file());
    let Some(manager) = MANAGERS.into_iter().find(|command| here(command[0])) else {
        return Vec::new();
    };
    let mut commands = Vec::new();
    match manager[0] {
        "apt-get" => commands.push(vec!["apt-get", "update"]),
        "pacman" if !Path::new(PACMAN_LISTS).exists() => commands.push(vec!["pacman", "-Sy"]),
        _ => {}
    }
    commands.push([manager, packages].concat());
    commands
}

fn user_folder(variable: &str, usual: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(usual)))
}

fn thurstack() -> Option<PathBuf> {
    Some(user_folder("XDG_DATA_HOME", ".local/share")?.join("thurstack/checkout"))
}

fn has_thurstack() -> bool {
    thurstack().is_some_and(|checkout| checkout.join(".git").exists())
}

pub fn thurstack_setup() -> String {
    let with_the_skills =
        std::env::home_dir().map(|home| home.join(".agents/skills/setup/scripts/setup.sh"));
    let script = [
        thurstack().map(|checkout| checkout.join("skills/setup/scripts/setup.sh")),
        with_the_skills,
    ]
    .into_iter()
    .flatten()
    .find(|script| script.is_file());
    match script {
        Some(script) => format!(
            "sh {} (run it yourself: it shows the change and asks)",
            script.display()
        ),
        None => "npx skills add Thurbeen/thurstack --global --skill '*' --agent universal claude-code --yes (run it yourself, then tell your agent \"Set up thurstack.\")".to_owned(),
    }
}

pub fn left_to_say(failures: &str, node_runs: bool) -> Option<String> {
    let left: Vec<&str> = failures
        .split(BETWEEN_FAILURES)
        .filter(|failure| !failure.contains(CONFIG_LEFT_ALONE))
        .filter(|failure| !(node_runs && failure.contains(LIBRARY_THIS_NODE_RUNS_WITHOUT)))
        .collect();
    (!left.is_empty()).then(|| left.join("; "))
}

struct Answers(toml::Table);

impl Answers {
    fn list(&self, name: &str) -> Vec<String> {
        self.0
            .get(name)
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|value| Some(value.as_str()?.to_owned()))
            .collect()
    }
}

fn recorded_answers() -> Option<Answers> {
    let file = user_folder("XDG_CONFIG_HOME", ".config")?.join("thurstack/setup.toml");
    std::fs::read_to_string(file)
        .ok()?
        .parse()
        .ok()
        .map(Answers)
}

pub fn wants_github() -> bool {
    recorded_answers()
        .is_none_or(|answers| answers.list("forges").iter().any(|forge| forge == "github"))
}

impl Script {
    fn fetch(&self) -> Result<NamedTempFile, String> {
        let file = NamedTempFile::new().map_err(|why| why.to_string())?;
        let mut curl = Command::new("curl");
        if self.url.starts_with("https:") {
            curl.args(["--proto", "=https", "--proto-redir", "=https"]);
        }
        curl.args(["-fsSL", "--retry", "3", "-o"])
            .arg(file.path())
            .arg(&self.url);
        finish(&mut curl, DOWNLOAD_WAIT)
            .map_err(|why| format!("{} could not be downloaded: {why}", self.url))?;
        if let Some(wanted) = &self.sha256 {
            let bytes = std::fs::read(file.path()).map_err(|why| why.to_string())?;
            let found: String = Sha256::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if found != *wanted {
                return Err(format!(
                    "{} is not the file this VEGA was released with, so it was not run",
                    self.url
                ));
            }
        }
        Ok(file)
    }
}

fn run(command: &mut Command) -> Result<(), String> {
    finish(command, INSTALL_WAIT).map(drop)
}

fn finish(command: &mut Command, wait: Duration) -> Result<String, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let words = tempfile::tempfile().map_err(|why| why.to_string())?;
    let (out, err) = (words.try_clone(), words.try_clone());
    let (Ok(out), Ok(err)) = (out, err) else {
        return Err(format!("{program} could not be started"));
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err));
    match finishes(command, wait) {
        Ok(true) => Ok(all_words(words).unwrap_or_default()),
        Ok(false) => Err(last_words(words).unwrap_or_else(|| format!("{program} failed"))),
        Err(why) => Err(format!("{program}: {why}")),
    }
}

fn all_words(mut file: std::fs::File) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(WORDS_KEPT)))
        .ok()?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).ok()?;
    Some(String::from_utf8_lossy(&raw).into_owned())
}

fn last_words(file: std::fs::File) -> Option<String> {
    let said = all_words(file)?;
    let failed: Vec<&str> = said
        .lines()
        .filter_map(|line| line.strip_prefix("failed "))
        .map(str::trim)
        .collect();
    let last = said
        .rfind(INSTALLER_SAYS)
        .map(|at| &said[at..])
        .or_else(|| said.lines().map(str::trim).rfind(|line| !line.is_empty()));
    let one_line = |said: &str| clean(&said.split_whitespace().collect::<Vec<_>>().join(" "));
    Some(if failed.is_empty() {
        one_line(last?)
    } else {
        let failed: Vec<String> = failed.into_iter().map(one_line).collect();
        failed.join(BETWEEN_FAILURES)
    })
}
