use std::process::{Child, Command};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use super::{Desk, Effect, Msg, Signal, Who, conflict};
use crate::core::CLAUDE;
use crate::web::Refusal;

const PACE: Duration = Duration::from_millis(50);
const EXIT_GRACE: Duration = Duration::from_secs(2);

pub(super) struct Visited {
    pub ended: Result<(), String>,
    pub kept: Vec<Msg>,
}

impl Desk {
    fn talked(&self) -> bool {
        self.log
            .iter()
            .any(|entry| matches!(entry.who, Who::You | Who::Vega | Who::Tools))
    }

    fn no_trip(&self) -> Option<&'static str> {
        if self.agent_name() != CLAUDE.agent {
            Some("only Claude has a screen of its own to open")
        } else if self.raw {
            Some("Claude's own screen is already open")
        } else if self.down {
            Some("no agent runs: start it again first")
        } else if self.agent.is_none() || self.opening_past || self.mode.is_empty() {
            Some("the conversation is still being opened: try again in a moment")
        } else if self.busy {
            Some("VEGA is at work: stop the turn first, or wait for its end")
        } else if self.reviews.values().any(|review| review.sending()) {
            Some("answers are on their way to Fleet: try again in a moment")
        } else if !self.talked() {
            Some("say something first: there is no conversation to open yet")
        } else {
            None
        }
    }

    pub(super) fn open_own_screen(&mut self) -> Result<(), Refusal> {
        if let Some(why) = self.no_trip() {
            return Err(conflict(why));
        }
        self.session.clone_from(&self.opened);
        let options = self.agent_options(self.session.clone()).map_err(conflict)?;
        let Some(agent) = self.agent.take() else {
            return Err(conflict("no agent runs"));
        };
        self.raw = true;
        self.log_replaced = self.log.len();
        self.signal(Signal::Working);
        self.out.push(Effect::OwnScreen { agent, options });
        Ok(())
    }

    pub(super) fn on_returned(&mut self, ended: Result<(), String>) {
        self.raw = false;
        if let Err(why) = ended {
            self.say(Who::Error, &format!("Claude's own screen: {why}"));
        }
        self.launch_agent();
    }
}

fn settle(mut child: Child) {
    let deadline = Instant::now() + EXIT_GRACE;
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(PACE);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
fn ask_to_end(child: &Child) {
    use rustix::process::{Pid, Signal, kill_process};
    let _ = kill_process(Pid::from_child(child), Signal::TERM);
}

#[cfg(windows)]
fn ask_to_end(child: &Child) {
    use std::process::Stdio;
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub(super) fn visit(command: &mut Command, inbox: &Receiver<Msg>) -> Visited {
    let mut kept = Vec::new();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(why) => {
            let ended = Err(format!("it could not be opened: {why}"));
            return Visited { ended, kept };
        }
    };
    loop {
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(status)) if status.success() => {
                let ended = Ok(());
                return Visited { ended, kept };
            }
            Ok(Some(status)) => {
                let ended = Err(format!("it ended with an error ({status})"));
                return Visited { ended, kept };
            }
            Err(why) => {
                let ended = Err(format!("it could not be followed: {why}"));
                return Visited { ended, kept };
            }
        }
        match inbox.recv_timeout(PACE) {
            Ok(stop @ Msg::Stop) => {
                ask_to_end(&child);
                settle(child);
                kept.push(stop);
                let ended = Ok(());
                return Visited { ended, kept };
            }
            Ok(Msg::Act(_, done)) => {
                let _ = done.send(Err(conflict(
                    "Claude's own screen is open: leave it, then try again",
                )));
            }
            Ok(msg) => kept.push(msg),
            Err(_) => {}
        }
    }
}
