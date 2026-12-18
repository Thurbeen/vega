use ratatui::text::Line;

use super::paint::{Tones, blank, cut, hints, span, width, wrap};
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
    said: Vec<String>,
    engaged: bool,
    hint: Option<&'static str>,
}

pub(super) enum Step {
    Stay,
    Next,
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
    pub(super) fn new(asks: Vec<Ask>) -> Option<Self> {
        let answerable = !asks.is_empty() && asks.iter().all(|ask| !ask.options.is_empty());
        let ticked = vec![false; asks.first().map_or(0, |ask| ask.options.len())];
        answerable.then_some(Self {
            asks,
            at: 0,
            cursor: 0,
            ticked,
            answers: Vec::new(),
            said: Vec::new(),
            engaged: false,
            hint: None,
        })
    }

    fn ask(&self) -> &Ask {
        &self.asks[self.at]
    }

    pub(super) fn title(&self) -> String {
        if self.asks.len() > 1 {
            format!("VEGA asks you · Q{} of {}", self.at + 1, self.asks.len())
        } else {
            "VEGA asks you".to_owned()
        }
    }

    pub(super) fn record(&self) -> String {
        self.asks
            .iter()
            .zip(&self.said)
            .map(|(ask, said)| format!("{}\n→ {said}", titled(ask)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(super) fn declined(&self) -> String {
        let questions: Vec<String> = self.asks.iter().map(|ask| clean(&ask.question)).collect();
        format!("You declined to answer: {}", questions.join(" · "))
    }

    pub(super) fn engaged(&self) -> bool {
        self.engaged
    }

    fn touch(&mut self) {
        self.engaged = true;
        self.hint = None;
    }

    pub(super) fn digit(&mut self, n: usize) {
        if n == 0 || n > self.ask().options.len() {
            return self.unknown();
        }
        self.touch();
        self.cursor = n - 1;
        if self.ask().several {
            self.ticked[self.cursor] = !self.ticked[self.cursor];
        }
    }

    pub(super) fn step(&mut self, by: isize) {
        self.touch();
        let last = self.ask().options.len() - 1;
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    pub(super) fn tick(&mut self) {
        if !self.ask().several {
            return self.unknown();
        }
        self.touch();
        self.ticked[self.cursor] = !self.ticked[self.cursor];
    }

    pub(super) fn wait(&mut self) {
        self.hint = Some("That key came too soon: wait, then press it again.");
    }

    pub(super) fn unknown(&mut self) {
        self.hint = Some(if self.ask().several {
            "press a number, space or enter"
        } else {
            "press a number or enter"
        });
    }

    pub(super) fn confirm(&mut self) -> Step {
        let ask = self.ask();
        let picked: Vec<&Choice> = if ask.several {
            ask.options
                .iter()
                .zip(&self.ticked)
                .filter(|(_, ticked)| **ticked)
                .map(|(choice, _)| choice)
                .collect()
        } else {
            vec![&ask.options[self.cursor]]
        };
        if picked.is_empty() {
            self.hint = Some("tick at least one with space first");
            return Step::Stay;
        }
        let labels: Vec<&str> = picked.iter().map(|choice| choice.label.as_str()).collect();
        let said: Vec<String> = picked.iter().map(|choice| shown(choice).0).collect();
        self.answers.push((ask.question.clone(), labels.join(", ")));
        self.said.push(said.join(", "));
        self.at += 1;
        if self.at == self.asks.len() {
            return Step::Answered(self.answers.clone());
        }
        self.cursor = 0;
        self.ticked = vec![false; self.ask().options.len()];
        (self.engaged, self.hint) = (false, None);
        Step::Next
    }

    pub(super) fn body(&self, tones: Tones, wide: usize, room: usize) -> Vec<Line<'static>> {
        let ask = self.ask();
        let hint = usize::from(self.hint.is_some());
        let mut head: Vec<Line<'static>> = Vec::new();
        let title_room = room.saturating_sub(hint + 2).max(1);
        let mut title = wrap(&titled(ask), wide);
        if title.len() > title_room {
            title.truncate(title_room);
            if let Some(last) = title.last_mut() {
                *last = format!(
                    "{}…",
                    cut(last, wide.saturating_sub(1)).trim_end_matches('…')
                );
            }
        }
        head.extend(
            title
                .into_iter()
                .map(|line| Line::from(span(tones.bold(), line))),
        );
        let mut left = room.saturating_sub(head.len() + hint).max(1);
        if ask.several && left > 3 {
            head.push(Line::from(span(tones.muted(), "Pick any that apply.")));
            left -= 1;
        }
        if left > 2 {
            head.push(blank());
            left -= 1;
        }
        let mut rows = self.options(tones, wide, None);
        if rows.len() > left {
            rows = self.options(tones, wide, Some(self.cursor));
        }
        if rows.len() > left {
            rows = self.window(tones, rows, left);
        }
        let mut lines = head;
        lines.extend(rows.into_iter().map(|(_, line)| line));
        if let Some(hint) = self.hint {
            lines.push(Line::from(span(tones.needs(), hint)));
        }
        lines
    }

    fn window(
        &self,
        tones: Tones,
        rows: Vec<(usize, Line<'static>)>,
        left: usize,
    ) -> Vec<(usize, Line<'static>)> {
        let shown = left.saturating_sub(1).max(1);
        let here = rows
            .iter()
            .position(|(index, _)| *index == self.cursor)
            .unwrap_or(0);
        let skip = (here + 1).saturating_sub(shown);
        let total = self.ask().options.len();
        let kept: Vec<(usize, Line<'static>)> = rows.into_iter().skip(skip).take(shown).collect();
        let first = kept.first().map_or(0, |(index, _)| *index);
        let last = kept.last().map_or(0, |(index, _)| *index);
        let (above, below) = (first, total - 1 - last);
        let mut marks = Vec::new();
        if above > 0 {
            marks.push(format!("↑ {above} more"));
        }
        if below > 0 {
            marks.push(format!("↓ {below} more"));
        }
        let mut out = kept;
        if !marks.is_empty() {
            let line = Line::from(span(tones.muted(), format!("  {}", marks.join(" · "))));
            out.push((usize::MAX, line));
        }
        out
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
            let number = format!("{tick}{}. ", index + 1);
            let star = if recommended { 15 } else { 0 };
            let room = wide.saturating_sub(2 + width(&number) + star);
            let mut line = Line::from(vec![
                span(tones.needs(), mark),
                span(style, format!("{number}{}", cut(&label, room))),
            ]);
            if recommended {
                line.spans.push(span(tones.accent(), "  ★ recommended"));
            }
            rows.push((index, line));
            let description = clean(&choice.description);
            if description.is_empty() || described.is_some_and(|only| only != index) {
                continue;
            }
            let pad = 5 + width(tick);
            for part in wrap(&description, wide.saturating_sub(pad)) {
                let line = Line::from(span(tones.muted(), format!("{}{part}", " ".repeat(pad))));
                rows.push((index, line));
            }
        }
        rows
    }

    pub(super) fn keys(&self, tones: Tones, wide: usize) -> Line<'static> {
        let ask = self.ask();
        let last = ask.options.len().min(9);
        let range = if last > 1 {
            format!("1-{last}")
        } else {
            "1".to_owned()
        };
        let (choose, enter) = if ask.several {
            let ticked = self.ticked.iter().filter(|ticked| **ticked).count();
            (
                format!("space or {range} tick"),
                format!("enter answer ({ticked} ticked)"),
            )
        } else {
            (format!("{range} choose"), "enter answer".to_owned())
        };
        let parts = [
            ("↑↓ move", 3),
            (choose.as_str(), 2),
            (enter.as_str(), 0),
            ("esc decline", 1),
        ];
        Line::from(span(tones.text(), hints(&parts, wide)))
    }
}
