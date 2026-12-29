use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, mpsc::Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::checks::out_of_reach;
use crate::core::Programs;
use crate::desk::{ADDRESS_FILE, Action, View};
use crate::fleet::{Client, Status};
use crate::home::Home;
use crate::paths::{on_store, start_command};
use crate::terminal_window;
use crate::web::{self, Hub, Limits, Refusal};

const LOOK_AGAIN: Duration = Duration::from_secs(5);
const TURN_FILE: &str = "first.lock";
const TAKE_OVER_WITHIN: Duration = Duration::from_millis(500);
const WAKE_AGAIN: Duration = Duration::from_millis(500);
const TIME_TO_FOLLOW: Duration = Duration::from_secs(5);
const SIGN_IN: &str = "claude auth login";
const PARTS_A_TERMINAL_RUNS: [&str; 3] = ["system", "sign-in", "vega"];
const PARTS_THAT_COME_FIRST: [&str; 4] = ["system", "fleet", "tools", "service"];

type Done = Sender<Result<(), Refusal>>;

enum Msg {
    Act(Action, Done),
    Said(Value),
    Ended(String),
    Woken(Woken),
    Stop,
}

enum Woken {
    Answers(String),
    NeedsSetup,
    Failed(String),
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
    plans: String,
    signing: Signing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Signing {
    #[default]
    No,
    Browser,
    Terminal,
}

struct First {
    fleet: Arc<Client>,
    task: String,
    home: Home,
    programs: Programs,
    msgs: Sender<Msg>,
    screen: Screen,
    agreed: BTreeSet<String>,
    busy: bool,
    part_failed: bool,
    stands_still: bool,
    wake_wait: Duration,
    sign_in: Option<Child>,
}

pub fn run(
    fleet: Client,
    task: &str,
    home: Home,
    programs: Programs,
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
            let runs = !web::is_first_screen(&url);
            if runs && !for_window {
                say_that_it_runs(task, fleet.config());
            }
            if runs || !for_window {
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
        programs,
        msgs: msgs.clone(),
        screen: Screen::default(),
        agreed: BTreeSet::new(),
        busy: false,
        part_failed: false,
        stands_still: false,
        wake_wait,
        sign_in: None,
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
    if first.screen.step == Step::Open && !for_window {
        say_that_it_runs(task, first.fleet.config());
    }
    Ok(String::new())
}

fn say_that_it_runs(task: &str, config: &Path) {
    eprintln!(
        "VEGA runs in Fleet as the Task {task}, also when you close this. To open it again, run `{}`.",
        start_command(task, config)
    );
}

fn refusal(why: &str) -> Refusal {
    Refusal {
        status: 409,
        why: why.to_owned(),
    }
}

impl Drop for First {
    fn drop(&mut self) {
        self.end_sign_in();
    }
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
        let asked = self.screen.part.as_ref().filter(|part| {
            let in_a_terminal = PARTS_A_TERMINAL_RUNS.iter();
            self.screen.step == Step::Person
                && in_a_terminal.clone().any(|name| is(part, "part", name))
        });
        let run = asked
            .and_then(|part| part["run"].as_str())
            .unwrap_or_default()
            .to_owned();
        match action {
            Action::SignIn {} if run == SIGN_IN => self.start_sign_in(),
            Action::Terminal {} if !run.is_empty() => self.open_terminal(&run),
            Action::Install {} if self.busy => Err(refusal("VEGA is already at it")),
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
            _ => Err(refusal("VEGA does not wait for this")),
        }
    }

    fn for_vega(&self) -> Vec<String> {
        let parts = self.screen.parts.iter();
        parts
            .filter(|part| is(part, "state", "missing") && is(part, "by", "vega"))
            .filter_map(|part| Some(part["part"].as_str()?.to_owned()))
            .collect()
    }

    fn start_sign_in(&mut self) -> Result<(), Refusal> {
        self.end_sign_in();
        let mut words = SIGN_IN.split(' ');
        let started = Command::new(words.next().unwrap_or_default())
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|why| refusal(&format!("Claude Code could not be started: {why}")))?;
        self.sign_in = Some(started);
        self.screen.signing = Signing::Browser;
        Ok(())
    }

    fn end_sign_in(&mut self) {
        if let Some(mut sign_in) = self.sign_in.take() {
            let _ = sign_in.kill();
            let _ = sign_in.wait();
        }
        self.screen.signing = Signing::No;
    }

    fn open_terminal(&mut self, command: &str) -> Result<(), Refusal> {
        terminal_window::run_in_one(command).map_err(|why| {
            refusal(&format!(
                "{why}. Please copy the command into a terminal of yours: {command}"
            ))
        })?;
        self.end_sign_in();
        if command == SIGN_IN {
            self.screen.signing = Signing::Terminal;
        }
        Ok(())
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
                if event["part"] == "vega" {
                    self.screen.plans = event["says"].as_str().unwrap_or_default().to_owned();
                }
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
                self.part_failed = true;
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
        if std::mem::take(&mut self.part_failed) {
            self.screen.step = Step::Failed;
            return;
        }
        let ended = |sign_in: &mut Child| !matches!(sign_in.try_wait(), Ok(None));
        if self.sign_in.as_mut().is_some_and(ended) {
            self.end_sign_in();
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
        let (programs, wait) = (self.programs.clone(), self.wake_wait);
        thread::spawn(move || {
            let woken = wake(&fleet, &task, &programs, &address, &own, wait);
            let _ = msgs.send(Msg::Woken(woken));
        });
    }

    fn woken(&mut self, woken: Woken) {
        self.busy = false;
        match woken {
            Woken::NeedsSetup => self.set_up(false),
            Woken::Answers(next) => {
                self.screen.step = Step::Open;
                self.screen.next = Some(next);
            }
            Woken::Failed(why) => self.fail(why),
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
    programs: &Programs,
    address: &Path,
    own: &str,
    wait: Duration,
) -> Woken {
    if !fleet.manager_held()
        && fleet.start_service().is_err()
        && let Err(why) = fleet.keep_reconciling()
    {
        return Woken::Failed(format!("Fleet could not be started: {why}"));
    }
    let deadline = Instant::now() + wait;
    loop {
        if !out_of_reach(fleet, programs).is_empty() {
            return Woken::NeedsSetup;
        }
        let asked = fleet.wake(task);
        let next = web::vega_that_answers(address).filter(|url| url != own);
        if let Some(next) = next {
            return Woken::Answers(next);
        }
        let status = status_of(fleet, task);
        if status.is_given_up() && status.never_talked() {
            return Woken::NeedsSetup;
        }
        if status.is_given_up() {
            return Woken::Failed(format!(
                "Fleet gave up on VEGA's session {task} after three tries, and has no command that starts it again. VEGA removes nothing of it. To begin a new one, remove the Task: {}",
                on_store(&format!("fleet delete task {task}"), fleet.config())
            ));
        }
        if Instant::now() >= deadline {
            return Woken::Failed(match asked {
                Err(why) => why.to_string(),
                Ok(()) if status.is_lost() => {
                    format!("VEGA's session {task} ended and did not come back.")
                }
                Ok(()) => "Fleet woke VEGA, and VEGA did not open its conversation.".to_owned(),
            });
        }
        thread::sleep(WAKE_AGAIN);
    }
}

fn status_of(fleet: &Client, task: &str) -> Status {
    let tasks = fleet.tasks().unwrap_or_default();
    let own = tasks.into_iter().find(|one| one.name() == task);
    own.map(|one| one.status).unwrap_or_default()
}
