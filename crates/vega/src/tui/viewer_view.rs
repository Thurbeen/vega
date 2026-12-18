use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use crossterm::event::KeyCode;

use super::Model;
use super::blocks::{Pictures, block_lines};
use super::mouse::{Act, Drawn, Zone, buttons, press};
use super::paint::{blank, boxed, clip, cut, hints, indent, span, width, wrap};
use super::viewer::{Mode, PICTURES, Viewer};
use crate::logo;
use crate::plan::Kind;
use crate::text::{clean, clean_lines};

const KEYS: [(&str, u8); 11] = [
    ("↑↓ move", 4),
    ("1-9 pick", 0),
    ("tab next", 5),
    ("c comment", 6),
    ("a ask back", 7),
    ("x remove", 8),
    ("s send", 1),
    ("esc back", 2),
    ("? help", 3),
    ("v select", 9),
    ("b browser", 10),
];
const WIDEST_CARD: usize = 100;

struct Card {
    lines: Vec<Line<'static>>,
    whole: bool,
}

fn fit(mut lines: Vec<Line<'static>>, tall: usize) -> Vec<Line<'static>> {
    lines.truncate(tall);
    lines.resize(tall, blank());
    lines
}

impl Model {
    fn body_height(&self) -> usize {
        self.h.saturating_sub(5).max(6)
    }

    fn plan_pane(
        &self,
        viewer: &Viewer,
        wide: usize,
        tall: usize,
    ) -> (Vec<Line<'static>>, Vec<usize>) {
        let (tones, s) = (self.tones, &viewer.rs);
        let (lo, hi) = match s.sel_from {
            Some(from) => (from.min(s.cursor), from.max(s.cursor)),
            None => (s.cursor, s.cursor),
        };
        let mut pictures = Pictures {
            dir: viewer.image_dir.as_deref().filter(|_| self.cfg.pictures),
            kept: &viewer.pictures,
            spare: false,
        };
        let mut images = 0;
        let current = s.items.get(s.current).and_then(|item| item.block);
        let mut lines = Vec::new();
        let mut owners = Vec::new();
        let mut cursor_at = 0;
        for (i, block) in s.blocks.iter().enumerate() {
            if block.kind == Kind::Heading && i > 0 {
                lines.push(blank());
                owners.push(i);
            }
            if i == s.cursor {
                cursor_at = lines.len();
            }
            let tag = s.items.iter().rposition(|item| item.block == Some(i));
            let noted = s.comments.iter().any(|c| (c.from..=c.to).contains(&i));
            if block.kind == Kind::Image {
                images += 1;
                pictures.spare = pictures.dir.is_some() && images > PICTURES;
            }
            let drawn = block_lines(tones, block, wide.saturating_sub(6), pictures);
            for (n, line) in drawn.into_iter().enumerate() {
                let gutter = match tag {
                    Some(tag) if n == 0 => {
                        let style = if current == Some(i) {
                            tones.selected()
                        } else {
                            tones.needs()
                        };
                        vec![
                            span(style, format!("{:<3}", format!("Q{}", tag + 1))),
                            Span::raw(" "),
                        ]
                    }
                    None if n == 0 && noted => vec![span(tones.accent(), " ✎ "), Span::raw(" ")],
                    _ => vec![Span::raw("    ")],
                };
                let edge = if !(lo..=hi).contains(&i) {
                    Span::raw(" ")
                } else if s.sel_from.is_none() || i == s.cursor {
                    span(tones.needs(), "▌")
                } else {
                    span(tones.cursor(), "▌")
                };
                let mut row = gutter;
                row.push(edge);
                row.push(Span::raw(" "));
                row.extend(line.spans);
                lines.push(Line::from(row));
                owners.push(i);
            }
        }
        let start = if cursor_at > tall / 2 {
            (cursor_at - tall / 2).min(lines.len().saturating_sub(tall))
        } else {
            0
        };
        (
            lines.into_iter().skip(start).take(tall).collect(),
            owners.into_iter().skip(start).take(tall).collect(),
        )
    }

    fn chips(&self, viewer: &Viewer) -> (Line<'static>, Vec<(usize, usize)>) {
        let (tones, s) = (self.tones, &viewer.rs);
        let mut line = Line::default();
        let mut spots = Vec::new();
        for (n, item) in s.items.iter().enumerate() {
            let asked = s.ask_backs.iter().any(|a| a.item == item.id);
            let picked = s.picks.get(&item.id).filter(|key| !key.is_empty());
            let (label, style) = match picked {
                _ if asked => (format!("Q{} ↩", n + 1), tones.accent()),
                Some(key) => (format!("Q{} ● {}", n + 1, clean(key)), tones.done()),
                None => (format!("Q{} ○", n + 1), tones.muted()),
            };
            let style = if n == s.current {
                style.add_modifier(Modifier::BOLD | Modifier::REVERSED)
            } else {
                style
            };
            if n > 0 {
                line.spans.push(Span::raw("   "));
            }
            let label = span(style, label);
            spots.push((line.width(), label.width()));
            line.spans.push(label);
        }
        if !s.comments.is_empty() {
            line.spans
                .push(span(tones.accent(), format!("   ✎ {}", s.comments.len())));
        }
        (line, spots)
    }

    fn current_question(
        &self,
        viewer: &Viewer,
        wide: usize,
        tall: usize,
    ) -> (Vec<Line<'static>>, Vec<Option<usize>>) {
        let (tones, s) = (self.tones, &viewer.rs);
        let Some(item) = s.items.get(s.current) else {
            let none = Line::from(span(
                tones.muted(),
                "No options were offered: answer in the conversation.",
            ));
            return (vec![none], vec![None]);
        };
        let mut lines: Vec<Line<'static>> = wrap(&clean(&item.title), wide)
            .into_iter()
            .map(|line| Line::from(span(tones.bold(), line)))
            .collect();
        let mut picks = vec![None; lines.len()];
        let roomy = tall >= 3 + 2 * item.options.len();
        for (i, option) in item.options.iter().enumerate() {
            let picked = s.picks.get(&item.id) == Some(&option.key);
            let (mark, style) = if picked {
                (span(tones.done(), "●"), tones.done())
            } else {
                (span(tones.muted(), "○"), tones.text())
            };
            let label = format!("{} {} {}", i + 1, clean(&option.key), clean(&option.label));
            let mut head = vec![
                mark,
                Span::raw(" "),
                span(style, cut(&label, wide.saturating_sub(6))),
            ];
            if item.recommend == option.key {
                head.push(span(tones.needs(), " ★"));
            }
            lines.push(Line::from(head));
            picks.push(Some(i));
            if !option.changes.is_empty() && roomy {
                picks.push(Some(i));
                lines.push(Line::from(span(
                    tones.muted(),
                    format!(
                        "    {}",
                        cut(&clean(&option.changes), wide.saturating_sub(5))
                    ),
                )));
            }
        }
        if !item.reason.is_empty() {
            for line in wrap(&format!("★ recommended: {}", clean(&item.reason)), wide) {
                lines.push(Line::from(span(tones.muted(), line)));
            }
        }
        for asked in s.ask_backs.iter().filter(|a| a.item == item.id) {
            lines.push(Line::from(span(
                tones.accent(),
                format!(
                    "↩ you asked: {}",
                    cut(&clean(&asked.text), wide.saturating_sub(14))
                ),
            )));
        }
        lines.truncate(tall);
        picks.resize(lines.len(), None);
        (lines, picks)
    }

    fn confirm_lines(&self, viewer: &Viewer, wide: usize) -> Vec<Line<'static>> {
        let (tones, s) = (self.tones, &viewer.rs);
        let task = clean(&s.task);
        let heading = format!("This goes to {task} through Fleet, in this order:");
        let mut lines: Vec<Line<'static>> = wrap(&heading, wide)
            .into_iter()
            .map(|line| Line::from(span(tones.text(), line)))
            .collect();
        lines.push(blank());
        for send in s.sends() {
            let thread = send.args.first().is_some_and(|a| a.starts_with("--about"));
            let mut kind = if thread { "thread: " } else { "answer: " };
            let command = clean(&format!("fleet send {task} {}", send.args.join(" ")));
            for line in wrap(&command, wide.saturating_sub(2)) {
                lines.push(Line::from(span(tones.accent(), line)));
            }
            for line in wrap(&clean_lines(&send.text), wide.saturating_sub(10)) {
                lines.push(Line::from(vec![
                    span(tones.muted(), format!("  {kind}")),
                    span(tones.text(), line),
                ]));
                kind = "        ";
            }
        }
        if !s.missing().is_empty() || !s.ask_backs.is_empty() {
            lines.push(blank());
            let waits = "The answer itself waits: Fleet keeps the first answer, so it goes once every question is picked and nothing is asked back.";
            for line in wrap(waits, wide.min(72)) {
                lines.push(Line::from(span(tones.needs(), line)));
            }
        }
        lines
    }

    fn confirm_card(&self, viewer: &Viewer) -> Card {
        let tones = self.tones;
        let wide = self.w.min(WIDEST_CARD);
        let room = self.body_height() - 2;
        let mut lines = self.confirm_lines(viewer, wide.saturating_sub(4));
        let fits = lines.iter().all(|line| line.width() + 3 <= wide);
        let whole = fits && lines.len() + 2 <= room;
        if lines.len() + 2 > room {
            let kept = room.saturating_sub(3);
            let more = lines.len() - kept;
            lines.truncate(kept);
            lines.push(Line::from(span(
                tones.muted(),
                format!("… {more} more lines"),
            )));
        }
        lines.push(blank());
        lines.push(if viewer.mode == Mode::Sending {
            Line::from(span(tones.muted(), "· sending through Fleet"))
        } else if whole && viewer.pending.is_some() {
            Line::from(span(tones.needs(), "sending… any key cancels"))
        } else if whole {
            Line::from(vec![
                span(tones.needs(), "enter"),
                span(tones.text(), " send    "),
                span(tones.needs(), "esc"),
                span(tones.text(), " keep editing    "),
                if viewer.hint {
                    span(tones.needs(), "Wait a moment, then press enter once.")
                } else {
                    span(tones.muted(), "A key or a click.")
                },
            ])
        } else {
            Line::from(vec![
                span(
                    tones.error(),
                    "Too long to show whole here, so it cannot be sent.    ",
                ),
                span(tones.needs(), "esc"),
                span(tones.text(), " keep editing"),
            ])
        });
        Card {
            lines: boxed(tones, "send all", lines, wide, tones.needs()),
            whole,
        }
    }

    pub(super) fn confirm_whole(&self, viewer: &Viewer) -> bool {
        self.confirm_card(viewer).whole
    }

    fn sheet(&self, viewer: &Viewer) -> Drawn {
        let (w, tall) = (self.w, self.body_height());
        let (sheet, picks) = self.current_question(
            viewer,
            w.saturating_sub(4),
            (tall / 2).saturating_sub(2).max(3),
        );
        let plan_tall = tall.saturating_sub(sheet.len() + 3).max(3);
        let (pane, owners) = self.plan_pane(viewer, w.saturating_sub(1), plan_tall);
        let mut zones: Vec<Zone> = owners
            .into_iter()
            .enumerate()
            .map(|(y, block)| Zone {
                y,
                x: 0,
                wide: w,
                act: Act::Block(block),
            })
            .collect();
        let mut body = fit(pane, plan_tall);
        body.push(Line::from(span(self.tones.muted(), "─".repeat(w))));
        let (chips, spots) = self.chips(viewer);
        for (item, (x, wide)) in spots.into_iter().enumerate() {
            zones.push(Zone {
                y: body.len(),
                x: x + 2,
                wide,
                act: Act::Item(item),
            });
        }
        body.push(indent("  ", clip(chips, w.saturating_sub(2))));
        body.push(blank());
        for (row, pick) in picks.into_iter().enumerate() {
            let digit = pick.and_then(|nth| u32::try_from(nth + 1).ok());
            if let Some(key) = digit.and_then(|digit| char::from_digit(digit, 10)) {
                zones.push(Zone {
                    y: body.len() + row,
                    x: 2,
                    wide: w.saturating_sub(4),
                    act: Act::Key(press(KeyCode::Char(key))),
                });
            }
        }
        body.extend(sheet.into_iter().map(|line| indent("  ", line)));
        (body, zones)
    }

    pub(super) fn plan_frame(&self) -> Drawn {
        let Some(viewer) = &self.viewer else {
            return self.main_frame();
        };
        let (tones, s, w) = (self.tones, &viewer.rs, self.w);
        let mut title = vec![Span::raw(" ")];
        title.extend(self.logo_line(logo::State::Waiting));
        title.push(span(tones.muted(), "  ·  "));
        let mut used: usize = title.iter().map(|part| width(&part.content)).sum();
        if w.saturating_sub(used + width(" asks you") + 1) < 6 {
            title.truncate(1);
            used = 1;
        }
        let task = clean(&s.task);
        let plan = clean(&s.title);
        let on_plan = !s.artifact.is_empty();
        let revision = format!("” r{}", s.revision);
        let room = w.saturating_sub(used + width(" asks you about “") + width(&revision) + 1);
        if on_plan && room >= 16 {
            let task = cut(&task, (room / 2).max(room.saturating_sub(width(&plan))));
            let plan = cut(&plan, room.saturating_sub(width(&task)));
            title.push(span(tones.bold(), format!("{task} asks you")));
            title.push(span(tones.muted(), " about “"));
            title.push(span(tones.bold(), plan));
            title.push(span(tones.muted(), revision));
        } else {
            let room = w.saturating_sub(used + width(" asks you") + 1);
            let revision = format!(" · r{}", s.revision);
            let revision = if on_plan && room >= width(&revision) + 6 {
                revision
            } else {
                String::new()
            };
            let task = cut(&task, room.saturating_sub(width(&revision)));
            title.push(span(tones.bold(), format!("{task} asks you")));
            title.push(span(tones.muted(), revision));
        }
        let tall = self.body_height();
        let mut zones = Vec::new();
        let typing = matches!(viewer.mode, Mode::Comment | Mode::Ask);
        let line = match viewer.mode {
            Mode::Comment | Mode::Ask => indent(
                "  ",
                Line::from(viewer.input.view(tones, w.saturating_sub(8).max(10))),
            ),
            _ if !viewer.note.is_empty() => Line::from(span(
                tones.needs(),
                format!("  {}", cut(&viewer.note, w.saturating_sub(4))),
            )),
            _ if viewer.page.is_some() => {
                Line::from(span(tones.done(), "  ● linked with the browser page"))
            }
            _ => blank(),
        };
        let keys: &[(&str, u8)] = match viewer.mode {
            Mode::Comment | Mode::Ask => &[("enter keep it", 0), ("esc drop it", 1)],
            Mode::Confirm | Mode::Sending | Mode::Sent => &[],
            Mode::Browse => &KEYS,
        };
        let status = Line::from(span(
            tones.muted(),
            format!("  {}", hints(keys, w.saturating_sub(4))),
        ));
        let body = match viewer.mode {
            Mode::Confirm | Mode::Sending => {
                let card = self.confirm_card(viewer).lines;
                let y = card.len().saturating_sub(2);
                if viewer.mode == Mode::Confirm && y < tall {
                    buttons(&card[y], y, &mut zones);
                }
                card
            }
            Mode::Sent => boxed(
                tones,
                "sent",
                vec![
                    blank(),
                    Line::from(span(
                        tones.done(),
                        format!("✔ Sent to {} through Fleet.", clean(&s.task)),
                    )),
                    blank(),
                    Line::from(span(
                        tones.muted(),
                        "Any key or a click returns to the conversation.",
                    )),
                ],
                w.min(WIDEST_CARD),
                tones.done(),
            ),
            _ => {
                let (sheet, found) = self.sheet(viewer);
                if viewer.mode == Mode::Browse {
                    zones = found;
                }
                sheet
            }
        };
        zones.retain(|zone| zone.y < tall);
        for zone in &mut zones {
            zone.y += 2;
        }
        let mut out = vec![clip(Line::from(title), w), blank()];
        out.extend(fit(body, tall));
        if typing {
            let x = 2 + viewer.input.prompt_width();
            zones.push(Zone {
                y: out.len(),
                x,
                wide: w.saturating_sub(x),
                act: Act::Type(0),
            });
        }
        out.push(line);
        if matches!(viewer.mode, Mode::Browse | Mode::Comment | Mode::Ask) {
            buttons(&status, out.len(), &mut zones);
        }
        out.push(status);
        (out, zones)
    }
}
