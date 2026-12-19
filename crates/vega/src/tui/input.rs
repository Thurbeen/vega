use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::paint::{Tones, span};
use crate::text::{clean, clean_typed};

#[derive(Debug)]
pub(super) struct Input {
    prompt: &'static str,
    placeholder: String,
    most: usize,
    tallest: usize,
    fits: usize,
    chars: Vec<char>,
    at: usize,
}

impl Input {
    pub fn new(prompt: &'static str, placeholder: &str, most: usize) -> Self {
        Self {
            prompt,
            placeholder: clean(placeholder),
            most,
            tallest: 1,
            fits: 1,
            chars: Vec::new(),
            at: 0,
        }
    }

    pub fn growing(mut self, tallest: usize) -> Self {
        self.tallest = tallest.max(1);
        self.fits = self.tallest;
        self
    }

    pub fn fit(&mut self, rows: usize) {
        self.fits = rows.clamp(1, self.tallest);
    }

    pub fn ask(&mut self, placeholder: &str) {
        self.placeholder = clean(placeholder);
    }

    pub fn value(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn set(&mut self, text: &str) {
        self.clear();
        self.insert(text);
    }

    pub fn clear(&mut self) {
        self.chars.clear();
        self.at = 0;
    }

    pub fn insert(&mut self, text: &str) {
        let text = if self.tallest > 1 {
            clean_typed(text)
        } else {
            clean(text)
        };
        for c in text.chars() {
            if self.chars.len() >= self.most {
                return;
            }
            self.chars.insert(self.at, c);
            self.at += 1;
        }
    }

    pub fn break_line(&mut self) {
        self.insert("\n");
    }

    pub fn ends_in_backslash(&self) -> bool {
        self.tallest > 1 && self.at > 0 && self.chars[self.at - 1] == '\\'
    }

    pub fn backspace(&mut self) {
        if self.at > 0 {
            self.at -= 1;
            self.chars.remove(self.at);
        }
    }

    pub fn delete(&mut self) {
        if self.at < self.chars.len() {
            self.chars.remove(self.at);
        }
    }

    pub fn left(&mut self) {
        self.at = self.at.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.at = (self.at + 1).min(self.chars.len());
    }

    pub fn home(&mut self) {
        self.at = self.line_start(self.at);
    }

    pub fn end(&mut self) {
        self.at = self.line_end(self.at);
    }

    pub fn up(&mut self) -> bool {
        let start = self.line_start(self.at);
        if start == 0 {
            return false;
        }
        let col = self.at - start;
        self.at = (self.line_start(start - 1) + col).min(start - 1);
        true
    }

    pub fn down(&mut self) -> bool {
        let end = self.line_end(self.at);
        if end == self.chars.len() {
            return false;
        }
        let col = self.at - self.line_start(self.at);
        self.at = (end + 1 + col).min(self.line_end(end + 1));
        true
    }

    pub fn cut_before(&mut self) {
        let start = self.line_start(self.at);
        self.chars.drain(start..self.at);
        self.at = start;
    }

    pub fn cut_after(&mut self) {
        let end = self.line_end(self.at);
        self.chars.drain(self.at..end);
    }

    pub fn cut_word(&mut self) {
        let from = self.word_start();
        self.chars.drain(from..self.at);
        self.at = from;
    }

    pub fn cut_word_after(&mut self) {
        let to = self.word_end();
        self.chars.drain(self.at..to);
    }

    pub fn word_left(&mut self) {
        self.at = self.word_start();
    }

    pub fn word_right(&mut self) {
        self.at = self.word_end();
    }

    fn word_start(&self) -> usize {
        let mut from = self.at;
        while from > 0 && self.chars[from - 1].is_whitespace() {
            from -= 1;
        }
        while from > 0 && !self.chars[from - 1].is_whitespace() {
            from -= 1;
        }
        from
    }

    fn word_end(&self) -> usize {
        let mut to = self.at;
        while to < self.chars.len() && self.chars[to].is_whitespace() {
            to += 1;
        }
        while to < self.chars.len() && !self.chars[to].is_whitespace() {
            to += 1;
        }
        to
    }

    pub fn place(&mut self, row: usize, col: usize, room: usize) {
        let Some(&(start, end)) = self.shown_lines().get(row) else {
            self.at = self.chars.len();
            return;
        };
        let from = if (start..=end).contains(&self.at) {
            self.first_shown(start, room)
        } else {
            start
        };
        let mut used = 0;
        self.at = end;
        for index in from..end {
            used += width(self.chars[index]);
            if used > col {
                self.at = index;
                return;
            }
        }
    }

    pub fn prompt_width(&self) -> usize {
        UnicodeWidthStr::width(self.prompt)
    }

    pub fn rows(&self) -> usize {
        self.shown_lines().len()
    }

    fn line_start(&self, at: usize) -> usize {
        self.chars[..at]
            .iter()
            .rposition(|c| *c == '\n')
            .map_or(0, |newline| newline + 1)
    }

    fn line_end(&self, at: usize) -> usize {
        self.chars[at..]
            .iter()
            .position(|c| *c == '\n')
            .map_or(self.chars.len(), |newline| at + newline)
    }

    fn lines(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut start = 0;
        loop {
            let end = self.line_end(start);
            out.push((start, end));
            if end == self.chars.len() {
                return out;
            }
            start = end + 1;
        }
    }

    fn shown_lines(&self) -> Vec<(usize, usize)> {
        let lines = self.lines();
        let cursor_line = lines
            .iter()
            .position(|(start, end)| (start..=end).contains(&&self.at))
            .unwrap_or(0);
        let top = cursor_line.saturating_sub(self.fits - 1);
        lines.into_iter().skip(top).take(self.fits).collect()
    }

    fn first_shown(&self, start: usize, room: usize) -> usize {
        let mut used = 1;
        let mut from = self.at;
        while from > start {
            used += width(self.chars[from - 1]);
            if used > room {
                break;
            }
            from -= 1;
        }
        from
    }

    pub fn view(&self, tones: Tones, room: usize) -> Vec<Span<'static>> {
        self.view_lines(tones, room)
            .into_iter()
            .next()
            .map(|line| line.spans)
            .unwrap_or_default()
    }

    pub fn view_lines(&self, tones: Tones, room: usize) -> Vec<Line<'static>> {
        if self.chars.is_empty() {
            let mut rest = self.placeholder.chars();
            let first = rest.next().unwrap_or(' ');
            return vec![Line::from(vec![
                span(tones.text(), self.prompt),
                span(tones.selected(), first.to_string()),
                span(tones.muted(), rest.collect::<String>()),
            ])];
        }
        let gap = " ".repeat(self.prompt_width());
        self.shown_lines()
            .into_iter()
            .enumerate()
            .map(|(row, (start, end))| {
                let lead = if row == 0 {
                    self.prompt.to_owned()
                } else {
                    gap.clone()
                };
                let mut out = vec![span(tones.text(), lead)];
                out.extend(self.line_spans(tones, room, start, end));
                Line::from(out)
            })
            .collect()
    }

    fn line_spans(
        &self,
        tones: Tones,
        room: usize,
        start: usize,
        end: usize,
    ) -> Vec<Span<'static>> {
        let here = (start..=end).contains(&self.at);
        let from = if here {
            self.first_shown(start, room)
        } else {
            start
        };
        let mut before = String::new();
        let mut after = String::new();
        let mut cursor = None;
        let mut used = 0;
        for index in from..end {
            let c = shown(self.chars[index]);
            used += width(c);
            if used > room {
                break;
            }
            match (here, index.cmp(&self.at)) {
                (true, std::cmp::Ordering::Less) => before.push(c),
                (true, std::cmp::Ordering::Equal) => cursor = Some(c),
                _ => after.push(c),
            }
        }
        let mut out = vec![span(tones.text(), before)];
        if here {
            let mark = cursor.unwrap_or(' ').to_string();
            out.push(span(tones.selected(), mark));
        }
        out.push(span(tones.text(), after));
        out
    }
}

fn shown(c: char) -> char {
    if c == '\t' { ' ' } else { c }
}

fn width(c: char) -> usize {
    UnicodeWidthChar::width(shown(c)).unwrap_or(0)
}
