use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::plan::Review;

mod http;

use http::{Exchange, Request};

const PAGE: &str = include_str!("web/page.html");
const BODY_LIMIT: usize = 64 << 10;
const IMAGE_LIMIT: u64 = 8 << 20;
const CONNECTIONS: usize = 32;
const PATIENCE: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(100);
const KEEP_ALIVE: Duration = Duration::from_secs(15);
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
    #[error("the page could not listen on this machine: {0}")]
    Listen(String),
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

struct Site {
    review: Review,
    token: String,
    port: u16,
    mark: String,
    images: Option<PathBuf>,
    want_send: SyncSender<()>,
    closed: AtomicBool,
    limits: Limits,
    live: AtomicUsize,
}

struct Slot(Arc<Site>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.live.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct Server {
    site: Arc<Site>,
    addr: SocketAddr,
    want_send: Receiver<()>,
    accept: Option<JoinHandle<()>>,
    url_file: Option<PathBuf>,
}

impl fmt::Debug for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Server")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Action {
    op: String,
    block: i64,
    from: i64,
    to: i64,
    index: i64,
    item: String,
    key: String,
    quote: String,
    text: String,
}

pub fn start(review: Review, mark: &str, image_dir: Option<&Path>) -> Result<Server> {
    start_with(review, mark, image_dir, Limits::default())
}

pub fn start_with(
    review: Review,
    mark: &str,
    image_dir: Option<&Path>,
    limits: Limits,
) -> Result<Server> {
    let listen = |e: io::Error| Error::Listen(e.to_string());
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(listen)?;
    let addr = listener.local_addr().map_err(listen)?;
    let (asked, want_send) = mpsc::sync_channel(1);
    let site = Arc::new(Site {
        review,
        token: random_hex(16).map_err(Error::Random)?,
        port: addr.port(),
        mark: mark.to_owned(),
        images: image_dir.map(Path::to_owned),
        want_send: asked,
        closed: AtomicBool::new(false),
        limits,
        live: AtomicUsize::new(0),
    });
    let serving = Arc::clone(&site);
    let accept = thread::Builder::new()
        .name("vega-web".to_owned())
        .spawn(move || accept(&serving, &listener))
        .map_err(listen)?;
    Ok(Server {
        site,
        addr,
        want_send,
        accept: Some(accept),
        url_file: None,
    })
}

fn accept(site: &Arc<Site>, listener: &TcpListener) {
    while !site.closed.load(Ordering::SeqCst) {
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(TICK);
            continue;
        };
        if site.closed.load(Ordering::SeqCst) {
            break;
        }
        if site.live.load(Ordering::SeqCst) >= site.limits.connections {
            continue;
        }
        site.live.fetch_add(1, Ordering::SeqCst);
        let slot = Slot(Arc::clone(site));
        let _ = thread::Builder::new()
            .name("vega-web-page".to_owned())
            .spawn(move || {
                let exchange = Exchange::new(stream, slot.0.limits.patience);
                slot.0.serve(exchange);
            });
    }
}

impl Server {
    pub fn url(&self) -> String {
        format!("http://{}/s/{}/", self.addr, self.site.token)
    }

    pub fn want_send(&self) -> &Receiver<()> {
        &self.want_send
    }

    pub fn publish(&mut self, file: &Path) {
        let line = format!("{}\n", self.url());
        if crate::demo::write_private(file, line.as_bytes()).is_ok() {
            self.url_file = Some(file.to_owned());
        }
    }

    pub fn withdraw(&mut self) {
        let Some(file) = self.url_file.take() else {
            return;
        };
        let line = format!("{}\n", self.url());
        if std::fs::read_to_string(&file).is_ok_and(|kept| kept == line) {
            let _ = std::fs::remove_file(file);
        }
    }

    pub fn close(&mut self) {
        self.withdraw();
        self.site.closed.store(true, Ordering::SeqCst);
        if let Some(accept) = self.accept.take() {
            while !accept.is_finished() {
                drop(TcpStream::connect_timeout(&self.addr, TICK));
                thread::sleep(Duration::from_millis(1));
            }
            let _ = accept.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.close();
    }
}

fn random_hex(bytes: usize) -> std::result::Result<String, String> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(|e| e.to_string())?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

fn same(a: &str, b: &str) -> bool {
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

fn reply(exchange: Exchange, status: u16, kind: &str, body: &[u8], more: &[(&str, &str)]) {
    let mut headers = vec![("Content-Type", kind)];
    headers.extend(GUARDS);
    headers.extend(more);
    exchange.reply(status, &headers, body);
}

fn refuse(exchange: Exchange, status: u16, why: &str) {
    reply(exchange, status, TEXT, format!("{why}\n").as_bytes(), &[]);
}

fn not_found(exchange: Exchange) {
    refuse(exchange, 404, "404 page not found");
}

fn frame(out: &mut dyn Write, chunked: bool, payload: &str) -> io::Result<()> {
    if chunked {
        out.write_all(format!("{:x}\r\n{payload}\r\n", payload.len()).as_bytes())?;
    } else {
        out.write_all(payload.as_bytes())?;
    }
    out.flush()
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

pub(crate) fn image_at(path: &Path) -> Option<Vec<u8>> {
    let file = open(path).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() > IMAGE_LIMIT {
        return None;
    }
    let mut raw = Vec::new();
    let size = file.take(IMAGE_LIMIT + 1).read_to_end(&mut raw).ok()?;
    (size as u64 <= IMAGE_LIMIT).then_some(raw)
}

impl Site {
    fn hosts(&self) -> [String; 2] {
        [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ]
    }

    fn serve(&self, mut exchange: Exchange) {
        let request = match exchange.head(BODY_LIMIT) {
            Ok(request) => request,
            Err(Some(refusal)) => return refuse(exchange, refusal.status, refusal.why),
            Err(None) => return,
        };
        let hosts = self.hosts();
        let host = request.only("Host");
        if !host.is_some_and(|host| hosts.iter().any(|ours| ours == host)) {
            return refuse(exchange, 403, "not this machine");
        }
        let Some(path) = path_of(&request.target) else {
            return refuse(exchange, 400, "bad path");
        };
        let mut parts = path.strip_prefix('/').unwrap_or(&path).splitn(3, '/');
        let (Some("s"), Some(token), Some(route)) = (parts.next(), parts.next(), parts.next())
        else {
            return not_found(exchange);
        };
        if !same(token, &self.token) {
            return not_found(exchange);
        }
        match (route, request.method.as_str()) {
            ("", "GET") => self.page(exchange),
            ("state", "GET") => match serde_json::to_vec(&self.review.snapshot()) {
                Ok(state) => reply(exchange, 200, "application/json", &state, &[]),
                Err(_) => refuse(exchange, 500, "no state"),
            },
            ("events", "GET") => self.events(exchange, request.modern),
            ("act", "POST") => self.act(exchange, &request, &hosts),
            (route, "GET") if route.starts_with("img/") => {
                self.image(exchange, route.strip_prefix("img/").unwrap_or_default());
            }
            _ => not_found(exchange),
        }
    }

    fn page(&self, exchange: Exchange) {
        let Ok(nonce) = random_hex(12) else {
            return refuse(exchange, 500, "no nonce");
        };
        let policy = format!(
            "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        );
        let page = PAGE
            .replace("{{nonce}}", &nonce)
            .replace("{{logo}}", &self.mark);
        reply(
            exchange,
            200,
            "text/html; charset=utf-8",
            page.as_bytes(),
            &[("Content-Security-Policy", &policy)],
        );
    }

    fn events(&self, exchange: Exchange, chunked: bool) {
        let changes = self.review.subscribe();
        let first = self.review.snapshot();
        let Ok(mut out) = exchange.stream() else {
            return;
        };
        let mut head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n".to_owned();
        for (name, value) in GUARDS {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("Connection: close\r\n");
        if chunked {
            head.push_str("Transfer-Encoding: chunked\r\n");
        }
        head.push_str("\r\n");
        if out.write_all(head.as_bytes()).is_err() {
            return;
        }
        let mut next = Some(first);
        let mut quiet = Instant::now();
        while !self.closed.load(Ordering::SeqCst) {
            let payload = match next.take() {
                Some(state) => match serde_json::to_string(&state) {
                    Ok(state) => format!("data: {state}\n\n"),
                    Err(_) => return,
                },
                None if quiet.elapsed() >= KEEP_ALIVE => ":\n\n".to_owned(),
                None => String::new(),
            };
            if !payload.is_empty() {
                if frame(&mut out, chunked, &payload).is_err() {
                    return;
                }
                quiet = Instant::now();
            }
            match changes.recv_timeout(TICK) {
                Ok(state) => next = Some(state),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if chunked {
            let _ = out.write_all(b"0\r\n\r\n");
            let _ = out.flush();
        }
    }

    fn act(&self, mut exchange: Exchange, request: &Request, hosts: &[String]) {
        let ours = |origin: &str| {
            origin
                .strip_prefix("http://")
                .is_some_and(|host| hosts.iter().any(|ours| ours == host))
        };
        if !request.only("Origin").is_some_and(ours) {
            return refuse(exchange, 403, "wrong origin");
        }
        let kind = request.only("Content-Type");
        if !kind.is_some_and(|kind| kind.starts_with("application/json")) {
            return refuse(exchange, 415, "JSON only");
        }
        let raw = match exchange.body(request.length) {
            Ok(raw) => raw,
            Err(Some(refusal)) => return refuse(exchange, refusal.status, refusal.why),
            Err(None) => return,
        };
        let action = serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&raw)
            .ok()
            .and_then(|fields| serde_json::from_value::<Action>(fields.into()).ok());
        let Some(a) = action else {
            return refuse(exchange, 400, "bad JSON");
        };
        let at = |n: i64| usize::try_from(n).unwrap_or(0);
        match a.op.as_str() {
            "move" => self.review.move_to(at(a.block)),
            "select" => self.review.select(usize::try_from(a.from).ok(), at(a.to)),
            "focus" => self.review.focus(a.index),
            "pick" => drop(self.review.pick(&a.item, &a.key)),
            "comment" => self.review.comment(at(a.from), at(a.to), &a.quote, &a.text),
            "ask" => self.review.ask_back(&a.item, &a.text),
            "send" => drop(self.want_send.try_send(())),
            _ => return refuse(exchange, 400, "unknown op"),
        }
        exchange.reply(204, &GUARDS, &[]);
    }

    fn image(&self, exchange: Exchange, name: &str) {
        let kind = match name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()) {
            Some(ext) if ext == "png" => "image/png",
            Some(ext) if ext == "jpg" || ext == "jpeg" => "image/jpeg",
            Some(ext) if ext == "gif" => "image/gif",
            _ => return not_found(exchange),
        };
        let plain = !name.contains(['/', '\\', ':', '\0']);
        let Some(dir) = self.images.as_ref().filter(|_| plain) else {
            return not_found(exchange);
        };
        match image_at(&dir.join(name)) {
            Some(raw) => reply(exchange, 200, kind, &raw, &[]),
            None => not_found(exchange),
        }
    }
}
