use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::home::write_private;

const FILE: &str = "address";
const USUAL_PORT: u16 = 8745;
const TAKES: &str = "address takes `off`, or where a proxy shows the page, without a path, such as https://vega.example.net:8445";
const AFTER_A_START: &str =
    "It counts once VEGA starts again: `fleet restart` with the name of its Task.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Address {
    pub origin: String,
    pub port: u16,
}

impl Address {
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

pub fn set(home: &Path, words: &[String], port: Option<u16>) -> Result<String, String> {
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
        origin: as_a_browser_writes_it(value).ok_or(TAKES)?,
        port: port.unwrap_or(USUAL_PORT),
    };
    let raw = serde_json::to_vec(&address).map_err(|why| why.to_string())?;
    write_private(&file, &raw).map_err(|why| why.to_string())?;
    Ok(format!(
        "VEGA's page opens at {} too, for a proxy that passes it on to http://127.0.0.1:{}. Whoever reaches that address can steer your agents. {AFTER_A_START}",
        address.origin, address.port
    ))
}
