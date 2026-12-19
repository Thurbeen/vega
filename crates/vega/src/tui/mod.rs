mod agent;
mod ask;
mod attach;
mod blocks;
mod board;
mod checks;
mod first_run;
mod first_view;
mod input;
mod keys;
mod mouse;
mod paint;
mod picture;
mod run;
mod select;
mod splash;
mod view;
mod viewer;
mod viewer_view;
mod wire;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{KeyEvent, MouseEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::core::{self, Agent};
use crate::fleet::{Board, Client, Role, Task};
use crate::home::{Home, Waiting};
use crate::plan::{Outgoing, Review};
use crate::text::{clean, clean_lines};
use crate::{paths, web};

pub use attach::{LEAVE_NAME, Pumped, Remote, encode, encode_mouse, paint, pump};
pub use checks::{Check, Found, Gap, Programs, SCRATCH_STORE};
pub use picture::Rows;
pub use run::{Runner, open, osc52, run};
pub use viewer::{Opened, PlanAsk};
pub use wire::Wire;

pub const GUARD: Duration = Duration::from_millis(400);
pub const TICK: Duration = Duration::from_millis(80);
pub const PACE: Duration = Duration::from_secs(1);
const INPUT_ROWS: usize = 5;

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
    pub on_path: bool,
    pub guessed: bool,
    pub pace: Duration,
    pub pictures: bool,
    pub browser: bool,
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
    Mouse(MouseEvent),
    Paste(String),
    Board(Result<Loaded, String>),
    Role(Role, String),
    AgentStarted(Box<dyn Agent>),
    Told(Option<u64>),
    Untold(Option<u64>, String),
    AgentFailed(String),
    Agent(core::Event),
    FleetMessage(Waiting),
    Trouble(String),
    Attached(Result<Vec<String>, String>),
    Viewed(Result<(), String>),
    Remote(u64, Remote),
    Checks(Found),
    Fixed(Result<(), String>),
    FirstTask(Result<(), String>),
    Plan(Box<Opened>),
    Sent {
        count: usize,
        error: Option<String>,
    },
    Page {
        review: Review,
        page: Result<web::Server, String>,
    },
    Browser(bool),
    Picture {
        path: PathBuf,
        cols: usize,
        rows: Option<Rows>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Idle,
    Prompt,
    Working,
    Blocked,
}

impl Signal {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Prompt => "prompt",
            Self::Working => "working",
            Self::Blocked => "blocked",
        }
    }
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
        receipt: Option<u64>,
    },
    Attach,
    View(Vec<String>),
    Bell,
    RunChecks {
        guessed: bool,
        programs: Programs,
    },
    Fix {
        gap: Gap,
        guessed: bool,
        harness: String,
    },
    FirstTask {
        again: bool,
        pace: Duration,
    },
    OpenPlan(Box<PlanAsk>),
    Send {
        task: String,
        sends: Vec<Outgoing>,
    },
    StartPage {
        review: Review,
        mark: String,
        image_dir: Option<PathBuf>,
        url_file: PathBuf,
    },
    OpenBrowser(String),
    ClosePage(web::Server),
    ReadPicture {
        path: PathBuf,
        cols: usize,
    },
    Mouse(bool),
    Copy(String),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub tool: String,
    pub detail: String,
    pub form: Option<ask::Form>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Splash,
    Setup,
    Main,
    Plan,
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
    fresh: bool,
    first_playing: bool,
    setup: first_run::Setup,
    viewer: Option<viewer::Viewer>,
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
    from_fleet: VecDeque<Waiting>,
    reading: Option<Waiting>,
    retold: u8,
    refused: u8,
    held_until: Option<Instant>,
    opening: bool,
    hidden: bool,
    role: Option<Role>,
    role_note: String,
    side_focus: bool,
    side_idx: usize,
    scroll: usize,
    said_len: usize,
    said_at: usize,
    zones: Vec<mouse::Zone>,
    pointer: Option<(usize, usize)>,
    hover: Option<mouse::Zone>,
    selection: Option<select::Selection>,
    copied: Option<usize>,
    drawn: Buffer,
    help: bool,
    quitting: bool,
    out: Vec<Effect>,
}

impl Model {
    pub fn new(mut cfg: Config) -> Self {
        if cfg.parent.is_empty() {
            cfg.parent = paths::DEFAULT_TASK.to_owned();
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
        let setup = first_run::Setup::new(cfg.home.state.setup_step);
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
            fresh: false,
            first_playing: false,
            setup,
            viewer: None,
            agent: None,
            resumed: false,
            heard: false,
            busy: false,
            mode: String::new(),
            log,
            input: input::Input::new("❯ ", "Tell VEGA what you need", 16_000).growing(INPUT_ROWS),
            perms: VecDeque::new(),
            quiet_since: Instant::now(),
            shown: None,
            allowing: None,
            hint: false,
            down: false,
            dirty: true,
            fault: String::new(),
            from_fleet: VecDeque::new(),
            reading: None,
            retold: 0,
            refused: 0,
            held_until: None,
            opening: false,
            hidden: false,
            role: None,
            role_note: String::new(),
            side_focus: false,
            side_idx: 0,
            scroll: 0,
            said_len: 0,
            said_at: 0,
            zones: Vec::new(),
            pointer: None,
            hover: None,
            selection: None,
            copied: None,
            drawn: Buffer::empty(Rect::default()),
            help: false,
            quitting: false,
            out: Vec::new(),
        }
    }

    pub fn init(&mut self) -> Vec<Effect> {
        if self.cfg.home.profile.mouse {
            self.out.push(Effect::Mouse(true));
        }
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
        if !matches!(msg, Msg::Tick | Msg::At(..) | Msg::Mouse(..)) {
            self.dirty = true;
        }
        match msg {
            Msg::Tick => self.on_tick(now),
            Msg::At(at, msg) => return self.update_at(*msg, at),
            Msg::Stop(why) => {
                self.fault = why;
                self.quit();
            }
            Msg::Resize(w, h) => self.on_resize(w, h),
            Msg::Focus(on) => self.hidden = !on,
            Msg::Key(key) => {
                (self.copied, self.selection) = (None, None);
                self.on_key(key, now);
            }
            Msg::Mouse(event) => self.on_mouse(event, now),
            Msg::Paste(text) => self.on_paste(&text, now),
            Msg::Board(loaded) => {
                self.loading = false;
                self.on_board(loaded);
            }
            Msg::Role(role, note) => self.on_role(role, note),
            Msg::AgentStarted(agent) => {
                self.agent = Some(agent);
                self.held_until = None;
                self.pump();
            }
            Msg::Told(receipt) => self.on_told(receipt),
            Msg::Untold(receipt, why) => self.on_untold(receipt, &why),
            Msg::AgentFailed(why) => {
                self.say(Who::Error, &format!("The agent did not start: {why}"));
                self.agent_down();
            }
            Msg::Agent(event) => self.on_agent(event, now),
            Msg::FleetMessage(arrived) => self.on_fleet_message(arrived),
            Msg::Trouble(why) => self.say(Who::Error, &why),
            Msg::Attached(argv) => self.on_attached(argv),
            Msg::Viewed(ended) => self.on_viewed(ended),
            Msg::Remote(..) => {}
            Msg::Checks(found) => self.on_checks(found),
            Msg::Fixed(done) => self.on_fixed(done),
            Msg::FirstTask(done) => {
                if let Err(why) = done {
                    self.say(Who::Error, &format!("The first Task stopped: {why}"));
                }
            }
            Msg::Plan(opened) => self.on_plan(*opened),
            Msg::Sent { count, error } => self.on_sent(count, error),
            Msg::Page { review, page } => self.on_page(&review, page),
            Msg::Browser(opened) => self.on_browser(opened),
            Msg::Picture { path, cols, rows } => self.on_picture(path, cols, rows),
        }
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

    pub fn mouse(&self) -> bool {
        self.cfg.home.profile.mouse
    }

    pub fn home(&self) -> &Home {
        &self.cfg.home
    }

    pub fn sending(&self) -> bool {
        self.viewer.as_ref().is_some_and(viewer::Viewer::sending)
    }

    pub fn review(&self) -> Option<crate::plan::State> {
        self.viewer.as_ref().map(viewer::Viewer::state)
    }

    pub fn page_url(&self) -> Option<String> {
        self.viewer.as_ref().and_then(viewer::Viewer::page_url)
    }

    pub fn found(&self) -> Option<&Found> {
        self.setup.found()
    }

    fn ready(&self) -> bool {
        self.cfg.home.state.setup_done
    }

    fn on_tick(&mut self, now: Instant) {
        let before = self.screen;
        self.frame = self.frame.wrapping_add(1);
        if self.frame.is_multiple_of(25) && self.ready() {
            self.load_board();
        }
        match self.screen {
            Screen::Splash => self.splash_tick(),
            Screen::Plan => self.plan_tick(now),
            Screen::Setup => self.setup_tick(now),
            Screen::Main => {}
        }
        self.settle_allow(now);
        self.retry_when_due(now);
        if self.moving() || self.screen != before {
            self.dirty = true;
        }
    }

    fn moving(&self) -> bool {
        if matches!(self.screen, Screen::Plan | Screen::Setup) {
            return true;
        }
        if self.cfg.still {
            return false;
        }
        match self.screen {
            Screen::Plan | Screen::Setup => true,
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
        if who == Who::You {
            self.scroll = 0;
        }
        self.dirty = true;
    }

    fn open_real(&mut self) {
        if self.role == Some(Role::Task) {
            self.say(Who::Note, "This already is the real VEGA.");
            return;
        }
        if self.opening {
            return;
        }
        self.opening = true;
        let text =
            format!("Opening the real VEGA. {LEAVE_NAME} comes back here and leaves it running.");
        self.say(Who::Note, &text);
        self.out.push(Effect::Attach);
    }

    fn on_attached(&mut self, argv: Result<Vec<String>, String>) {
        match argv {
            Ok(argv) => self.out.push(Effect::View(argv)),
            Err(why) => {
                self.opening = false;
                let text = format!(
                    "The real VEGA could not be opened from here. Fleet says: {}",
                    clean(&why)
                );
                self.say(Who::Note, &text);
            }
        }
    }

    fn on_viewed(&mut self, ended: Result<(), String>) {
        self.opening = false;
        let text = match ended {
            Ok(()) => "Back in the reading window. VEGA keeps running.".to_owned(),
            Err(why) => format!("The window on the real VEGA closed: {}", clean(&why)),
        };
        self.say(Who::Note, &text);
    }

    fn quit(&mut self) {
        self.quitting = true;
        if let Some(agent) = &mut self.agent {
            agent.close();
        }
        self.close_review();
        self.cfg.home.unlock();
        self.remember();
        let _ = self.cfg.home.save();
        self.out.push(Effect::Quit);
    }
}
