use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Text {
    Html,
    Css,
    Script,
}

impl Text {
    pub(super) fn of(name: &str) -> Option<Self> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        Some(match ext.as_str() {
            "html" | "htm" => Self::Html,
            "css" => Self::Css,
            "js" | "mjs" => Self::Script,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Role {
    Address,
    Import,
    Mapped { name: String },
    Scope,
    Integrity { of: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Named {
    pub(super) at: Range<usize>,
    pub(super) role: Role,
}

struct Attribute {
    name: String,
    whole: Range<usize>,
    value: Range<usize>,
}

const LOADED_LINKS: [&str; 5] = ["stylesheet", "icon", "preload", "modulepreload", "manifest"];
const LEADS_AN_IMPORT: [&str; 4] = ["from", "import", "import(", "importScripts("];

fn find(text: &str, from: usize, what: &str) -> Option<usize> {
    text.get(from..)?.find(what).map(|at| from + at)
}

fn address(at: Range<usize>) -> Named {
    Named {
        at,
        role: Role::Address,
    }
}

fn quoted(text: &str, open: usize) -> Option<Range<usize>> {
    let quote = text[open..].chars().next()?;
    let end = find(text, open + 1, &quote.to_string())?;
    let plain = !text[open + 1..end].contains(char::is_whitespace);
    (plain && end > open + 1).then_some(open + 1..end)
}

fn in_css(text: &str, within: Range<usize>, found: &mut Vec<Named>) {
    let part = &text[..within.end];
    let mut at = within.start;
    while let Some(start) = find(part, at, "url(") {
        at = start + 4;
        let inner = at + (part[at..].len() - part[at..].trim_start().len());
        let named = if part[inner..].starts_with(['"', '\'']) {
            quoted(part, inner)
        } else {
            let Some(end) = find(part, inner, ")") else {
                break;
            };
            Some(inner..inner + part[inner..end].trim_end().len())
        };
        if let Some(named) = named {
            at = named.end;
            found.push(address(named));
        }
    }
    let mut at = within.start;
    while let Some(start) = find(part, at, "@import") {
        at = start + 7;
        let inner = at + (part[at..].len() - part[at..].trim_start().len());
        if part[inner..].starts_with(['"', '\'']) {
            found.extend(quoted(part, inner).map(address));
        }
    }
}

fn names_what_it_imports(clause: &str) -> bool {
    let (mut outside, mut braces) = (String::new(), 0);
    for c in clause.chars() {
        match c {
            '{' => braces += 1,
            '}' => braces -= 1,
            c if braces == 0 => outside.push(c),
            _ => {}
        }
    }
    let is_one = |name: &str| {
        let words: Vec<&str> = name.split_whitespace().collect();
        matches!(words[..], [] | [_] | ["*", "as", _])
    };
    braces == 0 && !clause.trim().is_empty() && outside.replace('*', " * ").split(',').all(is_one)
}

fn is_statement(before: &str, word: &str) -> bool {
    if word.ends_with('(') {
        return true;
    }
    let before = &before[..before.len() - word.len()];
    let start = if word == "from" {
        let of_a_clause =
            |c: char| c.is_alphanumeric() || c.is_whitespace() || "_${},*".contains(c);
        let run = before.trim_end_matches(of_a_clause).len();
        let starts =
            ["import", "export"].map(|start| before[run..].rfind(start).map(|at| (at, start)));
        let Some((at, start)) = starts.into_iter().flatten().max() else {
            return false;
        };
        if !names_what_it_imports(&before[run + at + start.len()..]) {
            return false;
        }
        &before[..run + at]
    } else {
        before
    };
    let line = start.rsplit('\n').next().unwrap_or_default().trim();
    !line.starts_with("//") && !line.starts_with('*') && !line.starts_with("/*")
}

fn leads(before: &str) -> Option<Role> {
    let before = before.trim_end();
    let is_word = |c: char| c.is_alphanumeric() || "_$.".contains(c);
    let ends = |word: &str| {
        before
            .strip_suffix(word)
            .is_some_and(|rest| !rest.ends_with(is_word))
    };
    let led = LEADS_AN_IMPORT.into_iter().find(|word| ends(word));
    if led.is_some_and(|word| is_statement(before, word)) {
        Some(Role::Import)
    } else {
        ends("URL(").then_some(Role::Address)
    }
}

fn in_script(text: &str, within: Range<usize>, found: &mut Vec<Named>) {
    let part = &text[..within.end];
    let quotes = part[within.start..].match_indices(['"', '\'']);
    for (open, _) in quotes.map(|(at, quote)| (within.start + at, quote)) {
        let Some(role) = leads(&part[within.start..open]) else {
            continue;
        };
        let Some(at) = quoted(part, open) else {
            continue;
        };
        let after: String = part[at.end + 1..]
            .chars()
            .filter(|c| !c.is_whitespace())
            .take(16)
            .collect();
        if role == Role::Import || after == ",import.meta.url" {
            found.push(Named { at, role });
        }
    }
}

fn in_import_map(text: &str, within: Range<usize>, found: &mut Vec<Named>) {
    let part = &text[..within.end];
    let mut before: Option<Range<usize>> = None;
    let mut at = within.start;
    while let Some(open) = find(part, at, "\"") {
        let Some(end) = find(part, open + 1, "\"") else {
            return;
        };
        let value = open + 1..end;
        at = end + 1;
        match before.take() {
            Some(key) if part[key.end + 1..open].trim() == ":" => found.push(Named {
                role: Role::Mapped {
                    name: part[key].to_owned(),
                },
                at: value,
            }),
            _ => {
                let scope = &part[value.clone()];
                if scope.starts_with("https://") && scope.ends_with('/') {
                    found.push(Named {
                        at: value.clone(),
                        role: Role::Scope,
                    });
                }
                before = Some(value);
            }
        }
    }
}

fn attributes(text: &str, mut at: usize) -> (Vec<Attribute>, usize) {
    let mut all = Vec::new();
    let skip = |mut at: usize, what: fn(char) -> bool| {
        while let Some(c) = text[at..].chars().next().filter(|c| what(*c)) {
            at += c.len_utf8();
        }
        at
    };
    loop {
        at = skip(at, |c| c.is_whitespace() || c == '/');
        if at >= text.len() || text[at..].starts_with('>') {
            return (all, (at + 1).min(text.len()));
        }
        let start = at;
        at = skip(
            at + text[at..].chars().next().map_or(1, char::len_utf8),
            |c| !c.is_whitespace() && !"=>/".contains(c),
        );
        let name = text[start..at].to_ascii_lowercase();
        let equals = skip(at, char::is_whitespace);
        let mut value = at..at;
        if text[equals..].starts_with('=') {
            let open = skip(equals + 1, char::is_whitespace);
            if text[open..].starts_with(['"', '\'']) {
                let end = find(text, open + 1, &text[open..=open]).unwrap_or(text.len());
                value = (open + 1).min(end)..end;
                at = (end + 1).min(text.len());
            } else {
                at = skip(open, |c| !c.is_whitespace() && c != '>');
                value = open..at;
            }
        }
        all.push(Attribute {
            name,
            whole: start..at,
            value,
        });
    }
}

fn in_srcset(text: &str, within: Range<usize>, found: &mut Vec<Named>) {
    let mut at = within.start;
    loop {
        let rest = &text[at..within.end];
        let start = at + rest.len()
            - rest
                .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
                .len();
        let word = text[start..within.end]
            .split_whitespace()
            .next()
            .unwrap_or_default();
        let named = word.trim_end_matches(',');
        if named.is_empty() {
            return;
        }
        found.push(address(start..start + named.len()));
        at = start + word.len();
        if named.len() == word.len() {
            at = find(&text[..within.end], at, ",").unwrap_or(within.end);
        }
    }
}

fn in_tag(tag: &str, text: &str, attributes: &[Attribute], found: &mut Vec<Named>) {
    let value = |name: &str| {
        let named = attributes.iter().find(|a| a.name == name);
        named.map(|a| text[a.value.clone()].to_ascii_lowercase())
    };
    let rel = value("rel").unwrap_or_default();
    let loads = tag == "link"
        && rel
            .split_whitespace()
            .any(|rel| LOADED_LINKS.contains(&rel));
    let first = found.len();
    for attribute in attributes {
        match attribute.name.as_str() {
            "src" | "poster" if !matches!(tag, "iframe" | "embed") => {
                found.push(address(attribute.value.clone()));
            }
            "href" if loads => found.push(address(attribute.value.clone())),
            "srcset" => in_srcset(text, attribute.value.clone(), found),
            "style" => in_css(text, attribute.value.clone(), found),
            _ => {}
        }
    }
    let integrity = attributes.iter().find(|a| a.name == "integrity");
    if let Some(integrity) = integrity.filter(|_| found.len() > first) {
        found.push(Named {
            at: integrity.whole.clone(),
            role: Role::Integrity { of: first },
        });
    }
}

fn in_html(text: &str) -> (Vec<Named>, Vec<Range<usize>>) {
    let lower = text.to_ascii_lowercase();
    let (mut found, mut scripts) = (Vec::new(), Vec::new());
    let mut at = 0;
    while let Some(open) = find(text, at, "<") {
        if text[open..].starts_with("<!--") {
            at = find(text, open + 4, "-->").map_or(text.len(), |end| end + 3);
            continue;
        }
        let named = lower[open + 1..].split(|c: char| !c.is_ascii_alphanumeric());
        let tag = named.into_iter().next().unwrap_or_default();
        at = open + 1 + tag.len();
        if tag.is_empty() {
            continue;
        }
        let (attributes, inside) = attributes(text, at);
        in_tag(tag, text, &attributes, &mut found);
        at = inside;
        if !matches!(tag, "script" | "style") {
            continue;
        }
        let end = find(&lower, inside, &format!("</{tag}")).unwrap_or(text.len());
        let is_map = attributes
            .iter()
            .any(|a| a.name == "type" && text[a.value.clone()].eq_ignore_ascii_case("importmap"));
        match (tag, is_map) {
            ("style", _) => in_css(text, inside..end, &mut found),
            (_, true) => in_import_map(text, inside..end, &mut found),
            _ => {
                in_script(text, inside..end, &mut found);
                scripts.push(inside..end);
            }
        }
        at = end;
    }
    (found, scripts)
}

pub(super) fn named(text: &str, kind: Text) -> Vec<Named> {
    let whole = 0..text.len();
    let mut found = Vec::new();
    match kind {
        Text::Html => found = in_html(text).0,
        Text::Css => in_css(text, whole, &mut found),
        Text::Script => in_script(text, whole, &mut found),
    }
    found
}

pub(super) fn hosts_in_scripts(text: &str, kind: Text) -> Vec<String> {
    let scripts: Vec<&str> = match kind {
        Text::Html => {
            let within = in_html(text).1;
            within.into_iter().map(|script| &text[script]).collect()
        }
        Text::Css => return Vec::new(),
        Text::Script => vec![text],
    };
    let mut hosts = Vec::new();
    for script in scripts {
        for scheme in ["https://", "http://", "wss://"] {
            for (at, _) in script.match_indices(scheme) {
                if script[..at].ends_with(['"', '\'', '`']) {
                    let rest = &script[at + scheme.len()..];
                    let is_host = |c: char| c.is_ascii_alphanumeric() || ".-:".contains(c);
                    let end = rest.find(|c| !is_host(c)).unwrap_or(rest.len());
                    hosts.push(rest[..end].to_owned());
                }
            }
        }
    }
    hosts.retain(|host| host.contains('.') && host != "www.w3.org");
    hosts
}
