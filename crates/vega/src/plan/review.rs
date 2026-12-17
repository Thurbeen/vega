use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Block, QItem, resolve};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Comment {
    pub from: usize,
    pub to: usize,
    pub quote: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AskBack {
    pub item: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct State {
    pub task: String,
    pub artifact: String,
    pub revision: u64,
    pub question: String,
    pub title: String,
    pub blocks: Vec<Block>,
    pub items: Vec<QItem>,
    pub cursor: usize,
    #[serde(with = "super::index")]
    pub sel_from: Option<usize>,
    pub current: usize,
    pub picks: BTreeMap<String, String>,
    pub comments: Vec<Comment>,
    pub ask_backs: Vec<AskBack>,
    pub sent: bool,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub args: Vec<String>,
    pub text: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Draft {
    question: String,
    revision: u64,
    picks: Option<BTreeMap<String, String>>,
    comments: Option<Vec<Comment>>,
    ask_backs: Option<Vec<AskBack>>,
    current: i64,
    cursor: i64,
}

#[derive(Debug)]
struct Inner {
    state: State,
    subs: Vec<(u64, SyncSender<State>)>,
    next: u64,
    held: bool,
}

#[derive(Debug)]
struct Shared {
    inner: Mutex<Inner>,
    draft: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Review {
    shared: Arc<Shared>,
}

#[derive(Debug)]
pub struct Subscription {
    changes: Receiver<State>,
    id: u64,
    shared: Weak<Shared>,
}

const QUEUED: usize = 8;
const QUOTED: usize = 160;

impl Subscription {
    pub fn recv_timeout(&self, wait: Duration) -> Result<State, RecvTimeoutError> {
        self.changes.recv_timeout(wait)
    }

    pub fn try_recv(&self) -> Result<State, TryRecvError> {
        self.changes.try_recv()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(shared) = self.shared.upgrade() {
            shared.lock().subs.retain(|(id, _)| *id != self.id);
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|held| held.into_inner())
    }
}

fn last(len: usize) -> usize {
    len.saturating_sub(1)
}

fn within(v: i64, len: usize) -> usize {
    usize::try_from(v).map_or(0, |v| v.min(last(len)))
}

impl Review {
    pub fn new(mut state: State, draft: Option<&Path>) -> Self {
        state.items = resolve(&state.blocks, std::mem::take(&mut state.items));
        state.sel_from = None;
        if let Some(saved) = draft.and_then(saved) {
            restore(&mut state, saved);
        }
        if let Some(block) = state.items.first().and_then(|item| item.block)
            && state.cursor == 0
        {
            state.cursor = block;
        }
        Self {
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner {
                    state,
                    subs: Vec::new(),
                    next: 0,
                    held: false,
                }),
                draft: draft.map(Path::to_owned),
            }),
        }
    }

    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    pub fn snapshot(&self) -> State {
        self.shared.lock().state.clone()
    }

    pub fn subscribe(&self) -> Subscription {
        let (sender, changes) = mpsc::sync_channel(QUEUED);
        let mut inner = self.shared.lock();
        let id = inner.next;
        inner.next += 1;
        inner.subs.push((id, sender));
        Subscription {
            changes,
            id,
            shared: Arc::downgrade(&self.shared),
        }
    }

    fn change<T: Default>(&self, edit: impl FnOnce(&mut State) -> T) -> T {
        let mut inner = self.shared.lock();
        if inner.state.sent || inner.held {
            return T::default();
        }
        let done = edit(&mut inner.state);
        if let Some(draft) = &self.shared.draft {
            let _ = save(draft, &inner.state);
        }
        publish(&inner);
        done
    }

    pub fn move_to(&self, block: usize) {
        self.change(|s| s.cursor = block.min(last(s.blocks.len())));
    }

    pub fn select(&self, from: Option<usize>, to: usize) {
        self.change(|s| {
            s.sel_from = from
                .filter(|_| !s.blocks.is_empty())
                .map(|from| from.min(last(s.blocks.len())));
            s.cursor = to.min(last(s.blocks.len()));
        });
    }

    pub fn focus(&self, index: i64) {
        self.change(|s| {
            let Ok(count) = i64::try_from(s.items.len()) else {
                return;
            };
            if count == 0 {
                return;
            }
            s.current = within(index.rem_euclid(count), s.items.len());
            s.sel_from = None;
            if let Some(block) = s.items[s.current].block {
                s.cursor = block;
            }
        });
    }

    pub fn pick(&self, item: &str, key: &str) -> bool {
        self.change(|s| {
            let offered = s
                .items
                .iter()
                .any(|it| it.id == item && it.options.iter().any(|o| o.key == key));
            if offered {
                s.picks.insert(item.to_owned(), key.to_owned());
            }
            offered
        })
    }

    pub fn comment(&self, from: usize, to: usize, quoted: &str, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.change(|s| {
            let end = last(s.blocks.len());
            let (from, to) = (from.min(to).min(end), from.max(to).min(end));
            let quote = if quoted.trim().is_empty() {
                quote(&s.blocks, from, to)
            } else {
                quoted.to_owned()
            };
            s.comments.push(Comment {
                from,
                to,
                quote,
                text: text.to_owned(),
            });
            s.sel_from = None;
        });
    }

    pub fn ask_back(&self, item: &str, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.change(|s| {
            if s.items.iter().any(|it| it.id == item) {
                s.ask_backs.push(AskBack {
                    item: item.to_owned(),
                    text: text.to_owned(),
                });
            }
        });
    }

    pub fn hold(&self, on: bool) {
        self.shared.lock().held = on;
    }

    pub fn delivered(&self, count: usize) {
        self.hold(false);
        self.change(|s| {
            let comments = count.min(s.comments.len());
            s.comments.drain(..comments);
            let asked = (count - comments).min(s.ask_backs.len());
            s.ask_backs.drain(..asked);
        });
    }

    pub fn mark_sent(&self) {
        let mut inner = self.shared.lock();
        inner.state.sent = true;
        publish(&inner);
        if let Some(draft) = &self.shared.draft {
            let _ = fs::remove_file(draft);
        }
    }
}

fn publish(inner: &Inner) {
    for (_, sub) in &inner.subs {
        let _ = sub.try_send(inner.state.clone());
    }
}

fn saved(draft: &Path) -> Option<Draft> {
    serde_json::from_slice(&fs::read(draft).ok()?).ok()
}

fn restore(state: &mut State, saved: Draft) {
    if saved.question != state.question || saved.revision != state.revision {
        return;
    }
    if let Some(picks) = saved.picks {
        state.picks = picks;
    }
    state.comments = saved.comments.unwrap_or_default();
    state.ask_backs = saved.ask_backs.unwrap_or_default();
    state.current = within(saved.current, state.items.len());
    state.cursor = within(saved.cursor, state.blocks.len());
}

fn save(draft: &Path, state: &State) -> io::Result<()> {
    let raw = serde_json::to_vec(state).map_err(io::Error::other)?;
    let dir = draft.parent().unwrap_or(Path::new("."));
    let mut private = fs::DirBuilder::new();
    private.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        private.mode(0o700);
    }
    private.create(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&raw)?;
    tmp.persist(draft).map_err(|e| e.error)?;
    Ok(())
}

pub fn quote(blocks: &[Block], from: usize, to: usize) -> String {
    let Some(first) = blocks.get(from) else {
        return String::new();
    };
    let mut text = first.text.clone();
    if let Some(end) = blocks.get(to).filter(|_| to > from) {
        text.push_str(" … ");
        text.push_str(&end.text);
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let text = words.join(" ");
    if text.chars().count() <= QUOTED {
        return text;
    }
    let mut short: String = text.chars().take(QUOTED).collect();
    short.push('…');
    short
}

impl State {
    fn pick(&self, item: &str) -> Option<&str> {
        self.picks
            .get(item)
            .map(String::as_str)
            .filter(|key| !key.is_empty())
    }

    pub fn missing(&self) -> Vec<String> {
        let asked: BTreeSet<&str> = self.ask_backs.iter().map(|a| a.item.as_str()).collect();
        self.items
            .iter()
            .filter(|it| self.pick(&it.id).is_none() && !asked.contains(it.id.as_str()))
            .map(|it| it.id.clone())
            .collect()
    }

    pub fn sends(&self) -> Vec<Outgoing> {
        let mut sends = Vec::new();
        let about = format!("--about={}@{}", self.artifact, self.revision);
        if !self.artifact.is_empty() {
            for c in &self.comments {
                sends.push(Outgoing {
                    args: vec![about.clone(), format!("--anchor={}", c.quote)],
                    text: c.text.clone(),
                });
            }
            for a in &self.ask_backs {
                let mut args = vec![about.clone()];
                let mut title = a.item.as_str();
                for it in self.items.iter().filter(|it| it.id == a.item) {
                    title = &it.title;
                    if let Some(block) = it.block {
                        args.push(format!("--anchor={}", quote(&self.blocks, block, block)));
                    }
                }
                sends.push(Outgoing {
                    args,
                    text: format!("Before deciding on {title:?}: {}", a.text),
                });
            }
        }
        let lines: Vec<String> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, it)| {
                let key = self.pick(&it.id)?;
                let label = it
                    .options
                    .iter()
                    .rfind(|o| o.key == key)
                    .map_or_else(|| key.to_owned(), |o| format!("{key} {}", o.label));
                Some(format!("{}. {}: {label}", i + 1, it.title))
            })
            .collect();
        if !lines.is_empty() && self.missing().is_empty() && self.ask_backs.is_empty() {
            sends.push(Outgoing {
                args: vec![format!("--answers={}", self.question)],
                text: lines.join("\n"),
            });
        }
        sends
    }
}
