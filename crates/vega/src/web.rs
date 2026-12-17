use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tiny_http::{Header, Method, Request, Response};

use crate::plan::Review;

const PAGE: &str = include_str!("web/page.html");
const BODY_LIMIT: usize = 64 << 10;
const IMAGE_LIMIT: u64 = 8 << 20;
const TICK: Duration = Duration::from_millis(100);
const KEEP_ALIVE: Duration = Duration::from_secs(15);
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

struct Site {
    review: Review,
    token: String,
    port: u16,
    mark: String,
    images: Option<PathBuf>,
    want_send: SyncSender<()>,
    closed: AtomicBool,
}

pub struct Server {
    site: Arc<Site>,
    addr: SocketAddr,
    want_send: Receiver<()>,
    accept: Option<JoinHandle<()>>,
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
    let http = tiny_http::Server::http("127.0.0.1:0").map_err(|e| Error::Listen(e.to_string()))?;
    let addr = http
        .server_addr()
        .to_ip()
        .ok_or_else(|| Error::Listen("no address was given".to_owned()))?;
    let (asked, want_send) = mpsc::sync_channel(1);
    let site = Arc::new(Site {
        review,
        token: random_hex(16).map_err(Error::Random)?,
        port: addr.port(),
        mark: mark.to_owned(),
        images: image_dir.map(Path::to_owned),
        want_send: asked,
        closed: AtomicBool::new(false),
    });
    let serving = Arc::clone(&site);
    let accept = thread::spawn(move || {
        while !serving.closed.load(Ordering::SeqCst) {
            match http.recv_timeout(TICK) {
                Ok(Some(request)) => {
                    let site = Arc::clone(&serving);
                    thread::spawn(move || site.serve(request));
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }
    });
    Ok(Server {
        site,
        addr,
        want_send,
        accept: Some(accept),
    })
}

impl Server {
    pub fn url(&self) -> String {
        format!("http://{}/s/{}/", self.addr, self.site.token)
    }

    pub fn want_send(&self) -> &Receiver<()> {
        &self.want_send
    }

    pub fn close(&mut self) {
        self.site.closed.store(true, Ordering::SeqCst);
        if let Some(accept) = self.accept.take() {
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

fn only<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    let mut found = request.headers().iter().filter(|h| h.field.equiv(name));
    let first = found.next()?;
    found.next().is_none().then(|| first.value.as_str())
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

fn guarded<R: Read>(mut response: Response<R>, more: &[(&str, &str)]) -> Response<R> {
    for (name, value) in GUARDS.iter().chain(more) {
        if let Ok(header) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            response.add_header(header);
        }
    }
    response
}

fn reply(request: Request, status: u16, kind: &str, body: Vec<u8>, more: &[(&str, &str)]) {
    let response = Response::from_data(body)
        .with_status_code(status)
        .with_chunked_threshold(usize::MAX);
    let response = guarded(guarded(response, more), &[("Content-Type", kind)]);
    let _ = request.respond(response);
}

fn refuse(request: Request, status: u16, why: &str) {
    reply(request, status, TEXT, format!("{why}\n").into_bytes(), &[]);
}

fn not_found(request: Request) {
    refuse(request, 404, "404 page not found");
}

fn frame(out: &mut dyn Write, chunked: bool, payload: &str) -> io::Result<()> {
    if chunked {
        write!(out, "{:x}\r\n{payload}\r\n", payload.len())?;
    } else {
        out.write_all(payload.as_bytes())?;
    }
    out.flush()
}

impl Site {
    fn hosts(&self) -> [String; 2] {
        [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ]
    }

    fn serve(&self, request: Request) {
        if request.body_length().is_some_and(|size| size > BODY_LIMIT) {
            return std::mem::forget(request);
        }
        let hosts = self.hosts();
        if !only(&request, "Host").is_some_and(|host| hosts.iter().any(|ours| ours == host)) {
            return refuse(request, 403, "not this machine");
        }
        let Some(path) = path_of(request.url()) else {
            return refuse(request, 400, "bad path");
        };
        let mut parts = path.strip_prefix('/').unwrap_or(&path).splitn(3, '/');
        let (Some("s"), Some(token), Some(route)) = (parts.next(), parts.next(), parts.next())
        else {
            return not_found(request);
        };
        if !same(token, &self.token) {
            return not_found(request);
        }
        match (route, request.method()) {
            ("", Method::Get) => self.page(request),
            ("state", Method::Get) => match serde_json::to_vec(&self.review.snapshot()) {
                Ok(state) => reply(request, 200, "application/json", state, &[]),
                Err(_) => refuse(request, 500, "no state"),
            },
            ("events", Method::Get) => self.events(request),
            ("act", Method::Post) => self.act(request, &hosts),
            (route, Method::Get) if route.starts_with("img/") => {
                let name = route.strip_prefix("img/").unwrap_or_default().to_owned();
                self.image(request, &name);
            }
            _ => not_found(request),
        }
    }

    fn page(&self, request: Request) {
        let Ok(nonce) = random_hex(12) else {
            return refuse(request, 500, "no nonce");
        };
        let policy = format!(
            "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        );
        let page = PAGE
            .replace("{{nonce}}", &nonce)
            .replace("{{logo}}", &self.mark);
        reply(
            request,
            200,
            "text/html; charset=utf-8",
            page.into_bytes(),
            &[("Content-Security-Policy", &policy)],
        );
    }

    fn events(&self, request: Request) {
        let chunked = *request.http_version() > (1, 0);
        let changes = self.review.subscribe();
        let first = self.review.snapshot();
        let mut out = request.into_writer();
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

    fn act(&self, mut request: Request, hosts: &[String]) {
        let ours = |origin: &str| {
            origin
                .strip_prefix("http://")
                .is_some_and(|host| hosts.iter().any(|ours| ours == host))
        };
        if !only(&request, "Origin").is_some_and(ours) {
            return refuse(request, 403, "wrong origin");
        }
        if !only(&request, "Content-Type").is_some_and(|kind| kind.starts_with("application/json"))
        {
            return refuse(request, 415, "JSON only");
        }
        let mut raw = Vec::new();
        let read = request
            .as_reader()
            .take(BODY_LIMIT as u64 + 1)
            .read_to_end(&mut raw);
        let action = match read {
            Ok(size) if size <= BODY_LIMIT => {
                serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&raw)
                    .ok()
                    .and_then(|fields| serde_json::from_value::<Action>(fields.into()).ok())
            }
            _ => None,
        };
        let Some(a) = action else {
            return refuse(request, 400, "bad JSON");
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
            _ => return refuse(request, 400, "unknown op"),
        }
        let _ = request.respond(guarded(Response::empty(204), &[]));
    }

    fn image(&self, request: Request, name: &str) {
        let kind = match name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()) {
            Some(ext) if ext == "png" => "image/png",
            Some(ext) if ext == "jpg" || ext == "jpeg" => "image/jpeg",
            Some(ext) if ext == "gif" => "image/gif",
            _ => return not_found(request),
        };
        let plain = !name.contains(['/', '\\', ':', '\0']);
        let Some(dir) = self.images.as_ref().filter(|_| plain) else {
            return not_found(request);
        };
        let path = dir.join(name);
        let regular = fs::symlink_metadata(&path)
            .is_ok_and(|info| info.is_file() && info.len() <= IMAGE_LIMIT);
        match regular.then(|| fs::read(&path)) {
            Some(Ok(raw)) => reply(request, 200, kind, raw, &[]),
            _ => not_found(request),
        }
    }
}
