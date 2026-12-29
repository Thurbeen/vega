use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::told::limit_about;
use super::{Desk, Effect, Who};
use crate::fleet::{OPENED_LABEL, Outcome, Task};
use crate::text::{clean, cut};

const LONGEST_LINE: usize = 300;
const NOT_CHECKED: [&str; 2] = ["Not checked:", "Not verified:"];

fn was_replaced(task: &Task, tasks: &[&Task]) -> bool {
    let ended = task.status.concluded_at();
    let went_wrong = matches!(task.outcome(), Some("stuck" | "failed"));
    went_wrong
        && ended > 0
        && tasks
            .iter()
            .any(|other| other.metadata.creation_timestamp > ended)
}

fn ended_as(tasks: &[&Task]) -> &'static str {
    let counts = tasks.iter().filter(|task| !was_replaced(task, tasks));
    let outcomes: Vec<&str> = counts.filter_map(|task| task.outcome()).collect();
    let words = [
        ("failed", "failed"),
        ("stuck", "stuck"),
        ("shipped", "done"),
    ];
    let first = words.iter().find(|(outcome, _)| outcomes.contains(outcome));
    first.map_or("nothing to do", |(_, word)| word)
}

fn ended_at(tasks: &[&Task]) -> u64 {
    let at = tasks.iter().map(|task| task.status.concluded_at());
    at.max().unwrap_or_default()
}

pub(super) fn sentence(words: &str) -> String {
    let words = words.trim();
    let mut letters = words.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

fn told_and_unchecked(result: &Outcome) -> (String, Option<String>) {
    let summary = &result.summary;
    let split = |mark: &&str| summary.split_once(*mark);
    match NOT_CHECKED.iter().find_map(split) {
        Some((told, rest)) => (told.trim().to_owned(), Some(sentence(rest))),
        None => (summary.clone(), None),
    }
}

fn evidence(result: &Outcome) -> Vec<String> {
    let listed = result.outputs.get("evidence").and_then(Value::as_array);
    let lines = listed.into_iter().flatten().filter_map(Value::as_str);
    lines.map(|line| cut(&clean(line), LONGEST_LINE)).collect()
}

fn found(task: &Task) -> Vec<String> {
    let declared = task.status.declared.iter();
    declared
        .filter(|one| ["Finding", "Page"].contains(&one.kind.as_str()))
        .map(|one| {
            let first = one.text.lines().next().unwrap_or_default();
            let line = if one.title.is_empty() {
                first
            } else {
                &one.title
            };
            cut(line, LONGEST_LINE)
        })
        .collect()
}

fn repeats(said: &str, found: &str) -> bool {
    let found = found.trim_end_matches('.').to_lowercase();
    !found.is_empty() && said.to_lowercase().contains(&found)
}

struct Finished<'a> {
    request: String,
    tasks: Vec<&'a Task>,
    limits: Vec<String>,
}

impl Finished<'_> {
    fn went_wrong(&self) -> bool {
        ["stuck", "failed"].contains(&ended_as(&self.tasks))
    }

    fn look(&self, task: &Task) -> String {
        let generation = task.status.result.as_ref().map(|result| result.generation);
        format!("{}.{}", generation.unwrap_or_default(), self.limits.len())
    }

    fn view(&self, was_opened: bool) -> Value {
        let results = self
            .tasks
            .iter()
            .filter_map(|task| task.status.result.as_ref());
        let results: Vec<&Outcome> = results.collect();
        let (told, unchecked): (Vec<_>, Vec<_>) = results
            .iter()
            .map(|result| told_and_unchecked(result))
            .unzip();
        let changes = self.tasks.iter().map(|task| task.change());
        json!({"request": self.request, "ended": ended_as(&self.tasks),
            "at": ended_at(&self.tasks), "opened": was_opened,
            "tasks": self.tasks.iter().map(|task| task.name()).collect::<Vec<_>>(),
            "results": told, "limits": self.limits,
            "evidence": results.iter().flat_map(|result| evidence(result)).collect::<Vec<_>>(),
            "unchecked": unchecked.into_iter().flatten().collect::<Vec<_>>(),
            "changes": changes.filter(|change| !change.is_empty()).collect::<Vec<_>>()})
    }
}

fn covers(opened: &str, look: &str) -> bool {
    let read = |look: &str| -> Option<(u64, u64)> {
        let (generation, limits) = look.split_once('.')?;
        Some((generation.parse().ok()?, limits.parse().ok()?))
    };
    match (read(opened), read(look)) {
        (Some((then, seen)), Some((now, limits))) => then == now && seen >= limits,
        _ => false,
    }
}

impl Desk {
    fn finished(&self) -> Vec<Finished<'_>> {
        let mut requests: BTreeMap<String, Vec<&Task>> = BTreeMap::new();
        for task in &self.board.workers {
            requests.entry(task.request()).or_default().push(task);
        }
        requests.retain(|_, tasks| tasks.iter().all(|task| task.outcome().is_some()));
        let mut finished: Vec<Finished> = requests
            .into_iter()
            .map(|(request, tasks)| {
                let mut limits: Vec<String> = tasks.iter().flat_map(|task| found(task)).collect();
                let mut said = self.limits_said_about(&request);
                said.retain(|said| !limits.iter().any(|found| repeats(said, found)));
                limits.extend(said);
                Finished {
                    request,
                    tasks,
                    limits,
                }
            })
            .collect();
        finished.sort_by_key(|one| std::cmp::Reverse(ended_at(&one.tasks)));
        finished
    }

    fn limits_said_about(&self, request: &str) -> Vec<String> {
        let said = self.log.iter().filter(|entry| entry.who == Who::Report);
        let lines = said.flat_map(|entry| entry.text.lines());
        lines
            .filter_map(|line| limit_about(line, request))
            .collect()
    }

    pub(super) fn carries(&self, limit: &str) -> bool {
        self.finished()
            .iter()
            .any(|one| !one.went_wrong() && limit_about(limit, &one.request).is_some())
    }

    fn was_opened(&self, one: &Finished) -> bool {
        one.tasks.iter().all(|task| {
            let look = one.look(task);
            let label = task.metadata.labels.get(OPENED_LABEL);
            let here = self.opened_requests.get(&task.metadata.uid);
            [label, here]
                .into_iter()
                .flatten()
                .any(|opened| covers(opened, &look))
        })
    }

    pub(super) fn look_at(&mut self, requests: &[String]) {
        let mut looks = Vec::new();
        for one in self.finished() {
            if requests.contains(&one.request) && !self.was_opened(&one) {
                looks.extend(one.tasks.iter().map(|task| {
                    let (name, uid) = (task.name().to_owned(), task.metadata.uid.clone());
                    (name, uid, one.look(task))
                }));
            }
        }
        if looks.is_empty() {
            return;
        }
        let opened = |(_, uid, look): &(String, String, String)| (uid.clone(), look.clone());
        self.opened_requests.extend(looks.iter().map(opened));
        let labels = looks.into_iter().map(|(name, _, look)| (name, look));
        self.out.push(Effect::Opened(labels.collect()));
    }

    pub(super) fn finished_view(&self) -> Vec<Value> {
        let finished = self.finished();
        finished
            .iter()
            .map(|one| one.view(self.was_opened(one)))
            .collect()
    }
}
