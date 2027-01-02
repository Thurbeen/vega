use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::fleet::{self, Client, Decl, Task};
use crate::home::make_private;
use crate::web;

mod beside;
mod frame;
mod kinds;
mod live;
mod outside;
mod probe;
mod reach;
mod serve;
mod used;

pub(crate) use kinds::is_unknown;
use kinds::{picture_kind, shown_by};
pub use live::Interface;
pub use outside::Outside;
pub use reach::{ASKS, Mistake, Reach, asked_by};
pub use serve::{FRAMES, Opened, SANDBOX, Server, serve};
pub use used::saved_files;

pub(crate) const FILE_LIMIT: u64 = 256 << 20;
const FOLDER_LIMIT: u64 = 1 << 30;
pub(crate) const FILES: usize = 5_000;
const PIECE: u64 = 64 << 10;
pub(crate) const INDEX: &str = "index.html";
const SETTLED_AFTER: Duration = Duration::from_secs(2);
const ALLOWED: &str = ".allowed.json";
const TAKING: &str = ".taking-";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("its Task, id or revision cannot name a folder")]
    Unnamed,
    #[error("it names no file")]
    NoSource,
    #[error("its folder has no {INDEX}")]
    NoIndex,
    #[error("it is larger than VEGA keeps: {FILES} files, {} MB a file, {} MB in all", FILE_LIMIT >> 20, FOLDER_LIMIT >> 20)]
    TooLarge,
    #[error("its worker is still writing it")]
    Unsettled,
    #[error("its worker runs on another host, and VEGA reads only this one")]
    Elsewhere,
    #[error("its worker declared it in a form VEGA cannot read")]
    Unread,
    #[error("its Task has no workspace, so VEGA does not know where its file is")]
    NoWorkspace,
    #[error(transparent)]
    Source(#[from] fleet::Error),
    #[error("it could not be copied: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub folder: String,
    pub main: PathBuf,
}

impl Copy {
    pub fn picture(&self) -> bool {
        let name = self.main.file_name().and_then(|name| name.to_str());
        name.is_some_and(|name| picture_kind(name).is_some())
    }

    pub fn places(&self) -> Option<&'static str> {
        let name = self.main.file_name().and_then(|name| name.to_str());
        name.and_then(shown_by)
    }

    pub fn markdown(&self) -> bool {
        let extension = self.main.extension().and_then(|ext| ext.to_str());
        extension.is_some_and(|ext| {
            ["md", "markdown"]
                .iter()
                .any(|md| ext.eq_ignore_ascii_case(md))
        })
    }
}

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn folder(task: &Task, artifact: &str, revision: u64) -> Result<String, Error> {
        let (name, uid) = (task.name(), &task.metadata.uid);
        if [name, uid, artifact].into_iter().all(plain) && revision > 0 {
            Ok(format!("{name}.{uid}/{artifact}/r{revision}"))
        } else {
            Err(Error::Unnamed)
        }
    }

    pub fn find(&self, task: &Task, artifact: &Decl) -> Result<Option<Copy>, Error> {
        let folder = Self::folder(task, &artifact.id, artifact.revision)?;
        let source = artifact.source.as_ref().ok_or(Error::NoSource)?;
        let dir = self.dir.join(&folder);
        let named = Path::new(&source.path)
            .file_name()
            .map(|name| dir.join(name));
        let main = named
            .filter(|named| named.is_file())
            .unwrap_or_else(|| dir.join(INDEX));
        Ok(main.is_file().then_some(Copy { folder, main }))
    }

    pub fn keep(&self, client: &Client, task: &Task, artifact: &Decl) -> Result<Copy, Error> {
        if artifact.unread.is_some() {
            return Err(Error::Unread);
        }
        if let Some(kept) = self.find(task, artifact)? {
            return Ok(kept);
        }
        let folder = Self::folder(task, &artifact.id, artifact.revision)?;
        self.take(client, task, artifact, &folder)?;
        self.find(task, artifact)?.ok_or(Error::NoSource)
    }

    fn take(
        &self,
        client: &Client,
        task: &Task,
        artifact: &Decl,
        folder: &str,
    ) -> Result<(), Error> {
        let source = artifact.source.as_ref().ok_or(Error::NoSource)?;
        let declared = Path::new(&source.path).file_name().ok_or(Error::NoSource);
        let roots = client.workspace_roots(task);
        let real = fleet::in_workspace(&roots, &source.path).map_err(|why| {
            if task.runs_elsewhere() {
                Error::Elsewhere
            } else if !task.has_workspace() && !roots.iter().any(|root| root.is_dir()) {
                Error::NoWorkspace
            } else {
                Error::Source(why)
            }
        })?;
        let whole = if real.is_dir() {
            if !real.join(INDEX).is_file() {
                return Err(Error::NoIndex);
            }
            Some(look_through(&real)?)
        } else {
            None
        };
        make_private(&self.dir)?;
        let taken = tempfile::Builder::new()
            .prefix(TAKING)
            .tempdir_in(&self.dir)?;
        let place = self.dir.join(folder);
        let before = revision_before(&place);
        let copying = Copying {
            from: real,
            to: taken.path().to_owned(),
            before,
        };
        match whole {
            Some(found) => copying.folder(&found)?,
            None => copying.file(declared?)?,
        }
        make_private(place.parent().unwrap_or(&self.dir))?;
        if place.exists() {
            fs::remove_dir_all(&place)?;
        }
        fs::rename(taken.path(), &place)?;
        Ok(())
    }

    pub fn sweep(&self) {
        let left = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        for entry in left {
            if entry.file_name().to_string_lossy().starts_with(TAKING) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }

    pub fn prune(&self, known: &BTreeSet<String>) -> io::Result<usize> {
        let mut removed = 0;
        let kept = match fs::read_dir(&self.dir) {
            Ok(kept) => kept,
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(why) => return Err(why),
        };
        for entry in kept {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let uid = name.rsplit_once('.').map(|(_, uid)| uid);
            if uid.is_some_and(|uid| plain(&name) && !known.contains(uid)) {
                fs::remove_dir_all(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

fn settled(info: &fs::Metadata) -> Result<(), Error> {
    let age = info.modified()?.elapsed();
    if age.is_ok_and(|age| age < SETTLED_AFTER) {
        Err(Error::Unsettled)
    } else {
        Ok(())
    }
}

fn fits(info: &fs::Metadata) -> Result<(), Error> {
    if info.len() > FILE_LIMIT {
        Err(Error::TooLarge)
    } else {
        settled(info)
    }
}

fn revision_before(place: &Path) -> Option<PathBuf> {
    let revision = |path: &Path| {
        let name = path.file_name()?.to_str()?;
        name.strip_prefix('r')?.parse::<u64>().ok()
    };
    let this = revision(place)?;
    fs::read_dir(place.parent()?)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| revision(path).is_some_and(|other| other < this))
        .max_by_key(|path| revision(path))
}

fn same_bytes(one: &Path, other: &Path) -> io::Result<bool> {
    let (Some((mut one, size)), Some((mut other, other_size))) =
        (web::whole_file(one), web::whole_file(other))
    else {
        return Ok(false);
    };
    if size != other_size {
        return Ok(false);
    }
    let (mut left, mut right) = (Vec::new(), Vec::new());
    loop {
        left.clear();
        right.clear();
        (&mut one).take(PIECE).read_to_end(&mut left)?;
        (&mut other).take(PIECE).read_to_end(&mut right)?;
        if left != right {
            return Ok(false);
        }
        if left.is_empty() {
            return Ok(true);
        }
    }
}

struct Copying {
    from: PathBuf,
    to: PathBuf,
    before: Option<PathBuf>,
}

impl Copying {
    fn one(&self, real: &Path, name: &Path) -> Result<(), Error> {
        let info = fs::metadata(real)?;
        fits(&info)?;
        let to = self.to.join(name);
        let kept = self.before.as_ref().map(|before| before.join(name));
        let same = kept.filter(|kept| same_bytes(real, kept).unwrap_or(false));
        if same.is_some_and(|kept| fs::hard_link(kept, &to).is_ok()) {
            return Ok(());
        }
        let (from, size) = web::whole_file(real)
            .ok_or_else(|| Error::Io(io::Error::other("it cannot be read")))?;
        let copied = io::copy(&mut from.take(size + 1), &mut fs::File::create(&to)?)?;
        let now = fs::metadata(real)?;
        if copied != info.len() || now.modified()? != info.modified()? {
            return Err(Error::Unsettled);
        }
        Ok(())
    }

    fn folder(&self, found: &Folder) -> Result<(), Error> {
        for dir in &found.dirs {
            fs::create_dir_all(self.to.join(dir))?;
        }
        for file in &found.files {
            self.one(&self.from.join(file), file)?;
        }
        Ok(())
    }

    fn file(&self, name: &OsStr) -> Result<(), Error> {
        let folder = self.from.parent().ok_or(Error::NoSource)?;
        let mut files = vec![PathBuf::from(name)];
        let mut seen = BTreeSet::from([PathBuf::from(name)]);
        self.one(&self.from, Path::new(name))?;
        let (mut at, mut size) = (0, 0);
        while let Some(file) = files.get(at).cloned() {
            at += 1;
            for named in beside::loaded_by(&self.to, &file) {
                if !seen.insert(named.clone()) {
                    continue;
                }
                let length = beside::size_of(folder, &named);
                let fits = |length: &u64| size + length <= FOLDER_LIMIT && files.len() < FILES;
                let Some(length) = length.filter(fits) else {
                    continue;
                };
                let place = self.to.join(&named);
                fs::create_dir_all(place.parent().unwrap_or(&self.to))?;
                match self.one(&folder.join(&named), &named) {
                    Ok(()) => {
                        size += length;
                        files.push(named);
                    }
                    Err(Error::Unsettled) => return Err(Error::Unsettled),
                    Err(_) => drop(fs::remove_file(place)),
                }
            }
        }
        Ok(())
    }
}

struct Folder {
    dirs: Vec<PathBuf>,
    files: Vec<PathBuf>,
}

fn look_through(real: &Path) -> Result<Folder, Error> {
    let mut found = Folder {
        dirs: vec![PathBuf::new()],
        files: Vec::new(),
    };
    let (mut entries, mut size, mut at) = (0, 0, 0);
    let mut unsettled = false;
    while let Some(dir) = found.dirs.get(at).cloned() {
        at += 1;
        unsettled |= settled(&fs::metadata(real.join(&dir))?).is_err();
        for entry in fs::read_dir(real.join(&dir))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') || kind.is_symlink() {
                continue;
            }
            entries += 1;
            if kind.is_dir() {
                found.dirs.push(dir.join(name));
            } else if kind.is_file() {
                let info = entry.metadata()?;
                size += info.len();
                match fits(&info) {
                    Err(Error::Unsettled) => unsettled = true,
                    fits => fits?,
                }
                fs::File::open(entry.path())?;
                found.files.push(dir.join(name));
            }
            if entries > FILES || size > FOLDER_LIMIT {
                return Err(Error::TooLarge);
            }
        }
    }
    if unsettled {
        Err(Error::Unsettled)
    } else {
        Ok(found)
    }
}
