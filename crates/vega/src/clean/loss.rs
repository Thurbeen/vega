use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::held::Held;
use super::output::{
    MARK_OF_A_FLEET_WORKSPACE, Output, checkouts, children, has_tag, holds_a_mount, is_from_git,
    is_plain_folder, is_shared, name_of, program_that_uses, run_git,
};
use super::programs::Program;
use super::{Loss, the_first_of, why_it_stays};
use crate::fleet::{Change, Client, Task};

const AFTER_LABEL: &str = "vega.fleet.dev/after";
const SOURCES_OF_A_FLEET_WORKSPACE: &str = ".fleet-sources";
const NOTES_OF_CARGO: [&str; 3] = [
    "CACHEDIR.TAG",
    ".rustc_info.json",
    ".rustdoc_fingerprint.json",
];
const UNFINISHED: [&str; 9] = [
    "MERGE_HEAD",
    "MERGE_AUTOSTASH",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
    "NOTES_MERGE_WORKTREE",
    "sequencer",
    "rebase-apply",
    "rebase-merge",
];
const SUBMODULE: &[u8] = b"160000 ";

#[derive(Default)]
struct Unsaved {
    changed: BTreeSet<PathBuf>,
    is_more_than_its_files: bool,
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

fn tracked_in_spite_of_ignore_rules(checkout: &Path) -> Option<BTreeSet<PathBuf>> {
    let words = ["ls-files", "-c", "-i", "--exclude-standard", "-z"];
    let told = ask(checkout, &words)?;
    let paths = told.split(|byte| *byte == 0).filter(|one| !one.is_empty());
    Some(paths.map(|one| OsStr::from_bytes(one).into()).collect())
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
    let in_spite = tracked_in_spite_of_ignore_rules(checkout)?;
    let mut unsaved = Unsaved::default();
    for entry in status
        .split(|byte| *byte == 0)
        .filter(|one| !one.is_empty())
    {
        let (kind, path) = entry.split_at_checked(3)?;
        let path = PathBuf::from(OsStr::from_bytes(path));
        if kind != b"!! " {
            let is_staged_and_changed = kind != b"?? " && !kind[..2].contains(&b' ');
            unsaved.is_more_than_its_files |= is_staged_and_changed || in_spite.contains(&path);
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

fn git_folder(checkout: &Path, which: &str) -> Option<PathBuf> {
    let words = ["rev-parse", "--path-format=absolute", which];
    let told = ask(checkout, &words)?;
    let folder = PathBuf::from(OsStr::from_bytes(told.strip_suffix(b"\n")?));
    std::fs::canonicalize(folder).ok()
}

fn holds_its_repository(checkout: &Path) -> Option<bool> {
    let folder = git_folder(checkout, "--git-common-dir")?;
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

fn head_of_a_branch(checkout: &Path) -> Option<String> {
    let name = ask(checkout, &["symbolic-ref", "-q", "HEAD"])?;
    if !name.starts_with(b"refs/heads/") {
        return None;
    }
    let head = ask(checkout, &["rev-parse", "--verify", "HEAD"])?;
    Some(String::from_utf8(head).ok()?.trim().to_owned())
}

fn is_merged_as_it_is(checkout: &Path, changes: &[Change]) -> bool {
    let head = ask(checkout, &["rev-parse", "--verify", "HEAD"]);
    let head = head.and_then(|head| String::from_utf8(head).ok());
    head.is_some_and(|head| is_merged(head.trim(), changes))
}

fn not_committed(checkout: &Path, unsaved: &Unsaved) -> Option<Held> {
    let why = the_first_of("not committed", &unsaved.changed)?;
    Some(if unsaved.is_more_than_its_files {
        why.into()
    } else {
        Held::files(why, checkout, &unsaved.changed, Loss::NotCommitted)
    })
}

fn is_a_repository(path: &Path) -> bool {
    name_of(path) == ".git" || (path.join("HEAD").is_file() && path.join("objects").is_dir())
}

fn holds_a_repository(folder: &Path, its_own: &Path) -> Option<bool> {
    for path in children(folder).ok()? {
        if path == its_own {
            continue;
        }
        if is_a_repository(&path) || (is_plain_folder(&path) && holds_a_repository(&path, its_own)?)
        {
            return Some(true);
        }
    }
    Some(false)
}

fn hidden_in_its_git_folder(checkout: &Path) -> Option<Option<Held>> {
    let folder = git_folder(checkout, "--git-dir")?;
    let has = |name: &&str| folder.join(name).symlink_metadata().is_ok();
    Some(if has(&"modules") {
        Some("what git keeps of a submodule".into())
    } else if UNFINISHED.iter().any(has) {
        Some("a merge, rebase or the like that is not finished".into())
    } else {
        None
    })
}

fn mounted_in(checkout: &Path) -> Option<Held> {
    let whole = std::fs::canonicalize(checkout);
    match whole.and_then(|whole| holds_a_mount(&whole)) {
        Ok(false) => None,
        Ok(true) => Some("another folder is mounted in its checkout".into()),
        Err(_) => Some("whether a folder is mounted in its checkout is unknown".into()),
    }
}

fn lost_with_checkout(checkout: &Path, changes: &[Change]) -> Option<Vec<Held>> {
    let unsaved = unsaved_in(checkout)?;
    let ignored = the_first_of(
        "ignored by git and not proven to be a build",
        &unsaved.ignored,
    );
    let mut lost: Vec<Held> = [
        not_committed(checkout, &unsaved),
        ignored.map(|why| Held::files(why, checkout, &unsaved.ignored, Loss::Ignored)),
    ]
    .into_iter()
    .flatten()
    .collect();
    lost.extend(mounted_in(checkout));
    lost.extend(hidden_in_its_git_folder(checkout)?);
    if !ask(checkout, &["for-each-ref", "refs/worktree"])?.is_empty() {
        lost.push("commits under a name that goes with its checkout".into());
    }
    if holds_a_repository(checkout, &checkout.join(".git"))? {
        lost.push("a repository inside its checkout".into());
    }
    let commits = commits_on_no_remote(checkout)?;
    if commits > 0 && !is_merged_as_it_is(checkout, changes) {
        let why = format!("commits on no remote: {commits}");
        lost.push(match head_of_a_branch(checkout) {
            Some(head) => Held::commits(why, commits, &head),
            None => why.into(),
        });
    }
    if holds_its_repository(checkout)? {
        lost.push("a repository of its own, whose branches go with it".into());
    }
    let left = commits_no_branch_holds(checkout, changes)?;
    if left > 0 {
        lost.push(format!("commits no branch holds: {left}").into());
    }
    let tracked = ask(checkout, &["ls-files", "-s", "-z"])?;
    let mut tracked = tracked.split(|byte| *byte == 0);
    if tracked.any(|entry| entry.starts_with(SUBMODULE)) {
        lost.push("a submodule, which VEGA does not look into".into());
    }
    let tags = ask(checkout, &["ls-files", "-v", "-z"])?;
    let is_not_compared = |entry: &[u8]| {
        let tag = entry.first();
        tag.is_some_and(|tag| tag.is_ascii_lowercase() || *tag == b'S')
    };
    if tags.split(|byte| *byte == 0).any(is_not_compared) {
        lost.push("files whose changes git was told not to show".into());
    }
    Some(lost)
}

fn named(pid: u32) -> String {
    let name = Program::read(pid).map_or_else(|| "unknown".to_owned(), |program| program.name);
    format!("{name} ({pid})")
}

fn holds_more_than(checkouts: &[PathBuf]) -> bool {
    let is_known = |path: &PathBuf| {
        let marks = [MARK_OF_A_FLEET_WORKSPACE, SOURCES_OF_A_FLEET_WORKSPACE];
        checkouts.contains(path) || marks.contains(&name_of(path))
    };
    let mut workspaces = checkouts.iter().filter_map(|checkout| checkout.parent());
    workspaces.any(|folder| !children(folder).is_ok_and(|all| all.iter().all(is_known)))
}

fn lost_with_folders(client: &Client, task: &Task, all: &[Task], changes: &[Change]) -> Vec<Held> {
    if task.runs_elsewhere() {
        return vec!["it ran on another computer, where VEGA does not look".into()];
    }
    let mut lost: Vec<Held> = Vec::new();
    let checkouts = checkouts(task);
    let given = task.spec.workspace.iter().filter(|one| is_from_git(one));
    let unreadable = || Held::from("a checkout cannot be read");
    if checkouts.len() < given.count() {
        lost.push(unreadable());
    }
    for checkout in &checkouts {
        if is_shared(checkout, task, all) {
            lost.push("another Task uses its checkout".into());
        }
        lost.extend(lost_with_checkout(checkout, changes).unwrap_or_else(|| vec![unreadable()]));
    }
    if holds_more_than(&checkouts) {
        lost.push("files beside its checkout".into());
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
        lost.push("files that are in no repository".into());
    }
    let has_a_place = task.status.workspace.is_some();
    let is_known = || worked_in.iter().any(|root| root.is_dir());
    if task.spec.workspace.is_empty() && has_a_place && !is_known() {
        lost.push("VEGA does not know where it worked".into());
    }
    let user_of = |checkout: &PathBuf| match program_that_uses(checkout, checkout) {
        Ok(found) => found.map(|pid| format!("a program uses its checkout: {}", named(pid))),
        Err(_) => Some("whether a program uses its checkout is unknown".to_owned()),
    };
    if lost.iter().all(Held::may_be_given_up) {
        lost.extend(checkouts.iter().find_map(user_of).map(Held::from));
    }
    lost
}

fn is_part_of_a_name(one: char) -> bool {
    one.is_alphanumeric() || "-_.".contains(one)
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

pub fn held_by(client: &Client, task: &Task, all: &[Task], changes: &[Change]) -> Vec<Held> {
    let opened = task.status.declared.iter();
    let opened = opened.filter(|fact| fact.kind == "ChangeRequest");
    let opened: BTreeSet<&str> = opened.map(|fact| fact.url.as_str()).collect();
    let is_its_own = |change: &&Change| opened.contains(change.url.as_str());
    let its_own: Vec<Change> = changes.iter().filter(is_its_own).cloned().collect();
    let waits = waits_on(task, all).into_iter().map(Held::from);
    let mut held: Vec<Held> = waits.collect();
    held.extend(why_it_stays(task).map(Held::from));
    if its_own.len() < opened.len() {
        held.push("a change it opened cannot be read".into());
    }
    let is_settled = |change: &Change| ["merged", "closed"].contains(&change.state.as_str());
    if !its_own.iter().all(is_settled) {
        held.push("its change is open".into());
    }
    held.extend(lost_with_folders(client, task, all, &its_own));
    held
}

#[cfg(test)]
mod tests {
    use super::mounted_in;
    use std::path::Path;

    #[test]
    fn a_folder_mounted_in_a_checkout_cannot_be_given_up() {
        let held = mounted_in(Path::new("/")).expect("the computer has mounts");
        assert!(!held.may_be_given_up());
        let plain = tempfile::tempdir().expect("a folder");
        assert!(mounted_in(plain.path()).is_none());
    }
}
