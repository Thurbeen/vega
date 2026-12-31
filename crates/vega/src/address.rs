use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::home::write_private;

const FILE: &str = "address";
const USUAL_PORT: u16 = 8745;
const USUAL_PAGES_PORT: u16 = 8746;
const PAGES_TAKES: &str = "--pages takes a second address for what workers made, with another name or port than the first, such as https://vega.example.net:8446, and both must be https; --pages-port names its own local port";
const TAKES: &str = "address takes `off`, or where a proxy shows the page, without a path, such as https://vega.example.net:8445";
const AFTER_A_START: &str =
    "It counts once VEGA starts again: `fleet restart` with the name of its Task.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Place {
    pub origin: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Address {
    #[serde(flatten)]
    pub window: Place,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<Place>,
}

#[derive(Debug, Default)]
pub struct Ports {
    pub window: Option<u16>,
    pub pages_at: Option<String>,
    pub pages: Option<u16>,
}

impl Address {
    pub fn pages_apart(&self) -> Result<Option<Place>, &'static str> {
        let Self { window, pages } = self;
        let Some(pages) = pages else {
            return Ok(None);
        };
        let are_safe = [window, pages].map(|place| place.origin.starts_with("https://"));
        let is_apart = pages.origin != window.origin && pages.port != window.port;
        if is_apart && are_safe == [true, true] {
            Ok(Some(pages.clone()))
        } else {
            Err(PAGES_TAKES)
        }
    }

    pub fn kept(home: &Path) -> io::Result<Option<Self>> {
        match fs::read(home.join(FILE)) {
            Ok(raw) => Ok(Some(serde_json::from_slice(&raw)?)),
            Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(why) => Err(why),
        }
    }
}

fn as_a_browser_writes_it(address: &str) -> Option<String> {
    let address = address.strip_suffix('/').unwrap_or(address).to_lowercase();
    let (scheme, host) = address.split_once("://")?;
    let usual = match scheme {
        "https" => "443",
        "http" => "80",
        _ => return None,
    };
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, Some(port.parse::<u16>().ok()?.to_string())),
        None => (host, None),
    };
    let is_name = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
    if name.is_empty() || !name.chars().all(is_name) {
        return None;
    }
    Some(match port.filter(|port| port != usual) {
        Some(port) => format!("{scheme}://{name}:{port}"),
        None => format!("{scheme}://{name}"),
    })
}

fn place_of_pages(ports: &Ports) -> Result<Option<Place>, String> {
    let Some(at) = &ports.pages_at else {
        return match ports.pages {
            Some(_) => Err(PAGES_TAKES.to_owned()),
            None => Ok(None),
        };
    };
    Ok(Some(Place {
        origin: as_a_browser_writes_it(at).ok_or(PAGES_TAKES)?,
        port: ports.pages.unwrap_or(USUAL_PAGES_PORT),
    }))
}

pub fn set(home: &Path, words: &[String], ports: &Ports) -> Result<String, String> {
    let [value] = words else {
        return Err(TAKES.to_owned());
    };
    let file = home.join(FILE);
    if value == "off" {
        return match fs::remove_file(&file) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why.to_string()),
            _ => Ok(format!("The outside address is off. {AFTER_A_START}")),
        };
    }
    let address = Address {
        window: Place {
            origin: as_a_browser_writes_it(value).ok_or(TAKES)?,
            port: ports.window.unwrap_or(USUAL_PORT),
        },
        pages: place_of_pages(ports)?,
    };
    let made = address.pages_apart()?.map_or(String::new(), |pages| {
        format!(
            " What workers made shows at {}, passed on to http://127.0.0.1:{}.",
            pages.origin, pages.port
        )
    });
    let said = format!(
        "VEGA's page opens at {} too, for a proxy that passes it on to http://127.0.0.1:{}.{made} Whoever reaches that address can steer your agents. {AFTER_A_START}",
        address.window.origin, address.window.port
    );
    let raw = serde_json::to_vec(&address).map_err(|why| why.to_string())?;
    write_private(&file, &raw).map_err(|why| why.to_string())?;
    Ok(said)
}
