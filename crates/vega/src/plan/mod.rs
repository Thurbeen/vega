use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::markdown::{self, Block};
use crate::text::clean;

mod review;

pub use review::{APPROVE, Outgoing, Refused, Review, State, WHOLE_QUESTION};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Choice {
    pub key: String,
    pub label: String,
    #[serde(alias = "changes", skip_serializing_if = "String::is_empty")]
    pub then: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct QItem {
    pub id: String,
    #[serde(alias = "title")]
    pub question: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub anchor: String,
    pub options: Vec<Choice>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recommend: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

pub fn clean_items(items: &mut [QItem]) {
    for item in items {
        for field in [
            &mut item.id,
            &mut item.question,
            &mut item.anchor,
            &mut item.recommend,
            &mut item.reason,
        ] {
            *field = clean(field);
        }
        for option in &mut item.options {
            for field in [&mut option.key, &mut option.label, &mut option.then] {
                *field = clean(field);
            }
        }
    }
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
                    then: String::new(),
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
            item.question = title.trim().to_owned();
            item.options = choices(rest);
            item
        })
        .collect()
}

fn usable(item: &QItem) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let keys: BTreeSet<&str> = item.options.iter().map(|o| o.key.as_str()).collect();
    !item.id.is_empty()
        && item.id.chars().all(word)
        && !item.question.trim().is_empty()
        && keys.len() == item.options.len()
        && keys.iter().all(|key| !key.trim().is_empty())
}

pub fn decision(json: &str) -> Option<QItem> {
    let mut item = [serde_json::from_str::<QItem>(json).ok()?];
    clean_items(&mut item);
    let [item] = item;
    usable(&item).then_some(item)
}

pub fn decisions(text: &str) -> Option<Vec<QItem>> {
    let blocks = markdown::parse(text).blocks;
    let list = blocks.iter().find_map(|block| match block {
        Block::Code { lang, text } if lang == "decisions" => Some(text),
        _ => None,
    })?;
    let mut items: Vec<QItem> = serde_json::from_str(list).ok()?;
    clean_items(&mut items);
    let ids: BTreeSet<&str> = items.iter().map(|item| item.id.as_str()).collect();
    let whole = !items.is_empty() && ids.len() == items.len() && items.iter().all(usable);
    whole.then_some(items)
}

pub fn holds_decisions(text: &str) -> bool {
    let blocks = markdown::parse(text).blocks;
    blocks.iter().any(|block| {
        matches!(block, Block::Code { lang, .. } if ["decision", "decisions"].contains(&lang.as_str()))
    })
}

pub fn as_written(text: &str) -> Vec<(String, String)> {
    let blocks = markdown::parse(text).blocks;
    let written = blocks.iter().flat_map(|block| match block {
        Block::Code { lang, text } if lang == "decision" => vec![text.as_str()],
        Block::Code { lang, text } if lang == "decisions" => {
            let list = serde_json::from_str::<Vec<&RawValue>>(text).unwrap_or_default();
            list.into_iter().map(RawValue::get).collect()
        }
        _ => Vec::new(),
    });
    written
        .filter_map(|json| Some((decision(json)?.id, json.to_owned())))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    List,
    Lines,
    Elsewhere,
    Whole,
}

pub fn around(text: &str, asked: &[QItem], source: Source) -> String {
    let repeats = |body: &str| {
        let body = body.to_lowercase();
        asked.iter().any(|item| {
            let id = item.id.to_lowercase();
            let question = item.question.to_lowercase();
            let ends = ['?', '.', ' '];
            body.strip_prefix(question.trim_end_matches(ends))
                .and_then(|rest| rest.trim_start_matches(ends).strip_prefix('('))
                .and_then(|rest| rest.strip_prefix(&id))
                .is_some_and(|rest| rest.starts_with([')', ',']))
        })
    };
    let decides = |line: &str| {
        numbered(line).is_some_and(|(_, body)| source == Source::Lines || repeats(body))
    };
    if source == Source::Whole {
        return String::new();
    }
    let mut in_list = false;
    let mut said = Vec::new();
    for line in text.lines() {
        let fence = line.trim().starts_with("```");
        let opens = source == Source::List && line.trim().trim_start_matches('`') == "decisions";
        if in_list {
            in_list = !fence;
        } else if fence && opens {
            in_list = true;
        } else if !decides(line) {
            said.push(line);
        }
    }
    said.join("\n").trim().to_owned()
}

pub fn named(items: Vec<QItem>) -> Vec<QItem> {
    let mut taken = BTreeSet::new();
    let mut unique = Vec::with_capacity(items.len());
    for (index, mut item) in items.into_iter().enumerate() {
        let wanted = if item.id.is_empty() {
            (index + 1).to_string()
        } else {
            std::mem::take(&mut item.id)
        };
        let mut again = 1;
        item.id.clone_from(&wanted);
        while taken.contains(&item.id) {
            again += 1;
            item.id = format!("{wanted}-{again}");
        }
        taken.insert(item.id.clone());
        unique.push(item);
    }
    unique
}

pub fn place(blocks: Vec<Block>, items: &[QItem]) -> Vec<Block> {
    let asked = |id: &str| items.iter().any(|item| item.id == id);
    let mut placed: Vec<Block> = blocks
        .into_iter()
        .filter(|block| !matches!(block, Block::Decision { id } if !asked(id)))
        .collect();
    for item in items {
        let slot = Block::Decision {
            id: item.id.clone(),
        };
        if !placed.contains(&slot) {
            let at = passage(&placed, &item.anchor).unwrap_or(placed.len());
            placed.insert(at, slot);
        }
    }
    placed
}

fn passage(blocks: &[Block], anchor: &str) -> Option<usize> {
    let needle = anchor.trim_start_matches(['#', ' ']).trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let heading = |block: &Block| matches!(block, Block::Heading { .. });
    let titled = |block: &Block| heading(block) && block.plain().to_lowercase() == needle;
    let slot = |block: &Block| matches!(block, Block::Decision { .. });
    if let Some(at) = blocks.iter().position(titled) {
        let section = blocks[at + 1..].iter().position(heading);
        return Some(section.map_or(blocks.len(), |length| at + 1 + length));
    }
    let at = blocks
        .iter()
        .position(|block| block.plain().to_lowercase().contains(&needle))?;
    let taken = blocks[at + 1..].iter().take_while(|block| slot(block));
    Some(at + 1 + taken.count())
}
