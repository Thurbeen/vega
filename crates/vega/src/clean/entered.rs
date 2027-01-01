use std::collections::BTreeSet;
use std::fs::File;
use std::path::PathBuf;

use super::the_first_of;
use crate::fleet::{self, Client, Task};
use crate::pages::{self, Interface, Store, saved_files};
use crate::text::clean;

fn can_be_read(client: &Client, task: &Task, path: &str) -> bool {
    let real = fleet::in_workspace(&client.workspace_roots(task), path);
    real.is_ok_and(|real| real.is_file() && File::open(real).is_ok())
}

fn entered_in(client: &Client, task: &Task, artifact: &str) -> Vec<String> {
    let name = clean(artifact);
    let Ok(files) = saved_files(task, artifact) else {
        return vec![format!("what {name} declares cannot be read")];
    };
    let mut revisions = task.status.declared.iter();
    let was_shown = revisions.any(|fact| fact.id == artifact && Interface::is_named_in(fact));
    if files.is_empty() && was_shown {
        return vec![format!(
            "{name} does not say which files hold what you entered"
        )];
    }
    let (found, lost): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) = files
        .into_iter()
        .partition(|file| can_be_read(client, task, &file.to_string_lossy()));
    let entered = format!("what you entered in {name}");
    let kept = the_first_of(&entered, &found);
    kept.into_iter()
        .chain(the_first_of(&format!("{entered} cannot be read"), &lost))
        .collect()
}

pub fn held_by(client: &Client, store: &Store, task: &Task) -> Vec<String> {
    let in_use = store.is_in_use(task);
    let mut held = Vec::from_iter(in_use.then(|| "you may still use its interface".to_owned()));
    for artifact in task.artifacts() {
        let is_kept = match store.find(task, artifact) {
            Ok(kept) => kept.is_some(),
            Err(why) => matches!(why, pages::Error::NoSource),
        };
        if artifact.unread.is_some() || !is_kept {
            held.push(format!("VEGA kept no copy of {}", clean(&artifact.id)));
        }
        held.extend(entered_in(client, task, &artifact.id));
    }
    held
}
