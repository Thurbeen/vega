use std::io::{self, IsTerminal, Write};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};

use super::Msg;
use crate::text::{clean, cut};

const READ_SLICE: Duration = Duration::from_millis(50);
const LINE_ENDS_AFTER: Duration = Duration::from_millis(40);
const LEND_WAIT: Duration = Duration::from_millis(500);
const PASTES_MARKED: &str = "\x1b[?2004h";
const PLAIN_SCREEN: &str = "\x1b[?1049l\x1b[?2004l\x1b[?1004l\x1b[?1000l\x1b[?25h\x1b[0m";

#[derive(Debug, Default)]
struct Reading {
    lent: bool,
    parked: bool,
}

#[derive(Debug, Clone, Default)]
struct Keyboard(Arc<(Mutex<Reading>, Condvar)>);

impl Keyboard {
    fn state(&self) -> MutexGuard<'_, Reading> {
        self.0.0.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn wait<'a>(&self, state: MutexGuard<'a, Reading>) -> MutexGuard<'a, Reading> {
        let waited = self.0.1.wait_timeout(state, READ_SLICE);
        waited.unwrap_or_else(|held| held.into_inner()).0
    }

    fn park_while_lent(&self) {
        let mut state = self.state();
        while state.lent {
            state.parked = true;
            self.0.1.notify_all();
            state = self.wait(state);
        }
        state.parked = false;
    }

    fn lend(&self) {
        let deadline = Instant::now() + LEND_WAIT;
        let mut state = self.state();
        state.lent = true;
        while !state.parked && Instant::now() < deadline {
            state = self.wait(state);
        }
    }

    fn take_back(&self) {
        self.state().lent = false;
        self.0.1.notify_all();
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Heard {
    Nothing,
    Line(String),
    Stop,
}

#[derive(Debug, Default)]
pub(super) struct Line {
    text: String,
    ended_at: Option<Instant>,
}

impl Line {
    fn more(&mut self, text: &str) {
        if self.ended_at.take().is_some() {
            self.text.push('\n');
        }
        self.text.push_str(text);
    }

    pub(super) fn take(&mut self, event: Event, now: Instant) -> Heard {
        let key = match event {
            Event::Paste(text) => {
                self.more(&text.replace("\r\n", "\n").replace('\r', "\n"));
                return Heard::Nothing;
            }
            Event::Key(key) if key.kind != KeyEventKind::Release => key,
            _ => return Heard::Nothing,
        };
        let KeyEvent {
            code, modifiers, ..
        } = key;
        match code {
            KeyCode::Char('c') if modifiers == KeyModifiers::CONTROL => return Heard::Stop,
            KeyCode::Char(c) if (modifiers - KeyModifiers::SHIFT).is_empty() => {
                self.more(c.encode_utf8(&mut [0; 4]));
            }
            KeyCode::Tab => self.more("\t"),
            KeyCode::Backspace => drop(self.text.pop()),
            KeyCode::Enter if self.ended_at.is_some() => {
                self.more("");
                self.ended_at = Some(now);
            }
            KeyCode::Enter => self.ended_at = Some(now),
            _ => {}
        }
        Heard::Nothing
    }

    pub(super) fn quiet(&mut self, now: Instant) -> Heard {
        let over = |at: Instant| now.saturating_duration_since(at) >= LINE_ENDS_AFTER;
        if !self.ended_at.is_some_and(over) {
            return Heard::Nothing;
        }
        self.ended_at = None;
        Heard::Line(std::mem::take(&mut self.text))
    }
}

#[derive(Debug)]
pub(super) struct Terminal {
    keyboard: Option<Keyboard>,
}

impl Terminal {
    pub(super) fn open(msgs: Sender<Msg>) -> Self {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() || take().is_err() {
            return Self { keyboard: None };
        }
        let keyboard = Keyboard::default();
        let read_by = keyboard.clone();
        thread::spawn(move || read(&read_by, &msgs));
        Self {
            keyboard: Some(keyboard),
        }
    }

    pub(super) fn lend<T>(&self, visit: impl FnOnce() -> T) -> Option<T> {
        let keyboard = self.keyboard.as_ref()?;
        keyboard.lend();
        let visited = visit();
        let _ = write!(io::stdout(), "{PLAIN_SCREEN}\r\n");
        let _ = disable_raw_mode();
        let _ = take();
        keyboard.take_back();
        Some(visited)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if self.keyboard.is_some() {
            let _ = write!(io::stdout(), "{PLAIN_SCREEN}");
            let _ = io::stdout().flush();
            let _ = disable_raw_mode();
        }
    }
}

pub(super) fn note(text: &str) {
    let _ = write!(io::stdout(), "{text}\r\n");
    let _ = io::stdout().flush();
}

fn take() -> io::Result<()> {
    enable_raw_mode()?;
    #[cfg(unix)]
    start_lines_at_the_left();
    write!(io::stdout(), "{PASTES_MARKED}")?;
    io::stdout().flush()
}

#[cfg(unix)]
fn start_lines_at_the_left() {
    use rustix::termios::{OptionalActions, OutputModes, tcgetattr, tcsetattr};
    let stdin = io::stdin();
    if let Ok(mut modes) = tcgetattr(&stdin) {
        modes.output_modes |= OutputModes::OPOST | OutputModes::ONLCR;
        let _ = tcsetattr(&stdin, OptionalActions::Now, &modes);
    }
}

fn read(keyboard: &Keyboard, msgs: &Sender<Msg>) {
    let mut line = Line::default();
    loop {
        keyboard.park_while_lent();
        let heard = match event::poll(READ_SLICE) {
            Ok(true) => event::read().map(|event| line.take(event, Instant::now())),
            Ok(false) => Ok(line.quiet(Instant::now())),
            Err(why) => Err(why),
        };
        let msg = match heard {
            Ok(Heard::Nothing) => continue,
            Ok(Heard::Line(text)) if text.trim().is_empty() => continue,
            Ok(Heard::Line(text)) => {
                note(&format!("Taken: {}", cut(&clean(&text), 60)));
                Msg::Typed(text)
            }
            Ok(Heard::Stop) => Msg::Stop,
            Err(why) => {
                let why = format!("VEGA can no longer read its terminal: {why}");
                let _ = msgs.send(Msg::Trouble(why));
                return;
            }
        };
        if msgs.send(msg).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn a_brief_is_one_message_whether_it_comes_as_a_paste_or_as_keys() {
        let now = Instant::now();
        let later = now + LINE_ENDS_AFTER;
        let mut line = Line::default();
        line.take(Event::Paste("one\r\rtwo".to_owned()), now);
        line.take(key(KeyCode::Enter), now);
        assert_eq!(line.quiet(now), Heard::Nothing);
        assert_eq!(line.quiet(later), Heard::Line("one\n\ntwo".to_owned()));

        for c in "one\n\ntwo\n".chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                c => KeyCode::Char(c),
            };
            assert_eq!(line.take(key(code), now), Heard::Nothing);
        }
        assert_eq!(line.quiet(later), Heard::Line("one\n\ntwo".to_owned()));
        assert_eq!(line.quiet(later), Heard::Nothing);
    }
}
