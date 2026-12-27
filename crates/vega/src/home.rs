use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub voice: String,
    pub agent: String,
    pub limits: String,
    pub sound: bool,
    pub logo: String,
    pub look: String,
    pub mouse: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: String::new(),
            voice: "plain".to_owned(),
            agent: String::new(),
            limits: "draft".to_owned(),
            sound: false,
            logo: String::new(),
            look: String::new(),
            mouse: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct State {
    pub setup_step: usize,
    pub setup_done: bool,
    pub first_task: bool,
    pub sessions: BTreeMap<String, String>,
    pub seen: BTreeMap<String, String>,
    pub opened: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Line {
    pub who: String,
    pub text: String,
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
    pub profile: Profile,
    pub state: State,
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
        self.kept = read(file).unwrap_or_default();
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

const KEPT_LINES: usize = 80;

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
            profile: read(&dir.join("profile.json")).unwrap_or_default(),
            state: read(&dir.join("state.json")).unwrap_or_default(),
            lock: None,
            queue: Queue::open(dir.join("from-fleet.json")),
        })
    }

    pub fn save(&self) -> io::Result<()> {
        let file = self.dir.join("profile.json");
        let mut profile = self.profile.clone();
        if let Some(stored) = read::<Profile>(&file) {
            profile.mouse = stored.mouse;
        }
        write(&file, &profile)?;
        write(&self.dir.join("state.json"), &self.state)
    }

    pub fn save_mouse(&mut self, on: bool) -> io::Result<()> {
        let file = self.dir.join("profile.json");
        self.profile.mouse = on;
        let mut stored = read::<Profile>(&file).unwrap_or_else(|| self.profile.clone());
        stored.mouse = on;
        write(&file, &stored)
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

    pub fn unlock(&mut self) {
        self.lock = None;
    }

    pub fn draft(&self, task: &str, question: &str) -> PathBuf {
        let sum = Sha256::digest(format!("{task}\0{question}").as_bytes());
        let name: String = sum[..12].iter().map(|b| format!("{b:02x}")).collect();
        self.dir.join("drafts").join(format!("{name}.json"))
    }

    pub fn workspace(&self) -> io::Result<PathBuf> {
        let dir = self.dir.join("workspace");
        make_private(&dir)?;
        Ok(dir)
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

    pub fn transcript(&self) -> Vec<Line> {
        read(&self.dir.join("transcript.json")).unwrap_or_default()
    }

    pub fn save_transcript(&self, lines: &[Line]) -> io::Result<()> {
        let from = lines.len().saturating_sub(KEPT_LINES);
        write(&self.dir.join("transcript.json"), &lines[from..])
    }
}

fn make_private(dir: &Path) -> io::Result<()> {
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

fn read<T: DeserializeOwned + Default + Serialize>(path: &Path) -> Option<T> {
    let found: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let mut kept = serde_json::to_value(T::default()).ok()?;
    match (&mut kept, found) {
        (Value::Object(kept), Value::Object(found)) => {
            for (field, value) in found {
                let Some(slot) = kept.get_mut(&field) else {
                    continue;
                };
                let before = std::mem::replace(slot, value);
                if serde_json::from_value::<T>(Value::Object(kept.clone())).is_err() {
                    kept[&field] = before;
                }
            }
        }
        (kept, found) => *kept = found,
    }
    serde_json::from_value(kept).ok()
}

fn write<T: Serialize + ?Sized>(path: &Path, from: &T) -> io::Result<()> {
    let raw = serde_json::to_vec_pretty(from).map_err(io::Error::other)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    io::Write::write_all(&mut tmp, &raw)?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
