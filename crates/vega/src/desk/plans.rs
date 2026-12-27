use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use super::raw::OPEN;
use super::{Desk, Done, Effect, Who, conflict};
use crate::follow::Loaded;
use crate::plan::{Refused, Review, State};
use crate::text::clean;
use crate::web::Refusal;

impl From<Refused> for Refusal {
    fn from(why: Refused) -> Self {
        conflict(why)
    }
}

impl Desk {
    pub(super) fn on_board(&mut self, loaded: Result<Loaded, String>) {
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(why) => {
                self.fleet_error = why;
                return;
            }
        };
        self.fleet_error.clear();
        self.board = loaded.board;
        self.artifacts = loaded.artifacts;
        let mut before = std::mem::take(&mut self.reviews);
        for opened in loaded.plans {
            let draft = self.cfg.home.draft(&opened.key);
            let fresh = Review::new(opened.state, Some(&draft));
            let kept = before.remove(&opened.key);
            let same = |kept: &Review| kept.sending() || kept.state() == fresh.state();
            let review = kept.filter(same).unwrap_or(fresh);
            self.reviews.insert(opened.key, review);
        }
        for closed in before.into_values() {
            closed.sent();
        }
    }

    fn review(&mut self, plan: &str) -> Result<&mut Review, Refusal> {
        self.reviews.get_mut(plan).ok_or_else(|| Refusal {
            status: 404,
            why: "this question is no longer open".to_owned(),
        })
    }

    pub(super) fn pick(&mut self, plan: &str, item: &str, key: &str) -> Result<(), Refusal> {
        Ok(self.review(plan)?.pick(item, key)?)
    }

    pub(super) fn own_words(&mut self, plan: &str, item: &str, text: &str) -> Result<(), Refusal> {
        Ok(self.review(plan)?.answer_in_own_words(item, text)?)
    }

    pub(super) fn send(&mut self, plan: String, shown: &BTreeMap<String, String>, done: Done) {
        if self.raw {
            return self.out.push(Effect::Reply(done, Err(conflict(OPEN))));
        }
        let ready = self.review(&plan).and_then(|review| {
            let outgoing = review.send(shown)?;
            Ok((review.state().task.clone(), outgoing))
        });
        self.out.push(match ready {
            Ok((task, outgoing)) => Effect::Send {
                plan,
                task,
                outgoing,
                done,
            },
            Err(why) => Effect::Reply(done, Err(why)),
        });
    }

    pub(super) fn on_sent(&mut self, plan: &str, error: Option<String>, done: Done) {
        let answer = match error {
            Some(why) => {
                if let Some(review) = self.reviews.get_mut(plan) {
                    review.not_sent();
                }
                Err(conflict(format!(
                    "Fleet did not take the answers: {}",
                    clean(&why)
                )))
            }
            None => {
                if let Some(review) = self.reviews.remove(plan) {
                    review.sent();
                    self.say(Who::Answer, &record(&review));
                }
                Ok(())
            }
        };
        self.out.push(Effect::Reply(done, answer));
    }

    pub(super) fn plans_view(&self) -> Vec<Value> {
        let view = |(key, review): (&String, &Review)| {
            let state = review.state();
            json!({"key": key, "task": state.task, "question": state.question,
                "title": state.title, "artifact": state.artifact, "revision": state.revision,
                "items": state.items, "picks": review.picks(), "own": review.own_words(),
                "sending": review.sending()})
        };
        self.reviews.iter().map(view).collect()
    }

    pub(super) fn plans_whole(&self) -> BTreeMap<String, Arc<State>> {
        let whole = |(key, review): (&String, &Review)| (key.clone(), review.state_shared());
        self.reviews.iter().map(whole).collect()
    }
}

fn record(review: &Review) -> String {
    let state = review.state();
    let answers = review.answers();
    let mut lines = vec![if state.artifact.is_empty() {
        format!("You answered {}:", state.task)
    } else {
        format!("You answered {} on “{}”:", state.task, state.title)
    }];
    for item in &state.items {
        let Some(answer) = answers.get(&item.id) else {
            continue;
        };
        let picked = item.options.iter().find(|option| option.key == *answer);
        let said = picked.map_or_else(|| answer.clone(), |o| format!("{} {}", o.key, o.label));
        lines.push(format!("{}: {said}", clean(&item.title)));
    }
    lines.join("\n")
}
