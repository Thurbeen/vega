use std::collections::BTreeSet;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent};

use super::checks::{Check, Found, Gap};
use super::input::Input;
use super::keys::{edit, typed};
use super::{Effect, Model, Screen, Who};
use crate::core::Programs;
use crate::first_light;
use crate::text::clean;

const NO_FIX: &str = "VEGA does not run that for you. Press s to go on.";
const DEFAULT_NAME: &str = "Slayer";
const DONE: &str = "Setup is done. Everything you chose can change later with `vega setup`. Colours are your terminal's own.";
const NOT_WHOLE: &str = "Setup is done, but VEGA still lacks what is listed below. Run each fix, then `vega setup` to check again. Colours are your terminal's own.";
const ASKED: &str = "VEGA waits for your answer to the card below. Setup starts after that.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Checks,
    Profile,
    First,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ask {
    Name,
    Voice,
    Agent,
    Limits,
    Sound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Choice {
    pub value: String,
    pub label: String,
    pub hint: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Step {
    pub ask: Ask,
    pub title: &'static str,
    pub choices: Vec<Choice>,
}

#[derive(Debug)]
pub(super) struct Setup {
    pub phase: Phase,
    pub found: Option<Found>,
    pub idx: Option<usize>,
    pub skipped: BTreeSet<Gap>,
    pub tried: BTreeSet<Gap>,
    pub busy: bool,
    pub note: String,
    pub step: usize,
    pub pick: usize,
    pub text: Input,
    pub shown: Option<Instant>,
    pub armed: Option<(KeyEvent, Instant)>,
    pub hint: bool,
}

fn choice(value: &str, label: &str, hint: &'static str) -> Choice {
    Choice {
        value: value.to_owned(),
        label: label.to_owned(),
        hint,
    }
}

impl Setup {
    pub fn new(step: usize) -> Self {
        Self {
            phase: Phase::Checks,
            found: None,
            idx: None,
            skipped: BTreeSet::new(),
            tried: BTreeSet::new(),
            busy: false,
            note: String::new(),
            step,
            pick: 0,
            text: Input::new("❯ ", "", 40),
            shown: None,
            armed: None,
            hint: false,
        }
    }

    pub fn drawn(&mut self, now: Instant) -> bool {
        let unseen = self.shown.is_none() && !self.busy;
        if unseen {
            self.shown = Some(now);
        }
        unseen
    }

    pub fn redrawn(&mut self) {
        (self.shown, self.armed) = (None, None);
    }

    pub fn missing(&self) -> Vec<&Check> {
        let checks = self.found.iter().flat_map(|found| &found.checks);
        checks.filter(|check| !check.ok).collect()
    }

    fn acts(&self, key: &KeyEvent) -> bool {
        let answers = matches!(typed(key), Some('y' | 's' | 'n' | 'r'));
        key.code == KeyCode::Enter || self.phase != Phase::Profile && answers
    }

    pub fn found(&self) -> Option<&Found> {
        self.found.as_ref()
    }

    pub fn open(&self) -> Option<&Check> {
        self.found.as_ref()?.checks.get(self.idx?)
    }

    pub fn steps(&self) -> Vec<Step> {
        let mut agents: Vec<Choice> = self
            .found
            .iter()
            .flat_map(|found| &found.agents)
            .map(|name| {
                choice(
                    name,
                    name,
                    "found on this machine; signs in with its own command",
                )
            })
            .collect();
        agents.push(choice(
            "stand-in",
            "stand-in",
            "a scripted reply with no model, for trying the screen",
        ));
        let step = |ask, title, choices| Step {
            ask,
            title,
            choices,
        };
        vec![
            step(Ask::Name, "What should VEGA call you?", Vec::new()),
            step(
                Ask::Voice,
                "How should VEGA speak?",
                vec![
                    choice("plain", "Plain", "exact and short"),
                    choice(
                        "doom",
                        "Doom's lexicon",
                        "a little colour around a fact, never in place of one",
                    ),
                ],
            ),
            step(Ask::Agent, "Which agent thinks for VEGA?", agents),
            step(
                Ask::Limits,
                "What may workers do without asking?",
                vec![
                    choice(
                        "draft",
                        "Open draft pull requests only",
                        "you merge; recommended",
                    ),
                    choice(
                        "merge",
                        "Merge when checks pass",
                        "workers land their own changes",
                    ),
                ],
            ),
            step(
                Ask::Sound,
                "A sound when a worker needs you?",
                vec![
                    choice("off", "Silent", "the screen shows it"),
                    choice("on", "One terminal bell", "only for a new question or page"),
                ],
            ),
        ]
    }

    fn next_open(&self) -> Option<usize> {
        self.found
            .as_ref()?
            .checks
            .iter()
            .position(|check| !check.ok && !self.skipped.contains(&check.gap))
    }
}

impl Model {
    pub(super) fn programs(&self) -> Programs {
        Programs {
            named: self.cfg.programs.clone(),
            on_path: self.cfg.on_path,
            adapters: self.cfg.home.adapters(),
        }
    }

    fn run_checks(&mut self) {
        self.setup.busy = true;
        self.out.push(Effect::RunChecks {
            guessed: self.cfg.guessed,
            programs: self.programs(),
        });
    }

    pub(super) fn begin_first_run(&mut self) {
        if !self.perms.is_empty() {
            self.screen = Screen::Main;
            self.say(Who::Note, ASKED);
            return;
        }
        self.screen = Screen::Setup;
        self.setup = Setup::new(self.cfg.home.state.setup_step);
        self.run_checks();
    }

    pub(super) fn on_checks(&mut self, found: Found) {
        if self.screen != Screen::Setup {
            return;
        }
        self.setup.found = Some(found);
        self.setup.busy = false;
        self.setup.redrawn();
        self.setup.idx = self.setup.next_open();
    }

    pub(super) fn on_fixed(&mut self, done: Result<(), String>) {
        if self.screen != Screen::Setup {
            return;
        }
        match done {
            Ok(()) => {
                self.setup.note.clear();
                self.run_checks();
            }
            Err(why) => {
                self.setup.note = format!("That did not work: {}", clean(&why));
                self.setup.busy = false;
                self.setup.redrawn();
            }
        }
    }

    pub(super) fn setup_paste(&mut self, text: &str) {
        if self.setup.armed.take().is_some() {
            self.setup.hint = true;
        }
        let naming = self.setup.phase == Phase::Profile
            && self
                .setup
                .steps()
                .get(self.setup.step)
                .is_some_and(|step| step.ask == Ask::Name);
        if naming && !self.setup.busy {
            self.setup.text.insert(text);
        }
    }

    pub(super) fn setup_key(&mut self, key: KeyEvent, now: Instant, paused: bool) {
        if self.setup.busy {
            return;
        }
        let seen = self.setup.shown.is_some_and(|shown| shown <= now);
        let cancelled = self.setup.armed.take().is_some();
        if !self.setup.acts(&key) {
            self.setup.hint = false;
            self.setup_act(key);
        } else if seen && paused && !cancelled {
            (self.setup.armed, self.setup.hint) = (Some((key, now)), false);
        } else {
            self.setup.hint = true;
        }
    }

    pub(super) fn setup_tick(&mut self, now: Instant) {
        let Some((key, pressed)) = self.setup.armed else {
            return;
        };
        if !self.waited(pressed, now) {
            return;
        }
        self.setup.redrawn();
        self.dirty = true;
        self.setup_act(key);
    }

    fn setup_act(&mut self, key: KeyEvent) {
        match self.setup.phase {
            Phase::Checks => self.checks_key(key),
            Phase::Profile => self.profile_key(key),
            Phase::First => match (key.code, typed(&key)) {
                (KeyCode::Enter, _) => self.finish_setup(true),
                (_, Some('s' | 'n')) => self.finish_setup(false),
                _ => {}
            },
        }
    }

    fn checks_key(&mut self, key: KeyEvent) {
        if self.setup.found.is_none() {
            return;
        }
        let enter = key.code == KeyCode::Enter;
        let Some(open) = self.setup.open().cloned() else {
            if enter {
                self.setup.phase = Phase::Profile;
                self.enter_step();
            }
            return;
        };
        let offered = open.can_fix && !self.setup.tried.contains(&open.gap);
        match typed(&key) {
            Some('y') if !open.can_fix => self.setup.note = NO_FIX.to_owned(),
            Some('y') => self.fix(open.gap),
            _ if enter && offered => self.fix(open.gap),
            Some('s' | 'n') => self.skip(open.gap),
            _ if enter => self.skip(open.gap),
            Some('r') => self.run_checks(),
            _ => {}
        }
    }

    fn fix(&mut self, gap: Gap) {
        self.setup.busy = true;
        self.setup.tried.insert(gap);
        self.out.push(Effect::Fix {
            gap,
            guessed: self.cfg.guessed,
            harness: self.agent_name(),
            programs: self.programs(),
        });
    }

    fn skip(&mut self, gap: Gap) {
        self.setup.skipped.insert(gap);
        self.setup.note.clear();
        self.setup.idx = self.setup.next_open();
    }

    fn profile_key(&mut self, key: KeyEvent) {
        let steps = self.setup.steps();
        let Some(step) = steps.get(self.setup.step) else {
            self.setup.phase = Phase::First;
            return;
        };
        let last = step.choices.len().saturating_sub(1);
        match (key.code, typed(&key)) {
            (KeyCode::Enter, _) if step.ask == Ask::Name => {
                let name = clean(self.setup.text.value().trim());
                if !name.is_empty() {
                    self.cfg.home.profile.name = name;
                }
                self.next_step();
            }
            _ if step.ask == Ask::Name => edit(&mut self.setup.text, &key),
            (KeyCode::Up, _) | (_, Some('k')) => {
                self.setup.pick = self.setup.pick.saturating_sub(1);
            }
            (KeyCode::Down, _) | (_, Some('j')) => {
                self.setup.pick = (self.setup.pick + 1).min(last);
            }
            (KeyCode::Enter, _) => {
                if let Some(chosen) = step.choices.get(self.setup.pick) {
                    self.choose(step.ask, &chosen.value);
                }
                self.next_step();
            }
            _ => {}
        }
    }

    fn choose(&mut self, ask: Ask, value: &str) {
        let profile = &mut self.cfg.home.profile;
        match ask {
            Ask::Name => {}
            Ask::Voice => profile.voice = value.to_owned(),
            Ask::Agent => profile.agent = value.to_owned(),
            Ask::Limits => profile.limits = value.to_owned(),
            Ask::Sound => profile.sound = value == "on",
        }
    }

    fn chosen(&self, ask: Ask) -> &str {
        let profile = &self.cfg.home.profile;
        match ask {
            Ask::Name => "",
            Ask::Voice => &profile.voice,
            Ask::Agent => &profile.agent,
            Ask::Limits => &profile.limits,
            Ask::Sound if profile.sound => "on",
            Ask::Sound => "off",
        }
    }

    fn enter_step(&mut self) {
        let steps = self.setup.steps();
        let Some(step) = steps.get(self.setup.step) else {
            self.setup.phase = Phase::First;
            return;
        };
        let kept = self.chosen(step.ask);
        self.setup.pick = step
            .choices
            .iter()
            .position(|choice| choice.value == kept)
            .unwrap_or(0);
        if step.ask == Ask::Name {
            if self.cfg.home.profile.name.is_empty() {
                self.cfg.home.profile.name = DEFAULT_NAME.to_owned();
            }
            self.setup.text.clear();
            self.setup.text.ask(&self.cfg.home.profile.name);
        }
    }

    fn next_step(&mut self) {
        self.setup.step += 1;
        self.cfg.home.state.setup_step = self.setup.step;
        let _ = self.cfg.home.save();
        self.enter_step();
    }

    pub(super) fn first_task_runs(&self) -> bool {
        self.setup.found.as_ref().is_some_and(|found| found.scratch)
    }

    fn finish_setup(&mut self, first: bool) {
        let first = first && self.first_task_runs();
        self.cfg.home.state.setup_done = true;
        self.cfg.home.state.opened = 1;
        let _ = self.cfg.home.save();
        self.screen = Screen::Main;
        self.fresh = true;
        let missing: Vec<String> = self.setup.missing().into_iter().map(Check::lack).collect();
        self.say(Who::Note, if missing.is_empty() { DONE } else { NOT_WHOLE });
        for lack in missing {
            self.say(Who::Note, &lack);
        }
        self.load_board();
        self.start_agent();
        if first {
            let text = format!(
                "Your first Task, {}, is starting. When it asks, press alt+n.",
                first_light::NAME
            );
            self.say(Who::Note, &text);
            self.first_playing = true;
            self.out.push(Effect::FirstTask {
                again: false,
                pace: self.cfg.pace,
            });
        }
    }
}
