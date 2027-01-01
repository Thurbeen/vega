use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use super::cards::Ended;
use super::raw::OPEN;
use super::{Desk, Done, Effect, Who, conflict};
use crate::fleet::Task;
use crate::follow::{Loaded, Page, Shown};
use crate::pages::{Copy, Interface, Store};
use crate::plan::{Refused, Review, State};
use crate::text::{clean, cut};
use crate::web::Refusal;

impl From<Refused> for Refusal {
    fn from(why: Refused) -> Self {
        conflict(why)
    }
}

const LONGEST_LIST: usize = 300;
const LONGEST_WORDS: usize = 800;

type Asked<'a> = (&'a str, &'a str);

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
        self.tell_what_is_unread();
        self.artifacts = loaded.artifacts;
        let store = Store::new(self.cfg.home.pages());
        for shown in &mut self.artifacts {
            let mut workers = self.board.workers.iter();
            let worker = workers.find(|worker| worker.name() == shown.task);
            shown.done = worker.is_some_and(|by| store.is_done(by, &shown.id, shown.revision));
        }
        let mut before = std::mem::take(&mut self.reviews);
        let order: Vec<String> = loaded.plans.iter().map(|o| o.key.clone()).collect();
        for opened in loaded.plans {
            self.queries.recall(&self.cfg.home, &opened.key);
            let draft = self.cfg.home.draft(&opened.key);
            let fresh = Review::new(opened.state, Some(&draft));
            let review = match before.remove(&opened.key) {
                Some(mut kept) if kept.sending() => {
                    kept.asked_anew(fresh.state().clone());
                    kept
                }
                Some(kept) if kept.state() == fresh.state() => kept,
                _ => fresh,
            };
            self.reviews.insert(opened.key, review);
        }
        for (key, closed) in before {
            closed.sent();
            self.queries.forget(&self.cfg.home, &key);
            let state = closed.state();
            self.forget_what_was_asked(&state.task, &state.artifact);
        }
        self.find_what_was_asked();
        let open = &self.reviews;
        self.arrived.retain(|key| open.contains_key(key));
        for key in order {
            if !self.arrived.contains(&key) {
                self.arrived.push(key);
            }
        }
    }

    fn tell_what_is_unread(&mut self) {
        let mut notices = Vec::new();
        for task in &self.board.workers {
            let unread = task.unread();
            let told = self.unread_told.entry(task.metadata.uid.clone());
            let told = told.or_default();
            let new = unread.get(*told..).unwrap_or_default();
            *told = unread.len();
            let facts = match new {
                [] => continue,
                [_] => "a fact",
                _ => "these facts",
            };
            notices.push(format!(
                "VEGA could not read all of {facts} of {}: {}. Everything else of it is shown.",
                task.name(),
                cut(&new.join(", "), LONGEST_LIST)
            ));
        }
        for notice in notices {
            self.say(Who::Error, &notice);
        }
    }

    pub(super) fn review(&mut self, (plan, version): Asked<'_>) -> Result<&mut Review, Refusal> {
        let review = self.reviews.get_mut(plan).ok_or_else(|| Refusal {
            status: 404,
            why: "this question is no longer open".to_owned(),
        })?;
        review.shown_as(version)?;
        Ok(review)
    }

    pub(super) fn pick(&mut self, plan: Asked<'_>, item: &str, key: &str) -> Result<(), Refusal> {
        Ok(self.review(plan)?.pick(item, key)?)
    }

    pub(super) fn own_words(
        &mut self,
        plan: Asked<'_>,
        item: &str,
        text: &str,
    ) -> Result<(), Refusal> {
        Ok(self.review(plan)?.answer_in_own_words(item, text)?)
    }

    pub(super) fn send(
        &mut self,
        plan: &str,
        version: &str,
        shown: &BTreeMap<String, String>,
        done: Done,
    ) {
        let sending = self.sending(plan, version, shown, done.clone());
        self.out
            .push(sending.unwrap_or_else(|why| Effect::Reply(done, Err(why))));
    }

    pub(super) fn sending(
        &mut self,
        plan: &str,
        version: &str,
        shown: &BTreeMap<String, String>,
        done: Done,
    ) -> Result<Effect, Refusal> {
        if self.raw {
            return Err(conflict(OPEN));
        }
        let review = self.review((plan, version))?;
        let outgoing = review.send(shown)?;
        Ok(Effect::Send {
            plan: plan.to_owned(),
            task: review.state().task.clone(),
            outgoing,
            done,
        })
    }

    pub(super) fn on_sent(&mut self, plan: &str, error: Option<String>, done: Done) {
        let error = error.map(|why| format!("Fleet did not take the answers: {}", clean(&why)));
        self.deck.plan_was_sent(plan, error.as_deref());
        let answer = match error {
            Some(why) => {
                if let Some(review) = self.reviews.get_mut(plan) {
                    review.not_sent();
                }
                Err(conflict(why))
            }
            None => {
                if let Some(review) = self.reviews.remove(plan) {
                    review.sent();
                    self.queries.forget(&self.cfg.home, plan);
                    self.say(Who::Answer, &record(&review));
                    let state = review.state();
                    self.forget_what_was_asked(&state.task, &state.artifact);
                }
                Ok(())
            }
        };
        self.out.push(Effect::Reply(done, answer));
    }

    pub(super) fn plans_view(&self) -> Vec<Value> {
        let view = |key: &String| {
            let review = self.reviews.get(key)?;
            let state = review.state();
            Some(
                json!({"key": key, "version": state.version, "asked": self.asked_about(key, state), "intro": state.introduction(), "holds": self.held_up_by(&state.task),
                "repository": self.repository_of(&state.task), "task": state.task, "question": state.question,
                "words": self.words_of(&state.task), "since": self.start_of(&state.task),
                "request": self.request_of(&state.task), "change": self.change_of(&state.task),
                "title": state.title, "artifact": state.artifact, "revision": state.revision,
                "items": state.items, "picks": review.picks(), "own": review.own_words(),
                "sending": review.sending(), "changing": state.changing, "approves": state.approves}),
            )
        };
        let mut waiting: Vec<Value> = self.arrived.iter().filter_map(view).collect();
        waiting.sort_by_key(|plan| Reverse(plan["holds"].as_u64()));
        waiting
    }

    fn held_up_by(&self, task: &str) -> usize {
        self.board.holds.get(task).copied().unwrap_or(1)
    }

    pub(super) fn worker(&self, task: &str) -> Option<&Task> {
        self.board.workers.iter().find(|one| one.name() == task)
    }

    fn repository_of(&self, task: &str) -> String {
        self.worker(task).map(Task::repository).unwrap_or_default()
    }

    fn request_of(&self, task: &str) -> String {
        self.worker(task).map(Task::request).unwrap_or_default()
    }

    fn words_of(&self, task: &str) -> String {
        let words = self.worker(task).map(Task::quoted_request);
        cut(&words.unwrap_or_default(), LONGEST_WORDS)
    }

    fn start_of(&self, task: &str) -> Option<u64> {
        self.worker(task).map(|one| one.metadata.creation_timestamp)
    }

    fn change_of(&self, task: &str) -> String {
        self.worker(task).map(Task::change).unwrap_or_default()
    }

    pub(super) fn ended(&self) -> impl Iterator<Item = (String, &Task, Ended<'_>)> {
        self.board.workers.iter().filter_map(|task| {
            let trust = self.asks_for_trust(task);
            let (outcome, summary) = match (&task.status.result, task.outcome()) {
                (Some(result), Some(outcome)) if ended_badly(task) => {
                    (outcome, result.summary.clone())
                }
                (_, None) if trust.is_some() => ("trust", String::new()),
                (_, None) => ("broken", clean(&task.status.broken()?.message)),
                _ => return None,
            };
            let how = Ended {
                outcome,
                summary,
                trust,
            };
            (!self.is_aside(task) && !self.is_replaced(task)).then(|| (ended_key(task), task, how))
        })
    }

    pub(super) fn ended_view(&self) -> Vec<Value> {
        let view = |(key, task, how): (String, &Task, Ended<'_>)| {
            json!({"key": key, "task": task.name(), "repository": task.repository(),
                "request": task.request(), "change": task.change(),
                "words": cut(&task.quoted_request(), LONGEST_WORDS), "since": task.metadata.creation_timestamp,
                "outcome": how.outcome, "summary": how.summary,
                "trust": how.trust.map(|asked| json!({"agent": asked.agent, "name": asked.name, "folders": asked.folders, "settings": asked.settings,
                    "grant": asked.grant, "isGiven": asked.is_given, "hasSession": task.status.has_session()})),
                "holds": self.held_up_by(task.name())})
        };
        self.ended().map(view).collect()
    }

    pub(super) fn is_aside(&self, task: &Task) -> bool {
        self.aside.contains(&ended_key(task))
    }

    pub(super) fn has_ended(&self, ended: &str) -> Result<(), Refusal> {
        let known = self
            .board
            .workers
            .iter()
            .any(|task| ended_key(task) == ended);
        if !known {
            return Err(conflict("this worker has moved on"));
        }
        Ok(())
    }

    pub(super) fn set_aside(&mut self, ended: &str) -> Result<(), Refusal> {
        self.has_ended(ended)?;
        self.aside.insert(ended.to_owned());
        Ok(())
    }

    pub(super) fn documents(&self) -> BTreeMap<String, PathBuf> {
        let kept = |shown: &Shown| {
            let key = format!("{}/{}", shown.task, shown.id);
            Some((key, shown.document.clone()?))
        };
        self.artifacts.iter().filter_map(kept).collect()
    }

    pub(super) fn pages(&self) -> BTreeMap<String, Copy> {
        let key =
            |shown: &Shown, page: &Page| format!("{}/{}/{}", shown.task, shown.id, page.revision);
        self.artifacts
            .iter()
            .flat_map(|shown| shown.copies.iter().map(move |page| (shown, page)))
            .filter(|(_, page)| !page.markdown)
            .map(|(shown, page)| (key(shown, page), page.copy.clone()))
            .collect()
    }

    pub(super) fn use_interface(
        &mut self,
        task: &str,
        artifact: &str,
        done_with: Option<u64>,
    ) -> Result<(), Refusal> {
        let gone = || conflict("this artifact is gone");
        let mut shown = self.artifacts.iter_mut();
        let shown = shown.find(|one| one.task == task && one.id == artifact);
        let shown = shown.ok_or_else(gone)?;
        let mut workers = self.board.workers.iter();
        let worker = workers.find(|worker| worker.name() == task);
        let worker = worker.ok_or_else(gone)?;
        let store = Store::new(self.cfg.home.pages());
        let kept = match done_with {
            Some(revision) if revision > shown.revision => return Err(gone()),
            Some(revision) => store.finish(worker, artifact, revision),
            None => store.resume(worker, artifact),
        };
        kept.map_err(conflict)?;
        shown.done = store.is_done(worker, artifact, shown.revision);
        Ok(())
    }

    pub(super) fn interfaces(&self) -> BTreeMap<String, Interface> {
        let served = |shown: &Shown| {
            let key = format!("{}/{}", shown.task, shown.id);
            Some((key, shown.live.clone()?))
        };
        self.artifacts.iter().filter_map(served).collect()
    }

    pub(super) fn plans_whole(&self) -> BTreeMap<String, Arc<State>> {
        let whole = |(key, review): (&String, &Review)| (key.clone(), review.state_shared());
        self.reviews.iter().map(whole).collect()
    }
}

pub(super) fn ended_badly(task: &Task) -> bool {
    matches!(task.outcome(), Some("stuck" | "failed"))
}

pub(super) fn ended_key(task: &Task) -> String {
    let broken = task.status.broken().filter(|_| task.outcome().is_none());
    let generation = task.status.result.as_ref().map(|result| result.generation);
    let (uid, generation) = (&task.metadata.uid, generation.unwrap_or_default());
    match broken {
        Some(why) => format!(
            "{uid}.{generation}.{}.{}",
            why.reason, why.last_transition_time
        ),
        None => match task.status.dialog_since() {
            Some(since) if task.outcome().is_none() => format!("{uid}.{generation}.dialog.{since}"),
            _ => format!("{uid}.{generation}"),
        },
    }
}

fn record(review: &Review) -> String {
    let state = review.state();
    if state.approves {
        return format!(
            "You answered {} on “{}”: {}",
            state.task,
            state.title,
            review.lines()
        );
    }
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
        let asked = clean(&item.question);
        let colon = if asked.ends_with('?') { "" } else { ":" };
        lines.push(format!("{asked}{colon} {said}"));
    }
    lines.join("\n")
}
