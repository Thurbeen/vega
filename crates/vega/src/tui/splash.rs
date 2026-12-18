use ratatui::text::Line;

use super::paint::{blank, cut, indent, span};
use super::{Model, Screen, Who};
use crate::logo::{self, Size, State};
use crate::text::clean;

impl Model {
    fn splash_lines(&self, room: usize) -> Vec<Line<'static>> {
        let tones = self.tones;
        if !self.cfg.home.state.setup_done {
            return vec![
                Line::from(span(tones.text(), "Mission Control for your Fleet.")),
                blank(),
                Line::from(span(
                    tones.muted(),
                    "First time here. A few checks, a few choices, one harmless first Task.",
                )),
                Line::from(vec![
                    span(tones.needs(), "Press any key to begin."),
                    span(tones.muted(), "  ctrl+c stops; your place is kept."),
                ]),
            ];
        }
        let name = clean(&self.cfg.home.profile.name);
        let mut lines = vec![Line::from(span(
            tones.text(),
            format!("Restoring your session, {name}."),
        ))];
        if !self.loaded {
            lines.push(if self.fleet_err.is_empty() {
                Line::from(span(tones.muted(), "· reading Fleet"))
            } else {
                Line::from(span(
                    tones.error(),
                    format!("✖ Fleet did not answer: {}", cut(&self.fleet_err, 60)),
                ))
            });
            return lines;
        }
        let ticked =
            |text: String| Line::from(vec![span(tones.done(), "✔ "), span(tones.text(), text)]);
        lines.push(ticked(format!(
            "Fleet holds {}; nothing was lost",
            crate::text::count(self.board.workers.len(), "worker", "workers")
        )));
        lines.push(match self.cfg.home.state.sessions.get(&self.agent_name()) {
            Some(id) if !id.is_empty() => ticked(format!(
                "Conversation {} picks up where it stopped",
                cut(&clean(id), 9)
            )),
            _ => ticked("A new conversation starts".to_owned()),
        });
        if !self.away.is_empty() && self.cfg.home.state.opened > 0 {
            lines.push(blank());
            lines.push(Line::from(span(tones.needs(), "While you were away")));
            for change in &self.away {
                lines.push(Line::from(span(
                    tones.text(),
                    format!("  {}", cut(change, room)),
                )));
            }
        }
        lines
    }

    pub(super) fn logo_state(&self) -> State {
        let trouble = self.board.needs.iter().any(|n| n.kind != "question");
        if trouble {
            State::Trouble
        } else if !self.perms.is_empty() || !self.board.needs.is_empty() {
            State::Waiting
        } else if self.log.last().is_some_and(|e| e.who == Who::Arriving) {
            State::Speaking
        } else if self.busy {
            State::Thinking
        } else {
            State::Calm
        }
    }

    pub(super) fn logo_frame(&self) -> u32 {
        if self.cfg.still || self.cfg.quiet || self.hidden {
            logo::STILL_FRAME
        } else if self.screen == Screen::Splash {
            self.frame
        } else {
            logo::START_FRAMES + self.frame / 3
        }
    }

    pub(super) fn logo_line(&self, state: State) -> Vec<ratatui::text::Span<'static>> {
        self.tones
            .cells(&logo::line_cells(self.logo_frame(), state, self.cfg.colour))
    }

    pub(super) fn splash_view(&self) -> Vec<Line<'static>> {
        let (frame, state, colour) = (self.logo_frame(), self.logo_state(), self.cfg.colour);
        let drawn = |size: Size| -> Vec<Line<'static>> {
            logo::render_cells(size, frame, state, colour)
                .iter()
                .map(|row| Line::from(self.tones.cells(row)))
                .collect()
        };
        let (wide, mut out) = if self.w >= logo::width(Size::Large) + 4 && self.h >= 22 {
            (logo::width(Size::Large), drawn(Size::Large))
        } else if self.w >= logo::width(Size::Compact) + 2 && self.h >= 14 {
            (logo::width(Size::Compact), drawn(Size::Compact))
        } else {
            (logo::LINE_WIDTH, vec![Line::from(self.logo_line(state))])
        };
        out.push(blank());
        let left = self.w.saturating_sub(wide.max(60)) / 2;
        let mut lines = self.splash_lines(self.w.saturating_sub(left + 2).max(20));
        if !self.cfg.still && !self.cfg.quiet {
            let shown = (self.frame as usize / 4).clamp(1, lines.len());
            lines.truncate(shown);
        }
        out.extend(lines);
        let left = " ".repeat(left);
        let top = self.h.saturating_sub(out.len()) / 3;
        let mut view = vec![blank(); top];
        view.extend(out.into_iter().map(|line| indent(&left, line)));
        view
    }

    pub(super) fn splash_tick(&mut self) {
        if !self.cfg.home.state.setup_done {
            return;
        }
        if self.loaded && self.splash_at == 0 {
            self.splash_at = self.frame;
        }
        let linger = if self.cfg.still {
            12
        } else {
            18 + 6 * self.away.len() as u32
        };
        let waited = self.frame.wrapping_sub(self.splash_at);
        if self.splash_at > 0 && waited > linger && self.frame > 14 + linger {
            self.leave_splash();
        }
    }

    pub(super) fn leave_splash(&mut self) {
        if !self.ready() {
            self.begin_first_run();
            return;
        }
        self.screen = Screen::Main;
        if self.loaded {
            self.announce_away();
        }
        self.start_agent();
    }
}
