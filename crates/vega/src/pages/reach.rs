use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use serde::Deserialize;

use crate::web;

pub const ASKS: &str = "vega.json";
const HOSTS: usize = 8;
const LOCAL: [&str; 6] = ["localhost", "local", "internal", "lan", "home", "arpa"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    AsAllowed,
    Once,
    ForTask,
    Never,
    Nothing,
}

#[derive(Debug, thiserror::Error)]
pub enum Mistake {
    #[error("{ASKS} must read {{\"reach\": [\"api.example.com\"]}}: {0}")]
    Unreadable(String),
    #[error(
        "{ASKS} names {0:?}: a host is a public name such as api.example.com, with a port if it needs one"
    )]
    Host(String),
    #[error("{ASKS} names more than {HOSTS} hosts")]
    TooMany,
}

#[derive(Debug, Default)]
pub(super) struct Granted {
    pub(super) reaches: Vec<String>,
    pub(super) asks: Vec<String>,
    pub(super) mistake: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct Stops(Mutex<BTreeMap<String, u64>>);

impl Stops {
    fn all(&self) -> MutexGuard<'_, BTreeMap<String, u64>> {
        self.0.lock().unwrap_or_else(|held| held.into_inner())
    }

    pub(super) fn count(&self, task: &str) -> u64 {
        self.all().get(task).copied().unwrap_or_default()
    }

    pub(super) fn stop(&self, task: &str) {
        *self.all().entry(task.to_owned()).or_default() += 1;
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asks {
    reach: Vec<String>,
}

pub(super) fn is_label(label: &str) -> bool {
    let inner = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-';
    (1..=63).contains(&label.len())
        && label.bytes().all(inner)
        && !label.starts_with('-')
        && !label.ends_with('-')
}

pub(super) fn is_port(port: &str) -> bool {
    let digits = port.bytes().all(|b| b.is_ascii_digit());
    digits && port.parse::<u16>().is_ok_and(|port| port > 0)
}

fn is_public_host(host: &str) -> bool {
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, is_port(port)),
        None => (host, true),
    };
    let last = name.rsplit('.').next().unwrap_or_default();
    port && name.len() <= 253
        && name.contains('.')
        && name.split('.').all(is_label)
        && last.starts_with(|c: char| c.is_ascii_lowercase())
        && !LOCAL.contains(&last)
}

pub fn asked_by(folder: &Path) -> Result<Vec<String>, Mistake> {
    let file = folder.join(ASKS);
    if !file.exists() {
        return Ok(Vec::new());
    }
    let raw = web::plain_file(&file, web::DOCUMENT_LIMIT)
        .ok_or_else(|| Mistake::Unreadable("it is not a plain file".to_owned()))?;
    let asks: Asks =
        serde_json::from_slice(&raw).map_err(|why| Mistake::Unreadable(why.to_string()))?;
    if asks.reach.len() > HOSTS {
        return Err(Mistake::TooMany);
    }
    match asks.reach.iter().find(|host| !is_public_host(host)) {
        Some(host) => Err(Mistake::Host(host.clone())),
        None => Ok(asks.reach),
    }
}

pub(super) fn allowed(file: &Path) -> BTreeSet<String> {
    fs::read(file)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default()
}

pub(super) fn allow(file: &Path, hosts: &[String]) -> io::Result<()> {
    let mut all = allowed(file);
    all.extend(hosts.iter().cloned());
    crate::home::make_private(file.parent().unwrap_or(Path::new(".")))?;
    crate::home::write_private(file, serde_json::to_string(&all)?.as_bytes())
}

pub(super) fn forget(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}
