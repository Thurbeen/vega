use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::clean;
use crate::fleet::{Board, Client, Task};

const NEWEST: usize = 100;
const FIRST_WAIT: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(300);

#[derive(Debug, Default)]
struct Known {
    live: BTreeSet<String>,
    workers: Vec<Task>,
    vanished: BTreeMap<String, Task>,
    removed: BTreeMap<String, Option<Task>>,
}

#[derive(Debug, Clone, Default)]
pub struct Removed(Arc<Mutex<Known>>);

impl Removed {
    fn lock(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn shown_beside(&self, board: &Board) -> Vec<Task> {
        let known = self.lock();
        let all = known.removed.values().flatten();
        let is_live = |task: &Task| {
            let mut workers = board.workers.iter();
            workers.any(|one| one.metadata.uid == task.metadata.uid)
        };
        all.chain(known.vanished.values())
            .filter(|task| !is_live(task))
            .cloned()
            .collect()
    }

    pub fn has_lost_one(&self, tasks: &[Task], board: &Board) -> bool {
        let mut known = self.lock();
        known.live = tasks.iter().map(|one| one.metadata.uid.clone()).collect();
        let before = std::mem::replace(&mut known.workers, board.workers.clone());
        let Known {
            live,
            vanished,
            removed,
            ..
        } = &mut *known;
        vanished.retain(|uid, _| !live.contains(uid));
        removed.retain(|uid, _| !live.contains(uid));
        let gone = before.into_iter().filter(|task| {
            let is_gone = !live.contains(&task.metadata.uid);
            is_gone && task.outcome().is_some()
        });
        let gone: Vec<(String, Task)> =
            gone.map(|task| (task.metadata.uid.clone(), task)).collect();
        let has_lost_one = !gone.is_empty();
        vanished.extend(gone);
        has_lost_one
    }

    pub fn keep_read(
        &self,
        client: &Client,
        parent: &str,
        woken: &Receiver<()>,
        tell: impl Fn() -> bool,
    ) {
        let mut wait = None;
        loop {
            let woke = match wait {
                Some(wait) => woken.recv_timeout(wait),
                None => woken.recv().map_err(RecvTimeoutError::from),
            };
            let next = match woke {
                Ok(()) => FIRST_WAIT,
                Err(RecvTimeoutError::Timeout) => {
                    wait.map_or(FIRST_WAIT, |wait| (wait * 2).min(LONGEST_WAIT))
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            while woken.try_recv().is_ok() {}
            let is_whole = self.read(client, parent, &tell);
            wait = (!is_whole).then_some(next);
            if !tell() {
                return;
            }
        }
    }

    fn read(&self, client: &Client, parent: &str, tell: &impl Fn() -> bool) -> bool {
        let gone_before_the_read: Vec<String> = self.lock().vanished.keys().cloned().collect();
        let Ok(noted) = clean::noted_removals(client) else {
            return false;
        };
        self.settle(gone_before_the_read, &noted);
        let mut is_whole = true;
        for uid in self.not_read_yet(noted) {
            match client.archived_task(&uid) {
                Ok(task) => {
                    let task = task.filter(|task| task.lead() == parent);
                    self.lock().removed.insert(uid, task);
                }
                Err(_) => {
                    is_whole = false;
                    if !tell() {
                        return false;
                    }
                }
            }
        }
        is_whole
    }

    fn settle(&self, gone: Vec<String>, noted: &[String]) {
        let mut known = self.lock();
        for uid in gone {
            if let Some(task) = known.vanished.remove(&uid)
                && noted.contains(&uid)
            {
                known.removed.insert(uid, Some(task));
            }
        }
    }

    fn not_read_yet(&self, noted: Vec<String>) -> Vec<String> {
        let known = self.lock();
        let gone = noted.into_iter().filter(|uid| !known.live.contains(uid));
        gone.take(NEWEST)
            .filter(|uid| !known.removed.contains_key(uid))
            .collect()
    }
}
