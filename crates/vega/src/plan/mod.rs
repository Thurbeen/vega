use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::text::clean;

mod review;

pub use review::{Outgoing, Refused, Review, State, WHOLE_QUESTION};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Heading,
    #[default]
    Para,
    Item,
    Table,
    Code,
    Flow,
    Image,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Heading => "heading",
            Self::Para => "para",
            Self::Item => "item",
            Self::Table => "table",
            Self::Code => "code",
            Self::Flow => "flow",
            Self::Image => "image",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Block {
    pub kind: Kind,
    #[serde(skip_serializing_if = "is_zero")]
    pub level: usize,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub src: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Choice {
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub changes: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct QItem {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub anchor: String,
    pub options: Vec<Choice>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recommend: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(with = "index")]
    pub block: Option<usize>,
}

pub(crate) mod index {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(at: &Option<usize>, to: S) -> Result<S::Ok, S::Error> {
        match at {
            Some(at) => to.serialize_u64(*at as u64),
            None => to.serialize_i64(-1),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<usize>, D::Error> {
        let at = Option::<i64>::deserialize(from)?;
        Ok(at.and_then(|at| usize::try_from(at).ok()))
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

pub fn clean_items(items: &mut [QItem]) {
    for item in items {
        for field in [
            &mut item.id,
            &mut item.title,
            &mut item.anchor,
            &mut item.recommend,
            &mut item.reason,
        ] {
            *field = clean(field);
        }
        for option in &mut item.options {
            for field in [&mut option.key, &mut option.label, &mut option.changes] {
                *field = clean(field);
            }
        }
    }
}

const FENCE: &str = "```";

pub fn parse(markdown: &str) -> Vec<Block> {
    let unix = markdown.replace("\r\n", "\n");
    let lines: Vec<&str> = unix.split('\n').collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() {
        } else if let Some(lang) = trimmed.strip_prefix(FENCE) {
            let mut body = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with(FENCE) {
                body.push(lines[i]);
                i += 1;
            }
            let text = body.join("\n");
            if lang.trim() == "flow" {
                blocks.push(Block {
                    kind: Kind::Flow,
                    nodes: flow_nodes(&text),
                    text,
                    ..Block::default()
                });
            } else {
                blocks.push(Block {
                    kind: Kind::Code,
                    text,
                    ..Block::default()
                });
            }
        } else if trimmed.starts_with('#') {
            let title = trimmed.trim_start_matches('#');
            blocks.push(Block {
                kind: Kind::Heading,
                level: trimmed.len() - title.len(),
                text: title.trim().to_owned(),
                ..Block::default()
            });
        } else if trimmed.starts_with('|') {
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                let cells = split_row(lines[i]);
                if !is_rule(&cells) {
                    rows.push(cells);
                }
                i += 1;
            }
            i -= 1;
            blocks.push(Block {
                kind: Kind::Table,
                text: table_text(&rows),
                rows,
                ..Block::default()
            });
        } else if let Some((alt, src)) = image_line(trimmed) {
            blocks.push(Block {
                kind: Kind::Image,
                text: alt.to_owned(),
                src: src.to_owned(),
                ..Block::default()
            });
        } else if let Some(item) = list_item(trimmed) {
            blocks.push(Block {
                kind: Kind::Item,
                text: item.trim().to_owned(),
                ..Block::default()
            });
        } else {
            let mut text = trimmed.to_owned();
            while i + 1 < lines.len() && continues(lines[i + 1]) {
                i += 1;
                text.push(' ');
                text.push_str(lines[i].trim());
            }
            blocks.push(Block {
                kind: Kind::Para,
                text,
                ..Block::default()
            });
        }
        i += 1;
    }
    blocks
}

fn list_item(trimmed: &str) -> Option<&str> {
    trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
}

fn image_line(trimmed: &str) -> Option<(&str, &str)> {
    let (alt, rest) = trimmed.strip_prefix("![")?.split_once(']')?;
    let src = rest.strip_prefix('(')?.strip_suffix(')')?;
    let plain = !src.is_empty() && !src.contains(|c: char| c == ')' || is_space(c));
    plain.then_some((alt, src))
}

fn continues(next: &str) -> bool {
    let t = next.trim();
    !t.is_empty()
        && !t.starts_with('#')
        && !t.starts_with('|')
        && !t.starts_with(FENCE)
        && list_item(t).is_none()
        && image_line(t).is_none()
}

fn split_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

fn is_rule(cells: &[String]) -> bool {
    cells
        .iter()
        .all(|cell| cell.trim_matches(['-', ':', ' ']).is_empty())
}

fn table_text(rows: &[Vec<String>]) -> String {
    let lines: Vec<String> = rows.iter().map(|row| row.join(" | ")).collect();
    lines.join("\n")
}

fn flow_nodes(text: &str) -> Vec<String> {
    text.replace('\n', " ")
        .split("->")
        .map(str::trim)
        .filter(|node| !node.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn numbered(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start_matches(is_space);
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (id, rest) = line.split_at(digits);
    let rest = rest.strip_prefix(['.', ')'])?;
    let body = rest.trim_start_matches(is_space);
    (digits > 0 && body.len() < rest.len()).then_some((id, body))
}

fn recommendation(body: &str) -> Option<(usize, &str, &str)> {
    const WORD: &str = "recommend";
    body.char_indices().find_map(|(at, _)| {
        let word = body.get(at..at + WORD.len())?;
        if !word.eq_ignore_ascii_case(WORD) {
            return None;
        }
        let rest = &body[at + WORD.len()..];
        let rest = match rest.get(..2) {
            Some(ed) if ed.eq_ignore_ascii_case("ed") => &rest[2..],
            _ => rest,
        };
        let after = rest.trim_start_matches(is_space);
        if after.len() == rest.len() {
            return None;
        }
        let key = after.get(..1)?;
        if !matches!(key, "A" | "B" | "C" | "D" | "a" | "b" | "c" | "d") {
            return None;
        }
        let reason = &after[1..];
        if reason.starts_with(is_word) {
            return None;
        }
        Some((
            at,
            key,
            reason.trim_start_matches(|c: char| c == ':' || is_space(c)),
        ))
    })
}

fn choice_at(rest: &str, at: usize) -> Option<(char, usize, usize)> {
    let stops = |c: char| matches!(c, ',' | '.' | ';');
    let key = rest[at..]
        .chars()
        .next()
        .filter(|c| matches!(c, 'A'..='D'))?;
    if rest[..at].chars().next_back().is_some_and(is_word) {
        return None;
    }
    let after = &rest[at + 1..];
    let label = after.trim_start_matches(is_space);
    let from = at + 1 + after.len() - label.len();
    match from - at - 1 {
        0 => None,
        spaces if label.is_empty() || label.starts_with(stops) => {
            (spaces > 1).then_some((key, from - 1, from))
        }
        _ => Some((key, from, from + label.find(stops).unwrap_or(label.len()))),
    }
}

fn choices(rest: &str) -> Vec<Choice> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(c) = rest[at..].chars().next() {
        match choice_at(rest, at) {
            Some((key, from, to)) => {
                found.push(Choice {
                    key: key.to_string(),
                    label: rest[from..to].trim().to_owned(),
                    changes: String::new(),
                });
                at = to;
            }
            None => at += c.len_utf8(),
        }
    }
    found
}

pub fn items_from_text(text: &str) -> Vec<QItem> {
    text.split('\n')
        .filter_map(numbered)
        .map(|(id, body)| {
            let mut item = QItem {
                id: id.to_owned(),
                ..QItem::default()
            };
            let mut body = body;
            if let Some((at, key, reason)) = recommendation(body) {
                item.recommend = key.to_owned();
                item.reason = reason.strip_suffix('.').unwrap_or(reason).trim().to_owned();
                body = body[..at].trim();
            }
            let (title, rest) = body.split_once(':').unwrap_or((body, ""));
            item.title = title.trim().to_owned();
            item.options = choices(rest);
            item
        })
        .collect()
}

pub fn resolve(blocks: &[Block], items: Vec<QItem>) -> Vec<QItem> {
    let mut taken = BTreeSet::new();
    let mut resolved = Vec::with_capacity(items.len());
    for (index, mut item) in items.into_iter().enumerate() {
        let named = if item.id.is_empty() {
            (index + 1).to_string()
        } else {
            std::mem::take(&mut item.id)
        };
        let mut again = 1;
        item.id.clone_from(&named);
        while taken.contains(&item.id) {
            again += 1;
            item.id = format!("{named}-{again}");
        }
        taken.insert(item.id.clone());
        item.block = find(blocks, &item.anchor);
        resolved.push(item);
    }
    resolved
}

pub fn find(blocks: &[Block], anchor: &str) -> Option<usize> {
    let needle = anchor.trim_start_matches(['#', ' ']).trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    blocks
        .iter()
        .position(|b| b.kind == Kind::Heading && b.text.to_lowercase() == needle)
        .or_else(|| {
            blocks
                .iter()
                .position(|b| b.text.to_lowercase().contains(&needle))
        })
}
