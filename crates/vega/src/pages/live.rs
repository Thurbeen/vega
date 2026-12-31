use serde::Serialize;

use super::plain;
use super::probe::{self, Found};
use super::reach::{is_label, is_port};
use super::serve::SANDBOX;
use crate::fleet::{Decl, Task, is_link};
use crate::web;

const LIVE: &str = "live";
const HERE: [&str; 2] = ["127.0.0.1", "localhost"];
const USUAL_PORT: u16 = 80;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Refused {
    #[error("This is VEGA's own address, and VEGA shows no part of itself in a page.")]
    OwnPort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    url: String,
    place: Place,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    Here(u16),
    Outside(Outside),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    pub(super) origin: String,
    pub(super) task: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "found", rename_all = "lowercase")]
pub enum Answer<'a> {
    Shows { url: &'a str, sandbox: &'static str },
    Silent { url: &'a str },
    Forbids { url: &'a str },
    Leaves { url: &'a str },
    Outside { url: &'a str },
}

const HTTPS_PORT: &str = "443";

fn split(rest: &str) -> (&str, &str) {
    rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()))
}

fn is_outside_name(name: &str) -> bool {
    let last = name.rsplit('.').next().unwrap_or_default();
    name.len() <= 253
        && name.contains('.')
        && name.split('.').all(is_label)
        && last.starts_with(|c: char| c.is_ascii_lowercase())
        && last != "localhost"
}

fn outside_origin(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").filter(|_| is_link(url))?;
    let authority = split(rest).0.to_ascii_lowercase();
    let (name, port) = match authority.split_once(':') {
        Some((name, port)) => (name, port),
        None => (authority.as_str(), HTTPS_PORT),
    };
    if !is_port(port) || !is_outside_name(name) {
        return None;
    }
    Some(match port.trim_start_matches('0') {
        HTTPS_PORT => format!("https://{name}"),
        port => format!("https://{name}:{port}"),
    })
}

impl Outside {
    pub fn is_at(&self, host: &str) -> bool {
        self.origin.strip_prefix("https://") == Some(host)
    }
}

impl Interface {
    pub fn at(url: &str) -> Option<Self> {
        let outside = outside_origin(url).map(|origin| Self {
            url: url.to_owned(),
            place: Place::Outside(Outside {
                origin,
                task: String::new(),
            }),
        });
        outside.or_else(|| Self::here(url))
    }

    fn here(url: &str) -> Option<Self> {
        let rest = url.strip_prefix("http://").filter(|_| is_link(url))?;
        let (authority, path) = split(rest);
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => {
                (host, port.parse().ok().filter(|port| *port > 0)?)
            }
            Some(_) => return None,
            None => (authority, USUAL_PORT),
        };
        HERE.contains(&host).then(|| Self {
            url: format!(
                "http://{}:{port}/{}",
                HERE[0],
                path.strip_prefix('/').unwrap_or(path)
            ),
            place: Place::Here(port),
        })
    }

    pub fn is_named_in(fact: &Decl) -> bool {
        fact.renders.iter().any(|view| view.renderer == LIVE)
    }

    pub fn of(task: &Task, artifact: &Decl) -> Option<Self> {
        let mut views = artifact.renders.iter();
        let live = views.find(|view| view.renderer == LIVE)?;
        let mut found = Self::at(&live.url)?;
        match &mut found.place {
            Place::Here(_) => (!task.runs_elsewhere()).then_some(found),
            Place::Outside(outside) => {
                let (name, uid) = (task.name(), &task.metadata.uid);
                outside.task = format!("{name}.{uid}");
                (plain(name) && plain(uid)).then_some(found)
            }
        }
    }

    pub fn outside(&self) -> Option<&Outside> {
        match &self.place {
            Place::Outside(outside) => Some(outside),
            Place::Here(_) => None,
        }
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    fn target(&self) -> String {
        let rest = self.url.splitn(4, '/').nth(3).unwrap_or_default();
        let asked = rest.split('#').next().unwrap_or_default();
        format!("/{}", probe::encoded(asked))
    }

    pub fn ask(&self, window: &str) -> Result<Answer<'_>, Refused> {
        let url = &self.url;
        let Place::Here(port) = self.place else {
            return Ok(Answer::Outside { url });
        };
        if web::is_own_port(port) {
            return Err(Refused::OwnPort);
        }
        Ok(match probe::ask(port, &self.target(), window) {
            Found::Shows => Answer::Shows {
                url,
                sandbox: SANDBOX,
            },
            Found::Silent => Answer::Silent { url },
            Found::Forbids => Answer::Forbids { url },
            Found::Leaves => Answer::Leaves { url },
        })
    }
}
