use super::agent::{DIGEST_CLOSE, DIGEST_OPEN, MESSAGE_CLOSE};
use super::asks::titled;
use super::{Entry, Who};
use crate::core::Past;
use crate::files;
use crate::text::{clean, clean_lines, clean_typed};

const INTERRUPTED: &str = "[Request interrupted by user";
const NOTHING_SAID: &str = "No response requested.";
const A_BRIEF: &str = "You are VEGA";
const ITS_INSTRUCTIONS: &str = "AGENTS.md";
const FLEET_MESSAGE: &str = "<fleet-message ";

pub(super) fn entries(past: Vec<Past>, is_a_task: bool) -> Vec<Entry> {
    let mut log: Vec<Entry> = Vec::new();
    let mut is_yours = false;
    for one in past {
        let mut files = Vec::new();
        let (who, text) = match one {
            Past::Typed(text) => {
                let (text, attached) = files::apart(&text);
                files = attached;
                let (mut who, text) = typed(text);
                if is_a_task && who == Who::You && is_typed_by_fleet(&text) {
                    who = Who::Fleet;
                }
                if who != Who::Note {
                    keep_the_last_words(&mut log, is_yours);
                    is_yours = who == Who::You;
                }
                (who, text)
            }
            Past::Said(text) if text.trim() == NOTHING_SAID => continue,
            Past::Said(text) => (Who::Aside, clean_typed(&text)),
            Past::Tool(tool) => {
                let tool = clean(&tool);
                if let Some(tools) = log.last_mut().filter(|entry| entry.who == Who::Tools) {
                    tools.text = format!("{}\n{tool}", tools.text);
                    continue;
                }
                (Who::Tools, tool)
            }
            Past::Answered {
                header,
                question,
                answer: Some(answer),
            } => {
                let asked = titled(&header, &question);
                (Who::Answer, format!("{asked}\n→ {}", clean(&answer)))
            }
            Past::Answered { question, .. } => (
                Who::Note,
                format!("VEGA asked, and got no answer: {}", clean(&question)),
            ),
        };
        if !text.trim().is_empty() || !files.is_empty() {
            let mut entry = Entry::new(who, text);
            entry.files = files;
            log.push(entry);
        }
    }
    keep_the_last_words(&mut log, is_yours);
    log
}

fn keep_the_last_words(log: &mut [Entry], is_yours: bool) {
    let in_turn = |entry: &&mut Entry| !matches!(entry.who, Who::You | Who::Fleet);
    let last = log
        .iter_mut()
        .rev()
        .take_while(in_turn)
        .find(|entry| entry.who == Who::Aside);
    if let Some(entry) = last {
        entry.who = if is_yours { Who::Vega } else { Who::Report };
    }
}

fn is_typed_by_fleet(text: &str) -> bool {
    let is_a_command = text.starts_with('/') && !text[1..].contains(['/', ' ', '\n']);
    is_a_command || (text.starts_with(A_BRIEF) && text.contains(ITS_INSTRUCTIONS))
}

fn typed(text: &str) -> (Who, String) {
    let own = text
        .strip_prefix(DIGEST_OPEN)
        .and_then(|rest| rest.split_once(DIGEST_CLOSE))
        .map_or(text, |(_, own)| own);
    let delivered = own
        .strip_prefix(FLEET_MESSAGE)
        .and_then(|rest| rest.split_once(">\n"))
        .and_then(|(_, rest)| rest.strip_suffix(MESSAGE_CLOSE));
    match delivered {
        Some(message) => (Who::Fleet, format!("From Fleet:\n{}", clean_lines(message))),
        None if own.starts_with(INTERRUPTED) => (Who::Note, "Stopped.".to_owned()),
        None => (Who::You, clean_lines(own)),
    }
}
