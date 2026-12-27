use ratatui::text::Line;

use super::paint::{Tones, blank, cut, hints, span, width, wrap};
use crate::core::{Answer, Ask, Choice};
use crate::text::clean;

const RECOMMENDED: &str = "(recommended)";
const SOMETHING_ELSE: &str = "Something else";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    asks: Vec<Ask>,
    at: usize,
    cursor: usize,
    ticked: Vec<bool>,
    answers: Vec<Answer>,
    said: Vec<String>,
    engaged: bool,
    hint: Option<&'static str>,
    typed: String,
    typing: bool,
}

pub(super) enum Step {
    Stay,
    Next,
    Answered(Vec<Answer>),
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

pub(super) fn titled(header: &str, question: &str) -> String {
    let question = clean(question);
    let header = clean(header);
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
            typed: String::new(),
            typing: false,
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
            .map(|(ask, said)| format!("{}\n→ {said}", titled(&ask.header, &ask.question)))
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

    fn other(&self) -> usize {
        self.ask().options.len()
    }

    pub(super) fn typing(&self) -> bool {
        self.typing
    }

    fn start_typing(&mut self) {
        self.touch();
        self.cursor = self.other();
        self.typing = true;
    }

    pub(super) fn type_text(&mut self, text: &str) {
        self.hint = None;
        self.typed.push_str(&clean(text));
    }

    pub(super) fn backspace(&mut self) {
        self.hint = None;
        self.typed.pop();
    }

    pub(super) fn stop_typing(&mut self) {
        (self.typing, self.hint) = (false, None);
    }

    pub(super) fn digit(&mut self, n: usize) {
        if n == 0 || n > self.other() + 1 {
            return self.unknown();
        }
        if n == self.other() + 1 {
            return self.start_typing();
        }
        self.touch();
        self.cursor = n - 1;
        if self.ask().several {
            self.ticked[self.cursor] = !self.ticked[self.cursor];
        }
    }

    pub(super) fn step(&mut self, by: isize) {
        self.touch();
        self.cursor = self.cursor.saturating_add_signed(by).min(self.other());
    }

    pub(super) fn tick(&mut self) {
        if !self.ask().several {
            return self.unknown();
        }
        if self.cursor == self.other() {
            return self.start_typing();
        }
        self.touch();
        self.ticked[self.cursor] = !self.ticked[self.cursor];
    }

    pub(super) fn wait(&mut self) {
        self.hint = Some("That key came too soon: wait, then press it again.");
    }

    pub(super) fn unknown(&mut self) {
        self.hint = Some(if self.typing {
            "type your answer · enter sends it · esc goes back"
        } else if self.ask().several {
            "press a number, space or enter"
        } else {
            "press a number or enter"
        });
    }

    pub(super) fn confirm(&mut self) -> Step {
        let typed = self.typed.trim().to_owned();
        let ticked = self.ticked.iter().any(|ticked| *ticked);
        let ready = !typed.is_empty() || self.ask().several && ticked;
        if self.cursor == self.other() && !self.typing && !ready {
            self.start_typing();
            return Step::Stay;
        }
        if self.typing && typed.is_empty() && !(self.ask().several && ticked) {
            self.hint = Some("type an answer first, or esc for the options");
            return Step::Stay;
        }
        let ask = self.ask();
        let picked: Vec<&Choice> = if ask.several {
            ask.options
                .iter()
                .zip(&self.ticked)
                .filter(|(_, ticked)| **ticked)
                .map(|(choice, _)| choice)
                .collect()
        } else if self.typing || self.cursor == self.other() {
            Vec::new()
        } else {
            vec![&ask.options[self.cursor]]
        };
        let labels: Vec<String> = picked.iter().map(|choice| choice.label.clone()).collect();
        let mut said: Vec<String> = picked.iter().map(|choice| shown(choice).0).collect();
        let mut answer = Answer {
            picked: labels,
            typed: String::new(),
        };
        if !typed.is_empty() && (self.typing || ask.several || self.cursor == self.other()) {
            said.push(clean(&typed));
            answer.typed = typed;
        }
        if said.is_empty() {
            self.hint = Some("tick at least one with space first");
            return Step::Stay;
        }
        self.answers.push(answer);
        self.said.push(said.join(", "));
        self.at += 1;
        if self.at == self.asks.len() {
            return Step::Answered(self.answers.clone());
        }
        self.cursor = 0;
        self.ticked = vec![false; self.ask().options.len()];
        (self.engaged, self.hint, self.typing) = (false, None, false);
        self.typed.clear();
        Step::Next
    }

    pub(super) fn body(&self, tones: Tones, wide: usize, room: usize) -> Vec<Line<'static>> {
        let ask = self.ask();
        let hints: Vec<String> = self.hint.map(|hint| wrap(hint, wide)).unwrap_or_default();
        let hint = hints.len();
        let mut head: Vec<Line<'static>> = Vec::new();
        let title_room = room.saturating_sub(hint + 2).max(1);
        let mut title = wrap(&titled(&ask.header, &ask.question), wide);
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
        lines.extend(
            hints
                .into_iter()
                .map(|hint| Line::from(span(tones.needs(), hint))),
        );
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
        let total = self.other() + 1;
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
        rows.push((self.other(), self.other_row(tones, wide)));
        rows
    }

    fn other_row(&self, tones: Tones, wide: usize) -> Line<'static> {
        let ask = self.ask();
        let here = self.cursor == self.other();
        if self.typing {
            return Line::from(vec![
                span(tones.needs(), "› "),
                span(tones.bold(), "Your answer: "),
                span(tones.text(), tail(&self.typed, wide.saturating_sub(16))),
                span(tones.needs(), "▏"),
            ]);
        }
        let tick = match (ask.several, self.typed.trim().is_empty()) {
            (true, true) => "[ ] ",
            (true, false) => "[x] ",
            _ => "",
        };
        let number = format!("{tick}{}. {SOMETHING_ELSE}: “", self.other() + 1);
        let room = wide.saturating_sub(3 + width(&number));
        let said = if self.typed.trim().is_empty() {
            ": type your own answer".to_owned()
        } else {
            format!(": “{}”", cut(self.typed.trim(), room))
        };
        let style = if here { tones.bold() } else { tones.text() };
        Line::from(vec![
            span(tones.needs(), if here { "› " } else { "  " }),
            span(
                style,
                format!("{tick}{}. {SOMETHING_ELSE}{said}", self.other() + 1),
            ),
        ])
    }

    pub(super) fn keys(&self, tones: Tones, wide: usize) -> Line<'static> {
        if self.typing {
            let parts = [
                ("type", 2),
                ("enter answer", 0),
                ("esc back to the options", 1),
            ];
            return Line::from(span(tones.text(), hints(&parts, wide)));
        }
        let ask = self.ask();
        let last = (self.other() + 1).min(9);
        let range = if last > 1 {
            format!("1-{last}")
        } else {
            "1".to_owned()
        };
        let (choose, enter) = if ask.several {
            let other = usize::from(!self.typed.trim().is_empty());
            let ticked = self.ticked.iter().filter(|ticked| **ticked).count() + other;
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

fn tail(text: &str, room: usize) -> String {
    if width(text) <= room {
        return text.to_owned();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 1;
    for c in text.chars().rev() {
        let wide = width(&c.to_string());
        if used + wide > room {
            break;
        }
        used += wide;
        kept.push(c);
    }
    kept.reverse();
    format!("…{}", kept.into_iter().collect::<String>())
}
