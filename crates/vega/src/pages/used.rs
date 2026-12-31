use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use super::live::Interface;
use super::{Error, Store, make_private, plain};
use crate::fleet::Task;
use crate::home::write_private;

const DONE: &str = "done";

fn is_inside(path: &Path) -> bool {
    let mut parts = path.components();
    path.components().next().is_some() && parts.all(|part| matches!(part, Component::Normal(_)))
}

pub fn saved_files(task: &Task, artifact: &str) -> Result<BTreeSet<PathBuf>, Error> {
    let mut saved = BTreeSet::new();
    for fact in &task.status.declared {
        let may_be_it = fact.id == artifact || fact.id.is_empty();
        if fact.unread.is_some() && may_be_it {
            return Err(Error::Unread);
        }
        if fact.kind == "Artifact" && fact.id == artifact {
            saved.extend(fact.live.saved.iter().cloned());
        }
    }
    if saved.iter().all(|path| is_inside(path)) {
        Ok(saved)
    } else {
        Err(Error::Unread)
    }
}

impl Store {
    fn done_file(&self, task: &Task, artifact: &str) -> Result<PathBuf, Error> {
        let (name, uid) = (task.name(), &task.metadata.uid);
        if [name, uid, artifact].into_iter().all(plain) {
            let folder = self.dir.join(format!("{name}.{uid}")).join(artifact);
            Ok(folder.join(DONE))
        } else {
            Err(Error::Unnamed)
        }
    }

    pub fn is_done(&self, task: &Task, artifact: &str, revision: u64) -> bool {
        let file = self.done_file(task, artifact);
        let word = file.ok().and_then(|file| fs::read_to_string(file).ok());
        let done = word.and_then(|word| word.trim().parse::<u64>().ok());
        done.is_some_and(|done| done >= revision)
    }

    pub fn finish(&self, task: &Task, artifact: &str, revision: u64) -> Result<(), Error> {
        let file = self.done_file(task, artifact)?;
        make_private(file.parent().unwrap_or(&self.dir))?;
        Ok(write_private(&file, format!("{revision}\n").as_bytes())?)
    }

    pub fn resume(&self, task: &Task, artifact: &str) -> Result<(), Error> {
        match fs::remove_file(self.done_file(task, artifact)?) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why.into()),
            _ => Ok(()),
        }
    }

    pub fn is_in_use(&self, task: &Task) -> bool {
        let is_unsure =
            task.status.declared.iter().any(|fact| {
                fact.unread.is_some() && ["Artifact", ""].contains(&fact.kind.as_str())
            });
        let mut artifacts = task.artifacts().into_iter();
        is_unsure
            || artifacts.any(|one| {
                Interface::of(task, one).is_some() && !self.is_done(task, &one.id, one.revision)
            })
    }
}
