use serde::Serialize;

use super::probe::{self, Found};
use super::serve::SANDBOX;
use crate::fleet::{Decl, Task, is_link};
use crate::web;

pub const LIVE: &str = "live";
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
    port: u16,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "found", rename_all = "lowercase")]
pub enum Answer<'a> {
    Shows { url: &'a str, sandbox: &'static str },
    Silent { url: &'a str },
    Forbids { url: &'a str },
    Leaves { url: &'a str },
}

impl Interface {
    pub fn at(url: &str) -> Option<Self> {
        let rest = url.strip_prefix("http://").filter(|_| is_link(url))?;
        let (authority, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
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
            port,
        })
    }

    pub fn of(task: &Task, artifact: &Decl) -> Option<Self> {
        let mut views = artifact.renders.iter();
        let live = views.find(|view| view.renderer == LIVE)?;
        Self::at(&live.url).filter(|_| !task.runs_elsewhere())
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
        if web::is_own_port(self.port) {
            return Err(Refused::OwnPort);
        }
        let url = &self.url;
        Ok(match probe::ask(self.port, &self.target(), window) {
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
