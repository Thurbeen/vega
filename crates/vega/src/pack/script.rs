use std::ops::Range;

use super::named::{Named, Role, quoted};

const LONGEST_COMMENT: usize = 4096;
const STARTS: [&str; 3] = ["import", "export", "URL("];
const START_A_STATEMENT: [&str; 2] = ["import", "export"];

fn is_of_a_name(c: char) -> bool {
    c.is_alphanumeric() || "_$".contains(c)
}

fn first(text: &str, at: usize) -> Option<char> {
    text[at..].chars().next()
}

fn end_of(text: &str, at: usize, close: &str) -> Option<usize> {
    let limit = text.floor_char_boundary(at + LONGEST_COMMENT);
    text[at..limit].find(close).map(|i| at + i + close.len())
}

fn past_blanks(text: &str, mut at: usize) -> Option<usize> {
    loop {
        let rest = text[at..].trim_start();
        at = text.len() - rest.len();
        if rest.starts_with("/*") {
            at = end_of(text, at + 2, "*/")?;
        } else if rest.starts_with("//") {
            at = end_of(text, at, "\n")?;
        } else {
            return Some(at);
        }
    }
}

fn past_name(text: &str, at: usize) -> usize {
    let rest = &text[at..];
    at + rest.find(|c| !is_of_a_name(c)).unwrap_or(rest.len())
}

fn past_braces(text: &str, open: usize) -> Option<usize> {
    let mut at = open + 1;
    loop {
        at = past_blanks(text, at)?;
        at = match first(text, at)? {
            '}' => return Some(at + 1),
            ',' => at + 1,
            '"' | '\'' => quote_end(text, at)?,
            c if is_of_a_name(c) => past_name(text, at),
            _ => return None,
        };
    }
}

fn is_binding(words: &[&str]) -> bool {
    matches!(words, [] | [_] | ["*", "as", _])
}

fn after_from(text: &str, mut at: usize) -> Option<usize> {
    let mut words = Vec::new();
    let mut brings = false;
    loop {
        at = past_blanks(text, at)?;
        match first(text, at)? {
            '{' => {
                at = past_braces(text, at)?;
                brings = true;
            }
            ',' if is_binding(&words) => {
                words.clear();
                at += 1;
            }
            '*' if words.is_empty() => {
                words.push("*");
                brings = true;
                at += 1;
            }
            '"' | '\'' if words == ["*", "as"] => {
                at = quote_end(text, at)?;
                words.push("a quoted name");
            }
            c if is_of_a_name(c) => {
                let end = past_name(text, at);
                let word = &text[at..end];
                if START_A_STATEMENT.contains(&word) {
                    return None;
                }
                let next = past_blanks(text, end)?;
                if word == "from" && brings && matches!(first(text, next), Some('"' | '\'')) {
                    return (is_binding(&words) || words == ["*"]).then_some(next);
                }
                if words.len() == 3 {
                    return None;
                }
                brings = true;
                words.push(word);
                at = end;
            }
            _ => return None,
        }
    }
}

fn quote_end(text: &str, open: usize) -> Option<usize> {
    Some(open + 1 + text[open + 1..].find(&text[open..=open])? + 1)
}

fn opening_quote(text: &str, word: &str, at: usize) -> Option<usize> {
    let is_quote = |at: &usize| matches!(first(text, *at), Some('"' | '\'' | '`'));
    let after = at + word.len();
    if word == "URL(" {
        return past_blanks(text, after).filter(is_quote);
    }
    if word == "import" && text[after..].starts_with("Scripts(") {
        return past_blanks(text, after + "Scripts(".len()).filter(is_quote);
    }
    if first(text, after).is_some_and(is_of_a_name) {
        return None;
    }
    let next = past_blanks(text, after)?;
    match (word, first(text, next)?) {
        ("import", '"' | '\'') => Some(next),
        ("import", '(') => past_blanks(text, next + 1).filter(is_quote),
        ("export", c) if !"{*".contains(c) => None,
        _ => after_from(text, next),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Code,
    PerhapsComment,
    Comment,
}

#[derive(Default)]
struct Comments {
    at: usize,
    line: usize,
    is_marked: bool,
    is_open: bool,
    closed_on_this_line: bool,
}

impl Comments {
    fn place(&mut self, text: &str, to: usize) -> Place {
        let raw = text.as_bytes();
        while self.at < to {
            match &raw[self.at..] {
                [b'\n', ..] => {
                    self.line = self.at + 1;
                    self.is_marked = false;
                    self.closed_on_this_line = false;
                }
                [b':', b'/', b'/', ..] => self.at += 2,
                [b'/', b'/', ..] => self.is_marked = true,
                [b'/', b'*', ..] => (self.is_marked, self.is_open) = (true, true),
                [b'*', b'/', ..] => (self.is_open, self.closed_on_this_line) = (false, true),
                _ => {}
            }
            self.at += 1;
        }
        let line = text[self.line..].trim_start();
        let starts_in_a_block = line.starts_with("/*") || line.starts_with('*');
        let in_a_block = self.is_open && starts_in_a_block && !self.closed_on_this_line;
        if in_a_block || line.starts_with("//") {
            Place::Comment
        } else if self.is_marked || self.is_open {
            Place::PerhapsComment
        } else {
            Place::Code
        }
    }
}

pub(super) fn in_script(text: &str, within: Range<usize>, found: &mut Vec<Named>) {
    let part = &text[within.clone()];
    let mut starts: Vec<(usize, &str)> = STARTS
        .into_iter()
        .flat_map(|word| part.match_indices(word))
        .collect();
    starts.sort_unstable();
    let mut comments = Comments::default();
    for (start, word) in starts {
        let before = part[..start].chars().next_back();
        let is_member = before == Some('.') && !part[..start].ends_with("...");
        if before.is_some_and(is_of_a_name) || is_member {
            continue;
        }
        let place = comments.place(part, start);
        if place == Place::Comment {
            continue;
        }
        let Some(at) = opening_quote(part, word, start).and_then(|open| quoted(part, open)) else {
            continue;
        };
        let role = if word == "URL(" {
            let after = part[at.end + 1..].chars().filter(|c| !c.is_whitespace());
            if !after.take(16).eq(",import.meta.url".chars()) {
                continue;
            }
            Role::Address
        } else {
            Role::Import {
                perhaps_a_comment: place == Place::PerhapsComment,
            }
        };
        let at = within.start + at.start..within.start + at.end;
        found.push(Named { at, role });
    }
}
