use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};

use super::{Desk, Effect, Msg, conflict};
use crate::core::{self, Agent, CLAUDE, Event, Options, OwnTools, Usage, Verdict};
use crate::fleet::Task;
use crate::follow::Shown;
use crate::plan::QItem;
use crate::reader::{self, Exchange, Given, Material, Scope, Stage};
use crate::repository::{self, Repository};
use crate::text::{clean, cut, tidy_line};
use crate::web::Refusal;

pub const ASK_MODEL: &str = "haiku";
const LONGEST_QUESTION: usize = 2_000;
const UNUSED: Duration = Duration::from_secs(600);
const LONGEST_TURN: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Read {
    pub task: String,
    pub artifact: String,
    pub revision: u64,
}

#[derive(Debug, Default)]
struct Page {
    file: PathBuf,
    asked: Vec<Exchange>,
}

#[derive(Debug, Serialize)]
struct Checkout {
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    elsewhere: String,
    #[serde(skip)]
    repository: Option<Repository>,
}

impl Checkout {
    fn of(task: &Task) -> Option<Self> {
        if task.runs_elsewhere() && task.has_workspace() {
            return Some(Self {
                name: task.repository(),
                elsewhere: clean(task.place().unwrap_or_default()),
                repository: None,
            });
        }
        let made = task.status.workspace.as_ref()?;
        let repository = made.dirs.iter().find_map(|dir| Repository::open(dir))?;
        let name = repository.folder().file_name().unwrap_or_default();
        Some(Self {
            name: clean(&name.to_string_lossy()),
            elsewhere: String::new(),
            repository: Some(repository),
        })
    }
}

#[derive(Debug)]
struct Session {
    id: u64,
    read: Read,
    beside: PathBuf,
    scope: Scope,
    own_tools: Option<OwnTools>,
    agent: Option<Box<dyn Agent>>,
    material: Material,
    opened: bool,
    answering: Option<String>,
    said: String,
    spent: Usage,
    before: Usage,
    since: Instant,
}

#[derive(Debug)]
pub struct Unsettled {
    reader: u64,
    material: Material,
    exchange: Exchange,
    said: String,
}

impl Unsettled {
    fn settled(mut self) -> Exchange {
        self.material.settle(&mut self.exchange, &self.said);
        self.exchange
    }

    pub fn settle(self) -> Msg {
        Msg::Settled(self.reader, Box::new(self.settled()))
    }
}

#[derive(Debug, Default)]
pub(super) struct Readers {
    program: Option<PathBuf>,
    checkouts: BTreeMap<String, Checkout>,
    pages: BTreeMap<Read, Page>,
    session: Option<Session>,
    sessions: u64,
    under_way: BTreeMap<String, UnderWay>,
}

#[derive(Debug)]
struct UnderWay {
    since: Instant,
    picture: Option<String>,
}

impl Readers {
    pub(super) fn new() -> Self {
        Self {
            program: std::env::current_exe().ok(),
            ..Self::default()
        }
    }
}

#[derive(Serialize)]
struct Told<'a> {
    #[serde(flatten)]
    read: &'a Read,
    #[serde(flatten)]
    exchange: &'a Exchange,
}

impl Desk {
    fn shown(&self, task: &str, artifact: &str) -> Option<&Shown> {
        let same = |shown: &&Shown| shown.task == task && shown.id == artifact;
        self.artifacts.iter().find(same)
    }

    pub(super) fn has_a_reader(&self) -> bool {
        self.agent_name() == CLAUDE.agent
    }

    pub(super) fn asked_view(&self) -> Value {
        let pages = self.readers.pages.iter();
        let mut told: Vec<Told<'_>> = pages
            .flat_map(|(read, page)| {
                page.asked
                    .iter()
                    .map(move |exchange| Told { read, exchange })
            })
            .collect();
        told.sort_by_key(|one| one.exchange.asked);
        json!(told)
    }

    pub(super) fn checkouts_view(&self) -> Value {
        json!(self.readers.checkouts)
    }

    fn find_checkouts(&mut self) {
        let shown = |task: &&Task| self.artifacts.iter().any(|one| one.task == task.name());
        let workers = self.board.workers.iter().filter(shown);
        let found = workers.filter_map(|task| Some((task.name().to_owned(), Checkout::of(task)?)));
        self.readers.checkouts = found.collect();
    }

    pub(super) fn find_what_was_asked(&mut self) {
        self.find_checkouts();
        let mut before = std::mem::take(&mut self.readers.pages);
        for shown in &self.artifacts {
            for copy in &shown.copies {
                let read = Read {
                    task: shown.task.clone(),
                    artifact: shown.id.clone(),
                    revision: copy.revision,
                };
                let file = reader::file_beside(&copy.copy.main);
                let kept = before.remove(&read).filter(|page| page.file == file);
                let page = kept.unwrap_or_else(|| {
                    let asked = if self.is_answered(shown) {
                        let _ = reader::save(&file, &[]);
                        Vec::new()
                    } else {
                        reader::load(&file)
                    };
                    Page { file, asked }
                });
                self.readers.pages.insert(read, page);
            }
        }
        for one in before.values().flat_map(|page| &page.asked) {
            self.readers.under_way.remove(&one.id);
        }
    }

    fn is_answered(&self, shown: &Shown) -> bool {
        let worker = self.board.shown_as(&shown.task);
        let given = |id: &String| worker.is_some_and(|task| task.status.answered.contains_key(id));
        !shown.questions.is_empty() && shown.questions.iter().all(given)
    }

    pub(super) fn forget_what_was_asked(&mut self, task: &str, artifact: &str) {
        let still_open = self.reviews.values().any(|review| {
            let state = review.state();
            state.task == task && state.artifact == artifact
        });
        if still_open {
            return;
        }
        for (read, page) in &mut self.readers.pages {
            let is_it = read.task == task && read.artifact == artifact;
            if is_it && !page.asked.is_empty() {
                for one in &page.asked {
                    self.readers.under_way.remove(&one.id);
                }
                page.asked.clear();
                let _ = reader::save(&page.file, &page.asked);
            }
        }
        self.leave(task, artifact);
    }

    fn repository(&self, read: &Read, scope: Scope) -> Result<Option<Repository>, String> {
        if scope == Scope::Artifact {
            return Ok(None);
        }
        let checkout = self.readers.checkouts.get(&read.task);
        let found = checkout.and_then(|checkout| checkout.repository.clone());
        found
            .map(Some)
            .ok_or_else(|| format!("VEGA cannot read the repository of {} here", read.task))
    }

    fn places(&self, read: &Read) -> Option<&'static str> {
        let copies = &self.shown(&read.task, &read.artifact)?.copies;
        let copy = copies.iter().find(|copy| copy.revision == read.revision)?;
        copy.places
    }

    fn may_see(&self, read: &Read, scope: Scope, picture: &str) -> Result<(), &'static str> {
        match self.places(read) {
            Some("audio") => Err("a reader cannot hear a sound"),
            Some(_) if scope != Scope::Artifact => Err("only the quick reader sees a picture"),
            Some(_) if !reader::is_picture(picture) => Err("VEGA got no picture of it"),
            None if !picture.is_empty() => Err("this artifact is no picture"),
            _ => Ok(()),
        }
    }

    fn given(&self, read: &Read, scope: Scope) -> Result<Material, String> {
        let shown = self
            .shown(&read.task, &read.artifact)
            .ok_or("this artifact is gone")?;
        let copies: Vec<(u64, PathBuf)> = shown
            .copies
            .iter()
            .map(|copy| (copy.revision, copy.copy.main.clone()))
            .collect();
        if self.places(read).is_some() {
            return Material::new(&Given {
                title: &shown.title,
                revisions: vec![(read.revision, reader::IN_THE_PICTURE.to_owned())],
                items: Vec::new(),
                brief: "",
                earlier: &[],
                repository: None,
            });
        }
        let items: Vec<QItem> = self
            .reviews
            .values()
            .map(|review| review.state())
            .filter(|state| state.task == read.task && state.artifact == read.artifact)
            .flat_map(|state| state.items.clone())
            .collect();
        let worker = self.board.shown_as(&read.task);
        let earlier = self.readers.pages.get(read);
        Material::new(&Given {
            title: &shown.title,
            revisions: reader::newest_last(&copies, read.revision)?,
            items,
            brief: worker.map_or("", |task| task.spec.brief.as_str()),
            earlier: earlier.map_or(&[], |page| page.asked.as_slice()),
            repository: self.repository(read, scope)?,
        })
    }

    fn may_read(&self, read: &Read) -> Result<(), Refusal> {
        if !self.has_a_reader() {
            return Err(conflict("quick questions need Claude as the agent"));
        }
        if !self.readers.pages.contains_key(read) {
            return Err(conflict("VEGA has no copy of this revision"));
        }
        Ok(())
    }

    fn open_reader(&mut self, read: &Read, scope: Scope, now: Instant) -> Result<(), Refusal> {
        let is_answering = self.is_answering();
        let own_tools = self.own_tools(read, scope).map_err(conflict)?;
        let beside = self.readers.pages.get(read).map(|page| &page.file);
        let is_of_it = |one: &&mut Session| one.read == *read && Some(&one.beside) == beside;
        if let Some(session) = self.readers.session.as_mut().filter(is_of_it) {
            if session.scope == scope && session.own_tools == own_tools {
                session.since = now;
                return Ok(());
            }
            if is_answering {
                return Ok(());
            }
        }
        let material = self.given(read, scope).map_err(conflict)?;
        self.end_reader("The reader went on to another document or revision. Ask again.");
        self.start_reader(read.clone(), scope, material, now)
            .map_err(conflict)
    }

    fn is_answering(&self) -> bool {
        let page = |session: &Session| self.readers.pages.get(&session.read);
        let page = self.readers.session.as_ref().and_then(page);
        page.is_some_and(|page| page.asked.iter().any(|one| one.stage == Stage::Waiting))
    }

    pub(super) fn prepare(
        &mut self,
        read: Read,
        scope: Scope,
        now: Instant,
    ) -> Result<(), Refusal> {
        self.may_read(&read)?;
        if self.is_answering() {
            return Ok(());
        }
        self.open_reader(&read, scope, now)
    }

    pub(super) fn ask(
        &mut self,
        (read, scope): (Read, Scope),
        (quote, text): (&str, &str),
        picture: String,
        now: Instant,
    ) -> Result<(), Refusal> {
        self.may_read(&read)?;
        self.may_see(&read, scope, &picture).map_err(conflict)?;
        let question = tidy_line(text);
        if question.is_empty() {
            return Err(conflict("the question is empty"));
        }
        self.repository(&read, scope).map_err(conflict)?;
        self.open_reader(&read, scope, now)?;
        let id = crate::web::random_hex(6).map_err(conflict)?;
        let under_way = UnderWay {
            since: now,
            picture: Some(picture).filter(|picture| !picture.is_empty()),
        };
        self.readers.under_way.insert(id.clone(), under_way);
        if let Some(page) = self.readers.pages.get_mut(&read) {
            page.asked.push(Exchange {
                id,
                asked: now_in_micros(),
                quote: cut(&tidy_line(quote), LONGEST_QUESTION),
                question: cut(&question, LONGEST_QUESTION),
                scope,
                ..Exchange::default()
            });
        }
        self.pump_reader(now);
        Ok(())
    }

    fn own_tools(&self, read: &Read, scope: Scope) -> Result<Option<OwnTools>, String> {
        let Some(repository) = self.repository(read, scope)? else {
            return Ok(None);
        };
        let program = self.readers.program.clone();
        Ok(Some(OwnTools {
            program: program.ok_or("VEGA does not know its own program")?,
            args: vec![
                "repository".to_owned(),
                repository.folder().to_string_lossy().into_owned(),
            ],
            names: &repository::TOOLS,
        }))
    }

    fn start_reader(
        &mut self,
        read: Read,
        scope: Scope,
        material: Material,
        now: Instant,
    ) -> Result<(), String> {
        let folder = self.cfg.home.empty_folder();
        let own_tools = self.own_tools(&read, scope)?;
        let system = match self.places(&read) {
            Some(_) => reader::SYSTEM_OF_A_PICTURE,
            None => scope.system(),
        };
        let page = self.readers.pages.get(&read);
        let beside = page.map(|page| page.file.clone()).unwrap_or_default();
        self.readers.sessions += 1;
        let id = self.readers.sessions;
        self.out.push(Effect::StartReader {
            id,
            options: Options {
                dir: folder.map_err(|why| why.to_string())?,
                model: self.cfg.ask_model.clone(),
                mode: "default".to_owned(),
                system: system.to_owned(),
                sealed: true,
                own_tools: own_tools.clone(),
                programs: self.cfg.programs.clone(),
                ..Options::default()
            },
        });
        self.readers.session = Some(Session {
            id,
            read,
            beside,
            scope,
            own_tools,
            agent: None,
            material,
            opened: false,
            answering: None,
            said: String::new(),
            spent: Usage::default(),
            before: Usage::default(),
            since: now,
        });
        Ok(())
    }

    fn end_reader(&mut self, why: &str) {
        let Some(session) = self.readers.session.take() else {
            return;
        };
        self.out.extend(session.agent.map(Effect::EndReader));
        self.fail_waiting(&session.read, why);
    }

    fn fail_waiting(&mut self, read: &Read, why: &str) {
        let Some(page) = self.readers.pages.get_mut(read) else {
            return;
        };
        for one in &mut page.asked {
            if one.stage == Stage::Waiting {
                one.stage = Stage::Failed;
                self.readers.under_way.remove(&one.id);
                one.answer = cut(&clean(why), 300);
            }
        }
    }

    fn refresh_what_is_given(&mut self) {
        let unread = |session: &&Session| !session.opened && session.agent.is_some();
        let read = self.readers.session.as_ref().filter(unread);
        let Some(material) = read.and_then(|session| self.given(&session.read, session.scope).ok())
        else {
            return;
        };
        if let Some(session) = &mut self.readers.session {
            session.material = material;
        }
    }

    fn pump_reader(&mut self, now: Instant) {
        self.refresh_what_is_given();
        let Some(session) = &mut self.readers.session else {
            return;
        };
        let (Some(agent), None) = (&mut session.agent, &session.answering) else {
            return;
        };
        let page = self.readers.pages.get(&session.read);
        let waits = |one: &&Exchange| one.stage == Stage::Waiting;
        let Some(next) = page.and_then(|page| page.asked.iter().find(waits)) else {
            return;
        };
        if next.scope != session.scope {
            self.replace_reader(now);
            return;
        }
        let opening = if session.opened {
            String::new()
        } else {
            session.material.opening()
        };
        let said = format!("{opening}{}", session.material.asks(next));
        let under_way = self.readers.under_way.get_mut(&next.id);
        let picture = under_way.and_then(|one| one.picture.take());
        let sent = match picture {
            Some(picture) => agent.show(&picture, &said),
            None => agent.send(&said),
        };
        session.opened = true;
        session.answering = Some(next.id.clone());
        session.said.clear();
        session.since = now;
        if let Err(why) = sent {
            self.end_reader(&why.to_string());
        }
    }

    pub(super) fn on_reader_started(&mut self, id: u64, agent: Box<dyn Agent>, now: Instant) {
        match self
            .readers
            .session
            .as_mut()
            .filter(|session| session.id == id)
        {
            Some(session) => {
                session.agent = Some(agent);
                self.pump_reader(now);
            }
            None => self.out.push(Effect::EndReader(agent)),
        }
    }

    pub(super) fn on_reader_failed(&mut self, id: u64, why: &str) {
        if self
            .readers
            .session
            .as_ref()
            .is_some_and(|session| session.id == id)
        {
            self.end_reader(&format!("The reader did not answer: {why}"));
        }
    }

    pub(super) fn on_reader(&mut self, id: u64, event: Event, now: Instant) {
        let Some(session) = self
            .readers
            .session
            .as_mut()
            .filter(|session| session.id == id)
        else {
            return;
        };
        match event {
            Event::Text(text) => {
                session.said.push_str(&text);
                self.show_what_arrives(now);
            }
            Event::Usage(all) => session.spent = all,
            Event::Done { .. } => self.settle_answer(now),
            Event::Permission { id, .. } => {
                if let Some(agent) = &mut session.agent {
                    let _ = agent.decide(&id, Verdict::Deny);
                }
                self.end_reader(BROKE_ITS_RULE);
            }
            Event::Tool { tool, .. } if may_use(session, &tool) => self.forget_what_arrived(),
            Event::Tool { .. } | Event::Question { .. } => self.end_reader(BROKE_ITS_RULE),
            Event::Unready { why } | Event::Closed { why } | Event::Failed { text: why, .. } => {
                self.on_reader_failed(id, &why);
            }
            Event::SignedOut { .. } => self.on_reader_failed(id, "Claude Code is not signed in"),
            Event::Ready { .. }
            | Event::Mode(_)
            | Event::Commands(_)
            | Event::Lost { .. }
            | Event::Withdrawn { .. }
            | Event::Apart
            | Event::Past(_) => {}
        }
    }

    fn forget_what_arrived(&mut self) {
        let Some(session) = &mut self.readers.session else {
            return;
        };
        session.said.clear();
        let page = self.readers.pages.get_mut(&session.read);
        let answered = session.answering.as_ref();
        let found =
            page.and_then(|page| page.asked.iter_mut().find(|one| Some(&one.id) == answered));
        if let Some(exchange) = found {
            exchange.answer.clear();
            exchange.first_word_ms = None;
        }
    }

    fn show_what_arrives(&mut self, now: Instant) {
        let Some(session) = &self.readers.session else {
            return;
        };
        let words = reader::arriving(&session.said);
        let page = self.readers.pages.get_mut(&session.read);
        let answered = session.answering.as_ref();
        let found =
            page.and_then(|page| page.asked.iter_mut().find(|one| Some(&one.id) == answered));
        if let Some(exchange) = found {
            if !words.is_empty() {
                note_first_word(exchange, &self.readers.under_way, now);
            }
            exchange.answer = words;
        }
    }

    fn settle_answer(&mut self, now: Instant) {
        let Some(session) = &mut self.readers.session else {
            return;
        };
        session.since = now;
        let usage = session.spent.since(session.before);
        session.before = session.spent;
        let page = self.readers.pages.get_mut(&session.read);
        let answered = session.answering.as_ref();
        let found =
            page.and_then(|page| page.asked.iter_mut().find(|one| Some(&one.id) == answered));
        let Some(exchange) = found else {
            session.answering = None;
            self.pump_reader(now);
            return;
        };
        note_first_word(exchange, &self.readers.under_way, now);
        let unsettled = Box::new(Unsettled {
            reader: session.id,
            material: session.material.clone(),
            exchange: Exchange {
                usage,
                ..exchange.clone()
            },
            said: session.said.clone(),
        });
        if session.material.looks_in_a_repository() {
            self.out.push(Effect::Settle(unsettled));
        } else {
            let reader = unsettled.reader;
            self.on_settled(reader, unsettled.settled(), now);
        }
    }

    pub(super) fn on_settled(&mut self, id: u64, settled: Exchange, now: Instant) {
        self.readers.under_way.remove(&settled.id);
        let answers = |session: &&mut Session| {
            session.id == id && session.answering.as_ref() == Some(&settled.id)
        };
        let answered = self.readers.session.as_mut().filter(answers);
        let is_open = answered.is_some();
        if let Some(session) = answered {
            session.answering = None;
            session.since = now;
        }
        for page in self.readers.pages.values_mut() {
            if let Some(exchange) = page.asked.iter_mut().find(|one| one.id == settled.id) {
                *exchange = settled;
                let _ = reader::save(&page.file, &page.asked);
                break;
            }
        }
        if is_open {
            self.pump_reader(now);
        }
    }

    pub(super) fn end_reader_when_due(&mut self, now: Instant) {
        let Some(session) = &self.readers.session else {
            return;
        };
        let since = now.saturating_duration_since(session.since);
        let at_work = session.agent.is_none() || session.answering.is_some();
        if at_work && since >= LONGEST_TURN {
            self.end_reader("The reader gave no answer in two minutes.");
        } else if !at_work && since >= UNUSED {
            self.end_reader(CLOSED);
        }
    }

    pub(super) fn leave_all(&mut self) {
        self.end_reader(CLOSED);
    }

    pub(super) fn leave(&mut self, task: &str, artifact: &str) {
        let reads =
            |session: &Session| session.read.task == task && session.read.artifact == artifact;
        if self.readers.session.as_ref().is_some_and(reads) {
            self.end_reader(CLOSED);
        }
    }

    pub(super) fn drop_exchange(&mut self, id: &str, now: Instant) -> Result<(), Refusal> {
        self.remove_exchange(id)?;
        let answers_it = |session: &Session| session.answering.as_deref() == Some(id);
        if self.readers.session.as_ref().is_some_and(answers_it) {
            self.replace_reader(now);
        }
        Ok(())
    }

    fn replace_reader(&mut self, now: Instant) {
        let Some(session) = self.readers.session.take() else {
            return;
        };
        self.out.extend(session.agent.map(Effect::EndReader));
        let page = self.readers.pages.get(&session.read);
        let waits = |one: &&Exchange| one.stage == Stage::Waiting;
        let next = page.and_then(|page| page.asked.iter().find(waits));
        if let Some(scope) = next.map(|one| one.scope)
            && let Err(why) = self
                .given(&session.read, scope)
                .and_then(|material| self.start_reader(session.read.clone(), scope, material, now))
        {
            self.fail_waiting(&session.read, &why);
        }
    }

    fn remove_exchange(&mut self, id: &str) -> Result<(), Refusal> {
        self.readers.under_way.remove(id);
        for page in self.readers.pages.values_mut() {
            let before = page.asked.len();
            page.asked.retain(|one| one.id != id);
            if page.asked.len() < before {
                return reader::save(&page.file, &page.asked).map_err(conflict);
            }
        }
        Err(conflict("this question is no longer here"))
    }

    pub(super) fn exchange(&self, id: &str) -> Option<&Exchange> {
        let mut asked = self.readers.pages.values().flat_map(|page| &page.asked);
        asked.find(|one| one.id == id)
    }

    pub(super) fn became_a_thread(&mut self, exchange: &str, thread: &str) {
        for page in self.readers.pages.values_mut() {
            if let Some(one) = page.asked.iter_mut().find(|one| one.id == exchange) {
                one.sent = true;
                thread.clone_into(&mut one.thread);
                let _ = reader::save(&page.file, &page.asked);
            }
        }
    }
}

fn may_use(session: &Session, tool: &str) -> bool {
    let own = session.own_tools.as_ref();
    own.is_some_and(|own| own.holds(tool))
}

fn note_first_word(exchange: &mut Exchange, under_way: &BTreeMap<String, UnderWay>, now: Instant) {
    let asked = under_way.get(&exchange.id);
    if let Some(asked) = asked.filter(|_| exchange.first_word_ms.is_none()) {
        let waited = now.saturating_duration_since(asked.since).as_millis();
        exchange.first_word_ms = u64::try_from(waited).ok();
    }
}

fn now_in_micros() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        u64::try_from(since.as_micros()).unwrap_or(u64::MAX)
    })
}

const CLOSED: &str = "The document was closed before the reader answered. Ask again.";
const BROKE_ITS_RULE: &str =
    "The reader asked to use a tool, which it may not. VEGA refused and ended it.";

pub(super) fn start(
    options: Options,
) -> core::Result<(Box<dyn Agent>, std::sync::mpsc::Receiver<Event>)> {
    core::start(CLAUDE.agent, options)
}
