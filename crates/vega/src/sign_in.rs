use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::output_of;
use crate::terminal_window;

pub const COMMAND: &str = "claude auth login";
const PACE: Duration = Duration::from_millis(200);
const LOOK_AGAIN: Duration = Duration::from_secs(2);
const LOOK_AGAIN_UNASKED: Duration = Duration::from_secs(30);
const LOOK_CLOSELY_FOR: Duration = Duration::from_secs(600);
const STATUS_WAIT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Signing {
    #[default]
    No,
    Browser,
    Terminal,
    Failed,
}

#[derive(Debug, Default)]
pub struct SignIn {
    browser: Option<Child>,
}

impl SignIn {
    pub fn open_browser(&mut self, claude: &Path) -> Result<(), String> {
        self.end();
        let started = Command::new(claude)
            .args(COMMAND.split(' ').skip(1))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|why| format!("Claude Code could not be started: {why}"))?;
        self.browser = Some(started);
        Ok(())
    }

    pub fn open_terminal(&mut self) -> Result<(), String> {
        terminal_window::run_in_one(COMMAND)?;
        self.end();
        Ok(())
    }

    pub fn take_outcome(&mut self) -> Option<bool> {
        let ended = self.browser.as_mut()?.try_wait();
        let is_done = match ended {
            Ok(None) => return None,
            Ok(Some(status)) => status.success(),
            Err(_) => false,
        };
        self.browser = None;
        Some(is_done)
    }

    pub fn end(&mut self) {
        if let Some(mut browser) = self.browser.take() {
            let _ = browser.kill();
            let _ = browser.wait();
        }
    }
}

impl Drop for SignIn {
    fn drop(&mut self) {
        self.end();
    }
}

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Status {
    logged_in: bool,
    login_expires_at: Value,
}

impl Status {
    fn of(claude: &Path) -> Option<Self> {
        let said = output_of(Command::new(claude).args(["auth", "status"]), STATUS_WAIT)?;
        serde_json::from_str(&said).ok()
    }

    fn is_a_new_sign_in(&self, before: &Self) -> bool {
        self.logged_in && self != before
    }
}

#[derive(Debug, Default)]
struct Looks {
    before: Option<Status>,
}

impl Looks {
    fn shows_a_new_sign_in(&mut self, now: Option<Status>) -> bool {
        match (&self.before, now) {
            (Some(before), Some(now)) => now.is_a_new_sign_in(before),
            (None, now) => {
                self.before = now;
                false
            }
            (Some(_), None) => false,
        }
    }
}

fn wait_between_looks(since_the_press: Option<Duration>) -> Duration {
    match since_the_press {
        Some(since) if since < LOOK_CLOSELY_FOR => LOOK_AGAIN,
        _ => LOOK_AGAIN_UNASKED,
    }
}

#[derive(Debug, Default)]
struct Watch {
    id: u64,
    pressed: Option<Instant>,
    sign_in: SignIn,
}

#[derive(Debug, Clone, Default)]
pub struct SignInWatch(Arc<Mutex<Watch>>);

pub enum Seen {
    SignedIn,
    Failed,
}

impl SignInWatch {
    fn held(&self) -> MutexGuard<'_, Watch> {
        self.0.lock().unwrap_or_else(|held| held.into_inner())
    }

    pub fn end(&self) {
        let mut watch = self.held();
        watch.id += 1;
        watch.pressed = None;
        watch.sign_in.end();
    }

    pub fn open(&self, how: Signing, claude: &Path) -> Result<(), String> {
        let mut watch = self.held();
        match how {
            Signing::Terminal => watch.sign_in.open_terminal()?,
            _ if watch.sign_in.browser.is_some() => {}
            _ => watch.sign_in.open_browser(claude)?,
        }
        watch.pressed = Some(Instant::now());
        Ok(())
    }

    pub fn follow(&self, claude: PathBuf, tell: impl Fn(Seen) + Send + 'static) {
        self.end();
        let id = self.held().id;
        let shared = self.clone();
        thread::spawn(move || {
            let mut looks = Looks {
                before: Status::of(&claude),
            };
            let mut looked = Instant::now();
            loop {
                thread::sleep(PACE);
                let (outcome, pressed) = {
                    let mut watch = shared.held();
                    if watch.id != id {
                        return;
                    }
                    let outcome = watch.sign_in.take_outcome();
                    if outcome == Some(false) {
                        watch.pressed = None;
                    }
                    (outcome, watch.pressed)
                };
                match outcome {
                    Some(true) => return tell(Seen::SignedIn),
                    Some(false) => tell(Seen::Failed),
                    None => {}
                }
                if looked.elapsed() < wait_between_looks(pressed.map(|at| at.elapsed())) {
                    continue;
                }
                if looks.shows_a_new_sign_in(Status::of(&claude)) {
                    return tell(Seen::SignedIn);
                }
                looked = Instant::now();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(until: u64) -> Option<Status> {
        Some(Status {
            logged_in: true,
            login_expires_at: until.into(),
        })
    }

    #[test]
    fn a_first_look_that_failed_does_not_hide_a_later_sign_in() {
        let mut looks = Looks::default();
        for (now, is_new) in [
            (None, false),
            (status(1), false),
            (None, false),
            (status(1), false),
            (status(2), true),
        ] {
            assert_eq!(looks.shows_a_new_sign_in(now), is_new);
        }
    }

    #[test]
    fn a_sign_in_nobody_finishes_is_not_looked_at_closely_for_ever() {
        assert_eq!(wait_between_looks(None), LOOK_AGAIN_UNASKED);
        assert_eq!(wait_between_looks(Some(Duration::ZERO)), LOOK_AGAIN);
        assert_eq!(
            wait_between_looks(Some(LOOK_CLOSELY_FOR)),
            LOOK_AGAIN_UNASKED
        );
    }
}
