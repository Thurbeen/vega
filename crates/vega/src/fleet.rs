use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::paths;
use crate::plan::clean_items;
pub use crate::plan::{Choice, QItem};
use crate::text::{clean, clean_lines, cut, quote};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no Fleet config was named")]
    NoConfig,
    #[error("the fleet program could not be started: {0}")]
    Start(#[source] io::Error),
    #[error("fleet {verb}: {why}")]
    Refused { verb: String, why: String },
    #[error("fleet {verb} gave no answer in {seconds}s")]
    Slow { verb: String, seconds: u64 },
    #[error("fleet {verb} answered something VEGA cannot read: {why}")]
    Unreadable { verb: String, why: String },
    #[error("the file is outside the Task's workspace")]
    Outside,
    #[error("not a regular file of a readable size")]
    NotAFile,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    fn is_not_found(&self) -> bool {
        matches!(self, Self::Refused { why, .. } if why.ends_with(" not found"))
    }
}

#[derive(Debug)]
pub struct Client {
    bin: OsString,
    config: PathBuf,
    one_at_a_time: Mutex<()>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Source {
    pub path: String,
    pub media: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Render {
    pub renderer: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Decl {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub text: String,
    pub summary: String,
    #[serde(rename = "type")]
    pub label: String,
    pub severity: String,
    pub revision: u64,
    pub url: String,
    pub questions: Vec<String>,
    pub items: Vec<QItem>,
    pub source: Option<Source>,
    pub renders: Vec<Render>,
    pub live: Live,
    pub thread: String,
    pub addresses: Vec<String>,
    #[serde(rename = "question")]
    pub closes: String,
    pub reason: String,
    #[serde(skip)]
    pub altered: bool,
    #[serde(skip)]
    pub unread: Option<String>,
}

fn facts<'de, D: Deserializer<'de>>(given: D) -> std::result::Result<Vec<Decl>, D::Error> {
    let given = Vec::<Value>::deserialize(given)?;
    Ok(given.into_iter().map(Decl::read).collect())
}

fn drop_nulls(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|_, field| !field.is_null());
            fields.values_mut().for_each(drop_nulls);
        }
        Value::Array(all) => all.iter_mut().for_each(drop_nulls),
        _ => {}
    }
}

impl Decl {
    fn read(mut fact: Value) -> Self {
        drop_nulls(&mut fact);
        let Value::Object(mut fields) = fact else {
            return Self::default();
        };
        if fields.get("kind").and_then(Value::as_str) != Some("QuestionClosed") {
            fields.remove("question");
            fields.remove("reason");
        }
        let given = fields.len();
        let word = |field: &str| match fields.get(field) {
            Some(Value::String(word)) => word.clone(),
            other => other.map(Value::to_string).unwrap_or_default(),
        };
        let (kind, mut id) = (word("kind"), word("id"));
        let cannot_be_answered = kind == "Question" && id.is_empty();
        if cannot_be_answered {
            id = "without an id".to_owned();
        }
        let name = clean(&format!("{kind} {id}"));
        fields.retain(|field, value| {
            let alone = Value::from_iter([(field.clone(), value.clone())]);
            serde_json::from_value::<Self>(alone).is_ok()
        });
        let unread = (cannot_be_answered || fields.len() < given).then(|| cut(&name, LONGEST_NAME));
        let read = serde_json::from_value(Value::Object(fields));
        Self {
            unread,
            ..read.unwrap_or_default()
        }
    }

    pub fn question(&self) -> String {
        format!("{}-r{}", self.id, self.revision)
    }

    pub fn is_plan_for(&self, question: &str) -> bool {
        let is_plan = ["", "plan", "design"].contains(&self.label.as_str());
        is_plan
            && self
                .questions
                .first()
                .is_some_and(|first| first == question)
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Live {
    pub saved: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Message {
    pub at: u64,
    pub text: String,
    pub declared: usize,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Thread {
    pub artifact: String,
    pub revision: u64,
    pub anchor: Option<String>,
    pub state: String,
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Outcome {
    pub generation: u64,
    pub outcome: String,
    pub summary: String,
    pub outputs: Value,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Metadata {
    pub name: String,
    pub uid: String,
    pub labels: BTreeMap<String, String>,
    pub creation_timestamp: u64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Spec {
    pub brief: String,
    pub harness: String,
    pub host: String,
    pub workspace: Vec<Value>,
    pub dispatch: bool,
    #[serde(rename = "keepAlive")]
    pub keep_alive: bool,
    pub env: BTreeMap<String, Value>,
    #[serde(rename = "configRef")]
    pub config_ref: Value,
    pub amendments: Vec<Generation>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Workspace {
    pub host: String,
    pub dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Session {
    pub host: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Condition {
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub reason: String,
    pub message: String,
    pub last_transition_time: u64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Generation {
    pub generation: u64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Activity {
    pub at: u64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Intent {
    pub action: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Letter {
    pub key: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Status {
    pub phase: String,
    pub session_state: String,
    pub agent_state: String,
    pub activity: Activity,
    pub execution: Value,
    pub pause_requested_at: u64,
    pub pause_request_answered: u64,
    pub wake_requested_at: u64,
    pub intents: BTreeMap<String, Intent>,
    pub conversation: Option<String>,
    #[serde(deserialize_with = "facts")]
    pub declared: Vec<Decl>,
    pub answered: BTreeMap<String, Value>,
    pub inbox: Vec<Letter>,
    pub threads: BTreeMap<String, Thread>,
    pub brief: Generation,
    pub result: Option<Outcome>,
    pub workspace: Option<Workspace>,
    pub session: Option<Session>,
    pub conditions: Vec<Condition>,
    pub forge: Value,
    pub doing: Value,
}

impl Status {
    pub fn never_talked(&self) -> bool {
        self.phase == "Spawned" && self.conversation.as_ref().is_none_or(String::is_empty)
    }

    fn since(&self, kind: &str) -> u64 {
        let holds = |one: &&Condition| one.kind == kind && one.status == "True";
        let found = self.conditions.iter().find(holds);
        found.map_or(0, |condition| condition.last_transition_time)
    }

    pub fn concluded_at(&self) -> u64 {
        self.since("Concluded")
    }

    pub fn paused_at(&self) -> u64 {
        self.since("Paused")
    }

    pub fn resumed_at(&self) -> u64 {
        let resumed = |one: &&Condition| one.kind == "Paused" && one.status == "False";
        let found = self.conditions.iter().find(resumed);
        found.map_or(0, |condition| condition.last_transition_time)
    }

    pub fn is_paused(&self) -> bool {
        self.session_state == "Paused"
    }

    pub fn is_pausing(&self) -> bool {
        let overtaken_by = [
            self.pause_request_answered,
            self.wake_requested_at,
            self.paused_at(),
            self.resumed_at(),
        ];
        let is_asked = overtaken_by.iter().all(|at| self.pause_requested_at > *at);
        is_asked || self.intents.values().any(|one| one.action == "pause")
    }

    pub fn has_session(&self) -> bool {
        ["Running", "Idle", "Paused"].contains(&self.session_state.as_str())
    }

    pub fn broken(&self) -> Option<&Condition> {
        self.conditions.iter().find(|condition| {
            condition.kind == "NeedsAttention"
                && condition.status == "True"
                && BROKEN.contains(&condition.reason.as_str())
        })
    }

    pub fn reports_a_trust_question(&self) -> bool {
        self.conditions.iter().any(|condition| {
            condition.kind == "NeedsAttention"
                && condition.status == "True"
                && condition.reason == "WorkspaceUntrusted"
        })
    }

    pub fn dialog_since(&self) -> Option<u64> {
        let open = |one: &&Condition| one.reason == "DialogOpen";
        let found = self.conditions.iter().find(open)?;
        Some(found.last_transition_time)
    }

    pub fn shows_a_dialog_before_any_work(&self) -> bool {
        let has_resumed = |one: &&Condition| one.kind == "Paused" && one.reason == "Resumed";
        let resumed = self.conditions.iter().find(has_resumed);
        let began = resumed.map_or(0, |condition| condition.last_transition_time);
        self.dialog_since().is_some() && self.activity.at <= began
    }

    pub fn is_lost(&self) -> bool {
        self.session_state == "Lost"
    }

    pub fn is_given_up(&self) -> bool {
        self.conditions.iter().any(|condition| {
            condition.kind == "NeedsAttention"
                && condition.status == "True"
                && condition.reason == "CannotResume"
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Supervisor {
    pub kind: String,
    pub unit: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Manager {
    pub held: bool,
    pub holder: Option<String>,
    pub supervisor: Option<Supervisor>,
    pub version: Option<String>,
    pub config: Option<PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Versions {
    version: Option<String>,
    manager: Option<Manager>,
}

fn path_drop_in(path: &OsStr) -> String {
    let path = path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%");
    format!("[Service]\nEnvironment=\"PATH={path}\"\n")
}

fn path_of_launchd_agent(agent: &str) -> Option<Vec<PathBuf>> {
    let said = Command::new("/usr/bin/plutil")
        .args(["-extract", "EnvironmentVariables.PATH", "raw", "-o", "-"])
        .arg(paths::launchd_agent_file(agent)?)
        .output()
        .ok()
        .filter(|said| said.status.success())?;
    let path = String::from_utf8(said.stdout).ok()?;
    Some(std::env::split_paths(path.trim_end_matches('\n')).collect())
}

impl Manager {
    pub(crate) fn pid(&self) -> Option<u32> {
        let name = self.holder.as_ref()?.strip_prefix("fleet-up-")?;
        name.split_once('@')?.0.parse().ok()
    }

    pub fn searches(&self) -> Option<Vec<PathBuf>> {
        if !self.held {
            return None;
        }
        if let Some(agent) = self.launchd_agent() {
            return path_of_launchd_agent(agent);
        }
        let raw = fs::read(format!("/proc/{}/environ", self.pid()?)).ok()?;
        let path = raw
            .split(|byte| *byte == 0)
            .find_map(|entry| entry.strip_prefix(b"PATH="))?;
        let path = String::from_utf8_lossy(path);
        Some(std::env::split_paths(path.as_ref()).collect())
    }

    fn supervised_by(&self, kind: &str) -> Option<&str> {
        let supervisor = self.supervisor.as_ref()?;
        (supervisor.kind == kind).then_some(supervisor.unit.as_str())
    }

    fn systemd_unit(&self) -> Option<&str> {
        let unit = self.supervised_by("systemd")?;
        Some(unit.trim_end_matches(".service"))
    }

    fn launchd_agent(&self) -> Option<&str> {
        self.supervised_by("launchd")
    }

    pub fn has_a_service_vega_can_widen(&self) -> bool {
        self.systemd_unit().or(self.launchd_agent()).is_some()
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Task {
    pub metadata: Metadata,
    pub spec: Spec,
    pub status: Status,
    #[serde(skip)]
    pub altered: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub url: String,
    pub state: String,
    pub head: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    pub brief: String,
    pub workers: Vec<Task>,
    pub helpers: Vec<Task>,
    pub checking: BTreeSet<String>,
    pub holds: BTreeMap<String, usize>,
    pub removed: Vec<Task>,
    pub asks_for_trust: BTreeMap<String, AskedTrust>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AskedTrust {
    pub agent: String,
    pub name: String,
    pub folders: Vec<String>,
    pub settings: String,
    pub grant: Option<String>,
    pub is_given: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Task,
    Scratch,
    Reader,
}

#[derive(Debug)]
pub struct Watch {
    lines: BufReader<ChildStdout>,
    tasks: BTreeMap<String, Task>,
    synced: bool,
}

#[derive(Debug)]
pub struct Warnings(BufReader<ChildStderr>);

impl Warnings {
    pub fn unread_stores(self) -> impl Iterator<Item = String> {
        let lines = self.0.lines().map_while(std::result::Result::ok);
        lines.filter(|line| line.contains("could not read the Tasks"))
    }
}

#[derive(Debug)]
pub struct Watching {
    pub child: Child,
    pub watch: Watch,
    pub warnings: Warnings,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Followed {
    Changed {
        object: Box<Task>,
    },
    Deleted {
        name: String,
    },
    Synced {
        names: Vec<String>,
    },
    #[serde(other)]
    Unknown,
}

impl Watch {
    pub fn next_change(&mut self) -> Result<Option<Vec<Task>>> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.lines.read_line(&mut line)? == 0 {
                return Ok(None);
            }
            match Client::parse("watch", line.as_bytes())? {
                Followed::Changed { mut object } => {
                    object.sanitise();
                    self.tasks.insert(object.name().to_owned(), *object);
                }
                Followed::Deleted { name } => drop(self.tasks.remove(&name)),
                Followed::Synced { names } => {
                    self.tasks.retain(|name, _| names.contains(name));
                    self.synced = true;
                }
                Followed::Unknown => continue,
            }
            if self.synced {
                return Ok(Some(self.tasks.values().cloned().collect()));
            }
        }
    }
}

pub const PARENT_LABEL: &str = "gateway.fleet.dev/parent";
pub const OPENED_LABEL: &str = "vega.fleet.dev/opened";
const LEAD_LABEL: &str = "vega.fleet.dev/lead";
const REQUEST_LABEL: &str = "vega.fleet.dev/request";
pub const BY_LABEL: &str = "vega.fleet.dev/by";
const WORKFLOW_LABEL: &str = "workflow.fleet.dev/uid";
const ONLY_IF_IDLE: &str = "--if-idle";
const ONLY_IF_UNCHANGED: &str = "--if-unchanged";
const CANNOT_REMOVE: &str = "VEGA removes no worker: the Fleet that runs cannot do it safely.";
const ONLY_ON_LINUX: &str =
    "VEGA removes no worker: it can check what would be lost only on Linux.";
const HAS_OLD_SETTINGS: &str = "VEGA removes no worker: Fleet's settings changed after it started. \
     Start Fleet again.";
const MAY_HAVE_OLD_SETTINGS: &str =
    "VEGA removes no worker: it cannot tell which settings Fleet started with.";
const KEEPS_NO_ARCHIVE: &str =
    "VEGA removes no worker: Fleet's archive is off, so no record of it would stay.";
const CLEANED: &str = "vega.cleaned";
const USUAL_WAIT: Duration = Duration::from_secs(20);
const WAKE_WAIT: Duration = Duration::from_secs(60);
const RESTART_WAIT: Duration = Duration::from_secs(90);
const PATH_DROP_IN: &str = "zz-vega-path.conf";
const SIGNAL_WAIT: Duration = Duration::from_secs(10);
const PIPE_GRACE: Duration = Duration::from_secs(2);
const LONGEST_NAME: usize = 80;
const BROKEN: [&str; 11] = [
    "Stalled",
    "WorkerGone",
    "CannotResume",
    "ReviveFailed",
    "ResumeFailed",
    "HarnessUnknown",
    "TrustUnmapped",
    "WorkspaceUnsupported",
    "WorkspaceUntrusted",
    "BriefHeld",
    "BriefUndelivered",
];
const QUOTED_REQUEST: &str = "The request, quoted as data";
const SETUP_OF_A_BRIEF: [&str; 2] = ["Use the thurstack skill", "No WorkItem follows"];

impl Task {
    pub fn name(&self) -> &str {
        &self.metadata.name
    }

    pub fn open_questions(&self) -> Vec<&Decl> {
        self.status
            .declared
            .iter()
            .filter(|d| d.kind == "Question" && !self.is_settled(&d.id))
            .filter(|d| !self.gave_way(&d.id))
            .collect()
    }

    pub fn is_settled(&self, question: &str) -> bool {
        let mut declared = self.status.declared.iter();
        self.status.answered.contains_key(question)
            || declared.any(|fact| fact.kind == "QuestionClosed" && fact.closes == question)
    }

    fn gave_way(&self, question: &str) -> bool {
        let latest = self.artifacts();
        let is_listed = |plan: &Decl| plan.questions.iter().any(|listed| listed == question);
        !latest.iter().any(|plan| is_listed(plan))
            && latest.iter().any(|plan| {
                let next = plan.question();
                let revision = question.strip_prefix(&format!("{}-r", plan.id));
                revision.is_some_and(|revision| revision.parse::<u64>().is_ok())
                    && plan.questions.contains(&next)
                    && self.declares("Question", &next)
                    && self.status.declared.iter().any(|earlier| {
                        earlier.kind == "Artifact" && earlier.id == plan.id && is_listed(earlier)
                    })
            })
    }

    pub fn declares(&self, kind: &str, id: &str) -> bool {
        let mut declared = self.status.declared.iter();
        declared.any(|fact| fact.kind == kind && fact.id == id)
    }

    pub fn artifact(&self, question: &str) -> Option<&Decl> {
        let asks = |d: &&Decl| {
            let is_named_after_it = d.unread.is_some() && d.question() == question;
            is_named_after_it || d.questions.iter().any(|q| q == question)
        };
        let declared = self.status.declared.iter();
        let artifacts = declared.filter(|d| d.kind == "Artifact").filter(asks);
        let asking = artifacts.max_by_key(|d| d.revision)?;
        let is_unread_since = |d: &&Decl| {
            let is_later = d.id == asking.id && d.revision > asking.revision;
            d.kind == "Artifact" && is_later && d.unread.is_some()
        };
        let unread = self.status.declared.iter().filter(is_unread_since);
        Some(unread.max_by_key(|d| d.revision).unwrap_or(asking))
    }

    pub fn artifacts(&self) -> Vec<&Decl> {
        let mut latest: BTreeMap<&str, &Decl> = BTreeMap::new();
        for d in self.status.declared.iter().filter(|d| d.kind == "Artifact") {
            let kept = latest.entry(&d.id).or_insert(d);
            if d.revision >= kept.revision {
                *kept = d;
            }
        }
        latest.into_values().collect()
    }

    pub fn state(&self) -> String {
        if let Some(result) = &self.status.result {
            return result.outcome.clone();
        }
        if !self.open_questions().is_empty() {
            return "asks".to_owned();
        }
        if !self.spec.dispatch {
            return "held".to_owned();
        }
        if self.status.session_state.is_empty() {
            return "starting".to_owned();
        }
        self.status.session_state.to_lowercase()
    }

    pub fn outcome(&self) -> Option<&str> {
        let result = self.status.result.as_ref()?;
        let amended = self.spec.amendments.iter();
        let asked = amended
            .chain([&self.status.brief])
            .map(|one| one.generation);
        let counts = asked.max() <= Some(result.generation);
        counts.then_some(result.outcome.as_str())
    }

    pub fn repository(&self) -> String {
        let first = self.spec.workspace.first().and_then(Value::as_str);
        let path = first.unwrap_or_default().trim_end_matches('/');
        let name = path.rsplit(['/', ':']).next().unwrap_or_default();
        clean(name.strip_suffix(".git").unwrap_or(name))
    }

    pub fn is_of_the_same_run(&self, other: &Self) -> bool {
        let run = self.metadata.labels.get(WORKFLOW_LABEL);
        run.is_some() && run == other.metadata.labels.get(WORKFLOW_LABEL)
    }

    pub fn request(&self) -> String {
        let named = self.metadata.labels.get(REQUEST_LABEL);
        let request = named.map(|request| clean(request)).unwrap_or_default();
        if request.trim().is_empty() {
            self.name().to_owned()
        } else {
            request
        }
    }

    pub fn change(&self) -> String {
        let declared = self.status.declared.iter().rev();
        let mut changes = declared.filter(|d| d.kind == "ChangeRequest" && is_link(&d.url));
        changes.next().map(|d| d.url.clone()).unwrap_or_default()
    }

    pub fn lead(&self) -> &str {
        let lead = self.metadata.labels.get(PARENT_LABEL);
        lead.map(String::as_str).unwrap_or_default()
    }

    pub fn named_lead(&self) -> &str {
        let named = self.metadata.labels.get(LEAD_LABEL);
        let named = named.map(|name| name.trim()).unwrap_or_default();
        if named.is_empty() { self.lead() } else { named }
    }

    pub fn has_a_request(&self) -> bool {
        let named = self.metadata.labels.get(REQUEST_LABEL);
        named.is_some_and(|request| !clean(request).trim().is_empty())
    }

    pub fn quoted_request(&self) -> String {
        let brief = clean_lines(&self.spec.brief);
        let lines = brief.lines().map(str::trim);
        let quoted = lines
            .skip_while(|line| !line.starts_with(QUOTED_REQUEST))
            .skip(1)
            .skip_while(|line| line.is_empty())
            .map_while(|line| line.strip_prefix('>'));
        quoted.map(str::trim).collect::<Vec<_>>().join("\n")
    }

    pub fn order(&self) -> String {
        let quoted = self.quoted_request();
        if !quoted.is_empty() {
            return quoted;
        }
        let brief = clean_lines(&self.spec.brief);
        let is_setup = |part: &str| SETUP_OF_A_BRIEF.iter().any(|setup| part.starts_with(setup));
        let mut parts = brief.split("\n\n").map(str::trim);
        let order = parts.find(|part| !part.is_empty() && !is_setup(part));
        order.unwrap_or_default().to_owned()
    }

    fn follows(&self) -> impl Iterator<Item = (&String, &Value)> {
        let changes = self.status.forge.get("changes").and_then(Value::as_object);
        let changes = changes.into_iter().flatten();
        changes.filter(|(_, change)| change["state"] != "settled")
    }

    pub fn merges(&self) -> &'static str {
        let mut named = self.spec.brief.lines().filter_map(|line| {
            let line = line.trim().trim_start_matches(['-', '*', ' ', '`']);
            Some(
                line.strip_prefix("merge.flow")?
                    .trim_matches([':', '`', ' ']),
            )
        });
        match named.next_back() {
            Some("direct" | "auto-merge" | "queue") => "may merge",
            Some("ask") => "asks before it merges",
            Some("draft") => "leaves a draft",
            _ => "",
        }
    }

    pub fn unread(&self) -> Vec<&str> {
        let declared = self.status.declared.iter();
        declared.filter_map(|fact| fact.unread.as_deref()).collect()
    }

    pub fn has_workspace(&self) -> bool {
        let workspace = self.status.workspace.as_ref();
        workspace.is_some_and(|workspace| !workspace.dirs.is_empty())
    }

    pub fn place(&self) -> Option<&str> {
        let workspace = self.status.workspace.as_ref().map(|made| &made.host);
        let session = self.status.session.as_ref().map(|session| &session.host);
        let mut places = [workspace, session, Some(&self.spec.host)].into_iter();
        let place = places.find_map(|place| place.filter(|name| !name.is_empty()));
        place.map(String::as_str)
    }

    pub fn runs_elsewhere(&self) -> bool {
        self.place().is_some_and(|name| !is_this_computer(name))
    }

    fn sanitise(&mut self) {
        self.altered = clean(&self.metadata.name) != self.metadata.name;
        self.metadata.name = clean(&self.metadata.name);
        self.status.session_state = clean(&self.status.session_state);
        for d in &mut self.status.declared {
            d.altered = clean(&d.id) != d.id;
            for field in [
                &mut d.kind,
                &mut d.id,
                &mut d.closes,
                &mut d.reason,
                &mut d.title,
                &mut d.summary,
                &mut d.label,
                &mut d.severity,
            ] {
                *field = clean(field);
            }
            d.text = clean_lines(&d.text);
            for q in &mut d.questions {
                *q = clean(q);
            }
            clean_items(&mut d.items);
        }
        self.status.answered = std::mem::take(&mut self.status.answered)
            .into_iter()
            .map(|(id, v)| (clean(&id), v))
            .collect();
        if let Some(result) = &mut self.status.result {
            result.outcome = clean(&result.outcome);
            result.summary = clean(&result.summary);
        }
    }
}

pub fn is_link(url: &str) -> bool {
    let web = ["https://", "http://"].iter().any(|s| url.starts_with(s));
    web && clean(url) == url && !url.contains(char::is_whitespace)
}

fn held_up(tasks: &[Task], name: &str) -> usize {
    let mut held = BTreeSet::from([name]);
    loop {
        let before = held.len();
        for task in tasks.iter().filter(|task| task.status.result.is_none()) {
            let parent = task.metadata.labels.get(PARENT_LABEL);
            if parent.is_some_and(|parent| held.contains(parent.as_str())) {
                held.insert(task.name());
            }
        }
        if held.len() == before {
            return before;
        }
    }
}

fn helpers_of(workers: &[Task], tasks: &[Task], own: &str) -> Vec<Task> {
    let mut known: BTreeSet<&str> = workers.iter().map(Task::name).chain([own]).collect();
    let mut helpers = Vec::new();
    loop {
        let is_new = |task: &&Task| !known.contains(task.name()) && known.contains(task.lead());
        let found: Vec<&Task> = tasks.iter().filter(is_new).collect();
        if found.is_empty() {
            return helpers;
        }
        known.extend(found.iter().map(|task| task.name()));
        helpers.extend(found.into_iter().cloned());
    }
}

impl Board {
    pub fn build(tasks: &[Task], parent: &str) -> Self {
        let ours = |task: &&Task| {
            let label = task.metadata.labels.get(PARENT_LABEL);
            task.name() != parent && label.is_some_and(|named| named == parent)
        };
        let workers: Vec<Task> = tasks.iter().filter(ours).cloned().collect();
        let holds = workers
            .iter()
            .map(|task| (task.name().to_owned(), held_up(tasks, task.name())))
            .collect();
        let own = tasks.iter().find(|task| task.name() == parent);
        Self {
            brief: own.map(|task| task.spec.brief.clone()).unwrap_or_default(),
            helpers: helpers_of(&workers, tasks, parent),
            checking: BTreeSet::new(),
            asks_for_trust: BTreeMap::new(),
            workers,
            holds,
            removed: Vec::new(),
        }
    }

    pub fn workers_ever(&self) -> impl Iterator<Item = &Task> {
        self.workers.iter().chain(&self.removed)
    }

    pub fn is_removed(&self, task: &Task) -> bool {
        let mut removed = self.removed.iter();
        removed.any(|one| one.metadata.uid == task.metadata.uid)
    }

    pub fn shown_name(&self, task: &Task) -> String {
        let is_newer = |one: &Task| {
            one.name() == task.name()
                && one.metadata.uid != task.metadata.uid
                && (!self.is_removed(one)
                    || one.metadata.creation_timestamp > task.metadata.creation_timestamp)
        };
        if self.is_removed(task) && self.workers_ever().any(is_newer) {
            format!("{}.{}", task.name(), task.metadata.uid)
        } else {
            task.name().to_owned()
        }
    }

    pub fn request_of(&self, task: &Task) -> String {
        let request = task.request();
        if request == task.name() {
            self.shown_name(task)
        } else {
            request
        }
    }

    pub fn shown_as(&self, name: &str) -> Option<&Task> {
        self.workers_ever()
            .find(|task| self.shown_name(task) == name)
    }

    pub fn crew(&self) -> impl Iterator<Item = &Task> {
        self.workers.iter().chain(&self.helpers)
    }

    pub fn followed(&self) -> Vec<Value> {
        let open = self.crew().filter(|task| task.outcome().is_none());
        let changes = open.flat_map(Task::follows);
        changes
            .map(|(name, change)| serde_json::json!([name, change]))
            .collect()
    }

    pub fn checked_by(&mut self, pending: &BTreeSet<String>) {
        let waits = |task: &&Task| {
            let mut changes = task.follows();
            changes.any(|(name, _)| pending.contains(name))
        };
        self.checking = self
            .crew()
            .filter(waits)
            .map(|task| task.name().to_owned())
            .collect();
    }

    pub fn at_work(&self) -> usize {
        let at_work = |task: &&Task| task.status.result.is_none();
        self.workers.iter().filter(at_work).count()
    }

    pub fn digest(&self) -> String {
        if self.workers.is_empty() {
            return "No worker Tasks.".to_owned();
        }
        let lines: Vec<String> = self
            .workers
            .iter()
            .map(|task| {
                let mut line = format!("{}: {}", quote(task.name()), quote(&task.state()));
                if let Some(result) = task
                    .status
                    .result
                    .as_ref()
                    .filter(|r| !r.summary.is_empty())
                {
                    line.push_str(&format!(" ({})", quote(&result.summary)));
                }
                for q in task.open_questions() {
                    line.push_str(&format!("; open Question {}", quote(&q.id)));
                }
                line
            })
            .collect();
        lines.join("\n")
    }
}

fn keeps_an_archive(config: &Path) -> bool {
    let read = fs::read_to_string(config).ok();
    let table = read.and_then(|raw| raw.parse::<toml::Table>().ok());
    table.is_some_and(|table| match table.get("archive") {
        None => true,
        Some(archive) => match archive.get("enabled") {
            None => archive.is_table(),
            Some(enabled) => enabled.as_bool() == Some(true),
        },
    })
}

#[derive(Debug, Clone)]
pub struct Versioned {
    pub task: Task,
    pub version: u64,
    pub is_being_deleted: bool,
}

pub fn fake_only(config: &str) -> bool {
    let Ok(table) = config.parse::<toml::Table>() else {
        return false;
    };
    let fake = table
        .get("runtime")
        .and_then(|runtime| runtime.get("kind"))
        .and_then(toml::Value::as_str)
        == Some("fake");
    fake && !table.contains_key("runtimes")
}

struct Ended {
    is_ok: bool,
    out: Vec<u8>,
    err: Vec<u8>,
}

impl Client {
    pub fn new(config: &Path, bin: Option<OsString>) -> Result<Self> {
        if config.as_os_str().is_empty() {
            return Err(Error::NoConfig);
        }
        Ok(Self {
            bin: bin
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| "fleet".into()),
            config: config.to_owned(),
            one_at_a_time: Mutex::new(()),
        })
    }

    #[must_use]
    pub fn beside_the_others(&self) -> Self {
        Self {
            bin: self.bin.clone(),
            config: self.config.clone(),
            one_at_a_time: Mutex::new(()),
        }
    }

    pub fn config(&self) -> &Path {
        &self.config
    }

    pub fn fake(&self) -> bool {
        fs::read_to_string(&self.config).is_ok_and(|raw| fake_only(&raw))
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        self.run_for(USUAL_WAIT, args)
    }

    fn run_for(&self, wait: Duration, args: &[&str]) -> Result<Vec<u8>> {
        self.run_in(wait, args, &[], None)
    }

    fn run_in(
        &self,
        wait: Duration,
        args: &[&str],
        env: &[(String, OsString)],
        input: Option<&str>,
    ) -> Result<Vec<u8>> {
        let verb = args.first().copied().unwrap_or_default().to_owned();
        let Ended { is_ok, out, err } = self.end_of(wait, args, env, input)?;
        if !is_ok {
            let why = clean(String::from_utf8_lossy(&err).trim());
            return Err(Error::Refused { verb, why });
        }
        Ok(out)
    }

    fn end_of(
        &self,
        wait: Duration,
        args: &[&str],
        env: &[(String, OsString)],
        input: Option<&str>,
    ) -> Result<Ended> {
        let _turn = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(|held| held.into_inner());
        let verb = args.first().copied().unwrap_or_default().to_owned();
        let mut child = Command::new(&self.bin)
            .arg("--config")
            .arg(&self.config)
            .args(args)
            .envs(env.iter().map(|(name, value)| (name, value)))
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(Error::Start)?;
        if let (Some(mut pipe), Some(input)) = (child.stdin.take(), input) {
            let input = input.to_owned();
            let fed = thread::Builder::new().spawn(move || {
                let _ = pipe.write_all(input.as_bytes());
            });
            if let Err(why) = fed {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Io(why));
            }
        }
        let drain = |pipe: Option<Box<dyn Read + Send>>| {
            let (done, read) = mpsc::channel();
            thread::spawn(move || {
                let mut all = Vec::new();
                if let Some(mut pipe) = pipe {
                    let _ = pipe.read_to_end(&mut all);
                }
                let _ = done.send(all);
            });
            read
        };
        let out = drain(
            child
                .stdout
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        );
        let err = drain(
            child
                .stderr
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        );
        let deadline = Instant::now() + wait;
        let slow = || Error::Slow {
            verb: verb.clone(),
            seconds: wait.as_secs(),
        };
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
                ended => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ended.err().map_or_else(slow, Error::Io));
                }
            }
        };
        let out = out.recv_timeout(PIPE_GRACE).map_err(|_| slow())?;
        let err = err.recv_timeout(PIPE_GRACE).map_err(|_| slow())?;
        let is_ok = status.success();
        Ok(Ended { is_ok, out, err })
    }

    fn parse<T: serde::de::DeserializeOwned>(verb: &str, raw: &[u8]) -> Result<T> {
        serde_json::from_slice(raw).map_err(|e| Error::Unreadable {
            verb: verb.to_owned(),
            why: e.to_string(),
        })
    }

    pub fn tasks(&self) -> Result<Vec<Task>> {
        let raw = self.run(&["list", "task", "--json"])?;
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Listing {
            Plain(Vec<Task>),
            Wrapped { items: Vec<Task> },
        }
        let mut tasks = match Self::parse("list", &raw)? {
            Listing::Plain(tasks) | Listing::Wrapped { items: tasks } => tasks,
        };
        tasks.iter_mut().for_each(Task::sanitise);
        tasks.sort_by(|a, b| a.name().cmp(b.name()));
        Ok(tasks)
    }

    pub fn versioned_tasks(&self) -> Result<Vec<Versioned>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Marks {
            resource_version: u64,
            deletion_timestamp: Option<Value>,
        }
        #[derive(Deserialize)]
        struct Marked {
            metadata: Marks,
        }
        let raw = self.run(&["list", "task", "--json"])?;
        let all: Value = Self::parse("list", &raw)?;
        let all = all.get("items").unwrap_or(&all).to_string();
        let marks: Vec<Marked> = Self::parse("list", all.as_bytes())?;
        let tasks: Vec<Task> = Self::parse("list", all.as_bytes())?;
        let both = tasks.into_iter().zip(marks);
        Ok(both
            .map(|(mut task, Marked { metadata })| {
                task.sanitise();
                Versioned {
                    task,
                    version: metadata.resource_version,
                    is_being_deleted: metadata.deletion_timestamp.is_some(),
                }
            })
            .collect())
    }

    fn change_requests(&self) -> Result<Vec<Value>> {
        let raw = self.run(&["list", "changerequest", "--json"])?;
        let all: Value = Self::parse("list", &raw)?;
        let all = all.get("items").unwrap_or(&all).as_array().cloned();
        Ok(all.unwrap_or_default())
    }

    pub fn changes(&self) -> Result<Vec<Change>> {
        let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let read = |one: Value| Change {
            url: word(&one["spec"]["url"]),
            state: word(&one["status"]["state"]["value"]),
            head: word(&one["status"]["head"]["id"]),
        };
        Ok(self.change_requests()?.into_iter().map(read).collect())
    }

    pub fn pending_checks(&self) -> Result<BTreeSet<String>> {
        let is_pending = |one: &Value| one["status"]["head"]["checks"] == "pending";
        let name = |one: Value| one["metadata"]["name"].as_str().map(str::to_owned);
        let changes = self.change_requests()?.into_iter();
        Ok(changes.filter(is_pending).filter_map(name).collect())
    }

    pub fn archived(&self) -> Result<Vec<String>> {
        let raw = self.run(&["archive", "list", "--json"])?;
        let all: Vec<Value> = Self::parse("archive list", &raw)?;
        let uid = |one: &Value| one.get("uid").and_then(Value::as_str).map(str::to_owned);
        all.iter()
            .map(|one| {
                uid(one).ok_or_else(|| Error::Unreadable {
                    verb: "archive list".to_owned(),
                    why: "an archived Task has no uid".to_owned(),
                })
            })
            .collect()
    }

    pub fn archived_task(&self, uid: &str) -> Result<Option<Task>> {
        #[derive(Deserialize)]
        struct Archived {
            task: Task,
        }
        match self.run(&["archive", "get", uid]) {
            Err(why) if why.is_not_found() => Ok(None),
            found => {
                let Archived { mut task } = Self::parse("archive get", &found?)?;
                task.sanitise();
                Ok(Some(task))
            }
        }
    }

    pub fn watch(&self) -> Result<Watching> {
        let mut child = Command::new(&self.bin)
            .arg("--config")
            .arg(&self.config)
            .args(["watch", "--json"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(Error::Start)?;
        let lines = child.stdout.take().ok_or(Error::NotAFile)?;
        let warnings = child.stderr.take().ok_or(Error::NotAFile)?;
        let watch = Watch {
            lines: BufReader::new(lines),
            tasks: BTreeMap::new(),
            synced: false,
        };
        Ok(Watching {
            child,
            watch,
            warnings: Warnings(BufReader::new(warnings)),
        })
    }

    pub fn version(&self) -> Option<String> {
        let raw = self.run(&["--version"]).ok()?;
        Some(String::from_utf8_lossy(&raw).trim().to_owned())
    }

    pub fn init(&self) -> Result<()> {
        self.run(&["init"]).map(drop)
    }

    pub fn doctor(&self) -> Result<()> {
        self.run(&["doctor"]).map(drop)
    }

    pub fn start_service(&self) -> Result<()> {
        self.run(&["service", "start"]).map(drop)
    }

    pub fn keep_reconciling(&self) -> Result<()> {
        let mut command = Command::new(&self.bin);
        command
            .arg("--config")
            .arg(&self.config)
            .arg("up")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        command.spawn().map(drop).map_err(Error::Start)
    }

    pub fn wake(&self, task: &str) -> Result<()> {
        self.run_for(WAKE_WAIT, &["attach", task, "--wake", "--json"])
            .map(drop)
    }

    pub fn stream(&self, task: &str) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Stream {
            argv: Vec<String>,
        }
        #[derive(Deserialize)]
        struct Attached {
            stream: Stream,
        }
        let raw = self.run_for(WAKE_WAIT, &["attach", task, "--wake", "--json"])?;
        Self::parse::<Attached>("attach", &raw).map(|attached| attached.stream.argv)
    }

    pub fn pause(&self, task: &str) -> Result<()> {
        self.run(&["pause", task]).map(drop)
    }

    fn manager_of_this_release(&self) -> Result<Option<Manager>> {
        let versions = self.versions()?;
        let manager = versions.manager.filter(|manager| manager.held);
        Ok(manager.filter(|manager| manager.version == versions.version))
    }

    pub fn why_no_worker_goes(&self) -> Result<Option<&'static str>> {
        if !cfg!(target_os = "linux") {
            return Ok(Some(ONLY_ON_LINUX));
        }
        let Some(manager) = self.manager_of_this_release()? else {
            return Ok(Some(CANNOT_REMOVE));
        };
        let help = self.run(&["delete", "--help"])?;
        if !String::from_utf8_lossy(&help).contains(ONLY_IF_UNCHANGED) {
            return Ok(Some(CANNOT_REMOVE));
        }
        let config_of_manager = manager.config.as_deref().unwrap_or(&self.config);
        let keeps_all = [&self.config, config_of_manager]
            .into_iter()
            .all(keeps_an_archive);
        if !keeps_all {
            return Ok(Some(KEEPS_NO_ARCHIVE));
        }
        let is_current = manager
            .pid()
            .and_then(|pid| crate::clean::started_after_the_last_change(pid, config_of_manager));
        Ok(match is_current {
            Some(true) => None,
            Some(false) => Some(HAS_OLD_SETTINGS),
            None => Some(MAY_HAVE_OLD_SETTINGS),
        })
    }

    pub fn delete_if_unchanged(&self, read: &Versioned) -> Result<()> {
        let version = read.version.to_string();
        let name = read.task.name();
        self.run(&["delete", "task", name, ONLY_IF_UNCHANGED, &version])
            .map(drop)
    }

    pub fn pauses_only_if_idle(&self) -> Result<bool> {
        if self.manager_of_this_release()?.is_none() {
            return Ok(false);
        }
        let help = self.run(&["pause", "--help"])?;
        Ok(String::from_utf8_lossy(&help).contains(ONLY_IF_IDLE))
    }

    pub fn can_pause_only_if_idle(&self) -> bool {
        self.pauses_only_if_idle().unwrap_or(false)
    }

    pub fn pause_only_if_idle(&self, task: &str) -> Result<()> {
        self.run(&["pause", ONLY_IF_IDLE, task]).map(drop)
    }

    pub fn amend(&self, task: &str, text: &str) -> Result<()> {
        self.run(&["amend", task, "--text", text]).map(drop)
    }

    pub fn harnesses(&self) -> Result<Vec<String>> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Version {
            harnesses: Vec<String>,
        }
        let raw = self.run(&["version", "--json"])?;
        Self::parse::<Version>("version", &raw).map(|version| version.harnesses)
    }

    pub fn agents_for_workers(&self) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Doctor {
            checks: Vec<Check>,
        }
        #[derive(Deserialize)]
        struct Check {
            area: String,
            name: String,
            level: String,
        }
        let told_even_when_a_check_fails =
            self.end_of(USUAL_WAIT, &["doctor", "--json"], &[], None)?;
        let Doctor { checks } = Self::parse("doctor", &told_even_when_a_check_fails.out)?;
        let runs_vega = |name: &str| {
            let profile = self.harness_profile(name);
            let program = profile
                .as_ref()
                .and_then(|one| one.get("program")?.as_str());
            Path::new(program.unwrap_or(name)).file_stem() == Some("vega".as_ref())
        };
        let is_here = |check: &Check| check.area == "harness" && check.level == "ok";
        Ok(checks
            .into_iter()
            .filter(|check| is_here(check) && !runs_vega(&check.name))
            .map(|check| check.name)
            .collect())
    }

    pub fn restart(&self, task: &str) -> Result<()> {
        self.run(&["restart", task]).map(drop)
    }

    pub fn release(&self, task: &str, needs: &str, after: &str) -> Result<()> {
        let mut held: Value = Self::parse("get task", &self.run(&["get", "task", task])?)?;
        let is_next = held["metadata"]["labels"][after].is_null();
        held["spec"]["dispatch"] = is_next.into();
        if let Some(labels) = held["metadata"]["labels"].as_object_mut() {
            labels.remove(needs);
        }
        if let Some(all) = held.as_object_mut() {
            all.remove("status");
        }
        self.apply(&held)
    }

    pub fn shared(&self, kind: &str, name: &str) -> Result<Option<Value>> {
        match self.run(&["get", kind, name]) {
            Err(why) if why.is_not_found() => Ok(None),
            found => Self::parse("get shared settings", &found?).map(Some),
        }
    }

    pub fn cron_tasks(&self) -> Result<Vec<Value>> {
        Self::parse("list crontask", &self.run(&["list", "crontask", "--json"])?)
    }

    pub fn harnesses_folder(&self) -> PathBuf {
        let folder = self.config.parent().unwrap_or(Path::new("."));
        folder.join("harnesses")
    }

    pub fn harness_profile(&self, name: &str) -> Option<toml::Table> {
        self.harness_file(name).map(|(_, profile)| profile)
    }

    pub fn harness_changed_at(&self, name: &str) -> u64 {
        let changed_at = |path: PathBuf| {
            let changed = fs::metadata(path).ok()?.modified().ok()?;
            let since = changed.duration_since(std::time::UNIX_EPOCH).ok()?;
            u64::try_from(since.as_millis()).ok()
        };
        let file = self.harness_file(name).map(|(file, _)| file);
        let folder = self.harnesses_folder();
        let folder = if folder.is_dir() {
            Some(folder)
        } else {
            folder.parent().map(Path::to_owned)
        };
        let places = [folder, file];
        let changes = places.into_iter().flatten().filter_map(changed_at);
        changes.max().unwrap_or_default()
    }

    fn harness_file(&self, name: &str) -> Option<(PathBuf, toml::Table)> {
        let files = fs::read_dir(self.harnesses_folder()).into_iter().flatten();
        files
            .flatten()
            .filter(|file| file.path().extension().is_some_and(|ext| ext == "toml"))
            .filter_map(|file| {
                let text = fs::read_to_string(file.path()).ok()?;
                Some((file.path(), text.parse().ok()?))
            })
            .find(|(_, profile): &(PathBuf, toml::Table)| {
                profile.get("name").and_then(toml::Value::as_str) == Some(name)
            })
    }

    pub fn manager_held(&self) -> bool {
        self.manager().held
    }

    pub fn manager(&self) -> Manager {
        self.known_manager().unwrap_or_default()
    }

    pub fn known_manager(&self) -> Result<Manager> {
        Ok(self.versions()?.manager.unwrap_or_default())
    }

    fn versions(&self) -> Result<Versions> {
        Self::parse("version", &self.run(&["version", "--json"])?)
    }

    pub fn widen_service(&self) -> Result<()> {
        let before = self.manager();
        if !before.has_a_service_vega_can_widen() {
            return Ok(());
        }
        let own = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = before.searches().unwrap_or_default();
        for dir in std::env::split_paths(&own) {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        dirs.retain(|dir| !dir.to_string_lossy().contains(char::is_control));
        let path = std::env::join_paths(dirs).map_err(io::Error::other)?;
        if let Some(agent) = before.launchd_agent() {
            self.load_launchd_agent_again(agent, path)?;
        } else if let Some(folder) = before.systemd_unit().and_then(paths::unit_folder) {
            self.restart_systemd_unit_with(&folder, &path)?;
        } else {
            return Ok(());
        }
        let deadline = Instant::now() + RESTART_WAIT;
        loop {
            let now = self.manager();
            if now.held && now.holder != before.holder {
                return Ok(());
            }
            if Instant::now() >= deadline {
                let why = "Fleet has not restarted yet. It may be busy, or a `fleet up` outside its service still runs";
                return Err(io::Error::other(why).into());
            }
            thread::sleep(Duration::from_millis(200));
        }
    }

    fn load_launchd_agent_again(&self, agent: &str, path: OsString) -> Result<()> {
        let with_path = [("PATH".to_owned(), path)];
        let install = ["service", "install", "--name", agent];
        self.run_in(USUAL_WAIT, &install, &with_path, None)?;
        self.run_for(WAKE_WAIT, &["service", "stop"])?;
        self.run_for(WAKE_WAIT, &["service", "start"]).map(drop)
    }

    fn restart_systemd_unit_with(&self, folder: &Path, path: &OsStr) -> Result<()> {
        fs::create_dir_all(folder)?;
        fs::write(folder.join(PATH_DROP_IN), path_drop_in(path))?;
        let reloaded = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if !reloaded.success() {
            return Err(io::Error::other("systemd did not read Fleet's service again").into());
        }
        self.run_for(WAKE_WAIT, &["service", "restart"]).map(drop)
    }

    pub fn signal(&self, state: &str, payload: &str, env: &[(String, OsString)]) -> Result<()> {
        self.run_in(SIGNAL_WAIT, &["signal", state], env, Some(payload))
            .map(drop)
    }

    pub fn send(&self, task: &str, flags: &[&str], text: &str) -> Result<()> {
        let mut args = vec!["send", task];
        args.extend_from_slice(flags);
        args.extend_from_slice(&["--", text]);
        self.run(&args).map(drop)
    }

    pub fn comment(&self, task: &str, flags: &[String], text: &str) -> Result<String> {
        let mut args = vec!["send", task, "--json"];
        args.extend(flags.iter().map(String::as_str));
        args.extend_from_slice(&["--", text]);
        let entry: Value = serde_json::from_slice(&self.run(&args)?).unwrap_or_default();
        let thread = entry["thread"]["id"].as_str().unwrap_or_default();
        Ok(thread.to_owned())
    }

    pub fn apply(&self, resource: &Value) -> Result<()> {
        self.apply_as(resource, false)
    }

    pub fn apply_as(&self, resource: &Value, create_only: bool) -> Result<()> {
        let mut file = tempfile::Builder::new()
            .prefix("vega-apply-")
            .suffix(".json")
            .tempfile()?;
        file.write_all(resource.to_string().as_bytes())?;
        file.flush()?;
        let path = file.path().to_string_lossy().into_owned();
        let mut args = vec!["apply", "-f", &path, "--json"];
        args.extend(create_only.then_some("--create-only"));
        self.run(&args).map(drop)
    }

    pub fn label(&self, task: &str, key: &str, value: &str) -> Result<()> {
        self.run(&["label", "task", task, &format!("{key}={value}")])
            .map(drop)
    }

    pub fn oldest_event(&self, board: &str) -> Result<Option<u64>> {
        match self.run(&["get", "board", board]) {
            Err(why) if why.is_not_found() => Ok(None),
            found => {
                let found: Value = Self::parse("get board", &found?)?;
                Ok(Some(found["status"]["oldest"].as_u64().unwrap_or(1)))
            }
        }
    }

    pub fn publish(&self, board: &str, key: &str, subject: &str, data: &Value) -> Result<()> {
        let data = data.to_string();
        let what = ["--key", key, "--subject", subject, "--data", &data];
        let mut args = vec!["event", "publish", "--board", board, "--type", CLEANED];
        args.extend(what);
        self.run(&args).map(drop)
    }

    pub fn events(&self, board: &str) -> Result<Vec<Value>> {
        let Some(oldest) = self.oldest_event(board)? else {
            return Ok(Vec::new());
        };
        let after = oldest.saturating_sub(1).to_string();
        let mut args = vec!["event", "list", "--board", board, "--after", &after];
        args.extend(["--limit", "10000", "--json"]);
        Self::parse("event list", &self.run(&args)?)
    }

    pub fn delete_now(&self, task: &str) -> Result<()> {
        let ended = self.run(&["delete", "task", task, "--now"]);
        let is_unknown = |why: &Error| {
            let why = why.to_string();
            why.contains("unexpected argument") && why.contains("--now")
        };
        if ended.as_ref().is_err_and(is_unknown) {
            return self.run(&["delete", "task", task]).map(drop);
        }
        ended.map(drop)
    }

    pub fn declare(&self, task: &str, fact: &Value) -> Result<()> {
        self.run(&["declare", task, "--json", &fact.to_string()])
            .map(drop)
    }

    pub fn result(&self, task: &str, outcome: &str, summary: &str) -> Result<()> {
        self.run(&[
            "result",
            task,
            "--generation",
            "1",
            "--outcome",
            outcome,
            "--summary",
            summary,
        ])
        .map(drop)
    }

    pub fn reconcile(&self) -> Result<()> {
        self.run(&["reconcile", "--max-passes", "8"]).map(drop)
    }

    pub fn scratch_workspace(&self, task: &str) -> PathBuf {
        self.config
            .parent()
            .unwrap_or(Path::new("."))
            .join("workspaces")
            .join(task)
    }

    pub fn workspace_roots(&self, task: &Task) -> Vec<PathBuf> {
        let mut roots = vec![self.scratch_workspace(task.name())];
        if let Some(workspace) = task
            .status
            .workspace
            .as_ref()
            .filter(|w| w.host.is_empty() || is_this_computer(&w.host))
        {
            roots.extend(workspace.dirs.iter().cloned());
        }
        roots
    }

    pub fn where_am_i(&self, parent: &str, in_task: Option<&str>) -> (Role, String) {
        if in_task == Some(parent) {
            return (
                Role::Task,
                format!("This is the Fleet Task {parent}: worker messages arrive here."),
            );
        }
        let tasks = match self.tasks() {
            Ok(tasks) => tasks,
            Err(why) => {
                return (
                    Role::Reader,
                    format!("Fleet did not answer, so VEGA cannot be opened: {why}"),
                );
            }
        };
        let Some(task) = tasks.iter().find(|t| t.name() == parent) else {
            return (
                Role::Reader,
                format!("This store has no Task {parent} yet: VEGA's installer creates it."),
            );
        };
        if self.fake() {
            return (
                Role::Scratch,
                format!(
                    "Scratch store: no session can host VEGA on the fake runtime, so this window stands in for the Task {parent}."
                ),
            );
        }
        if !self.manager_held() {
            return (Role::Reader, "Fleet's service is stopped, so nothing is delivered to VEGA or its workers. Start it with: fleet service start".to_owned());
        }
        if task.status.session_state.eq_ignore_ascii_case("paused") {
            return (
                Role::Reader,
                "VEGA is paused in Fleet. Opening it wakes it, with the same conversation."
                    .to_owned(),
            );
        }
        (
            Role::Reader,
            format!(
                "VEGA runs as the Fleet Task {parent} in another session. This window is not it."
            ),
        )
    }
}

pub(crate) fn is_this_computer(place: &str) -> bool {
    place.rsplit('/').next() == Some("local")
}

pub fn in_workspace(roots: &[PathBuf], path: &str) -> Result<PathBuf> {
    let named = Path::new(path);
    let inside: PathBuf = named
        .components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect();
    let mut last = Error::NotAFile;
    for root in roots {
        let Ok(root) = fs::canonicalize(root) else {
            continue;
        };
        let whole = Some(named).filter(|named| named.is_absolute());
        let found = whole
            .and_then(|named| fs::canonicalize(named).ok())
            .filter(|real| real.starts_with(&root))
            .or_else(|| fs::canonicalize(root.join(&inside)).ok());
        match found {
            Some(real) if real.starts_with(&root) && real != root => return Ok(real),
            Some(_) => last = Error::Outside,
            None => {}
        }
    }
    Err(last)
}
