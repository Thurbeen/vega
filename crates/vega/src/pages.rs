use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::fleet::{self, Client, Decl, Task};
use crate::home::make_private;
use crate::markdown;
use crate::web::{self, Asked, Exchange, Limits, Listener, Site};

const FILE_LIMIT: u64 = 16 << 20;
const FOLDER_LIMIT: u64 = 64 << 20;
const FILES: usize = 512;
const INDEX: &str = "index.html";
const SETTLED_AFTER: Duration = Duration::from_secs(2);
const TAKING: &str = ".taking-";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("its Task, id or revision cannot name a folder")]
    Unnamed,
    #[error("it names no file")]
    NoSource,
    #[error("its folder has no {INDEX}")]
    NoIndex,
    #[error("it is larger than VEGA keeps: {FILES} files, {} MB in all", FOLDER_LIMIT >> 20)]
    TooLarge,
    #[error("its worker is still writing it")]
    Unsettled,
    #[error("its worker runs on another host, and VEGA reads only this one")]
    Elsewhere,
    #[error(transparent)]
    Source(#[from] fleet::Error),
    #[error("it could not be copied: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    folder: String,
    pub main: PathBuf,
}

impl Copy {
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
        match whole {
            Some(found) => copy_folder(&found, &real, taken.path())?,
            None => copy_file(&real, &taken.path().join(declared?))?,
        }
        let place = self.dir.join(folder);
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

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fits(&fs::metadata(path)?)?;
    web::plain_file(path, FILE_LIMIT)
        .ok_or_else(|| Error::Io(io::Error::other("it cannot be read")))
}

fn copy_file(real: &Path, to: &Path) -> Result<(), Error> {
    let (Some(folder), Some(beside)) = (to.parent(), real.parent()) else {
        return Err(Error::NoSource);
    };
    let raw = read(real)?;
    let copied = Copy {
        folder: String::new(),
        main: to.to_owned(),
    };
    fs::write(&copied.main, &raw)?;
    if copied.markdown() {
        let pictures = markdown::pictures(&String::from_utf8_lossy(&raw));
        for picture in pictures.iter().take(FILES) {
            let named = picture.strip_prefix("./").unwrap_or(picture);
            if picture_kind(named).is_none() || !plain(named) {
                continue;
            }
            match read(&beside.join(named)) {
                Ok(raw) => fs::write(folder.join(named), raw)?,
                Err(Error::Unsettled) => return Err(Error::Unsettled),
                Err(_) => {}
            }
        }
    }
    Ok(())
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

fn copy_folder(found: &Folder, real: &Path, to: &Path) -> Result<(), Error> {
    for dir in &found.dirs {
        fs::create_dir_all(to.join(dir))?;
    }
    for file in &found.files {
        fs::write(to.join(file), read(&real.join(file))?)?;
    }
    Ok(())
}

struct Pages {
    dir: PathBuf,
    secret: String,
    origin: String,
    framed_by: String,
}

#[derive(Debug)]
pub struct Server(Listener<Pages>);

pub fn serve(dir: PathBuf, framed_by: &str, limits: Limits) -> web::Result<Server> {
    let secret = web::random_hex(32)?;
    let framed_by = framed_by.to_owned();
    let site = |addr: SocketAddr| Pages {
        dir,
        secret,
        origin: format!("http://{addr}"),
        framed_by,
    };
    Listener::open(limits, site).map(Server)
}

impl Server {
    pub fn origin(&self) -> String {
        self.0.site().origin.clone()
    }

    pub fn url(&self, copy: &Copy) -> String {
        let site = self.0.site();
        let name = copy.main.file_name().unwrap_or_default().to_string_lossy();
        let file = if name == INDEX {
            "".into()
        } else {
            escape(&name)
        };
        format!("{}{file}", site.base(&copy.folder))
    }
}

fn escape(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() || b"._-".contains(&b) => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

impl Pages {
    fn token(&self, folder: &str) -> String {
        let sum = Sha256::digest(format!("{}\0{folder}\0{}", self.secret, self.secret).as_bytes());
        sum[..16].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn base(&self, folder: &str) -> String {
        format!("{}/{}/{folder}/", self.origin, self.token(folder))
    }

    fn policy(&self, folder: &str) -> String {
        let own = self.base(folder);
        format!(
            "sandbox allow-scripts; default-src 'none'; script-src {own} 'unsafe-inline'; style-src {own} 'unsafe-inline'; img-src {own} data:; font-src {own} data:; media-src {own} data:; connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors {}",
            self.framed_by
        )
    }
}

impl Site for Pages {
    fn answer(&self, exchange: Exchange, asked: &Asked<'_>) {
        let parts: Vec<&str> = asked.path.splitn(5, '/').collect();
        let [token, task, artifact, revision, file] = parts[..] else {
            return web::not_found(exchange);
        };
        let folder = format!("{task}/{artifact}/{revision}");
        let whole = [task, artifact, revision].into_iter().all(plain);
        if !whole || !web::same(token, &self.token(&folder)) || asked.request.method != "GET" {
            return web::not_found(exchange);
        }
        let file = if file.is_empty() { INDEX } else { file };
        let inside = !file.contains(['\\', ':', '\0'])
            && Path::new(file)
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
        let raw = inside
            .then(|| web::plain_file(&self.dir.join(&folder).join(file), FILE_LIMIT))
            .flatten();
        match raw {
            Some(raw) => web::reply(
                exchange,
                200,
                kind(file),
                &raw,
                &[
                    ("Content-Security-Policy", &self.policy(&folder)),
                    ("Access-Control-Allow-Origin", "null"),
                    ("X-DNS-Prefetch-Control", "off"),
                ],
            ),
            None => web::not_found(exchange),
        }
    }
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

fn picture_kind(name: &str) -> Option<&'static str> {
    Some(match extension(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

fn kind(name: &str) -> &'static str {
    if let Some(picture) = picture_kind(name) {
        return picture;
    }
    match extension(name).as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "text/plain; charset=utf-8",
    }
}
