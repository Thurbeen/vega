use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::Desk;
use crate::fleet::Task;

fn was_replaced(task: &Task, tasks: &[&Task]) -> bool {
    let ended = task.status.concluded_at();
    let went_wrong = matches!(task.outcome(), Some("stuck" | "failed"));
    went_wrong
        && ended > 0
        && tasks
            .iter()
            .any(|other| other.metadata.creation_timestamp > ended)
}

fn ended_as(tasks: &[&Task]) -> &'static str {
    let counts = tasks.iter().filter(|task| !was_replaced(task, tasks));
    let outcomes: Vec<&str> = counts.filter_map(|task| task.outcome()).collect();
    let words = [
        ("failed", "failed"),
        ("stuck", "stuck"),
        ("shipped", "done"),
    ];
    let first = words.iter().find(|(outcome, _)| outcomes.contains(outcome));
    first.map_or("nothing to do", |(_, word)| word)
}

fn view(request: &str, tasks: &[&Task]) -> Value {
    let result = |task: &&Task| task.status.result.as_ref().map(|r| r.summary.clone());
    let results: Vec<String> = tasks.iter().filter_map(result).collect();
    let changes: Vec<String> = tasks
        .iter()
        .map(|task| task.change())
        .filter(|change| !change.is_empty())
        .collect();
    let names: Vec<&str> = tasks.iter().map(|task| task.name()).collect();
    json!({"request": request, "ended": ended_as(tasks), "at": ended_at(tasks),
        "tasks": names, "results": results, "changes": changes})
}

fn ended_at(tasks: &[&Task]) -> u64 {
    let at = tasks.iter().map(|task| task.status.concluded_at());
    at.max().unwrap_or_default()
}

impl Desk {
    pub(super) fn finished_view(&self) -> Vec<Value> {
        let mut requests: BTreeMap<String, Vec<&Task>> = BTreeMap::new();
        for task in &self.board.workers {
            requests.entry(task.request()).or_default().push(task);
        }
        requests.retain(|_, tasks| tasks.iter().all(|task| task.outcome().is_some()));
        let mut finished: Vec<(String, Vec<&Task>)> = requests.into_iter().collect();
        finished.sort_by_key(|(_, tasks)| std::cmp::Reverse(ended_at(tasks)));
        finished
            .iter()
            .map(|(request, tasks)| view(request, tasks))
            .collect()
    }
}
