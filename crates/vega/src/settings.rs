use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;

use serde::Serialize;

use crate::address::Address;
use crate::desk::Done;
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
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub agent: Option<String>,
    pub agents: Vec<String>,
    pub plans: Option<String>,
    pub address: Option<String>,
    pub is_address_broken: bool,
    pub trouble: String,
}

#[derive(Debug)]
pub struct Change {
    pub setting: Setting,
    pub value: String,
    pub done: Done,
}

#[derive(Debug)]
pub enum Order {
    Read,
    Change(Change),
}

#[derive(Debug)]
pub struct Told {
    pub settings: Settings,
    pub answer: Option<(Done, Result<(), String>)>,
}

#[derive(Debug)]
pub struct Keeper {
    client: Client,
    vega: String,
    home: PathBuf,
    settings: Settings,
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

impl Keeper {
    pub fn new(client: Client, vega: String, home: PathBuf) -> Self {
        Self {
            client,
            vega,
            home,
            settings: Settings::default(),
        }
    }

    pub fn follow(mut self, tell: impl Fn(Told) + Send + 'static) -> Sender<Order> {
        let (orders, ordered) = mpsc::channel();
        thread::spawn(move || {
            for order in ordered {
                let answer = match order {
                    Order::Read => None,
                    Order::Change(Change {
                        setting,
                        value,
                        done,
                    }) => Some((done, self.set(setting, &value))),
                };
                let settings = if answer.is_some() {
                    self.read_own_task();
                    self.settings.clone()
                } else {
                    self.read()
                };
                tell(Told { settings, answer });
            }
        });
        orders
    }

    pub fn read(&mut self) -> Settings {
        let address = Address::kept(&self.home);
        self.settings.is_address_broken = address.is_err();
        self.settings.address = address.ok().flatten().map(|kept| kept.window.origin);
        self.read_own_task();
        if let Err(why) = self.read_agents() {
            self.settings.trouble = why;
        }
        self.settings.clone()
    }

    fn read_agents(&mut self) -> Result<(), String> {
        let agents = self.client.agents_for_workers();
        self.settings.agents = agents.map_err(|why| why.to_string())?;
        Ok(())
    }

    fn read_own_task(&mut self) {
        match self.client.tasks() {
            Ok(tasks) => {
                let own = tasks.iter().find(|task| task.name() == self.vega);
                self.settings.agent = own.map(agent_of);
                self.settings.plans = own.map(plans_of);
                self.settings.trouble.clear();
            }
            Err(why) => self.settings.trouble = why.to_string(),
        }
    }

    pub fn set(&mut self, setting: Setting, value: &str) -> Result<(), String> {
        match setting {
            Setting::Plans => {
                let words = ["plans.with".to_owned(), value.to_owned()];
                plans_with::set(&self.client, &self.vega, &words, None)?;
                self.settings.plans = Some(value.to_owned());
            }
            Setting::Agent => {
                if self.settings.agents.is_empty() {
                    self.read_agents()?;
                }
                if !self.settings.agents.iter().any(|agent| agent == value) {
                    return Err(format!("Fleet finds no agent {value} here for workers."));
                }
                let labelled = self.client.label(&self.vega, WORKERS, value);
                labelled.map_err(|why| why.to_string())?;
                self.settings.agent = Some(value.to_owned());
            }
        }
        Ok(())
    }
}
