use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::clean::Pace;
use crate::files::Files;

const PACE: &str = "cleaning";
const REMOVES_SINCE: &str = "removes-since";
const KEPT_WORKERS: &str = "kept-workers.json";

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Look {
    pub calm: bool,
    pub theme: Theme,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(from = "Kept")]
pub struct Waiting {
    pub id: u64,
    pub text: String,
    pub told: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Kept {
    Text(String),
    Whole {
        #[serde(default)]
        id: u64,
        text: String,
        #[serde(default)]
        told: bool,
    },
}

impl From<Kept> for Waiting {
    fn from(kept: Kept) -> Self {
        match kept {
            Kept::Text(text) => Self {
                id: 0,
                text,
                told: false,
            },
            Kept::Whole { id, text, told } => Self { id, text, told },
        }
    }
}

#[derive(Debug)]
pub struct Home {
    pub dir: PathBuf,
    lock: Option<File>,
    queue: Queue,
}

#[derive(Debug, Clone)]
pub struct Queue {
    file: PathBuf,
    held: Arc<Mutex<Held>>,
}

#[derive(Debug, Default)]
struct Held {
    kept: Vec<Waiting>,
    unread: Vec<Waiting>,
    last: u64,
}

impl Held {
    fn load(&mut self, file: &Path) {
        self.kept = fs::read(file)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        self.last = self.kept.iter().map(|w| w.id).fold(self.last, u64::max);
        for unnumbered in self.kept.iter_mut().filter(|w| w.id == 0) {
            self.last += 1;
            unnumbered.id = self.last;
        }
    }
}

impl Queue {
    fn open(file: PathBuf) -> Self {
        let mut held = Held::default();
        held.load(&file);
        Self {
            file,
            held: Arc::new(Mutex::new(held)),
        }
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn write(&self, held: &Held) -> io::Result<()> {
        let all: Vec<Waiting> = held.kept.iter().chain(&held.unread).cloned().collect();
        write(&self.file, &all)
    }

    pub fn arrive(&self, text: &str) -> io::Result<Waiting> {
        let mut held = self.held();
        held.last += 1;
        let arrived = Waiting {
            id: held.last,
            text: text.to_owned(),
            told: false,
        };
        held.unread.push(arrived.clone());
        let written = self.write(&held);
        if written.is_err() {
            held.unread.pop();
        }
        written.map(|()| arrived)
    }

    pub fn kept(&self) -> Vec<Waiting> {
        self.held().kept.clone()
    }

    fn keep(&self, texts: &[Waiting], read: Option<u64>) -> io::Result<()> {
        let mut held = self.held();
        held.unread.retain(|unread| Some(unread.id) != read);
        held.kept = texts.to_vec();
        self.write(&held)
    }

    fn reload(&self) {
        self.held().load(&self.file);
    }
}

impl Home {
    pub fn open(dir: &Path) -> io::Result<Self> {
        if dir.as_os_str().is_empty() {
            return Err(io::Error::other(
                "no home directory for VEGA: set VEGA_HOME",
            ));
        }
        make_private(dir)?;
        Ok(Self {
            dir: dir.to_owned(),
            lock: None,
            queue: Queue::open(dir.join("from-fleet.json")),
        })
    }

    pub fn lock(&mut self) -> bool {
        if self.lock.is_some() {
            return true;
        }
        let opened = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join("open.lock"));
        match opened {
            Ok(file) if file.try_lock().is_ok() => {
                self.lock = Some(file);
                self.queue.reload();
                true
            }
            _ => false,
        }
    }

    pub fn draft(&self, key: &str) -> PathBuf {
        self.dir.join("drafts").join(format!("{key}.json"))
    }

    pub fn asks(&self, key: &str) -> PathBuf {
        self.dir.join("asks").join(format!("{key}.json"))
    }

    fn pane(&self) -> PathBuf {
        self.dir.join("pane-width")
    }

    pub fn pane_width(&self) -> Option<u16> {
        fs::read_to_string(self.pane()).ok()?.trim().parse().ok()
    }

    pub fn keep_pane_width(&self, width: u16) -> io::Result<()> {
        write_private(&self.pane(), format!("{width}\n").as_bytes())
    }

    fn opened(&self) -> PathBuf {
        self.dir.join("opened-on")
    }

    pub fn opened_on(&self) -> Option<String> {
        let day = fs::read_to_string(self.opened()).ok()?;
        Some(day.trim().to_owned())
    }

    pub fn keep_opened_on(&self, day: &str) -> io::Result<()> {
        write_private(&self.opened(), format!("{day}\n").as_bytes())
    }

    fn look_file(&self) -> PathBuf {
        self.dir.join("look")
    }

    pub fn look(&self) -> Look {
        let kept = fs::read(self.look_file()).unwrap_or_default();
        serde_json::from_slice(&kept).unwrap_or_default()
    }

    pub fn keep_look(&self, look: Look) -> io::Result<()> {
        write_private(&self.look_file(), &serde_json::to_vec(&look)?)
    }

    pub fn keep_pace(&self, pace: Pace) -> io::Result<()> {
        if pace == Pace::Off {
            forget_the_start_of_removals(&self.dir)?;
        }
        write_private(
            &self.dir.join(PACE),
            format!("{}\n", pace.name()).as_bytes(),
        )
    }

    pub fn pages(&self) -> PathBuf {
        self.dir.join("pages")
    }

    pub fn workspace(&self) -> io::Result<PathBuf> {
        let dir = self.dir.join("workspace");
        make_private(&dir)?;
        Ok(dir)
    }

    pub fn empty_folder(&self) -> io::Result<PathBuf> {
        let dir = self.dir.join("reader");
        make_private(&dir)?;
        Ok(dir)
    }

    pub fn files(&self) -> io::Result<Files> {
        Files::open(self.dir.join("files"))
    }

    pub fn adapters(&self) -> PathBuf {
        self.dir.join("adapter")
    }

    pub fn queue(&self) -> Queue {
        self.queue.clone()
    }

    pub fn waiting(&self) -> Vec<Waiting> {
        self.queue.kept()
    }

    pub fn save_waiting(&self, texts: &[Waiting]) -> io::Result<()> {
        self.queue.keep(texts, None)
    }

    pub fn save_waiting_after_reading(&self, texts: &[Waiting], read: u64) -> io::Result<()> {
        self.queue.keep(texts, Some(read))
    }
}

pub fn pace(home: &Path) -> Pace {
    match fs::read_to_string(home.join(PACE)) {
        Ok(kept) => Pace::named(kept.trim()).unwrap_or(Pace::Off),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Pace::default(),
        Err(_) => Pace::Off,
    }
}

pub fn removes_since(home: &Path) -> Option<u64> {
    let kept = fs::read_to_string(home.join(REMOVES_SINCE)).ok()?;
    kept.trim().parse().ok()
}

pub fn start_removals(home: &Path, now: u64) -> io::Result<()> {
    write_private(&home.join(REMOVES_SINCE), format!("{now}\n").as_bytes())
}

pub fn forget_the_start_of_removals(home: &Path) -> io::Result<()> {
    match fs::remove_file(home.join(REMOVES_SINCE)) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

pub fn kept_workers(home: &Path) -> BTreeMap<String, String> {
    let kept = fs::read(home.join(KEPT_WORKERS)).unwrap_or_default();
    serde_json::from_slice(&kept).unwrap_or_default()
}

pub fn keep_workers(home: &Path, kept: &BTreeMap<String, String>) -> io::Result<()> {
    write_private(&home.join(KEPT_WORKERS), &serde_json::to_vec(kept)?)
}

pub(crate) fn make_private(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write<T: Serialize + ?Sized>(path: &Path, from: &T) -> io::Result<()> {
    let raw = serde_json::to_vec_pretty(from).map_err(io::Error::other)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    io::Write::write_all(&mut tmp, &raw)?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub(crate) fn write_private(path: &Path, raw: &[u8]) -> io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    io::Write::write_all(&mut tmp, raw)?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
