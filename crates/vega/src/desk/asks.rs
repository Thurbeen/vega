use serde_json::{Value, json};

use super::{Desk, Signal, Who, conflict};
use crate::core::{Answer, Ask, Choice, Verdict};
use crate::text::{clean, clean_lines, clean_typed, cut};
use crate::web::Refusal;

const RECOMMENDED: &str = "(recommended)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Permission {
        tool: String,
        detail: String,
        always: Option<String>,
    },
    Question(Vec<Ask>),
}

fn shown(choice: &Choice) -> (String, bool) {
    let label = clean(&choice.label);
    let cut = label.len().saturating_sub(RECOMMENDED.len());
    match label.get(cut..) {
        Some(end) if end.eq_ignore_ascii_case(RECOMMENDED) => {
            (label[..cut].trim_end().to_owned(), true)
        }
        _ => (label, false),
    }
}

pub(super) fn titled(header: &str, question: &str) -> String {
    let question = clean(question);
    let header = clean(header);
    if header.is_empty() || question.starts_with(&header) {
        question
    } else {
        format!("{header}: {question}")
    }
}

fn answered(ask: &Ask, answer: &Answer) -> Result<String, &'static str> {
    let typed = clean(answer.typed.trim());
    let mut said = Vec::new();
    for label in &answer.picked {
        let option = ask.options.iter().find(|option| option.label == *label);
        said.push(shown(option.ok_or("that option was not offered")?).0);
    }
    if !typed.is_empty() {
        said.push(typed);
    }
    match said.len() {
        0 => Err("a question has no answer yet"),
        1 => Ok(said.remove(0)),
        _ if ask.several => Ok(said.join(", ")),
        _ => Err("this question takes one answer"),
    }
}

impl Asked {
    pub(super) fn view(&self) -> Value {
        match &self.what {
            What::Permission {
                tool,
                detail,
                always,
            } => json!({
                "id": self.id, "kind": "permission", "tool": clean(tool),
                "detail": clean_typed(detail), "always": always.as_deref().map(clean),
            }),
            What::Question(asks) => {
                let asks: Vec<Value> = asks
                    .iter()
                    .map(|ask| {
                        let option = |choice: &Choice| {
                            let (name, recommended) = shown(choice);
                            json!({"label": choice.label, "name": name, "recommended": recommended,
                                "description": clean(&choice.description)})
                        };
                        let options: Vec<Value> = ask.options.iter().map(option).collect();
                        json!({"header": clean(&ask.header), "question": clean_lines(&ask.question),
                            "several": ask.several, "options": options})
                    })
                    .collect();
                json!({"id": self.id, "kind": "question", "asks": asks})
            }
        }
    }
}

impl Desk {
    pub(super) fn on_asked(&mut self, asked: Asked) {
        self.signal(Signal::Blocked);
        self.asked.push_back(asked);
    }

    pub(super) fn withdraw(&mut self, id: &str) {
        self.asked.retain(|asked| asked.id != id);
        self.unblock();
    }

    fn unblock(&mut self) {
        if self.asked.is_empty() {
            self.signal(if self.busy {
                Signal::Working
            } else {
                Signal::Idle
            });
        }
    }

    pub(super) fn request(&self, id: &str) -> Result<What, Refusal> {
        let asked = self.asked.iter().find(|asked| asked.id == id);
        asked
            .map(|asked| asked.what.clone())
            .ok_or_else(|| conflict("this request is no longer open"))
    }

    pub(super) fn decide(&mut self, id: &str, verdict: Verdict) -> Result<(), Refusal> {
        let What::Permission {
            tool,
            detail,
            always,
        } = self.request(id)?
        else {
            return Err(conflict("this request is a question"));
        };
        if verdict == Verdict::Always && always.is_none() {
            return Err(conflict("the agent offers no lasting yes here"));
        }
        let agent = self
            .agent
            .as_mut()
            .ok_or_else(|| conflict("no agent runs"))?;
        agent.decide(id, verdict).map_err(conflict)?;
        self.withdraw(id);
        let tool = clean(&tool);
        let verdict = match verdict {
            Verdict::Once => format!("You allowed {tool} once"),
            Verdict::Always => format!("You allowed {tool} always"),
            Verdict::Deny => format!("You denied {tool}"),
        };
        let what = clean_lines(&detail);
        let text = match what.lines().map(str::trim).find(|line| !line.is_empty()) {
            Some(line) => format!("{verdict}: {}", cut(line, 120)),
            None => verdict,
        };
        self.say(Who::Note, &text);
        Ok(())
    }

    pub(super) fn answer(&mut self, id: &str, answers: Option<Vec<Answer>>) -> Result<(), Refusal> {
        let What::Question(asks) = self.request(id)? else {
            return Err(conflict("this request is a permission"));
        };
        let said = match &answers {
            None => {
                let questions: Vec<String> = asks.iter().map(|ask| clean(&ask.question)).collect();
                format!("You declined to answer: {}", questions.join(" · "))
            }
            Some(answers) if answers.len() != asks.len() => {
                return Err(conflict("each question needs an answer"));
            }
            Some(answers) => asks
                .iter()
                .zip(answers)
                .map(|(ask, answer)| {
                    let said = answered(ask, answer)?;
                    Ok(format!("{}\n→ {said}", titled(&ask.header, &ask.question)))
                })
                .collect::<Result<Vec<_>, &str>>()
                .map_err(conflict)?
                .join("\n"),
        };
        let who = if answers.is_some() {
            Who::Answer
        } else {
            Who::Note
        };
        let agent = self
            .agent
            .as_mut()
            .ok_or_else(|| conflict("no agent runs"))?;
        agent.answer(id, answers).map_err(conflict)?;
        self.withdraw(id);
        self.say(who, &said);
        Ok(())
    }
}
