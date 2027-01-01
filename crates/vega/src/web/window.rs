use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use super::{Asked, Exchange, GUARDS, LOOPBACK, Limits, Listener, Result, Rules, Site, TICK};
use super::{BODY_LIMIT, http, not_found, path_of, random_hex, send_file, whole_file};
use super::{DOCUMENT_LIMIT, plain_file, refuse, reply, same};
use crate::address::Place;
use crate::desk::{Action, Entry, View};
use crate::files::Files;
use crate::markdown;
use crate::pages::{FRAMES, Outside, Reach, Server};
use crate::text::clean_typed;

const KEEP_ALIVE: Duration = Duration::from_secs(2);
const PHONE_KEEP_ALIVE: Duration = Duration::from_secs(4 * 60);
const INDEX: &str = include_str!("../../page/index.html");
const STYLE: &str = include_str!("../../page/style.css");
const SCRIPT: &str = include_str!("../../page/built/app.js");
const ANSWERS_WITHIN: Duration = Duration::from_millis(500);
const DECIDES_REACH: [&str; 6] = [
    "page-once",
    "page-for-task",
    "page-never",
    "live-once",
    "live-for-task",
    "live-never",
];
const PICTURE_POLICY: &str = "default-src 'none'; sandbox";
const FILE_PATIENCE: Duration = Duration::from_secs(30);
const ACT_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub why: String,
}

pub type Act = Box<dyn Fn(Action, mpsc::Sender<std::result::Result<(), Refusal>>) + Send + Sync>;

#[derive(Debug, Default)]
struct Shown {
    view: Arc<View>,
    version: u64,
}

#[derive(Debug, Default)]
pub struct Hub {
    shown: Mutex<Shown>,
    changed: Condvar,
    windows: AtomicUsize,
}

struct Watching<'a>(&'a Hub);

impl Drop for Watching<'_> {
    fn drop(&mut self) {
        self.0.windows.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Hub {
    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(|held| held.into_inner())
    }

    pub fn show(&self, view: View) {
        let mut shown = self.shown();
        if *shown.view != view {
            shown.view = Arc::new(view);
            shown.version += 1;
            self.changed.notify_all();
        }
    }

    pub fn is_watched(&self) -> bool {
        self.windows.load(Ordering::SeqCst) > 0
    }

    fn watch(&self) -> Watching<'_> {
        self.windows.fetch_add(1, Ordering::SeqCst);
        Watching(self)
    }

    fn now(&self) -> (Arc<View>, u64) {
        let shown = self.shown();
        (Arc::clone(&shown.view), shown.version)
    }

    fn after(&self, version: u64, wait: Duration) -> Option<(Arc<View>, u64)> {
        let shown = self.shown();
        let waited = self
            .changed
            .wait_timeout_while(shown, wait, |shown| shown.version == version);
        let shown = waited.unwrap_or_else(|held| held.into_inner()).0;
        (shown.version != version).then(|| (Arc::clone(&shown.view), shown.version))
    }
}

struct Desk {
    hub: Arc<Hub>,
    act: Act,
    pages: OnceLock<Arc<Server>>,
    files: OnceLock<Files>,
}

struct Local {
    token: String,
    desk: Arc<Desk>,
}

struct Elsewhere {
    desk: Arc<Desk>,
    pages: Option<Outside>,
}

#[derive(Debug)]
pub struct Window {
    listener: Listener<Local>,
    outside: Option<Listener<Elsewhere>>,
    file: Option<PathBuf>,
}

pub fn open(hub: Arc<Hub>, act: Act, limits: Limits) -> Result<Window> {
    let token = random_hex(16)?;
    let desk = Arc::new(Desk {
        hub,
        act,
        pages: OnceLock::new(),
        files: OnceLock::new(),
    });
    let listener = Listener::open(limits, LOOPBACK, |_| Local { token, desk })?;
    Ok(Window {
        listener,
        outside: None,
        file: None,
    })
}

impl Window {
    pub fn origin(&self) -> String {
        format!("http://{}", self.listener.addr())
    }

    pub fn url(&self) -> String {
        format!("{}/s/{}/", self.origin(), self.listener.site().token)
    }

    pub fn show_pages_of(&self, pages: Arc<Server>) {
        let _ = self.listener.site().desk.pages.set(pages);
    }

    pub fn keep_files_in(&self, files: Files) {
        let _ = self.listener.site().desk.files.set(files);
    }

    pub fn open_at(&mut self, place: Place, pages: Option<Outside>, until: Instant) -> Result<()> {
        let desk = Arc::clone(&self.listener.site().desk);
        let site = Elsewhere { desk, pages };
        let Place { origin, port } = place;
        self.outside = Some(Listener::behind(
            Limits::default(),
            port,
            origin,
            site,
            until,
        )?);
        Ok(())
    }

    pub fn publish(&mut self, file: &Path) -> io::Result<()> {
        crate::home::write_private(file, format!("{}\n", self.url()).as_bytes())?;
        self.file = Some(file.to_owned());
        Ok(())
    }
}

pub fn address_that_answers(file: &Path) -> Option<String> {
    let url = std::fs::read_to_string(file).ok()?.trim().to_owned();
    let (host, path) = url.strip_prefix("http://")?.split_once('/')?;
    let at: SocketAddr = host
        .parse()
        .ok()
        .filter(|at: &SocketAddr| at.ip().is_loopback())?;
    let mut stream = TcpStream::connect_timeout(&at, ANSWERS_WITHIN).ok()?;
    stream.set_read_timeout(Some(ANSWERS_WITHIN)).ok()?;
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut status = [0; 12];
    stream.read_exact(&mut status).ok()?;
    (&status == b"HTTP/1.1 200").then_some(url)
}

pub fn vega_that_answers(file: &Path) -> Option<String> {
    address_that_answers(file).filter(|url| !is_first_screen(url))
}

pub fn is_first_screen(url: &str) -> bool {
    let state = || {
        let (host, path) = url.strip_prefix("http://")?.split_once('/')?;
        let mut stream = TcpStream::connect_timeout(&host.parse().ok()?, ANSWERS_WITHIN).ok()?;
        stream.set_read_timeout(Some(ANSWERS_WITHIN)).ok()?;
        write!(
            stream,
            "GET /{path}state HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .ok()?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).ok()?;
        serde_json::from_str::<Value>(answer.split_once("\r\n\r\n")?.1).ok()
    };
    state().is_some_and(|state| state["setup"].is_object())
}

impl Drop for Window {
    fn drop(&mut self) {
        let Some(file) = self.file.take() else {
            return;
        };
        let still_ours =
            std::fs::read_to_string(&file).is_ok_and(|url| url.trim_end() == self.url());
        if still_ours {
            let _ = std::fs::remove_file(file);
        }
    }
}

#[derive(Serialize)]
struct Change<'a> {
    from: usize,
    log: &'a [Arc<Entry>],
    #[serde(flatten)]
    rest: &'a Value,
}

fn change(before: &[Arc<Entry>], view: &View, outside: Option<&Outside>) -> io::Result<String> {
    let same = |(a, b): &(&Arc<Entry>, &Arc<Entry>)| Arc::ptr_eq(a, b) || a == b;
    let from = before.iter().zip(&view.log).take_while(same).count();
    let change = Change {
        from,
        log: view.log.get(from..).unwrap_or_default(),
        rest: &view.rest,
    };
    let change = serde_json::to_string(&change).map_err(io::Error::other)?;
    Ok(match outside {
        Some(outside) => outside.in_its_words(&change),
        None => change,
    })
}

fn frame(out: &mut dyn Write, chunked: bool, payload: &str) -> io::Result<()> {
    if chunked {
        out.write_all(format!("{:x}\r\n{payload}\r\n", payload.len()).as_bytes())?;
    } else {
        out.write_all(payload.as_bytes())?;
    }
    out.flush()
}

impl Site for Local {
    fn rules(&self) -> Rules {
        Rules::new()
    }

    fn answer(&self, exchange: Exchange, asked: &Asked<'_>) {
        let mut parts = asked.path.splitn(3, '/');
        let (Some("s"), Some(token), Some(route)) = (parts.next(), parts.next(), parts.next())
        else {
            return not_found(exchange);
        };
        if !same(token, &self.token) {
            return not_found(exchange);
        }
        self.desk.answer(exchange, asked, route, None);
    }
}

impl Site for Elsewhere {
    fn rules(&self) -> Rules {
        Rules::new()
    }

    fn answer(&self, exchange: Exchange, asked: &Asked<'_>) {
        let from = asked.request.only("Sec-Fetch-Site");
        let from_another_site = from.is_some_and(|from| from != "same-origin");
        let is_a_clicked_link = asked.request.only("Sec-Fetch-Mode") == Some("navigate");
        if (from_another_site || is_a_clicked_link) && !asked.path.is_empty() {
            return refuse(exchange, 403, "not asked by VEGA's own page");
        }
        let is_a_page = asked.path.starts_with("page");
        if is_a_page && self.pages.is_none() {
            return not_found(exchange);
        }
        if asked.path.starts_with("live") {
            return refuse(exchange, 403, "It shows only on the computer it runs on.");
        }
        let route = asked.path.split('/').next().unwrap_or_default();
        if DECIDES_REACH.contains(&route) && from != Some("same-origin") {
            return refuse(exchange, 403, "not asked by VEGA's own page");
        }
        let pages = self.pages.as_ref();
        self.desk.answer(exchange, asked, asked.path, pages);
    }
}

impl Desk {
    fn answer(
        &self,
        exchange: Exchange,
        asked: &Asked<'_>,
        route: &str,
        outside: Option<&Outside>,
    ) {
        let waits_for_events = asked.request.only("Accept") == Some("text/event-stream");
        let first = route.split('/').next().unwrap_or_default();
        if DECIDES_REACH.contains(&first) && !waits_for_events {
            return refuse(exchange, 403, "not asked by VEGA's own page");
        }
        match (route, asked.request.method.as_str()) {
            ("", "GET") => self.asset(exchange, "text/html; charset=utf-8", INDEX, outside),
            ("style.css", "GET") => self.asset(exchange, "text/css; charset=utf-8", STYLE, outside),
            ("app.js", "GET") => {
                self.asset(exchange, "text/javascript; charset=utf-8", SCRIPT, outside)
            }
            ("state", "GET") => {
                let (view, _) = self.hub.now();
                match change(&[], &view, outside) {
                    Ok(state) => json_reply(exchange, state.as_bytes()),
                    Err(_) => refuse(exchange, 500, "no state"),
                }
            }
            ("events", "GET") => drop(self.events(exchange, asked, outside)),
            ("waiting", "GET") => drop(self.waiting(exchange, asked)),
            ("act", "POST") => self.act(exchange, asked),
            ("file", "POST") => self.receive(exchange, asked),
            (route, "GET") => match route.split_once('/') {
                Some(("plan", key)) => self.plan(exchange, key),
                Some(("document", key)) => self.document(exchange, key),
                Some(("file", id_and_name)) => self.picture(exchange, asked, id_and_name),
                Some(("live", key)) => self.interface(exchange, asked, key),
                Some(("live-as-allowed", key)) => {
                    self.framed(exchange, asked, key, Reach::AsAllowed);
                }
                Some(("live-once", key)) => self.framed(exchange, asked, key, Reach::Once),
                Some(("live-for-task", key)) => self.framed(exchange, asked, key, Reach::ForTask),
                Some(("live-never", key)) => self.framed(exchange, asked, key, Reach::Never),
                Some(("page", key)) => self.page(exchange, asked, key, Reach::AsAllowed, outside),
                Some(("page-once", key)) => self.page(exchange, asked, key, Reach::Once, outside),
                Some(("page-for-task", key)) => {
                    self.page(exchange, asked, key, Reach::ForTask, outside)
                }
                Some(("page-never", key)) => self.page(exchange, asked, key, Reach::Never, outside),
                Some(("page-small", key)) => {
                    self.page(exchange, asked, key, Reach::Nothing, outside)
                }
                _ => not_found(exchange),
            },
            _ => not_found(exchange),
        }
    }
}

fn still_meant(asked: &Asked<'_>, reach: Reach) -> Reach {
    let reconnects = asked.request.only("Last-Event-ID").is_some();
    match reach {
        Reach::Nothing => Reach::Nothing,
        _ if reconnects => Reach::AsAllowed,
        reach => reach,
    }
}

fn json_reply(exchange: Exchange, body: &[u8]) {
    reply(exchange, 200, "application/json", body, &[]);
}

impl Desk {
    fn asset(&self, exchange: Exchange, kind: &str, body: &str, outside: Option<&Outside>) {
        let here = || self.pages.get().map(|pages| pages.origin());
        let pictures = outside
            .map(|outside| outside.origin().to_owned())
            .or_else(here)
            .map(|origin| format!("{origin} "))
            .unwrap_or_default();
        let frames = outside.map_or(FRAMES.to_owned(), |outside| {
            format!("{} {FRAMES}", outside.origin())
        });
        let policy = format!(
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src {pictures}'self'; frame-src {frames}; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        );
        reply(exchange.under(policy), 200, kind, body.as_bytes(), &[]);
    }

    fn document(&self, exchange: Exchange, key: &str) {
        let (view, _) = self.hub.now();
        let raw = view
            .documents
            .get(key)
            .and_then(|file| plain_file(file, DOCUMENT_LIMIT));
        match raw {
            Some(raw) => {
                let text = clean_typed(&String::from_utf8_lossy(&raw));
                let blocks = markdown::parse(&text).blocks;
                json_reply(exchange, json!({"blocks": blocks}).to_string().as_bytes());
            }
            None => not_found(exchange),
        }
    }

    fn plan(&self, exchange: Exchange, key: &str) {
        let (view, _) = self.hub.now();
        match view.plans.get(key) {
            Some(plan) => json_reply(exchange, json!(**plan).to_string().as_bytes()),
            None => not_found(exchange),
        }
    }

    fn interface(&self, exchange: Exchange, asked: &Asked<'_>, key: &str) {
        let (view, _) = self.hub.now();
        let Some(interface) = view.interfaces.get(key) else {
            return not_found(exchange);
        };
        let window = asked.request.only("Host").unwrap_or_default();
        match interface.ask(window) {
            Ok(answer) => json_reply(exchange, json!(answer).to_string().as_bytes()),
            Err(why) => refuse(exchange, 403, &why.to_string()),
        }
    }

    fn framed(&self, exchange: Exchange, asked: &Asked<'_>, key_and_host: &str, reach: Reach) {
        let reach = still_meant(asked, reach);
        let (view, _) = self.hub.now();
        let (key, seen) = key_and_host.rsplit_once('/').unwrap_or_default();
        let interface = view.interfaces.get(key);
        let outside = interface
            .and_then(|one| Some((one.url(), one.outside()?)))
            .filter(|(_, outside)| reach == Reach::Never || outside.is_at(seen));
        let (Some((url, outside)), Some(pages)) = (outside, self.pages.get()) else {
            return not_found(exchange);
        };
        match pages.frame(url, outside, reach) {
            Ok(framed) => {
                let told = json!({"url": framed.url()}).to_string();
                let _ = hold_open(exchange, asked, &told, &|| !framed.is_stopped());
            }
            Err(_) => refuse(exchange, 500, "no address for this interface"),
        }
    }

    fn page(
        &self,
        exchange: Exchange,
        asked: &Asked<'_>,
        key: &str,
        reach: Reach,
        outside: Option<&Outside>,
    ) {
        let (view, _) = self.hub.now();
        let (Some(copy), Some(pages)) = (view.pages.get(key), self.pages.get()) else {
            return not_found(exchange);
        };
        let reach = still_meant(asked, reach);
        let opened = match outside {
            Some(outside) => outside.show(copy, reach),
            None => pages.open(copy, reach),
        };
        match opened {
            Ok(opened) => {
                let told = json!({"url": opened.url(), "reaches": opened.reaches(), "asks": opened.asks(), "mistake": opened.mistake().is_some()});
                let _ = hold_open(exchange, asked, &told.to_string(), &|| !opened.is_stopped());
                opened.stay_for_a_browser();
            }
            Err(_) => refuse(exchange, 500, "no address for this page"),
        }
    }

    fn events(
        &self,
        exchange: Exchange,
        asked: &Asked<'_>,
        outside: Option<&Outside>,
    ) -> io::Result<()> {
        let _watching = self.hub.watch();
        let chunked = asked.request.modern;
        let mut out = start_events(exchange, chunked)?;
        let (mut view, mut version) = self.hub.now();
        frame(&mut out, chunked, &event(&change(&[], &view, outside)?))?;
        let mut quiet = Instant::now();
        while !asked.closed.load(Ordering::SeqCst) {
            if let Some((next, newer)) = self.hub.after(version, TICK) {
                frame(
                    &mut out,
                    chunked,
                    &event(&change(&view.log, &next, outside)?),
                )?;
                (view, version, quiet) = (next, newer, Instant::now());
            } else if quiet.elapsed() >= KEEP_ALIVE {
                frame(&mut out, chunked, ":\n\n")?;
                quiet = Instant::now();
            }
        }
        if chunked {
            out.write_all(b"0\r\n\r\n")?;
        }
        out.flush()
    }

    fn waiting(&self, exchange: Exchange, asked: &Asked<'_>) -> io::Result<()> {
        let chunked = asked.request.modern;
        let mut out = start_events(exchange, chunked)?;
        let (mut view, mut version) = self.hub.now();
        frame(&mut out, chunked, &cards(&view))?;
        out.set_nonblocking(true)?;
        let mut quiet = Instant::now();
        while !asked.closed.load(Ordering::SeqCst) && !has_left(&mut out)? {
            if let Some((next, newer)) = self.hub.after(version, TICK) {
                if next.waiting != view.waiting {
                    frame(&mut out, chunked, &cards(&next))?;
                    quiet = Instant::now();
                }
                (view, version) = (next, newer);
            } else if quiet.elapsed() >= PHONE_KEEP_ALIVE {
                frame(&mut out, chunked, ":\n\n")?;
                quiet = Instant::now();
            }
        }
        Ok(())
    }

    fn picture(&self, exchange: Exchange, asked: &Asked<'_>, id_and_name: &str) {
        let found = self
            .files
            .get()
            .and_then(|files| files.picture(id_and_name));
        let opened = found.and_then(|(path, kind)| Some((whole_file(&path)?, kind)));
        match opened {
            Some((file, kind)) => {
                let exchange = exchange.under(PICTURE_POLICY.to_owned());
                send_file(exchange, asked, kind, file, &[]);
            }
            None => not_found(exchange),
        }
    }

    fn receive(&self, mut exchange: Exchange, asked: &Asked<'_>) {
        if !is_from_our_page(asked) {
            return refuse(exchange, 403, "wrong origin");
        }
        if asked.request.only("Content-Type") != Some("application/octet-stream") {
            return refuse(exchange, 415, "the bytes of a file only");
        }
        let Some(files) = self.files.get() else {
            return not_found(exchange);
        };
        let name = asked.request.only("X-File-Name").and_then(path_of);
        let Some(name) = name else {
            return refuse(exchange, 400, "a file needs a name");
        };
        let arrived = files.receive(&name).and_then(|mut arriving| {
            exchange.body_into(asked.request.length, FILE_PATIENCE, &mut arriving)?;
            arriving.arrived()
        });
        match arrived {
            Ok(file) => json_reply(exchange, json!(file).to_string().as_bytes()),
            Err(why) => refuse(exchange, 500, &format!("The file was not kept: {why}")),
        }
    }

    fn act(&self, mut exchange: Exchange, asked: &Asked<'_>) {
        if !is_from_our_page(asked) {
            return refuse(exchange, 403, "wrong origin");
        }
        if asked.request.length > BODY_LIMIT {
            return refuse(exchange, 413, "body too large");
        }
        let kind = asked.request.only("Content-Type");
        if !kind.is_some_and(|kind| kind.starts_with("application/json")) {
            return refuse(exchange, 415, "JSON only");
        }
        let raw = match exchange.body(asked.request.length) {
            Ok(raw) => raw,
            Err(Some(refusal)) => return refuse(exchange, refusal.status, refusal.why),
            Err(None) => return,
        };
        let Ok(action) = serde_json::from_slice::<Action>(&raw) else {
            return refuse(exchange, 400, "not an action VEGA knows");
        };
        let (done, answer) = mpsc::channel();
        (self.act)(action, done);
        let answered = answer.recv_timeout(ACT_WAIT);
        exchange.renew();
        match answered {
            Ok(Ok(())) => exchange.reply(204, &GUARDS, &[]),
            Ok(Err(refusal)) => refuse(exchange, refusal.status, &refusal.why),
            Err(_) => refuse(exchange, 500, "VEGA gave no answer"),
        }
    }
}

fn is_from_our_page(asked: &Asked<'_>) -> bool {
    let ours = |origin: &str| asked.origins.iter().any(|ours| ours == origin);
    asked.request.only("Origin").is_some_and(ours)
}

fn start_events(exchange: Exchange, chunked: bool) -> io::Result<TcpStream> {
    let mut out = exchange.stream()?;
    let mut head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n".to_owned();
    for (name, value) in GUARDS {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("Connection: close\r\n");
    if chunked {
        head.push_str("Transfer-Encoding: chunked\r\n");
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes())?;
    Ok(out)
}

pub(crate) fn hold_open(
    exchange: Exchange,
    asked: &Asked<'_>,
    told: &str,
    goes_on: &dyn Fn() -> bool,
) -> io::Result<()> {
    let chunked = asked.request.modern;
    let mut out = start_events(exchange, chunked)?;
    frame(&mut out, chunked, &format!("id: 1\n{}", event(told)))?;
    out.set_nonblocking(true)?;
    let mut quiet = Instant::now();
    while goes_on() && !asked.closed.load(Ordering::SeqCst) && !has_left(&mut out)? {
        if quiet.elapsed() >= KEEP_ALIVE {
            frame(&mut out, chunked, ":\n\n")?;
            quiet = Instant::now();
        }
        thread::sleep(TICK);
    }
    Ok(())
}

fn has_left(out: &mut TcpStream) -> io::Result<bool> {
    match out.read(&mut [0; 64]) {
        Ok(read) => Ok(read == 0),
        Err(why) if http::waits(&why) => Ok(false),
        Err(why) => Err(why),
    }
}

fn cards(view: &View) -> String {
    event(&json!({"cards": view.waiting}).to_string())
}

fn event(payload: &str) -> String {
    format!("data: {payload}\n\n")
}
