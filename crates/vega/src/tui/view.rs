use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::Instant;

use crossterm::event::KeyCode;

use ratatui::Frame;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use super::markdown::markdown;
use super::mouse::{Act, Drawn, Zone, buttons, press};
use super::paint::{blank, boxed, cut, hints, indent, span, width, wrap};
use super::{Entry, Model, Screen, Who};
use crate::fleet::{Role, Task};
use crate::text::{clean, clean_lines, count};

pub(super) type Memo = RefCell<HashMap<u64, Rc<[Line<'static>]>>>;

const DRAWN_PER_ENTRY: usize = 4;
const DRAWN_LEAST: usize = 64;
const SPINNER: [&str; 4] = ["◐", "◓", "◑", "◒"];
const HEAD: usize = 2;
const FOOT_UNDER_CARD: usize = 3;
const LEAST_SAID: usize = 3;
const WIDE_ENOUGH: usize = 44;
const TALL_ENOUGH: usize = 14;
const PERMISSION_FRAME: usize = 5;
const CONVERSATION_KEPT: usize = 2;

struct Card {
    lines: Vec<Line<'static>>,
    whole: bool,
}

struct Layout {
    body: usize,
    status: Vec<Line<'static>>,
    card: Option<Card>,
}

pub(super) fn spins(task: &Task) -> bool {
    !matches!(
        task.state().as_str(),
        "asks" | "shipped" | "stuck" | "failed" | "not-applicable" | "held" | "paused" | "idle"
    )
}

impl Model {
    pub fn draw(&mut self, frame: &mut Frame) {
        self.draw_at(frame, Instant::now());
    }

    pub fn draw_at(&mut self, frame: &mut Frame, now: Instant) {
        self.dirty = false;
        if !self.help {
            self.mark_shown(now);
        }
        let area = frame.area();
        (self.w, self.h) = (usize::from(area.width), usize::from(area.height));
        let input_room = if self.perms.is_empty() {
            self.h.saturating_sub(HEAD + 2 + LEAST_SAID)
        } else {
            1
        };
        self.input.fit(input_room);
        if self.screen == Screen::Plan {
            self.want_pictures();
        }
        if self.screen == Screen::Main {
            self.keep_place();
        }
        let (lines, zones) = match self.screen {
            _ if self.help => (self.help_view(), Vec::new()),
            Screen::Splash => (self.splash_view(), Vec::new()),
            Screen::Setup => self.setup_frame(),
            Screen::Main => self.main_frame(),
            Screen::Plan => self.plan_frame(),
        };
        self.keep_zones(zones);
        let buffer = frame.buffer_mut();
        for (y, line) in (area.y..area.bottom()).zip(&lines) {
            buffer.set_line(area.x, y, line, area.width);
        }
        self.paint_hover(buffer, area);
    }

    fn mark_shown(&mut self, now: Instant) {
        let unseen = match self.screen {
            Screen::Main if self.perms.is_empty() || self.shown.is_some() => false,
            Screen::Main => {
                self.shown = Some(now);
                true
            }
            Screen::Setup => self.setup.drawn(now),
            Screen::Plan => self.viewer.as_mut().is_some_and(|viewer| viewer.drawn(now)),
            Screen::Splash => false,
        };
        if unseen {
            self.quiet_since = self.quiet_since.max(now);
        }
    }

    pub(super) fn request_shown_whole(&self) -> bool {
        self.layout().card.is_some_and(|card| card.whole)
    }

    fn glyph(&self, task: &Task) -> Span<'static> {
        let tones = self.tones;
        match task.state().as_str() {
            "asks" => span(tones.needs(), "?"),
            "shipped" => span(tones.done(), "✔"),
            "stuck" | "failed" => span(tones.error(), "✖"),
            "not-applicable" => span(tones.muted(), "–"),
            "held" | "paused" => span(tones.muted(), "⏸"),
            "idle" => span(tones.muted(), "○"),
            _ if self.cfg.still => span(tones.accent(), SPINNER[0]),
            _ => span(
                tones.accent(),
                SPINNER[(self.frame as usize / 3) % SPINNER.len()],
            ),
        }
    }

    pub(super) fn header(&self) -> Line<'static> {
        let tones = self.tones;
        let needs = self.board.needs.len();
        let mut left = vec![Span::raw(" ")];
        left.extend(self.logo_line(self.logo_state()));
        left.push(span(tones.muted(), "  ·  "));
        left.push(span(tones.text(), clean(&self.cfg.home.profile.name)));
        let need_tone = if needs == 0 {
            tones.muted()
        } else {
            tones.needs()
        };
        let mode = if self.mode.is_empty() {
            "default"
        } else {
            &self.mode
        };
        let mut right = vec![
            span(tones.muted(), format!("{} running · ", self.board.running)),
            span(need_tone, format!("{needs} need you")),
            span(tones.muted(), format!(" · {} done", self.board.done)),
            span(
                tones.muted(),
                format!("   {} · {mode} ", clean(&self.agent_name())),
            ),
        ];
        if !self.fleet_err.is_empty() {
            right = vec![
                span(
                    tones.error(),
                    format!("Fleet unreadable: {}", cut(&self.fleet_err, 50)),
                ),
                Span::raw(" "),
            ];
        }
        let used = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();
        if used(&left) + used(&right) > self.w {
            right = vec![span(tones.needs(), format!("{needs} need you "))];
        }
        let gap = self.w.saturating_sub(used(&left) + used(&right)).max(1);
        left.push(Span::raw(" ".repeat(gap)));
        left.extend(right);
        Line::from(left)
    }

    fn said_wide(&self) -> usize {
        self.w.saturating_sub(4).min(104) + 3
    }

    fn keep_place(&mut self) {
        let wide = self.said_wide();
        let total = self.said_tall(wide);
        if self.scroll > 0 && wide != self.said_at {
            self.scroll = total.saturating_sub(self.rewrapped_bottom(wide));
        } else if self.scroll > 0 {
            self.scroll = (self.scroll + total).saturating_sub(self.said_len);
        }
        self.scroll = self.scroll.min(total.saturating_sub(self.layout().body));
        (self.said_len, self.said_at) = (total, wide);
    }

    fn rewrapped_bottom(&self, wide: usize) -> usize {
        let bottom = self.said_len.saturating_sub(self.scroll);
        let (mut before, mut after) = (0, 0);
        for entry in &self.log {
            let was = self.entry(entry, self.said_at).len();
            let is = self.entry(entry, wide).len();
            if before + was >= bottom {
                let into = bottom - before;
                return after + (into * is).div_ceil(was.max(1)).min(is);
            }
            (before, after) = (before + was, after + is);
        }
        after
    }

    pub(super) fn scroll_by(&mut self, up: bool, lines: usize) {
        let most = self
            .said_tall(self.said_wide())
            .saturating_sub(self.layout().body);
        self.scroll = if up {
            (self.scroll + lines).min(most)
        } else {
            self.scroll.min(most).saturating_sub(lines)
        };
    }

    fn conversation(&self, wide: usize, tall: usize) -> Vec<Line<'static>> {
        if self.log.is_empty() {
            let mut hint = self.nothing_said(wide);
            hint.truncate(tall);
            return hint;
        }
        let mut below = self.scroll;
        let mut lines: Vec<Line<'static>> = Vec::new();
        for entry in self.log.iter().rev() {
            let drawn = self.entry(entry, wide);
            let end = drawn.len().saturating_sub(below);
            below = below.saturating_sub(drawn.len());
            lines.extend(drawn[..end].iter().rev().cloned());
            if lines.len() >= tall {
                break;
            }
        }
        lines.truncate(tall);
        lines.reverse();
        lines
    }

    fn nothing_said(&self, wide: usize) -> Vec<Line<'static>> {
        if self.opening_past {
            return Vec::new();
        }
        let hint = "Nothing said yet. Type below, or press alt+n when a worker needs you.";
        wrap(hint, wide.saturating_sub(1))
            .into_iter()
            .map(|line| Line::from(span(self.tones.muted(), line)))
            .collect()
    }

    fn said_tall(&self, wide: usize) -> usize {
        self.log
            .iter()
            .map(|entry| self.entry(entry, wide).len())
            .sum()
    }

    fn entry(&self, entry: &Entry, wide: usize) -> Rc<[Line<'static>]> {
        if entry.who == Who::Arriving {
            return self.entry_lines(entry, wide).into();
        }
        let key = {
            let mut hasher = DefaultHasher::new();
            (entry.who, &entry.text, wide).hash(&mut hasher);
            hasher.finish()
        };
        let mut drawn = self.drawn.borrow_mut();
        if drawn.len() > DRAWN_PER_ENTRY * self.log.len() + DRAWN_LEAST {
            drawn.clear();
        }
        let lines = drawn
            .entry(key)
            .or_insert_with(|| self.entry_lines(entry, wide).into());
        Rc::clone(lines)
    }

    fn entry_lines(&self, entry: &Entry, wide: usize) -> Vec<Line<'static>> {
        let tones = self.tones;
        let mut lines = Vec::new();
        let (mark_style, style, mark) = match entry.who {
            Who::You | Who::Answer => (tones.accent(), tones.accent(), "❯ "),
            Who::Note => (tones.accent(), tones.text(), "◆ "),
            Who::Error => (tones.error(), tones.error(), "✖ "),
            Who::Tools => (tones.muted(), tones.muted(), "▸ "),
            Who::Vega | Who::Arriving => (tones.text(), tones.text(), "  "),
        };
        if matches!(entry.who, Who::Vega | Who::Arriving) {
            lines.extend(
                markdown(tones, &entry.text, wide.saturating_sub(3))
                    .into_iter()
                    .map(|line| indent(mark, line)),
            );
            lines.push(blank());
            return lines;
        }
        let text = if entry.who == Who::Tools {
            tool_calls(&entry.text)
        } else {
            entry.text.clone()
        };
        for (index, line) in wrap(&text, wide.saturating_sub(3)).into_iter().enumerate() {
            let mark = if index == 0 { mark } else { "  " };
            lines.push(Line::from(vec![span(mark_style, mark), span(style, line)]));
        }
        lines.push(blank());
        lines
    }

    fn need_text(&self, index: usize, wide: usize) -> Line<'static> {
        let tones = self.tones;
        let need = &self.board.needs[index];
        let asks = need.kind == "question";
        let style = if asks { tones.needs() } else { tones.error() };
        let mut what = match (asks, need.artifact.is_empty()) {
            (true, true) => "asks".to_owned(),
            (true, false) => format!("asks on its {}", clean(&need.artifact)),
            (false, _) => clean(&need.kind),
        };
        if !asks && !need.text.is_empty() {
            what = format!("{what}: {}", clean(&need.text));
        }
        let mark = if self.side_focus && index == self.side_idx {
            span(tones.cursor(), "▸ ")
        } else if asks {
            span(style, "? ")
        } else {
            span(style, "✖ ")
        };
        let name = cut(&clean(&need.task), wide.saturating_sub(4).max(4));
        let rest = wide.saturating_sub(2 + width(&name) + 1);
        Line::from(vec![
            mark,
            span(style.add_modifier(Modifier::BOLD), name),
            span(tones.muted(), format!(" {}", cut(&what, rest))),
        ])
    }

    fn need_rows(&self, most: usize) -> Vec<Result<usize, usize>> {
        let needs = self.board.needs.len();
        let first = if self.side_focus && needs > most {
            self.side_idx.min(needs + 1 - most)
        } else {
            0
        };
        let mut out = Vec::new();
        for index in first..needs {
            if out.len() == most - 1 && needs - index > 1 {
                out.push(Err(needs - index));
                break;
            }
            out.push(Ok(index));
        }
        out
    }

    fn need_strip(&self, wide: usize, most: usize) -> Vec<Line<'static>> {
        let more = |left: usize| {
            Line::from(span(
                self.tones.muted(),
                format!("  and {left} more · tab, then ↑↓"),
            ))
        };
        self.need_rows(most)
            .into_iter()
            .map(|row| row.map_or_else(more, |index| self.need_text(index, wide)))
            .collect()
    }

    fn worker_line(&self, wide: usize) -> Line<'static> {
        let tones = self.tones;
        if !self.fleet_err.is_empty() {
            return Line::from(span(tones.error(), "workers unknown: Fleet did not answer"));
        }
        if self.board.workers.is_empty() {
            return Line::from(span(tones.muted(), "no workers in the field"));
        }
        let mut line = Line::default();
        for (index, task) in self.board.workers.iter().enumerate() {
            let name = clean(task.name());
            if line.width() + 2 + width(&name) + 3 > wide {
                let left = self.board.workers.len() - index;
                line.spans.push(span(tones.muted(), format!("  +{left}")));
                break;
            }
            if index > 0 {
                line.spans.push(Span::raw("   "));
            }
            let name_style = match task.state().as_str() {
                "asks" | "stuck" | "failed" => tones.bold(),
                _ => tones.muted(),
            };
            line.spans.push(self.glyph(task));
            line.spans.push(span(name_style, format!(" {name}")));
        }
        line
    }

    fn perm_title(&self) -> Option<(String, bool)> {
        let asked = self.perms.front()?;
        let count = if self.perms.len() > 1 {
            format!(" · +{} waiting", self.perms.len() - 1)
        } else {
            String::new()
        };
        if let Some(form) = &asked.form {
            return Some((format!("{}{count}", form.title()), true));
        }
        let tool = clean(&asked.tool);
        let fits = |title: &String| width(title) <= self.w.max(6) - 5;
        let named = format!("VEGA asks you: allow {tool}?{count}");
        if fits(&named) {
            return Some((named, true));
        }
        let short = format!("Allow {tool}?{count}");
        if fits(&short) {
            return Some((short, true));
        }
        let unnamed = format!("VEGA asks you: allow this tool?{count}");
        if fits(&unnamed) {
            return Some((unnamed, false));
        }
        Some((format!("Allow this tool?{count}"), false))
    }

    fn perm_body(&self) -> Option<(Vec<Line<'static>>, bool)> {
        let asked = self.perms.front()?;
        let tones = self.tones;
        let wide = self.w.saturating_sub(6);
        if let Some(form) = &asked.form {
            let room = self.h.saturating_sub(HEAD + FOOT_UNDER_CARD + 5).max(2);
            return Some((form.body(tones, wide, room), true));
        }
        let mut lines: Vec<Line<'static>> = Vec::new();
        if !self.perm_title()?.1 {
            let name = wrap(&clean(&asked.tool), wide).into_iter();
            lines.extend(name.map(|line| Line::from(span(tones.bold(), line))));
        }
        lines.extend(
            wrap(&clean_lines(&asked.detail), wide)
                .into_iter()
                .map(|line| Line::from(span(tones.text(), line))),
        );
        if let Some(always) = &asked.always {
            let offered = format!("a stands for: {}", clean(always));
            lines.extend(
                wrap(&offered, wide)
                    .into_iter()
                    .map(|line| Line::from(span(tones.muted(), line))),
            );
        }
        let room = self
            .h
            .saturating_sub(HEAD + FOOT_UNDER_CARD + PERMISSION_FRAME + CONVERSATION_KEPT)
            .max(1);
        if lines.len() > room {
            let more = lines.len() - room + 1;
            lines.truncate(room - 1);
            lines.push(Line::from(span(
                tones.muted(),
                format!("… {more} more lines"),
            )));
            return Some((lines, false));
        }
        Some((lines, self.w >= WIDE_ENOUGH && self.h >= TALL_ENOUGH))
    }

    fn card(&self, top: usize) -> Option<Card> {
        let tones = self.tones;
        let (mut body, readable) = self.perm_body()?;
        if let Some(form) = self.perms.front().and_then(|asked| asked.form.as_ref()) {
            body.push(blank());
            body.push(form.keys(tones, self.w.saturating_sub(4)));
            let (title, _) = self.perm_title()?;
            return Some(Card {
                lines: boxed(tones, &title, body, self.w, tones.needs()),
                whole: true,
            });
        }
        let whole = readable && top + body.len() + PERMISSION_FRAME <= self.h;
        let tool = clean(&self.perms.front()?.tool);
        let deny = [
            span(tones.needs(), "n"),
            span(tones.text(), " or "),
            span(tones.needs(), "esc"),
            span(tones.text(), " deny"),
        ];
        let room = self.w.saturating_sub(3);
        let pause = if self.hint && whole {
            span(
                tones.needs(),
                cut("Not counted: wait, then press y or n.", room),
            )
        } else if self.hint {
            span(
                tones.needs(),
                cut("Not counted: wait, then press n to deny.", room),
            )
        } else {
            span(
                tones.muted(),
                cut("Keys need a pause; pastes never approve.", room),
            )
        };
        let keys = if whole && self.allowing.is_some() {
            let cancels = " any key cancels";
            let mut named = cut(
                &tool,
                room.saturating_sub(width("Allowing …") + width(cancels)),
            );
            if !named.ends_with('…') {
                named.push('…');
            }
            vec![span(tones.needs(), format!("Allowing {named}{cancels}"))]
        } else if whole {
            let mut keys = vec![
                span(tones.needs(), "y"),
                span(tones.text(), " allow once · "),
            ];
            if self.perms.front()?.always.is_some() {
                keys.extend([span(tones.needs(), "a"), span(tones.text(), " always · ")]);
            }
            keys.extend(deny);
            keys
        } else {
            let mut keys = deny.to_vec();
            keys.push(span(
                tones.error(),
                format!(
                    "    {}",
                    cut(
                        "Too long to show whole here, so it cannot be allowed.",
                        room.saturating_sub(width("n or esc deny    ")),
                    )
                ),
            ));
            keys
        };
        body.push(blank());
        body.push(Line::from(pause));
        body.push(Line::from(keys));
        let (title, _) = self.perm_title()?;
        Some(Card {
            lines: boxed(tones, &title, body, self.w, tones.needs()),
            whole,
        })
    }

    fn status(&self) -> Vec<Line<'static>> {
        let wide = self.w.saturating_sub(4);
        let mut status = vec![if self.scroll > 0 {
            Line::from(span(
                self.tones.muted(),
                "  ↓ more below · alt+PageDown, the wheel or a click",
            ))
        } else if self.opening_past {
            Line::from(span(
                self.tones.muted(),
                "  Opening the earlier conversation…",
            ))
        } else if self.busy && self.perms.is_empty() {
            let dots = if self.cfg.still {
                "…".to_owned()
            } else {
                "·".repeat(1 + (self.frame as usize / 4) % 3)
            };
            Line::from(span(
                self.tones.muted(),
                format!("  VEGA is thinking {dots}"),
            ))
        } else {
            blank()
        }];
        status.extend(
            self.need_strip(wide, 3)
                .into_iter()
                .chain([self.worker_line(wide)])
                .map(|line| indent("  ", line)),
        );
        status
    }

    fn layout(&self) -> Layout {
        let mut status = self.status();
        let frame = match self.perms.front() {
            Some(asked) if asked.form.is_none() => PERMISSION_FRAME,
            _ => 4,
        };
        let asked = self.perm_body().map_or(0, |(body, _)| body.len() + frame);
        let fixed = HEAD + 2 + self.input.rows() + asked;
        let least = if asked > 0 { 0 } else { LEAST_SAID };
        if fixed + least + status.len() > self.h {
            status.clear();
        }
        let body = self.h.saturating_sub(fixed + status.len()).max(least);
        let card = self.card(HEAD + body + status.len());
        Layout { body, status, card }
    }

    fn foot(&self) -> Vec<Line<'static>> {
        let tones = self.tones;
        let keys: &[(&str, u8)] = if self.side_focus {
            &[
                ("↑↓ choose", 2),
                ("enter open", 0),
                ("esc back to typing", 1),
                ("? help", 3),
            ]
        } else if self.role == Some(Role::Reader) {
            &[
                ("tab needs", 2),
                ("alt+n open plan", 3),
                ("alt+h help", 1),
                ("ctrl+c leave", 4),
            ]
        } else {
            &[
                ("enter send", 0),
                ("tab needs", 2),
                ("alt+n open plan", 3),
                ("alt+h help", 1),
                ("ctrl+c leave", 4),
            ]
        };
        let mut last = vec![Span::raw("  ")];
        match self.role {
            Some(Role::Reader) => last.push(span(
                tones.needs(),
                "reading only · ctrl+o opens the real VEGA · ",
            )),
            Some(Role::Scratch) => last.push(span(tones.muted(), "scratch store · ")),
            Some(Role::Task) | None => {}
        }
        let used: usize = last.iter().map(Span::width).sum();
        last.push(span(
            tones.muted(),
            hints(keys, self.w.saturating_sub(used + 1)),
        ));
        let room = self.w.saturating_sub(8).max(10);
        let mut typed = self.input.view_lines(tones, room);
        if self.side_focus {
            for part in typed.iter_mut().flat_map(|line| line.spans.iter_mut()) {
                part.style = part.style.remove_modifier(Modifier::REVERSED);
            }
        }
        let mut out = vec![Line::from(span(tones.muted(), "─".repeat(self.w)))];
        out.extend(typed.into_iter().map(|line| indent("  ", line)));
        out.push(Line::from(last));
        out
    }

    pub(super) fn main_frame(&self) -> Drawn {
        let layout = self.layout();
        let said = self.conversation(self.said_wide(), layout.body);
        let mut out = vec![self.header(), blank()];
        out.extend(vec![blank(); layout.body - said.len()]);
        out.extend(said.into_iter().map(|line| indent("  ", line)));
        let mut zones = Vec::new();
        let idle = self.perms.is_empty();
        let wide = self.w.saturating_sub(2);
        if !layout.status.is_empty() {
            let y = out.len();
            if self.scroll > 0 {
                let act = Act::Latest;
                zones.push(Zone { y, x: 2, wide, act });
            }
            let rows = self.need_rows(3).into_iter().enumerate();
            for (row, need) in rows.filter(|_| idle) {
                let act = need.map_or(Act::Key(press(KeyCode::Tab)), Act::Need);
                zones.push(Zone {
                    y: y + 1 + row,
                    x: 2,
                    wide,
                    act,
                });
            }
        }
        out.extend(layout.status);
        if let Some(card) = layout.card {
            let y = out.len() + card.lines.len().saturating_sub(2);
            out.extend(card.lines);
            buttons(&out[y], y, &mut zones);
        }
        let y = out.len();
        out.extend(self.foot());
        if idle {
            let x = 2 + self.input.prompt_width();
            let rows = self.input.rows();
            for row in 0..rows {
                zones.push(Zone {
                    y: y + 1 + row,
                    x,
                    wide: self.w.saturating_sub(x),
                    act: Act::Type(row),
                });
            }
            buttons(&out[y + 1 + rows], y + 1 + rows, &mut zones);
        }
        (out, zones)
    }
}

fn tool_calls(names: &str) -> String {
    let mut distinct: Vec<&str> = Vec::new();
    for name in names.lines() {
        if !distinct.contains(&name) {
            distinct.push(name);
        }
    }
    let calls = count(names.lines().count(), "tool call", "tool calls");
    format!("{calls} · {}", distinct.join(", "))
}
