use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::paint::{Tones, cut, span, width, wrap};
use super::picture::{self, Pixel, Rows};
use crate::plan::{Block, Kind};

pub(super) type Kept = BTreeMap<(PathBuf, usize), Option<Rows>>;

#[derive(Clone, Copy)]
pub(super) struct Pictures<'a> {
    pub dir: Option<&'a Path>,
    pub kept: &'a Kept,
    pub spare: bool,
}

fn padded(text: &str, room: usize) -> String {
    let short = cut(text, room);
    let gap = room.saturating_sub(width(&short));
    format!("{short}{}", " ".repeat(gap))
}

fn text_lines(style: Style, text: &str, room: usize) -> Vec<Line<'static>> {
    wrap(text, room)
        .into_iter()
        .map(|line| Line::from(span(style, line)))
        .collect()
}

pub(super) fn block_lines(
    tones: Tones,
    block: &Block,
    room: usize,
    pictures: Pictures<'_>,
) -> Vec<Line<'static>> {
    match block.kind {
        Kind::Heading if block.level == 1 => vec![
            Line::from(span(tones.bold(), cut(&block.text, room).to_uppercase())),
            Line::from(span(
                tones.muted(),
                "━".repeat(room.min(width(&block.text))),
            )),
        ],
        Kind::Heading => vec![Line::from(span(
            tones.accent().add_modifier(Modifier::BOLD),
            cut(&block.text, room),
        ))],
        Kind::Item => wrap(&block.text, room.saturating_sub(2))
            .into_iter()
            .enumerate()
            .map(|(index, line)| {
                let mark = if index == 0 {
                    span(tones.accent(), "• ")
                } else {
                    Span::raw("  ")
                };
                Line::from(vec![mark, span(tones.text(), line)])
            })
            .collect(),
        Kind::Code => block
            .text
            .split('\n')
            .map(|line| {
                Line::from(span(
                    tones.muted(),
                    format!("│ {}", cut(line, room.saturating_sub(2))),
                ))
            })
            .collect(),
        Kind::Table => table_lines(tones, &block.rows, room),
        Kind::Flow => flow_lines(tones, &block.nodes, room),
        Kind::Image => image_lines(tones, &block.src, &block.text, room, pictures),
        Kind::Para => text_lines(tones.text(), &block.text, room),
    }
}

fn record_lines(tones: Tones, rows: &[Vec<String>], room: usize) -> Vec<Line<'static>> {
    let Some((names, records)) = rows.split_first() else {
        return Vec::new();
    };
    if records.is_empty() {
        return names
            .iter()
            .flat_map(|name| text_lines(tones.bold(), name, room))
            .collect();
    }
    let mut out = Vec::new();
    for (n, record) in records.iter().enumerate() {
        if n > 0 {
            out.push(Line::default());
        }
        let mut cells = record.iter().zip(
            names
                .iter()
                .map(String::as_str)
                .chain(std::iter::repeat("")),
        );
        if let Some((first, _)) = cells.next() {
            out.extend(text_lines(tones.bold(), first, room));
        }
        for (cell, name) in cells {
            let said = if name.is_empty() {
                cell.clone()
            } else {
                format!("{name}: {cell}")
            };
            for (index, line) in wrap(&said, room.saturating_sub(4)).into_iter().enumerate() {
                let lead = if index == 0 { "  " } else { "    " };
                out.push(Line::from(vec![Span::raw(lead), span(tones.text(), line)]));
            }
        }
    }
    out
}

pub(super) fn table_lines(tones: Tones, rows: &[Vec<String>], room: usize) -> Vec<Line<'static>> {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if cols == 0 {
        return Vec::new();
    }
    let mut widths = vec![0usize; cols];
    for row in rows {
        for (at, cell) in row.iter().enumerate() {
            widths[at] = widths[at].max(width(cell));
        }
    }
    if widths.iter().sum::<usize>() + 3 * cols + 1 > room {
        return record_lines(tones, rows, room);
    }
    let rule = |left: &str, mid: &str, right: &str| {
        let parts: Vec<String> = widths.iter().map(|wide| "─".repeat(wide + 2)).collect();
        Line::from(span(
            tones.muted(),
            format!("{left}{}{right}", parts.join(mid)),
        ))
    };
    let mut out = vec![rule("┌", "┬", "┐")];
    for (n, row) in rows.iter().enumerate() {
        let style = if n == 0 {
            tones.accent().add_modifier(Modifier::BOLD)
        } else {
            tones.text()
        };
        let mut line = vec![span(tones.muted(), "│")];
        for (at, wide) in widths.iter().enumerate() {
            let cell = row.get(at).map_or("", String::as_str);
            line.push(span(style, format!(" {} ", padded(cell, *wide))));
            line.push(span(tones.muted(), "│"));
        }
        out.push(Line::from(line));
        if n == 0 {
            out.push(rule("├", "┼", "┤"));
        }
    }
    out.push(rule("└", "┴", "┘"));
    out
}

fn flow_lines(tones: Tones, nodes: &[String], room: usize) -> Vec<Line<'static>> {
    let need: usize = nodes.iter().map(|node| width(node) + 9).sum();
    if need <= room + 5 {
        let (mut top, mut mid, mut bottom) = (Vec::new(), Vec::new(), Vec::new());
        for (index, node) in nodes.iter().enumerate() {
            let wide = width(node) + 2;
            top.push(span(tones.accent(), format!("╭{}╮", "─".repeat(wide))));
            mid.push(span(tones.accent(), "│"));
            mid.push(span(tones.text(), format!(" {node} ")));
            mid.push(span(tones.accent(), "│"));
            bottom.push(span(tones.accent(), format!("╰{}╯", "─".repeat(wide))));
            if index + 1 < nodes.len() {
                top.push(Span::raw("     "));
                mid.push(span(tones.muted(), " ──▶ "));
                bottom.push(Span::raw("     "));
            }
        }
        return vec![Line::from(top), Line::from(mid), Line::from(bottom)];
    }
    let mut out = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        out.push(Line::from(vec![
            span(tones.accent(), "▢ "),
            span(tones.text(), cut(node, room.saturating_sub(2))),
        ]));
        if index + 1 < nodes.len() {
            out.push(Line::from(span(tones.muted(), "↓")));
        }
    }
    out
}

fn colour(pixel: Pixel) -> Color {
    Color::Rgb(pixel[0], pixel[1], pixel[2])
}

pub(super) fn picture_width(room: usize) -> usize {
    room.clamp(1, picture::WIDEST)
}

fn image_lines(
    tones: Tones,
    src: &str,
    alt: &str,
    room: usize,
    pictures: Pictures<'_>,
) -> Vec<Line<'static>> {
    let note = if pictures.spare {
        "  (too many pictures to draw here; b: in the browser)"
    } else {
        "  (b: in the browser)"
    };
    let caption = Line::from(span(
        tones.muted(),
        format!(
            "{}{note}",
            cut(
                &format!("▣ {alt}"),
                room.saturating_sub(width(note) + 1).max(8)
            )
        ),
    ));
    let drawn = pictures
        .dir
        .filter(|_| !pictures.spare)
        .and_then(|dir| picture::named(dir, src))
        .and_then(|path| pictures.kept.get(&(path, picture_width(room))))
        .and_then(Option::as_ref);
    let mut out: Vec<Line<'static>> = drawn
        .into_iter()
        .flatten()
        .map(|row| {
            Line::from(
                row.iter()
                    .map(|(top, bottom)| {
                        Span::styled("▀", Style::new().fg(colour(*top)).bg(colour(*bottom)))
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    out.push(caption);
    out
}
