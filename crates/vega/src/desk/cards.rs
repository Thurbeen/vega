use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::Desk;
use super::asks::{Asked, What};
use crate::fleet::{AskedTrust, Task};
use crate::plan::State;
use crate::text::{cut, tidy_line};

const PAGE_TELLS_AT_MOST_EVERY: Duration = Duration::from_secs(30);
const QUIET_AFTER_USE: Duration = Duration::from_secs(120);
const LONGEST_NAME: usize = 60;
const LONGEST_QUESTION: usize = 140;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    pub id: String,
    pub who: String,
    pub asks: String,
}

#[derive(Debug, Default)]
pub(super) struct Told {
    pub(super) cards: Vec<Card>,
    used_at: Option<Instant>,
    down_since: Option<u64>,
}

impl Card {
    fn new(id: &str, who: &str, asks: &str) -> Self {
        let first_line = asks.trim().lines().next().unwrap_or_default();
        Self {
            id: id.to_owned(),
            who: cut(&tidy_line(who), LONGEST_NAME),
            asks: cut(&tidy_line(first_line), LONGEST_QUESTION),
        }
    }

    fn of_request(asked: &Asked) -> Self {
        let asks = match &asked.what {
            What::Permission { tool, .. } => format!("May VEGA use {tool}?"),
            What::Question(asks) => asks
                .first()
                .map(|ask| ask.question.clone())
                .unwrap_or_default(),
        };
        Self::new(&asked.id, "VEGA", &asks)
    }

    fn of_removals(version: &str, workers: &[&str]) -> Self {
        let asks = match workers {
            [one] => format!("Remove {one}? It has work that is saved nowhere else."),
            all => format!(
                "Remove {} finished workers? They have work that is saved nowhere else.",
                all.len()
            ),
        };
        let print: String = Sha256::digest(version.as_bytes())[..12]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self::new(&format!("removal.{print}"), "VEGA", &asks)
    }

    fn of_plan(key: &str, state: &State) -> Option<Self> {
        let asks = if state.artifact.is_empty() {
            &state.items.first()?.question
        } else {
            &state.title
        };
        Some(Self::new(key, &state.task, asks))
    }

    fn of_ended(key: &str, task: &Task, how: &Ended<'_>) -> Self {
        let summary = how.summary.trim();
        let why = if summary.is_empty() {
            "It gave no reason."
        } else {
            summary
        };
        let asks = match how.trust {
            Some(trust) if trust.is_given => format!("Start it? It trusts {} now.", trust.name),
            Some(trust) => format!("Trust {}?", trust.name),
            None if how.outcome == "failed" => format!("It has failed: {why}"),
            None => format!("It is stuck: {why}"),
        };
        Self::new(key, task.name(), &asks)
    }
}

pub(super) struct Ended<'a> {
    pub(super) outcome: &'a str,
    pub(super) summary: String,
    pub(super) trust: Option<&'a AskedTrust>,
}

fn unix_seconds() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

impl Desk {
    pub(super) fn is_used(&mut self, now: Instant) {
        self.cards.used_at = Some(now);
    }

    pub(super) fn tell_cards(&mut self, now: Instant) {
        let is_down = self.down && !self.raw;
        self.cards.down_since = is_down.then(|| self.cards.down_since.unwrap_or_else(unix_seconds));
        let is_in_use = self.cards.used_at.is_some_and(|at| {
            now.saturating_duration_since(at) < PAGE_TELLS_AT_MOST_EVERY + QUIET_AFTER_USE
        });
        let mut cards = self.cards_on_the_deck();
        if is_in_use {
            cards.retain(|card| self.cards.cards.iter().any(|told| told.id == card.id));
        }
        self.cards.cards = cards;
    }

    fn cards_on_the_deck(&self) -> Vec<Card> {
        let down = self.cards.down_since.map(|since| {
            let asks = if self.signing.is_some() {
                "Sign in to Claude Code again.".to_owned()
            } else {
                format!("The agent, {}, does not run.", self.agent_name())
            };
            Card::new(&format!("down.{since}"), "VEGA", &asks)
        });
        let requests = self.asked.iter().map(Card::of_request);
        let plans = self.arrived.iter().filter_map(|key| {
            let review = self.reviews.get(key).filter(|review| !review.sending())?;
            Card::of_plan(key, review.state())
        });
        let ended = self
            .ended()
            .map(|(key, task, how)| Card::of_ended(&key, task, &how));
        let all = down.into_iter().chain(requests).chain(plans).chain(ended);
        let removals = self
            .removals_shown()
            .filter(|_| !self.deck.is_held("removal"));
        all.filter(|card| !self.deck.is_held(&card.id))
            .chain(removals.map(|(version, workers)| Card::of_removals(&version, &workers)))
            .collect()
    }
}
