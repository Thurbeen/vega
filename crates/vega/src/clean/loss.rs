use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::output::{
    MARK_OF_A_FLEET_WORKSPACE, Output, checkouts, children, has_tag, is_from_git, is_plain_folder,
    is_shared, is_used_by_a_program, name_of, run_git,
};
use super::{the_first_of, why_it_stays};
use crate::fleet::{Change, Client, OPENED_LABEL, Task};

const AFTER_LABEL: &str = "vega.fleet.dev/after";
const SOURCES_OF_A_FLEET_WORKSPACE: &str = ".fleet-sources";
const NOTES_OF_CARGO: [&str; 3] = [
    "CACHEDIR.TAG",
    ".rustc_info.json",
    ".rustdoc_fingerprint.json",
];
const SUBMODULE: &[u8] = b"160000 ";

#[derive(Default)]
struct Unsaved {
    changed: BTreeSet<PathBuf>,
    ignored: BTreeSet<PathBuf>,
}

fn not_proven_in_target(checkout: &Path, target: &Path) -> Option<BTreeSet<PathBuf>> {
    let mut found = BTreeSet::new();
    for path in children(target).ok()? {
        if is_plain_folder(&path) && has_tag(&path) {
            found.extend(not_proven_in_target(checkout, &path)?);
            continue;
        }
        let is_a_note = !is_plain_folder(&path) && NOTES_OF_CARGO.contains(&name_of(&path));
        let is_a_build = || matches!(Output::proven(checkout, path.clone()), Ok(Some(_)));
        if !is_a_note && !(is_plain_folder(&path) && is_a_build()) {
            found.insert(path);
        }
    }
    Some(found)
}

fn not_proven(checkout: &Path, ignored: PathBuf) -> Option<BTreeSet<PathBuf>> {
    let is_of_cargo = name_of(&ignored) == "target"
        && ignored.with_file_name("Cargo.toml").is_file()
        && is_plain_folder(&ignored)
        && has_tag(&ignored);
    if is_of_cargo {
        not_proven_in_target(checkout, &ignored)
    } else {
        Some(BTreeSet::from([ignored]))
    }
}

fn ask(checkout: &Path, words: &[&str]) -> Option<Vec<u8>> {
    let words: Vec<_> = words.iter().map(OsStr::new).collect();
    let told = run_git(checkout, &words)?;
    told.stderr.is_empty().then_some(told.stdout)
}

fn unsaved_in(checkout: &Path) -> Option<Unsaved> {
    let status = ask(
        checkout,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=none",
        ],
    )?;
    let mut unsaved = Unsaved::default();
    for entry in status
        .split(|byte| *byte == 0)
        .filter(|one| !one.is_empty())
    {
        let (kind, path) = entry.split_at_checked(3)?;
        let path = PathBuf::from(OsStr::from_bytes(path));
        if kind != b"!! " {
            unsaved.changed.insert(path);
            continue;
        }
        let whole: PathBuf = checkout.join(path).components().collect();
        for path in not_proven(checkout, whole)? {
            let short = path.strip_prefix(checkout).unwrap_or(&path);
            unsaved.ignored.insert(short.to_owned());
        }
    }
    Some(unsaved)
}

fn commits_on_no_remote(checkout: &Path) -> Option<u64> {
    let counted = ask(
        checkout,
        &["rev-list", "--count", "HEAD", "--not", "--remotes"],
    )?;
    String::from_utf8(counted).ok()?.trim().parse().ok()
}

fn holds_its_repository(checkout: &Path) -> Option<bool> {
    let words = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let told = ask(checkout, &words)?;
    let folder = PathBuf::from(OsStr::from_bytes(told.strip_suffix(b"\n")?));
    let folder = std::fs::canonicalize(folder).ok()?;
    Some(folder.starts_with(std::fs::canonicalize(checkout).ok()?))
}

fn is_merged(commit: &str, changes: &[Change]) -> bool {
    let mut changes = changes.iter();
    changes.any(|change| change.state == "merged" && change.head == commit)
}

fn is_a_commit(name: &str) -> bool {
    [40, 64].contains(&name.len()) && name.bytes().all(|one| one.is_ascii_hexdigit())
}

fn commits_no_branch_holds(checkout: &Path, changes: &[Change]) -> Option<u64> {
    ask(checkout, &["reflog", "exists", "HEAD"])?;
    let steps = ask(
        checkout,
        &["log", "-g", "--no-show-signature", "--format=%gs", "HEAD"],
    )?;
    let steps = String::from_utf8_lossy(&steps);
    if steps.trim().is_empty() {
        return None;
    }
    let left = steps.lines().filter_map(|step| {
        let from = step.strip_prefix("checkout: moving from ")?;
        from.split(' ').next().filter(|name| is_a_commit(name))
    });
    let (merged, left): (BTreeSet<&str>, BTreeSet<&str>) =
        left.partition(|commit| is_merged(commit, changes));
    if left.is_empty() {
        return Some(0);
    }
    let mut words = vec!["rev-list", "--count"];
    words.extend(left);
    words.extend(["--not", "--branches", "--tags", "--remotes", "HEAD"]);
    words.extend(merged);
    String::from_utf8(ask(checkout, &words)?)
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn is_merged_as_it_is(checkout: &Path, changes: &[Change]) -> bool {
    let head = ask(checkout, &["rev-parse", "--verify", "HEAD"]);
    let head = head.and_then(|head| String::from_utf8(head).ok());
    head.is_some_and(|head| is_merged(head.trim(), changes))
}

fn lost_with_checkout(checkout: &Path, changes: &[Change]) -> Option<Vec<String>> {
    let unsaved = unsaved_in(checkout)?;
    let ignored = "ignored by git and not proven to be a build";
    let mut lost: Vec<String> = [
        the_first_of("not committed", &unsaved.changed),
        the_first_of(ignored, &unsaved.ignored),
    ]
    .into_iter()
    .flatten()
    .collect();
    let commits = commits_on_no_remote(checkout)?;
    if commits > 0 && !is_merged_as_it_is(checkout, changes) {
        lost.push(format!("commits on no remote: {commits}"));
    }
    if holds_its_repository(checkout)? {
        lost.push("a repository of its own, whose branches go with it".to_owned());
    }
    let left = commits_no_branch_holds(checkout, changes)?;
    if left > 0 {
        lost.push(format!("commits no branch holds: {left}"));
    }
    let tracked = ask(checkout, &["ls-files", "-s", "-z"])?;
    let mut tracked = tracked.split(|byte| *byte == 0);
    if tracked.any(|entry| entry.starts_with(SUBMODULE)) {
        lost.push("a submodule, which VEGA does not look into".to_owned());
    }
    let tags = ask(checkout, &["ls-files", "-v", "-z"])?;
    let is_not_compared = |entry: &[u8]| {
        let tag = entry.first();
        tag.is_some_and(|tag| tag.is_ascii_lowercase() || *tag == b'S')
    };
    if tags.split(|byte| *byte == 0).any(is_not_compared) {
        lost.push("files whose changes git was told not to show".to_owned());
    }
    Some(lost)
}

fn holds_more_than(checkouts: &[PathBuf]) -> bool {
    let is_known = |path: &PathBuf| {
        let marks = [MARK_OF_A_FLEET_WORKSPACE, SOURCES_OF_A_FLEET_WORKSPACE];
        checkouts.contains(path) || marks.contains(&name_of(path))
    };
    let mut workspaces = checkouts.iter().filter_map(|checkout| checkout.parent());
    workspaces.any(|folder| !children(folder).is_ok_and(|all| all.iter().all(is_known)))
}

fn lost_with_folders(
    client: &Client,
    task: &Task,
    all: &[Task],
    changes: &[Change],
) -> Vec<String> {
    if task.runs_elsewhere() {
        return vec!["it ran on another computer, where VEGA does not look".to_owned()];
    }
    let mut lost = Vec::new();
    let checkouts = checkouts(task);
    let given = task.spec.workspace.iter().filter(|one| is_from_git(one));
    let unreadable = || "a checkout cannot be read".to_owned();
    if checkouts.len() < given.count() {
        lost.push(unreadable());
    }
    for checkout in &checkouts {
        if is_shared(checkout, task, all) {
            lost.push("another Task uses its checkout".to_owned());
        }
        lost.extend(lost_with_checkout(checkout, changes).unwrap_or_else(|| vec![unreadable()]));
    }
    if holds_more_than(&checkouts) {
        lost.push("files beside its checkout".to_owned());
    }
    let holds_files = |folder: &PathBuf| match children(folder) {
        Ok(files) => !files.is_empty(),
        Err(why) => why.kind() != ErrorKind::NotFound,
    };
    let worked_in = if task.spec.workspace.is_empty() {
        client.workspace_roots(task)
    } else {
        vec![client.scratch_workspace(task.name())]
    };
    if worked_in.iter().any(holds_files) {
        lost.push("files that are in no repository".to_owned());
    }
    let has_a_place = task.status.workspace.is_some();
    let is_known = || worked_in.iter().any(|root| root.is_dir());
    if task.spec.workspace.is_empty() && has_a_place && !is_known() {
        lost.push("VEGA does not know where it worked".to_owned());
    }
    let is_in_use = |checkout: &PathBuf| is_used_by_a_program(checkout, checkout).unwrap_or(true);
    if lost.is_empty() && checkouts.iter().any(is_in_use) {
        lost.push("a program works in its checkout".to_owned());
    }
    lost
}

fn is_part_of_a_name(one: char) -> bool {
    one.is_alphanumeric() || "-_.".contains(one)
}

fn has_news_nobody_opened(task: &Task) -> bool {
    let mut declared = task.status.declared.iter();
    let has_news = declared.any(|fact| ["Finding", "Page"].contains(&fact.kind.as_str()));
    let opened = task.metadata.labels.get(OPENED_LABEL);
    let opened = opened.and_then(|label| label.split('.').next()?.parse().ok());
    let ended = task.status.result.as_ref().map(|result| result.generation);
    has_news && opened != ended
}

pub fn may_go_with(task: &Task, all: &[Task]) -> bool {
    let is_alone = |checkout: &PathBuf| !is_shared(checkout, task, all);
    waits_on(task, all).is_empty() && checkouts(task).iter().all(is_alone)
}

fn waits_on(task: &Task, all: &[Task]) -> Vec<String> {
    let mut waits = Vec::new();
    for other in all {
        if other.lead() == task.name() && other.outcome().is_none() {
            waits.push(format!("{} still works for it", other.name()));
        } else if other.lead() == task.name() {
            waits.push(format!("{} is a worker of it", other.name()));
        }
        let after = other.metadata.labels.get(AFTER_LABEL);
        let is_after_it = after.is_some_and(|names| {
            let mut names = names.split(|one| !is_part_of_a_name(one));
            names.any(|name| name == task.name())
        });
        if is_after_it && other.outcome().is_none() {
            waits.push(format!("{} comes after it", other.name()));
        }
    }
    if task
        .status
        .threads
        .values()
        .any(|thread| thread.state == "open")
    {
        waits.push("a comment waits for its answer".to_owned());
    }
    if has_news_nobody_opened(task) {
        waits.push("it found a problem that nobody opened yet".to_owned());
    }
    let ended = task
        .outcome()
        .filter(|one| ["stuck", "failed"].contains(one));
    let took_over = |other: &Task| {
        other.metadata.uid != task.metadata.uid
            && other.lead() == task.lead()
            && other.request() == task.request()
            && task.status.concluded_at() > 0
            && other.metadata.creation_timestamp > task.status.concluded_at()
    };
    if let Some(ended) = ended.filter(|_| !all.iter().any(took_over)) {
        waits.push(format!("it ended {ended}, and no later worker took over"));
    }
    waits
}

pub fn held_by(client: &Client, task: &Task, all: &[Task], changes: &[Change]) -> Vec<String> {
    let opened = task.status.declared.iter();
    let opened = opened.filter(|fact| fact.kind == "ChangeRequest");
    let opened: BTreeSet<&str> = opened.map(|fact| fact.url.as_str()).collect();
    let is_its_own = |change: &&Change| opened.contains(change.url.as_str());
    let its_own: Vec<Change> = changes.iter().filter(is_its_own).cloned().collect();
    let mut held = waits_on(task, all);
    held.extend(why_it_stays(task).map(str::to_owned));
    if its_own.len() < opened.len() {
        held.push("a change it opened cannot be read".to_owned());
    }
    let is_settled = |change: &Change| ["merged", "closed"].contains(&change.state.as_str());
    if !its_own.iter().all(is_settled) {
        held.push("its change is open".to_owned());
    }
    held.extend(lost_with_folders(client, task, all, &its_own));
    held
}
