use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::fleet::{Board, Change, Client, OPENED_LABEL, Result, Task};
use crate::home;
use crate::pages::Store;
use crate::text::clean;

mod entered;
#[cfg(target_os = "linux")]
mod held;
#[cfg(not(target_os = "linux"))]
mod held {
    pub struct Held {
        pub why: String,
    }

    impl From<String> for Held {
        fn from(why: String) -> Self {
            Self { why }
        }
    }
}
#[cfg(target_os = "linux")]
mod loss;
#[cfg(target_os = "linux")]
mod output;
#[cfg(target_os = "linux")]
mod programs;
#[cfg(target_os = "linux")]
mod removal;
#[cfg(not(target_os = "linux"))]
mod removal {
    use super::{Ask, Cleaner, Order};
    use crate::fleet::{Result, Task};

    impl Cleaner {
        pub(super) fn remove_finished(&self, _crew: &[Task], _now: u64) -> Result<()> {
            Ok(())
        }

        pub(super) fn goes_in(&self, _task: &Task, _now: u64) -> Option<u64> {
            None
        }

        pub fn asks(&self) -> Vec<Ask> {
            Vec::new()
        }

        pub fn answer(&self, _order: &Order, _now: u64) -> Result<()> {
            Ok(())
        }
    }
}
#[cfg(not(target_os = "linux"))]
mod loss {
    use super::held::Held;
    use crate::fleet::{Change, Client, Task};

    pub fn held_by(_: &Client, _: &Task, _: &[Task], _: &[Change]) -> Vec<Held> {
        vec!["VEGA looks into a checkout only on Linux".to_owned().into()]
    }
}
#[cfg(not(target_os = "linux"))]
mod output {
    use std::io;

    use crate::fleet::Task;

    #[derive(Debug)]
    pub struct Output {
        pub bytes: u64,
    }

    impl Output {
        pub fn name(&self) -> String {
            String::new()
        }

        pub fn remove(&self, _is_still_finished: impl Fn() -> bool) -> io::Result<bool> {
            Ok(false)
        }
    }

    pub fn made_by_builds(_task: &Task, _all: &[Task]) -> Vec<Output> {
        Vec::new()
    }

    pub fn disk_is_nearly_full(_task: &Task) -> bool {
        false
    }
}
#[cfg(not(target_os = "linux"))]
mod programs {
    use crate::fleet::{Client, Result, Task};

    #[derive(Debug)]
    pub struct Program {
        pub pid: u32,
        pub name: String,
    }

    pub fn left_by(_client: &Client, _task: &Task) -> Result<Vec<Program>> {
        Ok(Vec::new())
    }

    pub fn still_run_by(_task: &Task) -> Option<Vec<Program>> {
        None
    }

    pub fn end(_left: &[Program]) -> bool {
        false
    }

    pub fn started_after_the_last_change(_pid: u32, _file: &std::path::Path) -> Option<bool> {
        None
    }
}

use held::Held;
use programs::Program;
pub(crate) use programs::started_after_the_last_change;

const CLEANING_LABEL: &str = "vega.fleet.dev/cleaning";
const ENDING: &str = "ending-session-";
const SETTLED: &str = "settled";
const BOARD: &str = "vega-cleaned";
const A_YEAR_IN_SECONDS: u64 = 365 * 24 * 60 * 60;
const LISTED: usize = 20;
const NAMED: usize = 3;
const LISTED_IN_WINDOW: usize = 50;
pub const REMOVES_OUTPUT: bool = cfg!(target_os = "linux");
const BETWEEN_PASSES: Duration = Duration::from_secs(60);
const MINUTE: u64 = 60_000;
const TIME_TO_ASK_FOR_A_PAUSE: u64 = 5 * MINUTE;
const DAY: u64 = 24 * 60 * MINUTE;
const GO_ON: &str = "VEGA was ending this session, which had finished, when new work reached it. Go on with the last message.";

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    #[default]
    On,
    Slower,
    Off,
}

impl Pace {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "on" => Some(Self::On),
            "slower" => Some(Self::Slower),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Slower => "slower",
            Self::Off => "off",
        }
    }

    fn session_ends_after(self) -> Option<u64> {
        match self {
            Self::On => Some(10 * MINUTE),
            Self::Slower => Some(DAY),
            Self::Off => None,
        }
    }

    fn build_output_goes_after(self) -> Option<u64> {
        match self {
            Self::On => Some(60 * MINUTE),
            Self::Slower => Some(7 * DAY),
            Self::Off => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Cleaned {
    pub task: String,
    pub what: String,
    #[serde(skip_serializing)]
    pub uid: String,
    #[serde(skip_serializing)]
    pub stays: bool,
    #[serde(skip_deserializing)]
    pub at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleaning {
    pub ends_sessions: Option<bool>,
    pub why_no_worker_goes: Option<&'static str>,
    pub removes_workers: Option<bool>,
    pub done: Option<Vec<Cleaned>>,
}

pub fn cleaning(client: &Client) -> Cleaning {
    let in_plain_words = |one: Cleaned| Cleaned {
        task: clean(&one.task),
        what: clean(&one.what),
        ..one
    };
    let newest_first = |all: Vec<Cleaned>| {
        let newest = all.into_iter().rev().take(LISTED_IN_WINDOW);
        newest.map(in_plain_words).collect()
    };
    let why_no_worker_goes = client.why_no_worker_goes().ok();
    Cleaning {
        ends_sessions: client.pauses_only_if_idle().ok(),
        why_no_worker_goes: why_no_worker_goes.flatten(),
        removes_workers: why_no_worker_goes.map(|why| why.is_none()),
        done: cleaned(client).ok().map(newest_first),
    }
}

pub fn cleaned(client: &Client) -> Result<Vec<Cleaned>> {
    let events = client.events(BOARD)?;
    let read = events.iter().map(|event| Cleaned {
        at: event["time"].as_u64().unwrap_or_default(),
        ..Cleaned::deserialize(&event["data"]).unwrap_or_default()
    });
    Ok(what_still_holds(read.collect()))
}

fn what_still_holds(all: Vec<Cleaned>) -> Vec<Cleaned> {
    let noted = all.iter().enumerate();
    let noted = noted.filter(|(_, one)| !one.uid.is_empty());
    let last: BTreeMap<String, usize> = noted.map(|(at, one)| (one.uid.clone(), at)).collect();
    let holds = |(at, one): &(usize, Cleaned)| {
        one.uid.is_empty() || (!one.stays && last.get(&one.uid) == Some(at))
    };
    let all = all.into_iter().enumerate().filter(holds);
    all.map(|(_, one)| one).collect()
}

pub fn noted_removals(client: &Client) -> Result<Vec<String>> {
    let newest_first = cleaned(client)?.into_iter().rev().map(|one| one.uid);
    Ok(newest_first.filter(|uid| !uid.is_empty()).collect())
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

fn has_new_work(task: &Task) -> bool {
    task.outcome().is_none() || !task.status.inbox.is_empty()
}

fn is_idle(task: &Task) -> bool {
    task.status.agent_state == "idle"
}

fn why_it_stays(task: &Task) -> Option<&'static str> {
    if task.spec.keep_alive {
        Some("Fleet keeps it awake, as you asked")
    } else if !task.open_questions().is_empty() {
        Some("it has an open question")
    } else if !task.status.inbox.is_empty() {
        Some("a message waits for it")
    } else if !task.status.is_paused() && !is_idle(task) {
        Some("its agent still works")
    } else {
        None
    }
}

fn is_finished_and_asleep(task: &Task) -> bool {
    let is_asleep = task.status.is_paused() || !task.status.has_session();
    is_asleep && !has_new_work(task) && why_it_stays(task).is_none()
}

fn has_news_nobody_opened(task: &Task) -> bool {
    let mut declared = task.status.declared.iter();
    let has_news = declared.any(|fact| ["Finding", "Page"].contains(&fact.kind.as_str()));
    let opened = task.metadata.labels.get(OPENED_LABEL);
    let opened = opened.and_then(|label| label.split('.').next()?.parse().ok());
    let ended = task.status.result.as_ref().map(|result| result.generation);
    has_news && opened != ended
}

fn last_heard(task: &Task) -> u64 {
    let status = &task.status;
    let concluded_or_changed = status.concluded_at().max(status.activity.at);
    concluded_or_changed.max(status.resumed_at())
}

fn being_ended_since(task: &Task) -> Option<u64> {
    let label = task.metadata.labels.get(CLEANING_LABEL)?;
    label.strip_prefix(ENDING)?.parse().ok()
}

fn named(programs: &[Program]) -> String {
    let each = programs
        .iter()
        .map(|one| format!("{} ({})", one.name, one.pid));
    each.collect::<Vec<_>>().join(", ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Loss {
    Ignored,
    OnNoRemote,
    NotCommitted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub uid: String,
    pub task: String,
    pub lines: Vec<(Loss, String)>,
    pub print: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Keep(Vec<Ask>),
    Remove(Vec<Ask>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AskedBy {
    Nobody,
    APerson,
}

#[derive(Debug)]
pub struct Cleaner {
    client: Arc<Client>,
    parent: String,
    pace: Pacing,
    pages: Store,
    is_disk_nearly_full: fn(&Task) -> bool,
    #[cfg(target_os = "linux")]
    looks: removal::Looks,
}

#[derive(Debug, Clone)]
pub enum Pacing {
    Fixed(Pace),
    KeptIn(PathBuf),
}

impl From<Pace> for Pacing {
    fn from(pace: Pace) -> Self {
        Self::Fixed(pace)
    }
}

impl Cleaner {
    pub fn new(client: Arc<Client>, parent: &str, pace: impl Into<Pacing>, pages: Store) -> Self {
        Self {
            client,
            parent: parent.to_owned(),
            pace: pace.into(),
            pages,
            is_disk_nearly_full: output::disk_is_nearly_full,
            #[cfg(target_os = "linux")]
            looks: removal::Looks::default(),
        }
    }

    #[must_use]
    pub fn with_disk(self, is_nearly_full: fn(&Task) -> bool) -> Self {
        Self {
            is_disk_nearly_full: is_nearly_full,
            ..self
        }
    }

    fn pace(&self) -> Pace {
        match &self.pace {
            Pacing::Fixed(pace) => *pace,
            Pacing::KeptIn(home) => home::pace(home),
        }
    }

    fn crew(&self) -> Result<Vec<Task>> {
        let tasks = self.client.tasks()?;
        let board = Board::build(&tasks, &self.parent);
        Ok(board.crew().cloned().collect())
    }

    pub fn pass(&self, now: u64) -> Result<()> {
        let mut first_failure = Ok(());
        let crew = self.crew()?;
        for task in &crew {
            let is_due = |after| now >= last_heard(task).saturating_add(after);
            let is_due = self.pace().session_ends_after().is_some_and(is_due);
            first_failure = first_failure.and(self.step(task, is_due, AskedBy::Nobody));
            let is_due = |task: &Task| self.build_output_is_due(task, now);
            if is_due(task) {
                let removed = self.remove_build_output(task, is_due);
                first_failure = first_failure.and(removed.map(drop));
            }
        }
        first_failure.and(self.remove_finished(&crew, now))
    }

    pub fn clean_now(&self, name: &str) -> std::result::Result<String, String> {
        let crew = self.crew().map_err(|why| why.to_string())?;
        let task = crew.iter().find(|task| task.name() == name);
        let task = task.ok_or_else(|| format!("{name} is not a worker of this VEGA"))?;
        if task.outcome().is_none() {
            return Err(format!("{name} has not finished. Nothing was cleaned."));
        }
        if let Some(why) = why_it_stays(task) {
            return Err(format!("{name} stays: {why}. Nothing was cleaned."));
        }
        self.step(task, true, AskedBy::APerson)
            .map_err(|why| why.to_string())?;
        let removed = self.remove_build_output(task, is_finished_and_asleep);
        let removed = removed.map_err(|why| why.to_string())?;
        let after = self.read_again(task).map_err(|why| why.to_string())?;
        let next = self.next(after.as_ref().unwrap_or(task), now());
        Ok(if removed.is_empty() {
            format!("{name}: {next}")
        } else {
            format!("{name}: {}. Then: {next}", removed.join(", "))
        })
    }

    fn step(&self, task: &Task, is_due: bool, asked_by: AskedBy) -> Result<()> {
        if let Some(since) = being_ended_since(task) {
            return self.settle(task, since);
        }
        if !is_due || has_new_work(task) || why_it_stays(task).is_some() {
            return Ok(());
        }
        if task.status.is_paused() || task.status.is_pausing() {
            return Ok(());
        }
        if task.status.has_session() {
            let is_safe = self.client.can_pause_only_if_idle();
            if !is_safe && asked_by == AskedBy::Nobody {
                return Ok(());
            }
            let ending = format!("{ENDING}{}", now());
            self.client.label(task.name(), CLEANING_LABEL, &ending)?;
            return if is_safe {
                self.client.pause_only_if_idle(task.name())
            } else {
                self.client.pause(task.name())
            };
        }
        Ok(())
    }

    fn settle(&self, task: &Task, since: u64) -> Result<()> {
        let has_paused = task.status.is_paused() || task.status.paused_at() > 0;
        if has_paused {
            let was_cut_off = !is_idle(task) || task.outcome().is_none();
            let fleet_resumes_it = !task.status.inbox.is_empty();
            if was_cut_off && !fleet_resumes_it {
                self.client.send(task.name(), &[], GO_ON)?;
            } else if !fleet_resumes_it {
                let ending = format!("session/{}/{}", task.metadata.uid, task.status.paused_at());
                self.tell(task, &ending, "ended its session")?;
            }
        } else {
            let not_asked_yet = task.status.pause_requested_at < since
                && now() < since.saturating_add(TIME_TO_ASK_FOR_A_PAUSE);
            if task.status.is_pausing() || not_asked_yet {
                return Ok(());
            }
        }
        self.client.label(task.name(), CLEANING_LABEL, SETTLED)
    }

    fn build_output_is_due(&self, task: &Task, now: u64) -> bool {
        let Some(after) = self.pace().build_output_goes_after() else {
            return false;
        };
        let waited = now >= last_heard(task).saturating_add(after);
        is_finished_and_asleep(task) && (waited || (self.is_disk_nearly_full)(task))
    }

    fn remove_build_output(
        &self,
        task: &Task,
        is_due: impl Fn(&Task) -> bool,
    ) -> Result<Vec<String>> {
        let is_still_finished = || {
            let after = self.read_again(task).ok().flatten();
            after.is_some_and(|after| is_due(&after) && last_heard(&after) == last_heard(task))
        };
        let mut removed = Vec::new();
        let mut first_failure = Ok(());
        for made in output::made_by_builds(task, &self.client.tasks()?) {
            match made.remove(is_still_finished) {
                Ok(true) => {
                    let what = format!("removed {} ({})", made.name(), megabytes(made.bytes));
                    let key = format!("output/{}/{}/{}", task.metadata.uid, now(), made.name());
                    first_failure = first_failure.and(self.tell(task, &key, &what));
                    removed.push(what);
                }
                Ok(false) => {}
                Err(why) => first_failure = first_failure.and(Err(why.into())),
            }
        }
        first_failure.map(|()| removed)
    }

    fn read_again(&self, task: &Task) -> Result<Option<Task>> {
        let tasks = self.client.tasks()?;
        let is_it = |one: &Task| one.metadata.uid == task.metadata.uid;
        Ok(tasks.into_iter().find(is_it))
    }

    pub fn end_programs(
        &self,
        name: &str,
        pids: &BTreeSet<u32>,
    ) -> std::result::Result<String, String> {
        let crew = self.crew().map_err(|why| why.to_string())?;
        let task = crew.iter().find(|task| task.name() == name);
        let task = task.ok_or_else(|| format!("{name} is not a worker of this VEGA"))?;
        if !task.status.is_paused() || has_new_work(task) {
            return Err(format!(
                "{name} is awake or has new work. Nothing was ended."
            ));
        }
        let left = programs::left_by(&self.client, task).map_err(|why| why.to_string())?;
        let asked: Vec<Program> = left
            .into_iter()
            .filter(|one| pids.contains(&one.pid))
            .collect();
        if asked.len() < pids.len() {
            return Err(format!(
                "{name} did not leave all of these running. Nothing was ended."
            ));
        }
        if !programs::end(&asked) {
            return Err(format!("Not all of these ended: {}", named(&asked)));
        }
        let what = format!("left {} running, which was ended", named(&asked));
        let key = format!("programs/{}/{}", task.metadata.uid, now());
        self.tell(task, &key, &what)
            .map_err(|why| why.to_string())?;
        let after = if self.pages.is_in_use(task) {
            ". You may still use its interface. If that stopped, VEGA shows `Ask its worker` in its place"
        } else {
            ""
        };
        Ok(format!("{name}: ended {}{after}", named(&asked)))
    }

    fn tell(&self, task: &Task, key: &str, what: &str) -> Result<()> {
        self.publish(task, key, &json!({"task": task.name(), "what": what}))
    }

    fn publish(&self, task: &Task, key: &str, data: &Value) -> Result<()> {
        if self.client.oldest_event(BOARD)?.is_none() {
            let retention = json!({"maxAgeSeconds": A_YEAR_IN_SECONDS});
            self.client
                .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Board",
                "metadata": {"name": BOARD}, "spec": {"retention": retention}}))?;
        }
        self.client.publish(BOARD, key, task.name(), data)
    }

    fn next(&self, task: &Task, now: u64) -> String {
        if let Some(why) = why_it_stays(task) {
            return format!("stays, {why}");
        }
        if task.status.is_paused() || !task.status.has_session() {
            return match programs::left_by(&self.client, task) {
                Err(why) => {
                    format!("its session has ended. What it left running is unknown: {why}")
                }
                Ok(left) if left.is_empty() => "its session has ended".to_owned(),
                Ok(left) => {
                    let may_serve = if self.pages.is_in_use(task) {
                        " and can serve an interface you may still use"
                    } else {
                        ""
                    };
                    format!(
                        "its session has ended. It started {}, which still runs{may_serve}. If nothing else uses it, `vega clean {} --end PID` ends it",
                        named(&left),
                        task.name()
                    )
                }
            };
        }
        if being_ended_since(task).is_some() {
            return "its session is ending. If a message for it arrives right now, VEGA tells it to go on".to_owned();
        }
        let Some(after) = self.pace().session_ends_after() else {
            return "its session stays".to_owned();
        };
        if !self.client.can_pause_only_if_idle() {
            return format!(
                "its session stays, since this Fleet can cut off a message that arrives while a session ends. `vega clean {}` ends it now",
                task.name()
            );
        }
        let waits = last_heard(task).saturating_add(after).saturating_sub(now);
        format!("its session ends in {}", span(waits))
    }

    fn next_for_build_output(&self, task: &Task, all: &[Task], now: u64) -> Option<String> {
        if !is_finished_and_asleep(task) {
            return None;
        }
        let after = self.pace().build_output_goes_after()?;
        let made = output::made_by_builds(task, all);
        let names: Vec<_> = made
            .iter()
            .map(|one| format!("{}, {}", one.name(), megabytes(one.bytes)))
            .collect();
        if names.is_empty() {
            return None;
        }
        let waits = last_heard(task).saturating_add(after).saturating_sub(now);
        Some(format!(
            ". Its build output ({}) goes in {}",
            names.join("; "),
            span(waits)
        ))
    }

    fn held_by(&self, task: &Task, all: &[Task], changes: &[Change]) -> Vec<Held> {
        let mut held = entered::held_by(&self.client, &self.pages, task);
        held.extend(match programs::still_run_by(task) {
            Some(running) => {
                let running = running
                    .iter()
                    .map(|one| format!("{} ({})", one.name, one.pid));
                the_first_of("still running", &running.collect())
            }
            None => Some("whether a program of it still runs is unknown".to_owned()),
        });
        let mut held: Vec<Held> = held.into_iter().map(Held::from).collect();
        held.extend(loss::held_by(&self.client, task, all, changes));
        if task.lead() == self.parent && has_news_nobody_opened(task) {
            held.push(
                "it found a problem that nobody opened yet"
                    .to_owned()
                    .into(),
            );
        }
        held
    }

    pub fn report(&self) -> Result<String> {
        let mut lines = vec![match self.pace() {
            Pace::Off => "Clean up is off. `vega clean --pace on` turns it on.".to_owned(),
            pace => format!("Clean up is {}.", pace.name()),
        }];
        if let Ok(Some(why)) = self.client.why_no_worker_goes()
            && self.pace() != Pace::Off
        {
            lines.push(why.to_owned());
        }
        let now = now();
        let all = self.client.tasks()?;
        let crew = self.crew()?;
        let changes = self.client.changes().unwrap_or_default();
        let finished = crew.iter().filter(|task| task.outcome().is_some());
        lines.extend(finished.map(|task| {
            let output = self
                .next_for_build_output(task, &all, now)
                .unwrap_or_default();
            let held = self.held_by(task, &all, &changes);
            let next = self.next(task, now);
            let goes = self.goes_in(task, now).filter(|_| held.is_empty());
            let goes = goes.map(|waits| format!(". VEGA removes it in {}", span(waits)));
            format!(
                "{}: {next}{output}. {}{}",
                task.name(),
                in_a_sentence(&held),
                goes.unwrap_or_default()
            )
        }));
        let cleaned = match cleaned(&self.client) {
            Ok(cleaned) => cleaned,
            Err(why) => {
                lines.push(format!("What was cleaned cannot be read: {why}"));
                Vec::new()
            }
        };
        if !cleaned.is_empty() {
            lines.push("Cleaned, newest first:".to_owned());
        }
        lines.extend(cleaned.iter().rev().take(LISTED).map(|one| {
            let ago = span(now.saturating_sub(one.at));
            clean(&format!("{ago} ago: {} {}", one.task, one.what))
        }));
        Ok(lines.join("\n"))
    }
}

fn the_first_of<T: AsRef<Path>>(what: &str, all: &BTreeSet<T>) -> Option<String> {
    let first: Vec<_> = all
        .iter()
        .take(NAMED)
        .map(|one| clean(&one.as_ref().to_string_lossy()))
        .collect();
    let more = all.len().saturating_sub(NAMED);
    let more = (more > 0).then(|| format!(" and {more} more"));
    let more = more.unwrap_or_default();
    (!first.is_empty()).then(|| format!("{what}: {}{more}", first.join(", ")))
}

fn in_a_sentence(held: &[Held]) -> String {
    if held.is_empty() {
        "Nothing found that would be lost with it".to_owned()
    } else {
        let why: Vec<&str> = held.iter().map(|one| one.why.as_str()).collect();
        format!("Not safe to remove: {}", why.join("; "))
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1 << 20))
}

fn span(milliseconds: u64) -> String {
    let minutes = milliseconds.div_ceil(MINUTE);
    match minutes {
        0..=119 => format!("{minutes} min"),
        120..=2879 => format!("{} h", minutes / 60),
        _ => format!("{} days", minutes / 60 / 24),
    }
}

pub fn keep_cleaning(
    client: Arc<Client>,
    parent: String,
    home: PathBuf,
    pages: Store,
    tell: impl Fn(Vec<Ask>) + Send + 'static,
) -> Sender<Order> {
    let (orders, given) = mpsc::channel();
    thread::spawn(move || {
        let cleaner = Cleaner::new(client, &parent, Pacing::KeptIn(home), pages);
        loop {
            let _ = cleaner.pass(now());
            tell(cleaner.asks());
            match given.recv_timeout(BETWEEN_PASSES) {
                Ok(order) => drop(cleaner.answer(&order, now())),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    orders
}
