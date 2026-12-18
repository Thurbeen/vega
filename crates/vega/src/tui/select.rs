use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use unicode_width::UnicodeWidthStr;

use super::{Effect, Model, Screen};

type Cell = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Selection {
    anchor: Cell,
    pointer: Cell,
}

impl Selection {
    fn ends(self) -> Option<(Cell, Cell)> {
        let key = |(x, y): Cell| (y, x);
        let (first, last) = if key(self.anchor) <= key(self.pointer) {
            (self.anchor, self.pointer)
        } else {
            (self.pointer, self.anchor)
        };
        (first != last).then_some((first, last))
    }

    fn rows(self, wide: usize) -> Vec<(usize, usize, usize)> {
        let Some(((x0, y0), (x1, y1))) = self.ends() else {
            return Vec::new();
        };
        let last_col = wide.saturating_sub(1);
        (y0..=y1)
            .map(|y| {
                let from = if y == y0 { x0 } else { 0 };
                let to = if y == y1 { x1 } else { last_col };
                (y, from.min(last_col), to.min(last_col))
            })
            .collect()
    }
}

fn row_text(buffer: &Buffer, y: usize, from: usize, to: usize) -> String {
    let mut text = String::new();
    let mut hidden = 0;
    for x in from..=to {
        let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
            break;
        };
        let Some(cell) = buffer.cell((buffer.area.x + x, buffer.area.y + y)) else {
            break;
        };
        if hidden > 0 {
            hidden -= 1;
            continue;
        }
        text.push_str(cell.symbol());
        hidden = cell.symbol().width().saturating_sub(1);
    }
    text.trim_end().to_owned()
}

impl Model {
    pub(super) fn selects(&self) -> bool {
        self.screen == Screen::Main && !self.help
    }

    pub(super) fn start_selection(&mut self, at: Cell) {
        self.selection = self.selects().then_some(Selection {
            anchor: at,
            pointer: at,
        });
    }

    pub(super) fn extend_selection(&mut self, at: Cell) -> bool {
        let Some(selection) = &mut self.selection else {
            return false;
        };
        selection.pointer = at;
        self.dirty = true;
        true
    }

    pub(super) fn end_selection(&mut self) {
        let Some(selection) = self.selection.take().filter(|_| self.selects()) else {
            return;
        };
        let wide = usize::from(self.drawn.area.width);
        let rows = selection.rows(wide);
        if rows.is_empty() {
            return;
        }
        let text = rows
            .into_iter()
            .map(|(y, from, to)| row_text(&self.drawn, y, from, to))
            .collect::<Vec<_>>()
            .join("\n");
        self.copied = Some(text.chars().count());
        self.dirty = true;
        self.out.push(Effect::Copy(text));
    }

    pub(super) fn copied_note(&self) -> Option<String> {
        self.copied.map(|count| match count {
            1 => "Copied 1 character · ".to_owned(),
            count => format!("Copied {count} characters · "),
        })
    }

    pub(super) fn paint_selection(&mut self, buffer: &mut Buffer, area: Rect) {
        self.drawn = buffer.clone();
        let Some(selection) = self.selection.filter(|_| self.selects()) else {
            return;
        };
        for (y, from, to) in selection.rows(usize::from(area.width)) {
            for x in from..=to {
                let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                    continue;
                };
                if let Some(cell) = buffer.cell_mut((area.x + x, area.y + y)) {
                    cell.modifier.insert(Modifier::REVERSED);
                }
            }
        }
    }
}
