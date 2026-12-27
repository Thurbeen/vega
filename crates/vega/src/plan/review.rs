use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{QItem, named, place};
use crate::markdown::Block;
use crate::text::tidy_line;

pub const WHOLE_QUESTION: &str = "answer";

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub task: String,
    pub question: String,
    pub title: String,
    pub artifact: String,
    pub revision: u64,
    pub blocks: Vec<Block>,
    pub items: Vec<QItem>,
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
    #[error("the answers are on their way to the worker")]
    Sending,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Draft {
    question: String,
    revision: u64,
    picks: BTreeMap<String, String>,
    own: BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct Review {
    state: Arc<State>,
    picks: BTreeMap<String, String>,
    own: BTreeMap<String, String>,
    sending: bool,
    draft: Option<PathBuf>,
}

impl Review {
    pub fn new(mut state: State, draft: Option<&Path>) -> Self {
        state.items = named(std::mem::take(&mut state.items));
        state.blocks = place(std::mem::take(&mut state.blocks), &state.items);
        let mut review = Self {
            state: Arc::new(state),
            picks: BTreeMap::new(),
            own: BTreeMap::new(),
            sending: false,
            draft: draft.map(Path::to_owned),
        };
        if let Some(saved) = draft.and_then(saved) {
            review.restore(saved);
        }
        review
    }

    fn restore(&mut self, saved: Draft) {
        if saved.question != self.state.question || saved.revision != self.state.revision {
            return;
        }
        for (item, key) in saved.picks {
            let _ = self.choose(&item, &key);
        }
        for (item, text) in saved.own {
            let _ = self.say(&item, &text);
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
        } else {
            Ok(())
        }
    }

    fn keep(&self) {
        if let Some(draft) = &self.draft {
            let _ = save(
                draft,
                &Draft {
                    question: self.state.question.clone(),
                    revision: self.state.revision,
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

    fn lines(&self) -> String {
        let answers = self.answers();
        let line = |item: &QItem| {
            let answer = answers.get(&item.id)?;
            Some(if item.id == WHOLE_QUESTION && item.options.is_empty() {
                answer.clone()
            } else {
                format!("{}: {answer}", item.id)
            })
        };
        let lines: Vec<String> = self.state.items.iter().filter_map(line).collect();
        lines.join("\n")
    }

    pub fn not_sent(&mut self) {
        self.sending = false;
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
