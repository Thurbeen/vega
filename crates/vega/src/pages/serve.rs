use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use super::kinds::{is_html, is_model, kind};
use super::{Copy, INDEX, plain};
use crate::web::{self, Asked, Exchange, LOOPBACK, Limits, Listener, Site};

pub const FRAMES: &str = "http://*.localhost:*";
const SANDBOX: &str = "allow-scripts allow-same-origin allow-forms allow-modals";
const MODEL_SCRIPT: &str = ".vega/model.js";
const MODEL: &str = include_str!("../../page/built/model.js");
const MODEL_VIEWER: &str = include_str!("../../page/model.html");
const HOLDER: &str = include_str!("../../page/holder.html");
const HTML: &str = "text/html; charset=utf-8";

struct Files {
    dir: PathBuf,
    secret: String,
    origin: String,
}

#[derive(Debug)]
pub struct Server {
    files: Listener<Files>,
    framed_by: String,
    limits: Limits,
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
    })
}

impl Server {
    pub fn origin(&self) -> String {
        self.files.site().origin.clone()
    }

    pub fn url(&self, copy: &Copy) -> String {
        format!("{}{}", self.files.site().base(&copy.folder), address(copy))
    }

    pub fn open(&self, copy: &Copy) -> web::Result<Opened> {
        let names = [web::random_hex(16)?, web::random_hex(16)?];
        let [holder, page] = names.map(|name| format!("{name}.localhost"));
        let files = self.files.site().dir.join(&copy.folder);
        Listener::open(self.limits, [&holder, &page], |[holder, page]| Page {
            files,
            main: main_of(copy),
            address: format!("http://{page}/{}", address(copy)),
            holder: holder.clone(),
            origin: format!("http://{page}"),
            framed_by: self.framed_by.clone(),
        })
        .map(Opened)
    }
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
    fn policy(&self) -> Option<String> {
        Some("sandbox; default-src 'none'; frame-ancestors 'none'".to_owned())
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

struct Page {
    files: PathBuf,
    main: String,
    address: String,
    holder: String,
    origin: String,
    framed_by: String,
}

#[derive(Debug)]
pub struct Opened(Listener<Page>);

impl Opened {
    pub fn url(&self) -> String {
        format!("http://{}/", self.0.site().holder)
    }

    pub fn page(&self) -> &str {
        &self.0.site().address
    }
}

impl Page {
    fn hold(&self, exchange: Exchange) {
        let policy = format!(
            "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-src {}; base-uri 'none'; form-action 'none'; frame-ancestors {}",
            self.origin, self.framed_by
        );
        let html = HOLDER
            .replace("SANDBOX", SANDBOX)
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

impl Site for Page {
    fn policy(&self) -> Option<String> {
        let Self {
            origin,
            holder,
            framed_by,
            ..
        } = self;
        Some(format!(
            "sandbox {SANDBOX}; default-src {origin} data: blob: 'unsafe-inline' 'unsafe-eval'; base-uri {origin}; form-action {origin}; frame-ancestors {origin} http://{holder} {framed_by}"
        ))
    }

    fn answer(&self, exchange: Exchange, asked: &Asked<'_>) {
        let request = asked.request;
        let outlives_the_page = request.only("Service-Worker").is_some();
        if request.method != "GET" || outlives_the_page {
            return web::not_found(exchange);
        }
        if request.only("Host") == Some(&self.holder) {
            return if asked.path.is_empty() {
                self.hold(exchange)
            } else {
                web::not_found(exchange)
            };
        }
        let headers = [("X-DNS-Prefetch-Control", "off")];
        if asked.path == MODEL_SCRIPT {
            let kind = kind(MODEL_SCRIPT);
            return web::reply(exchange, 200, kind, MODEL.as_bytes(), &headers);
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
            let place = format!("/{}/", names.join("/"));
            return web::reply(exchange, 308, HTML, &[], &[("Location", &place)]);
        }
        match read(&file) {
            Some(_) if shown && is_model(&file) => {
                web::reply(exchange, 200, HTML, MODEL_VIEWER.as_bytes(), &headers);
            }
            Some(found) => web::send_file(exchange, asked, kind(&file), found, &headers),
            None if shown && is_html(&self.main) => match read(&self.main) {
                Some(main) => web::send_file(exchange, asked, HTML, main, &headers),
                None => web::not_found(exchange),
            },
            None => web::not_found(exchange),
        }
    }
}
