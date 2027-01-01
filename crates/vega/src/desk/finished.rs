use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::told::limit_about;
use super::{Desk, Effect, Who};
use crate::fleet::{Board, OPENED_LABEL, Outcome, Task};
use crate::pages::Store;
use crate::text::{clean, cut};

const LONGEST_LINE: usize = 300;
const LIMITS_IN_A_LABEL: usize = 7;
const NOT_CHECKED: [&str; 2] = ["Not checked:", "Not verified:"];

pub(super) fn was_replaced(task: &Task, tasks: &[&Task]) -> bool {
    let ended = task.status.concluded_at();
    let went_wrong = matches!(task.outcome(), Some("stuck" | "failed"));
    went_wrong
        && ended > 0
        && tasks.iter().any(|other| {
            other.metadata.creation_timestamp > ended && !task.is_of_the_same_run(other)
        })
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

fn found(tasks: &[&Task]) -> Vec<String> {
    let mut titles: BTreeMap<String, usize> = BTreeMap::new();
    let declared = tasks.iter().flat_map(|task| &task.status.declared);
    let limits = declared.filter(|one| ["Finding", "Page"].contains(&one.kind.as_str()));
    limits
        .map(|one| {
            let first = one.text.lines().next().unwrap_or_default();
            let named = format!("{} {}", one.kind, one.id);
            let words = [one.title.as_str(), first, named.trim()];
            let line = words.into_iter().find(|words| !words.trim().is_empty());
            let line = cut(line.unwrap_or_default(), LONGEST_LINE);
            let times = titles.entry(line.clone()).or_default();
            *times += 1;
            match times {
                1 => line,
                times => format!("{line} (again, {times})"),
            }
        })
        .collect()
}

fn without_repeats(found: Vec<String>, said: Vec<String>) -> Vec<String> {
    let is_quoted = |one: &String| said.iter().any(|said| said.contains(&format!("\"{one}\"")));
    let mut limits: Vec<String> = Vec::new();
    for one in found
        .into_iter()
        .filter(|one| !is_quoted(one))
        .chain(said.clone())
    {
        if !limits.contains(&one) {
            limits.push(one);
        }
    }
    limits
}

fn mark_of(limit: &str) -> String {
    let digest = Sha256::digest(limit.as_bytes());
    let bytes = digest.iter().take(3);
    bytes.map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Opened {
    generation: Option<u64>,
    limits: Vec<String>,
}

impl Opened {
    fn read(label: &str) -> Self {
        let mut parts = label.split('.');
        Self {
            generation: parts.next().and_then(|first| first.parse().ok()),
            limits: parts.map(str::to_owned).collect(),
        }
    }

    fn label(&self) -> String {
        let generation = self.generation.unwrap_or_default().to_string();
        let limits = self.limits.iter().take(LIMITS_IN_A_LABEL).cloned();
        let parts: Vec<String> = std::iter::once(generation).chain(limits).collect();
        parts.join(".")
    }

    fn add(&mut self, limits: impl IntoIterator<Item = String>) {
        for limit in limits {
            if !self.limits.contains(&limit) {
                self.limits.push(limit);
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Seen {
    request: String,
    at: u64,
    limits: Vec<String>,
}

struct Finished<'a> {
    board: &'a Board,
    request: String,
    tasks: Vec<&'a Task>,
    limits: Vec<String>,
}

impl Finished<'_> {
    fn went_wrong(&self) -> bool {
        ["stuck", "failed"].contains(&ended_as(&self.tasks))
    }

    fn made(&self) -> Value {
        let well = self.tasks.iter();
        let well: Vec<&&Task> = well
            .filter(|task| task.outcome() == Some("shipped"))
            .collect();
        let results = well.iter().filter_map(|task| task.status.result.as_ref());
        let changes = well.iter().map(|task| task.change());
        json!({"tasks": well.iter().map(|task| self.board.shown_name(task)).collect::<Vec<_>>(),
            "results": results.map(|result| &result.summary).collect::<Vec<_>>(),
            "changes": changes.filter(|change| !change.is_empty()).collect::<Vec<_>>()})
    }

    fn view(&self, was_opened: bool, is_marked: bool) -> Value {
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
            "at": ended_at(&self.tasks), "opened": was_opened, "marked": is_marked,
            "tasks": self.tasks.iter().map(|task| self.board.shown_name(task)).collect::<Vec<_>>(),
            "results": told, "limits": self.limits, "made": self.made(),
            "evidence": results.iter().flat_map(|result| evidence(result)).collect::<Vec<_>>(),
            "unchecked": unchecked.into_iter().flatten().collect::<Vec<_>>(),
            "changes": changes.filter(|change| !change.is_empty()).collect::<Vec<_>>()})
    }
}

fn limit_among(requests: &[String], line: &str) -> Option<(String, String)> {
    let named = requests.iter().filter_map(|request| {
        let limit = limit_about(line, request)?;
        Some((request.clone(), limit))
    });
    named.max_by_key(|(request, _)| request.len())
}

fn generation(task: &Task) -> Option<u64> {
    task.status.result.as_ref().map(|result| result.generation)
}

impl Desk {
    fn finished(&self) -> Vec<Finished<'_>> {
        let mut requests: BTreeMap<String, Vec<&Task>> = BTreeMap::new();
        for task in self.board.workers_ever() {
            requests
                .entry(self.board.request_of(task))
                .or_default()
                .push(task);
        }
        requests.retain(|_, tasks| tasks.iter().all(|task| task.outcome().is_some()));
        let said = self.limits_said();
        let mut finished: Vec<Finished> = requests
            .into_iter()
            .map(|(request, tasks)| {
                let about = said.iter().filter(|(about, _)| *about == request);
                let about = about.map(|(_, limit)| limit.clone()).collect();
                let limits = without_repeats(found(&tasks), about);
                Finished {
                    board: &self.board,
                    request,
                    tasks,
                    limits,
                }
            })
            .collect();
        finished.sort_by_key(|one| std::cmp::Reverse(ended_at(&one.tasks)));
        finished
    }

    fn requests(&self) -> Vec<String> {
        let workers = self.board.workers_ever();
        workers.map(|task| self.board.request_of(task)).collect()
    }

    fn limits_said(&self) -> Vec<(String, String)> {
        let requests = self.requests();
        let said = self.log.iter().filter(|entry| entry.who == Who::Report);
        let lines = said.flat_map(|entry| entry.text.lines());
        lines
            .filter_map(|line| limit_among(&requests, line))
            .collect()
    }

    fn limit_of(&self, line: &str) -> Option<(String, String)> {
        limit_among(&self.requests(), line)
    }

    pub(super) fn carried(&self) -> impl Fn(&str) -> bool {
        let finished = self.finished().into_iter();
        let well: Vec<String> = finished
            .filter(|one| !one.went_wrong())
            .map(|one| one.request)
            .collect();
        move |line| {
            let about = self.limit_of(line);
            about.is_some_and(|(request, _)| well.contains(&request))
        }
    }

    fn opened(&self, task: &Task) -> Opened {
        if let Some(here) = self.opened_requests.get(&task.metadata.uid) {
            return here.clone();
        }
        let label = task.metadata.labels.get(OPENED_LABEL);
        label.map(|label| Opened::read(label)).unwrap_or_default()
    }

    fn has_seen(&self, task: &Task, limits: &[String]) -> bool {
        let opened = self.opened(task).limits;
        let mut marks = limits.iter().map(|limit| mark_of(limit));
        opened.contains(&mark_of(&limits.join("\n"))) || marks.all(|mark| opened.contains(&mark))
    }

    fn is_opened_at_its_generation(&self, one: &Finished) -> bool {
        let mut tasks = one.tasks.iter();
        tasks.all(|task| self.opened(task).generation == generation(task))
    }

    fn is_marked(&self, one: &Finished) -> bool {
        let is_about_it = |line: String| {
            let about = self.limit_of(&line);
            about.is_some_and(|(request, _)| request == one.request)
        };
        !self.has_seen_all_of(one) || self.told.lines().any(is_about_it)
    }

    fn was_opened(&self, one: &Finished) -> bool {
        !self.is_marked(one) && self.is_opened_at_its_generation(one)
    }

    pub(super) fn was_seen(&self, line: &str) -> bool {
        self.limit_of(line).is_some_and(|(request, _)| {
            let finished = self.finished();
            let about = finished.iter().find(|one| one.request == request);
            about.is_some_and(|one| {
                self.is_opened_at_its_generation(one) && self.has_seen_all_of(one)
            })
        })
    }

    fn has_seen_all_of(&self, one: &Finished) -> bool {
        let mut tasks = one.tasks.iter();
        tasks.all(|task| self.has_seen(task, &one.limits))
    }

    pub(super) fn see(&mut self, line: &str) {
        let Some((request, limit)) = self.limit_of(line) else {
            return;
        };
        let about = self.board.workers_ever();
        let about = about.filter(|task| self.board.request_of(task) == request);
        let looks = about.map(|task| {
            let mut opened = self.opened(task);
            let mark = mark_of(&limit);
            opened.limits.retain(|before| *before != mark);
            opened.limits.insert(0, mark);
            (task.name().to_owned(), task.metadata.uid.clone(), opened)
        });
        self.keep_opened(looks.collect());
    }

    pub(super) fn look_at(&mut self, seen: &[Seen]) {
        let mut looks = Vec::new();
        let mut current = Vec::new();
        for one in self.finished() {
            let is_it =
                |seen: &&Seen| seen.request == one.request && seen.at == ended_at(&one.tasks);
            let Some(seen) = seen.iter().find(is_it) else {
                continue;
            };
            current.push(seen);
            for task in &one.tasks {
                let before = self.opened(task);
                let mut opened = Opened {
                    generation: generation(task),
                    limits: Vec::new(),
                };
                if seen.limits.len() > LIMITS_IN_A_LABEL {
                    opened.add([mark_of(&seen.limits.join("\n"))]);
                }
                opened.add(seen.limits.iter().map(|limit| mark_of(limit)));
                opened.add(before.limits.clone());
                if opened != before {
                    looks.push((task.name().to_owned(), task.metadata.uid.clone(), opened));
                }
            }
        }
        let is_seen = |line: &str| {
            self.limit_of(line).is_some_and(|(request, limit)| {
                current
                    .iter()
                    .any(|seen| seen.request == request && seen.limits.contains(&limit))
            })
        };
        let read: Vec<String> = self.told.lines().filter(|line| is_seen(line)).collect();
        self.told.drop_limits(&read);
        self.keep_opened(looks);
    }

    fn keep_opened(&mut self, looks: Vec<(String, String, Opened)>) {
        if looks.is_empty() {
            return;
        }
        let removed = self.board.removed.iter();
        let removed: BTreeMap<&str, &Task> = removed
            .map(|task| (task.metadata.uid.as_str(), task))
            .collect();
        let store = Store::new(self.cfg.home.pages());
        let mut labels = Vec::new();
        let mut failed = None;
        for (name, uid, opened) in &looks {
            match removed.get(uid.as_str()) {
                Some(task) => failed = store.keep_opened(task, &opened.label()).err().or(failed),
                None => labels.push((name.clone(), opened.label())),
            }
        }
        if !labels.is_empty() {
            self.out.push(Effect::Opened(labels));
        }
        if let Some(why) = failed {
            self.say(
                Who::Error,
                &format!("VEGA did not keep what you opened: {why}"),
            );
        }
        let here = looks.into_iter().map(|(_, uid, opened)| (uid, opened));
        self.opened_requests.extend(here);
    }

    pub(super) fn finished_view(&self) -> Vec<Value> {
        let finished = self.finished();
        finished
            .iter()
            .map(|one| one.view(self.was_opened(one), self.is_marked(one)))
            .collect()
    }
}
