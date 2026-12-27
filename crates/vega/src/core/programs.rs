use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const VERSION_WAIT: Duration = Duration::from_secs(10);
const VERSION_LENGTH: u64 = 200;
const ANSWER_WAIT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Programs {
    pub named: BTreeMap<String, PathBuf>,
    pub on_path: bool,
    pub adapters: PathBuf,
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

pub fn answers_yes(command: &mut Command, wait: Duration) -> bool {
    finish(command.stdout(Stdio::null()), wait).is_some_and(|child| child.status.success())
}

struct Finished {
    status: ExitStatus,
    stdout: Option<ChildStdout>,
}

fn finish(command: &mut Command, wait: Duration) -> Option<Finished> {
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = child.stdout.take();
                return Some(Finished { status, stdout });
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

pub fn status_says_yes(program: &Path, args: &[&str]) -> bool {
    answers_yes(Command::new(program).args(args), ANSWER_WAIT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl Version {
    pub fn read(text: &str) -> Option<Self> {
        let word = text.split_whitespace().next()?.trim_start_matches('v');
        let mut parts = word.splitn(3, '.').map(|part| {
            let end = part.find(|c: char| !c.is_ascii_digit());
            part[..end.unwrap_or(part.len())].parse::<u64>().ok()
        });
        Some(Self(parts.next()??, parts.next()??, parts.next()??))
    }

    pub fn of(command: &mut Command) -> Option<Self> {
        let asked = command.arg("--version").stdout(Stdio::piped());
        let mut told = String::new();
        let mut stdout = finish(asked, VERSION_WAIT)?.stdout?.take(VERSION_LENGTH);
        stdout.read_to_string(&mut told).ok()?;
        Self::read(&told)
    }
}
