use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const VERSION_WAIT: Duration = Duration::from_secs(10);
const VERSION_LENGTH: u64 = 200;
const ANSWER_WAIT: Duration = Duration::from_secs(15);
const OUTPUT_LENGTH: u64 = 64 * 1024;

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
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    finishes(command, wait).unwrap_or(false)
}

pub fn finishes(command: &mut Command, wait: Duration) -> std::io::Result<bool> {
    let mut child = command.spawn()?;
    let deadline = Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::ErrorKind::TimedOut.into());
            }
        }
    }
}

pub fn output_of(command: &mut Command, wait: Duration) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (tell, told) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        thread::spawn(move || {
            let mut said = String::new();
            let read = stdout.take(OUTPUT_LENGTH).read_to_string(&mut said);
            let _ = tell.send(read.is_ok().then_some(said));
        });
    }
    let said = told.recv_timeout(wait).ok().flatten();
    let _ = child.kill();
    let _ = child.wait();
    said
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
        Self::within(command, VERSION_WAIT)
    }

    pub fn within(command: &mut Command, wait: Duration) -> Option<Self> {
        let mut child = command
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let (tell, told) = mpsc::channel();
        if let Some(stdout) = child.stdout.take() {
            thread::spawn(move || {
                let mut line = String::new();
                let _ = BufReader::new(stdout.take(VERSION_LENGTH)).read_line(&mut line);
                let _ = tell.send(line);
            });
        }
        let line = told.recv_timeout(wait).ok();
        let _ = child.kill();
        let _ = child.wait();
        Self::read(&line?)
    }
}
