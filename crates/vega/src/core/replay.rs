use std::collections::HashMap;
use std::ops::Range;

use serde_json::Value;

use super::Past;
use super::acp::{ASK_TOOL, text, tool_name};

#[derive(Debug, Default)]
pub(super) struct Replay {
    past: Vec<Past>,
    message: String,
    asked: HashMap<String, Range<usize>>,
}

impl Replay {
    pub(super) fn told(self) -> Vec<Past> {
        self.past
    }

    pub(super) fn take(&mut self, update: &Value) {
        match text(update, "/sessionUpdate").as_str() {
            "user_message_chunk" => self.chunk(update, Past::Typed),
            "agent_message_chunk" => self.chunk(update, Past::Said),
            "tool_call" if tool_name(update) == ASK_TOOL => self.ask(update),
            "tool_call" => self.past.push(Past::Tool(tool_name(update))),
            "tool_call_update" => self.answer(update),
            _ => {}
        }
    }

    fn chunk(&mut self, update: &Value, kind: fn(String) -> Past) {
        let said = text(update, "/content/text");
        let message = text(update, "/messageId");
        let goes_on = !message.is_empty() && message == self.message;
        self.message = message;
        match (self.past.last_mut(), kind(String::new())) {
            (Some(Past::Typed(before)), Past::Typed(_))
            | (Some(Past::Said(before)), Past::Said(_))
                if goes_on =>
            {
                before.push_str(&said);
            }
            _ => self.past.push(kind(said)),
        }
    }

    fn ask(&mut self, update: &Value) {
        let from = self.past.len();
        let questions = update.pointer("/rawInput/questions");
        let questions = questions.and_then(Value::as_array).into_iter().flatten();
        self.past.extend(questions.map(|question| Past::Answered {
            header: text(question, "/header"),
            question: text(question, "/question"),
            answer: None,
        }));
        self.asked
            .insert(text(update, "/toolCallId"), from..self.past.len());
    }

    fn answer(&mut self, update: &Value) {
        if text(update, "/status") != "completed" {
            return;
        }
        let Some(range) = self.asked.remove(&text(update, "/toolCallId")) else {
            return;
        };
        let told = text(update, "/rawOutput");
        for past in &mut self.past[range] {
            if let Past::Answered {
                question, answer, ..
            } = past
            {
                *answer = answer_to(&told, question);
            }
        }
    }
}

fn answer_to(told: &str, question: &str) -> Option<String> {
    let opening = format!("\"{question}\"=\"");
    let rest = &told[told.find(&opening)? + opening.len()..];
    let end = ["\", \"", "\". You can now"]
        .iter()
        .filter_map(|end| rest.find(end))
        .min()
        .unwrap_or(rest.trim_end_matches('"').len());
    Some(rest[..end].to_owned())
}
