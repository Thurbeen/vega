use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::fleet::Task;

pub(super) const MARK_OF_A_FLEET_WORKSPACE: &str = ".fleet-workspace.json";
const TAG: &str = "CACHEDIR.TAG";
const TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
const DEEPEST: usize = 6;
const LEAST_FREE_PERCENT: u64 = 5;
const LEAST_FREE_BYTES: u64 = 2 << 30;
const PROFILES: [&str; 2] = ["debug", "release"];
const EXAMPLES: &str = "examples";
const BUILD: &str = "build";
const OLD_FINGERPRINTS: &str = ".fingerprint";
const FINGERPRINT: &str = "fingerprint";
const INCREMENTAL: &str = "incremental";
const ENDINGS: [&str; 15] = [
    "d", "o", "a", "rlib", "rmeta", "so", "dylib", "wasm", "exe", "dll", "lib", "pdb", "dwo",
    "dwp", "bc",
];
const HASHED: [&str; 2] = ["deps", OLD_FINGERPRINTS];
const LOCK: &str = ".cargo-";
const MEDIA: [&str; 34] = [
    "png", "jpg", "jpeg", "gif", "webp", "avif", "heic", "tif", "tiff", "bmp", "svg", "pdf", "mp4",
    "mov", "mkv", "webm", "avi", "m4v", "mp3", "wav", "ogg", "flac", "aac", "m4a", "glb", "gltf",
    "fbx", "blend", "psd", "exr", "obj", "stl", "kra", "xcf",
];
const GIT_LOCATION: [&str; 10] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
];

pub(super) fn is_plain_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_file())
}

pub(super) fn name_of(path: &Path) -> &str {
    path.file_name().and_then(OsStr::to_str).unwrap_or_default()
}

pub(super) fn children(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect()
}

fn folders_of(task: &Task) -> Vec<PathBuf> {
    let made = task
        .status
        .workspace
        .iter()
        .flat_map(|one| one.dirs.clone());
    let sources = task.spec.workspace.iter().filter_map(|one| one.as_str());
    let given = sources.filter_map(|url| url.strip_prefix("file://"));
    made.chain(given.map(PathBuf::from)).collect()
}

pub(super) fn is_shared(checkout: &Path, task: &Task, all: &[Task]) -> bool {
    let others = all
        .iter()
        .filter(|one| one.metadata.uid != task.metadata.uid);
    let overlaps = |dir: PathBuf| dir.starts_with(checkout) || checkout.starts_with(dir);
    let real = |dir: PathBuf| fs::canonicalize(&dir).unwrap_or(dir);
    others.flat_map(folders_of).map(real).any(overlaps)
}

pub(super) fn is_from_git(source: &Value) -> bool {
    source.as_str().is_some_and(|url| url.starts_with("git+"))
}

pub(super) fn checkouts(task: &Task) -> Vec<PathBuf> {
    let Some(workspace) = task.status.workspace.as_ref() else {
        return Vec::new();
    };
    if task.runs_elsewhere() || task.spec.workspace.len() != workspace.dirs.len() {
        return Vec::new();
    }
    let sources = task.spec.workspace.iter();
    let made_by_fleet = |dir: &PathBuf| {
        let mark = dir.parent().map(|key| key.join(MARK_OF_A_FLEET_WORKSPACE));
        is_plain_folder(dir) && mark.is_some_and(|mark| is_plain_file(&mark))
    };
    let dirs = sources.zip(workspace.dirs.iter().cloned());
    let dirs = dirs.filter(|(source, _)| is_from_git(source));
    dirs.filter_map(|(_, dir)| fs::canonicalize(dir).ok())
        .filter(made_by_fleet)
        .collect()
}

pub(super) fn has_tag(folder: &Path) -> bool {
    let tag = folder.join(TAG);
    is_plain_file(&tag) && fs::read(tag).is_ok_and(|tag| tag.starts_with(TAG_SIGNATURE))
}

fn is_a_hash(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|one| one.is_ascii_hexdigit())
}

fn after_the_last_dash(path: &Path) -> &str {
    let name = name_of(path).split('.').next().unwrap_or_default();
    name.rsplit_once('-').map_or("", |(_, last)| last)
}

fn is_named_with_a_hash(path: &Path) -> bool {
    let ending = path
        .extension()
        .map(|ending| ending.to_str().unwrap_or("?"));
    let is_built = is_plain_folder(path) || ending.is_none_or(|one| ENDINGS.contains(&one));
    is_built && is_a_hash(after_the_last_dash(path))
}

fn is_an_incremental_session(path: &Path) -> bool {
    let id = after_the_last_dash(path);
    let is_of_an_id = |one: u8| one.is_ascii_digit() || one.is_ascii_lowercase();
    is_plain_folder(path) && id.len() == 13 && id.bytes().all(is_of_an_id)
}

fn is_a_list_of_cargo(path: &Path) -> bool {
    let program = path.with_extension("");
    let text = fs::read(path).unwrap_or_default();
    let about = text.split(|byte| *byte == b':').next().unwrap_or_default();
    let about = Path::new(OsStr::from_bytes(about));
    path.extension().is_some_and(|ending| ending == "d")
        && about.file_stem() == program.file_name()
        && about.parent().and_then(Path::file_name) == path.parent().and_then(Path::file_name)
}

fn is_a_result_of_cargo(path: &Path) -> bool {
    let is_linked = fs::symlink_metadata(path).is_ok_and(|one| one.is_file() && one.nlink() > 1);
    is_linked || is_a_list_of_cargo(path)
}

fn all_below(folder: &Path, is_known: impl Fn(&Path) -> bool) -> io::Result<bool> {
    Ok(children(folder)?.iter().all(|path| is_known(path)))
}

fn is_a_profile_of_cargo(folder: &Path) -> io::Result<bool> {
    let is_a_package = |path: &Path| {
        let holds_hashes =
            || all_below(path, |one| is_plain_folder(one) && is_a_hash(name_of(one)));
        is_plain_folder(path) && (is_named_with_a_hash(path) || holds_hashes().unwrap_or(false))
    };
    let is_known = |path: &Path| match name_of(path) {
        name if !is_plain_folder(path) => name.starts_with(LOCK) || is_a_result_of_cargo(path),
        BUILD => all_below(path, is_a_package).unwrap_or(false),
        EXAMPLES => all_below(path, |one| {
            is_named_with_a_hash(one) || (!is_plain_folder(one) && is_a_result_of_cargo(one))
        })
        .unwrap_or(false),
        INCREMENTAL => all_below(path, is_an_incremental_session).unwrap_or(false),
        name if HASHED.contains(&name) => all_below(path, is_named_with_a_hash).unwrap_or(false),
        _ => false,
    };
    all_below(folder, is_known)
}

fn is_media(path: &Path) -> bool {
    let ending = path.extension().and_then(OsStr::to_str);
    ending.is_some_and(|ending| MEDIA.contains(&ending.to_ascii_lowercase().as_str()))
}

fn bytes_without_work_of_a_person(folder: &Path) -> io::Result<Option<u64>> {
    let mut bytes = 0;
    for path in children(folder)? {
        let found = fs::symlink_metadata(&path)?;
        if name_of(&path).ends_with(".git") || is_media(&path) {
            return Ok(None);
        }
        if found.is_dir() {
            let Some(below) = bytes_without_work_of_a_person(&path)? else {
                return Ok(None);
            };
            bytes += below;
        } else {
            bytes += found.blocks() * 512 / found.nlink().max(1);
        }
    }
    Ok(Some(bytes))
}

fn profiles_of(target: &Path) -> Vec<PathBuf> {
    let triples = children(target).unwrap_or_default().into_iter();
    let triples = triples.filter(|path| is_plain_folder(path) && has_tag(path));
    let homes = triples.chain([target.to_owned()]);
    let profiles = homes.flat_map(|home| PROFILES.map(|name| home.join(name)));
    profiles.filter(|path| is_plain_folder(path)).collect()
}

fn found_below(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    for path in children(folder).unwrap_or_default() {
        let is_repository = fs::symlink_metadata(path.join(".git")).is_ok();
        if name_of(&path) == ".git" || is_repository || !is_plain_folder(&path) {
            continue;
        }
        let is_beside_a_crate = path.with_file_name("Cargo.toml").is_file();
        if name_of(&path) == "target" && is_beside_a_crate && has_tag(&path) {
            found.extend(profiles_of(&path));
        } else if depth < DEEPEST && name_of(&path) != "node_modules" {
            found_below(&path, depth + 1, found);
        }
    }
}

pub(super) fn run_git(checkout: &Path, args: &[&OsStr]) -> Option<std::process::Output> {
    let mut command = Command::new("git");
    for name in GIT_LOCATION {
        command.env_remove(name);
    }
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .arg("-C")
        .arg(checkout);
    command.args(["-c", "core.fsmonitor=false"]).args(args);
    let out = command.stdin(Stdio::null()).output().ok()?;
    out.status.success().then_some(out)
}

fn git_knows_nothing_of(checkout: &Path, path: &Path) -> bool {
    let about = |verb: &str, flag: &str| {
        let words = [verb, flag, "--"].map(OsStr::new);
        run_git(checkout, &[&words[..], &[path.as_os_str()]].concat())
    };
    let is_ignored = about("check-ignore", "-q").is_some();
    is_ignored && about("ls-files", "-z").is_some_and(|files| files.stdout.is_empty())
}

fn unescaped(field: &[u8]) -> PathBuf {
    let mut plain = Vec::new();
    let mut rest = field;
    while let Some((first, after)) = rest.split_first() {
        let digits = after
            .get(..3)
            .and_then(|digits| std::str::from_utf8(digits).ok());
        let code = digits.and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code.filter(|_| *first == b'\\') {
            Some(code) => {
                plain.push(code);
                rest = after.get(3..).unwrap_or_default();
            }
            None => {
                plain.push(*first);
                rest = after;
            }
        }
    }
    PathBuf::from(OsStr::from_bytes(&plain))
}

fn holds_a_mount(folder: &Path) -> io::Result<bool> {
    let mounts = fs::read("/proc/self/mountinfo")?;
    let mut places = mounts
        .split(|byte| *byte == b'\n')
        .filter_map(|line| line.split(|byte| *byte == b' ').nth(4));
    Ok(places.any(|place| unescaped(place).starts_with(folder)))
}

fn is_used_by_a_program(checkout: &Path, output: &Path) -> io::Result<bool> {
    let name = output.as_os_str().as_bytes();
    let is_named = |text: Vec<u8>| text.windows(name.len()).any(|part| part == name);
    let is_another = |pid: u32| pid != std::process::id();
    let programs = children(Path::new("/proc"))?;
    let mut programs = programs
        .iter()
        .filter(|path| name_of(path).parse().is_ok_and(is_another));
    Ok(programs.any(|program| {
        let works_there =
            fs::read_link(program.join("cwd")).is_ok_and(|at| at.starts_with(checkout));
        let open = children(&program.join("fd")).unwrap_or_default();
        let mut links = open.into_iter().chain([program.join("exe")]);
        works_there
            || links.any(|link| fs::read_link(link).is_ok_and(|at| at.starts_with(output)))
            || ["cmdline", "maps"]
                .iter()
                .any(|text| fs::read(program.join(text)).is_ok_and(is_named))
    }))
}

fn is_nearly_full(free: u64, all: u64) -> bool {
    free < LEAST_FREE_BYTES || free < all / 100 * LEAST_FREE_PERCENT
}

pub fn disk_is_nearly_full(task: &Task) -> bool {
    checkouts(task).iter().any(|checkout| {
        rustix::fs::statvfs(checkout).is_ok_and(|disk| {
            let bytes = |blocks: u64| blocks.saturating_mul(disk.f_frsize);
            is_nearly_full(bytes(disk.f_bavail), bytes(disk.f_blocks))
        })
    })
}

#[derive(Debug)]
pub struct Output {
    checkout: PathBuf,
    path: PathBuf,
    pub bytes: u64,
}

impl Output {
    pub(super) fn proven(checkout: &Path, path: PathBuf) -> io::Result<Option<Self>> {
        let is_safe = is_a_profile_of_cargo(&path)?
            && !holds_a_mount(&path)?
            && !is_used_by_a_program(checkout, &path)?
            && git_knows_nothing_of(checkout, &path);
        if !is_safe {
            return Ok(None);
        }
        let bytes = bytes_without_work_of_a_person(&path)?;
        Ok(bytes.map(|bytes| Self {
            checkout: checkout.to_owned(),
            path,
            bytes,
        }))
    }

    pub fn name(&self) -> String {
        let name = self.path.strip_prefix(&self.checkout);
        name.unwrap_or(&self.path).to_string_lossy().into_owned()
    }

    fn lock_paths(&self) -> io::Result<Vec<PathBuf>> {
        let mut locks = children(&self.path)?;
        locks.retain(|path| name_of(path).starts_with(LOCK));
        Ok(locks)
    }

    fn lock(&self) -> io::Result<Option<Vec<File>>> {
        let mut held = Vec::new();
        for path in self.lock_paths()? {
            let lock = File::open(path)?;
            if lock.try_lock().is_err() {
                return Ok(None);
            }
            held.push(lock);
        }
        Ok(Some(held))
    }

    fn forget_that_it_is_fresh(&self) -> io::Result<()> {
        for package in folders_in(&self.path.join(BUILD)) {
            for unit in folders_in(&package) {
                remove_folder(&unit.join(FINGERPRINT))?;
            }
        }
        remove_folder(&self.path.join(OLD_FINGERPRINTS))
    }

    fn remove_while_it_stays_recognised(&self) -> io::Result<()> {
        let locks = self.lock_paths()?;
        self.forget_that_it_is_fresh()?;
        for path in children(&self.path)? {
            if !is_plain_folder(&path) && !locks.contains(&path) {
                fs::remove_file(path)?;
            }
        }
        for path in children(&self.path.join(EXAMPLES)).unwrap_or_default() {
            if !is_plain_folder(&path) && !is_named_with_a_hash(&path) {
                fs::remove_file(path)?;
            }
        }
        remove_folder(&self.path.join(EXAMPLES))?;
        for path in children(&self.path)? {
            if is_plain_folder(&path) {
                fs::remove_dir_all(path)?;
            }
        }
        for lock in locks {
            fs::remove_file(lock)?;
        }
        fs::remove_dir(&self.path)
    }

    pub fn remove(&self, is_still_finished: impl Fn() -> bool) -> io::Result<bool> {
        let Some(_held_until_removed) = self.lock()? else {
            return Ok(false);
        };
        let is_proven = Self::proven(&self.checkout, self.path.clone())?.is_some();
        if !is_proven || !is_still_finished() {
            return Ok(false);
        }
        self.remove_while_it_stays_recognised()?;
        Ok(true)
    }
}

fn folders_in(folder: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if is_plain_folder(folder) {
        folders = children(folder).unwrap_or_default();
        folders.retain(|path| is_plain_folder(path));
    }
    folders
}

fn remove_folder(path: &Path) -> io::Result<()> {
    if is_plain_folder(path) {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

pub fn made_by_builds(task: &Task, all: &[Task]) -> Vec<Output> {
    let mut proven = Vec::new();
    for checkout in checkouts(task) {
        if is_shared(&checkout, task, all) {
            continue;
        }
        let mut found = Vec::new();
        found_below(&checkout, 1, &mut found);
        let outputs = found.into_iter();
        proven.extend(outputs.filter_map(|path| Output::proven(&checkout, path).ok().flatten()));
    }
    proven
}

#[cfg(test)]
mod tests {
    use super::{is_nearly_full, unescaped};
    use std::path::Path;

    const GIB: u64 = 1 << 30;

    #[test]
    fn a_disk_is_nearly_full_below_a_twentieth_or_two_gibibytes_or_without_room_at_all() {
        assert!(is_nearly_full(19 * GIB, 400 * GIB));
        assert!(!is_nearly_full(21 * GIB, 400 * GIB));
        assert!(is_nearly_full(GIB, 10 * GIB));
        assert!(!is_nearly_full(3 * GIB, 10 * GIB));
        assert!(is_nearly_full(0, 400 * GIB));
    }

    #[test]
    fn a_mounted_folder_is_found_whatever_its_name() {
        assert_eq!(unescaped(b"/a\\040b/\\134c"), Path::new("/a b/\\c"));
        assert_eq!(unescaped(b"/plain"), Path::new("/plain"));
    }
}
