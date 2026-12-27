use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::blocks::table_lines;
use super::paint::{Tones, head, span, width};
use crate::text::clean_lines;

const LEAST: usize = 8;
const TAB: &str = "    ";

pub(super) fn markdown(tones: Tones, text: &str, room: usize) -> Vec<Line<'static>> {
    let mut page = Page::new(tones, room);
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(text, options);
    let mut unread: Vec<(String, Range<usize>)> = parser
        .reference_definitions()
        .iter()
        .map(|(name, said)| (name.to_lowercase(), said.span.clone()))
        .collect();
    let events: Vec<_> = parser.into_offset_iter().collect();
    for (event, _) in &events {
        if let Event::Start(Tag::Link { id, .. } | Tag::Image { id, .. }) = event {
            unread.retain(|(name, _)| *name != id.to_lowercase());
        }
    }
    unread.sort_by_key(|(_, at)| std::cmp::Reverse(at.start));
    for (event, at) in events {
        while let Some((_, said)) = unread.pop_if(|(_, said)| said.end <= at.start) {
            page.paragraph(&text[said]);
        }
        page.take(event);
    }
    for (_, said) in unread.into_iter().rev() {
        page.paragraph(&text[said]);
    }
    page.flush();
    page.lines
}

#[derive(Debug)]
struct Margin {
    first: Option<Span<'static>>,
    rest: Span<'static>,
}

#[derive(Debug)]
struct Page {
    tones: Tones,
    room: usize,
    lines: Vec<Line<'static>>,
    margins: Vec<Margin>,
    lists: Vec<Option<u64>>,
    styles: Vec<Style>,
    links: Vec<(String, String)>,
    said: Vec<Span<'static>>,
    code: Option<String>,
    rows: Option<Vec<Vec<String>>>,
    apart: bool,
}

impl Page {
    fn new(tones: Tones, room: usize) -> Self {
        Self {
            tones,
            room,
            lines: Vec::new(),
            margins: Vec::new(),
            lists: Vec::new(),
            styles: vec![tones.text()],
            links: Vec::new(),
            said: Vec::new(),
            code: None,
            rows: None,
            apart: false,
        }
    }

    fn paragraph(&mut self, text: &str) {
        self.flush();
        self.write(self.style(), text.trim_end());
        self.flush();
        self.apart = true;
    }

    fn style(&self) -> Style {
        self.styles.last().copied().unwrap_or_default()
    }

    fn within(&mut self, change: impl FnOnce(Style) -> Style) {
        let style = change(self.style());
        self.styles.push(style);
    }

    fn take(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.write(self.style(), &text),
            Event::Code(text) => self.write(self.tones.accent().patch(self.style()), &text),
            Event::Html(text) | Event::InlineHtml(text) => self.write(self.tones.muted(), &text),
            Event::SoftBreak | Event::HardBreak => self.write(self.style(), "\n"),
            Event::TaskListMarker(done) => {
                self.write(self.style(), if done { "[x] " } else { "[ ] " });
            }
            Event::Rule => {
                self.flush();
                let rule = "─".repeat(self.left());
                self.push(Line::from(span(self.tones.muted(), rule)));
                self.apart = true;
            }
            Event::InlineMath(text) | Event::DisplayMath(text) | Event::FootnoteReference(text) => {
                self.write(self.style(), &text);
            }
        }
    }

    fn write(&mut self, style: Style, text: &str) {
        let text = clean_lines(&text.replace('\t', TAB));
        if let Some(code) = &mut self.code {
            code.push_str(&text);
            return;
        }
        if let Some((_, named)) = self.links.last_mut() {
            named.push_str(&text);
        }
        if let Some(cell) = self
            .rows
            .as_mut()
            .and_then(|rows| rows.last_mut()?.last_mut())
        {
            cell.push_str(&text.replace('\n', " "));
        } else {
            self.said.push(span(style, text));
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Heading { .. } => {
                self.flush();
                let style = self.tones.accent().add_modifier(Modifier::BOLD);
                self.styles.push(style);
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.margins.push(Margin {
                    first: None,
                    rest: span(self.tones.muted(), "┃ "),
                });
            }
            Tag::CodeBlock(_) => {
                self.flush();
                self.code = Some(String::new());
            }
            Tag::List(from) => {
                self.flush();
                self.lists.push(from);
            }
            Tag::Item => self.start_item(),
            Tag::Table(_) => {
                self.flush();
                self.rows = Some(Vec::new());
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(rows) = &mut self.rows {
                    rows.push(Vec::new());
                }
            }
            Tag::TableCell => {
                if let Some(row) = self.rows.as_mut().and_then(|rows| rows.last_mut()) {
                    row.push(String::new());
                }
            }
            Tag::Emphasis => self.within(|style| style.add_modifier(Modifier::ITALIC)),
            Tag::Strong => self.within(|style| style.add_modifier(Modifier::BOLD)),
            Tag::Strikethrough => self.within(|style| style.add_modifier(Modifier::CROSSED_OUT)),
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                self.links.push((dest_url.into_string(), String::new()));
                self.within(|style| style.add_modifier(Modifier::UNDERLINED));
            }
            _ => self.flush(),
        }
    }

    fn start_item(&mut self) {
        self.flush();
        let mark = match self.lists.last_mut() {
            Some(Some(number)) => {
                *number += 1;
                format!("{}. ", *number - 1)
            }
            _ => "• ".to_owned(),
        };
        self.margins.push(Margin {
            rest: Span::raw(" ".repeat(width(&mark))),
            first: Some(span(self.tones.accent(), mark)),
        });
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => {
                self.flush();
                self.apart = true;
            }
            TagEnd::Heading(_) => {
                self.flush();
                self.styles.pop();
                self.apart = true;
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.margins.pop();
                self.apart = true;
            }
            TagEnd::CodeBlock => self.end_code(),
            TagEnd::List(_) => {
                self.lists.pop();
                self.apart |= self.lists.is_empty();
            }
            TagEnd::Item => {
                self.flush();
                if self.margins.last().is_some_and(|item| item.first.is_some()) {
                    self.push(Line::default());
                }
                self.margins.pop();
            }
            TagEnd::Table => {
                let rows = self.rows.take().unwrap_or_default();
                for line in table_lines(self.tones, &rows, self.left()) {
                    self.push(line);
                }
                self.apart = true;
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                self.styles.pop();
            }
            TagEnd::Link | TagEnd::Image => {
                self.styles.pop();
                if let Some((address, named)) = self.links.pop()
                    && !address.is_empty()
                    && address != named
                {
                    self.write(self.tones.muted(), &format!(" ({address})"));
                }
            }
            _ => {}
        }
    }

    fn end_code(&mut self) {
        let code = self.code.take().unwrap_or_default();
        let edge = || span(self.tones.muted(), "│ ");
        let room = self.left().saturating_sub(2).max(LEAST);
        let mut drawn = Vec::new();
        for line in code.trim_end_matches('\n').split('\n') {
            let mut rest = line;
            loop {
                let first = head(rest, room);
                rest = &rest[first.len()..];
                drawn.push(Line::from(vec![edge(), span(self.tones.text(), first)]));
                if rest.is_empty() || first.is_empty() {
                    break;
                }
            }
        }
        for line in drawn {
            self.push(line);
        }
        self.apart = true;
    }

    fn left(&self) -> usize {
        let taken: usize = self.margins.iter().map(|margin| margin.rest.width()).sum();
        self.room.saturating_sub(taken).max(LEAST)
    }

    fn push(&mut self, line: Line<'static>) {
        if std::mem::take(&mut self.apart) && !self.lines.is_empty() {
            let bare = self.margins.iter().map(|margin| margin.rest.clone());
            self.lines.push(Line::from(bare.collect::<Vec<_>>()));
        }
        let mut drawn: Vec<Span<'static>> = self
            .margins
            .iter_mut()
            .map(|margin| margin.first.take().unwrap_or_else(|| margin.rest.clone()))
            .collect();
        drawn.extend(line.spans);
        self.lines.push(Line::from(drawn));
    }

    fn flush(&mut self) {
        let said = std::mem::take(&mut self.said);
        if said.iter().all(|part| part.content.trim().is_empty()) {
            return;
        }
        for line in wrapped(&said, self.left()) {
            self.push(line);
        }
    }
}

fn wrapped(said: &[Span<'static>], room: usize) -> Vec<Line<'static>> {
    let mut fold = Fold {
        room,
        lines: Vec::new(),
        line: Line::default(),
        word: Vec::new(),
    };
    for part in said {
        for (index, row) in part.content.split('\n').enumerate() {
            if index > 0 {
                fold.end_word(part.style);
                fold.end_line();
            }
            let mut rest = row;
            while let Some(at) = rest.find(' ') {
                fold.word.push(span(part.style, &rest[..at]));
                fold.end_word(part.style);
                rest = &rest[at + 1..];
            }
            fold.word.push(span(part.style, rest));
        }
    }
    fold.end_word(Style::default());
    fold.end_line();
    while fold.lines.last().is_some_and(|line| line.width() == 0) {
        fold.lines.pop();
    }
    fold.lines
}

struct Fold {
    room: usize,
    lines: Vec<Line<'static>>,
    line: Line<'static>,
    word: Vec<Span<'static>>,
}

impl Fold {
    fn end_line(&mut self) {
        self.lines.push(std::mem::take(&mut self.line));
    }

    fn end_word(&mut self, gap: Style) {
        let word = std::mem::take(&mut self.word);
        let wide: usize = word.iter().map(Span::width).sum();
        if wide == 0 {
            return;
        }
        let used = self.line.width();
        if used > 0 && used + 1 + wide > self.room {
            self.end_line();
        } else if used > 0 {
            self.line.spans.push(span(gap, " "));
        }
        for part in word {
            let mut rest: &str = &part.content;
            while width(rest) + self.line.width() > self.room {
                let first = head(rest, self.room.saturating_sub(self.line.width()));
                if first.is_empty() && self.line.width() == 0 {
                    break;
                }
                self.line.spans.push(span(part.style, first));
                rest = &rest[first.len()..];
                self.end_line();
            }
            if !rest.is_empty() {
                self.line.spans.push(span(part.style, rest));
            }
        }
    }
}
