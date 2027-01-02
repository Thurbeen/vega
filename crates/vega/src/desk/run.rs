use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::terminal::{Terminal, note};
use super::{Config, Desk, Effect, Msg, Signal, raw, reader};
use crate::address::Address;
use crate::clean;
use crate::fleet::{Client, OPENED_LABEL, Role};
use crate::follow::{self, Reader};
use crate::home::{Home, Queue};
use crate::inbox::{self, Inbox};
use crate::pages::Outside;
use crate::paths;
use crate::settings;
use crate::sign_in::{Seen, SignInWatch, Signing};
use crate::web::{self, Hub, Limits};
use crate::{core, pages};

const SIGNALS_KEPT: usize = 256;
const TICK: Duration = Duration::from_millis(500);
const PORTS_FREE_WITHIN: Duration = Duration::from_secs(5);
const SIGNAL_FILE: &str = "FLEET_SIGNAL_FILE";
pub const ADDRESS_FILE: &str = "window-url";

#[derive(Debug)]
struct Line {
    _inbox: Option<Inbox>,
    signals: Sender<(Signal, String, Option<u64>)>,
    backlog: Arc<AtomicUsize>,
}

#[derive(Debug)]
struct Link {
    home: PathBuf,
    queue: Queue,
    env: Vec<(String, OsString)>,
    wanted: AtomicBool,
    line: Mutex<Option<Line>>,
}

#[derive(Debug, Clone)]
pub struct Runner {
    fleet: Arc<Client>,
    msgs: Sender<Msg>,
    link: Option<Arc<Link>>,
    sign_in: SignInWatch,
    cleaning: Option<Sender<clean::Order>>,
}

impl Runner {
    pub fn new(fleet: Arc<Client>, msgs: Sender<Msg>) -> Self {
        Self {
            fleet,
            msgs,
            link: None,
            sign_in: SignInWatch::default(),
            cleaning: None,
        }
    }

    pub fn listening(mut self, home: &Home, env: Vec<(String, OsString)>) -> Self {
        self.link = Some(Arc::new(Link {
            home: home.dir.clone(),
            queue: home.queue(),
            env,
            wanted: AtomicBool::new(false),
            line: Mutex::new(None),
        }));
        self
    }

    pub fn close(&self) {
        self.sign_in.end();
        if let Some(link) = &self.link {
            link.line
                .lock()
                .unwrap_or_else(|held| held.into_inner())
                .take();
        }
    }

    fn listen(&self, link: &Link) -> Option<Line> {
        let msgs = self.msgs.clone();
        let queue = link.queue.clone();
        let opened = Inbox::open(&link.home, move |text| {
            let arrived = queue.arrive(&text);
            let kept = arrived.is_ok();
            if let Ok(arrived) = arrived {
                let _ = msgs.send(Msg::FleetMessage(arrived));
            }
            kept
        });
        let taken = matches!(opened, Err(inbox::Error::Taken));
        let inbox = opened
            .map_err(|why| drop(self.msgs.send(Msg::Trouble(why.to_string()))))
            .ok();
        if taken {
            return None;
        }
        let (signals, queued) = mpsc::channel::<(Signal, String, Option<u64>)>();
        let backlog = Arc::new(AtomicUsize::new(0));
        let (waiting, msgs) = (Arc::clone(&backlog), self.msgs.clone());
        let fleet = Arc::clone(&self.fleet);
        let mut env = link.env.clone();
        if let Some(inbox) = &inbox {
            env.push((inbox::ADDRESS.to_owned(), inbox.address().into()));
        }
        let started = thread::Builder::new().spawn(move || {
            for (state, payload, receipt) in queued {
                if state != Signal::Prompt {
                    waiting.fetch_sub(1, Ordering::Relaxed);
                    let _ = fleet.signal(state.name(), &payload, &env);
                    continue;
                }
                let told = fleet
                    .signal(state.name(), &payload, &env)
                    .or_else(|_| fleet.signal(state.name(), &payload, &env));
                let _ = msgs.send(match told {
                    Ok(()) => Msg::Told(receipt),
                    Err(why) => Msg::Untold(receipt, why.to_string()),
                });
            }
        });
        if let Err(why) = started {
            let _ = self.msgs.send(Msg::Trouble(format!(
                "Fleet cannot be told VEGA's state: {why}"
            )));
            return None;
        }
        Some(Line {
            _inbox: inbox,
            signals,
            backlog,
        })
    }

    fn signal(&self, state: Signal, session: &str, prompt: &str, receipt: Option<u64>) {
        let nobody = || {
            if state == Signal::Prompt {
                let _ = self.msgs.send(Msg::Told(receipt));
            }
        };
        let Some(link) = &self.link else {
            return nobody();
        };
        let mut line = link.line.lock().unwrap_or_else(|held| held.into_inner());
        if line.is_none() && link.wanted.swap(false, Ordering::Relaxed) {
            *line = self.listen(link);
        }
        let Some(line) = line.as_ref() else {
            return;
        };
        let mut payload = serde_json::Map::new();
        for (field, value) in [("session_id", session), ("prompt", prompt)] {
            if !value.is_empty() {
                payload.insert(field.to_owned(), value.into());
            }
        }
        let payload = serde_json::Value::Object(payload).to_string();
        if state == Signal::Prompt {
            let _ = line.signals.send((state, payload, receipt));
        } else if line.backlog.load(Ordering::Relaxed) < SIGNALS_KEPT {
            line.backlog.fetch_add(1, Ordering::Relaxed);
            let _ = line.signals.send((state, payload, None));
        }
    }

    pub fn perform(&self, effect: Effect) {
        match effect {
            Effect::StartAgent { name, options } => self.start_agent(&name, options),
            Effect::Send {
                plan,
                task,
                outgoing,
                done,
            } => {
                let (fleet, msgs) = (Arc::clone(&self.fleet), self.msgs.clone());
                thread::spawn(move || {
                    let answers = format!("--answers={}", outgoing.question);
                    let sent = fleet.send(&task, &[&answers], &outgoing.text);
                    let error = sent.err().map(|why| why.to_string());
                    let _ = msgs.send(Msg::Sent { plan, error, done });
                });
            }
            Effect::Signal {
                state,
                session,
                prompt,
                receipt,
            } => self.signal(state, &session, &prompt, receipt),
            Effect::Declare { task, fact } => {
                let (fleet, msgs) = (Arc::clone(&self.fleet), self.msgs.clone());
                thread::spawn(move || {
                    if let Err(why) = fleet.declare(&task, &fact) {
                        let _ = msgs.send(Msg::Trouble(why.to_string()));
                    }
                });
            }
            Effect::Opened(looks) => {
                let (fleet, msgs) = (Arc::clone(&self.fleet), self.msgs.clone());
                thread::spawn(move || {
                    let label = |(task, look): &(String, String)| {
                        fleet.label(task, OPENED_LABEL, look).err()
                    };
                    let failed: Vec<_> = looks.iter().filter_map(label).collect();
                    if let Some(why) = failed.first() {
                        let _ = msgs.send(Msg::Trouble(format!(
                            "Fleet did not keep what you opened: {why}"
                        )));
                    }
                });
            }
            Effect::FollowSignIn { claude } => {
                let msgs = self.msgs.clone();
                self.sign_in.follow(claude, move |seen| {
                    let _ = msgs.send(match seen {
                        Seen::SignedIn => Msg::SignedIn,
                        Seen::Failed => Msg::Signing(Signing::Failed),
                    });
                });
            }
            Effect::SignIn { how, claude, done } => {
                let opened = self.sign_in.open(how, &claude);
                if opened.is_ok() {
                    let _ = self.msgs.send(Msg::Signing(how));
                }
                drop(done.send(opened.map_err(super::conflict)));
            }
            Effect::ReadCleaned => {
                let (fleet, msgs) = (self.fleet.beside_the_others(), self.msgs.clone());
                thread::spawn(move || drop(msgs.send(Msg::Cleaning(clean::cleaning(&fleet)))));
            }
            Effect::Settings { vega, home, change } => {
                let (fleet, msgs) = (self.fleet.beside_the_others(), self.msgs.clone());
                thread::spawn(move || {
                    let changed = change.map(|(setting, value, done)| {
                        (done, settings::set(&fleet, &vega, setting, &value))
                    });
                    let _ = msgs.send(Msg::Settings(settings::read(&fleet, &vega, &home)));
                    if let Some((done, changed)) = changed {
                        drop(done.send(changed.map_err(super::conflict)));
                    }
                });
            }
            Effect::Order(order) => {
                if let Some(cleaning) = &self.cleaning {
                    let _ = cleaning.send(order);
                }
            }
            Effect::EndSignIn => self.sign_in.end(),
            Effect::StartReader { id, options } => self.start_reader(id, options),
            Effect::Settle(unsettled) => {
                let msgs = self.msgs.clone();
                thread::spawn(move || drop(msgs.send(unsettled.settle())));
            }
            Effect::EndReader(agent) => drop(thread::spawn(move || drop(agent))),
            Effect::Comment { comment, key, done } => {
                let (fleet, msgs) = (Arc::clone(&self.fleet), self.msgs.clone());
                thread::spawn(move || {
                    let sent = fleet.comment(&comment.task, &comment.flags(), &comment.text);
                    let sent = sent.map_err(|why| why.to_string());
                    let _ = msgs.send(Msg::Commented { key, sent, done });
                });
            }
            Effect::Run { task, errand, done } => {
                let (fleet, msgs) = (Arc::clone(&self.fleet), self.msgs.clone());
                thread::spawn(move || {
                    let ended = errand.run(&fleet, &task);
                    let _ = msgs.send(Msg::Ran {
                        task,
                        errand,
                        ended,
                        done,
                    });
                });
            }
            Effect::Reply(done, answer) => drop(done.send(answer)),
            Effect::OwnScreen { .. } => {
                let why = Err("this needs a terminal".to_owned());
                let _ = self.msgs.send(Msg::Returned(why));
            }
            Effect::Quit => {}
        }
    }

    fn start_reader(&self, id: u64, options: core::Options) {
        let msgs = self.msgs.clone();
        thread::spawn(move || {
            let (agent, events) = match reader::start(options) {
                Ok(started) => started,
                Err(why) => return drop(msgs.send(Msg::ReaderFailed(id, why.to_string()))),
            };
            if msgs.send(Msg::ReaderStarted(id, agent)).is_err() {
                return;
            }
            for event in events {
                if msgs.send(Msg::Reader(id, event)).is_err() {
                    return;
                }
            }
        });
    }

    fn start_agent(&self, name: &str, options: core::Options) {
        let (agent, events) = match core::start(name, options) {
            Ok(started) => started,
            Err(why) => {
                let _ = self.msgs.send(Msg::AgentFailed(why.to_string()));
                return;
            }
        };
        if let Some(link) = &self.link {
            link.wanted.store(true, Ordering::Relaxed);
        }
        if self.msgs.send(Msg::AgentStarted(agent)).is_err() {
            return;
        }
        let msgs = self.msgs.clone();
        thread::spawn(move || {
            for event in events {
                if msgs.send(Msg::Agent(event)).is_err() {
                    return;
                }
            }
        });
    }
}

fn own_screen(terminal: &Terminal, options: &core::Options, inbox: &Receiver<Msg>) -> raw::Visited {
    let visited = terminal.lend(|| raw::visit(&mut core::own_screen(options), inbox));
    let Some(visited) = visited else {
        return raw::Visited {
            ended: Err("this VEGA has no terminal to show it in".to_owned()),
            kept: Vec::new(),
        };
    };
    note("Back from Claude's own screen.");
    visited
}

fn stays_away(what: &str, port: u16, why: &web::Error) -> String {
    let reason = match why {
        web::Error::Listen(why) if why.kind() == ErrorKind::AddrInUse => {
            format!("another program holds port {port}. Free the port, then restart VEGA.")
        }
        _ => format!("port {port} cannot be used. {why}"),
    };
    format!("{what} not open on your other devices: {reason}")
}

pub fn serve(config: Config) -> Result<String, String> {
    let plain = |why: &dyn std::fmt::Display| why.to_string();
    let (msgs, inbox) = mpsc::channel();
    let mut runner = Runner::new(Arc::clone(&config.fleet), msgs.clone());
    let signals = std::env::var_os(SIGNAL_FILE).filter(|file| !file.is_empty());
    if config.role == Role::Task
        && let Some(file) = signals
    {
        runner = runner.listening(&config.home, vec![(SIGNAL_FILE.to_owned(), file)]);
    }
    let hub = Arc::new(Hub::default());
    let acts = msgs.clone();
    let act: web::Act = Box::new(move |action, done| drop(acts.send(Msg::Act(action, done))));
    let mut window =
        web::open_window(Arc::clone(&hub), act, Limits::default()).map_err(|why| plain(&why))?;
    let kept = config.home.pages();
    let pages = pages::serve(kept.clone(), &window.origin(), Limits::default())
        .map(Arc::new)
        .map_err(|why| plain(&why))?;
    let store = pages::Store::new(kept);
    store.sweep();
    window.show_pages_of(Arc::clone(&pages));
    match config.home.files() {
        Ok(files) => window.keep_files_in(files),
        Err(why) => note(&format!("Files cannot be added to a message: {why}")),
    }
    let mut away = String::new();
    match Address::kept(&config.home.dir) {
        Ok(None) => {}
        Ok(Some(address)) => {
            let made = address.pages_apart().unwrap_or_else(|why| {
                note(&format!("Pages of workers do not open: {why}"));
                None
            });
            let place = address.window;
            let until = Instant::now() + PORTS_FREE_WITHIN;
            let outside = made.and_then(|made| {
                let port = made.port;
                Outside::open(Arc::clone(&pages), made, &place.origin, until)
                    .map_err(|why| {
                        away = stays_away("Pages of workers do", port, &why);
                        note(&away);
                    })
                    .ok()
            });
            let port = place.port;
            if let Err(why) = window.open_at(place, outside, until) {
                away = stays_away("VEGA does", port, &why);
                note(&away);
            }
        }
        Err(why) => note(&format!(
            "The outside address cannot be read, so it is off. Set it again with `vega set address`: {why}"
        )),
    }
    let reader = Reader {
        client: Arc::clone(&config.fleet),
        parent: config.parent.clone(),
        store,
        pages,
    };
    let boards = msgs.clone();
    let _following = follow::follow(reader, move |loaded| {
        boards.send(Msg::Board(loaded)).is_ok()
    })
    .map_err(|why| plain(&why))?;
    let asks = msgs.clone();
    runner.cleaning = Some(clean::keep_cleaning(
        Arc::new(config.fleet.beside_the_others()),
        config.parent.clone(),
        config.home.dir.clone(),
        pages::Store::new(config.home.pages()),
        move |found| drop(asks.send(Msg::Removals(found))),
    ));
    let stops = msgs.clone();
    ctrlc::set_handler(move || drop(stops.send(Msg::Stop))).map_err(|why| plain(&why))?;
    let address = config.home.dir.join(ADDRESS_FILE);
    let open = paths::start_command(&config.parent, config.fleet.config());
    let mut desk = Desk::new(config);
    desk.away = away;
    let mut effects = VecDeque::from(desk.start());
    hub.show(desk.view());
    window
        .publish(&address)
        .map_err(|why| format!("VEGA's address could not be written: {why}"))?;
    let terminal = Terminal::open(msgs.clone());
    note("VEGA runs here. Its window shows the conversation; closing the window stops nothing.");
    note(&format!(
        "To open it, run `{open}` in a terminal: it prints an address for your browser."
    ));
    let mut watched = false;
    loop {
        let was_watched = std::mem::replace(&mut watched, hub.is_watched());
        if was_watched && !watched {
            effects.extend(desk.update(Msg::Unwatched));
        }
        hub.show(desk.view());
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::Quit => {
                    runner.close();
                    return Ok("VEGA stands down. Your workers keep running in Fleet.".to_owned());
                }
                Effect::OwnScreen { .. } if desk.quitting() => {}
                Effect::OwnScreen { mut agent, options } => {
                    for effect in effects.drain(..) {
                        runner.perform(effect);
                    }
                    agent.close();
                    let visited = own_screen(&terminal, &options, &inbox);
                    let stopped = visited.kept.iter().any(|msg| matches!(msg, Msg::Stop));
                    if !stopped {
                        effects.extend(desk.update(Msg::Returned(visited.ended)));
                    }
                    for msg in visited.kept {
                        effects.extend(desk.update(msg));
                    }
                    hub.show(desk.view());
                }
                effect => runner.perform(effect),
            }
        }
        let msg = match inbox.recv_timeout(TICK) {
            Ok(msg) => msg,
            Err(RecvTimeoutError::Timeout) => Msg::Tick,
            Err(RecvTimeoutError::Disconnected) => Msg::Stop,
        };
        effects.extend(desk.update(msg));
        while let Ok(more) = inbox.try_recv() {
            effects.extend(desk.update(more));
        }
    }
}
