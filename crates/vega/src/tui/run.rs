use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event, KeyEventKind, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::terminal::{
    Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use crossterm::{cursor, execute};
use ratatui::Terminal;

use super::{
    Config, Effect, Loaded, Model, Msg, Programs, Signal, TICK, Wire, attach, checks, own_screen,
    picture, viewer,
};
use crate::fleet::{Board, Client};
use crate::home::{Home, Queue};
use crate::inbox::{self, Inbox};
use crate::plan::Outgoing;
use crate::{core, first_light, paths, web};

const SIGNALS_KEPT: usize = 256;
const READ_SLICE: Duration = Duration::from_millis(50);
const LEND_WAIT: Duration = Duration::from_secs(1);
const SIGNAL_FILE: &str = "FLEET_SIGNAL_FILE";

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
    parent: String,
    in_task: Option<String>,
    msgs: Sender<Msg>,
    pictures: Arc<picture::Decoder>,
    link: Option<Arc<Link>>,
}

impl Runner {
    pub fn new(fleet: Arc<Client>, parent: &str, in_task: Option<&str>, msgs: Sender<Msg>) -> Self {
        Self {
            fleet,
            parent: parent.to_owned(),
            in_task: in_task.map(str::to_owned),
            pictures: Arc::new(picture::Decoder::new(msgs.clone())),
            msgs,
            link: None,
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
            .map_err(|why| self.msgs.send(Msg::Trouble(why.to_string())))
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
            Effect::LoadBoard => self.load_board(),
            Effect::FindRole => self.find_role(),
            Effect::StartAgent { name, options } => self.start_agent(&name, options),
            Effect::Bell => {
                let mut err = io::stderr();
                let _ = err.write_all(b"\x07");
                let _ = err.flush();
            }
            Effect::RunChecks { guessed, programs } => self.off(move |this| {
                let found = checks::look(&this.fleet, &this.parent, guessed, &programs);
                Some(Msg::Checks(found))
            }),
            Effect::Fix {
                gap,
                guessed,
                harness,
                programs,
            } => self.off(move |this| {
                let done =
                    checks::fix(&this.fleet, &this.parent, gap, guessed, &harness, &programs);
                Some(Msg::Fixed(done))
            }),
            Effect::FirstTask { again, pace } => self.off(move |this| {
                let done = first_light::run(&this.fleet, &this.parent, pace, first_light::WAITS);
                let quiet = again && matches!(done, Err(first_light::Error::RealStore));
                let done = if quiet { Ok(()) } else { done };
                Some(Msg::FirstTask(done.map_err(|why| why.to_string())))
            }),
            Effect::OpenPlan(ask) => self
                .off(move |this| Some(Msg::Plan(Box::new(viewer::read_plan(&this.fleet, &ask))))),
            Effect::Send { task, sends } => {
                self.off(move |this| Some(send_all(&this.fleet, &task, &sends)));
            }
            Effect::StartPage {
                review,
                mark,
                image_dir,
                url_file,
            } => self.off(move |_| {
                let mut page = web::start(review.clone(), &mark, image_dir.as_deref())
                    .map_err(|why| why.to_string());
                if let Ok(page) = &mut page {
                    page.publish(&url_file);
                }
                Some(Msg::Page { review, page })
            }),
            Effect::OpenBrowser(url) => self.off(move |_| Some(Msg::Browser(open_browser(&url)))),
            Effect::ClosePage(mut page) => {
                page.withdraw();
                self.off(move |_| {
                    drop(page);
                    None
                });
            }
            Effect::ReadPicture { path, cols } => self.pictures.read(path, cols),
            Effect::Signal {
                state,
                session,
                prompt,
                receipt,
            } => self.signal(state, &session, &prompt, receipt),
            Effect::Attach => self.off(|this| {
                let argv = this.fleet.attach(&this.parent);
                Some(Msg::Attached(argv.map_err(|why| why.to_string())))
            }),
            Effect::OwnScreen { .. } => {
                let _ = self
                    .msgs
                    .send(Msg::Returned(Err("this needs a terminal".to_owned())));
            }
            Effect::View(_) => {
                let _ = self
                    .msgs
                    .send(Msg::Viewed(Err("this needs a terminal".to_owned())));
            }
            Effect::Quit | Effect::Mouse(_) => {}
        }
    }

    fn off(&self, work: impl FnOnce(&Self) -> Option<Msg> + Send + 'static) {
        let this = self.clone();
        thread::spawn(move || {
            if let Some(msg) = work(&this) {
                let _ = this.msgs.send(msg);
            }
        });
    }

    fn load_board(&self) {
        let (fleet, parent, msgs) = (
            Arc::clone(&self.fleet),
            self.parent.clone(),
            self.msgs.clone(),
        );
        thread::spawn(move || {
            if fleet.fake() {
                let _ = fleet.reconcile();
            }
            let loaded = fleet
                .tasks()
                .map(|tasks| Loaded {
                    board: Board::build(&tasks, &parent),
                    tasks,
                })
                .map_err(|why| why.to_string());
            let _ = msgs.send(Msg::Board(loaded));
        });
    }

    fn find_role(&self) {
        let this = self.clone();
        thread::spawn(move || {
            let (role, note) = this.fleet.where_am_i(&this.parent, this.in_task.as_deref());
            let _ = this.msgs.send(Msg::Role(role, note));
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

fn send_all(fleet: &Client, task: &str, sends: &[Outgoing]) -> Msg {
    if sends.is_empty() {
        return Msg::Sent {
            count: 0,
            error: Some("nothing to send".to_owned()),
        };
    }
    for (count, send) in sends.iter().enumerate() {
        let flags: Vec<&str> = send.args.iter().map(String::as_str).collect();
        if let Err(why) = fleet.send(task, &flags, &send.text) {
            return Msg::Sent {
                count,
                error: Some(why.to_string()),
            };
        }
    }
    Msg::Sent {
        count: sends.len(),
        error: None,
    }
}

fn start(program: &Path, args: &[&str]) -> bool {
    let started = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}

fn open_browser(url: &str) -> bool {
    let on_path = Programs {
        on_path: true,
        ..Programs::default()
    };
    let hosted = std::fs::read_to_string("/proc/version")
        .is_ok_and(|version| version.to_lowercase().contains("microsoft"));
    if hosted && let Some(explorer) = on_path.find("explorer.exe") {
        start(&explorer, &[url]);
        return true;
    }
    if cfg!(target_os = "macos") {
        start(Path::new("open"), &[url])
    } else if cfg!(windows) {
        start(Path::new("rundll32"), &["url.dll,FileProtocolHandler", url])
    } else {
        start(Path::new("xdg-open"), &[url])
    }
}

#[derive(Debug)]
struct Screen;

impl Screen {
    fn enter(msgs: Sender<Msg>) -> io::Result<Self> {
        let screen = Self;
        take_terminal()?;
        let main = thread::current().id();
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            if thread::current().id() == main {
                restore();
                before(panic);
            } else {
                let _ = msgs.send(Msg::Stop(format!("a part of VEGA failed: {panic}")));
            }
        }));
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        restore();
    }
}

fn set_mouse(on: bool) {
    let _ = if on {
        execute!(io::stdout(), EnableMouseCapture)
    } else {
        execute!(io::stdout(), DisableMouseCapture)
    };
}

fn take_terminal() -> io::Result<()> {
    enable_raw_mode()?;
    take_screen()
}

#[cfg(unix)]
fn start_lines_at_the_left() {
    use rustix::termios::{OptionalActions, OutputModes, tcgetattr, tcsetattr};
    let stdin = io::stdin();
    if let Ok(mut modes) = tcgetattr(&stdin) {
        modes.output_modes |= OutputModes::OPOST | OutputModes::ONLCR;
        let _ = tcsetattr(&stdin, OptionalActions::Now, &modes);
    }
}

#[cfg(windows)]
fn start_lines_at_the_left() {}

fn retake_terminal() -> io::Result<()> {
    disable_raw_mode()?;
    take_terminal()
}

fn take_screen() -> io::Result<()> {
    execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)?;
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    let _ = execute!(io::stdout(), EnableFocusChange);
    let _ = execute!(
        io::stdout(),
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    );
    Ok(())
}

fn restore() {
    leave_screen();
    let _ = disable_raw_mode();
}

fn leave_screen() {
    set_mouse(false);
    let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    let _ = execute!(io::stdout(), DisableFocusChange);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    let _ = execute!(io::stdout(), LeaveAlternateScreen, cursor::Show);
}

#[derive(Debug, Default)]
struct Reading {
    paused: bool,
    parked: bool,
}

#[derive(Debug, Clone, Default)]
struct Keyboard(Arc<(Mutex<Reading>, Condvar)>);

impl Keyboard {
    fn state(&self) -> MutexGuard<'_, Reading> {
        self.0.0.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn wait<'a>(&self, state: MutexGuard<'a, Reading>) -> MutexGuard<'a, Reading> {
        let waited = self.0.1.wait_timeout(state, READ_SLICE);
        waited.unwrap_or_else(|held| held.into_inner()).0
    }

    fn park_while_paused(&self) {
        let mut state = self.state();
        while state.paused {
            state.parked = true;
            self.0.1.notify_all();
            state = self.wait(state);
        }
        state.parked = false;
    }

    fn lend(&self) {
        let deadline = Instant::now() + LEND_WAIT;
        let mut state = self.state();
        state.paused = true;
        while !state.parked && Instant::now() < deadline {
            state = self.wait(state);
        }
    }

    fn take_back(&self) {
        self.state().paused = false;
        self.0.1.notify_all();
    }

    fn read(&self) -> io::Result<Event> {
        loop {
            self.park_while_paused();
            if event::poll(READ_SLICE)? {
                return event::read();
            }
        }
    }
}

fn read_terminal(msgs: Sender<Msg>) -> Keyboard {
    let keyboard = Keyboard::default();
    let read_by = keyboard.clone();
    thread::spawn(move || {
        loop {
            let read = read_by.read();
            let at = Instant::now();
            let msg = match read {
                Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => Msg::Key(key),
                Ok(Event::Mouse(mouse)) => Msg::Mouse(mouse),
                Ok(Event::Paste(text)) => Msg::Paste(text),
                Ok(Event::Resize(w, h)) => Msg::Resize(w, h),
                Ok(Event::FocusGained) => Msg::Focus(true),
                Ok(Event::FocusLost) => Msg::Focus(false),
                Ok(_) => continue,
                Err(why) => {
                    let why = format!("the terminal could not be read: {why}");
                    let _ = msgs.send(Msg::Stop(why));
                    return;
                }
            };
            if msgs.send(Msg::At(at, Box::new(msg))).is_err() {
                return;
            }
        }
    });
    keyboard
}

fn tick(msgs: Sender<Msg>) {
    thread::spawn(move || {
        while msgs
            .send(Msg::At(Instant::now(), Box::new(Msg::Tick)))
            .is_ok()
        {
            thread::sleep(TICK);
        }
    });
}

fn stop_on_signal(msgs: Sender<Msg>) {
    let _ = ctrlc::set_handler(move || {
        let _ = msgs.send(Msg::Stop(String::new()));
    });
}

fn leave(model: &Model, runner: &Runner) -> io::Result<String> {
    runner.close();
    match model.fault() {
        Some(why) => Err(io::Error::other(why.to_owned())),
        None => Ok(model.farewell()),
    }
}

pub fn run(mut config: Config) -> io::Result<String> {
    if config.parent.is_empty() {
        config.parent = paths::DEFAULT_TASK.to_owned();
    }
    let (msgs, inbox) = mpsc::channel();
    let mut runner = Runner::new(
        Arc::clone(&config.fleet),
        &config.parent,
        config.in_task.as_deref(),
        msgs.clone(),
    );
    if let Some(file) = std::env::var_os(SIGNAL_FILE).filter(|file| !file.is_empty()) {
        runner = runner.listening(&config.home, vec![(SIGNAL_FILE.to_owned(), file)]);
    }
    let mut model = Model::new(config);
    let _screen = Screen::enter(msgs.clone())?;
    let mut terminal = Terminal::new(Wire::new(io::stdout()))?;
    let keyboard = read_terminal(msgs.clone());
    stop_on_signal(msgs.clone());
    tick(msgs.clone());
    let mut effects = VecDeque::from(model.init());
    loop {
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::Quit => return leave(&model, &runner),
                Effect::Mouse(on) => set_mouse(on),
                Effect::View(argv) => {
                    set_mouse(false);
                    let pumped = attach::view(&argv, &msgs, &inbox);
                    execute!(io::stdout(), Clear(ClearType::All), cursor::Hide)?;
                    terminal = Terminal::new(Wire::new(io::stdout()))?;
                    set_mouse(model.mouse());
                    effects.extend(model.update(Msg::Viewed(pumped.ended)));
                    for msg in pumped.kept {
                        effects.extend(model.update(msg));
                    }
                }
                Effect::OwnScreen { .. } if model.quitting => {}
                Effect::OwnScreen { mut agent, options } => {
                    agent.close();
                    keyboard.lend();
                    leave_screen();
                    start_lines_at_the_left();
                    let visited = own_screen::visit(&mut core::own_screen(&options), &inbox);
                    retake_terminal()?;
                    execute!(io::stdout(), Clear(ClearType::All), cursor::Hide)?;
                    terminal = Terminal::new(Wire::new(io::stdout()))?;
                    set_mouse(model.mouse());
                    keyboard.take_back();
                    let (w, h) = crossterm::terminal::size()?;
                    effects.extend(model.update(Msg::Resize(w, h)));
                    if !visited.kept.iter().any(|msg| matches!(msg, Msg::Stop(_))) {
                        effects.extend(model.update(Msg::Returned(visited.ended)));
                    }
                    for msg in visited.kept {
                        effects.extend(model.update(msg));
                    }
                }
                effect => runner.perform(effect),
            }
        }
        if model.dirty() {
            terminal.draw(|frame| model.draw(frame))?;
        }
        let Ok(msg) = inbox.recv() else {
            return leave(&model, &runner);
        };
        effects.extend(model.update(msg));
        while let Ok(more) = inbox.try_recv() {
            effects.extend(model.update(more));
        }
    }
}

pub fn open(argv: &[String]) -> io::Result<Result<(), String>> {
    let (msgs, inbox): (Sender<Msg>, Receiver<Msg>) = mpsc::channel();
    let screen = Screen::enter(msgs.clone())?;
    read_terminal(msgs.clone());
    stop_on_signal(msgs.clone());
    let pumped = attach::view(argv, &msgs, &inbox);
    drop(screen);
    Ok(pumped.ended)
}
