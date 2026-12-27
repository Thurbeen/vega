use std::process::{Child, Command};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::attach::{Pumped, settle};
use super::{Effect, Model, Msg, Signal, Trip, Who};
use crate::core::CLAUDE;
use crate::fleet::Role;

const PACE: Duration = Duration::from_millis(50);

impl Model {
    pub fn settled(&self) -> bool {
        self.agent.is_some() && !self.opening_past && !self.mode.is_empty()
    }

    fn talked(&self) -> bool {
        self.log
            .iter()
            .any(|entry| matches!(entry.who, Who::You | Who::Vega | Who::Tools))
    }

    fn no_trip(&self) -> Option<&'static str> {
        if self.role == Some(Role::Reader) {
            Some("No agent runs in this window. ctrl+o opens the real VEGA.")
        } else if self.agent_name() != CLAUDE.agent {
            Some("alt+r opens claude's own screen, and VEGA runs another agent here.")
        } else if self.down {
            Some("No agent is running here. Start VEGA again first.")
        } else if !self.settled() {
            Some("The conversation is still being opened. Press alt+r again in a moment.")
        } else if !self.talked() {
            Some("Say something first: there is no conversation to open in Claude yet.")
        } else {
            None
        }
    }

    pub(super) fn open_own_screen(&mut self) {
        if let Some(why) = self.no_trip() {
            self.say(Who::Note, why);
            return;
        }
        match self.trip {
            _ if !self.busy => self.leave_for_own_screen(),
            Trip::Home => {
                self.trip = Trip::Asked;
                self.say(
                    Who::Note,
                    "VEGA is still at work. Press alt+r again to stop this turn and open Claude's own screen.",
                );
            }
            Trip::Asked => {
                self.trip = Trip::Leaving;
                self.stop_turn();
            }
            Trip::Leaving | Trip::Out => {}
        }
    }

    pub(super) fn trip_after_turn(&mut self) {
        if std::mem::replace(&mut self.trip, Trip::Home) == Trip::Leaving {
            self.leave_for_own_screen();
        }
    }

    fn leave_for_own_screen(&mut self) {
        let Some(role) = self.role else {
            return;
        };
        let session = self.opened.clone();
        self.keep_session(session.clone());
        let options = match self.agent_options(role, session) {
            Ok(options) => options,
            Err(why) => {
                self.say(Who::Error, &why.to_string());
                return;
            }
        };
        let Some(agent) = self.agent.take() else {
            return;
        };
        self.trip = Trip::Out;
        self.log_replaced = self.log.len();
        self.signal(Signal::Working);
        self.out.push(Effect::OwnScreen { agent, options });
    }

    pub(super) fn on_returned(&mut self, ended: Result<(), String>) {
        self.trip = Trip::Home;
        if let Err(why) = ended {
            self.say(Who::Error, &format!("Claude's own screen: {why}"));
        }
        if let Some(role) = self.role {
            self.launch_agent(role);
        }
    }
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

pub(super) fn visit(command: &mut Command, inbox: &Receiver<Msg>) -> Pumped {
    let mut kept = Vec::new();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(why) => {
            let ended = Err(format!("it could not be opened: {why}"));
            return Pumped { ended, kept };
        }
    };
    loop {
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(status)) if status.success() => {
                let ended = Ok(());
                return Pumped { ended, kept };
            }
            Ok(Some(status)) => {
                let ended = Err(format!("it ended with an error ({status})"));
                return Pumped { ended, kept };
            }
            Err(why) => {
                let ended = Err(format!("it could not be followed: {why}"));
                return Pumped { ended, kept };
            }
        }
        match inbox.recv_timeout(PACE) {
            Ok(Msg::At(_, msg)) if matches!(*msg, Msg::Tick) => {}
            Ok(stop @ Msg::Stop(_)) => {
                ask_to_end(&child);
                settle(child);
                kept.push(stop);
                let ended = Ok(());
                return Pumped { ended, kept };
            }
            Ok(msg) => kept.push(msg),
            Err(_) => {}
        }
    }
}
