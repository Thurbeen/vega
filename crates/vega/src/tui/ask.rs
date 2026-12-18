use ratatui::text::Line;

use super::paint::{Tones, blank, span, wrap};
use crate::core::{Ask, Choice};
use crate::text::clean;

const RECOMMENDED: &str = "(recommended)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    asks: Vec<Ask>,
    at: usize,
    cursor: usize,
    ticked: Vec<bool>,
    answers: Vec<(String, String)>,
    engaged: bool,
    hint: Option<&'static str>,
}

pub(super) enum Step {
    Stay,
    Answered(Vec<(String, String)>),
    Declined,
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

fn titled(ask: &Ask) -> String {
    let question = clean(&ask.question);
    let header = clean(&ask.header);
    if header.is_empty() || question.starts_with(&header) {
        question
    } else {
        format!("{header}: {question}")
    }
}

impl Form {
    pub(super) fn new(asks: Vec<Ask>) -> Self {
        let ticked = vec![false; asks.first().map_or(0, |ask| ask.options.len())];
        Self {
            asks,
            at: 0,
            cursor: 0,
            ticked,
            answers: Vec::new(),
            engaged: false,
            hint: None,
        }
    }

    fn ask(&self) -> &Ask {
        &self.asks[self.at]
    }

    pub(super) fn title(&self) -> String {
        if self.asks.len() > 1 {
            format!(
                "VEGA asks you · question {} of {}",
                self.at + 1,
                self.asks.len()
            )
        } else {
            "VEGA asks you".to_owned()
        }
    }

    pub(super) fn record(&self) -> String {
        self.asks
            .iter()
            .zip(&self.answers)
            .map(|(ask, (_, answer))| format!("{}\n→ {}", titled(ask), self.plain(ask, answer)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn plain(&self, ask: &Ask, answer: &str) -> String {
        ask.options
            .iter()
            .find(|choice| choice.label == answer)
            .map_or_else(|| clean(answer), |choice| shown(choice).0)
    }

    pub(super) fn declined(&self) -> String {
        let questions: Vec<String> = self.asks.iter().map(|ask| clean(&ask.question)).collect();
        format!("You declined to answer: {}", questions.join(" · "))
    }

    fn picked(&self) -> Vec<String> {
        let ask = self.ask();
        if ask.several {
            ask.options
                .iter()
                .zip(&self.ticked)
                .filter(|(_, ticked)| **ticked)
                .map(|(choice, _)| shown(choice).0)
                .collect()
        } else {
            vec![shown(&ask.options[self.cursor]).0]
        }
    }

    pub(super) fn engaged(&self) -> bool {
        self.engaged
    }

    pub(super) fn digit(&mut self, n: usize) {
        if n == 0 || n > self.ask().options.len() {
            return;
        }
        self.engaged = true;
        self.hint = None;
        self.cursor = n - 1;
        if self.ask().several {
            self.ticked[self.cursor] = !self.ticked[self.cursor];
        }
    }

    pub(super) fn step(&mut self, by: isize) {
        self.engaged = true;
        self.hint = None;
        let last = self.ask().options.len() - 1;
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    pub(super) fn tick(&mut self) {
        self.engaged = true;
        self.hint = None;
        if self.ask().several {
            self.ticked[self.cursor] = !self.ticked[self.cursor];
        }
    }

    pub(super) fn wait(&mut self) {
        self.hint = Some("wait a moment, then press enter");
    }

    pub(super) fn confirm(&mut self) -> Step {
        let ask = self.ask();
        let answer = if ask.several {
            let labels: Vec<&str> = ask
                .options
                .iter()
                .zip(&self.ticked)
                .filter(|(_, ticked)| **ticked)
                .map(|(choice, _)| choice.label.as_str())
                .collect();
            if labels.is_empty() {
                self.hint = Some("tick at least one with space first");
                return Step::Stay;
            }
            labels.join(", ")
        } else {
            ask.options[self.cursor].label.clone()
        };
        self.answers.push((ask.question.clone(), answer));
        self.at += 1;
        self.hint = None;
        if self.at == self.asks.len() {
            return Step::Answered(self.answers.clone());
        }
        self.cursor = 0;
        self.ticked = vec![false; self.ask().options.len()];
        Step::Stay
    }

    pub(super) fn body(&self, tones: Tones, wide: usize, room: usize) -> Vec<Line<'static>> {
        let ask = self.ask();
        let mut lines: Vec<Line<'static>> = wrap(&titled(ask), wide)
            .into_iter()
            .map(|line| Line::from(span(tones.bold(), line)))
            .collect();
        if ask.several {
            lines.push(Line::from(span(tones.muted(), "Pick any that apply.")));
        }
        lines.push(blank());
        let every = self.options(tones, wide, None);
        let options = if lines.len() + every.len() <= room {
            every
        } else {
            self.options(tones, wide, Some(self.cursor))
        };
        let left = room.saturating_sub(lines.len()).max(1);
        let cursor_row = options
            .iter()
            .position(|(index, _)| *index == self.cursor)
            .unwrap_or(0);
        let skip = (cursor_row + 1).saturating_sub(left);
        lines.extend(
            options
                .into_iter()
                .skip(skip)
                .take(left)
                .map(|(_, line)| line),
        );
        lines
    }

    fn options(
        &self,
        tones: Tones,
        wide: usize,
        described: Option<usize>,
    ) -> Vec<(usize, Line<'static>)> {
        let ask = self.ask();
        let mut rows = Vec::new();
        for (index, choice) in ask.options.iter().enumerate() {
            let here = index == self.cursor;
            let (label, recommended) = shown(choice);
            let mark = if here { "› " } else { "  " };
            let tick = match (ask.several, self.ticked.get(index)) {
                (true, Some(true)) => "[x] ",
                (true, _) => "[ ] ",
                _ => "",
            };
            let style = if here { tones.bold() } else { tones.text() };
            let mut line = Line::from(vec![
                span(tones.needs(), mark),
                span(style, format!("{tick}{}. {label}", index + 1)),
            ]);
            if recommended {
                line.spans.push(span(tones.accent(), "  ★ recommended"));
            }
            rows.push((index, line));
            let description = clean(&choice.description);
            if description.is_empty() || described.is_some_and(|only| only != index) {
                continue;
            }
            let pad = 5 + tick.len();
            for part in wrap(&description, wide.saturating_sub(pad)) {
                let line = Line::from(span(tones.muted(), format!("{}{part}", " ".repeat(pad))));
                rows.push((index, line));
            }
        }
        rows
    }

    pub(super) fn keys(&self, tones: Tones) -> Line<'static> {
        let ask = self.ask();
        let last = ask.options.len().min(9);
        let range = if last > 1 {
            format!("1-{last}")
        } else {
            "1".to_owned()
        };
        let picked = self.picked();
        let enter = if ask.several {
            format!("enter answer ({} ticked)", picked.len())
        } else {
            format!("enter answer “{}”", picked.join(""))
        };
        let choose = if ask.several {
            format!("space or {range} tick")
        } else {
            format!("{range} choose")
        };
        let mut line = Line::from(vec![
            span(tones.text(), "↑↓ move · "),
            span(tones.text(), format!("{choose} · ")),
            span(tones.needs(), "enter"),
            span(tones.text(), enter.trim_start_matches("enter").to_owned()),
            span(tones.text(), " · "),
            span(tones.needs(), "esc"),
            span(tones.text(), " decline"),
        ]);
        if let Some(hint) = self.hint {
            line.spans.push(span(tones.needs(), format!("    {hint}")));
        }
        line
    }
}
