use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::core::finishes;
use crate::text::clean;

const DOWNLOAD_WAIT: Duration = Duration::from_secs(120);
const INSTALL_WAIT: Duration = Duration::from_secs(1800);
const THURSTACK: &str = "c0836d03269524cf9760c2e3cbbf7820f03648fd";
const THURSTACK_SETUP: &str = "c77736e32292a66ae665b86ef9da0ab4252e906b226d563871f6b0ecf85d23f4";
const NODE_THAT_NEEDS_NO_SYSTEM_LIBRARY: &str = "24.24.0";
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
        }
    }

    pub fn install_claude(&self) -> Result<(), String> {
        let script = self.claude.fetch()?;
        run(Command::new("bash").arg(script.path()))
    }

    pub fn install_fleet_and_tools(&self) -> Result<(), String> {
        let script = self.thurstack.fetch()?;
        let mut command = Command::new("sh");
        command
            .arg(script.path())
            .args(["--yes", "--no-vega"])
            .env("THURSTACK_NODE_VERSION", NODE_THAT_NEEDS_NO_SYSTEM_LIBRARY);
        if !has_thurstack() {
            command.args(["--ref", THURSTACK]);
        }
        run(&mut command)
    }

    pub fn install_task(&self, config: &Path, task: &str) -> Result<(), String> {
        run(Command::new(&self.installer)
            .args(["--harness", "vega", "--name", task, "--config"])
            .arg(config))
    }
}

pub fn install_packages(packages: &[&str]) -> Result<(), String> {
    let line = package_command(packages).ok_or("no package manager VEGA knows is here")?;
    let (program, args) = line.split_first().ok_or("nothing to install")?;
    if *program == "apt-get" {
        run(Command::new(program).arg("update"))?;
    }
    run(Command::new(program).args(args))
}

pub fn package_command<'a>(packages: &[&'a str]) -> Option<Vec<&'a str>> {
    const MANAGERS: [&[&str]; 5] = [
        &["apt-get", "install", "-y"],
        &["dnf", "install", "-y"],
        &["pacman", "-S", "--needed", "--noconfirm"],
        &["zypper", "install", "-y"],
        &["apk", "add"],
    ];
    let path = std::env::var_os("PATH")?;
    let here = |name: &str| std::env::split_paths(&path).any(|dir| dir.join(name).is_file());
    let manager = MANAGERS.into_iter().find(|command| here(command[0]))?;
    Some([manager, packages].concat())
}

fn has_thurstack() -> bool {
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    data.is_some_and(|data| data.join("thurstack/checkout/.git").exists())
}

impl Script {
    fn fetch(&self) -> Result<NamedTempFile, String> {
        let file = NamedTempFile::new().map_err(|why| why.to_string())?;
        let mut curl = Command::new("curl");
        curl.args(["-fsSL", "--retry", "3", "-o"])
            .arg(file.path())
            .arg(&self.url);
        finish(&mut curl, DOWNLOAD_WAIT)
            .map_err(|_| format!("{} could not be downloaded", self.url))?;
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
    finish(command, INSTALL_WAIT)
}

fn finish(command: &mut Command, wait: Duration) -> Result<(), String> {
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
        Ok(true) => Ok(()),
        Ok(false) => Err(last_words(words).unwrap_or_else(|| format!("{program} failed"))),
        Err(why) => Err(format!("{program}: {why}")),
    }
}

fn last_words(mut file: std::fs::File) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(WORDS_KEPT)))
        .ok()?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).ok()?;
    let said = String::from_utf8_lossy(&raw);
    let failed: Vec<&str> = said
        .lines()
        .filter_map(|line| line.strip_prefix("failed "))
        .map(str::trim)
        .collect();
    let last = said.lines().map(str::trim).rfind(|line| !line.is_empty());
    let words = if failed.is_empty() {
        last?.to_owned()
    } else {
        failed.join("; ")
    };
    Some(clean(&words))
}
