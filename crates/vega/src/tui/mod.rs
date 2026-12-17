mod agent;
mod board;
mod input;
mod keys;
mod paint;
mod run;
mod splash;
mod view;
mod wire;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::KeyEvent;

use crate::core::{self, Agent};
use crate::fleet::{Board, Client, Role, Task};
use crate::home::Home;
use crate::text::clean_lines;

pub use run::{Runner, run};
pub use wire::Wire;

pub const PARENT: &str = "vega";
pub const GUARD: Duration = Duration::from_millis(400);
pub const TICK: Duration = Duration::from_millis(80);

#[derive(Debug)]
pub struct Config {
    pub home: Home,
    pub fleet: Arc<Client>,
    pub agent: String,
    pub model: String,
    pub parent: String,
    pub quiet: bool,
    pub still: bool,
    pub colour: bool,
    pub guard: Duration,
    pub in_task: Option<String>,
    pub resume: String,
    pub cwd: PathBuf,
    pub programs: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    You,
    Vega,
    Arriving,
    Note,
    Tool,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub who: Who,
    pub text: String,
    pub old: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub board: Board,
    pub tasks: Vec<Task>,
}

#[derive(Debug)]
pub enum Msg {
    Tick,
    At(Instant, Box<Msg>),
    Stop(String),
    Resize(u16, u16),
    Focus(bool),
    Key(KeyEvent),
    Paste(String),
    Board(Result<Loaded, String>),
    Role(Role, String),
    AgentStarted(Box<dyn Agent>),
    AgentFailed(String),
    Agent(core::Event),
    FleetMessage(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Idle,
    Prompt,
    Working,
    Blocked,
}

#[derive(Debug)]
pub enum Effect {
    LoadBoard,
    FindRole,
    StartAgent {
        name: String,
        options: core::Options,
    },
    Signal {
        state: Signal,
        session: String,
        prompt: String,
    },
    Bell,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub tool: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Splash,
    Main,
}

#[derive(Debug)]
pub struct Model {
    cfg: Config,
    tones: paint::Tones,
    w: usize,
    h: usize,
    screen: Screen,
    frame: u32,
    tasks: Vec<Task>,
    board: Board,
    loaded: bool,
    loading: bool,
    fleet_err: String,
    away: Vec<String>,
    splash_at: u32,
    first_run_put_off: bool,
    agent: Option<Box<dyn Agent>>,
    resumed: bool,
    heard: bool,
    busy: bool,
    mode: String,
    log: Vec<Entry>,
    input: input::Input,
    perms: VecDeque<Asked>,
    quiet_since: Instant,
    shown: Option<Instant>,
    allowing: Option<Instant>,
    hint: bool,
    down: bool,
    dirty: bool,
    fault: String,
    from_fleet: VecDeque<String>,
    pasted: String,
    hidden: bool,
    role: Option<Role>,
    role_note: String,
    side_focus: bool,
    side_idx: usize,
    scroll: usize,
    quitting: bool,
    out: Vec<Effect>,
}

impl Model {
    pub fn new(mut cfg: Config) -> Self {
        if cfg.parent.is_empty() {
            cfg.parent = PARENT.to_owned();
        }
        let log = cfg
            .home
            .transcript()
            .into_iter()
            .filter_map(|line| {
                let who = match line.who.as_str() {
                    "you" => Who::You,
                    "vega" => Who::Vega,
                    _ => return None,
                };
                Some(Entry {
                    who,
                    text: clean_lines(&line.text),
                    old: true,
                })
            })
            .collect();
        let screen = if cfg.quiet && cfg.home.state.setup_done {
            Screen::Main
        } else {
            Screen::Splash
        };
        Self {
            tones: paint::Tones { colour: cfg.colour },
            cfg,
            w: 100,
            h: 30,
            screen,
            frame: 0,
            tasks: Vec::new(),
            board: Board::default(),
            loaded: false,
            loading: false,
            fleet_err: String::new(),
            away: Vec::new(),
            splash_at: 0,
            first_run_put_off: false,
            agent: None,
            resumed: false,
            heard: false,
            busy: false,
            mode: String::new(),
            log,
            input: input::Input::default(),
            perms: VecDeque::new(),
            quiet_since: Instant::now(),
            shown: None,
            allowing: None,
            hint: false,
            down: false,
            dirty: true,
            fault: String::new(),
            from_fleet: VecDeque::new(),
            pasted: String::new(),
            hidden: false,
            role: None,
            role_note: String::new(),
            side_focus: false,
            side_idx: 0,
            scroll: 0,
            quitting: false,
            out: Vec::new(),
        }
    }

    pub fn init(&mut self) -> Vec<Effect> {
        if self.ready() {
            self.load_board();
            if self.screen == Screen::Main {
                self.start_agent();
            }
        }
        std::mem::take(&mut self.out)
    }

    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        self.update_at(msg, Instant::now())
    }

    pub fn update_at(&mut self, msg: Msg, now: Instant) -> Vec<Effect> {
        if !matches!(msg, Msg::Tick | Msg::At(..)) {
            self.dirty = true;
        }
        match msg {
            Msg::Tick => self.on_tick(now),
            Msg::At(at, msg) => return self.update_at(*msg, at),
            Msg::Stop(why) => {
                self.fault = why;
                self.quit();
            }
            Msg::Resize(w, h) => (self.w, self.h) = (usize::from(w), usize::from(h)),
            Msg::Focus(on) => self.hidden = !on,
            Msg::Key(key) => self.on_key(key, now),
            Msg::Paste(text) => self.on_paste(&text, now),
            Msg::Board(loaded) => {
                self.loading = false;
                self.on_board(loaded);
            }
            Msg::Role(role, note) => self.on_role(role, note),
            Msg::AgentStarted(agent) => self.agent = Some(agent),
            Msg::AgentFailed(why) => {
                self.say(Who::Error, &format!("The agent did not start: {why}"));
                self.agent_down();
            }
            Msg::Agent(event) => self.on_agent(event, now),
            Msg::FleetMessage(text) => self.on_fleet_message(&text),
        }
        std::mem::take(&mut self.out)
    }

    pub fn queue_fleet_message(&mut self, text: &str) -> Vec<Effect> {
        self.on_fleet_message(text);
        std::mem::take(&mut self.out)
    }

    pub fn farewell(&self) -> String {
        "✦ VEGA stands down. Your workers keep running in Fleet and nothing is lost. `vega` brings you back.".to_owned()
    }

    pub fn fault(&self) -> Option<&str> {
        Some(self.fault.as_str()).filter(|why| !why.is_empty())
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn log(&self) -> &[Entry] {
        &self.log
    }

    pub fn role(&self) -> Option<Role> {
        self.role
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn asked(&self) -> impl Iterator<Item = &Asked> {
        self.perms.iter()
    }

    pub fn home(&self) -> &Home {
        &self.cfg.home
    }

    fn ready(&self) -> bool {
        self.cfg.home.state.setup_done || self.first_run_put_off
    }

    fn on_tick(&mut self, now: Instant) {
        let before = self.screen;
        self.frame = self.frame.wrapping_add(1);
        if self.frame.is_multiple_of(25) && self.ready() {
            self.load_board();
        }
        if self.screen == Screen::Splash {
            self.splash_tick();
        }
        self.settle_allow(now);
        if self.moving() || self.screen != before {
            self.dirty = true;
        }
    }

    fn moving(&self) -> bool {
        if self.cfg.still {
            return false;
        }
        match self.screen {
            Screen::Splash => !self.cfg.quiet,
            Screen::Main => {
                !(self.cfg.quiet || self.hidden)
                    || self.busy && self.perms.is_empty()
                    || self.board.workers.iter().any(view::spins)
            }
        }
    }

    fn say(&mut self, who: Who, text: &str) {
        let said = Entry {
            who,
            text: clean_lines(text),
            old: false,
        };
        let arriving = self.log.last().is_some_and(|e| e.who == Who::Arriving);
        if arriving && who != Who::You {
            let at = self.log.len() - 1;
            self.log.insert(at, said);
        } else {
            self.log.push(said);
        }
        self.scroll = 0;
        self.dirty = true;
    }

    fn open_need(&mut self, index: usize) {
        let Some(need) = self.board.needs.get(index) else {
            return;
        };
        if need.kind != "question" {
            let text = format!("{}: {}", need.task, need.text);
            self.say(Who::Note, &text);
            return;
        }
        let text = format!(
            "The plan viewer comes in a later part of this build, so {}'s question cannot be opened here yet.",
            need.task
        );
        self.say(Who::Note, &text);
    }

    fn open_real(&mut self) {
        if self.role == Some(Role::Task) {
            self.say(Who::Note, "This already is the real VEGA.");
            return;
        }
        self.say(
            Who::Note,
            "Opening the real VEGA from this window comes in a later part of this build.",
        );
    }

    fn begin_first_run(&mut self) {
        self.first_run_put_off = true;
        self.say(
            Who::Note,
            "The first run, with its checks, your choices and a first Task, comes in a later part of this build. Nothing was set up: VEGA goes on with the store and the home it finds.",
        );
        self.screen = Screen::Main;
        self.load_board();
        self.start_agent();
    }

    fn quit(&mut self) {
        self.quitting = true;
        if let Some(agent) = &mut self.agent {
            agent.close();
        }
        self.cfg.home.unlock();
        self.remember();
        let _ = self.cfg.home.save();
        self.out.push(Effect::Quit);
    }
}
