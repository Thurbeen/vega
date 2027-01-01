use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::fleet::{Board, Client, PARENT_LABEL, Task};
use crate::plan_mode;

const RELEASE_LIST: &str = "release.sums";
const PROGRAM: &str = "vega";
const PROFILE: &str = include_str!("../harness/vega.toml");
const BEING_REMOVED: &str = ".being-removed";
const NOTES_OF_VEGA: [&str; 2] = [BEING_REMOVED, ".restart-due"];
const SETTINGS_OF_VEGA: [&str; 21] = [
    "adapter",
    "address",
    "asks",
    "cleaning",
    "drafts",
    "files",
    "first.lock",
    "from-fleet.json",
    "kept-workers.json",
    "look",
    "open.lock",
    "opened-on",
    "pages",
    "pane-width",
    "profile.json",
    "reader",
    "removes-since",
    "setup.lock",
    "state.json",
    "vega.sock",
    "window-url",
];
const OTHER_VEGAS: &str = "tasks";
const MOST_NAMED: usize = 8;
const SESSION_ENDS: Duration = Duration::from_secs(60);
const FLEET_ANSWERS: Duration = Duration::from_secs(5);
const PACE: Duration = Duration::from_millis(200);
const NOTHING_REMOVED: &str = "Nothing was removed.";
const FILES_STAY: &str = "VEGA's files are still there.";

pub struct Removal<'a> {
    pub client: &'a Client,
    pub program: PathBuf,
    pub link: PathBuf,
    pub settings_of: &'a dyn Fn(&str) -> Option<PathBuf>,
    pub chosen_settings: Option<String>,
}

struct Found {
    folder: PathBuf,
    released: BTreeMap<PathBuf, String>,
    shipped: Vec<PathBuf>,
    tasks: Vec<String>,
    workers: Vec<String>,
    settings: Vec<PathBuf>,
    may_be_open: Vec<PathBuf>,
    profile: Option<PathBuf>,
    link: Option<PathBuf>,
    stays: Vec<String>,
}

fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

fn is_real_folder(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|kind| kind.is_dir())
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

fn at(path: &Path) -> impl Fn(io::Error) -> String {
    move |why| format!("{}: {why}", path.display())
}

fn decoded(path: &str) -> String {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, after @ ..] = rest {
        let hex = after.get(..2).and_then(|two| std::str::from_utf8(two).ok());
        let byte = hex.and_then(|two| u8::from_str_radix(two, 16).ok());
        match byte.filter(|_| *first == b'%') {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn folder_named(place: &Value) -> Option<PathBuf> {
    let url = place.as_str().or_else(|| place["url"].as_str())?;
    let path = url.strip_prefix("file://")?;
    Some(real(Path::new(&decoded(path))))
}

fn is_a_vega_of(workspace: &Path, task: &Task) -> bool {
    let first = task.spec.workspace.first().and_then(folder_named);
    let is_a_worker = task.metadata.labels.contains_key(PARENT_LABEL);
    !is_a_worker && first.is_some_and(|first| first == workspace)
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

fn named_in(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<PathBuf> = entries.map(|entry| entry.file_name().into()).collect();
    names.sort();
    names
}

fn read_release_list(folder: &Path) -> Option<BTreeMap<PathBuf, String>> {
    let listed = fs::read_to_string(folder.join(RELEASE_LIST)).ok()?;
    let files = listed.lines().filter_map(|line| {
        let (sum, file) = line.split_once("  ")?;
        let file = PathBuf::from(file.strip_prefix("./").unwrap_or(file));
        let is_inside = file
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        is_inside.then(|| (file, sum.to_owned()))
    });
    Some(files.collect())
}

fn is_as_released(folder: &Path, file: &Path, sum: &str) -> bool {
    let parents = file.ancestors().skip(1);
    let is_file = |kind: fs::Metadata| kind.is_file();
    parents
        .map(|parent| folder.join(parent))
        .all(|parent| is_real_folder(&parent))
        && folder.join(file).symlink_metadata().is_ok_and(is_file)
        && fs::read(folder.join(file)).is_ok_and(|bytes| {
            let found = Sha256::digest(bytes);
            let found: String = found.iter().map(|byte| format!("{byte:02x}")).collect();
            found == sum
        })
}

fn others_in(
    folder: &Path,
    inside: &Path,
    released: &BTreeMap<PathBuf, String>,
    known: &BTreeSet<PathBuf>,
) -> io::Result<Vec<PathBuf>> {
    let mut others = Vec::new();
    for entry in fs::read_dir(folder.join(inside))? {
        let entry = entry?;
        let path = inside.join(entry.file_name());
        let is_of_the_release = released.keys().any(|file| file.starts_with(&path));
        if is_of_the_release && entry.file_type()?.is_dir() {
            others.extend(others_in(folder, &path, released, known)?);
        } else if !known.contains(&path) {
            others.push(path);
        }
    }
    others.sort();
    Ok(others)
}

fn some_of(names: &[PathBuf]) -> String {
    let mut named: Vec<String> = names
        .iter()
        .take(MOST_NAMED)
        .map(|name| name.display().to_string())
        .collect();
    if names.len() > MOST_NAMED {
        named.push(format!("{} more", names.len() - MOST_NAMED));
    }
    named.join(", ")
}

impl Removal<'_> {
    fn tasks(&self) -> Result<Vec<Task>, String> {
        if !self.client.config().exists() {
            return Ok(Vec::new());
        }
        self.client
            .tasks()
            .map_err(|why| format!("Fleet did not say which Tasks run this VEGA: {why}."))
    }

    fn look(&self) -> Result<Found, String> {
        let folder = self.program.parent().unwrap_or(Path::new("/")).to_owned();
        let Some(released) = read_release_list(&folder) else {
            return Err(format!(
                "{} has no {RELEASE_LIST}, the list of the files of a release, so VEGA cannot tell its files from yours. For a VEGA from the pasted line, paste the line again, then run `vega remove` again. In a git checkout, `./install.sh --uninstall` takes the Task out.",
                folder.display()
            ));
        };
        let all = self.tasks()?;
        let workspace = real(&folder.join("workspace"));
        let (here, others): (Vec<_>, Vec<_>) =
            all.iter().partition(|task| is_a_vega_of(&workspace, task));
        let is_inside = |place: PathBuf| place.starts_with(&folder);
        if let Some(task) = others.iter().find(|task| {
            task.spec
                .workspace
                .iter()
                .filter_map(folder_named)
                .any(is_inside)
        }) {
            return Err(format!(
                "the Task {} has a place in VEGA's folder {}. Once you no longer need it, delete it, then run `vega remove` again.",
                task.name(),
                folder.display()
            ));
        }
        self.refuse_plan_mode()?;
        let tasks: Vec<String> = here.iter().map(|task| task.name().to_owned()).collect();
        let workers = tasks
            .iter()
            .flat_map(|name| Board::build(&all, name).workers)
            .filter(|worker| worker.status.result.is_none())
            .map(|worker| worker.name().to_owned())
            .collect();

        let mut shipped: Vec<PathBuf> = released
            .iter()
            .filter(|(file, sum)| is_as_released(&folder, file, sum))
            .map(|(file, _)| file.clone())
            .collect();
        let own = NOTES_OF_VEGA
            .iter()
            .chain([&RELEASE_LIST])
            .map(PathBuf::from);
        shipped.extend(own.filter(|file| is_there(&folder.join(file))));
        let known = shipped.iter().cloned().collect();
        let yours = others_in(&folder, Path::new(""), &released, &known).map_err(at(&folder))?;
        let mut stays = Vec::new();
        if !yours.is_empty() {
            stays.push(format!(
                "in VEGA's folder, what is not as released: {}. The folder gets the name {}.kept.…",
                some_of(&yours),
                folder.display()
            ));
        }

        let elsewhere: BTreeSet<&str> = others.iter().map(|task| task.name()).collect();
        let settings = self.settings(&folder, &tasks, &elsewhere, &mut stays);
        let may_be_open = self.may_be_open(&settings, &elsewhere);
        let config = self.client.config();
        if !config.exists() {
            stays.push(format!(
                "any Task of VEGA: there is no Fleet store at {}",
                config.display()
            ));
        }
        let profile = self.client.config().with_file_name("harnesses");
        let profile = Some(profile.join("vega.toml")).filter(|file| is_there(file));
        let is_shared = others.iter().any(|task| task.spec.harness == PROGRAM);
        let is_ours = |file: &PathBuf| fs::read_to_string(file).is_ok_and(|text| text == PROFILE);
        let (profile, kept) = match profile {
            Some(file) if is_shared => (None, Some((file, "which another Task uses"))),
            Some(file) if !is_ours(&file) => {
                (None, Some((file, "which is not as this VEGA wrote it")))
            }
            profile => (profile, None),
        };
        stays.extend(kept.map(|(file, why)| format!("{}, {why}", file.display())));
        Ok(Found {
            shipped,
            tasks,
            workers,
            settings,
            may_be_open,
            profile,
            link: Some(self.link.clone()).filter(|link| real(link) == self.program),
            stays,
            released,
            folder,
        })
    }

    fn may_be_open(&self, settings: &[PathBuf], elsewhere: &BTreeSet<&str>) -> Vec<PathBuf> {
        if let Some(chosen) = &self.chosen_settings {
            return vec![PathBuf::from(chosen)];
        }
        if !settings.is_empty() {
            return settings.to_vec();
        }
        let Some(usual) = (self.settings_of)(PROGRAM) else {
            return Vec::new();
        };
        let tasks = usual.join(OTHER_VEGAS);
        let others = named_in(&tasks)
            .into_iter()
            .filter(|name| !elsewhere.contains(name.to_string_lossy().as_ref()))
            .map(|name| tasks.join(name));
        let first = (!elsewhere.contains(PROGRAM)).then_some(usual);
        first.into_iter().chain(others).collect()
    }

    fn settings(
        &self,
        folder: &Path,
        tasks: &[String],
        elsewhere: &BTreeSet<&str>,
        stays: &mut Vec<String>,
    ) -> Vec<PathBuf> {
        if let Some(chosen) = &self.chosen_settings {
            stays.push(format!("the settings in {chosen}, which VEGA_HOME names"));
            return Vec::new();
        }
        let before = fs::read_to_string(folder.join(BEING_REMOVED)).unwrap_or_default();
        let names: BTreeSet<&str> = before
            .lines()
            .filter(|name| !elsewhere.contains(name))
            .chain(tasks.iter().map(String::as_str))
            .collect();
        let (settings, linked): (Vec<PathBuf>, Vec<PathBuf>) = names
            .iter()
            .filter_map(|name| (self.settings_of)(name))
            .filter(|dir| is_there(dir))
            .partition(|dir| is_real_folder(dir));
        let linked = linked.iter();
        stays.extend(
            linked.map(|dir| format!("the settings in {}, which is a link", dir.display())),
        );
        for dir in &settings {
            let mut others = named_in(dir);
            others.retain(|name| {
                !SETTINGS_OF_VEGA
                    .iter()
                    .chain([&OTHER_VEGAS])
                    .any(|own| name == Path::new(own))
            });
            if !others.is_empty() {
                stays.push(format!("in {}: {}", dir.display(), some_of(&others)));
            }
        }
        let usual = (self.settings_of)(PROGRAM).filter(|_| names.is_empty());
        if let Some(usual) = usual.filter(|dir| is_there(dir)) {
            stays.push(format!(
                "the settings in {}: no Task here says whose they are",
                usual.display()
            ));
        }
        settings
    }

    fn refuse_plan_mode(&self) -> Result<(), String> {
        let on = plan_mode::harnesses_that_run(self.client, &self.program);
        if on.is_empty() {
            return Ok(());
        }
        let off: Vec<String> = on
            .iter()
            .map(|harness| format!("`vega plan-mode off {harness}`"))
            .collect();
        Err(format!(
            "workers in plan mode still need this VEGA. Once they are done, run {}, then `vega remove` again.",
            off.join(" and ")
        ))
    }

    pub fn run(
        &self,
        yes: bool,
        asks: bool,
        answers: &mut impl BufRead,
        out: &mut impl Write,
    ) -> Result<String, String> {
        let nothing = |why: String| format!("{why} {NOTHING_REMOVED}");
        let found = self.look().map_err(nothing)?;
        writeln!(out, "{}", found.listed()).map_err(|why| why.to_string())?;
        if !yes && !asks {
            return Err(nothing("To remove it, run `vega remove --yes`.".to_owned()));
        }
        if !yes && !agrees(answers, out).map_err(|why| why.to_string())? {
            return Ok(NOTHING_REMOVED.to_owned());
        }
        self.end_sessions(&found)?;
        found.is_closed()?;
        found
            .take_away()
            .map_err(|why| format!("this could not be removed: {why}. The rest of VEGA is still there: put that right, then run {} remove again.", quoted(&self.program)))
    }

    fn end_sessions(&self, found: &Found) -> Result<(), String> {
        let tasks = &found.tasks;
        if tasks.is_empty() {
            return Ok(());
        }
        let note = found.folder.join(BEING_REMOVED);
        let before = fs::read_to_string(&note).unwrap_or_default();
        let names: BTreeSet<&str> = before
            .lines()
            .chain(tasks.iter().map(String::as_str))
            .collect();
        let names: Vec<&str> = names.into_iter().collect();
        fs::write(&note, names.join("\n")).map_err(at(&note))?;
        for task in tasks {
            if let Err(why) = self.client.delete_now(task)
                && self
                    .tasks()
                    .is_ok_and(|held| held.iter().any(|held| held.name() == task))
            {
                return Err(format!(
                    "Fleet did not remove the Task {task}: {why}. {FILES_STAY} Run it again."
                ));
            }
        }
        let deadline = Instant::now() + SESSION_ENDS;
        let mut ran_at = Instant::now();
        loop {
            let held = self.tasks();
            let is_held = |task: &Task| tasks.iter().any(|name| name == task.name());
            if held.is_ok_and(|held| !held.iter().any(is_held)) {
                return Ok(());
            }
            if self.client.manager_held() {
                ran_at = Instant::now();
            } else if ran_at.elapsed() >= FLEET_ANSWERS {
                return Err(format!(
                    "Fleet does not run, so it cannot end VEGA's session. {FILES_STAY} Start it with `fleet service start`, or `fleet up`, then run `vega remove` again."
                ));
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "Fleet has not ended VEGA's session yet. {FILES_STAY} Run `vega remove` again in a moment."
                ));
            }
            thread::sleep(PACE);
        }
    }
}

fn agrees(answers: &mut impl BufRead, out: &mut impl Write) -> io::Result<bool> {
    write!(out, "\nRemove VEGA? [y/N] ")?;
    out.flush()?;
    let mut said = String::new();
    answers.read_line(&mut said)?;
    Ok(["y", "yes"].contains(&said.trim().to_lowercase().as_str()))
}

impl Found {
    fn listed(&self) -> String {
        let mut lines = vec!["This goes:".to_owned()];
        let tasks = self.tasks.iter();
        lines.extend(tasks.map(|task| format!("  the Task {task} and its session, at once")));
        let settings = self.settings.iter();
        lines.extend(settings.map(|dir| {
            format!(
                "  the window's settings, pages, questions and unsent answers in {}",
                dir.display()
            )
        }));
        let files = self.profile.iter().chain(&self.link);
        lines.extend(files.map(|file| format!("  {}", file.display())));
        lines.push(format!("  VEGA's own files in {}", self.folder.display()));
        lines.push("This stays:".to_owned());
        if !self.workers.is_empty() {
            lines.push(format!(
                "  the workers {}, which go on without VEGA",
                self.workers.join(", ")
            ));
        }
        lines.extend(self.stays.iter().map(|what| format!("  {what}")));
        lines.push(
            "  Fleet, Claude Code with its sign-in and conversations, and the other tools"
                .to_owned(),
        );
        lines.join("\n")
    }

    fn is_closed(&self) -> Result<(), String> {
        for dir in &self.may_be_open {
            let lock = fs::File::open(dir.join("open.lock"));
            if lock.is_ok_and(|lock| lock.try_lock().is_err()) {
                return Err(format!(
                    "A VEGA with its settings in {} is still open. Close it in its terminal with ctrl+c; if it is a Task of another Fleet store, name that store with FLEET_CONFIG. Then run `vega remove` again. {FILES_STAY}",
                    dir.display()
                ));
            }
        }
        Ok(())
    }

    fn may_go(&self, file: &Path) -> bool {
        let is_a_note = NOTES_OF_VEGA
            .iter()
            .chain([&RELEASE_LIST])
            .any(|note| file == Path::new(note));
        is_a_note
            || self
                .released
                .get(file)
                .is_some_and(|sum| is_as_released(&self.folder, file, sum))
    }

    fn take_away(&self) -> Result<String, String> {
        let last = [
            PathBuf::from(BEING_REMOVED),
            PathBuf::from(RELEASE_LIST),
            PathBuf::from(PROGRAM),
        ];
        for file in self.shipped.iter().filter(|file| !last.contains(file)) {
            if self.may_go(file) {
                remove(&self.folder.join(file))?;
            }
        }
        for dir in &self.settings {
            for name in SETTINGS_OF_VEGA {
                remove(&dir.join(name))?;
            }
            let _ = fs::remove_dir(dir.join(OTHER_VEGAS));
            let _ = fs::remove_dir(dir);
            if dir
                .parent()
                .is_some_and(|parent| parent.ends_with(OTHER_VEGAS))
            {
                let _ = dir.parent().map(fs::remove_dir);
            }
        }
        for file in self.profile.iter().chain(&self.link) {
            remove(file)?;
        }
        let kept = self.keep_the_rest(&last)?;
        Ok(match kept {
            Some(kept) => format!("VEGA is removed. What stays is in {}", kept.display()),
            None => "VEGA is removed.".to_owned(),
        })
    }

    fn keep_the_rest(&self, last: &[PathBuf]) -> Result<Option<PathBuf>, String> {
        let mut folders: Vec<&Path> = self
            .shipped
            .iter()
            .flat_map(|file| file.ancestors().skip(1))
            .filter(|folder| !folder.as_os_str().is_empty())
            .collect();
        folders.sort_by_key(|folder| std::cmp::Reverse(folder.components().count()));
        for folder in folders {
            let _ = fs::remove_dir(self.folder.join(folder));
        }
        let goes = last.iter().filter(|file| self.may_go(file));
        let goes: Vec<&PathBuf> = goes.collect();
        let is_all = named_in(&self.folder)
            .iter()
            .all(|name| goes.contains(&name));
        let left = if is_all {
            self.folder.clone()
        } else {
            self.renamed()?
        };
        for file in goes {
            remove(&left.join(file))?;
        }
        Ok(fs::remove_dir(&left).is_err().then_some(left))
    }

    fn renamed(&self) -> Result<PathBuf, String> {
        let beside = self.folder.parent().unwrap_or(Path::new("/"));
        let name = self.folder.file_name().unwrap_or_default();
        let kept = tempfile::Builder::new()
            .prefix(&format!("{}.kept.", name.to_string_lossy()))
            .tempdir_in(beside)
            .map_err(at(beside))?;
        fs::rename(&self.folder, kept.path()).map_err(at(&self.folder))?;
        Ok(kept.keep())
    }
}

fn remove(path: &Path) -> Result<(), String> {
    let gone = if is_real_folder(path) {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match gone {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(at(path)(why)),
        _ => Ok(()),
    }
}
