use super::agent::{DIGEST_CLOSE, DIGEST_OPEN, MESSAGE_CLOSE};
use super::asks::titled;
use super::{Entry, Who};
use crate::core::Past;
use crate::text::{clean, clean_lines, clean_typed};

const INTERRUPTED: &str = "[Request interrupted by user";
const NOTHING_SAID: &str = "No response requested.";
const FLEET_MESSAGE: &str = "<fleet-message ";

pub(super) fn entries(past: Vec<Past>) -> Vec<Entry> {
    let mut log: Vec<Entry> = Vec::new();
    for one in past {
        let (who, text) = match one {
            Past::Typed(text) => typed(&text),
            Past::Said(text) if text.trim() == NOTHING_SAID => continue,
            Past::Said(text) => (Who::Vega, clean_typed(&text)),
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
        if !text.trim().is_empty() {
            log.push(Entry::new(who, text));
        }
    }
    log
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
        Some(message) => (Who::Note, format!("From Fleet:\n{}", clean_lines(message))),
        None if own.starts_with(INTERRUPTED) => (Who::Note, "Stopped.".to_owned()),
        None => (Who::You, clean_lines(own)),
    }
}
