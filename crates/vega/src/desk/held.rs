use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use super::{Action, Desk, conflict, removals::is_a_removal};
use crate::plan::Refused;
use crate::text::clean;
use crate::web::Refusal;

const TIME_TO_UNDO: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize)]
struct Taken {
    card: String,
    said: String,
}

#[derive(Debug)]
struct Held {
    taken: Taken,
    actions: Vec<Action>,
    until: Instant,
}

#[derive(Debug, Serialize)]
struct Unsent {
    #[serde(flatten)]
    taken: Taken,
    why: String,
}

#[derive(Debug, Default)]
pub(super) struct Deck {
    held: Option<Held>,
    on_their_way: BTreeMap<String, Taken>,
    unsent: BTreeMap<String, Unsent>,
}

impl Deck {
    pub(super) fn is_holding(&self) -> bool {
        self.held.is_some()
    }

    pub(super) fn forget_a_held_removal(&mut self) {
        self.held
            .take_if(|held| held.actions.iter().any(is_a_removal));
    }

    pub(super) fn held_view(&self) -> Value {
        json!(self.held.as_ref().map(|held| &held.taken))
    }

    pub(super) fn unsent_view(&self) -> Value {
        json!(self.unsent.values().collect::<Vec<_>>())
    }

    pub(super) fn plan_was_sent(&mut self, plan: &str, error: Option<&str>) {
        if let (Some(taken), Some(why)) = (self.on_their_way.remove(plan), error) {
            self.was_not_sent(taken, why.to_owned());
        }
    }

    fn was_not_sent(&mut self, taken: Taken, why: String) {
        let card = taken.card.clone();
        self.unsent.insert(card, Unsent { taken, why });
    }

    pub(super) fn is_held(&self, card: &str) -> bool {
        let held = self.held.as_ref();
        held.is_some_and(|held| held.taken.card == card)
    }

    fn has_an_answer_to(&self, card: &str) -> bool {
        self.is_held(card) || self.on_their_way.values().any(|taken| taken.card == card)
    }
}

impl Desk {
    pub(super) fn hold(
        &mut self,
        card: String,
        said: &str,
        actions: Vec<Action>,
        now: Instant,
    ) -> Result<(), Refusal> {
        if actions.is_empty() {
            return Err(conflict("there is no answer to hold"));
        }
        if self.deck.has_an_answer_to(&card) {
            return Err(conflict("this card has an answer already"));
        }
        for action in &actions {
            self.can_be_held(action)?;
        }
        self.deck.unsent.remove(&card);
        self.send_held();
        self.deck.held = Some(Held {
            taken: Taken {
                card,
                said: clean(said),
            },
            actions,
            until: now + TIME_TO_UNDO,
        });
        Ok(())
    }

    fn can_be_held(&mut self, action: &Action) -> Result<(), Refusal> {
        match action {
            Action::Pick { plan, version, .. }
            | Action::Own { plan, version, .. }
            | Action::Send { plan, version, .. } => self.review((plan, version)).map(drop),
            Action::Decide { id, .. } | Action::Answer { id, .. } => self.request(id).map(drop),
            Action::Aside { ended } => self.has_ended(ended),
            Action::Removal { version, .. } => self.is_what_was_shown(version),
            Action::Say { .. } => Ok(()),
            _ => Err(conflict("this is no answer to a card")),
        }
    }

    pub(super) fn take_back(&mut self, card: &str) -> Result<(), Refusal> {
        let is_held = self.deck.held.take_if(|held| held.taken.card == card);
        let is_unsent = self.deck.unsent.remove(card);
        if is_held.is_none() && is_unsent.is_none() {
            return Err(conflict("this answer is sent already"));
        }
        Ok(())
    }

    pub(super) fn send_held_when_due(&mut self, now: Instant) {
        if self
            .deck
            .held
            .as_ref()
            .is_some_and(|held| now >= held.until)
        {
            self.send_held();
        }
    }

    pub(super) fn send_held(&mut self) {
        let Some(Held { taken, actions, .. }) = self.deck.held.take() else {
            return;
        };
        for action in actions {
            if let Err(refused) = self.give(action, &taken) {
                self.deck.was_not_sent(taken, refused.why);
                return;
            }
        }
    }

    fn give(&mut self, action: Action, taken: &Taken) -> Result<(), Refusal> {
        match action {
            Action::Pick {
                plan,
                version,
                item,
                key,
            } => {
                self.pick((&plan, &version), &item, &key)?;
                self.give_if_whole(&plan, &version, taken)
            }
            Action::Own {
                plan,
                version,
                item,
                text,
            } => {
                self.own_words((&plan, &version), &item, &text)?;
                self.give_if_whole(&plan, &version, taken)
            }
            Action::Send {
                plan,
                version,
                answers,
            } => {
                let sending = self.sending(&plan, &version, &answers, mpsc::channel().0)?;
                self.deck.on_their_way.insert(plan, taken.clone());
                self.out.push(sending);
                Ok(())
            }
            Action::Decide { id, verdict } => self.decide(&id, verdict),
            Action::Answer { id, answers } => self.answer(&id, answers),
            Action::Aside { ended } => self.set_aside(&ended),
            Action::Removal { version, remove } => self.order(&version, remove),
            Action::Say { text, files } => self.hear(&text, &files),
            _ => Err(conflict("this is no answer to a card")),
        }
    }

    fn give_if_whole(&mut self, plan: &str, version: &str, taken: &Taken) -> Result<(), Refusal> {
        let answers = self.review((plan, version))?.answers();
        let sent = self.give(
            Action::Send {
                plan: plan.to_owned(),
                version: version.to_owned(),
                answers,
            },
            taken,
        );
        match sent {
            Err(refused) if refused == Refused::StillOpen.into() => Ok(()),
            sent => sent,
        }
    }
}
