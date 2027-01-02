use std::path::Path;

use serde::Serialize;

use crate::address::Address;
use crate::fleet::{Client, Task};
use crate::plans_with;

const WORKERS: &str = "vega.fleet.dev/workers-with";
const WORKERS_AT_INSTALL: &str = "VEGA_WORKER_HARNESS";
const USUAL_PLANS: &str = "thurstack";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Agent,
    Plans,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Settings {
    pub agent: Option<String>,
    pub agents: Vec<String>,
    pub plans: Option<String>,
    pub address: Option<String>,
}

fn agent_of(own: &Task) -> String {
    let chosen = own.metadata.labels.get(WORKERS);
    let at_install = own.spec.env.get(WORKERS_AT_INSTALL);
    chosen
        .map(String::as_str)
        .filter(|agent| !agent.is_empty())
        .or_else(|| at_install?.as_str())
        .unwrap_or(&own.spec.harness)
        .to_owned()
}

fn plans_of(own: &Task) -> String {
    let chosen = own.metadata.labels.get(plans_with::LABEL);
    chosen
        .filter(|plans| !plans.is_empty())
        .map_or_else(|| USUAL_PLANS.to_owned(), Clone::clone)
}

pub fn read(client: &Client, vega: &str, home: &Path) -> Settings {
    let tasks = client.tasks().unwrap_or_default();
    let own = tasks.iter().find(|task| task.name() == vega);
    let address = Address::kept(home).ok().flatten();
    Settings {
        agent: own.map(agent_of),
        agents: client.agents_for_workers().unwrap_or_default(),
        plans: own.map(plans_of),
        address: address.map(|address| address.window.origin),
    }
}

pub fn set(client: &Client, vega: &str, setting: Setting, value: &str) -> Result<(), String> {
    match setting {
        Setting::Plans => {
            let words = ["plans.with".to_owned(), value.to_owned()];
            plans_with::set(client, vega, &words, None).map(drop)
        }
        Setting::Agent => {
            let agents = client.agents_for_workers().map_err(|why| why.to_string())?;
            if !agents.iter().any(|agent| agent == value) {
                return Err(format!("Fleet finds no agent {value} here for workers."));
            }
            client
                .label(vega, WORKERS, value)
                .map_err(|why| why.to_string())
        }
    }
}
