use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::logo;

#[derive(Debug, Clone, Copy)]
pub(super) struct Tones {
    pub colour: bool,
}

impl Tones {
    fn named(self, colour: Color) -> Style {
        if self.colour {
            Style::new().fg(colour)
        } else {
            Style::new()
        }
    }

    pub fn text(self) -> Style {
        Style::new()
    }

    pub fn muted(self) -> Style {
        Style::new().add_modifier(Modifier::DIM)
    }

    pub fn accent(self) -> Style {
        self.named(Color::Cyan)
    }

    pub fn needs(self) -> Style {
        self.named(Color::Yellow)
    }

    pub fn error(self) -> Style {
        self.named(Color::Red)
    }

    pub fn done(self) -> Style {
        self.named(Color::Green)
    }

    pub fn bold(self) -> Style {
        Style::new().add_modifier(Modifier::BOLD)
    }

    pub fn cursor(self) -> Style {
        self.accent().add_modifier(Modifier::BOLD)
    }

    pub fn selected(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED)
    }

    pub fn logo(self, tone: logo::Tone) -> Style {
        match tone {
            logo::Tone::Plain => self.text(),
            logo::Tone::Bold => self.bold(),
            logo::Tone::Dim => self.muted(),
            logo::Tone::Cyan => self.accent(),
            logo::Tone::Yellow => self.needs(),
            logo::Tone::Red => self.error(),
            logo::Tone::BoldRed => self.error().add_modifier(Modifier::BOLD),
            logo::Tone::DimRed => self.error().add_modifier(Modifier::DIM),
        }
    }

    pub fn cells(self, cells: &[logo::Cell]) -> Vec<Span<'static>> {
        cells
            .iter()
            .map(|cell| span(self.logo(cell.tone), cell.glyph.to_string()))
            .collect()
    }
}

pub(super) fn span(style: Style, text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), style)
}

pub(super) fn blank() -> Line<'static> {
    Line::default()
}

pub(super) fn width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

pub(super) fn head(text: &str, room: usize) -> &str {
    let mut used = 0;
    for (at, c) in text.char_indices() {
        used += UnicodeWidthChar::width(c).unwrap_or(0);
        if used > room {
            return &text[..at];
        }
    }
    text
}

pub(super) fn cut(text: &str, room: usize) -> String {
    if room == 0 {
        return String::new();
    }
    if width(text) <= room {
        return text.to_owned();
    }
    format!("{}…", head(text, room - 1))
}

pub(super) fn wrap(text: &str, room: usize) -> Vec<String> {
    let room = room.max(8);
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for mut word in para.split_whitespace() {
            while width(word) > room {
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                let first = head(word, room);
                lines.push(first.to_owned());
                word = &word[first.len()..];
            }
            if line.is_empty() {
                line.push_str(word);
            } else if width(&line) + 1 + width(word) <= room {
                line.push(' ');
                line.push_str(word);
            } else {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            }
        }
        lines.push(line);
    }
    lines
}

pub(super) fn hints(parts: &[(&str, u8)], room: usize) -> String {
    let mut kept: Vec<(&str, u8)> = parts.to_vec();
    let wide = |kept: &[(&str, u8)]| {
        kept.iter().map(|(part, _)| width(part)).sum::<usize>() + 3 * kept.len().saturating_sub(1)
    };
    while kept.len() > 1 && wide(&kept) > room {
        let least = kept.iter().map(|(_, rank)| *rank).max().unwrap_or(0);
        kept.retain(|(_, rank)| *rank != least);
    }
    let texts: Vec<&str> = kept.into_iter().map(|(part, _)| part).collect();
    texts.join(" · ")
}

pub(super) fn clip(line: Line<'static>, room: usize) -> Line<'static> {
    if line.width() <= room {
        return line;
    }
    let mut left = room;
    let mut kept = Vec::new();
    for part in line.spans {
        if left == 0 {
            break;
        }
        let text = head(&part.content, left).to_owned();
        left -= width(&text);
        kept.push(Span::styled(text, part.style));
    }
    Line::from(kept)
}

pub(super) fn pad(mut line: Line<'static>, room: usize) -> Line<'static> {
    let gap = room.saturating_sub(line.width());
    if gap > 0 {
        line.spans.push(Span::raw(" ".repeat(gap)));
    }
    line
}

pub(super) fn indent(by: &str, mut line: Line<'static>) -> Line<'static> {
    line.spans.insert(0, Span::raw(by.to_owned()));
    line
}

pub(super) fn boxed(
    tones: Tones,
    title: &str,
    lines: Vec<Line<'static>>,
    wide: usize,
    edge: Style,
) -> Vec<Line<'static>> {
    let wide = wide.max(6);
    let inner = wide - 2;
    let name = if title.is_empty() {
        String::new()
    } else {
        format!(" {} ", cut(title, inner.saturating_sub(3)))
    };
    let rest = "─".repeat((inner - 1).saturating_sub(width(&name)));
    let mut out = vec![Line::from(vec![
        span(edge, "╭─"),
        span(tones.bold(), name),
        span(edge, format!("{rest}╮")),
    ])];
    for line in lines {
        let mut row = pad(indent(" ", clip(line, inner - 1)), inner);
        row.spans.insert(0, span(edge, "│"));
        row.spans.push(span(edge, "│"));
        out.push(row);
    }
    out.push(Line::from(span(edge, format!("╰{}╯", "─".repeat(inner)))));
    out
}
