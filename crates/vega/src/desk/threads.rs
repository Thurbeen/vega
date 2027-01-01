use serde::Serialize;
use serde_json::{Value, json};

use super::{Desk, Done, Effect, conflict};
use crate::fleet::{Decl, Task, Thread};
use crate::follow::Shown;
use crate::text::{clean, clean_lines, clean_typed, cut, tidy, tidy_line};
use crate::web::Refusal;

const LONGEST_COMMENT: usize = 4000;
const LONGEST_ANCHOR: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Passage {
        artifact: String,
        revision: u64,
        quote: String,
    },
    Thread {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub task: String,
    pub place: Place,
    pub text: String,
}

impl Comment {
    pub fn flags(&self) -> Vec<String> {
        match &self.place {
            Place::Thread { id } => vec![format!("--thread={id}")],
            Place::Passage {
                artifact,
                revision,
                quote,
            } => {
                let anchor = (!quote.is_empty()).then(|| format!("--anchor={quote}"));
                let about = format!("--about={artifact}@{revision}");
                [about].into_iter().chain(anchor).collect()
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum By {
    You,
    Worker,
}

#[derive(Debug, Serialize)]
struct Said {
    by: By,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Open,
    Answered,
    Settled,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Told<'a> {
    task: String,
    artifact: &'a str,
    id: &'a str,
    revision: u64,
    quote: String,
    state: State,
    settled_in: Option<u64>,
    opened: u64,
    said: Vec<Said>,
}

fn said_in(id: &str, thread: &Thread, declared: &[Decl]) -> Vec<Said> {
    let replies = declared.iter().enumerate();
    let replies = replies
        .filter(|(_, decl)| decl.kind == "Comment" && decl.thread == id && !decl.text.is_empty());
    let replies = replies.map(|(at, decl)| (at + 1, By::Worker, &decl.text));
    let asked = thread.messages.iter();
    let asked = asked.map(|message| (message.declared, By::You, &message.text));
    let mut all: Vec<_> = asked.chain(replies).collect();
    all.sort_by_key(|(at, by, _)| (*at, matches!(by, By::You)));
    all.into_iter()
        .map(|(_, by, text)| Said {
            by,
            text: clean_lines(text),
        })
        .collect()
}

fn told<'a>(task: &'a Task, name: String, id: &'a str, thread: &'a Thread) -> Told<'a> {
    let declared = &task.status.declared;
    let last = thread.messages.last().map_or(0, |message| message.declared);
    let after = declared.iter().skip(last);
    let mut revisions = after.filter(|decl| decl.kind == "Artifact" && decl.id == thread.artifact);
    let settles = revisions.find(|decl| decl.addresses.iter().any(|one| one == id));
    let state = match thread.state.as_str() {
        "replied" => State::Answered,
        "resolved" => State::Settled,
        _ => State::Open,
    };
    Told {
        task: name,
        artifact: &thread.artifact,
        id,
        revision: thread.revision,
        quote: thread.anchor.as_deref().map(tidy_line).unwrap_or_default(),
        state,
        settled_in: settles
            .filter(|_| state == State::Settled)
            .map(|decl| decl.revision),
        opened: thread.messages.first().map_or(0, |message| message.at),
        said: said_in(id, thread, declared),
    }
}

fn is_shown(artifacts: &[Shown], task: &str, artifact: &str) -> bool {
    let is_it = |shown: &Shown| shown.task == task && shown.id == artifact;
    artifacts.iter().any(is_it)
}

impl Desk {
    pub(super) fn threads_view(&self) -> Value {
        let threads = self.board.workers_ever().flat_map(|task| {
            let name = self.board.shown_name(task);
            let of = name.clone();
            let threads = task.status.threads.iter();
            let shown = threads.filter(move |(_, one)| {
                let is_shown = is_shown(&self.artifacts, &of, &one.artifact);
                is_shown && !one.messages.is_empty()
            });
            shown.map(move |(id, thread)| told(task, name.clone(), id, thread))
        });
        json!(threads.collect::<Vec<_>>())
    }

    pub(super) fn comment(
        &mut self,
        (task, artifact, revision): (String, String, u64),
        exchange: Option<&str>,
        (quote, text): (&str, &str),
        done: Done,
    ) {
        let is_shown = is_shown(&self.artifacts, &task, &artifact);
        let worker = self.board.shown_as(&task);
        if worker.is_some_and(|worker| self.board.is_removed(worker)) {
            let why = format!("{task} is gone, so it cannot answer");
            return self.out.push(Effect::Reply(done, Err(conflict(why))));
        }
        let refused = match exchange.map(|id| self.exchange(id)) {
            Some(None) => Some("this question is no longer here"),
            Some(Some(asked)) if asked.sent => Some("this comment was already sent"),
            _ => (!is_shown).then_some("this artifact is gone"),
        };
        let place = Place::Passage {
            artifact,
            revision,
            quote: cut(&tidy_line(quote), LONGEST_ANCHOR),
        };
        let key = exchange.map(str::to_owned);
        self.post(refused, task, place, text, key, done);
    }

    pub(super) fn reply(&mut self, task: String, thread: String, text: &str, done: Done) {
        let mut workers = self.board.workers.iter();
        let worker = workers.find(|worker| worker.name() == task);
        let is_there = worker.is_some_and(|worker| worker.status.threads.contains_key(&thread));
        let refused = (!is_there).then_some("Fleet has no such thread");
        self.post(
            refused,
            task,
            Place::Thread { id: thread },
            text,
            None,
            done,
        );
    }

    fn post(
        &mut self,
        refused: Option<&'static str>,
        task: String,
        place: Place,
        text: &str,
        exchange: Option<String>,
        done: Done,
    ) {
        let text = tidy(&clean_typed(text));
        let key = exchange.unwrap_or_else(|| format!("{task} {place:?} {text}"));
        let refused = refused.or(if self.comments_on_their_way.contains(&key) {
            Some("this comment was already sent")
        } else if text.is_empty() {
            Some("the comment is empty")
        } else if text.len() > LONGEST_COMMENT {
            Some("the comment is longer than Fleet takes, 4,000 bytes")
        } else {
            None
        });
        if let Some(why) = refused {
            return self.out.push(Effect::Reply(done, Err(conflict(why))));
        }
        self.comments_on_their_way.insert(key.clone());
        let comment = Comment { task, place, text };
        self.out.push(Effect::Comment { comment, key, done });
    }

    pub(super) fn on_commented(&mut self, key: &str, sent: Result<String, String>, done: Done) {
        self.comments_on_their_way.remove(key);
        let answer: Result<(), Refusal> = match sent {
            Ok(thread) => {
                self.became_a_thread(key, &thread);
                Ok(())
            }
            Err(why) => Err(conflict(format!(
                "Fleet did not take the comment: {}",
                clean(&why)
            ))),
        };
        self.out.push(Effect::Reply(done, answer));
    }
}
