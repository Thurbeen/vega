use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::serve::{At, Page, Server};
use super::{Copy, Opened, Reach};
use crate::address::Place;
use crate::web::{self, Asked, Exchange, Limits, Listener, Rules, Site};

const SANDBOX: &str = "allow-scripts allow-forms";
const UNDER: &str = ".vega/";
const FILES: &str = "files";
const PAGE: &str = "page/";
const CONNECTIONS: usize = 256;

#[derive(Debug, Default)]
pub(super) struct Shelf(Mutex<BTreeMap<String, Arc<Page>>>);

impl Shelf {
    fn pages(&self) -> MutexGuard<'_, BTreeMap<String, Arc<Page>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn find(&self, token: &str) -> Option<Arc<Page>> {
        self.pages().get(token).map(Arc::clone)
    }
}

#[derive(Debug)]
pub(super) struct Lent {
    shelf: Arc<Shelf>,
    token: String,
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let Some(page) = self.shelf.pages().remove(&self.token) {
            page.closed().store(true, Ordering::SeqCst);
        }
    }
}

struct Room {
    server: Arc<Server>,
    shelf: Arc<Shelf>,
}

#[derive(Debug)]
pub struct Outside {
    listener: Listener<Room>,
    origin: String,
    framed_by: String,
}

impl Outside {
    pub fn open(
        server: Arc<Server>,
        place: Place,
        framed_by: &str,
        until: Instant,
    ) -> web::Result<Self> {
        let limits = Limits {
            connections: CONNECTIONS,
            ..Limits::default()
        };
        let shelf = Arc::default();
        let room = Room { server, shelf };
        Ok(Self {
            listener: Listener::behind(limits, place.port, place.origin.clone(), room, until)?,
            origin: place.origin,
            framed_by: framed_by.to_owned(),
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn in_its_words(&self, state: &str) -> String {
        let Room { server, .. } = self.listener.site();
        let here = format!("{}/", server.origin());
        state.replace(&here, &format!("{}/{UNDER}{FILES}/", self.origin))
    }

    pub fn show(&self, copy: &Copy, reach: Reach) -> web::Result<Opened> {
        let Room { server, shelf } = self.listener.site();
        let standing = server.standing(copy, reach)?;
        let token = web::random_hex(16)?;
        let root = format!("/{UNDER}{token}/{PAGE}");
        let holder = format!("{}/{UNDER}{token}/", self.origin);
        let at = At {
            page: format!("{}{root}", self.origin),
            ancestors: format!("{} {}", self.origin, self.framed_by),
            framed_by: self.framed_by.clone(),
            sandbox: SANDBOX,
            headers: &[
                ("X-DNS-Prefetch-Control", "off"),
                ("Access-Control-Allow-Origin", "*"),
            ],
            url: holder.clone(),
            files: format!("{}{root}", self.origin),
            holder,
            root,
        };
        let page = server.page(copy, standing, at);
        shelf.pages().insert(token.clone(), Arc::clone(&page));
        let shelf = Arc::clone(shelf);
        Ok(Opened::lent(page, Lent { shelf, token }))
    }
}

impl Site for Room {
    fn rules(&self) -> Rules {
        self.server.files().rules()
    }

    fn answer(&self, exchange: Exchange, asked: &Asked<'_>) {
        let named = asked.path.strip_prefix(UNDER);
        let Some((token, path)) = named.and_then(|path| path.split_once('/')) else {
            return web::not_found(exchange);
        };
        let asked = |path| Asked { path, ..*asked };
        if token == FILES {
            return self.server.files().answer(exchange, &asked(path));
        }
        let Some(page) = self.shelf.find(token) else {
            return web::not_found(exchange);
        };
        let exchange = exchange.ruled_by(page.rules());
        let closed = page.closed();
        let asked = |path| Asked {
            closed,
            ..asked(path)
        };
        match path.strip_prefix(PAGE) {
            Some(file) => page.file(exchange, &asked(file)),
            None => page.around(exchange, &asked(path)),
        }
    }
}
