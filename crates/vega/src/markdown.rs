use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag};
use serde::Serialize;

use crate::plan::{self, QItem};
use crate::text::clean_lines;

const DEEPEST: usize = 24;
const SYNTAX: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);
const MARKS: [char; 3] = ['*', '_', '~'];
const ENDS_AN_ADDRESS: &str = "<>\"'`|\\";
const ENDS_A_SENTENCE: &str = ".,;:!?*_~)]}";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    Heading {
        level: usize,
        spans: Vec<Span>,
    },
    Para {
        spans: Vec<Span>,
    },
    List {
        #[serde(skip_serializing_if = "Option::is_none")]
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
    Quote {
        blocks: Vec<Block>,
    },
    Code {
        lang: String,
        text: String,
    },
    Table {
        rows: Vec<Vec<Vec<Span>>>,
    },
    Flow {
        nodes: Vec<String>,
    },
    Rule,
    Decision {
        id: String,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Span {
    Text { text: String },
    Code { text: String },
    Strong { spans: Vec<Span> },
    Em { spans: Vec<Span> },
    Struck { spans: Vec<Span> },
    Link { href: String, spans: Vec<Span> },
    Image { alt: String, src: String },
    Break,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub decisions: Vec<QItem>,
}

pub fn plain(spans: &[Span]) -> String {
    let words = |span: &Span| match span {
        Span::Text { text } | Span::Code { text } => text.clone(),
        Span::Strong { spans }
        | Span::Em { spans }
        | Span::Struck { spans }
        | Span::Link { spans, .. } => plain(spans),
        Span::Image { alt, .. } => alt.clone(),
        Span::Break => " ".to_owned(),
    };
    spans.iter().map(words).collect()
}

impl Block {
    pub fn plain(&self) -> String {
        let all = |blocks: &[Block]| {
            let lines: Vec<String> = blocks.iter().map(Self::plain).collect();
            lines.join("\n")
        };
        match self {
            Self::Heading { spans, .. } | Self::Para { spans } => plain(spans),
            Self::List { items, .. } => {
                let lines: Vec<String> = items.iter().map(|item| all(item)).collect();
                lines.join("\n")
            }
            Self::Quote { blocks } => all(blocks),
            Self::Code { text, .. } => text.clone(),
            Self::Table { rows } => {
                let row = |cells: &Vec<Vec<Span>>| {
                    let cells: Vec<String> = cells.iter().map(|cell| plain(cell)).collect();
                    cells.join(" | ")
                };
                let lines: Vec<String> = rows.iter().map(row).collect();
                lines.join("\n")
            }
            Self::Flow { nodes } => nodes.join(" "),
            Self::Rule | Self::Decision { .. } => String::new(),
        }
    }
}

#[derive(Default)]
struct Gathered {
    blocks: Vec<Block>,
    spans: Vec<Span>,
    items: Vec<Vec<Block>>,
    rows: Vec<Vec<Vec<Span>>>,
    cells: Vec<Vec<Span>>,
}

impl Gathered {
    fn block(&mut self, block: Block) {
        self.end_words();
        self.blocks.push(block);
    }

    fn end_words(&mut self) {
        let spans = std::mem::take(&mut self.spans);
        if !plain(&spans).trim().is_empty() || spans.iter().any(picture) {
            self.blocks.push(Block::Para { spans });
        }
    }

    fn text(&mut self, more: &str) {
        match self.spans.last_mut() {
            Some(Span::Text { text }) => text.push_str(more),
            _ => self.spans.push(Span::Text {
                text: more.to_owned(),
            }),
        }
    }

    fn whole(mut self) -> Vec<Block> {
        self.end_words();
        self.blocks
    }
}

fn picture(span: &Span) -> bool {
    matches!(span, Span::Image { .. })
}

struct Reader<'a> {
    events: Parser<'a>,
    pictures: Vec<String>,
    decisions: Vec<QItem>,
    taken: BTreeSet<String>,
    plan: bool,
    keeps_lines: bool,
}

impl Reader<'_> {
    fn gather(&mut self, depth: usize) -> Gathered {
        let mut into = Gathered::default();
        let mut flattened = 0usize;
        while let Some(event) = self.events.next() {
            match event {
                Event::Start(_) if depth >= DEEPEST => flattened += 1,
                Event::Start(tag) => {
                    let inner = self.gather(depth + 1);
                    self.add(tag, inner, &mut into);
                }
                Event::End(_) if flattened > 0 => flattened -= 1,
                Event::End(_) => break,
                Event::Code(text) => into.spans.push(Span::Code {
                    text: text.into_string(),
                }),
                Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                    into.text(&text);
                }
                Event::SoftBreak if self.keeps_lines => into.spans.push(Span::Break),
                Event::SoftBreak => into.text(" "),
                Event::HardBreak => into.spans.push(Span::Break),
                Event::Rule => into.block(Block::Rule),
                Event::TaskListMarker(done) => into.text(if done { "☑ " } else { "☐ " }),
                Event::FootnoteReference(name) => into.text(&format!("[^{name}]")),
                Event::InlineMath(text) | Event::DisplayMath(text) => into.text(&text),
            }
        }
        into
    }

    fn add(&mut self, tag: Tag<'_>, inner: Gathered, into: &mut Gathered) {
        match tag {
            Tag::Heading { level, .. } => into.block(Block::Heading {
                level: depth_of(level),
                spans: inner.spans,
            }),
            Tag::CodeBlock(kind) => {
                let text = plain(&inner.spans);
                let block = self.fenced(kind, text.trim_end_matches('\n').to_owned());
                into.block(block);
            }
            Tag::BlockQuote(_) => into.block(Block::Quote {
                blocks: inner.whole(),
            }),
            Tag::List(start) => into.block(Block::List {
                start,
                items: inner.items,
            }),
            Tag::Item => into.items.push(inner.whole()),
            Tag::Table(_) => into.block(Block::Table { rows: inner.rows }),
            Tag::TableHead | Tag::TableRow => into.rows.push(inner.cells),
            Tag::TableCell => into.cells.push(inner.spans),
            Tag::Emphasis => into.spans.push(Span::Em { spans: inner.spans }),
            Tag::Strong => into.spans.push(Span::Strong { spans: inner.spans }),
            Tag::Strikethrough => into.spans.push(Span::Struck { spans: inner.spans }),
            Tag::Link { dest_url, .. } if may_open(&dest_url) => into.spans.push(Span::Link {
                href: dest_url.into_string(),
                spans: inner.spans,
            }),
            Tag::Link { .. } => into.spans.extend(inner.spans),
            Tag::Image { dest_url, .. } => {
                self.pictures.push(dest_url.to_string());
                into.spans.push(Span::Image {
                    alt: plain(&inner.spans),
                    src: dest_url.into_string(),
                });
            }
            _ => {
                into.end_words();
                into.blocks.extend(inner.whole());
            }
        }
    }

    fn fenced(&mut self, kind: CodeBlockKind<'_>, text: String) -> Block {
        let lang = match kind {
            CodeBlockKind::Fenced(info) => info
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_owned(),
            CodeBlockKind::Indented => String::new(),
        };
        if lang == "flow" {
            return Block::Flow {
                nodes: flow_nodes(&text),
            };
        }
        if self.plan && lang == "decision" {
            let item = plan::decision(&text)
                .filter(|item| self.taken.insert(item.id.clone()))
                .unwrap_or_else(|| self.unreadable(&text));
            let id = item.id.clone();
            self.decisions.push(item);
            return Block::Decision { id };
        }
        Block::Code { lang, text }
    }

    fn unreadable(&mut self, block: &str) -> QItem {
        let mut place = self.decisions.len() + 1;
        while !self.taken.insert(format!("unreadable-{place}")) {
            place += 1;
        }
        QItem {
            id: format!("unreadable-{place}"),
            question: format!(
                "VEGA cannot read this decision. Answer it in your own words: {}",
                clean_lines(block.trim())
            ),
            ..QItem::default()
        }
    }
}

fn depth_of(level: HeadingLevel) -> usize {
    level as usize
}

fn may_open(href: &str) -> bool {
    let before_path = href.split(['/', '?', '#']).next().unwrap_or_default();
    match before_path.split_once(':') {
        Some((scheme, _)) => ["http", "https"]
            .iter()
            .any(|web| scheme.eq_ignore_ascii_case(web)),
        None => !href.is_empty(),
    }
}

fn flow_nodes(text: &str) -> Vec<String> {
    text.replace('\n', " ")
        .split("->")
        .map(str::trim)
        .filter(|node| !node.is_empty())
        .map(str::to_owned)
        .collect()
}

fn bare_addresses(markdown: &str) -> Vec<Range<usize>> {
    let mut addresses = Vec::new();
    let mut read_to = 0;
    for (at, _) in markdown.match_indices("://") {
        let before = &markdown.as_bytes()[..at];
        let is_web = [&b"http"[..], b"https"].iter().any(|web| {
            before
                .len()
                .checked_sub(web.len())
                .is_some_and(|from| before[from..].eq_ignore_ascii_case(web))
        });
        if at < read_to || !is_web {
            continue;
        }
        let rest = &markdown[at..];
        let ends = |&(n, c): &(usize, char)| {
            c.is_whitespace() || ENDS_AN_ADDRESS.contains(c) || rest[n..].starts_with("](")
        };
        let end = rest
            .char_indices()
            .find(ends)
            .map_or(rest.len(), |(n, _)| n);
        read_to = at + end;
        let address = rest[..end].trim_end_matches(|c| ENDS_A_SENTENCE.contains(c));
        addresses.push(at..at + address.len());
    }
    addresses
}

#[derive(Default)]
struct Written {
    as_it_is: Vec<Range<usize>>,
    opened_at: BTreeMap<usize, usize>,
}

fn written(markdown: &str) -> Written {
    let mut written = Written::default();
    for (event, range) in Parser::new_ext(markdown, SYNTAX).into_offset_iter() {
        match event {
            Event::Start(Tag::Strong | Tag::Emphasis | Tag::Strikethrough) => {
                let closing = match event {
                    Event::Start(Tag::Emphasis) => 1,
                    Event::Start(Tag::Strikethrough) if !markdown[..range.end].ends_with("~~") => 1,
                    _ => 2,
                };
                written.opened_at.insert(range.end - closing, range.start);
            }
            Event::Start(
                Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::Link { .. } | Tag::Image { .. },
            )
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_) => written.as_it_is.push(range),
            _ => {}
        }
    }
    written
}

fn with_whole_addresses(markdown: &str) -> Cow<'_, str> {
    let mut addresses = bare_addresses(markdown);
    addresses.retain(|address| markdown[address.clone()].contains(MARKS));
    if addresses.is_empty() {
        return Cow::Borrowed(markdown);
    }
    let Written {
        as_it_is,
        opened_at,
    } = written(markdown);
    let mut as_it_is = as_it_is.into_iter().peekable();
    let mut kept_to = 0;
    let mut from = 0;
    let mut whole = String::with_capacity(markdown.len());
    for address in addresses {
        for (n, _) in markdown[address.clone()].match_indices(MARKS) {
            let mark = address.start + n;
            while let Some(range) = as_it_is.next_if(|range| range.start <= mark) {
                kept_to = kept_to.max(range.end);
            }
            let closes_what_is_around = opened_at
                .get(&mark)
                .is_some_and(|opened| *opened < address.start);
            if closes_what_is_around {
                break;
            }
            if mark >= kept_to {
                whole.push_str(&markdown[from..mark]);
                whole.push('\\');
                from = mark;
            }
        }
    }
    whole.push_str(&markdown[from..]);
    Cow::Owned(whole)
}

fn read(markdown: &str, plan: bool, keeps_lines: bool) -> (Gathered, Reader<'_>) {
    let mut reader = Reader {
        events: Parser::new_ext(markdown, SYNTAX),
        pictures: Vec::new(),
        decisions: Vec::new(),
        taken: BTreeSet::new(),
        plan,
        keeps_lines,
    };
    let gathered = reader.gather(0);
    (gathered, reader)
}

fn document(markdown: &str, plan: bool, keeps_lines: bool) -> Document {
    let markdown = with_whole_addresses(markdown);
    let (gathered, reader) = read(&markdown, plan, keeps_lines);
    Document {
        blocks: gathered.whole(),
        decisions: reader.decisions,
    }
}

pub fn parse(markdown: &str) -> Document {
    document(markdown, false, false)
}

pub fn parse_message(markdown: &str) -> Document {
    document(markdown, false, true)
}

pub fn parse_plan(markdown: &str) -> Document {
    document(markdown, true, false)
}

pub fn pictures(markdown: &str) -> Vec<String> {
    read(markdown, false, false).1.pictures
}
