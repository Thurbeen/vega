use serde_json::{Value, json};

use super::{Action, Desk, Effect, conflict};
use crate::clean::{Ask, Loss, Order, Pace};
use crate::web::Refusal;

fn version_of(asks: &[Ask]) -> String {
    let prints = asks.iter().map(|ask| format!("{}-{}", ask.uid, ask.print));
    prints.collect::<Vec<_>>().join("/")
}

fn worst_first(ask: &Ask) -> impl Iterator<Item = (bool, Loss, String)> {
    let mut lines: Vec<&(Loss, String)> = ask.lines.iter().collect();
    lines.sort_by_key(|(loss, _)| *loss);
    let numbered = lines.into_iter().enumerate();
    numbered.map(|(at, (loss, line))| (at > 0, *loss, format!("{} · {line}", ask.task)))
}

pub(super) fn is_a_removal(action: &Action) -> bool {
    matches!(action, Action::Removal { remove: true, .. })
}

impl Desk {
    pub(super) fn removals_shown(&self) -> Option<(String, Vec<&str>)> {
        let is_shown = !self.removals.is_empty() && self.pace != Pace::Off;
        let workers = self.removals.iter().map(|ask| ask.task.as_str());
        is_shown.then(|| (version_of(&self.removals), workers.collect()))
    }

    pub(super) fn removals_view(&self) -> Value {
        let Some((version, workers)) = self.removals_shown() else {
            return Value::Null;
        };
        let mut lines: Vec<(bool, Loss, String)> =
            self.removals.iter().flat_map(worst_first).collect();
        lines.sort_by_key(|(has_one_before, loss, _)| (*has_one_before, *loss));
        let lines: Vec<String> = lines.into_iter().map(|(_, _, line)| line).collect();
        json!({"version": version, "workers": workers, "lines": lines})
    }

    pub(super) fn is_what_was_shown(&self, version: &str) -> Result<(), Refusal> {
        if self.removals.is_empty() || version_of(&self.removals) != version {
            return Err(conflict("What would be removed has changed."));
        }
        Ok(())
    }

    pub(super) fn order(&mut self, version: &str, remove: bool) -> Result<(), Refusal> {
        self.is_what_was_shown(version)?;
        let asks = std::mem::take(&mut self.removals);
        let order = if remove { Order::Remove } else { Order::Keep };
        self.out.push(Effect::Order(order(asks)));
        Ok(())
    }
}
