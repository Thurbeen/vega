use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

use super::now;
use crate::fleet::{Client, Result, Task};

const TICKS_PER_SECOND: u64 = 100;
const TIME_TO_STOP: Duration = Duration::from_secs(3);
const PACE: Duration = Duration::from_millis(50);
const UID_VARIABLE: &[u8] = b"FLEET_TASK_UID=";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub pid: u32,
    pub name: String,
    parent: u32,
    started: u64,
    task: Option<String>,
}

impl Program {
    pub(super) fn read(pid: u32) -> Option<Self> {
        let stat = fs::read(format!("/proc/{pid}/stat")).ok()?;
        let stat = String::from_utf8_lossy(&stat);
        let (before, after_name) = stat.rsplit_once(')')?;
        let (_, name) = before.split_once('(')?;
        let fields: Vec<&str> = after_name.split_whitespace().collect();
        if ["Z", "X"].contains(fields.first()?) {
            return None;
        }
        let environment = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
        let mut variables = environment.split(|byte| *byte == 0);
        let uid = variables.find_map(|one| one.strip_prefix(UID_VARIABLE));
        Some(Self {
            pid,
            name: crate::text::clean(name),
            parent: fields.get(1)?.parse().ok()?,
            started: fields.get(19)?.parse().ok()?,
            task: uid.map(|uid| String::from_utf8_lossy(uid).into_owned()),
        })
    }

    fn still_runs(&self) -> bool {
        Self::read(self.pid).is_some_and(|now| now.started == self.started)
    }

    fn signal(&self, signal: Signal) {
        let pid = i32::try_from(self.pid).ok().and_then(Pid::from_raw);
        let held = pid.and_then(|pid| pidfd_open(pid, PidfdFlags::empty()).ok());
        if let Some(held) = held.filter(|_| self.still_runs()) {
            let _ = pidfd_send_signal(held, signal);
        }
    }
}

fn all() -> BTreeMap<u32, Program> {
    let entries = fs::read_dir("/proc").into_iter().flatten().flatten();
    let pids = entries.filter_map(|entry| entry.file_name().to_str()?.parse().ok());
    pids.filter_map(|pid| Some((pid, Program::read(pid)?)))
        .collect()
}

fn with_ancestors(programs: &BTreeMap<u32, Program>, pid: u32) -> BTreeSet<u32> {
    let mut found = BTreeSet::new();
    let mut next = Some(pid);
    while let Some(pid) = next.filter(|pid| found.insert(*pid)) {
        next = programs.get(&pid).map(|program| program.parent);
    }
    found
}

fn with_family(programs: &BTreeMap<u32, Program>, pid: u32) -> BTreeSet<u32> {
    let is_below = |one: &u32| with_ancestors(programs, *one).contains(&pid);
    let mut found: BTreeSet<u32> = programs.keys().copied().filter(is_below).collect();
    found.extend(with_ancestors(programs, pid));
    found
}

fn milliseconds_since_boot() -> Option<u64> {
    let uptime = fs::read_to_string("/proc/uptime").ok()?;
    let seconds: f64 = uptime.split_whitespace().next()?.parse().ok()?;
    Some((seconds * 1000.0) as u64)
}

fn started_at(pid: u32) -> Option<SystemTime> {
    let started = Program::read(pid)?.started;
    let after_boot = started.saturating_mul(1000 / TICKS_PER_SECOND);
    let age = milliseconds_since_boot()?.checked_sub(after_boot)?;
    SystemTime::now().checked_sub(Duration::from_millis(age))
}

fn last_change_of(file: &Path) -> Option<SystemTime> {
    let (file, link) = (fs::metadata(file).ok()?, fs::symlink_metadata(file).ok()?);
    let moved = [&file, &link].map(|one| {
        let nanos = u32::try_from(one.ctime_nsec()).ok()?;
        SystemTime::UNIX_EPOCH.checked_add(Duration::new(one.ctime().try_into().ok()?, nanos))
    });
    let [file_moved, link_moved] = moved;
    Some(file.modified().ok()?.max(file_moved?).max(link_moved?))
}

pub fn started_after_the_last_change(pid: u32, file: &Path) -> Option<bool> {
    Some(last_change_of(file)? < started_at(pid)?)
}

pub fn still_run_by(task: &Task) -> Option<Vec<Program>> {
    let uid = &task.metadata.uid;
    let programs = all();
    let this = std::process::id();
    if uid.is_empty() || !programs.contains_key(&this) {
        return None;
    }
    let of_it = |program: &Program| program.task.as_ref() == Some(uid) && program.pid != this;
    Some(programs.into_values().filter(of_it).collect())
}

pub fn left_by(client: &Client, task: &Task) -> Result<Vec<Program>> {
    let paused_at = task.status.paused_at();
    let uid = &task.metadata.uid;
    let Some(since_boot) = milliseconds_since_boot().filter(|_| paused_at > 0) else {
        return Ok(Vec::new());
    };
    if uid.is_empty() || task.runs_elsewhere() {
        return Ok(Vec::new());
    }
    let paused_since_boot = since_boot.saturating_sub(now().saturating_sub(paused_at));
    let programs = all();
    let is_its_own = |program: &&Program| program.task.as_ref() == Some(uid);
    if !programs.values().any(|program| is_its_own(&program)) {
        return Ok(Vec::new());
    }
    let mut needed = with_family(&programs, std::process::id());
    if let Some(manager) = client.known_manager()?.pid() {
        needed.extend(with_family(&programs, manager));
    }
    for program in programs.values() {
        if program.task.as_ref().is_some_and(|other| other != uid) {
            needed.extend(with_ancestors(&programs, program.pid));
        }
    }
    let was_there = |program: &&Program| {
        program.started.saturating_mul(1000 / TICKS_PER_SECOND) < paused_since_boot
    };
    let left = programs.values().filter(is_its_own).filter(was_there);
    let left = left.filter(|program| !needed.contains(&program.pid));
    Ok(left.cloned().collect())
}

pub fn end(left: &[Program]) -> bool {
    for program in left {
        program.signal(Signal::TERM);
    }
    let deadline = Instant::now() + TIME_TO_STOP;
    while left.iter().any(Program::still_runs) && Instant::now() < deadline {
        thread::sleep(PACE);
    }
    for program in left {
        program.signal(Signal::KILL);
    }
    thread::sleep(PACE);
    !left.iter().any(Program::still_runs)
}
