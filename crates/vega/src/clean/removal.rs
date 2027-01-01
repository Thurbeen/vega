use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::json;

use super::{
    Ask, Cleaner, DAY, Loss, MINUTE, Order, Pace, Pacing, held, is_finished_and_asleep, last_heard,
    loss, noted_removals, now as clock_time, output,
};
use crate::fleet::{Result, Task, Versioned};
use crate::home;
use crate::text::clean;

const LOOK_AGAIN_AFTER: u64 = 60 * MINUTE;

#[derive(Debug, Default)]
struct Seen {
    again_at: BTreeMap<String, (u64, u64)>,
    has_checked_notes: bool,
    asks: BTreeMap<String, Ask>,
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
            self.looks.lock().asks.clear();
            home::forget_the_start_of_removals(home)?;
            return Ok(());
        };
        if !crew.iter().any(is_finished_and_asleep) {
            self.looks.lock().asks.clear();
            return Ok(());
        }
        let Some(since) = home::removes_since(home) else {
            self.looks.lock().asks.clear();
            if self.client.why_no_worker_goes()?.is_none() {
                home::start_removals(home, now)?;
            }
            return Ok(());
        };
        let is_due = |task: &Task| self.is_due(task, (after, since), now);
        let may_be_asked: BTreeSet<&str> = crew
            .iter()
            .filter(|task| is_due(task))
            .map(|task| task.metadata.uid.as_str())
            .collect();
        let is_still_due = |uid: &String, _: &mut Ask| may_be_asked.contains(uid.as_str());
        self.looks.lock().asks.retain(is_still_due);
        let due: Vec<&Task> = crew
            .iter()
            .filter(|task| is_due(task) && self.is_time_to_look_at(task, now))
            .collect();
        if due.is_empty() || self.client.why_no_worker_goes()?.is_some() {
            return Ok(());
        }
        let mut first_failure = Ok(());
        for task in due {
            first_failure = first_failure.and(self.remove(task, now, &is_due, None));
        }
        first_failure
    }

    fn is_due(&self, task: &Task, (after, since): (u64, u64), now: u64) -> bool {
        let waited = now >= last_heard(task).max(since).saturating_add(after);
        let is_as_asked = self.pace().worker_goes_after() == Some(after)
            && self.home().and_then(home::removes_since) == Some(since);
        waited && is_finished_and_asleep(task) && is_as_asked
    }

    pub fn asks(&self) -> Vec<Ask> {
        let mut asks: Vec<Ask> = self.looks.lock().asks.values().cloned().collect();
        asks.sort_by(|one, other| one.task.cmp(&other.task));
        asks
    }

    pub fn answer(&self, order: &Order, now: u64) -> Result<()> {
        let (Order::Keep(asks) | Order::Remove(asks)) = order;
        for ask in asks {
            self.looks.lock().asks.remove(&ask.uid);
        }
        let Some(home) = self.home() else {
            return Ok(());
        };
        let all = self.client.tasks()?;
        if matches!(order, Order::Keep(_)) {
            let mut kept = home::kept_workers(home);
            kept.retain(|uid, _| all.iter().any(|task| task.metadata.uid == *uid));
            kept.extend(asks.iter().map(|ask| (ask.uid.clone(), ask.print.clone())));
            return Ok(home::keep_workers(home, &kept)?);
        }
        let clock = self
            .pace()
            .worker_goes_after()
            .zip(home::removes_since(home));
        let Some(clock) = clock else {
            return Ok(());
        };
        if self.client.why_no_worker_goes()?.is_some() {
            return Ok(());
        }
        let is_due = |task: &Task| self.is_due(task, clock, now);
        let crew = self.crew()?;
        let mut first_failure = Ok(());
        for ask in asks {
            if let Some(task) = crew.iter().find(|task| task.metadata.uid == ask.uid) {
                let removed = self.remove(task, now, &is_due, Some(&ask.print));
                first_failure = first_failure.and(removed);
            }
        }
        first_failure
    }

    fn remove(
        &self,
        task: &Task,
        now: u64,
        is_due: &impl Fn(&Task) -> bool,
        given_up: Option<&str>,
    ) -> Result<()> {
        self.look_again_later(task, now);
        if self.read_if_free(task, is_due, given_up)?.is_none() {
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
        let deleted = match self.read_if_free(task, is_due, given_up)? {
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
        given_up: Option<&str>,
    ) -> Result<Option<Versioned>> {
        self.looks.lock().asks.remove(&task.metadata.uid);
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
        let held = self.held_by(&before.task, &all, &changes);
        let lost = held::what_a_person_may_give_up(&held);
        let is_given_up = lost
            .as_ref()
            .is_some_and(|(_, print)| given_up == Some(print));
        if !held.is_empty() && !is_given_up {
            if let Some((lines, print)) = lost {
                self.ask_about(task, lines, print);
            }
            return Ok(None);
        }
        let (after, all) = read()?;
        Ok(after.filter(|after| {
            after.version == before.version && loss::may_go_with(&after.task, &all)
        }))
    }

    fn ask_about(&self, task: &Task, lines: Vec<(Loss, String)>, print: String) {
        let uid = task.metadata.uid.clone();
        let kept = self.home().map(home::kept_workers).unwrap_or_default();
        if kept.get(&uid) != Some(&print) {
            let ask = Ask {
                uid: uid.clone(),
                task: clean(task.name()),
                lines,
                print,
            };
            self.looks.lock().asks.insert(uid, ask);
        }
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
