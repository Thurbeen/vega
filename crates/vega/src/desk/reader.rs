use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};

use super::{Desk, Done, Effect, conflict};
use crate::core::{self, Agent, CLAUDE, Event, Options, Usage, Verdict};
use crate::fleet::Task;
use crate::follow::Shown;
use crate::plan::QItem;
use crate::reader::{self, Exchange, Given, Material, Stage};
use crate::text::{clean, clean_typed, cut, tidy, tidy_line};
use crate::web::Refusal;

pub const ASK_MODEL: &str = "haiku";
const LONGEST_QUESTION: usize = 2_000;
const LONGEST_COMMENT: usize = 4_000;
const UNUSED: Duration = Duration::from_secs(600);
const LONGEST_TURN: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Read {
    pub task: String,
    pub artifact: String,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub task: String,
    pub about: String,
    pub quote: String,
    pub text: String,
}

#[derive(Debug, Default)]
struct Page {
    file: PathBuf,
    asked: Vec<Exchange>,
}

#[derive(Debug)]
struct Session {
    id: u64,
    read: Read,
    agent: Option<Box<dyn Agent>>,
    material: Material,
    opened: bool,
    answering: Option<String>,
    said: String,
    spent: Usage,
    before: Usage,
    since: Instant,
}

#[derive(Debug, Default)]
pub(super) struct Readers {
    pages: BTreeMap<Read, Page>,
    session: Option<Session>,
    sessions: u64,
    comments_on_their_way: BTreeSet<String>,
    asked_at: BTreeMap<String, Instant>,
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

    pub(super) fn find_what_was_asked(&mut self) {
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
            self.readers.asked_at.remove(&one.id);
        }
    }

    fn is_answered(&self, shown: &Shown) -> bool {
        let of = |task: &&Task| task.name() == shown.task;
        let worker = self.board.workers.iter().find(of);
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
                    self.readers.asked_at.remove(&one.id);
                }
                page.asked.clear();
                let _ = reader::save(&page.file, &page.asked);
            }
        }
        self.leave(task, artifact);
    }

    fn given(&self, read: &Read) -> Result<Material, String> {
        let shown = self
            .shown(&read.task, &read.artifact)
            .ok_or("this artifact is gone")?;
        let copies: Vec<(u64, PathBuf)> = shown
            .copies
            .iter()
            .map(|copy| (copy.revision, copy.copy.main.clone()))
            .collect();
        let items: Vec<QItem> = self
            .reviews
            .values()
            .map(|review| review.state())
            .filter(|state| state.task == read.task && state.artifact == read.artifact)
            .flat_map(|state| state.items.clone())
            .collect();
        let worker = |task: &&Task| task.name() == read.task;
        let worker = self.board.workers.iter().find(worker);
        let earlier = self.readers.pages.get(read);
        Material::new(&Given {
            title: &shown.title,
            revisions: reader::newest_last(&copies, read.revision)?,
            items,
            brief: worker.map_or("", |task| task.spec.brief.as_str()),
            earlier: earlier.map_or(&[], |page| page.asked.as_slice()),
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

    fn open_reader(&mut self, read: &Read, now: Instant) -> Result<(), Refusal> {
        let current = self.readers.session.as_mut();
        if let Some(session) = current.filter(|session| session.read == *read) {
            session.since = now;
            return Ok(());
        }
        let material = self.given(read).map_err(conflict)?;
        self.end_reader("The reader went on to another document or revision. Ask again.");
        self.start_reader(read.clone(), material, now)
            .map_err(conflict)
    }

    fn is_answering(&self) -> bool {
        let page = |session: &Session| self.readers.pages.get(&session.read);
        let page = self.readers.session.as_ref().and_then(page);
        page.is_some_and(|page| page.asked.iter().any(|one| one.stage == Stage::Waiting))
    }

    pub(super) fn prepare(&mut self, read: Read, now: Instant) -> Result<(), Refusal> {
        self.may_read(&read)?;
        if self.is_answering() {
            return Ok(());
        }
        self.open_reader(&read, now)
    }

    pub(super) fn ask(
        &mut self,
        read: Read,
        quote: &str,
        text: &str,
        now: Instant,
    ) -> Result<(), Refusal> {
        self.may_read(&read)?;
        let question = tidy_line(text);
        if question.is_empty() {
            return Err(conflict("the question is empty"));
        }
        self.open_reader(&read, now)?;
        let id = crate::web::random_hex(6).map_err(conflict)?;
        self.readers.asked_at.insert(id.clone(), now);
        if let Some(page) = self.readers.pages.get_mut(&read) {
            page.asked.push(Exchange {
                id,
                asked: now_in_micros(),
                quote: cut(&tidy_line(quote), LONGEST_QUESTION),
                question: cut(&question, LONGEST_QUESTION),
                ..Exchange::default()
            });
        }
        self.pump_reader(now);
        Ok(())
    }

    fn start_reader(&mut self, read: Read, material: Material, now: Instant) -> Result<(), String> {
        let folder = self.cfg.home.empty_folder();
        self.readers.sessions += 1;
        let id = self.readers.sessions;
        self.out.push(Effect::StartReader {
            id,
            options: Options {
                dir: folder.map_err(|why| why.to_string())?,
                model: self.cfg.ask_model.clone(),
                mode: "default".to_owned(),
                system: reader::SYSTEM.to_owned(),
                sealed: true,
                programs: self.cfg.programs.clone(),
                ..Options::default()
            },
        });
        self.readers.session = Some(Session {
            id,
            read,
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
                self.readers.asked_at.remove(&one.id);
                one.answer = cut(&clean(why), 300);
            }
        }
    }

    fn refresh_what_is_given(&mut self) {
        let unread = |session: &&Session| !session.opened && session.agent.is_some();
        let read = self.readers.session.as_ref().filter(unread);
        let Some(material) = read.and_then(|session| self.given(&session.read).ok()) else {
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
        let opening = if session.opened {
            String::new()
        } else {
            session.material.opening()
        };
        let sent = agent.send(&format!("{opening}{}", session.material.asks(next)));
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
            Event::Tool { .. } | Event::Question { .. } => self.end_reader(BROKE_ITS_RULE),
            Event::Unready { why } | Event::Closed { why } | Event::Failed { text: why, .. } => {
                self.on_reader_failed(id, &why);
            }
            Event::Ready { .. }
            | Event::Mode(_)
            | Event::Commands(_)
            | Event::Lost { .. }
            | Event::Withdrawn { .. }
            | Event::Apart
            | Event::Past(_) => {}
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
                note_first_word(exchange, &mut self.readers.asked_at, now);
            }
            exchange.answer = words;
        }
    }

    fn settle_answer(&mut self, now: Instant) {
        let Some(session) = &mut self.readers.session else {
            return;
        };
        let answered = session.answering.take();
        let usage = session.spent.since(session.before);
        session.before = session.spent;
        session.since = now;
        let page = self.readers.pages.get_mut(&session.read);
        if let Some(page) = page {
            let found = page
                .asked
                .iter_mut()
                .find(|one| Some(&one.id) == answered.as_ref());
            if let Some(exchange) = found {
                note_first_word(exchange, &mut self.readers.asked_at, now);
                session.material.settle(exchange, &session.said);
                exchange.usage = usage;
                let _ = reader::save(&page.file, &page.asked);
            }
        }
        self.pump_reader(now);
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
        let waits = |one: &Exchange| one.stage == Stage::Waiting;
        if page.is_some_and(|page| page.asked.iter().any(waits))
            && let Err(why) = self
                .given(&session.read)
                .and_then(|material| self.start_reader(session.read.clone(), material, now))
        {
            self.fail_waiting(&session.read, &why);
        }
    }

    fn remove_exchange(&mut self, id: &str) -> Result<(), Refusal> {
        self.readers.asked_at.remove(id);
        for page in self.readers.pages.values_mut() {
            let before = page.asked.len();
            page.asked.retain(|one| one.id != id);
            if page.asked.len() < before {
                return reader::save(&page.file, &page.asked).map_err(conflict);
            }
        }
        Err(conflict("this question is no longer here"))
    }

    pub(super) fn comment(
        &mut self,
        read: &Read,
        exchange: String,
        quote: &str,
        text: &str,
        done: Done,
    ) {
        let text = tidy(&clean_typed(text));
        let on_page = self.readers.pages.get(read);
        let commented = on_page.and_then(|page| page.asked.iter().find(|one| one.id == exchange));
        let on_its_way = self.readers.comments_on_their_way.contains(&exchange);
        let refused = if commented.is_none() {
            "this question is no longer here"
        } else if on_its_way || commented.is_some_and(|one| one.sent) {
            "this comment was already sent"
        } else if text.is_empty() {
            "the comment is empty"
        } else if text.len() > LONGEST_COMMENT {
            "the comment is longer than Fleet takes, 4,000 bytes"
        } else {
            let comment = Comment {
                task: read.task.clone(),
                about: format!("{}@{}", read.artifact, read.revision),
                quote: cut(&tidy_line(quote), LONGEST_QUESTION / 2),
                text,
            };
            self.readers.comments_on_their_way.insert(exchange.clone());
            return self.out.push(Effect::Comment {
                comment,
                exchange,
                done,
            });
        };
        self.out.push(Effect::Reply(done, Err(conflict(refused))));
    }

    pub(super) fn on_commented(&mut self, exchange: &str, error: Option<String>, done: Done) {
        self.readers.comments_on_their_way.remove(exchange);
        let answer = match error {
            Some(why) => Err(conflict(format!(
                "Fleet did not take the comment: {}",
                clean(&why)
            ))),
            None => {
                self.mark_sent(exchange);
                Ok(())
            }
        };
        self.out.push(Effect::Reply(done, answer));
    }

    fn mark_sent(&mut self, exchange: &str) {
        for page in self.readers.pages.values_mut() {
            if let Some(one) = page.asked.iter_mut().find(|one| one.id == exchange) {
                one.sent = true;
                let _ = reader::save(&page.file, &page.asked);
            }
        }
    }
}

fn note_first_word(
    exchange: &mut Exchange,
    asked_at: &mut BTreeMap<String, Instant>,
    now: Instant,
) {
    if let Some(asked) = asked_at.remove(&exchange.id) {
        let waited = now.saturating_duration_since(asked).as_millis();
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
