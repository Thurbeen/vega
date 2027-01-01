use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::Loss;
use super::output::{children, is_plain_folder};
use crate::text::clean;

const LISTED: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost {
    lines: Vec<(Loss, String)>,
    marks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub why: String,
    may_be_given_up: Option<Lost>,
}

impl From<String> for Held {
    fn from(why: String) -> Self {
        Self {
            why,
            may_be_given_up: None,
        }
    }
}

impl From<&str> for Held {
    fn from(why: &str) -> Self {
        why.to_owned().into()
    }
}

fn marks_of(path: &Path) -> Option<Vec<String>> {
    let Ok(found) = fs::symlink_metadata(path) else {
        return (!path.try_exists().ok()?).then(|| vec![format!("{path:?} is gone")]);
    };
    if !is_plain_folder(path) {
        let (size, mode) = (found.len(), found.mode());
        let written = (found.mtime(), found.mtime_nsec());
        let changed = (found.ctime(), found.ctime_nsec());
        return Some(vec![format!(
            "{path:?} {size} {mode} {written:?} {changed:?}"
        )]);
    }
    let mut inside = children(path).ok()?;
    inside.sort();
    let mut marks = vec![format!("{path:?}")];
    for path in inside {
        marks.extend(marks_of(&path)?);
    }
    Some(marks)
}

impl Held {
    pub fn files(why: String, checkout: &Path, files: &BTreeSet<PathBuf>, loss: Loss) -> Self {
        let how = match loss {
            Loss::Ignored => "ignored by git",
            _ => "not committed",
        };
        let marks: Option<Vec<_>> = files
            .iter()
            .map(|file| marks_of(&checkout.join(file)))
            .collect();
        let first = files.iter().take(LISTED);
        let mut lines: Vec<String> = first
            .map(|file| format!("{} is {how}", clean(&file.to_string_lossy())))
            .collect();
        match files.len().saturating_sub(LISTED) {
            0 => {}
            1 => lines.push(format!("1 more file is {how}")),
            more => lines.push(format!("{more} more files are {how}")),
        }
        let may_be_given_up = marks.map(|marks| Lost {
            lines: lines.into_iter().map(|line| (loss, line)).collect(),
            marks: marks.concat(),
        });
        Self {
            why,
            may_be_given_up,
        }
    }

    pub fn commits(why: String, count: u64, head: &str) -> Self {
        let line = match count {
            1 => "1 commit is on no remote".to_owned(),
            more => format!("{more} commits are on no remote"),
        };
        Self {
            why,
            may_be_given_up: Some(Lost {
                lines: vec![(Loss::OnNoRemote, line)],
                marks: vec![head.to_owned()],
            }),
        }
    }

    pub fn may_be_given_up(&self) -> bool {
        self.may_be_given_up.is_some()
    }
}

pub fn what_a_person_may_give_up(held: &[Held]) -> Option<(Vec<(Loss, String)>, String)> {
    let lost: Option<Vec<&Lost>> = held
        .iter()
        .map(|one| one.may_be_given_up.as_ref())
        .collect();
    let lost = lost.filter(|lost| !lost.is_empty())?;
    let lines = lost.iter().flat_map(|one| one.lines.clone()).collect();
    let marks: Vec<_> = held
        .iter()
        .map(|one| &one.why)
        .chain(lost.iter().flat_map(|one| &one.marks))
        .collect();
    let digest = Sha256::digest(format!("{marks:?}").as_bytes());
    let print = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    Some((lines, print))
}
