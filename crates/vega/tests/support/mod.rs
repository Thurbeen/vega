#![allow(dead_code)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ratatui::{Terminal, TerminalOptions, Viewport};
use serde_json::json;
use vega::fleet::{Board, Client, Role, Task};
use vega::home::Home;
use vega::tui::{Config, Effect, Loaded, Model, Msg, Runner, Wire};

pub const PATIENCE: Duration = Duration::from_secs(90);
pub const PACE: Duration = Duration::from_millis(20);
pub const REAL_STORE: &str = "version = 1\n[data]\ndir = \"data\"\n";

pub fn fleet_bin() -> OsString {
    std::env::var_os("FLEET_BIN")
        .expect("Set FLEET_BIN to a Fleet v3 binary; integration is required")
}

pub fn test_agent() -> PathBuf {
    env!("CARGO_BIN_EXE_vega-test-agent").into()
}

pub const ADAPTER: &str = "claude-agent-acp";

pub fn stand_in_named(dir: &std::path::Path, name: &str) -> PathBuf {
    let copy = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if !copy.exists() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(test_agent(), &copy).expect("the stand-in is linked");
        #[cfg(not(unix))]
        fs::copy(test_agent(), &copy).expect("the stand-in is copied");
    }
    copy
}

pub fn scripted_claude(programs: &mut BTreeMap<String, PathBuf>) {
    for name in ["claude", ADAPTER] {
        programs.insert(name.to_owned(), test_agent());
    }
}

pub struct Desk {
    pub dir: tempfile::TempDir,
    pub client: Arc<Client>,
    pub runner: Runner,
    pub inbox: Receiver<Msg>,
}

pub fn empty_desk(bin: Option<OsString>) -> Desk {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("fleet").join("fleet.toml");
    let client = Arc::new(Client::new(&path, bin).expect("a client"));
    let (msgs, inbox) = mpsc::channel();
    let runner = Runner::new(Arc::clone(&client), "vega", None, msgs);
    Desk {
        dir,
        client,
        runner,
        inbox,
    }
}

pub fn desk_on(config: &str, bin: Option<OsString>) -> Desk {
    let desk = empty_desk(bin);
    let path = desk.client.config();
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
    fs::write(path, config).expect("the config is written");
    desk
}

pub fn bare_desk() -> Desk {
    desk_on(
        vega::tui::SCRATCH_STORE,
        Some("no-such-fleet-program".into()),
    )
}

pub fn desk() -> Desk {
    let desk = desk_on(vega::tui::SCRATCH_STORE, Some(fleet_bin()));
    desk.client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": {"name": "vega"},
            "spec": {"harness": "claude", "brief": "You are VEGA (scratch store of a test).", "workspace": [], "dispatch": true}}))
        .expect("the Task vega is applied");
    desk.client.reconcile().expect("the store reconciles");
    desk
}

impl Desk {
    pub fn home(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn config(&self, name: &str) -> Config {
        Config {
            home: Home::open(&self.home(name)).expect("a home"),
            fleet: Arc::clone(&self.client),
            agent: String::new(),
            model: String::new(),
            parent: "vega".to_owned(),
            quiet: true,
            still: true,
            colour: true,
            guard: Duration::ZERO,
            in_task: None,
            resume: String::new(),
            cwd: self.dir.path().to_owned(),
            programs: BTreeMap::new(),
            on_path: false,
            guessed: false,
            pace: PACE,
            pictures: false,
            browser: false,
        }
    }

    pub fn model(&self, change: impl FnOnce(&mut Config)) -> Model {
        let mut config = self.config("home");
        config.home.profile.name = "Tester".to_owned();
        config.home.profile.agent = "stand-in".to_owned();
        config.home.state.setup_done = true;
        change(&mut config);
        let mut model = Model::new(config);
        model.update(Msg::Resize(120, 34));
        model
    }

    pub fn newcomer(&self, change: impl FnOnce(&mut Config)) -> Model {
        let mut config = self.config("home");
        change(&mut config);
        let mut model = Model::new(config);
        model.update(Msg::Resize(120, 34));
        model
    }

    pub fn refresh(&self, model: &mut Model) -> Vec<Effect> {
        self.runner.perform(Effect::LoadBoard);
        loop {
            let arrived = self.inbox.recv_timeout(PATIENCE).expect("Fleet answers");
            let board = matches!(arrived, Msg::Board(_));
            assert!(!matches!(arrived, Msg::Board(Err(_))), "{arrived:?}");
            let effects = model.update(arrived);
            if board {
                return effects;
            }
            self.perform(effects);
        }
    }

    pub fn perform(&self, effects: Vec<Effect>) {
        for effect in effects {
            self.runner.perform(effect);
        }
    }

    pub fn work(&self, model: &mut Model, effects: Vec<Effect>, done: impl Fn(&Model) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        self.perform(effects);
        while !done(model) {
            let left = deadline.saturating_duration_since(Instant::now());
            let msg = self
                .inbox
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("nothing more arrived; the log is {:?}", model.log()));
            let effects = model.update(msg);
            self.perform(effects);
        }
    }

    pub fn answer(&self, model: &mut Model, effects: Vec<Effect>) -> Vec<Effect> {
        assert!(!effects.is_empty(), "nothing was asked of the runner");
        self.perform(effects);
        let msg = self.inbox.recv_timeout(PATIENCE).expect("an answer");
        model.update(msg)
    }

    pub fn open_plan(&self, model: &mut Model) {
        let effects = model.update(alt('n'));
        assert!(
            matches!(effects[..], [Effect::OpenPlan(_)]),
            "alt+n asks for the plan: {effects:?}"
        );
        self.work(model, effects, |model| model.review().is_some());
    }
}

pub fn key(code: KeyCode) -> Msg {
    Msg::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

pub fn enter() -> Msg {
    key(KeyCode::Enter)
}

pub fn letter(c: char) -> Msg {
    key(KeyCode::Char(c))
}

pub fn alt(c: char) -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::ALT))
}

pub fn ctrl(c: char) -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

pub fn write(model: &mut Model, text: &str) {
    for c in text.chars() {
        let effects = model.update(letter(c));
        assert!(effects.is_empty(), "typing {c:?} did {effects:?}");
    }
}

pub fn draw(model: &mut Model, w: u16, h: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("a terminal");
    terminal.draw(|frame| model.draw(frame)).expect("a frame");
    terminal.backend().buffer().clone()
}

pub fn draw_at(model: &mut Model, w: u16, h: u16, at: Instant) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("a terminal");
    terminal
        .draw(|frame| model.draw_at(frame, at))
        .expect("a frame");
    terminal.backend().buffer().clone()
}

pub fn show_at(model: &mut Model, at: Instant) -> String {
    flat(&draw_at(model, 120, 34, at))
}

pub fn deliberate(model: &mut Model, msg: Msg) -> Vec<Effect> {
    draw(model, 120, 34);
    let mut effects = model.update(msg);
    effects.extend(model.update(Msg::Tick));
    effects
}

pub fn in_scratch(model: &mut Model) {
    model.update(Msg::Role(Role::Scratch, String::new()));
    assert_eq!(model.role(), Some(Role::Scratch));
}

pub fn rows(buffer: &Buffer) -> Vec<String> {
    buffer
        .content()
        .chunks(usize::from(buffer.area.width))
        .map(|row| {
            let line: String = row.iter().map(ratatui::buffer::Cell::symbol).collect();
            line.trim_end().to_owned()
        })
        .collect()
}

pub fn flat(buffer: &Buffer) -> String {
    rows(buffer)
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn show(model: &mut Model, w: u16, h: u16) -> String {
    flat(&draw(model, w, h))
}

pub fn worker(name: &str, more: serde_json::Value) -> Task {
    let mut task = json!({"metadata": {"name": name, "labels": {"gateway.fleet.dev/parent": "vega"}},
        "spec": {"dispatch": true}, "status": {"sessionState": "Busy"}});
    for (field, value) in more.as_object().into_iter().flatten() {
        task["status"][field] = value.clone();
    }
    serde_json::from_value(task).expect("a Task")
}

pub fn board_of(tasks: Vec<Task>) -> Msg {
    Msg::Board(Ok(Loaded {
        board: Board::build(&tasks, "vega"),
        tasks,
    }))
}

pub fn allowed(buffer: &Buffer) -> usize {
    let plain = [
        Color::Reset,
        Color::Cyan,
        Color::Yellow,
        Color::Red,
        Color::Green,
    ];
    let attributes = Modifier::BOLD | Modifier::DIM | Modifier::REVERSED;
    let mut drawn = 0;
    for cell in buffer.content() {
        assert!(plain.contains(&cell.fg), "a fixed colour: {cell:?}");
        assert_eq!(cell.bg, Color::Reset, "a background: {cell:?}");
        assert!(attributes.contains(cell.modifier), "an attribute: {cell:?}");
        if cell.fg != Color::Reset || !cell.modifier.is_empty() {
            drawn += 1;
        }
    }
    drawn
}

pub fn harmless(buffer: &Buffer) {
    for cell in buffer.content() {
        let shown = cell.symbol();
        assert!(
            !shown.chars().any(|c| c.is_control()
                || matches!(
                    c,
                    '\u{202e}' | '\u{200b}' | '\u{9b}' | '\u{2066}' | '\u{feff}'
                )),
            "a cell holds {shown:?}"
        );
    }
}

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, raw: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("the wire").extend_from_slice(raw);
        Ok(raw.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn on_the_wire(model: &mut Model) -> String {
    let sink = Sink::default();
    let options = TerminalOptions {
        viewport: Viewport::Fixed(Rect::new(0, 0, 120, 40)),
    };
    let mut terminal =
        Terminal::with_options(Wire::new(sink.clone()), options).expect("a terminal");
    terminal.draw(|frame| model.draw(frame)).expect("a frame");
    let raw = sink.0.lock().expect("the wire").clone();
    String::from_utf8(raw).expect("text")
}

pub fn attributes(wire: &str) -> Vec<String> {
    wire.split("\u{1b}[")
        .skip(1)
        .filter_map(|rest| {
            let end = rest.find(|c: char| c.is_ascii_alphabetic())?;
            rest[end..].starts_with('m').then(|| &rest[..end])
        })
        .flat_map(|codes| codes.split(';'))
        .map(str::to_owned)
        .collect()
}

pub fn own_colours_only(wire: &str) {
    let codes = attributes(wire);
    let own = ["0", "1", "2", "4", "7", "31", "32", "33", "36"];
    assert!(
        codes.iter().all(|code| own.contains(&code.as_str())),
        "not the terminal's own colours: {codes:?}"
    );
    assert!(codes.len() > 1, "nothing is drawn with an attribute");
}

pub struct Reply {
    pub status: u16,
    pub body: String,
}

pub fn page(url: &str, method: &str, route: &str, body: &str) -> Option<Reply> {
    let rest = url.strip_prefix("http://")?;
    let (host, base) = rest.split_once('/')?;
    let mut stream = TcpStream::connect(host).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    let request = format!(
        "{method} /{base}{route} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut all = Vec::new();
    stream.read_to_end(&mut all).ok()?;
    let all = String::from_utf8_lossy(&all).into_owned();
    let (head, body) = all.split_once("\r\n\r\n")?;
    Some(Reply {
        status: head.split(' ').nth(1)?.parse().ok()?,
        body: body.to_owned(),
    })
}

pub fn plan_folder(desk: &Desk, task: &str) -> PathBuf {
    let folder = desk.client.scratch_workspace(task);
    fs::create_dir_all(&folder).expect("the Task's folder");
    folder
}

pub fn asking(name: &str, plan: Option<&str>, question: serde_json::Value) -> Task {
    let id = question["id"].as_str().expect("an id").to_owned();
    let mut declared = vec![question];
    if let Some(path) = plan {
        declared.push(
            json!({"kind": "Artifact", "id": "plan", "type": "plan", "title": "An invented plan",
            "revision": 3, "source": {"path": path, "media": "text/markdown"}, "questions": [id]}),
        );
    }
    worker(name, json!({"declared": declared}))
}

pub fn write_file(path: &Path, raw: &[u8]) {
    fs::write(path, raw).expect("the file is written");
}
