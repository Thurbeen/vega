use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::checks::{self, Check, Gap};
use crate::core::Programs;
use crate::fleet::Client;
use crate::supplies::Supplies;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    List,
    Ask,
    Yes,
}

#[derive(Debug)]
pub struct Setup<'a> {
    pub client: &'a Client,
    pub parent: &'a str,
    pub guessed: bool,
    pub programs: Programs,
    pub supplies: &'a Supplies,
    pub json: bool,
    pub only: Option<BTreeSet<String>>,
    pub lock: PathBuf,
}

enum Outcome {
    Done(String),
    DoneBut(String),
    Failed(String),
}

fn listed(check: &Check) -> Value {
    json!({
        "part": check.gap,
        "title": check.title,
        "state": if check.ok { "ok" } else { "missing" },
        "detail": check.detail,
        "command": check.command,
        "run": check.run,
        "by": if check.can_fix || check.comes_later { "vega" } else { "you" },
        "needed": check.needed,
    })
}

fn parts(found: &[Check]) -> Value {
    json!({"event": "parts", "parts": found.iter().map(listed).collect::<Vec<_>>()})
}

impl Setup<'_> {
    fn look(&self) -> Vec<Check> {
        checks::look(
            self.client,
            self.parent,
            self.guessed,
            &self.programs,
            self.supplies,
        )
        .checks
    }

    fn covers(&self, gap: Gap) -> bool {
        let named = json!(gap);
        self.only
            .as_ref()
            .is_none_or(|only| named.as_str().is_some_and(|gap| only.contains(gap)))
    }

    fn fix_in_turn(&self, gap: Gap) -> (Vec<Check>, Outcome) {
        let turn = File::create(&self.lock).and_then(|file| file.lock().map(|()| file));
        let _turn = match turn {
            Ok(turn) => turn,
            Err(why) => return (self.look(), Outcome::Failed(why.to_string())),
        };
        let found = self.look();
        if found.iter().any(|check| check.gap == gap && check.ok) {
            return (found, Outcome::Done(String::new()));
        }
        if !found.iter().any(|check| check.gap == gap && check.can_fix) {
            let why = "it changed while VEGA waited, and is now yours to do".to_owned();
            return (found, Outcome::Failed(why));
        }
        self.fix(gap)
    }

    fn fix(&self, gap: Gap) -> (Vec<Check>, Outcome) {
        let ran = checks::fix(
            self.client,
            self.parent,
            gap,
            self.guessed,
            "claude",
            &self.programs,
            self.supplies,
        );
        let found = self.look();
        let part = found.iter().find(|check| check.gap == gap);
        let closed = part.is_none_or(|check| check.ok);
        let outcome = match (closed, ran) {
            (true, Ok(says)) => Outcome::Done(says),
            (true, Err(why)) => Outcome::DoneBut(why),
            (false, Err(why)) => Outcome::Failed(why),
            (false, Ok(_)) => {
                Outcome::Failed(part.map_or_else(String::new, |check| check.detail.clone()))
            }
        };
        (found, outcome)
    }

    pub fn run(
        &self,
        mode: Mode,
        answers: &mut impl BufRead,
        out: &mut impl Write,
    ) -> Result<String, String> {
        let written = |why: std::io::Error| why.to_string();
        let mut say = |event: Value, text: String| {
            if self.json {
                writeln!(out, "{event}")
            } else {
                write!(out, "{text}")
            }
            .and_then(|()| out.flush())
            .map_err(written)
        };
        let mut refused: BTreeSet<Gap> = BTreeSet::new();
        let mut found = self.look();
        let lines: String = found
            .iter()
            .map(|check| {
                let mark = if check.ok { "ok     " } else { "missing" };
                format!("{mark}  {}: {}\n", check.title, check.detail)
            })
            .collect();
        say(parts(&found), lines)?;
        while mode != Mode::List && !(mode == Mode::Yes && waits_for_a_person(&found)) {
            let fixable = |check: &&Check| {
                !check.ok
                    && check.can_fix
                    && !refused.contains(&check.gap)
                    && self.covers(check.gap)
            };
            let Some(next) = found.iter().find(fixable) else {
                break;
            };
            let (gap, needed) = (next.gap, next.needed);
            refused.insert(gap);
            if mode == Mode::Ask {
                let ask = format!(
                    "\n{}\nVEGA can do this: {}\nDo it now? [y/N] ",
                    next.detail, next.command
                );
                say(Value::Null, ask)?;
                let mut said = String::new();
                answers.read_line(&mut said).map_err(written)?;
                if !["y", "yes"].contains(&said.trim().to_lowercase().as_str()) {
                    continue;
                }
            }
            say(
                json!({"event": "doing", "part": gap}),
                format!("{}: {}\n", next.title, next.command),
            )?;
            let (now, outcome) = self.fix_in_turn(gap);
            found = now;
            match outcome {
                Outcome::Done(says) => say(
                    json!({"event": "done", "part": gap, "says": says}),
                    format!("{}\n", format!("Done. {says}").trim_end()),
                )?,
                Outcome::DoneBut(why) => say(
                    json!({"event": "done", "part": gap, "but": why}),
                    format!("Done, but not all of it worked: {why}\n"),
                )?,
                Outcome::Failed(why) => {
                    say(
                        json!({"event": "failed", "part": gap, "why": why}),
                        format!("That did not work: {why}\n"),
                    )?;
                    if mode == Mode::Yes && needed {
                        break;
                    }
                }
            }
        }
        if self.json && mode != Mode::List {
            say(parts(&found), String::new())?;
        }
        let missing: Vec<String> = found
            .iter()
            .filter(|check| check.needed && !check.ok)
            .map(Check::lack)
            .collect();
        if missing.is_empty() {
            Ok(if self.json {
                String::new()
            } else {
                "Everything VEGA needs is installed.".to_owned()
            })
        } else {
            Err(missing.join("\n"))
        }
    }
}

fn waits_for_a_person(found: &[Check]) -> bool {
    found.iter().any(|check| {
        matches!(
            check.gap,
            Gap::System | Gap::Fleet | Gap::Tools | Gap::Service
        ) && !check.ok
            && !check.can_fix
    })
}
