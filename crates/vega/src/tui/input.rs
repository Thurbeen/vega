use ratatui::text::Span;
use unicode_width::UnicodeWidthChar;

use super::paint::{Tones, span};
use crate::text::clean;

#[derive(Debug)]
pub(super) struct Input {
    prompt: &'static str,
    placeholder: String,
    most: usize,
    chars: Vec<char>,
    at: usize,
}

impl Input {
    pub fn new(prompt: &'static str, placeholder: &str, most: usize) -> Self {
        Self {
            prompt,
            placeholder: clean(placeholder),
            most,
            chars: Vec::new(),
            at: 0,
        }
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
        for c in clean(text).chars() {
            if self.chars.len() >= self.most {
                return;
            }
            self.chars.insert(self.at, c);
            self.at += 1;
        }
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
        self.at = 0;
    }

    pub fn end(&mut self) {
        self.at = self.chars.len();
    }

    pub fn cut_before(&mut self) {
        self.chars.drain(..self.at);
        self.at = 0;
    }

    pub fn cut_after(&mut self) {
        self.chars.truncate(self.at);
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
        while from > 0 && self.chars[from - 1] == ' ' {
            from -= 1;
        }
        while from > 0 && self.chars[from - 1] != ' ' {
            from -= 1;
        }
        from
    }

    fn word_end(&self) -> usize {
        let mut to = self.at;
        while to < self.chars.len() && self.chars[to] == ' ' {
            to += 1;
        }
        while to < self.chars.len() && self.chars[to] != ' ' {
            to += 1;
        }
        to
    }

    pub fn place(&mut self, col: usize, room: usize) {
        let from = self.first_shown(room);
        let mut used = 0;
        self.at = self.chars.len();
        for (index, c) in self.chars.iter().enumerate().skip(from) {
            used += UnicodeWidthChar::width(*c).unwrap_or(0);
            if used > col {
                self.at = index;
                return;
            }
        }
    }

    pub fn prompt_width(&self) -> usize {
        unicode_width::UnicodeWidthStr::width(self.prompt)
    }

    fn first_shown(&self, room: usize) -> usize {
        let mut used = 1;
        let mut from = self.at;
        while from > 0 {
            used += UnicodeWidthChar::width(self.chars[from - 1]).unwrap_or(0);
            if used > room {
                break;
            }
            from -= 1;
        }
        from
    }

    pub fn view(&self, tones: Tones, room: usize) -> Vec<Span<'static>> {
        let mut out = vec![span(tones.text(), self.prompt)];
        if self.chars.is_empty() {
            let mut rest = self.placeholder.chars();
            let first = rest.next().unwrap_or(' ');
            out.push(span(tones.selected(), first.to_string()));
            out.push(span(tones.muted(), rest.collect::<String>()));
            return out;
        }
        let from = self.first_shown(room);
        let mut used = 0;
        let mut after = String::new();
        for (index, c) in self.chars.iter().enumerate().skip(from) {
            used += UnicodeWidthChar::width(*c).unwrap_or(0);
            if used > room {
                break;
            }
            if index == self.at {
                out.push(span(tones.selected(), c.to_string()));
            } else if index < self.at {
                match out.last_mut().filter(|_| index > from) {
                    Some(before) => before.content.to_mut().push(*c),
                    None => out.push(span(tones.text(), c.to_string())),
                }
            } else {
                after.push(*c);
            }
        }
        if self.at == self.chars.len() {
            out.push(span(tones.selected(), " "));
        }
        out.push(span(tones.text(), after));
        out
    }
}
