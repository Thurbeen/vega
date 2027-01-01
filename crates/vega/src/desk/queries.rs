use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Desk, Done, Effect, Errand, conflict};
use crate::fleet::{Decl, Task};
use crate::home::{Home, write_private};
use crate::plan::{Refused, State, WHOLE_QUESTION};
use crate::text::{clean, clean_lines, clean_typed, cut, tidy};
use crate::web::Refusal;

const LONGEST_QUESTION: usize = 3000;
const LONGEST_REPLY: usize = 4000;
const ON_ITS_WAY: &str = "your question is on its way to the worker";
const ON_ITS_PAGE: &str = "this question has a page: ask about it there";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct Said {
    n: usize,
    text: String,
    declared: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct Thread {
    said: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    plan: String,
    question: String,
    decision: String,
    said: Said,
}

#[derive(Debug, Default)]
pub(super) struct Queries {
    kept: BTreeMap<String, Thread>,
    on_their_way: BTreeSet<String>,
}

fn reply_id(question: &str, n: usize) -> String {
    format!("re-{question}-{n}")
}

fn in_single_quotes(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn as_a_shell_word(word: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if !word.is_empty() && word.chars().all(is_plain) {
        word.to_owned()
    } else {
        in_single_quotes(word)
    }
}

impl Query {
    pub(super) fn words(&self) -> &str {
        &self.said.text
    }

    pub(super) fn message(&self, task: &str) -> String {
        let question = &self.question;
        let decision = match self.decision.as_str() {
            "" => String::new(),
            named => format!(", decision {named}"),
        };
        let quoted: Vec<String> = self.words().lines().map(quoted).collect();
        let reply = Value::from(reply_id(question, self.said.n));
        let fact = format!(r#"{{"kind":"Comment","id":{reply},"text":"YOUR REPLY"}}"#);
        format!(
            "About your Question {question}{decision}. This is not its answer: the person asks before choosing.\n\n{}\n\nReply with one Comment, then go on waiting for the answer:\nfleet declare {} --json {}",
            quoted.join("\n"),
            as_a_shell_word(task),
            in_single_quotes(&fact)
        )
    }
}

fn quoted(line: &str) -> String {
    format!("> {line}").trim_end().to_owned()
}

impl Queries {
    pub(super) fn recall(&mut self, home: &Home, key: &str) {
        if self.kept.contains_key(key) {
            return;
        }
        let kept = fs::read(home.asks(key)).ok();
        if let Some(thread) = kept.and_then(|raw| serde_json::from_slice(&raw).ok()) {
            self.kept.insert(key.to_owned(), thread);
        }
    }

    pub(super) fn forget(&mut self, home: &Home, key: &str) {
        self.on_their_way.remove(key);
        self.kept.remove(key);
        let _ = fs::remove_file(home.asks(key));
    }

    fn keep(&mut self, home: &Home, query: &Query) {
        let thread = self.kept.entry(query.plan.clone()).or_default();
        thread.said.push(query.said.clone());
        if let Ok(raw) = serde_json::to_vec(thread) {
            let _ = keep_private(&home.asks(&query.plan), &raw);
        }
    }

    fn said(&self, key: &str) -> &[Said] {
        self.kept.get(key).map_or(&[], |thread| &thread.said)
    }
}

fn keep_private(file: &Path, raw: &[u8]) -> std::io::Result<()> {
    crate::home::make_private(file.parent().unwrap_or(Path::new(".")))?;
    write_private(file, raw)
}

fn reply<'a>(worker: Option<&'a Task>, id: &str, declared_before: usize) -> Option<&'a str> {
    let mut since = worker?.status.declared.iter().skip(declared_before).rev();
    let is_the_reply =
        |fact: &&Decl| fact.kind == "Comment" && fact.id == id && fact.thread.is_empty();
    since.find(is_the_reply).map(|fact| fact.text.as_str())
}

fn highest_reply_named(worker: Option<&Task>, question: &str) -> usize {
    let prefix = format!("re-{question}-");
    let number = |fact: &Decl| {
        let digits = fact.id.strip_prefix(&prefix)?;
        let is_a_number = fact.kind == "Comment" && digits.bytes().all(|b| b.is_ascii_digit());
        digits.parse::<usize>().ok().filter(|_| is_a_number)
    };
    let declared = worker.into_iter().flat_map(|task| &task.status.declared);
    declared.filter_map(number).max().unwrap_or_default()
}

impl Desk {
    pub(super) fn ask_worker(&mut self, plan: (&str, &str), item: &str, text: &str, done: Done) {
        let effect = match self.query(plan, item, text) {
            Ok((task, query)) => {
                self.queries.on_their_way.insert(query.plan.clone());
                let errand = Errand::Ask(query);
                Effect::Run { task, errand, done }
            }
            Err(why) => Effect::Reply(done, Err(why)),
        };
        self.out.push(effect);
    }

    fn query(
        &mut self,
        (plan, version): (&str, &str),
        item: &str,
        text: &str,
    ) -> Result<(String, Query), Refusal> {
        let review = self.review((plan, version))?;
        let state = review.state_shared();
        if review.sending() {
            return Err(Refused::Sending.into());
        }
        if !state.artifact.is_empty() {
            return Err(conflict(ON_ITS_PAGE));
        }
        if !item.is_empty() && !state.items.iter().any(|one| one.id == item) {
            return Err(Refused::NoSuchDecision.into());
        }
        if !self.is_ours(&state.task) {
            return Err(conflict("VEGA has no such worker"));
        }
        let text = tidy(&clean_typed(text));
        if text.is_empty() {
            return Err(conflict("the question is empty"));
        }
        if text.len() > LONGEST_QUESTION {
            return Err(conflict("the question is longer than 3,000 bytes"));
        }
        if self.queries.on_their_way.contains(plan) {
            return Err(conflict(ON_ITS_WAY));
        }
        let worker = self.worker(&state.task);
        let asked = self.queries.said(plan).iter().map(|said| said.n).max();
        let named = highest_reply_named(worker, &state.question);
        let said = Said {
            n: asked.unwrap_or_default().max(named) + 1,
            text,
            declared: worker.map_or(0, |task| task.status.declared.len()),
        };
        let decision = Some(item).filter(|item| *item != WHOLE_QUESTION);
        let query = Query {
            plan: plan.to_owned(),
            question: state.question.clone(),
            decision: clean(decision.unwrap_or_default()),
            said,
        };
        Ok((state.task.clone(), query))
    }

    pub(super) fn on_asked_worker(&mut self, query: &Query, is_sent: bool) {
        self.queries.on_their_way.remove(&query.plan);
        if is_sent && self.reviews.contains_key(&query.plan) {
            self.queries.keep(&self.cfg.home, query);
        }
    }

    pub(super) fn asked_about(&self, key: &str, state: &State) -> Vec<Value> {
        let worker = self.worker(&state.task);
        let mut talk = Vec::new();
        for said in self.queries.said(key) {
            talk.push(json!({"by": "you", "text": said.text}));
            let named = reply_id(&state.question, said.n);
            if let Some(text) = reply(worker, &named, said.declared) {
                let text = cut(&clean_lines(text), LONGEST_REPLY);
                talk.push(json!({"by": "worker", "text": text}));
            }
        }
        talk
    }
}
