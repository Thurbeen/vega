use std::fs::File;

use crate::fleet::{self, Client, Task};
use crate::pages::{Interface, Store, saved_files};
use crate::text::clean;

fn can_be_read(client: &Client, task: &Task, path: &str) -> bool {
    let real = fleet::in_workspace(&client.workspace_roots(task), path);
    real.is_ok_and(|real| real.is_file() && File::open(real).is_ok())
}

fn entered_in(client: &Client, task: &Task, artifact: &str) -> Vec<String> {
    let mut revisions = task.status.declared.iter();
    let was_shown =
        revisions.any(|fact| fact.id == artifact && Interface::of(task, fact).is_some());
    let name = clean(artifact);
    match saved_files(task, artifact) {
        Ok(files) if !files.is_empty() => {
            let each = files.iter().map(|file| {
                let file = file.to_string_lossy();
                let found = can_be_read(client, task, &file);
                let doubt = if found { "" } else { " cannot be read" };
                format!("what you entered in {name}{doubt}: {}", clean(&file))
            });
            each.collect()
        }
        Ok(_) if !was_shown => Vec::new(),
        _ => vec![format!(
            "{name} does not say which files hold what you entered"
        )],
    }
}

pub fn held_by(client: &Client, pages: &Store, task: &Task) -> Vec<String> {
    let in_use = pages.is_in_use(task);
    let mut held = Vec::from_iter(in_use.then(|| "you may still use its interface".to_owned()));
    for artifact in task.artifacts() {
        held.extend(entered_in(client, task, &artifact.id));
    }
    held
}
