use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use super::{Agent, Event, Options, Result, Verdict};

const HELD: &str = "touch notes.txt";
const WORD_PACE: Duration = Duration::from_millis(25);

#[derive(Debug)]
struct StandIn {
    events: Sender<Event>,
    session: String,
    turn: u64,
}

pub(super) fn start(options: Options) -> (Box<dyn Agent>, Receiver<Event>) {
    let (events, receiver) = mpsc::channel();
    let session = if options.resume.is_empty() {
        "stand-in-0001".to_owned()
    } else {
        options.resume
    };
    let _ = events.send(Event::Ready {
        session: session.clone(),
        model: "stand-in (no model)".to_owned(),
        mode: "default".to_owned(),
    });
    (
        Box::new(StandIn {
            events,
            session,
            turn: 0,
        }),
        receiver,
    )
}

impl StandIn {
    fn say(&self, text: &'static str) {
        let (events, session) = (self.events.clone(), self.session.clone());
        thread::spawn(move || {
            for word in text.split_inclusive(' ') {
                if events.send(Event::Text(word.to_owned())).is_err() {
                    return;
                }
                thread::sleep(WORD_PACE);
            }
            let _ = events.send(Event::Done { session });
        });
    }
}

impl Agent for StandIn {
    fn name(&self) -> &'static str {
        "stand-in"
    }

    fn send(&mut self, text: &str) -> Result<()> {
        self.turn += 1;
        let lower = text.to_lowercase();
        if lower.contains("run ") || lower.contains("touch ") {
            let tool = "Bash".to_owned();
            let _ = self.events.send(Event::Tool {
                tool: tool.clone(),
                detail: HELD.to_owned(),
            });
            let _ = self.events.send(Event::Permission {
                id: format!("p{}", self.turn),
                tool,
                detail: HELD.to_owned(),
                always: None,
            });
        } else if lower.contains("status") || lower.contains("running") {
            self.say("Three workers are in the field. export-pipeline waits on you with questions on its plan: press alt+n to open it. ");
        } else {
            self.say("Understood. I am a scripted stand-in with no model behind me: start VEGA with --agent claude for a real conversation. ");
        }
        Ok(())
    }

    fn decide(&mut self, _id: &str, verdict: Verdict) -> Result<()> {
        if verdict != Verdict::Deny {
            self.say("Done: ran `touch notes.txt` once, as you allowed. ");
        } else {
            self.say("Understood: denied, nothing ran. ");
        }
        Ok(())
    }

    fn close(&mut self) {}
}
