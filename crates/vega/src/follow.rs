use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::process::Child;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Serialize, Serializer};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::fleet::{Board, Client, Decl, OPENED_LABEL, Task, is_link};
use crate::markdown;
use crate::pages::{self, Copy, Interface, Server, Store};
use crate::plan::{self, APPROVE, Choice, QItem, Source, State, WHOLE_QUESTION};
use crate::removed::Removed;
use crate::text::{clean, clean_lines, clean_typed, cut};
use crate::trust;

const PARTLY_READ: &str =
    "VEGA could not read all of this question: its worker may ask more than you see here.";
const NO_COPY: &str = "its worker is gone, and VEGA kept no copy of it";
const NOT_READ: &str = "A question VEGA could not read";
const AGAIN: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Shown {
    pub task: String,
    pub id: String,
    pub title: String,
    pub path: String,
    pub revision: u64,
    pub summary: String,
    pub questions: Vec<String>,
    pub links: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "address")]
    pub live: Option<Interface>,
    pub done: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    pub copies: Vec<Page>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub missing: String,
    #[serde(skip)]
    pub may_come: bool,
    #[serde(skip)]
    pub document: Option<PathBuf>,
}

fn address<S: Serializer>(live: &Option<Interface>, to: S) -> Result<S::Ok, S::Error> {
    live.as_ref().map(Interface::url).serialize(to)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Page {
    pub revision: u64,
    pub summary: String,
    pub url: String,
    pub markdown: bool,
    pub picture: bool,
    pub places: Option<&'static str>,
    #[serde(skip)]
    pub copy: Copy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub key: String,
    pub state: State,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loaded {
    pub board: Board,
    pub artifacts: Vec<Shown>,
    pub plans: Vec<Opened>,
}

impl Loaded {
    fn waits_for_a_file(&self) -> bool {
        self.artifacts.iter().any(|shown| shown.may_come)
    }
}

#[derive(Debug)]
pub struct Reader {
    pub client: Arc<Client>,
    pub parent: String,
    pub store: Store,
    pub pages: Arc<Server>,
}

pub fn key(task: &Task, question: &str) -> String {
    let named = format!("{}\0{}\0{question}", task.name(), task.metadata.uid);
    let sum = Sha256::digest(named.as_bytes());
    sum[..12].iter().map(|b| format!("{b:02x}")).collect()
}

fn sendable(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('-') && clean(id) == id
}

fn decisions(question: &Decl, in_plan: Vec<QItem>) -> (Vec<QItem>, Source) {
    let whole = || QItem {
        id: WHOLE_QUESTION.to_owned(),
        question: clean_lines(&question.text),
        ..QItem::default()
    };
    if let Some(listed) = plan::decisions(&question.text) {
        return (listed, Source::List);
    }
    let found = [in_plan, question.items.clone()];
    if let Some(items) = found.into_iter().find(|items| !items.is_empty()) {
        return (items, Source::Elsewhere);
    }
    plan::asked_in(&clean_typed(&question.text)).unwrap_or_else(|| (vec![whole()], Source::Whole))
}

impl Reader {
    fn shown(&self, task: &Task, latest: &Decl) -> Shown {
        let kept = self.store.keep(&self.client, task, latest);
        self.shown_with(task, latest, kept)
    }

    fn shown_with(
        &self,
        task: &Task,
        latest: &Decl,
        kept: Result<pages::Copy, pages::Error>,
    ) -> Shown {
        let copies = task
            .status
            .declared
            .iter()
            .filter(|d| d.kind == "Artifact" && d.id == latest.id)
            .filter_map(|d| {
                let copy = self.store.find(task, d).ok()??;
                Some(Page {
                    revision: d.revision,
                    summary: clean(&d.summary),
                    url: self.pages.url(&copy),
                    markdown: copy.markdown(),
                    picture: copy.picture(),
                    places: copy.places(),
                    copy,
                })
            })
            .collect();
        let links = latest.renders.iter().map(|render| render.url.clone());
        Shown {
            task: task.name().to_owned(),
            id: latest.id.clone(),
            title: clean(&latest.title),
            path: latest
                .source
                .as_ref()
                .map(|s| clean(&s.path))
                .unwrap_or_default(),
            revision: latest.revision,
            summary: clean(&latest.summary),
            questions: latest.questions.clone(),
            links: links.filter(|url| is_link(url)).collect(),
            live: Interface::of(task, latest),
            done: false,
            gone: false,
            copies,
            may_come: match kept {
                Err(pages::Error::Unsettled) => true,
                Err(
                    pages::Error::NoWorkspace
                    | pages::Error::Source(_)
                    | pages::Error::NoIndex
                    | pages::Error::Io(_),
                ) => task.status.result.is_none(),
                _ => false,
            },
            document: kept
                .as_ref()
                .ok()
                .filter(|copy| copy.markdown())
                .map(|copy| copy.main.clone()),
            missing: match kept {
                Err(why) if latest.source.is_some() || latest.unread.is_some() => why.to_string(),
                _ => String::new(),
            },
        }
    }

    fn shown_without_its_worker(&self, board: &Board, task: &Task, latest: &Decl) -> Shown {
        let found = self.store.find(task, latest);
        let kept = found.and_then(|copy| copy.ok_or(pages::Error::NoWorkspace));
        let mut shown = self.shown_with(task, latest, kept);
        shown.task = board.shown_name(task);
        shown.gone = true;
        shown.may_come = false;
        if shown.live.take().is_some() {
            shown.links.clear();
        }
        if !shown.missing.is_empty() {
            NO_COPY.clone_into(&mut shown.missing);
        }
        shown
    }

    fn opened(&self, task: &Task, question: &Decl, before: &[Opened]) -> Option<Opened> {
        if task.altered || question.altered || !sendable(&question.id) {
            return None;
        }
        let key = key(task, &question.id);
        let mut state = State {
            task: task.name().to_owned(),
            question: question.id.clone(),
            title: format!("Question from {}", task.name()),
            ..State::default()
        };
        let mut own = Vec::new();
        let mut is_a_plan_read = false;
        if let Some(artifact) = task.artifact(&question.id) {
            state.artifact.clone_from(&artifact.id);
            state.title = clean(&artifact.title);
            state.revision = artifact.revision;
            let copy = self.store.keep(&self.client, task, artifact);
            if matches!(copy, Err(pages::Error::Unsettled)) {
                let mut shown = before.iter().find(|opened| opened.key == key)?.clone();
                shown.state.changing = true;
                return Some(shown);
            }
            let has_all = matches!(copy, Ok(_) | Err(pages::Error::NoSource));
            if let Err(why) = &copy
                && !has_all
            {
                state.not_shown = format!("VEGA cannot show “{}”: {why}.", state.title);
                state.artifact.clear();
            }
            let markdown = copy.ok().filter(crate::pages::Copy::markdown);
            let raw = markdown
                .as_ref()
                .and_then(|copy| crate::web::plain_file(&copy.main, crate::web::DOCUMENT_LIMIT));
            is_a_plan_read = has_all
                && markdown.is_some() == raw.is_some()
                && artifact.is_plan_for(&question.id);
            if let Some(raw) = raw {
                let raw = clean_typed(&String::from_utf8_lossy(&raw));
                let plan = if artifact.questions.first() == Some(&question.id) {
                    markdown::parse_plan(&raw)
                } else {
                    markdown::parse(&raw)
                };
                state.blocks = plan.blocks;
                own = plan.decisions;
            }
        }
        if question.unread.is_some() {
            is_a_plan_read = false;
            state.artifact.clear();
            if state.not_shown.is_empty() {
                state.not_shown = PARTLY_READ.to_owned();
            }
        }
        let asked = clean_typed(&question.text);
        if state.blocks.is_empty() {
            state.blocks = markdown::parse(&asked).blocks;
        }
        let (mut items, source) = decisions(question, own);
        if question.unread.is_some() && source == Source::Whole && asked.trim().is_empty() {
            items[0].question = NOT_READ.to_owned();
        }
        state.approves = is_a_plan_read
            && source == Source::Whole
            && items[0].options.is_empty()
            && !plan::holds_decisions(&asked);
        if state.approves {
            items[0].options = vec![Choice {
                key: "A".to_owned(),
                label: APPROVE.to_owned(),
                then: String::new(),
            }];
        }
        state.intro = plan::around(&asked, &items, source);
        state.items = items;
        Some(Opened { key, state })
    }

    pub fn read(&self, mut board: Board, before: &[Opened]) -> Loaded {
        for task in &mut board.removed {
            if let Some(opened) = self.store.opened(task) {
                let label = OPENED_LABEL.to_owned();
                task.metadata.labels.insert(label, opened);
            }
        }
        let mut artifacts = Vec::new();
        for task in &board.workers {
            let latest = task.artifacts().into_iter().filter(|d| !d.altered);
            artifacts.extend(latest.map(|d| self.shown(task, d)));
        }
        for task in &board.removed {
            let latest = task.artifacts().into_iter().filter(|d| !d.altered);
            artifacts.extend(latest.map(|d| self.shown_without_its_worker(&board, task, d)));
        }
        let plans = board
            .workers
            .iter()
            .flat_map(|task| task.open_questions().into_iter().map(move |q| (task, q)))
            .filter_map(|(task, question)| self.opened(task, question, before))
            .collect();
        Loaded {
            board,
            artifacts,
            plans,
        }
    }
}

#[derive(Debug, Default)]
struct Watching {
    child: Option<Child>,
    stopped: bool,
}

#[derive(Debug, Clone, Default)]
struct Held(Arc<Mutex<Watching>>);

impl Held {
    fn lock(&self) -> MutexGuard<'_, Watching> {
        self.0.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn hold(&self, child: Child) -> bool {
        let mut watching = self.lock();
        watching.child = Some(child);
        let stopped = watching.stopped;
        drop(watching);
        if stopped {
            self.end();
        }
        !stopped
    }

    fn end(&self) {
        if let Some(mut child) = self.lock().child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Debug)]
pub struct Following(Held);

impl Drop for Following {
    fn drop(&mut self) {
        self.0.lock().stopped = true;
        self.0.end();
    }
}

enum News {
    Changed(Board),
    ReadWhatIsRemoved,
    Trouble(String),
}

#[derive(Default)]
struct Checks {
    followed: Vec<Value>,
    pending: BTreeSet<String>,
}

impl Checks {
    fn pending(&mut self, client: &Client, board: &Board) -> &BTreeSet<String> {
        let followed = board.followed();
        if followed != self.followed {
            let read = if followed.is_empty() {
                Ok(BTreeSet::new())
            } else {
                client.pending_checks()
            };
            self.followed = if read.is_ok() { followed } else { Vec::new() };
            self.pending = read.unwrap_or_default();
        }
        &self.pending
    }
}

fn watch(
    client: &Client,
    parent: &str,
    held: &Held,
    news: &Sender<News>,
    (removed, wake): (&Removed, &Sender<()>),
) -> String {
    let started = match client.watch() {
        Ok(started) => started,
        Err(why) => return why.to_string(),
    };
    if !held.hold(started.child) {
        return String::new();
    }
    let (warnings, warned) = (started.warnings, news.clone());
    thread::spawn(move || {
        for why in warnings.unread_stores() {
            if warned.send(News::Trouble(why)).is_err() {
                return;
            }
        }
    });
    let mut watch = started.watch;
    let mut checks = Checks::default();
    let mut is_first = true;
    loop {
        let tasks = match watch.next_change() {
            Ok(Some(tasks)) => tasks,
            Ok(None) => return "`fleet watch` ended".to_owned(),
            Err(why) => return why.to_string(),
        };
        let mut board = Board::build(&tasks, parent);
        board.checked_by(checks.pending(client, &board));
        let is_to_be_read = removed.has_lost_one(&tasks, &board) || is_first;
        is_first = false;
        trust::find_who_asks(client, &tasks, parent, &mut board);
        if news.send(News::Changed(board)).is_err() {
            return String::new();
        }
        if is_to_be_read && wake.send(()).is_err() {
            return String::new();
        }
    }
}

fn tell_all(
    reader: &Reader,
    news: &Receiver<News>,
    removed: &Removed,
    tell: impl Fn(Result<Loaded, String>) -> bool,
) {
    let mut last: Option<Loaded> = None;
    let mut last_from_fleet: Option<Board> = None;
    let mut trouble: Option<String> = None;
    let mut look_again = Instant::now();
    loop {
        let waits = last.as_ref().is_some_and(Loaded::waits_for_a_file);
        let next = if waits {
            news.recv_timeout(look_again.saturating_duration_since(Instant::now()))
        } else {
            news.recv().map_err(RecvTimeoutError::from)
        };
        let is_from_fleet = matches!(next, Ok(News::Changed(_)));
        let mut board = match (next, &last) {
            (Ok(News::Trouble(why)), _) => {
                let why = cut(&clean(&why), 300);
                if trouble.as_ref() != Some(&why) && !tell(Err(why.clone())) {
                    return;
                }
                trouble = Some(why);
                continue;
            }
            (Ok(News::Changed(board)), _) => board,
            (Ok(News::ReadWhatIsRemoved), Some(last)) => last.board.clone(),
            (Ok(News::ReadWhatIsRemoved), _) => continue,
            (Err(RecvTimeoutError::Timeout), Some(last)) if trouble.is_none() => last.board.clone(),
            (Err(RecvTimeoutError::Timeout), _) => {
                look_again = Instant::now() + AGAIN;
                continue;
            }
            (Err(RecvTimeoutError::Disconnected), _) => return,
        };
        board.removed = removed.shown_beside(&board);
        let is_known = last_from_fleet.as_ref() == Some(&board);
        if is_from_fleet && trouble.is_none() && is_known {
            continue;
        }
        last_from_fleet = Some(board.clone());
        let loaded = reader.read(board, last.as_ref().map_or(&[], |last| &last.plans));
        look_again = Instant::now() + AGAIN;
        let has_recovered = is_from_fleet && trouble.take().is_some();
        let is_news = has_recovered || last.as_ref() != Some(&loaded);
        if is_news && !tell(Ok(loaded.clone())) {
            return;
        }
        if let Some(why) = trouble.as_ref().filter(|_| is_news)
            && !tell(Err(why.clone()))
        {
            return;
        }
        last = Some(loaded);
    }
}

pub fn follow(
    reader: Reader,
    tell: impl Fn(Result<Loaded, String>) -> bool + Send + 'static,
) -> io::Result<Following> {
    let held = Held::default();
    let (news, told) = mpsc::channel();
    let (client, parent) = (Arc::clone(&reader.client), reader.parent.clone());
    let removed = Removed::default();
    let (wake, woken) = mpsc::channel();
    let (archive, of, read) = (client.beside_the_others(), parent.clone(), news.clone());
    let reading = removed.clone();
    thread::Builder::new()
        .name("vega-removed".to_owned())
        .spawn(move || {
            let tell = || read.send(News::ReadWhatIsRemoved).is_ok();
            reading.keep_read(&archive, &of, &woken, tell);
        })?;
    let watching = held.clone();
    let seen = removed.clone();
    thread::Builder::new()
        .name("vega-watch".to_owned())
        .spawn(move || {
            loop {
                let why = watch(&client, &parent, &watching, &news, (&seen, &wake));
                watching.end();
                if watching.lock().stopped || news.send(News::Trouble(why)).is_err() {
                    return;
                }
                thread::sleep(AGAIN);
            }
        })?;
    let telling = held.clone();
    thread::Builder::new()
        .name("vega-follow".to_owned())
        .spawn(move || {
            tell_all(&reader, &told, &removed, tell);
            telling.lock().stopped = true;
            telling.end();
        })?;
    Ok(Following(held))
}
