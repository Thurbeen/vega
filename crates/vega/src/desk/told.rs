use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::finished::sentence;
use super::{Desk, Entry, Who, conflict};
use crate::text::cut;
use crate::web::Refusal;

const UNDER_WAY: &str = "Under way";
const LIMIT: &str = "Limit:";
const TIME_TO_SEE: Duration = Duration::from_secs(7);
const LONGEST_ORDER: usize = 300;
const DONE: &str = "Done:";
const ENDS_OF_A_SENTENCE: [char; 9] = ['.', ',', ';', ':', '!', '…', '—', '–', '\n'];
const QUOTES: [char; 4] = ['`', '*', '_', '"'];
const EMPTY_PHRASES: [&str; 38] = [
    "acknowledged",
    "all quiet",
    "got it",
    "i am standing by",
    "i am waiting",
    "i will wait",
    "i'll wait",
    "i'm standing by",
    "i'm waiting",
    "no action needed",
    "no action required",
    "no change",
    "no changes",
    "no news",
    "no reply needed",
    "no response needed",
    "noted",
    "nothing else",
    "nothing needs you",
    "nothing needs you now",
    "nothing needs you right now",
    "nothing new",
    "nothing new to report",
    "nothing to add",
    "nothing to relay",
    "nothing to report",
    "ok",
    "okay",
    "ready",
    "ready and waiting",
    "standing by",
    "standing by for the next event",
    "standing by for the next message",
    "still standing by",
    "the board is unchanged",
    "understood",
    "waiting",
    "will do",
];

#[derive(Debug)]
struct Shown {
    id: u64,
    entry: Arc<Entry>,
    leaves_at: Option<Instant>,
}

#[derive(Debug, Default)]
pub(super) struct Told {
    turn: u32,
    order: Option<String>,
    is_yours: bool,
    has_new_words: bool,
    shown: Vec<Shown>,
    last_id: u64,
    is_down: Option<u64>,
    has_news: bool,
    is_reading_the_board: bool,
}

impl Who {
    fn is_for_the_window(self) -> bool {
        matches!(
            self,
            Self::You | Self::Answer | Self::Vega | Self::Report | Self::Note | Self::Error
        )
    }
}

fn leaves_by_itself(text: &str) -> bool {
    text.trim().trim_end_matches(['.', '…']) == UNDER_WAY
}

fn limits_in(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.lines().map(str::trim);
    lines.filter(|line| line.starts_with(LIMIT))
}

pub(super) fn limit_about(line: &str, request: &str) -> Option<String> {
    let said = line.trim().strip_prefix(LIMIT)?.trim_start();
    let name = said.get(..request.len())?;
    let rest = said.get(request.len()..)?.strip_prefix([',', ':'])?;
    name.eq_ignore_ascii_case(request).then(|| sentence(rest))
}

fn is_empty_phrase(sentence: &str) -> bool {
    let sentence = sentence.to_lowercase().replace('’', "'");
    let words = sentence.split_whitespace();
    let words = words.map(|word| word.trim_matches(QUOTES));
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let said: Vec<&str> = words.into_iter().filter(|word| *word != "slayer").collect();
    said.is_empty() || EMPTY_PHRASES.contains(&said.join(" ").as_str())
}

fn says_nothing(text: &str) -> bool {
    let text = text.replace(" - ", ". ");
    text.split(ENDS_OF_A_SENTENCE).all(is_empty_phrase)
}

fn is_news(text: &str) -> bool {
    let lines = text.lines().map(str::trim);
    let mut new = lines.filter(|line| !line.starts_with(DONE) && !line.starts_with(LIMIT));
    !new.all(says_nothing)
}

impl Told {
    pub(super) fn lines(&self) -> impl Iterator<Item = String> {
        let limits = self.shown.iter().filter(|one| one.entry.who == Who::Report);
        limits.map(|one| one.entry.text.clone())
    }

    pub(super) fn drop_limits(&mut self, read: &[String]) {
        self.shown
            .retain(|one| one.entry.who != Who::Report || !read.contains(&one.entry.text));
    }
}

impl Desk {
    pub(super) fn turn(&self) -> u32 {
        self.told.turn
    }

    pub(super) fn begin_turn(&mut self, order: Option<&str>) {
        self.told.turn += 1;
        self.told.is_yours = order.is_some();
        self.told.order = order.map(|order| cut(order, LONGEST_ORDER));
        self.told.is_reading_the_board = false;
    }

    pub(super) fn begin_reading_the_board(&mut self) {
        self.begin_turn(None);
        self.told.is_reading_the_board = true;
    }

    pub(super) fn settle_arriving(&mut self) {
        for entry in &mut self.log {
            if entry.who == Who::Arriving {
                Arc::make_mut(entry).who = Who::Aside;
                self.told.has_new_words = true;
            }
        }
    }

    pub(super) fn settle_before_a_tool(&mut self) {
        self.settle_arriving();
        self.told.has_new_words = false;
    }

    pub(super) fn end_words(&mut self, stopped: bool, now: Instant) {
        self.told.order = None;
        self.settle_arriving();
        self.told.has_new_words = !stopped;
        self.keep_new_words(now);
    }

    pub(super) fn has_new_words(&self) -> bool {
        self.told.has_new_words || self.log.iter().any(|entry| entry.who == Who::Arriving)
    }

    pub(super) fn keep_new_words(&mut self, now: Instant) {
        self.settle_arriving();
        if !std::mem::take(&mut self.told.has_new_words) {
            return;
        }
        let turn = self.told.turn;
        let is_yours = self.told.is_yours;
        let mut words = self.log.iter_mut().rev();
        let last = words.find(|entry| entry.turn == turn && entry.is_words());
        let Some(entry) = last.filter(|entry| entry.who == Who::Aside) else {
            return;
        };
        Arc::make_mut(entry).who = if is_yours { Who::Vega } else { Who::Report };
        let entry = Arc::clone(entry);
        if is_yours {
            return self.show(entry, now);
        }
        let may_be_news = !self.told.is_reading_the_board && !self.board.workers.is_empty();
        self.told.has_news |= may_be_news && is_news(&entry.text);
        for limit in limits_in(&entry.text) {
            if !self.was_seen(limit) {
                self.show(Arc::new(Entry::new(Who::Report, limit.to_owned())), now);
            }
        }
    }

    pub(super) fn put_unread_limits_back(&mut self, at: usize) {
        let unread = self.told.shown.iter().map(|one| &one.entry);
        let is_missing = |limit: &&Arc<Entry>| {
            let mut reports = self.log.iter().filter(|entry| entry.who == Who::Report);
            limit.who == Who::Report
                && !reports.any(|entry| limits_in(&entry.text).any(|line| line == limit.text))
        };
        let missing: Vec<Arc<Entry>> = unread.filter(is_missing).cloned().collect();
        self.log.splice(at..at, missing);
    }

    pub(super) fn show(&mut self, entry: Arc<Entry>, now: Instant) {
        let shown = &mut self.told.shown;
        shown.retain(|one| match entry.who {
            Who::Vega => one.entry.who != Who::Vega,
            who => one.entry.who != who || one.entry.text != entry.text,
        });
        self.told.last_id += 1;
        shown.push(Shown {
            id: self.told.last_id,
            leaves_at: leaves_by_itself(&entry.text).then(|| now + TIME_TO_SEE),
            entry,
        });
    }

    pub(super) fn drop_what_you_answer(&mut self) {
        self.told.shown.retain(|one| one.entry.who == Who::Report);
    }

    pub(super) fn say_it_is_down(&mut self, why: &str) {
        self.say(Who::Error, why);
        self.told.is_down = Some(self.told.last_id);
        self.down = true;
    }

    pub(super) fn unsay_it_is_down(&mut self) {
        let is_down = self.told.is_down.take();
        self.told.shown.retain(|one| Some(one.id) != is_down);
    }

    pub(super) fn has_news(&self) -> bool {
        self.told.has_news
    }

    pub(super) fn told_news_is_read(&mut self) {
        self.told.has_news = false;
    }

    pub(super) fn dismiss(&mut self, id: u64) -> Result<(), Refusal> {
        let Some(at) = self.told.shown.iter().position(|one| one.id == id) else {
            return Err(conflict("that answer is not shown"));
        };
        let read = self.told.shown.remove(at);
        if read.entry.who == Who::Report {
            self.see(&read.entry.text);
        }
        Ok(())
    }

    pub(super) fn drop_when_due(&mut self, now: Instant) {
        let stays = |one: &Shown| one.leaves_at.is_none_or(|at| now < at);
        self.told.shown.retain(stays);
    }

    pub(super) fn answers_view(&self) -> Value {
        let view = |one: &Shown| {
            json!({"id": one.id, "who": one.entry.who, "text": one.entry.text,
                "blocks": one.entry.blocks})
        };
        let is_carried = self.carried();
        let is_said = |one: &&Shown| one.entry.who != Who::Report || !is_carried(&one.entry.text);
        self.told.shown.iter().filter(is_said).map(view).collect()
    }

    pub(super) fn asking(&self) -> &str {
        self.told.order.as_deref().unwrap_or_default()
    }

    pub(super) fn window_log(&self) -> Vec<Arc<Entry>> {
        let is_shown = |entry: &&Arc<Entry>| {
            let is_the_brief = entry.who == Who::You && self.holds_the_brief(&entry.text);
            let is_empty = entry.who == Who::Report && says_nothing(&entry.text);
            entry.who.is_for_the_window() && !is_the_brief && !is_empty
        };
        self.log.iter().filter(is_shown).cloned().collect()
    }
}
