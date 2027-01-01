use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::json;

use super::{
    Cleaner, DAY, MINUTE, Pace, Pacing, is_finished_and_asleep, last_heard, loss, noted_removals,
    now as clock_time, output,
};
use crate::fleet::{Result, Task, Versioned};
use crate::home;
use crate::text::clean;

const LOOK_AGAIN_AFTER: u64 = 60 * MINUTE;

#[derive(Debug, Default)]
struct Seen {
    again_at: BTreeMap<String, (u64, u64)>,
    has_checked_notes: bool,
}

#[derive(Debug, Default)]
pub(super) struct Looks(Mutex<Seen>);

impl Looks {
    fn lock(&self) -> MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Pace {
    fn worker_goes_after(self) -> Option<u64> {
        match self {
            Self::On => Some(7 * DAY),
            Self::Slower => Some(30 * DAY),
            Self::Off => None,
        }
    }
}

impl Cleaner {
    pub(super) fn remove_finished(&self, crew: &[Task], now: u64) -> Result<()> {
        self.take_back_notes_of_the_living(crew)?;
        let Some(home) = self.home() else {
            return Ok(());
        };
        let Some(after) = self.pace().worker_goes_after() else {
            home::forget_the_start_of_removals(home)?;
            return Ok(());
        };
        if !crew.iter().any(is_finished_and_asleep) {
            return Ok(());
        }
        let Some(since) = home::removes_since(home) else {
            if self.client.why_no_worker_goes()?.is_none() {
                home::start_removals(home, now)?;
            }
            return Ok(());
        };
        let is_due = |task: &Task| {
            let waited = now >= last_heard(task).max(since).saturating_add(after);
            let is_as_asked = self.pace().worker_goes_after() == Some(after)
                && home::removes_since(home) == Some(since);
            waited && is_finished_and_asleep(task) && is_as_asked
        };
        let due: Vec<&Task> = crew
            .iter()
            .filter(|task| is_due(task) && self.is_time_to_look_at(task, now))
            .collect();
        if due.is_empty() || self.client.why_no_worker_goes()?.is_some() {
            return Ok(());
        }
        let mut first_failure = Ok(());
        for task in due {
            first_failure = first_failure.and(self.remove(task, now, &is_due));
        }
        first_failure
    }

    fn remove(&self, task: &Task, now: u64, is_due: &impl Fn(&Task) -> bool) -> Result<()> {
        self.look_again_later(task, now);
        if self.read_if_free(task, is_due)?.is_none() {
            return Ok(());
        }
        self.looks.lock().has_checked_notes = false;
        let uid = &task.metadata.uid;
        let what = if output::checkouts(task).is_empty() {
            "removed"
        } else {
            "removed, with its checkout"
        };
        let note = json!({"task": task.name(), "what": what, "uid": uid});
        self.publish(task, &format!("removed/{uid}/{}", clock_time()), &note)?;
        let deleted = match self.read_if_free(task, is_due)? {
            Some(free) => self.client.delete_if_unchanged(&free),
            None => Ok(()),
        };
        self.take_back_notes_of_the_living(std::slice::from_ref(task))?;
        deleted
    }

    fn read_if_free(
        &self,
        task: &Task,
        is_due: &impl Fn(&Task) -> bool,
    ) -> Result<Option<Versioned>> {
        let read = || -> Result<(Option<Versioned>, Vec<Task>)> {
            let all = self.client.versioned_tasks()?;
            let is_it = |one: &&Versioned| {
                one.task.metadata.uid == task.metadata.uid
                    && !one.is_being_deleted
                    && is_due(&one.task)
            };
            let found = all.iter().find(is_it).cloned();
            Ok((found, all.into_iter().map(|one| one.task).collect()))
        };
        let (Some(before), all) = read()? else {
            return Ok(None);
        };
        let changes = self.client.changes()?;
        for made in before.task.artifacts() {
            let _ = self.pages.keep(&self.client, &before.task, made);
        }
        if !self.held_by(&before.task, &all, &changes).is_empty() {
            return Ok(None);
        }
        let (after, all) = read()?;
        Ok(after.filter(|after| {
            after.version == before.version && loss::may_go_with(&after.task, &all)
        }))
    }

    fn take_back_notes_of_the_living(&self, crew: &[Task]) -> Result<()> {
        let has_finished = crew.iter().any(|task| task.outcome().is_some());
        if !has_finished || self.looks.lock().has_checked_notes {
            return Ok(());
        }
        let noted = noted_removals(&self.client)?;
        if !noted.is_empty() {
            for one in self.client.versioned_tasks()? {
                let uid = &one.task.metadata.uid;
                if noted.contains(uid) && !one.is_being_deleted {
                    let note = json!({"task": clean(one.task.name()), "uid": uid, "stays": true});
                    self.publish(&one.task, &format!("stays/{uid}/{}", clock_time()), &note)?;
                }
            }
        }
        self.looks.lock().has_checked_notes = true;
        Ok(())
    }

    fn is_time_to_look_at(&self, task: &Task, now: u64) -> bool {
        let looks = self.looks.lock();
        let look = looks.again_at.get(&task.metadata.uid);
        look.is_none_or(|(heard, again_at)| *heard != last_heard(task) || now >= *again_at)
    }

    fn look_again_later(&self, task: &Task, now: u64) {
        let look = (last_heard(task), now.saturating_add(LOOK_AGAIN_AFTER));
        let uid = task.metadata.uid.clone();
        self.looks.lock().again_at.insert(uid, look);
    }

    pub(super) fn goes_in(&self, task: &Task, now: u64) -> Option<u64> {
        let after = self.pace().worker_goes_after()?;
        let since = home::removes_since(self.home()?)?;
        let from = last_heard(task).max(since);
        is_finished_and_asleep(task).then(|| from.saturating_add(after).saturating_sub(now))
    }

    fn home(&self) -> Option<&Path> {
        match &self.pace {
            Pacing::Fixed(_) => None,
            Pacing::KeptIn(home) => Some(home),
        }
    }
}
