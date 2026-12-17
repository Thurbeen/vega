use super::paint::cut;
use super::{Effect, Loaded, Model, Screen, Who};
use crate::first_light;
use crate::fleet::{Role, Task};
use crate::text::clean;

fn signature(task: &Task) -> String {
    format!(
        "{}|{}|{}",
        task.state(),
        task.status.declared.len(),
        task.status.answered.len()
    )
}

fn describe(task: &Task, before: Option<&String>) -> String {
    let (name, state) = (clean(task.name()), clean(&task.state()));
    if let Some(result) = &task.status.result {
        return format!("{name} finished: {state}. {}", clean(&result.summary));
    }
    if let Some(question) = task.open_questions().first() {
        return match task.artifact(&question.id) {
            Some(artifact) => {
                let label = if artifact.label.is_empty() {
                    "plan".to_owned()
                } else {
                    clean(&artifact.label)
                };
                format!(
                    "{name} asks about its {label} “{}”: ctrl+p opens it.",
                    clean(&artifact.title)
                )
            }
            None => format!("{name} asks: {}", cut(&clean(&question.text), 120)),
        };
    }
    if before.is_none() {
        return format!("{name} started ({state}).");
    }
    format!("{name} is now {state}.")
}

impl Model {
    pub(super) fn load_board(&mut self) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.out.push(Effect::LoadBoard);
    }

    pub(super) fn remember(&mut self) {
        if !self.loaded {
            return;
        }
        self.cfg.home.state.seen = self
            .board
            .workers
            .iter()
            .map(|task| (task.name().to_owned(), signature(task)))
            .collect();
    }

    fn resume_first_task(&mut self) {
        let waits = |task: &Task| task.name() == first_light::NAME && task.status.result.is_none();
        let ours = self.role == Some(Role::Scratch) && self.cfg.home.state.setup_done;
        if ours && !self.first_playing && self.board.workers.iter().any(waits) {
            self.first_playing = true;
            self.out.push(Effect::FirstTask {
                again: true,
                pace: self.cfg.pace,
            });
        }
    }

    pub(super) fn on_board(&mut self, loaded: Result<Loaded, String>) {
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(why) => {
                self.fleet_err = clean(&why);
                return;
            }
        };
        self.fleet_err.clear();
        let first = !self.loaded;
        let seen = &self.cfg.home.state.seen;
        let mut changes = Vec::new();
        let mut asks = false;
        for task in &loaded.board.workers {
            let before = seen.get(task.name());
            if before != Some(&signature(task)) {
                changes.push(describe(task, before));
                asks = asks || task.state() == "asks";
            }
        }
        (self.board, self.tasks, self.loaded) = (loaded.board, loaded.tasks, true);
        self.resume_first_task();
        self.side_idx = self.side_idx.min(self.board.needs.len().saturating_sub(1));
        if self.board.needs.is_empty() {
            self.side_focus = false;
        }
        let changed = !changes.is_empty();
        if first && !self.fresh {
            self.away = changes;
            if self.screen == Screen::Main {
                self.announce_away();
            }
        } else {
            for change in changes {
                self.say(Who::Note, &change);
            }
            if asks && self.cfg.home.profile.sound && !self.cfg.quiet {
                self.out.push(Effect::Bell);
            }
        }
        self.remember();
        if changed {
            let _ = self.cfg.home.save();
        }
    }

    pub(super) fn announce_away(&mut self) {
        if self.cfg.home.state.opened > 0 && !self.away.is_empty() {
            let text = format!("While you were away:\n{}", self.away.join("\n"));
            self.say(Who::Note, &text);
        }
        self.away.clear();
        self.cfg.home.state.opened += 1;
    }
}
