use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::json;
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::pages::{self, FILE_LIMIT, FILES, INDEX};
use crate::text::{clean, count};

mod named;
mod script;

use named::{Role, Text, hosts_in_scripts, named};

const PACKED: &str = "packed";
const FOLDERS: &str = "packed/folders.json";
const INDEX_OF_A_FOLDER: &str = "index";
const SECONDS: &str = "300";
const CURL: &str = "curl";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} has no {INDEX}")]
    NoIndex(PathBuf),
    #[error(transparent)]
    Asks(#[from] pages::Mistake),
    #[error("`{CURL}` fetches what a page names, and it did not start: {0}")]
    NoCurl(io::Error),
    #[error("{url} did not come, so the page is as it was: {why}")]
    NotFetched { url: String, why: String },
    #[error("{0} is not the file its integrity attribute names, so the page is as it was")]
    NotTheOne(String),
    #[error("the page names more than {FILES} files")]
    TooMany,
    #[error("{0}: {1}")]
    File(PathBuf, io::Error),
}

struct Address {
    host: String,
    path: String,
}

impl Address {
    fn parse(url: &str) -> Option<Self> {
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("//"))?;
        let rest = rest.split('#').next().unwrap_or_default();
        let (host, path) = match rest.find(['/', '?']) {
            Some(at) if rest[at..].starts_with('/') => (&rest[..at], rest[at..].to_owned()),
            Some(at) => (&rest[..at], format!("/{}", &rest[at..])),
            None => (rest, "/".to_owned()),
        };
        let is_host = |c: char| c.is_ascii_alphanumeric() || ".-:".contains(c);
        let plain = !host.is_empty() && host.chars().all(is_host);
        plain.then(|| Self {
            host: host.to_ascii_lowercase(),
            path,
        })
    }

    fn url(&self) -> String {
        format!("https://{}{}", self.host, self.path)
    }

    fn join(&self, named: &str) -> Option<Self> {
        if named.starts_with("https://") || named.starts_with("//") {
            return Self::parse(named);
        }
        let scheme = named.split(['/', '?']).next().unwrap_or_default();
        if named.is_empty() || named.starts_with('#') || scheme.contains(':') {
            return None;
        }
        let named = named.split('#').next().unwrap_or_default();
        let (path, query) = named.split_at(named.find('?').unwrap_or(named.len()));
        let own = self.path.split('?').next().unwrap_or_default();
        let folder = own.rsplit_once('/').map_or("", |(folder, _)| folder);
        let whole = if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("{folder}/{path}")
        };
        let mut parts: Vec<&str> = Vec::new();
        for part in whole.split('/').skip(1) {
            match part {
                "." => {}
                ".." => drop(parts.pop()),
                part => parts.push(part),
            }
        }
        Some(Self {
            host: self.host.clone(),
            path: format!("/{}{query}", parts.join("/")),
        })
    }

    fn folder(&self) -> String {
        let (path, _) = self.path.split_once('?').unwrap_or((&self.path, ""));
        let mut place = format!("{PACKED}/{}/", self.host.replace(':', "_"));
        let folders = path.trim_matches('/').split('/');
        for folder in folders.filter(|_| path != "/") {
            place.push_str(&plain_name(folder));
            if !pages::is_unknown(folder) {
                place.push('_');
            }
            place.push('/');
        }
        place
    }

    fn place(&self) -> String {
        let (path, query) = self.path.split_once('?').unwrap_or((&self.path, ""));
        let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = Self {
            host: self.host.clone(),
            path: format!("{folder}/"),
        };
        let place = folder.folder();
        let mut name = plain_name(if file.is_empty() {
            INDEX_OF_A_FOLDER
        } else {
            file
        });
        let as_it_is = format!("{PACKED}/{}{path}", self.host) == format!("{place}{name}");
        if !query.is_empty() || !as_it_is {
            let sum = Sha256::digest(self.path.as_bytes());
            let mark: String = sum[..4].iter().map(|b| format!("{b:02x}")).collect();
            name = match name.rsplit_once('.') {
                Some((name, ext)) => format!("{name}.{mark}.{ext}"),
                None => format!("{name}.{mark}"),
            };
        }
        format!("{place}{name}")
    }
}

pub(crate) fn loaded_by(file: &str, text: &str) -> Vec<String> {
    let Some(kind) = Text::of(file) else {
        return Vec::new();
    };
    let found = named(text, kind).into_iter();
    let found = found.filter(|one| !matches!(one.role, Role::Integrity { .. } | Role::Scope));
    found
        .map(|one| text[one.at].trim().replace("&amp;", "&"))
        .collect()
}

fn plain_name(name: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "._-@+".contains(c);
    let name = name.replace(|c| !is_plain(c), "_");
    if name.is_empty() || name.starts_with('.') {
        format!("_{name}")
    } else {
        name
    }
}

fn extension_for(kind: &str) -> Option<&'static str> {
    let kind = kind.split(';').next().unwrap_or_default().trim();
    Some(match kind {
        "text/javascript" | "application/javascript" | "application/x-javascript" => "js",
        "text/css" => "css",
        "application/json" => "json",
        "application/wasm" => "wasm",
        "image/svg+xml" => "svg",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "font/woff2" => "woff2",
        "font/woff" => "woff",
        "font/ttf" => "ttf",
        "video/mp4" => "mp4",
        "audio/mpeg" => "mp3",
        "model/gltf-binary" => "glb",
        _ => return None,
    })
}

fn from_file(file: &str, to: &str) -> String {
    let from: Vec<&str> = file.split('/').collect();
    let to: Vec<&str> = to.split('/').collect();
    let folders = from.len() - 1;
    let same = from[..folders].iter().zip(&to);
    let same = same.take_while(|(a, b)| a == b).count();
    let up = "../".repeat(folders - same);
    let up = if up.is_empty() { "./" } else { &up };
    format!("{up}{}", to[same..].join("/"))
}

fn base64(raw: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in raw.chunks(3) {
        let bits =
            three.iter().fold(0u32, |bits, b| bits << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for at in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * at) & 63) as usize];
            text.push(if at > three.len() {
                '='
            } else {
                char::from(letter)
            });
        }
    }
    text
}

fn is_the_one(raw: &[u8], integrity: &str) -> bool {
    integrity.split_whitespace().any(|one| {
        let sum = match one.split_once('-') {
            Some(("sha256", _)) => base64(&Sha256::digest(raw)),
            Some(("sha384", _)) => base64(&Sha384::digest(raw)),
            Some(("sha512", _)) => base64(&Sha512::digest(raw)),
            _ => return false,
        };
        one.split_once('-').is_some_and(|(_, named)| named == sum)
    })
}

struct Fetched {
    place: String,
    address: Address,
}

struct Pack {
    folder: PathBuf,
    places: BTreeMap<String, String>,
    fetched: Vec<Fetched>,
    prefixes: BTreeMap<String, Address>,
    left_out: BTreeSet<String>,
    folders: BTreeMap<String, String>,
}

impl Pack {
    fn file(&self, place: &str) -> PathBuf {
        self.folder.join(place)
    }

    fn curl(&self, url: &str, to: &Path) -> Result<(String, Address), Error> {
        let limit = FILE_LIMIT.to_string();
        let asked = Command::new(CURL)
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--globoff",
            ])
            .args(["--proto", "=https", "--max-time", SECONDS])
            .args(["--max-filesize", &limit])
            .args(["--write-out", "%{content_type}\n%{url_effective}\n"])
            .arg("--output")
            .arg(to)
            .arg(url)
            .stdin(Stdio::null())
            .output()
            .map_err(Error::NoCurl)?;
        let failed = |why: &str| Error::NotFetched {
            url: url.to_owned(),
            why: clean(why),
        };
        if !asked.status.success() {
            return Err(failed(&String::from_utf8_lossy(&asked.stderr)));
        }
        let told = String::from_utf8_lossy(&asked.stdout).into_owned();
        let (kind, landed) = told.split_once('\n').unwrap_or_default();
        let landed = Address::parse(landed.trim()).ok_or_else(|| failed("it left https"))?;
        Ok((kind.to_owned(), landed))
    }

    fn fetch(&mut self, address: Address) -> Result<String, Error> {
        let url = address.url();
        if let Some(place) = self.places.get(&url) {
            return Ok(place.clone());
        }
        if self.fetched.len() >= FILES {
            return Err(Error::TooMany);
        }
        let packed = self.file(PACKED);
        let failed = |why| Error::File(packed.clone(), why);
        fs::create_dir_all(&packed).map_err(failed)?;
        let body = tempfile::NamedTempFile::new_in(&packed).map_err(failed)?;
        let (kind, landed) = self.curl(&url, body.path())?;
        let mut place = landed.place();
        if pages::is_unknown(&place)
            && let Some(extension) = extension_for(&kind)
        {
            place = format!("{place}.{extension}");
        }
        if !self.fetched.iter().any(|kept| kept.place == place) {
            let to = self.file(&place);
            let parent = to.parent().unwrap_or(&packed);
            fs::create_dir_all(parent).map_err(failed)?;
            fs::copy(body.path(), &to).map_err(|why| Error::File(to, why))?;
            self.fetched.push(Fetched {
                place: place.clone(),
                address: landed,
            });
        }
        self.places.insert(url, place.clone());
        Ok(place)
    }

    fn meant(&self, raw: &str, role: &Role, base: Option<&Address>) -> Option<Address> {
        let absolute = raw.starts_with("https://") || raw.starts_with("//");
        let relative = ["./", "../", "/"]
            .iter()
            .any(|start| raw.starts_with(start));
        if absolute {
            return Address::parse(raw);
        }
        if matches!(role, Role::Import { .. }) && !relative {
            let longest = self
                .prefixes
                .iter()
                .rev()
                .find(|(name, _)| raw.starts_with(*name));
            return longest.and_then(|(name, to)| to.join(&raw[name.len()..]));
        }
        base.and_then(|base| base.join(raw))
    }

    fn rewrite(
        &mut self,
        text: &str,
        kind: Text,
        file: &str,
        base: Option<&Address>,
    ) -> Result<String, Error> {
        let all = named(text, kind);
        let mut edits = Vec::new();
        for one in &all {
            let raw = text[one.at.clone()].trim();
            if let Role::Integrity { of } = one.role {
                let value = raw.split_once('=').map_or("", |(_, value)| value);
                let value = value.trim().trim_matches(['"', '\'']);
                let url = text[all[of].at.clone()].replace("&amp;", "&");
                let place = Address::parse(&url).and_then(|to| self.places.get(&to.url()));
                if let Some(place) = place {
                    let to = self.file(place);
                    let body = fs::read(&to).map_err(|why| Error::File(to, why))?;
                    if !value.is_empty() && !is_the_one(&body, value) {
                        return Err(Error::NotTheOne(url));
                    }
                    edits.push((one.at.clone(), String::new()));
                }
                continue;
            }
            let raw = if kind == Text::Html {
                raw.replace("&amp;", "&")
            } else {
                raw.to_owned()
            };
            if raw.starts_with("http://") && base.is_none() {
                self.left_out.insert(raw.clone());
            }
            let Some(meant) = self.meant(&raw, &one.role, base) else {
                continue;
            };
            let is_folder = match &one.role {
                Role::Mapped { name } => name.ends_with('/'),
                Role::Scope => true,
                _ => false,
            };
            let may_be_missing = base.is_some()
                || one.role
                    == Role::Import {
                        perhaps_a_comment: true,
                    };
            let place = match self.place_of(meant, is_folder) {
                Err(Error::NotFetched { url, .. }) if may_be_missing => {
                    self.left_out.insert(url);
                    continue;
                }
                place => place?,
            };
            let part = raw.find('#').map_or("", |at| &raw[at..]);
            edits.push((one.at.clone(), format!("{}{part}", from_file(file, &place))));
        }
        edits.sort_by_key(|(at, _)| at.start);
        let (mut out, mut at) = (String::new(), 0);
        for (range, new) in edits {
            if range.start >= at {
                out.push_str(&text[at..range.start]);
                out.push_str(&new);
                at = range.end;
            }
        }
        out.push_str(&text[at..]);
        Ok(out)
    }

    fn place_of(&mut self, address: Address, is_folder: bool) -> Result<String, Error> {
        if is_folder {
            let place = address.folder();
            self.folders.insert(place.clone(), address.url());
            Ok(place)
        } else {
            self.fetch(address)
        }
    }

    fn packed_from(&self, local: &str) -> Option<Address> {
        let place = local.trim_start_matches("../").trim_start_matches("./");
        Address::parse(self.folders.get(place)?)
    }

    fn learn_prefixes(&mut self, html: &str) {
        for one in named(html, Text::Html) {
            if let Role::Mapped { name } = one.role
                && name.ends_with('/')
                && let raw = &html[one.at]
                && let Some(address) = Address::parse(raw).or_else(|| self.packed_from(raw))
            {
                self.prefixes.insert(name, address);
            }
        }
    }
}

fn folders_of(folder: &Path) -> BTreeMap<String, String> {
    let kept = fs::read(folder.join(FOLDERS)).unwrap_or_default();
    serde_json::from_slice(&kept).unwrap_or_default()
}

fn own_texts(folder: &Path) -> io::Result<Vec<(String, Text, String)>> {
    let mut texts = Vec::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(folder.join(&dir))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = dir.join(&name);
            if name.starts_with('.') || path == Path::new(PACKED) {
                continue;
            }
            if kind.is_dir() {
                dirs.push(path);
            } else if let Some(text) = Text::of(&name).filter(|_| kind.is_file()) {
                let parts = path.components().filter_map(|part| match part {
                    Component::Normal(part) => part.to_str(),
                    _ => None,
                });
                let place = parts.collect::<Vec<_>>().join("/");
                if let Ok(raw) = String::from_utf8(fs::read(folder.join(&path))?) {
                    texts.push((place, text, raw));
                }
            }
        }
    }
    texts.sort_by(|(a, ..), (b, ..)| a.cmp(b));
    Ok(texts)
}

pub fn pack(folder: &Path) -> Result<String, Error> {
    if !folder.join(INDEX).is_file() {
        return Err(Error::NoIndex(folder.to_owned()));
    }
    let allowed = pages::asked_by(folder)?;
    let own = own_texts(folder).map_err(|why| Error::File(folder.to_owned(), why))?;
    let mut pack = Pack {
        folder: folder.to_owned(),
        places: BTreeMap::new(),
        fetched: Vec::new(),
        prefixes: BTreeMap::new(),
        left_out: BTreeSet::new(),
        folders: folders_of(folder),
    };
    for (_, _, text) in own.iter().filter(|(_, kind, _)| *kind == Text::Html) {
        pack.learn_prefixes(text);
    }
    let mut written = Vec::new();
    let mut outside = BTreeSet::new();
    for (file, kind, text) in &own {
        let new = pack.rewrite(text, *kind, file, None)?;
        outside.extend(hosts_in_scripts(&new, *kind));
        if new != *text {
            written.push((file.clone(), new));
        }
    }
    let mut at = 0;
    while let Some(Fetched { place, address }) = pack.fetched.get(at) {
        let (place, base) = (
            place.clone(),
            Address {
                host: address.host.clone(),
                path: address.path.clone(),
            },
        );
        at += 1;
        let Some(kind) = Text::of(&place) else {
            continue;
        };
        let file = pack.file(&place);
        let failed = |why| Error::File(file.clone(), why);
        if let Ok(text) = String::from_utf8(fs::read(&file).map_err(failed)?) {
            let new = pack.rewrite(&text, kind, &place, Some(&base))?;
            fs::write(&file, new).map_err(failed)?;
        }
    }
    if !pack.folders.is_empty() {
        let file = pack.file(FOLDERS);
        let kept = json!(pack.folders).to_string();
        let packed = fs::create_dir_all(pack.file(PACKED));
        let kept = packed.and_then(|()| fs::write(&file, kept));
        kept.map_err(|why| Error::File(file, why))?;
    }
    for (file, text) in written {
        let file = pack.file(&file);
        fs::write(&file, text).map_err(|why| Error::File(file, why))?;
    }
    let files = count(pack.fetched.len(), "file", "files");
    let mut told = format!("Packed {files} into {}.", folder.join(PACKED).display());
    if !pack.left_out.is_empty() {
        let left_out: Vec<String> = pack.left_out.into_iter().collect();
        told.push_str(&format!(
            "\nThese did not come, and are left as they were: {}.",
            left_out.join(", ")
        ));
    }
    let waits: Vec<String> = outside
        .into_iter()
        .filter(|host| !allowed.contains(host))
        .collect();
    if !waits.is_empty() {
        told.push_str(&format!(
            "\nIts scripts still name {}. A page reaches a host only when {} lists it and the user allows it: {{\"reach\": [\"HOST\"]}}",
            waits.join(", "),
            pages::ASKS
        ));
    }
    Ok(told)
}
