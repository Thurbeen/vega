use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Instant;

use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange,
    Event, KeyEventKind,
};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use crossterm::{cursor, execute};
use ratatui::Terminal;

use super::{
    Config, Effect, Loaded, Model, Msg, PARENT, Programs, TICK, Wire, checks, picture, viewer,
};
use crate::fleet::{Board, Client};
use crate::plan::Outgoing;
use crate::{core, first_light, web};

#[derive(Debug, Clone)]
pub struct Runner {
    fleet: Arc<Client>,
    parent: String,
    in_task: Option<String>,
    msgs: Sender<Msg>,
    pictures: Arc<picture::Decoder>,
}

impl Runner {
    pub fn new(fleet: Arc<Client>, parent: &str, in_task: Option<&str>, msgs: Sender<Msg>) -> Self {
        Self {
            fleet,
            parent: parent.to_owned(),
            in_task: in_task.map(str::to_owned),
            pictures: Arc::new(picture::Decoder::new(msgs.clone())),
            msgs,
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
            } => self.off(move |this| {
                let done = checks::fix(&this.fleet, &this.parent, gap, guessed, &harness);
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
            Effect::Signal { .. } | Effect::Quit => {}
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
        enable_raw_mode()?;
        let screen = Self;
        execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)?;
        let _ = execute!(io::stdout(), EnableBracketedPaste);
        let _ = execute!(io::stdout(), EnableFocusChange);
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

fn restore() {
    let _ = execute!(io::stdout(), DisableFocusChange);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    let _ = execute!(io::stdout(), LeaveAlternateScreen, cursor::Show);
    let _ = disable_raw_mode();
}

fn read_terminal(msgs: Sender<Msg>) {
    thread::spawn(move || {
        loop {
            let read = event::read();
            let at = Instant::now();
            let msg = match read {
                Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => Msg::Key(key),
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

fn leave(model: &Model) -> io::Result<String> {
    match model.fault() {
        Some(why) => Err(io::Error::other(why.to_owned())),
        None => Ok(model.farewell()),
    }
}

pub fn run(mut config: Config) -> io::Result<String> {
    if config.parent.is_empty() {
        config.parent = PARENT.to_owned();
    }
    let (msgs, inbox) = mpsc::channel();
    let runner = Runner::new(
        Arc::clone(&config.fleet),
        &config.parent,
        config.in_task.as_deref(),
        msgs.clone(),
    );
    let mut model = Model::new(config);
    let _screen = Screen::enter(msgs.clone())?;
    let mut terminal = Terminal::new(Wire::new(io::stdout()))?;
    read_terminal(msgs.clone());
    stop_on_signal(msgs.clone());
    tick(msgs);
    let mut effects = model.init();
    loop {
        for effect in effects.drain(..) {
            if matches!(effect, Effect::Quit) {
                return leave(&model);
            }
            runner.perform(effect);
        }
        if model.dirty() {
            terminal.draw(|frame| model.draw(frame))?;
        }
        let Ok(msg) = inbox.recv() else {
            return leave(&model);
        };
        effects = model.update(msg);
        while let Ok(more) = inbox.try_recv() {
            effects.extend(model.update(more));
        }
    }
}
