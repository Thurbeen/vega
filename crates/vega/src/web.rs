use std::collections::BTreeSet;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::files::LARGEST;

mod http;
mod window;

pub(crate) use http::{Exchange, POLICY, Request, Rules};
pub(crate) use window::hold_open;
pub use window::{
    Act, Hub, Refusal, Window, address_that_answers, is_first_screen, open as open_window,
    vega_that_answers,
};

const BODY_LIMIT: usize = 1 << 20;
pub(crate) const DOCUMENT_LIMIT: u64 = 4 << 20;
const CONNECTIONS: usize = 32;
const PATIENCE: Duration = Duration::from_secs(5);
pub(crate) const LOOPBACK: [&str; 2] = ["127.0.0.1", "localhost"];
const TICK: Duration = Duration::from_millis(100);
#[cfg(windows)]
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const GUARDS: [(&str, &str); 4] = [
    ("Cache-Control", "no-store"),
    ("Origin-Agent-Cluster", "?1"),
    ("Referrer-Policy", "no-referrer"),
    ("X-Content-Type-Options", "nosniff"),
];
const TEXT: &str = "text/plain; charset=utf-8";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("VEGA could not listen on this machine: {0}")]
    Listen(#[from] io::Error),
    #[error("no random token could be made: {0}")]
    Random(String),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub patience: Duration,
    pub connections: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            patience: PATIENCE,
            connections: CONNECTIONS,
        }
    }
}

pub(crate) struct Asked<'a> {
    pub(crate) request: &'a Request,
    pub(crate) path: &'a str,
    pub(crate) origins: &'a [String],
    pub(crate) closed: &'a AtomicBool,
}

pub(crate) trait Site: Send + Sync + 'static {
    fn rules(&self) -> Rules;
    fn answer(&self, exchange: Exchange, asked: &Asked<'_>);
}

struct Shared<S> {
    site: S,
    origins: Vec<String>,
    closed: AtomicBool,
    limits: Limits,
    live: AtomicUsize,
}

static OWN_PORTS: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());

fn own_ports() -> MutexGuard<'static, BTreeSet<u16>> {
    OWN_PORTS.lock().unwrap_or_else(|held| held.into_inner())
}

pub(crate) fn is_own_port(port: u16) -> bool {
    own_ports().contains(&port)
}

struct Slot<S>(Arc<Shared<S>>);

impl<S> Drop for Slot<S> {
    fn drop(&mut self) {
        self.0.live.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) struct Listener<S> {
    shared: Arc<Shared<S>>,
    addr: SocketAddr,
    accept: Option<JoinHandle<()>>,
}

impl<S> fmt::Debug for Listener<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Listener")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

impl<S: Site> Listener<S> {
    pub(crate) fn open(
        limits: Limits,
        names: [&str; 2],
        site: impl FnOnce(&[String; 2]) -> S,
    ) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let addr = listener.local_addr()?;
        let hosts = names.map(|name| format!("{name}:{}", addr.port()));
        let origins = hosts.iter().map(|host| format!("http://{host}")).collect();
        Self::on(limits, listener, origins, site(&hosts))
    }

    pub(crate) fn behind(
        limits: Limits,
        port: u16,
        origin: String,
        site: S,
        until: Instant,
    ) -> Result<Self> {
        let listener = bind_once_free(port, until)?;
        Self::on(limits, listener, vec![origin], site)
    }

    fn on(limits: Limits, listener: TcpListener, origins: Vec<String>, site: S) -> Result<Self> {
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            site,
            origins,
            closed: AtomicBool::new(false),
            limits,
            live: AtomicUsize::new(0),
        });
        let serving = Arc::clone(&shared);
        let accept = thread::Builder::new()
            .name("vega-web".to_owned())
            .spawn(move || accept(&serving, &listener))?;
        own_ports().insert(addr.port());
        Ok(Self {
            shared,
            addr,
            accept: Some(accept),
        })
    }

    pub(crate) fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub(crate) fn site(&self) -> &S {
        &self.shared.site
    }
}

fn bind_once_free(port: u16, until: Instant) -> io::Result<TcpListener> {
    loop {
        match TcpListener::bind(("127.0.0.1", port)) {
            Err(why) if why.kind() == io::ErrorKind::AddrInUse && Instant::now() < until => {
                thread::sleep(TICK);
            }
            bound => return bound,
        }
    }
}

impl<S> Drop for Listener<S> {
    fn drop(&mut self) {
        own_ports().remove(&self.addr.port());
        self.shared.closed.store(true, Ordering::SeqCst);
        if let Some(accept) = self.accept.take() {
            while !accept.is_finished() {
                drop(TcpStream::connect_timeout(&self.addr, TICK));
                thread::sleep(Duration::from_millis(1));
            }
            let _ = accept.join();
        }
    }
}

fn accept<S: Site>(shared: &Arc<Shared<S>>, listener: &TcpListener) {
    while !shared.closed.load(Ordering::SeqCst) {
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(TICK);
            continue;
        };
        if shared.closed.load(Ordering::SeqCst) {
            break;
        }
        if shared.live.load(Ordering::SeqCst) >= shared.limits.connections {
            continue;
        }
        shared.live.fetch_add(1, Ordering::SeqCst);
        let slot = Slot(Arc::clone(shared));
        let _ = thread::Builder::new()
            .name("vega-web-page".to_owned())
            .spawn(move || {
                let exchange = Exchange::new(stream, slot.0.limits.patience, slot.0.site.rules());
                serve(&slot.0, exchange);
            });
    }
}

fn serve<S: Site>(shared: &Shared<S>, mut exchange: Exchange) {
    let request = match exchange.head(LARGEST) {
        Ok(request) => request,
        Err(Some(refusal)) => return refuse(exchange, refusal.status, refusal.why),
        Err(None) => return,
    };
    let host = request.only("Host");
    let hosts = || {
        shared
            .origins
            .iter()
            .filter_map(|origin| origin.split_once("://"))
    };
    if !host.is_some_and(|host| hosts().any(|(_, ours)| ours == host)) {
        return refuse(exchange, 403, "not this machine");
    }
    let Some(path) = path_of(&request.target) else {
        return refuse(exchange, 400, "bad path");
    };
    shared.site.answer(
        exchange,
        &Asked {
            request: &request,
            path: path.strip_prefix('/').unwrap_or(&path),
            origins: &shared.origins,
            closed: &shared.closed,
        },
    );
}

pub(crate) fn random_hex(bytes: usize) -> Result<String> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(|e| Error::Random(e.to_string()))?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

pub(crate) fn path_of(url: &str) -> Option<String> {
    let raw = url.split(['?', '#']).next().unwrap_or_default().as_bytes();
    let mut path = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = raw.get(i + 1..i + 3)?;
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            path.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            i += 3;
        } else {
            path.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(path).ok()
}

pub(crate) fn reply(
    exchange: Exchange,
    status: u16,
    kind: &str,
    body: &[u8],
    more: &[(&str, &str)],
) {
    let mut headers = vec![("Content-Type", kind)];
    headers.extend(GUARDS);
    headers.extend(more);
    exchange.reply(status, &headers, body);
}

#[derive(Debug, PartialEq, Eq)]
enum Part {
    Whole,
    Slice { first: u64, last: u64 },
    Outside,
}

fn part_asked(range: Option<&str>, size: u64) -> Part {
    let bounds = range
        .and_then(|range| range.strip_prefix("bytes="))
        .and_then(|bounds| bounds.split_once('-'));
    let Some((first, last)) = bounds else {
        return Part::Whole;
    };
    let end = size.saturating_sub(1);
    let (first, last) = match (first.parse::<u64>(), last.parse::<u64>()) {
        (Ok(first), Ok(last)) if first <= last => (first, last.min(end)),
        (Ok(first), Err(_)) if last.is_empty() => (first, end),
        (Err(_), Ok(0)) if first.is_empty() => return Part::Outside,
        (Err(_), Ok(tail)) if first.is_empty() => (size.saturating_sub(tail), end),
        _ => return Part::Whole,
    };
    if first < size {
        Part::Slice { first, last }
    } else {
        Part::Outside
    }
}

pub(crate) fn whole_file(path: &Path) -> Option<(File, u64)> {
    let file = open(path).ok()?;
    let info = file.metadata().ok()?;
    info.is_file().then_some((file, info.len()))
}

pub(crate) fn send_file(
    exchange: Exchange,
    asked: &Asked<'_>,
    kind: &str,
    (mut file, size): (File, u64),
    more: &[(&str, &str)],
) {
    let (status, first, length, range) = match part_asked(asked.request.only("Range"), size) {
        Part::Whole => (200, 0, size, None),
        Part::Slice { first, last } => (
            206,
            first,
            last - first + 1,
            Some(format!("bytes {first}-{last}/{size}")),
        ),
        Part::Outside => (416, 0, 0, Some(format!("bytes */{size}"))),
    };
    if file.seek(SeekFrom::Start(first)).is_err() {
        return not_found(exchange);
    }
    let mut headers = vec![("Content-Type", kind), ("Accept-Ranges", "bytes")];
    headers.extend(GUARDS);
    headers.extend(more);
    if let Some(range) = &range {
        headers.push(("Content-Range", range));
    }
    exchange.reply_in_pieces(status, &headers, file, length, asked.closed);
}

pub(crate) fn send_with_an_end(
    exchange: Exchange,
    asked: &Asked<'_>,
    kind: &str,
    (file, size): (File, u64),
    end: &str,
    more: &[(&str, &str)],
) {
    let mut headers = vec![("Content-Type", kind)];
    headers.extend(GUARDS);
    headers.extend(more);
    let length = size + end.len() as u64;
    let whole = file.take(size).chain(end.as_bytes());
    exchange.reply_in_pieces(200, &headers, whole, length, asked.closed);
}

pub(crate) fn refuse(exchange: Exchange, status: u16, why: &str) {
    reply(exchange, status, TEXT, format!("{why}\n").as_bytes(), &[]);
}

pub(crate) fn not_found(exchange: Exchange) {
    refuse(exchange, 404, "404 page not found");
}

fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(OPEN_REPARSE_POINT);
    }
    options.open(path)
}

pub(crate) fn plain_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = open(path).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() > limit {
        return None;
    }
    let mut raw = Vec::new();
    let size = file.take(limit + 1).read_to_end(&mut raw).ok()?;
    (size as u64 <= limit).then_some(raw)
}
