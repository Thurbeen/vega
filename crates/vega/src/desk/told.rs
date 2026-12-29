use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Desk, Entry, Who, conflict};
use crate::text::cut;
use crate::web::Refusal;

const UNDER_WAY: &str = "Under way";
const LIMIT: &str = "Limit:";
const TIME_TO_SEE: Duration = Duration::from_secs(7);
const LONGEST_ORDER: usize = 300;

#[derive(Debug)]
struct Answer {
    entry: Arc<Entry>,
    leaves_at: Option<Instant>,
}

#[derive(Debug, Default)]
pub(super) struct Told {
    turn: u32,
    order: Option<String>,
    is_yours: bool,
    answer: Option<Answer>,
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

fn names(limit: &str, request: &str) -> bool {
    let limit = limit.trim_start_matches(LIMIT).trim_start().to_lowercase();
    limit.starts_with(&request.to_lowercase())
}

fn limits_in(text: &str, on_a_card: &[String]) -> Option<String> {
    let limits: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with(LIMIT))
        .filter(|line| !on_a_card.iter().any(|request| names(line, request)))
        .collect();
    (!limits.is_empty()).then(|| limits.join("\n"))
}

impl Desk {
    pub(super) fn turn(&self) -> u32 {
        self.told.turn
    }

    pub(super) fn begin_turn(&mut self, order: Option<&str>) {
        self.told.turn += 1;
        self.told.is_yours = order.is_some();
        self.told.order = order.map(|order| cut(order, LONGEST_ORDER));
    }

    pub(super) fn settle_arriving(&mut self, now: Instant) {
        for entry in &mut self.log {
            if entry.who == Who::Arriving {
                Arc::make_mut(entry).who = Who::Aside;
            }
        }
        if !self.busy {
            self.keep_the_last_words(now);
        }
    }

    pub(super) fn end_words(&mut self, now: Instant) {
        self.told.order = None;
        self.settle_arriving(now);
    }

    fn keep_the_last_words(&mut self, now: Instant) {
        let turn = self.told.turn;
        let on_a_card = self.requests_that_went_wrong();
        let last = self
            .log
            .iter_mut()
            .rfind(|entry| entry.turn == turn && entry.is_words());
        let Some(entry) = last.filter(|entry| entry.who == Who::Aside) else {
            return;
        };
        let words = Arc::make_mut(entry);
        words.who = if self.told.is_yours {
            Who::Vega
        } else {
            Who::Report
        };
        let shown = if self.told.is_yours {
            Some(Arc::clone(entry))
        } else {
            limits_in(&entry.text, &on_a_card).map(|limits| Arc::new(Entry::new(Who::Vega, limits)))
        };
        if let Some(entry) = shown {
            self.show_answer(entry, now);
        }
    }

    pub(super) fn show_answer(&mut self, entry: Arc<Entry>, now: Instant) {
        let leaves_at = leaves_by_itself(&entry.text).then(|| now + TIME_TO_SEE);
        self.told.answer = Some(Answer { entry, leaves_at });
    }

    pub(super) fn drop_answer(&mut self) {
        self.told.answer = None;
    }

    pub(super) fn dismiss(&mut self) -> Result<(), Refusal> {
        let shown = self.told.answer.take();
        shown
            .map(drop)
            .ok_or_else(|| conflict("no answer is shown"))
    }

    pub(super) fn drop_answer_when_due(&mut self, now: Instant) {
        self.told
            .answer
            .take_if(|answer| answer.leaves_at.is_some_and(|at| at <= now));
    }

    pub(super) fn answer_view(&self) -> Value {
        json!(self.told.answer.as_ref().map(|answer| &*answer.entry))
    }

    pub(super) fn asking(&self) -> &str {
        self.told.order.as_deref().unwrap_or_default()
    }

    pub(super) fn window_log(&self) -> Vec<Arc<Entry>> {
        let is_shown = |entry: &&Arc<Entry>| {
            let is_the_brief = entry.who == Who::You && self.holds_the_brief(&entry.text);
            entry.who.is_for_the_window() && !is_the_brief
        };
        self.log.iter().filter(is_shown).cloned().collect()
    }
}
