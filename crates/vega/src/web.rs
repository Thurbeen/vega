use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

mod http;
mod window;

pub(crate) use http::{Exchange, Request};
pub use window::{
    Act, Hub, Refusal, Window, address_that_answers, is_first_screen, open as open_window,
};

const BODY_LIMIT: usize = 1 << 20;
pub(crate) const DOCUMENT_LIMIT: u64 = 4 << 20;
const CONNECTIONS: usize = 32;
const PATIENCE: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(100);
#[cfg(windows)]
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const GUARDS: [(&str, &str); 3] = [
    ("Cache-Control", "no-store"),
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
    pub(crate) hosts: &'a [String; 2],
    pub(crate) closed: &'a AtomicBool,
}

pub(crate) trait Site: Send + Sync + 'static {
    fn answer(&self, exchange: Exchange, asked: &Asked<'_>);
}

struct Shared<S> {
    site: S,
    hosts: [String; 2],
    closed: AtomicBool,
    limits: Limits,
    live: AtomicUsize,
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
    pub(crate) fn open(limits: Limits, site: impl FnOnce(SocketAddr) -> S) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            site: site(addr),
            hosts: ["127.0.0.1", "localhost"].map(|name| format!("{name}:{}", addr.port())),
            closed: AtomicBool::new(false),
            limits,
            live: AtomicUsize::new(0),
        });
        let serving = Arc::clone(&shared);
        let accept = thread::Builder::new()
            .name("vega-web".to_owned())
            .spawn(move || accept(&serving, &listener))?;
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

impl<S> Drop for Listener<S> {
    fn drop(&mut self) {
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
                let exchange = Exchange::new(stream, slot.0.limits.patience);
                serve(&slot.0, exchange);
            });
    }
}

fn serve<S: Site>(shared: &Shared<S>, mut exchange: Exchange) {
    let request = match exchange.head(BODY_LIMIT) {
        Ok(request) => request,
        Err(Some(refusal)) => return refuse(exchange, refusal.status, refusal.why),
        Err(None) => return,
    };
    let host = request.only("Host");
    if !host.is_some_and(|host| shared.hosts.iter().any(|ours| ours == host)) {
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
            hosts: &shared.hosts,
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

fn path_of(url: &str) -> Option<String> {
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
