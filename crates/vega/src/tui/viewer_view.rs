use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use super::Model;
use super::blocks::{Pictures, block_lines};
use super::paint::{blank, boxed, clip, cut, indent, span, wrap};
use super::viewer::{Mode, PICTURES, Viewer};
use crate::logo;
use crate::plan::Kind;
use crate::text::{clean, clean_lines};

const KEYS: &str = "↑↓ move · v select · tab next · 1-9 pick · c comment · a ask back · x remove · s send · b browser · esc back";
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

    fn plan_pane(&self, viewer: &Viewer, wide: usize, tall: usize) -> Vec<Line<'static>> {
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
        let mut cursor_at = 0;
        for (i, block) in s.blocks.iter().enumerate() {
            if block.kind == Kind::Heading && i > 0 {
                lines.push(blank());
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
            }
        }
        let start = if cursor_at > tall / 2 {
            (cursor_at - tall / 2).min(lines.len().saturating_sub(tall))
        } else {
            0
        };
        lines.into_iter().skip(start).take(tall).collect()
    }

    fn chips(&self, viewer: &Viewer) -> Line<'static> {
        let (tones, s) = (self.tones, &viewer.rs);
        let mut line = Line::default();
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
            line.spans.push(span(style, label));
        }
        if !s.comments.is_empty() {
            line.spans
                .push(span(tones.accent(), format!("   ✎ {}", s.comments.len())));
        }
        line
    }

    fn current_question(&self, viewer: &Viewer, wide: usize, tall: usize) -> Vec<Line<'static>> {
        let (tones, s) = (self.tones, &viewer.rs);
        let Some(item) = s.items.get(s.current) else {
            return vec![Line::from(span(
                tones.muted(),
                "No options were offered: answer in the conversation.",
            ))];
        };
        let mut lines: Vec<Line<'static>> = wrap(&clean(&item.title), wide)
            .into_iter()
            .map(|line| Line::from(span(tones.bold(), line)))
            .collect();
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
            if !option.changes.is_empty() && roomy {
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
            for line in wrap(&format!("★ {}", clean(&item.reason)), wide) {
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
        lines
    }

    fn confirm_lines(&self, viewer: &Viewer, wide: usize) -> Vec<Line<'static>> {
        let (tones, s) = (self.tones, &viewer.rs);
        let task = clean(&s.task);
        let mut lines = vec![
            Line::from(span(
                tones.text(),
                format!("This goes to {task} through Fleet, in this order:"),
            )),
            blank(),
        ];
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
            for line in [
                "The answer itself waits: Fleet keeps the first answer, so it goes once",
                "every question is picked and nothing is asked back.",
            ] {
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
                    span(tones.muted(), "Typed keys only.")
                },
            ])
        } else {
            Line::from(vec![
                span(
                    tones.error(),
                    "Too long to show whole here, so it cannot be sent.  ",
                ),
                span(tones.needs(), "esc"),
                span(tones.text(), " keep editing"),
            ])
        });
        Card {
            lines: boxed(tones, "send all", fit(lines, room), wide, tones.needs()),
            whole,
        }
    }

    pub(super) fn confirm_whole(&self, viewer: &Viewer) -> bool {
        self.confirm_card(viewer).whole
    }

    fn sheet(&self, viewer: &Viewer) -> Vec<Line<'static>> {
        let (w, tall) = (self.w, self.body_height());
        let sheet = self.current_question(
            viewer,
            w.saturating_sub(4),
            (tall / 2).saturating_sub(2).max(3),
        );
        let plan_tall = tall.saturating_sub(sheet.len() + 3).max(3);
        let pane = self.plan_pane(viewer, w.saturating_sub(1), plan_tall);
        let mut body = fit(pane, plan_tall);
        body.push(Line::from(span(self.tones.muted(), "─".repeat(w))));
        body.push(indent("  ", clip(self.chips(viewer), w.saturating_sub(2))));
        body.push(blank());
        body.extend(sheet.into_iter().map(|line| indent("  ", line)));
        body
    }

    pub(super) fn plan_view(&self) -> Vec<Line<'static>> {
        let Some(viewer) = &self.viewer else {
            return self.main_view();
        };
        let (tones, s, w) = (self.tones, &viewer.rs, self.w);
        let mut title = vec![Span::raw(" ")];
        title.extend(self.logo_line(logo::State::Waiting));
        title.push(span(tones.muted(), "  ·  "));
        title.push(span(
            tones.bold(),
            cut(&clean(&s.title), w.saturating_sub(46).max(8)),
        ));
        title.push(span(
            tones.muted(),
            format!("  r{} · {}", s.revision, clean(&s.task)),
        ));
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
        let status = Line::from(span(
            tones.muted(),
            format!("  {}", cut(KEYS, w.saturating_sub(4))),
        ));
        let body = match viewer.mode {
            Mode::Confirm | Mode::Sending => self.confirm_card(viewer).lines,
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
                    Line::from(span(tones.muted(), "Any key returns to the conversation.")),
                ],
                w.min(WIDEST_CARD),
                tones.done(),
            ),
            _ => self.sheet(viewer),
        };
        let mut out = vec![clip(Line::from(title), w), blank()];
        out.extend(fit(body, self.body_height()));
        out.push(line);
        out.push(status);
        out
    }
}
