use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::demo::{make_private, write_private};
use crate::fleet::{self, Client, PARENT_LABEL};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the first Task runs only in a scratch store on the fake runtime")]
    RealStore,
    #[error(transparent)]
    Fleet(#[from] fleet::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub const NAME: &str = "first-light";
pub const QUESTION: &str = "gate-approval-g1";
pub const WAITS: usize = 600;

pub const PLAN: &str = "# First light

A harmless first Task: it writes one greeting file in its own scratch folder and nothing else.

## Steps

```flow
Read the brief -> Plan -> Ask you -> Write the file -> Deliver
```

## The greeting

The file holds one line that greets you by the name you chose.

| Choice | File | Words |
| --- | --- | --- |
| A | greeting.txt | Short and plain |
| B | greeting.txt | A line of Doom's lexicon |

## Delivery

The worker records its result in Fleet with the file's path as evidence.
";

pub fn question() -> Value {
    json!({"kind": "Question", "id": QUESTION,
    "text": "1. Tone of the greeting: A plain, B Doom's lexicon. Recommend A: it is exact.",
    "items": [{"id": "tone", "title": "Tone of the greeting", "anchor": "The greeting",
        "recommend": "A", "reason": "it is exact", "options": [
            {"key": "A", "label": "Plain", "changes": "the file says: Welcome."},
            {"key": "B", "label": "Doom's lexicon", "changes": "the file says: Rip and tear, until it is done."},
        ]}]})
}

pub fn run(client: &Client, parent: &str, pace: Duration, waits: usize) -> Result<(), Error> {
    if !client.fake() {
        return Err(Error::RealStore);
    }
    let tasks = client.tasks()?;
    let known = tasks.iter().find(|task| task.name() == NAME);
    if known.is_some_and(|task| task.status.result.is_some()) {
        return Ok(());
    }
    if known.is_none() {
        let uid = tasks
            .iter()
            .find(|task| task.name() == parent)
            .map(|task| task.metadata.uid.clone())
            .unwrap_or_default();
        client.apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": NAME, "labels": {(PARENT_LABEL): parent, "gateway.fleet.dev/parent-uid": uid}},
            "spec": {"harness": "claude", "workspace": [], "dispatch": true,
                "brief": "Use the thurstack skill.\n\nWrite one greeting file in your scratch folder. Ask which tone first."}}))?;
        let _ = client.reconcile();
        thread::sleep(3 * pace);
    }
    let declared =
        |id: &str| known.is_some_and(|task| task.status.declared.iter().any(|d| d.id == id));
    let folder = client.scratch_workspace(NAME);
    make_private(&folder)?;
    write_private(&folder.join("plan.md"), PLAN.as_bytes())?;
    if !declared("plan") {
        client.declare(
            NAME,
            &json!({"kind": "Artifact", "id": "plan", "type": "plan", "title": "First light",
                "revision": 1, "summary": "one greeting file",
                "source": {"path": "plan.md", "media": "text/markdown"}, "questions": [QUESTION]}),
        )?;
    }
    if !declared(QUESTION) {
        client.declare(NAME, &question())?;
    }
    for _ in 0..waits {
        thread::sleep(pace);
        let Ok(tasks) = client.tasks() else {
            continue;
        };
        let answered = tasks
            .iter()
            .any(|task| task.name() == NAME && task.status.answered.contains_key(QUESTION));
        if answered {
            thread::sleep(2 * pace);
            let _ = write_private(&folder.join("greeting.txt"), b"Welcome.\n");
            client.result(
                NAME,
                "shipped",
                "Wrote greeting.txt in its scratch folder. A stand-in played the worker, so the file holds the plain greeting whatever was picked: Welcome.",
            )?;
            return Ok(());
        }
    }
    Ok(())
}
