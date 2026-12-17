use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use super::Model;
use super::first_run::{Ask, Phase};
use super::paint::{blank, cut, indent, span, wrap};
use crate::logo;

const FIRST: &str = "VEGA can run one harmless Task now, first-light. You will see a worker start, ask you one question inside its plan, and deliver. A stand-in plays the worker through the real Fleet commands; no agent runs and nothing leaves the scratch store.";
const NO_FIRST: &str = "The guided first Task runs only in a scratch store on the fake runtime. This store is not one, so VEGA skips it and changes nothing here.";

impl Model {
    fn checks_view(&self, wide: usize, out: &mut Vec<Line<'static>>) {
        let (tones, setup) = (self.tones, &self.setup);
        out.push(Line::from(span(tones.bold(), " What VEGA needs")));
        out.push(blank());
        let Some(found) = &setup.found else {
            out.push(Line::from(span(tones.muted(), " · looking")));
            return;
        };
        for (i, check) in found.checks.iter().enumerate() {
            let open = Some(i) == setup.idx && !check.ok;
            let mark = if setup.skipped.contains(&check.gap) {
                span(tones.muted(), "–")
            } else if check.ok {
                span(tones.done(), "✔")
            } else {
                span(tones.needs(), "●")
            };
            let mut line = vec![
                Span::raw(" "),
                mark,
                span(tones.text(), format!(" {:<14}", check.title)),
            ];
            if !open {
                line.push(span(
                    tones.muted(),
                    cut(&check.detail, self.w.saturating_sub(19)),
                ));
            }
            out.push(Line::from(line));
            if !open {
                continue;
            }
            for detail in wrap(&check.detail, wide.saturating_sub(6)) {
                out.push(Line::from(span(tones.text(), format!("     {detail}"))));
            }
            let fix = format!("fix: {}", check.command);
            for (n, line) in wrap(&fix, wide.saturating_sub(11)).into_iter().enumerate() {
                let by = if n == 0 { "     " } else { "          " };
                out.push(Line::from(span(tones.muted(), format!("{by}{line}"))));
            }
            let mut keys = vec![Span::raw("     ")];
            let key = |keys: &mut Vec<Span<'static>>, name: &'static str, does: &'static str| {
                keys.push(span(tones.needs(), name));
                keys.push(span(tones.text(), does));
            };
            if !check.can_fix {
                key(&mut keys, "enter", " skip    ");
            } else if setup.tried.contains(&check.gap) {
                key(&mut keys, "y", " try again    ");
                key(&mut keys, "enter", " skip    ");
            } else {
                key(&mut keys, "y", " or ");
                key(&mut keys, "enter", " fix it now    ");
                key(&mut keys, "s", " skip    ");
            }
            key(&mut keys, "r", " check again    ");
            keys.push(span(tones.muted(), "Nothing changes without your yes."));
            out.push(Line::from(keys));
            out.push(blank());
        }
        out.push(blank());
        if setup.busy {
            out.push(Line::from(span(tones.muted(), " · working")));
        } else if !setup.note.is_empty() {
            out.push(Line::from(span(
                tones.needs(),
                format!(" {}", cut(&setup.note, self.w.saturating_sub(2))),
            )));
        } else if setup.idx.is_none() {
            out.push(Line::from(vec![
                span(tones.done(), " Ready. "),
                span(tones.needs(), "enter"),
                span(tones.text(), " continues."),
            ]));
        }
    }

    fn profile_view(&self, out: &mut Vec<Line<'static>>) {
        let (tones, setup) = (self.tones, &self.setup);
        let steps = setup.steps();
        let Some(step) = steps.get(setup.step) else {
            return;
        };
        out.push(Line::from(span(
            tones.muted(),
            format!(" {} of {}", setup.step + 1, steps.len()),
        )));
        out.push(Line::from(span(tones.bold(), format!(" {}", step.title))));
        out.push(blank());
        if step.ask == Ask::Name {
            let room = self.w.saturating_sub(8).max(10);
            out.push(indent(" ", Line::from(setup.text.view(tones, room))));
            out.push(blank());
            out.push(Line::from(span(
                tones.muted(),
                " Type a name, or press enter to keep the one shown.",
            )));
        }
        for (i, choice) in step.choices.iter().enumerate() {
            let (mark, style) = if i == setup.pick {
                (
                    span(tones.cursor(), "▸ "),
                    tones.accent().add_modifier(Modifier::BOLD),
                )
            } else {
                (Span::raw("  "), tones.text())
            };
            out.push(Line::from(vec![
                Span::raw(" "),
                mark,
                span(style, format!("{:<32}", choice.label)),
                span(tones.muted(), cut(choice.hint, self.w.saturating_sub(40))),
            ]));
        }
        out.push(blank());
        out.push(Line::from(span(
            tones.muted(),
            " ↑↓ choose · enter keeps it · ctrl+c stops here and resumes at this step",
        )));
    }

    fn first_view(&self, wide: usize, out: &mut Vec<Line<'static>>) {
        let tones = self.tones;
        out.push(Line::from(span(tones.bold(), " A first success")));
        out.push(blank());
        let runs = self.first_task_runs();
        let text = if runs { FIRST } else { NO_FIRST };
        for line in wrap(text, wide) {
            out.push(Line::from(span(tones.text(), format!(" {line}"))));
        }
        out.push(blank());
        for check in self.setup.missing() {
            for line in wrap(&check.lack(), wide) {
                out.push(Line::from(span(tones.needs(), format!(" {line}"))));
            }
            out.push(blank());
        }
        let mut keys = vec![Span::raw(" "), span(tones.needs(), "enter")];
        if runs {
            keys.push(span(tones.text(), " run it    "));
            keys.push(span(tones.needs(), "s"));
            keys.push(span(tones.text(), " skip"));
        } else {
            keys.push(span(tones.text(), " continue"));
        }
        out.push(Line::from(keys));
    }

    pub(super) fn setup_view(&self) -> Vec<Line<'static>> {
        let tones = self.tones;
        let mut head = vec![Span::raw(" ")];
        head.extend(self.logo_line(logo::State::Calm));
        head.push(span(tones.muted(), "  ·  first run"));
        let mut out = vec![Line::from(head), blank()];
        let wide = self.w.saturating_sub(4).min(84);
        match self.setup.phase {
            Phase::Checks => self.checks_view(wide, &mut out),
            Phase::Profile => self.profile_view(&mut out),
            Phase::First => self.first_view(wide, &mut out),
        }
        if self.setup.armed.is_some() {
            out.push(blank());
            out.push(Line::from(span(
                tones.needs(),
                " taking that… any key cancels",
            )));
        } else if self.setup.hint {
            out.push(blank());
            out.push(Line::from(span(
                tones.needs(),
                " Not taken: wait a moment, then press the key once.",
            )));
        }
        out
    }
}
