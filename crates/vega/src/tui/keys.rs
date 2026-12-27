use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::ask::Step;
use super::input::Input;
use super::paint::cut;
use super::{Model, Screen, Signal, Who};
use crate::core::{Answer, Verdict};
use crate::fleet::Role;
use crate::text::{clean, clean_lines};

pub(super) fn chord(key: &KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(letter)
}

pub(super) fn alt(key: &KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::ALT)
        && !key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&letter))
}

pub(super) fn typed(key: &KeyEvent) -> Option<char> {
    let held = KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER;
    match key.code {
        KeyCode::Char(c) if !key.modifiers.intersects(held) => Some(c),
        _ => None,
    }
}

fn written(key: &KeyEvent) -> Option<char> {
    let alt_gr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    match key.code {
        KeyCode::Char(c) if key.modifiers.contains(alt_gr) => Some(c),
        _ => typed(key),
    }
}

fn breaks_line(key: &KeyEvent) -> bool {
    let held = KeyModifiers::SHIFT | KeyModifiers::ALT;
    key.code == KeyCode::Enter && key.modifiers.intersects(held)
}

fn ends_line(key: &KeyEvent, input: &Input) -> bool {
    key.code == KeyCode::Enter && input.ends_in_backslash()
}

impl Model {
    pub(super) fn on_key(&mut self, key: KeyEvent, now: Instant) {
        if chord(&key, 'c') {
            self.clear_or_quit();
            return;
        }
        if self.help {
            self.close_help(now);
            return;
        }
        if alt(&key, 'm') {
            self.unsee(now);
            self.toggle_mouse();
            return;
        }
        if alt(&key, 'h') && matches!(self.screen, Screen::Main | Screen::Plan) {
            self.open_help(now);
            return;
        }
        let paused = self.paused(now);
        match self.screen {
            Screen::Splash => self.leave_splash(),
            Screen::Setup => self.setup_key(key, now, paused),
            Screen::Plan => self.plan_key(key, now, paused),
            Screen::Main if self.perms.is_empty() => self.main_key(key, now),
            Screen::Main => {
                self.approval_key(key, now, paused);
                if self.perms.is_empty() {
                    self.card_closed = Some(now);
                }
            }
        }
    }

    pub(super) fn paused(&mut self, now: Instant) -> bool {
        let paused = now.saturating_duration_since(self.quiet_since) >= self.cfg.guard;
        self.quiet_since = self.quiet_since.max(now);
        paused
    }

    pub(super) fn waited(&self, pressed: Instant, now: Instant) -> bool {
        now.saturating_duration_since(pressed) >= self.cfg.guard
    }

    pub(super) fn on_resize(&mut self, w: u16, h: u16) {
        (self.w, self.h) = (usize::from(w), usize::from(h));
        self.forget_shown();
    }

    fn forget_shown(&mut self) {
        (self.shown, self.allowing) = (None, None);
        self.setup.redrawn();
        if let Some(viewer) = &mut self.viewer {
            viewer.redrawn();
        }
    }

    pub(super) fn unsee(&mut self, now: Instant) {
        self.paused(now);
        self.forget_shown();
    }

    pub(super) fn open_help(&mut self, now: Instant) {
        self.unsee(now);
        self.help = true;
    }

    pub(super) fn close_help(&mut self, now: Instant) {
        self.unsee(now);
        self.help = false;
    }

    pub(super) fn on_paste(&mut self, text: &str, now: Instant) {
        self.quiet_since = self.quiet_since.max(now);
        if self.help {
            self.close_help(now);
            return;
        }
        match self.screen {
            Screen::Splash => return,
            Screen::Setup => return self.setup_paste(text),
            Screen::Plan => return self.plan_paste(text),
            Screen::Main => {}
        }
        if let Some(form) = self.perms.front_mut().and_then(|asked| asked.form.as_mut()) {
            if form.typing() {
                form.type_text(text);
            }
            return;
        }
        if !self.perms.is_empty() {
            self.hint = self.allowing.take().is_some();
            return;
        }
        if self.side_focus {
            return;
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.change_input(|input| input.insert(&text));
    }

    fn approval_key(&mut self, key: KeyEvent, now: Instant, paused: bool) {
        if self.perms.front().is_some_and(|asked| asked.form.is_some()) {
            return self.question_key(key, now, paused);
        }
        let verdict = match (typed(&key), key.code) {
            (Some('y'), _) => Some(Verdict::Once),
            (Some('a'), _) if self.always_offered() => Some(Verdict::Always),
            (Some('n'), _) | (_, KeyCode::Esc) => Some(Verdict::Deny),
            _ => None,
        };
        let seen = self.shown.is_some_and(|shown| shown <= now);
        let settled = seen && paused;
        let cancelled = self.allowing.take().is_some();
        let (Some(verdict), true, false) = (verdict, settled, cancelled) else {
            self.hint = true;
            return;
        };
        self.hint = false;
        if verdict == Verdict::Deny {
            self.decide(verdict);
        } else if self.request_shown_whole() {
            self.allowing = Some((verdict, now));
        }
    }

    fn always_offered(&self) -> bool {
        self.perms
            .front()
            .is_some_and(|asked| asked.always.is_some())
    }

    fn question_key(&mut self, key: KeyEvent, now: Instant, paused: bool) {
        let seen = self.shown.is_some_and(|shown| shown <= now);
        let Some(form) = self.perms.front_mut().and_then(|asked| asked.form.as_mut()) else {
            return;
        };
        let counts = seen && (paused || form.engaged());
        let step = match key.code {
            _ if !counts => {
                form.wait();
                Step::Stay
            }
            _ if let (true, Some(c)) = (form.typing(), written(&key)) => {
                form.type_text(&c.to_string());
                Step::Stay
            }
            _ if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty() => Step::Stay,
            KeyCode::Enter | KeyCode::Esc if !paused => {
                form.wait();
                Step::Stay
            }
            KeyCode::Backspace if form.typing() => {
                form.backspace();
                Step::Stay
            }
            KeyCode::Esc if form.typing() => {
                form.stop_typing();
                Step::Stay
            }
            KeyCode::Up | KeyCode::Down if form.typing() => {
                form.unknown();
                Step::Stay
            }
            KeyCode::Up => {
                form.step(-1);
                Step::Stay
            }
            KeyCode::Down => {
                form.step(1);
                Step::Stay
            }
            KeyCode::Char(' ') => {
                form.tick();
                Step::Stay
            }
            KeyCode::Char(c) if c.is_ascii_digit() => {
                form.digit(c.to_digit(10).map_or(0, |n| n as usize));
                Step::Stay
            }
            KeyCode::Enter => form.confirm(),
            KeyCode::Esc => Step::Declined,
            _ => {
                form.unknown();
                Step::Stay
            }
        };
        match step {
            Step::Stay => {}
            Step::Next => self.unsee(now),
            Step::Answered(answers) => self.answer(Some(answers)),
            Step::Declined => self.answer(None),
        }
    }

    fn answer(&mut self, answers: Option<Vec<Answer>>) {
        let Some(agent) = &mut self.agent else {
            self.drop_requests();
            return;
        };
        let Some(form) = self.perms.front().and_then(|asked| asked.form.as_ref()) else {
            return;
        };
        let (who, record) = match &answers {
            Some(_) => (Who::Answer, form.record()),
            None => (Who::Note, form.declined()),
        };
        let id = self
            .perms
            .pop_front()
            .map(|asked| asked.id)
            .unwrap_or_default();
        let sent = agent.answer(&id, answers);
        self.next_request();
        if let Err(why) = sent {
            self.say(Who::Error, &why.to_string());
            return;
        }
        self.say(who, &record);
    }

    pub(super) fn settle_allow(&mut self, now: Instant) {
        let Some((verdict, pressed)) = self.allowing else {
            return;
        };
        if self.screen != Screen::Main {
            self.allowing = None;
            return;
        }
        if !self.waited(pressed, now) {
            return;
        }
        self.dirty = true;
        if self.request_shown_whole() {
            self.decide(verdict);
        } else {
            self.allowing = None;
        }
    }

    pub(super) fn withdraw(&mut self, id: &str) {
        let shown = self.perms.front().is_some_and(|asked| asked.id == id);
        self.perms.retain(|asked| asked.id != id);
        if shown {
            self.next_request();
        }
        if self.perms.is_empty() {
            self.signal(if self.busy {
                Signal::Working
            } else {
                Signal::Idle
            });
        }
    }

    pub(super) fn drop_requests(&mut self) {
        self.perms.clear();
        self.next_request();
    }

    fn next_request(&mut self) {
        (self.shown, self.allowing, self.hint) = (None, None, false);
        if self.perms.is_empty() && self.screen == Screen::Main && !self.ready() {
            self.begin_first_run();
        }
    }

    fn decide(&mut self, verdict: Verdict) {
        let Some(agent) = &mut self.agent else {
            self.drop_requests();
            return;
        };
        let Some(asked) = self.perms.pop_front() else {
            return;
        };
        let decided = agent.decide(&asked.id, verdict);
        self.next_request();
        if let Err(why) = decided {
            self.say(Who::Error, &why.to_string());
            return;
        }
        let tool = clean(&asked.tool);
        let verdict = match verdict {
            Verdict::Once => format!("You allowed {tool} once"),
            Verdict::Always => format!("You allowed {tool} always"),
            Verdict::Deny => format!("You denied {tool}"),
        };
        let what = clean_lines(&asked.detail);
        let text = match what.lines().map(str::trim).find(|line| !line.is_empty()) {
            Some(line) => format!("{verdict}: {}", cut(line, 120)),
            None => verdict,
        };
        self.say(Who::Note, &text);
    }

    fn main_key(&mut self, key: KeyEvent, now: Instant) {
        match key.code {
            KeyCode::Tab => {
                if !self.board.needs.is_empty() {
                    self.side_focus = !self.side_focus;
                }
            }
            _ if alt(&key, 'n') => self.open_need(self.side_idx),
            _ if chord(&key, 'o') => self.open_real(),
            _ if alt(&key, 'r') => self.open_own_screen(),
            KeyCode::PageUp if key.modifiers == KeyModifiers::ALT => self.scroll_by(true, 5),
            KeyCode::PageDown if key.modifiers == KeyModifiers::ALT => self.scroll_by(false, 5),
            _ if typed(&key) == Some('?') && self.side_focus => self.open_help(now),
            _ if self.side_focus => self.side_key(key),
            KeyCode::Esc if self.busy => {
                if self.card_closed.is_none_or(|at| self.waited(at, now)) {
                    self.stop_turn();
                }
            }
            _ if breaks_line(&key) => self.change_input(Input::break_line),
            _ if ends_line(&key, &self.input) => {
                self.change_input(|input| {
                    input.backspace();
                    input.break_line();
                });
            }
            KeyCode::Enter => self.send_typed(),
            KeyCode::Up => {
                if !self.input.up() {
                    self.recall_older();
                }
            }
            KeyCode::Down => {
                if !self.input.down() {
                    self.recall_newer();
                }
            }
            _ => self.edit(key),
        }
    }

    fn clear_or_quit(&mut self) {
        let typing = self.screen == Screen::Main && self.perms.is_empty() && !self.help;
        if typing && !self.input.is_empty() {
            self.input.clear();
            self.recalled = None;
        } else {
            self.quit();
        }
    }

    pub(super) fn stop_turn(&mut self) {
        let Some(agent) = &mut self.agent else {
            return;
        };
        match agent.interrupt() {
            Ok(()) => self.stopping = true,
            Err(why) => self.say(Who::Error, &why.to_string()),
        }
    }

    fn sent(&self) -> Vec<String> {
        self.log
            .iter()
            .filter(|e| e.who == Who::You)
            .map(|e| e.text.clone())
            .collect()
    }

    fn recall_older(&mut self) {
        let sent = self.sent();
        let Some(last) = sent.len().checked_sub(1) else {
            return;
        };
        let at = match self.recalled {
            None => {
                self.draft = self.input.value();
                last
            }
            Some(at) => at.saturating_sub(1),
        };
        self.recalled = Some(at);
        self.input.set(&sent[at]);
    }

    fn recall_newer(&mut self) {
        let Some(at) = self.recalled else {
            return;
        };
        let sent = self.sent();
        if at + 1 < sent.len() {
            self.recalled = Some(at + 1);
            self.input.set(&sent[at + 1]);
        } else {
            self.recalled = None;
            let draft = std::mem::take(&mut self.draft);
            self.input.set(&draft);
        }
    }

    fn side_key(&mut self, key: KeyEvent) {
        let last = self.board.needs.len().saturating_sub(1);
        match (key.code, typed(&key)) {
            (KeyCode::Up, _) | (_, Some('k')) => self.side_idx = self.side_idx.saturating_sub(1),
            (KeyCode::Down, _) | (_, Some('j')) => self.side_idx = (self.side_idx + 1).min(last),
            (KeyCode::Enter, _) => self.open_need(self.side_idx),
            (KeyCode::Esc, _) => self.side_focus = false,
            _ => {}
        }
    }

    fn send_typed(&mut self) {
        let text = self.input.value().trim().to_owned();
        if self.agent.is_none() && self.role == Some(Role::Reader) && !text.is_empty() {
            self.say(
                Who::Note,
                "This window only reads Fleet. ctrl+o opens the real VEGA, where you can talk.",
            );
            self.input.clear();
            return;
        }
        if self.agent.is_none() && self.down && !text.is_empty() {
            self.say(
                Who::Note,
                "No agent is running here, so nothing was sent. Start VEGA again to talk.",
            );
            return;
        }
        if text.is_empty() || self.busy || self.agent.is_none() {
            return;
        }
        self.input.clear();
        self.recalled = None;
        self.say(Who::You, &text);
        self.turn(&text, &text, None);
    }

    fn edit(&mut self, key: KeyEvent) {
        self.change_input(|input| edit(input, &key));
    }

    fn change_input(&mut self, change: impl FnOnce(&mut Input)) {
        let before = self.input.value();
        change(&mut self.input);
        if self.input.value() != before {
            self.recalled = None;
        }
    }
}

pub(super) fn edit(input: &mut Input, key: &KeyEvent) {
    let by_word = key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    match key.code {
        KeyCode::Backspace if by_word => input.cut_word(),
        KeyCode::Delete if by_word => input.cut_word_after(),
        KeyCode::Left if by_word => input.word_left(),
        KeyCode::Right if by_word => input.word_right(),
        KeyCode::Backspace => input.backspace(),
        KeyCode::Delete => input.delete(),
        KeyCode::Left => input.left(),
        KeyCode::Right => input.right(),
        KeyCode::Home => input.home(),
        KeyCode::End => input.end(),
        _ if chord(key, 'a') => input.home(),
        _ if chord(key, 'e') => input.end(),
        _ if chord(key, 'u') => input.cut_before(),
        _ if chord(key, 'w') => input.cut_word(),
        _ if alt(key, 'b') => input.word_left(),
        _ if alt(key, 'f') => input.word_right(),
        _ if alt(key, 'd') => input.cut_word_after(),
        _ => {
            if let Some(c) = written(key) {
                input.insert(c.encode_utf8(&mut [0; 4]));
            }
        }
    }
}
