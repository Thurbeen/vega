use std::fmt::Debug;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::kinds::{is_html, is_model, kind, shown_by};
use super::outside::Lent;
use super::reach::{self, Granted, Reach, Stops};
use super::{ALLOWED, Copy, INDEX, plain};
use crate::web::{self, Asked, Exchange, LOOPBACK, Limits, Listener, POLICY, Rules, Site};

pub const FRAMES: &str = "http://*.localhost:* http://127.0.0.1:*";
pub const SANDBOX: &str = "allow-scripts allow-same-origin allow-forms";
const MODEL_SCRIPT: &str = ".vega/model.js";
const MODEL: &str = include_str!("../../page/built/model.js");
const MODEL_VIEWER: &str = include_str!("../../page/model.html");
const MEDIA_VIEWER: &str = include_str!("../../page/media.html");
const HOLDER: &str = include_str!("../../page/holder.html");
const TELLS_ITS_SCROLL: &str = include_str!("../../page/scrolled.html");
const CONNECTIONS: &str = "Connection-Allowlist";
const HELD: &str = "held";
const COMES_BACK_WITHIN: Duration = Duration::from_secs(5);
const LOOK_AGAIN: Duration = Duration::from_millis(200);
const HTML: &str = "text/html; charset=utf-8";

pub(super) struct Files {
    pub(super) dir: PathBuf,
    secret: String,
    origin: String,
}

#[derive(Debug)]
pub struct Server {
    files: Listener<Files>,
    pub(super) framed_by: String,
    pub(super) limits: Limits,
    pub(super) stops: Arc<Stops>,
}

pub fn serve(dir: PathBuf, framed_by: &str, limits: Limits) -> web::Result<Server> {
    let secret = web::random_hex(32)?;
    let files = Listener::open(limits, LOOPBACK, |[host, _]| Files {
        dir,
        secret,
        origin: format!("http://{host}"),
    })?;
    Ok(Server {
        files,
        framed_by: framed_by.to_owned(),
        limits,
        stops: Arc::default(),
    })
}

impl Server {
    pub fn origin(&self) -> String {
        self.files.site().origin.clone()
    }

    pub fn url(&self, copy: &Copy) -> String {
        format!("{}{}", self.files.site().base(&copy.folder), address(copy))
    }

    fn granted(&self, copy: &Copy, reach: Reach) -> web::Result<Granted> {
        let dir = &self.files.site().dir;
        let task = task_of(copy);
        let kept = dir.join(task).join(ALLOWED);
        if reach == Reach::Never {
            reach::forget(&kept)?;
            self.stops.stop(task);
        }
        let asked = match reach::asked_by(&dir.join(&copy.folder)) {
            Ok(asked) => asked,
            Err(why) => {
                return Ok(Granted {
                    mistake: Some(why.to_string()),
                    ..Granted::default()
                });
            }
        };
        if reach == Reach::ForTask {
            reach::allow(&kept, &asked)?;
        }
        let allowed = reach::allowed(&kept);
        let may = |host: &String| match reach {
            Reach::Nothing => false,
            Reach::Once => true,
            _ => allowed.contains(host),
        };
        let (reaches, asks) = asked.into_iter().partition(may);
        Ok(Granted {
            reaches,
            asks,
            mistake: None,
        })
    }

    pub(super) fn files(&self) -> &Files {
        self.files.site()
    }

    pub(super) fn standing(&self, copy: &Copy, reach: Reach) -> web::Result<Standing> {
        let task = task_of(copy).to_owned();
        let stops = Arc::clone(&self.stops);
        let stopped_before = stops.count(&task);
        let granted = self.granted(copy, reach)?;
        Ok(Standing {
            granted,
            task,
            stops,
            stopped_before,
        })
    }

    pub(super) fn page(&self, copy: &Copy, standing: Standing, at: At) -> Arc<Page> {
        Arc::new(Page {
            files: self.files.site().dir.join(&copy.folder),
            main: main_of(copy),
            address: format!("{}{}", at.files, address(copy)),
            at,
            standing,
            readers: Mutex::default(),
            closed: AtomicBool::new(false),
        })
    }

    pub fn open(&self, copy: &Copy, reach: Reach) -> web::Result<Opened> {
        let standing = self.standing(copy, reach)?;
        let names = [web::random_hex(16)?, web::random_hex(16)?];
        let [holder, page] = names.map(|name| format!("{name}.localhost"));
        let listener = Listener::open(self.limits, [&holder, &page], |[holder, page]| {
            let framed_by = self.framed_by.clone();
            let at = At {
                page: format!("http://{page}"),
                holder: format!("http://{holder}"),
                url: format!("http://{holder}/"),
                files: format!("http://{page}/"),
                root: "/".to_owned(),
                ancestors: format!("http://{page} http://{holder} {framed_by}"),
                framed_by,
                sandbox: SANDBOX,
                headers: &[("X-DNS-Prefetch-Control", "off")],
            };
            Alone {
                page: self.page(copy, standing, at),
                holder: holder.clone(),
            }
        })?;
        let page = Arc::clone(&listener.site().page);
        Ok(Opened {
            page,
            _kept: Box::new(listener),
        })
    }
}

fn task_of(copy: &Copy) -> &str {
    copy.folder.split('/').next().unwrap_or_default()
}

fn main_of(copy: &Copy) -> String {
    let name = copy.main.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn address(copy: &Copy) -> String {
    let name = main_of(copy);
    if name == INDEX {
        String::new()
    } else {
        escape(&name)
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

fn inside(file: &str) -> bool {
    !file.contains(['\\', ':', '\0'])
        && Path::new(file)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

impl Files {
    fn token(&self, folder: &str) -> String {
        let sum = Sha256::digest(format!("{}\0{folder}\0{}", self.secret, self.secret).as_bytes());
        sum[..16].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn base(&self, folder: &str) -> String {
        format!("{}/{}/{folder}/", self.origin, self.token(folder))
    }
}

impl Site for Files {
    fn rules(&self) -> Rules {
        let policy = "sandbox; default-src 'none'; frame-ancestors 'none'";
        vec![(POLICY, policy.to_owned())]
    }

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
        let found = inside(file)
            .then(|| web::whole_file(&self.dir.join(&folder).join(file)))
            .flatten();
        let Some(found) = found else {
            return web::not_found(exchange);
        };
        web::send_file(exchange, asked, kind(file), found, &[]);
    }
}

#[derive(Debug)]
pub(super) struct At {
    pub(super) page: String,
    pub(super) holder: String,
    pub(super) url: String,
    pub(super) files: String,
    pub(super) root: String,
    pub(super) ancestors: String,
    pub(super) framed_by: String,
    pub(super) sandbox: &'static str,
    pub(super) headers: &'static [(&'static str, &'static str)],
}

#[derive(Debug)]
pub(super) struct Standing {
    granted: Granted,
    task: String,
    stops: Arc<Stops>,
    stopped_before: u64,
}

impl Standing {
    fn is_stopped(&self) -> bool {
        !self.granted.reaches.is_empty() && self.stops.count(&self.task) != self.stopped_before
    }
}

#[derive(Debug)]
pub(super) struct Page {
    files: PathBuf,
    main: String,
    address: String,
    at: At,
    standing: Standing,
    readers: Mutex<Readers>,
    closed: AtomicBool,
}

#[derive(Debug, Default)]
struct Readers {
    now: usize,
    last_left: Option<Instant>,
}

struct Alone {
    page: Arc<Page>,
    holder: String,
}

#[derive(Debug)]
pub struct Opened {
    page: Arc<Page>,
    _kept: Box<dyn Debug + Send + Sync>,
}

impl Opened {
    pub(super) fn lent(page: Arc<Page>, lent: Lent) -> Self {
        Self {
            page,
            _kept: Box::new(lent),
        }
    }

    pub fn url(&self) -> String {
        self.page.at.url.clone()
    }

    pub fn page(&self) -> &str {
        &self.page.address
    }

    pub fn reaches(&self) -> &[String] {
        &self.page.standing.granted.reaches
    }

    pub fn asks(&self) -> &[String] {
        &self.page.standing.granted.asks
    }

    pub fn mistake(&self) -> Option<&str> {
        self.page.standing.granted.mistake.as_deref()
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.page.is_stopped()
    }

    pub fn stay_for_a_browser(self) {
        if self.page.is_read_in_a_browser() {
            thread::spawn(move || self.outstay_its_readers());
        }
    }

    fn outstay_its_readers(self) {
        while self.page.is_read_in_a_browser() {
            thread::sleep(LOOK_AGAIN);
        }
    }
}

impl Page {
    pub(super) fn closed(&self) -> &AtomicBool {
        &self.closed
    }

    fn readers(&self) -> MutexGuard<'_, Readers> {
        self.readers.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn is_stopped(&self) -> bool {
        self.standing.is_stopped()
    }

    fn is_read_in_a_browser(&self) -> bool {
        if self.is_stopped() {
            return false;
        }
        let readers = self.readers();
        let just_left = |left: Instant| left.elapsed() < COMES_BACK_WITHIN;
        readers.now > 0 || readers.last_left.is_some_and(just_left)
    }

    fn held(&self, exchange: Exchange, asked: &Asked<'_>) {
        self.readers().now += 1;
        let _ = web::hold_open(exchange, asked, "held", &|| !self.is_stopped());
        let mut readers = self.readers();
        readers.now -= 1;
        readers.last_left = Some(Instant::now());
    }

    fn hold(&self, exchange: Exchange) {
        let policy = format!(
            "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src {}; frame-src {}; base-uri 'none'; form-action 'none'; frame-ancestors {}",
            self.at.holder, self.at.page, self.at.framed_by
        );
        let html = HOLDER
            .replace("SANDBOX", self.at.sandbox)
            .replace("ADDRESS", &self.address);
        web::reply(exchange.under(policy), 200, HTML, html.as_bytes(), &[]);
    }

    fn named(&self, path: &str) -> String {
        match path {
            "" => self.main.clone(),
            path if path.ends_with('/') => format!("{path}{INDEX}"),
            path => path.to_owned(),
        }
    }
}

impl Page {
    pub(super) fn rules(&self) -> Rules {
        let At {
            page,
            ancestors,
            sandbox,
            ..
        } = &self.at;
        let reaches = &self.standing.granted.reaches;
        let outside: String = reaches
            .iter()
            .map(|host| format!(" https://{host} wss://{host}"))
            .collect();
        let connections: String = reaches
            .iter()
            .map(|host| format!(" \"https://{host}/*\" \"wss://{host}/*\""))
            .collect();
        let policy = format!(
            "sandbox {sandbox}; default-src {page} data: blob: 'unsafe-inline' 'unsafe-eval'{outside}; frame-src {page} data: blob:; base-uri {page}; form-action {page}; frame-ancestors {ancestors}"
        );
        let connections = format!("(response-origin{connections}); redirects=allow");
        vec![(POLICY, policy), (CONNECTIONS, connections)]
    }

    pub(super) fn around(&self, exchange: Exchange, asked: &Asked<'_>) {
        match asked.path {
            _ if !asks_for_a_file(asked) => web::not_found(exchange),
            "" => self.hold(exchange),
            HELD => self.held(exchange, asked),
            _ => web::not_found(exchange),
        }
    }

    pub(super) fn file(&self, exchange: Exchange, asked: &Asked<'_>) {
        let request = asked.request;
        if !asks_for_a_file(asked) {
            return web::not_found(exchange);
        }
        if request.only("Sec-Fetch-Dest") == Some("document") {
            return web::reply(exchange, 308, HTML, &[], &[("Location", &self.at.url)]);
        }
        let headers = self.at.headers;
        if asked.path == MODEL_SCRIPT {
            let kind = kind(MODEL_SCRIPT);
            return web::reply(exchange, 200, kind, MODEL.as_bytes(), headers);
        }
        let shown = request
            .only("Accept")
            .is_some_and(|kinds| kinds.contains("text/html"));
        let read = |file: &str| {
            inside(file)
                .then(|| web::whole_file(&self.files.join(file)))
                .flatten()
        };
        let file = self.named(asked.path);
        if shown && inside(&file) && self.files.join(&file).join(INDEX).is_file() {
            let names: Vec<String> = file.split('/').map(escape).collect();
            let place = format!("{}{}/{}", self.at.root, names.join("/"), request.query());
            return web::reply(exchange, 308, HTML, &[], &[("Location", &place)]);
        }
        match read(&file) {
            Some(_) if shown && is_model(&file) => {
                let viewer = MODEL_VIEWER.replace("ROOT", &self.at.root);
                web::reply(exchange, 200, HTML, viewer.as_bytes(), headers);
            }
            Some(found) => {
                if let Some(tag) = shown_by(&file).filter(|_| shown && file == self.main) {
                    let viewer = MEDIA_VIEWER.replace("KIND", tag);
                    return web::reply(exchange, 200, HTML, viewer.as_bytes(), headers);
                }
                if is_html(&file) && is_framed(asked) {
                    return web::send_with_an_end(
                        exchange,
                        asked,
                        HTML,
                        found,
                        TELLS_ITS_SCROLL,
                        headers,
                    );
                }
                web::send_file(exchange, asked, kind(&file), found, headers);
            }
            None if shown && is_html(&self.main) => match read(&self.main) {
                Some(main) if is_framed(asked) => {
                    web::send_with_an_end(exchange, asked, HTML, main, TELLS_ITS_SCROLL, headers);
                }
                Some(main) => web::send_file(exchange, asked, HTML, main, headers),
                None => web::not_found(exchange),
            },
            None => web::not_found(exchange),
        }
    }
}

fn is_framed(asked: &Asked<'_>) -> bool {
    asked.request.only("Sec-Fetch-Dest") == Some("iframe") && !asked.request.has("Range")
}

fn asks_for_a_file(asked: &Asked<'_>) -> bool {
    let outlives_the_page = asked.request.only("Service-Worker").is_some();
    asked.request.method == "GET" && !outlives_the_page
}

impl Site for Alone {
    fn rules(&self) -> Rules {
        self.page.rules()
    }

    fn answer(&self, exchange: Exchange, asked: &Asked<'_>) {
        if asked.request.only("Host") == Some(&self.holder) {
            self.page.around(exchange, asked);
        } else {
            self.page.file(exchange, asked);
        }
    }
}
