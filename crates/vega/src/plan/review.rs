use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{QItem, named, place};
use crate::markdown::Block;
use crate::text::tidy_line;

pub const WHOLE_QUESTION: &str = "answer";
pub const APPROVE: &str = "Approve";

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub version: String,
    pub task: String,
    pub question: String,
    pub title: String,
    pub intro: String,
    #[serde(skip)]
    pub not_shown: String,
    pub artifact: String,
    pub revision: u64,
    pub changing: bool,
    pub approves: bool,
    pub blocks: Vec<Block>,
    pub items: Vec<QItem>,
}

impl State {
    pub fn introduction(&self) -> String {
        let said = [self.not_shown.as_str(), self.intro.as_str()];
        let said: Vec<&str> = said.into_iter().filter(|part| !part.is_empty()).collect();
        said.join("\n\n")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub question: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("this plan has no such decision")]
    NoSuchDecision,
    #[error("this decision does not offer that option")]
    NotOffered,
    #[error("a decision is still open")]
    StillOpen,
    #[error("the answers shown are not the answers kept: look again, then send")]
    NotAsShown,
    #[error("the question has changed: look again, then answer")]
    Changed,
    #[error("the worker is changing this question: its new text comes in a moment")]
    Changing,
    #[error("the answers are on their way to the worker")]
    Sending,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Draft {
    version: String,
    picks: BTreeMap<String, String>,
    own: BTreeMap<String, String>,
}

fn version_of(state: &State) -> String {
    let asked = json!([state.question, state.revision, state.intro, state.items]);
    let sum = Sha256::digest(asked.to_string().as_bytes());
    sum[..12].iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug)]
pub struct Review {
    state: Arc<State>,
    picks: BTreeMap<String, String>,
    own: BTreeMap<String, String>,
    sending: bool,
    newer: Option<State>,
    draft: Option<PathBuf>,
}

impl Review {
    pub fn new(mut state: State, draft: Option<&Path>) -> Self {
        state.items = named(std::mem::take(&mut state.items));
        state.blocks = place(std::mem::take(&mut state.blocks), &state.items);
        state.version = version_of(&state);
        let mut review = Self {
            state: Arc::new(state),
            picks: BTreeMap::new(),
            own: BTreeMap::new(),
            sending: false,
            newer: None,
            draft: draft.map(Path::to_owned),
        };
        if let Some(saved) = draft.and_then(saved) {
            review.restore(saved);
        }
        review
    }

    fn restore(&mut self, saved: Draft) {
        if saved.version != self.state.version {
            return;
        }
        for (item, key) in saved.picks {
            let _ = self.choose(&item, &key);
        }
        for (item, text) in saved.own {
            let _ = self.say(&item, &text);
        }
    }

    pub fn shown_as(&self, version: &str) -> Result<(), Refused> {
        if self.state.version == version {
            Ok(())
        } else {
            Err(Refused::Changed)
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn state_shared(&self) -> Arc<State> {
        Arc::clone(&self.state)
    }

    pub fn picks(&self) -> &BTreeMap<String, String> {
        &self.picks
    }

    pub fn own_words(&self) -> &BTreeMap<String, String> {
        &self.own
    }

    pub fn sending(&self) -> bool {
        self.sending
    }

    fn item(&self, id: &str) -> Result<&QItem, Refused> {
        let mut items = self.state.items.iter();
        items
            .find(|item| item.id == id)
            .ok_or(Refused::NoSuchDecision)
    }

    fn choose(&mut self, item: &str, key: &str) -> Result<(), Refused> {
        let offered = self.item(item)?.options.iter().any(|o| o.key == key);
        if !offered {
            return Err(Refused::NotOffered);
        }
        self.own.remove(item);
        self.picks.insert(item.to_owned(), key.to_owned());
        Ok(())
    }

    fn say(&mut self, item: &str, text: &str) -> Result<(), Refused> {
        self.item(item)?;
        let text = tidy_line(text);
        self.picks.remove(item);
        if text.is_empty() {
            self.own.remove(item);
        } else {
            self.own.insert(item.to_owned(), text);
        }
        Ok(())
    }

    pub fn pick(&mut self, item: &str, key: &str) -> Result<(), Refused> {
        self.still_here()?;
        self.choose(item, key)?;
        self.keep();
        Ok(())
    }

    pub fn answer_in_own_words(&mut self, item: &str, text: &str) -> Result<(), Refused> {
        self.still_here()?;
        self.say(item, text)?;
        self.keep();
        Ok(())
    }

    fn still_here(&self) -> Result<(), Refused> {
        if self.sending {
            Err(Refused::Sending)
        } else if self.state.changing {
            Err(Refused::Changing)
        } else {
            Ok(())
        }
    }

    fn keep(&self) {
        if let Some(draft) = &self.draft {
            let _ = save(
                draft,
                &Draft {
                    version: self.state.version.clone(),
                    picks: self.picks.clone(),
                    own: self.own.clone(),
                },
            );
        }
    }

    pub fn answers(&self) -> BTreeMap<String, String> {
        let mut answers = self.picks.clone();
        answers.extend(self.own.clone());
        answers
    }

    pub fn send(&mut self, shown: &BTreeMap<String, String>) -> Result<Outgoing, Refused> {
        self.still_here()?;
        let answers = self.answers();
        let answered = |item: &QItem| answers.contains_key(&item.id);
        if self.state.items.is_empty() || !self.state.items.iter().all(answered) {
            return Err(Refused::StillOpen);
        }
        if answers != *shown {
            return Err(Refused::NotAsShown);
        }
        self.sending = true;
        Ok(Outgoing {
            question: self.state.question.clone(),
            text: self.lines(),
        })
    }

    pub fn lines(&self) -> String {
        let answers = self.answers();
        if self.state.approves {
            let approved = self.picks.contains_key(WHOLE_QUESTION);
            let words = answers.get(WHOLE_QUESTION).cloned().unwrap_or_default();
            return if approved { APPROVE.to_owned() } else { words };
        }
        let alone = self.state.items.len() == 1;
        let line = |item: &QItem| {
            let answer = answers.get(&item.id)?;
            Some(
                if alone && item.id == WHOLE_QUESTION && item.options.is_empty() {
                    answer.clone()
                } else {
                    format!("{}: {answer}", item.id)
                },
            )
        };
        let lines: Vec<String> = self.state.items.iter().filter_map(line).collect();
        lines.join("\n")
    }

    pub fn asked_anew(&mut self, state: State) {
        self.newer = (state != *self.state).then_some(state);
    }

    pub fn not_sent(&mut self) {
        self.sending = false;
        if let Some(state) = self.newer.take() {
            *self = Self::new(state, self.draft.take().as_deref());
        }
    }

    pub fn sent(&self) {
        if let Some(draft) = &self.draft {
            let _ = fs::remove_file(draft);
        }
    }
}

fn saved(draft: &Path) -> Option<Draft> {
    serde_json::from_slice(&fs::read(draft).ok()?).ok()
}

fn save(draft: &Path, kept: &Draft) -> io::Result<()> {
    let raw = serde_json::to_vec(kept).map_err(io::Error::other)?;
    let dir = draft.parent().unwrap_or(Path::new("."));
    crate::home::make_private(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&raw)?;
    tmp.persist(draft).map_err(|e| e.error)?;
    Ok(())
}
