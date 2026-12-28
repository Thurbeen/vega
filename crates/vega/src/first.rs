use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, mpsc::Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::desk::{ADDRESS_FILE, Action, View};
use crate::fleet::Client;
use crate::home::Home;
use crate::web::{self, Hub, Limits, Refusal};

const LOOK_AGAIN: Duration = Duration::from_secs(5);
const TURN_FILE: &str = "first.lock";
const TAKE_OVER_WITHIN: Duration = Duration::from_millis(500);
const WAKE_AGAIN: Duration = Duration::from_millis(500);
const TIME_TO_FOLLOW: Duration = Duration::from_secs(5);
const PARTS_THAT_COME_FIRST: [&str; 3] = ["system", "fleet", "tools"];

type Done = Sender<Result<(), Refusal>>;

enum Msg {
    Act(Action, Done),
    Said(Value),
    Ended(String),
    Woken(Result<String, String>),
    Stop,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    #[default]
    Starting,
    Ask,
    Working,
    Person,
    Failed,
    Open,
}

#[derive(Debug, Clone, Default, Serialize)]
struct Screen {
    step: Step,
    parts: Vec<Value>,
    doing: Option<Value>,
    part: Option<Value>,
    why: String,
    next: Option<String>,
}

struct First {
    fleet: Arc<Client>,
    task: String,
    home: Home,
    msgs: Sender<Msg>,
    screen: Screen,
    agreed: BTreeSet<String>,
    busy: bool,
    stands_still: bool,
    wake_wait: Duration,
}

pub fn run(
    fleet: Client,
    task: &str,
    home: Home,
    for_window: bool,
    wake_wait: Duration,
) -> Result<String, String> {
    let address = home.dir.join(ADDRESS_FILE);
    let (msgs, inbox) = mpsc::channel();
    if for_window {
        let msgs = msgs.clone();
        thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            let _ = msgs.send(Msg::Stop);
        });
    }
    std::fs::create_dir_all(&home.dir).map_err(|why| why.to_string())?;
    let turn = File::create(home.dir.join(TURN_FILE)).map_err(|why| why.to_string())?;
    let mut told = false;
    loop {
        if let Some(url) = web::address_that_answers(&address) {
            if !for_window || !web::is_first_screen(&url) {
                return Ok(url);
            }
        } else {
            match turn.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if told => {}
                Err(TryLockError::WouldBlock) => {
                    told = true;
                    eprintln!("vega: another vega start is at work; this one waits for it");
                }
                Err(TryLockError::Error(why)) => {
                    return Err(format!("{} could not be locked: {why}", home.dir.display()));
                }
            }
        }
        if inbox.recv_timeout(TAKE_OVER_WITHIN).is_ok() {
            return Ok(String::new());
        }
    }
    let hub = Arc::new(Hub::default());
    let acts = msgs.clone();
    let act: web::Act = Box::new(move |action, done| drop(acts.send(Msg::Act(action, done))));
    let mut first = First {
        fleet: Arc::new(fleet),
        task: task.to_owned(),
        home,
        msgs: msgs.clone(),
        screen: Screen::default(),
        agreed: BTreeSet::new(),
        busy: false,
        stands_still: false,
        wake_wait,
    };
    hub.show(first.view());
    let mut window = web::open_window(Arc::clone(&hub), act, Limits::default())
        .map_err(|why| why.to_string())?;
    window
        .publish(&address)
        .map_err(|why| format!("the first screen's address could not be written: {why}"))?;
    println!("{}", window.url());
    ctrlc::set_handler(move || drop(msgs.send(Msg::Stop))).map_err(|why| why.to_string())?;
    if first.has_its_task() {
        first.wake(&window.url());
    } else {
        first.set_up(false);
    }
    first.follow(&inbox, &hub, &window.url());
    Ok(String::new())
}

fn is(part: &Value, field: &str, value: &str) -> bool {
    part[field] == value
}

impl First {
    fn view(&self) -> View {
        View {
            rest: json!({"setup": self.screen, "task": self.task}),
            ..View::default()
        }
    }

    fn has_its_task(&self) -> bool {
        self.fleet
            .tasks()
            .is_ok_and(|tasks| tasks.iter().any(|task| task.name() == self.task))
    }

    fn follow(&mut self, inbox: &Receiver<Msg>, hub: &Hub, own: &str) {
        loop {
            hub.show(self.view());
            if self.screen.step == Step::Open {
                thread::sleep(TIME_TO_FOLLOW);
                return;
            }
            match inbox.recv_timeout(LOOK_AGAIN) {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Msg::Act(action, done)) => drop(done.send(self.act(&action))),
                Ok(Msg::Said(event)) => self.hear(event),
                Ok(Msg::Ended(why)) => self.decide(why, own),
                Ok(Msg::Woken(woken)) => self.woken(woken),
                Err(RecvTimeoutError::Timeout) => {
                    if self.screen.step == Step::Person && !self.busy {
                        self.set_up(false);
                    }
                }
            }
        }
    }

    fn act(&mut self, action: &Action) -> Result<(), Refusal> {
        if self.busy {
            return Err(Refusal {
                status: 409,
                why: "VEGA is already at it".to_owned(),
            });
        }
        match action {
            Action::Install {} => {
                if self.screen.step == Step::Ask {
                    self.agreed.extend(self.for_vega());
                    self.set_up(true);
                } else {
                    self.set_up(false);
                    self.screen.step = Step::Starting;
                }
                Ok(())
            }
            _ => Err(Refusal {
                status: 409,
                why: "VEGA is not set up yet".to_owned(),
            }),
        }
    }

    fn for_vega(&self) -> Vec<String> {
        let parts = self.screen.parts.iter();
        parts
            .filter(|part| is(part, "state", "missing") && is(part, "by", "vega"))
            .filter_map(|part| Some(part["part"].as_str()?.to_owned()))
            .collect()
    }

    fn set_up(&mut self, fix: bool) {
        self.busy = true;
        self.stands_still = fix;
        self.screen.why.clear();
        if fix {
            self.screen.step = Step::Working;
            self.screen.part = None;
        }
        let (task, msgs) = (self.task.clone(), self.msgs.clone());
        let only = fix.then(|| self.agreed.iter().cloned().collect::<Vec<_>>().join(","));
        thread::spawn(move || {
            let ended = tell_events(&task, only.as_deref(), &msgs).unwrap_or_else(|why| why);
            let _ = msgs.send(Msg::Ended(ended));
        });
    }

    fn hear(&mut self, event: Value) {
        let named = self
            .screen
            .parts
            .iter()
            .find(|part| part["part"] == event["part"])
            .cloned();
        match event["event"].as_str() {
            Some("parts") => {
                self.screen.parts = event["parts"].as_array().cloned().unwrap_or_default();
            }
            Some("doing") => {
                self.stands_still = false;
                self.screen.doing = named;
            }
            Some("done") => {
                self.screen.doing = None;
                let done = self
                    .screen
                    .parts
                    .iter_mut()
                    .find(|part| part["part"] == event["part"]);
                if let Some(part) = done {
                    part["state"] = "ok".into();
                }
            }
            Some("failed") if named.as_ref().is_some_and(|part| part["needed"] == true) => {
                self.screen.doing = None;
                self.screen.step = Step::Failed;
                self.screen.part = named;
                self.screen.why = event["why"].as_str().unwrap_or_default().to_owned();
            }
            Some("failed") => self.screen.doing = None,
            _ => {}
        }
    }

    fn decide(&mut self, why: String, own: &str) {
        self.busy = false;
        self.screen.doing = None;
        if self.screen.step == Step::Failed {
            return;
        }
        if self.screen.parts.is_empty() {
            return self.fail(why);
        }
        let missing: Vec<&Value> = self
            .screen
            .parts
            .iter()
            .filter(|part| is(part, "state", "missing") && part["needed"] == true)
            .collect();
        let of_the_person = |part: &&&Value| is(part, "by", "you");
        let first = missing.iter().filter(of_the_person).find(|part| {
            PARTS_THAT_COME_FIRST
                .iter()
                .any(|name| is(part, "part", name))
        });
        let all_agreed = missing
            .iter()
            .filter(|part| is(part, "by", "vega"))
            .all(|part| {
                part["part"]
                    .as_str()
                    .is_some_and(|part| self.agreed.contains(part))
            });
        let for_vega = missing.iter().any(|part| is(part, "by", "vega"));
        if missing.is_empty() {
            self.wake(own);
        } else if for_vega && !all_agreed {
            self.screen.step = Step::Ask;
        } else if for_vega && first.is_none() && self.stands_still {
            self.fail(why);
        } else if for_vega && first.is_none() {
            self.set_up(true);
        } else {
            let next = first.or_else(|| missing.iter().find(of_the_person));
            self.screen.part = next.map(|part| (*part).clone());
            self.screen.step = Step::Person;
        }
    }

    fn fail(&mut self, why: String) {
        self.screen.step = Step::Failed;
        self.screen.part = None;
        self.screen.why = why;
    }

    fn wake(&mut self, own: &str) {
        self.busy = true;
        self.screen.step = Step::Starting;
        let (fleet, task, msgs) = (
            Arc::clone(&self.fleet),
            self.task.clone(),
            self.msgs.clone(),
        );
        let (address, own) = (self.home.dir.join(ADDRESS_FILE), own.to_owned());
        let wait = self.wake_wait;
        thread::spawn(move || {
            let _ = msgs.send(Msg::Woken(wake(&fleet, &task, &address, &own, wait)));
        });
    }

    fn woken(&mut self, woken: Result<String, String>) {
        self.busy = false;
        match woken {
            Ok(next) => {
                self.screen.step = Step::Open;
                self.screen.next = Some(next);
            }
            Err(why) => self.fail(why),
        }
    }
}

fn tell_events(task: &str, only: Option<&str>, msgs: &Sender<Msg>) -> Result<String, String> {
    let program = std::env::current_exe().map_err(|why| why.to_string())?;
    let mut child = Command::new(program)
        .args(["setup", "--json", "--task", task])
        .args(only.into_iter().flat_map(|only| ["--yes", "--only", only]))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| format!("VEGA's setup could not be started: {why}"))?;
    for line in child
        .stdout
        .take()
        .into_iter()
        .flat_map(|out| BufReader::new(out).lines())
        .map_while(Result::ok)
    {
        if let Ok(event) = serde_json::from_str(&line) {
            let _ = msgs.send(Msg::Said(event));
        }
    }
    let mut why = String::new();
    if let Some(mut words) = child.stderr.take() {
        let _ = words.read_to_string(&mut why);
    }
    let _ = child.wait();
    Ok(why.trim().to_owned())
}

fn wake(
    fleet: &Client,
    task: &str,
    address: &Path,
    own: &str,
    wait: Duration,
) -> Result<String, String> {
    if !fleet.manager_held() && fleet.start_service().is_err() {
        fleet
            .keep_reconciling()
            .map_err(|why| format!("Fleet could not be started: {why}"))?;
    }
    let deadline = Instant::now() + wait;
    loop {
        let asked = fleet.wake(task);
        let next = web::address_that_answers(address)
            .filter(|url| url != own && !web::is_first_screen(url));
        if let Some(next) = next {
            return Ok(next);
        }
        if Instant::now() >= deadline {
            return Err(asked.err().map_or_else(
                || "Fleet woke VEGA, and VEGA did not open its conversation.".to_owned(),
                |why| why.to_string(),
            ));
        }
        thread::sleep(WAKE_AGAIN);
    }
}
