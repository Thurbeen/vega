use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::markdown::{self, Block};
use crate::text::clean;

mod prose;
mod review;

pub use prose::{asked_in, choice_from_text, items_from_text};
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

fn is_decisions(lang: &str) -> bool {
    ["decision", "decisions"].contains(&lang)
}

fn listed(json: &str) -> Option<Vec<QItem>> {
    let one = || Some(vec![serde_json::from_str(json).ok()?]);
    let mut items: Vec<QItem> = serde_json::from_str(json).ok().or_else(one)?;
    clean_items(&mut items);
    let ids: BTreeSet<&str> = items.iter().map(|item| item.id.as_str()).collect();
    let whole = !items.is_empty() && ids.len() == items.len() && items.iter().all(usable);
    whole.then_some(items)
}

pub fn decisions(text: &str) -> Option<Vec<QItem>> {
    let blocks = markdown::parse(text).blocks;
    let mut asked: Vec<QItem> = Vec::new();
    for block in &blocks {
        let Block::Code { lang, text } = block else {
            continue;
        };
        let Some(mut items) = listed(text).filter(|_| is_decisions(lang)) else {
            continue;
        };
        items.retain(|item| !asked.contains(item));
        let is_clash = |item: &QItem| asked.iter().any(|one| one.id == item.id);
        if !items.iter().any(is_clash) {
            asked.append(&mut items);
        }
    }
    (!asked.is_empty()).then_some(asked)
}

pub fn holds_decisions(text: &str) -> bool {
    let blocks = markdown::parse(text).blocks;
    blocks
        .iter()
        .any(|block| matches!(block, Block::Code { lang, .. } if is_decisions(lang)))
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
    match source {
        Source::Whole => return String::new(),
        Source::Lines => return prose::around_items(text),
        Source::List | Source::Elsewhere => {}
    }
    let is_asked = |block: &[&str]| {
        let json = block.get(1..block.len().saturating_sub(1));
        let read = json.and_then(|json| listed(&json.join("\n")));
        read.is_some_and(|items| items.iter().all(|item| asked.contains(item)))
    };
    let mut block = Vec::new();
    let mut said = Vec::new();
    for line in text.lines() {
        let fence = line.trim().starts_with("```");
        let opens =
            source == Source::List && is_decisions(line.trim().trim_start_matches('`').trim());
        if !block.is_empty() {
            block.push(line);
            if fence {
                if !is_asked(&block) {
                    said.append(&mut block);
                }
                block.clear();
            }
        } else if fence && opens {
            block.push(line);
        } else if !prose::is_numbered_as(line, repeats) {
            said.push(line);
        }
    }
    said.append(&mut block);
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
