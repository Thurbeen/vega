use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Line;
use unicode_width::UnicodeWidthChar;

use super::paint::{blank, boxed, span, wrap};
use super::viewer::Mode;
use super::{Effect, Model, Screen, Who};

const WHEEL: usize = 3;
const MOUSE_ON: &str = "Mouse on: the wheel scrolls, a click chooses and a drag copies. Shift and drag selects as your terminal does. ctrl+t turns it off.";
const MOUSE_OFF: &str = "Mouse off: select text as your terminal does. ctrl+t turns it back on.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Act {
    Key(KeyEvent),
    Need(usize),
    Type(usize),
    Block(usize),
    Item(usize),
    Choice(usize),
    Latest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Zone {
    pub y: usize,
    pub x: usize,
    pub wide: usize,
    pub act: Act,
}

pub(super) type Drawn = (Vec<Line<'static>>, Vec<Zone>);

pub(super) fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn named(word: &str) -> Option<KeyEvent> {
    Some(match word {
        "enter" => press(KeyCode::Enter),
        "esc" => press(KeyCode::Esc),
        "tab" => press(KeyCode::Tab),
        "ctrl+p" => KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL),
        "ctrl+o" => KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
        "ctrl+t" => KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL),
        "F1" => press(KeyCode::F(1)),
        _ => {
            let mut letters = word.chars();
            let letter = letters.next().filter(|c| "ynsrcaxbv?".contains(*c))?;
            if letters.next().is_some() {
                return None;
            }
            press(KeyCode::Char(letter))
        }
    })
}

pub(super) fn buttons(line: &Line<'_>, y: usize, zones: &mut Vec<Zone>) {
    let cells: Vec<(usize, char)> = line
        .spans
        .iter()
        .flat_map(|part| part.content.chars())
        .scan(0, |col, c| {
            let at = *col;
            *col += UnicodeWidthChar::width(c).unwrap_or(0);
            Some((at, c))
        })
        .collect();
    let gap = |from: usize| -> usize {
        let rest = &cells[from..];
        let dot = rest.len() >= 3 && rest[0].1 == ' ' && rest[1].1 == '·' && rest[2].1 == ' ';
        let spaces = rest.iter().take_while(|(_, c)| *c == ' ').count();
        if dot {
            3
        } else if spaces >= 3 || spaces == rest.len() {
            spaces
        } else {
            0
        }
    };
    let mut from = 0;
    while from < cells.len() {
        if matches!(cells[from].1, ' ' | '│') {
            from += 1;
            continue;
        }
        let mut to = from;
        while to < cells.len() && gap(to) == 0 && cells[to].1 != '│' {
            to += 1;
        }
        let text: String = cells[from..to].iter().map(|(_, c)| c).collect();
        let word = text.split_whitespace().next().unwrap_or_default();
        if let Some(key) = named(word) {
            let end = cells.get(to).map_or_else(|| line.width(), |(col, _)| *col);
            zones.push(Zone {
                y,
                x: cells[from].0,
                wide: end - cells[from].0,
                act: Act::Key(key),
            });
        }
        from = to + gap(to).max(1);
    }
}

fn hovers(zone: &Zone) -> bool {
    !matches!(zone.act, Act::Type(_) | Act::Block(_))
}

impl Model {
    fn zone_at(&self, at: (usize, usize)) -> Option<Zone> {
        let hit = |zone: &&Zone| zone.y == at.1 && (zone.x..zone.x + zone.wide).contains(&at.0);
        self.zones.iter().rev().find(hit).copied()
    }

    pub(super) fn keep_zones(&mut self, zones: Vec<Zone>) {
        self.zones = if self.mouse() && !self.help {
            zones
        } else {
            Vec::new()
        };
        self.hover = self.pointer.and_then(|at| self.zone_at(at)).filter(hovers);
    }

    pub(super) fn paint_hover(&self, buffer: &mut Buffer, area: Rect) {
        let Some(zone) = self.hover else {
            return;
        };
        let (Ok(x), Ok(y), Ok(wide)) = (
            u16::try_from(zone.x),
            u16::try_from(zone.y),
            u16::try_from(zone.wide),
        ) else {
            return;
        };
        let row = Rect::new(area.x + x, area.y + y, wide, 1).intersection(area);
        let filled = (row.x..row.right()).rev().find(|&x| {
            buffer
                .cell((x, row.y))
                .is_some_and(|cell| cell.symbol() != " ")
        });
        let Some(last) = filled else {
            return;
        };
        for x in row.x..=last {
            if let Some(cell) = buffer.cell_mut((x, row.y)) {
                cell.modifier.insert(Modifier::UNDERLINED);
            }
        }
    }

    pub(super) fn on_mouse(&mut self, event: MouseEvent, now: Instant) {
        if !self.mouse() {
            return;
        }
        let at = (usize::from(event.column), usize::from(event.row));
        match event.kind {
            MouseEventKind::Drag(MouseButton::Left) if self.extend_selection(at) => {}
            MouseEventKind::Up(MouseButton::Left) => self.end_selection(),
            MouseEventKind::Moved | MouseEventKind::Drag(_) => {
                self.pointer = Some(at);
                let over = self.zone_at(at).filter(hovers);
                if over != self.hover {
                    self.hover = over;
                    self.dirty = true;
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                self.dirty = true;
                (self.selection, self.copied) = (None, None);
                self.wheel(event.kind == MouseEventKind::ScrollUp, now);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.dirty = true;
                self.pointer = Some(at);
                self.copied = None;
                let selects = self.selects();
                self.click(at, now);
                if selects {
                    self.start_selection(at);
                }
            }
            MouseEventKind::Down(_) if self.help => {
                self.dirty = true;
                self.close_help(now);
            }
            MouseEventKind::Down(_) => {
                self.dirty = true;
                self.disarm(now);
            }
            _ => {}
        }
    }

    fn wheel(&mut self, up: bool, now: Instant) {
        if self.help {
            return;
        }
        self.disarm(now);
        let code = if up { KeyCode::Up } else { KeyCode::Down };
        let browsing = self
            .viewer
            .as_ref()
            .is_some_and(|viewer| viewer.mode == Mode::Browse);
        match self.screen {
            Screen::Main => self.scroll_by(up, WHEEL),
            Screen::Plan if browsing => self.on_key(press(code), now),
            Screen::Setup => self.on_key(press(code), now),
            Screen::Plan | Screen::Splash => {}
        }
    }

    fn click(&mut self, at: (usize, usize), now: Instant) {
        if self.help {
            self.close_help(now);
            return;
        }
        let Some(zone) = self.zone_at(at) else {
            let sent = self
                .viewer
                .as_ref()
                .is_some_and(|viewer| viewer.mode == Mode::Sent);
            if self.screen == Screen::Splash || self.screen == Screen::Plan && sent {
                self.on_key(press(KeyCode::Enter), now);
            } else {
                self.disarm(now);
            }
            return;
        };
        let col = at.0.saturating_sub(zone.x);
        let room = self.w.saturating_sub(8).max(10);
        match zone.act {
            Act::Key(key) => self.on_key(key, now),
            Act::Latest => {
                self.disarm(now);
                self.scroll = 0;
            }
            Act::Need(_) | Act::Type(_)
                if self.screen == Screen::Main && !self.perms.is_empty() =>
            {
                self.disarm(now);
            }
            Act::Need(index) => {
                self.disarm(now);
                (self.side_focus, self.side_idx) = (true, index);
                self.open_need(index);
            }
            Act::Type(row) => {
                self.disarm(now);
                match self.screen {
                    Screen::Main => {
                        self.side_focus = false;
                        self.input.place(row, col, room);
                    }
                    Screen::Setup => self.setup.text.place(row, col, room),
                    Screen::Plan => {
                        if let Some(viewer) = &mut self.viewer {
                            viewer.input.place(row, col, room);
                        }
                    }
                    Screen::Splash => {}
                }
            }
            Act::Block(_) | Act::Item(_) => {
                self.disarm(now);
                let Some(viewer) = &mut self.viewer else {
                    return;
                };
                viewer.note.clear();
                match zone.act {
                    Act::Block(block) => viewer.review.select(viewer.rs.sel_from, block),
                    Act::Item(item) => viewer.review.focus(i64::try_from(item).unwrap_or(0)),
                    _ => {}
                }
                viewer.refresh();
            }
            Act::Choice(choice) if choice == self.setup.pick => {
                self.on_key(press(KeyCode::Enter), now);
            }
            Act::Choice(choice) => {
                self.disarm(now);
                self.setup.pick = choice;
            }
        }
    }

    fn disarm(&mut self, now: Instant) {
        self.paused(now);
        self.allowing = None;
        self.setup.armed = None;
        if let Some(viewer) = &mut self.viewer {
            viewer.pending = None;
        }
    }

    pub(super) fn toggle_mouse(&mut self) {
        let on = !self.mouse();
        let _ = self.cfg.home.save_mouse(on);
        (self.pointer, self.hover, self.selection) = (None, None, None);
        self.zones.clear();
        self.out.push(Effect::Mouse(on));
        let said = if on { MOUSE_ON } else { MOUSE_OFF };
        if let Some(viewer) = &mut self.viewer {
            viewer.note = said.to_owned();
        }
        self.say(Who::Note, said);
    }

    pub(super) fn help_view(&self) -> Vec<Line<'static>> {
        let tones = self.tones;
        let wide = self.w.min(96);
        let room = self.h.saturating_sub(5);
        let parts = [
            (
                "Select and copy",
                "Drag over the text: letting go copies it. Or hold Shift and drag, then copy as your terminal does. Or press ctrl+t: the mouse is off and selecting works as usual. ctrl+t turns it back on; the choice is kept.",
            ),
            (
                "Mouse",
                "The wheel scrolls. A click chooses what is underlined under the pointer, and places the cursor where you type. Every click has a key.",
            ),
            (
                "Keys",
                "enter send · shift/alt+enter, ctrl+j, \\+enter new line · PageUp PageDown scroll · tab needs · ctrl+p plan · ctrl+o the real VEGA · ctrl+c leave",
            ),
            (
                "In a plan",
                "↑↓ move · v select · 1-9 pick · tab next · c comment · a ask back · x remove · s send · b browser · esc back",
            ),
        ];
        let sections: Vec<Vec<Line<'static>>> = parts
            .into_iter()
            .map(|(title, text)| {
                let mut lines = vec![Line::from(span(tones.bold(), title))];
                for line in wrap(text, wide.saturating_sub(6)) {
                    lines.push(Line::from(span(tones.text(), format!("  {line}"))));
                }
                lines
            })
            .collect();
        let tall: usize = sections.iter().map(Vec::len).sum();
        let airy = tall + sections.len() <= room;
        let mut body = Vec::new();
        for section in sections {
            body.extend(section);
            if airy {
                body.push(blank());
            }
        }
        body.truncate(room);
        body.push(Line::from(span(
            tones.muted(),
            "Any key or a click closes this · F1 opens it",
        )));
        let mut out = vec![self.header(), blank()];
        out.extend(boxed(tones, "help", body, wide, tones.muted()));
        out
    }
}
