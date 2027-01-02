#![cfg(unix)]

mod support;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rustix::fs::{Mode, OFlags};
use rustix::process::Pid;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Winsize, tcgetattr, tcsetwinsize};
use serde_json::Value;
use support::{ADAPTER, Scene, page, scene, soon, stand_in_named};

const ROWS: NonZero<u16> = NonZero::new(24).expect("rows");
const COLS: NonZero<u16> = NonZero::new(80).expect("columns");

const OWNS_ITS_TERMINAL: &str = "import fcntl, os, sys, termios; os.setsid(); \
    fcntl.ioctl(0, termios.TIOCSCTTY, 0); os.execv(sys.argv[1], sys.argv[1:])";

struct Terminal {
    keys: File,
    seen: Arc<Mutex<Vec<u8>>>,
    child: Child,
    home: PathBuf,
}

impl Terminal {
    fn open(command: &mut Command, home: PathBuf) -> Self {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("a terminal");
        grantpt(&master).expect("the terminal is granted");
        unlockpt(&master).expect("the terminal is unlocked");
        let name = ptsname(&master, Vec::new()).expect("the terminal has a name");
        let side = || {
            rustix::fs::open(&name, OFlags::RDWR | OFlags::NOCTTY, Mode::empty())
                .expect("the terminal opens")
        };
        let size = Winsize {
            ws_row: ROWS.get(),
            ws_col: COLS.get(),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let screen = side();
        tcsetwinsize(&screen, size).expect("the terminal has a size");
        let child = command
            .stdin(Stdio::from(side()))
            .stdout(Stdio::from(side()))
            .stderr(Stdio::from(screen))
            .spawn()
            .expect("vega starts");
        let keys = File::from(master);
        let mut out = keys.try_clone().expect("a second handle");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let drawn = Arc::clone(&seen);
        thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Some(read) = out.read(&mut chunk).ok().filter(|read| *read > 0) {
                drawn
                    .lock()
                    .expect("the screen")
                    .extend_from_slice(&chunk[..read]);
            }
        });
        Self {
            keys,
            seen,
            child,
            home,
        }
    }

    fn screen(&self) -> String {
        String::from_utf8_lossy(&self.seen.lock().expect("the screen")).into_owned()
    }

    fn until(&self, wanted: &str) -> String {
        soon(wanted, || {
            Some(self.screen()).filter(|seen| seen.contains(wanted))
        })
    }

    fn state(&self, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
        soon(what, || {
            let url = fs::read_to_string(self.home.join("window-url")).ok()?;
            let state = page(url.trim_end(), "GET", "state", "")?.body;
            serde_json::from_str(&state).ok().filter(&ready)
        })
    }

    fn opens_claudes_screen(&self) {
        self.state("the agent", |state| state["agent"] == "ready");
        let url = fs::read_to_string(self.home.join("window-url")).expect("the address");
        let answer = page(url.trim_end(), "POST", "act", r#"{"op":"raw"}"#).expect("an answer");
        assert_eq!(answer.status, 204, "{}", answer.body);
        self.until("CLAUDE ITSELF on s-1");
    }

    fn vega(&self) -> Pid {
        Pid::from_child(&self.child)
    }

    fn ended(&mut self) {
        soon("the end of VEGA", || {
            self.child.try_wait().expect("vega is followed")
        });
    }

    fn cooked(&self) -> bool {
        let modes = tcgetattr(&self.keys)
            .expect("the terminal's modes")
            .local_modes;
        modes.contains(LocalModes::ECHO | LocalModes::ICANON | LocalModes::ISIG)
    }

    fn press(&mut self, keys: &str) {
        self.keys
            .write_all(keys.as_bytes())
            .expect("keys are typed");
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn vega_on(dir: &Path, history: &Path) -> Command {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("a folder for programs");
    for name in ["claude", ADAPTER] {
        stand_in_named(&bin, name);
    }
    let mut command = Command::new("python3");
    command
        .args(["-c", OWNS_ITS_TERMINAL, env!("CARGO_BIN_EXE_vega")])
        .args(["--agent", "claude", "--resume", "s-1", "serve"])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("FLEET_BIN", support::fleet_bin())
        .env("FLEET_CONFIG", dir.join("fleet").join("fleet.toml"))
        .env("VEGA_HOME", dir.join("home"))
        .env("VEGA_TEST_HISTORY", history)
        .env("VEGA_TEST_OUT", dir.join("heard.jsonl"))
        .env("TERM", "xterm-256color")
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .env_remove("FLEET_SIGNAL_FILE");
    command
}

fn opened(scene: &Scene) -> Terminal {
    let history = scene.home("history.jsonl");
    let before = r#"{"sessionUpdate":"user_message_chunk","messageId":"m-1","content":{"type":"text","text":"said before"}}"#;
    fs::write(&history, format!("{before}\n")).expect("the history is written");
    let mut command = vega_on(scene.dir.path(), &history);
    let terminal = Terminal::open(&mut command, scene.home("home"));
    terminal.state("the earlier conversation", |state| {
        said(state, "said before")
    });
    terminal.opens_claudes_screen();
    terminal
}

fn said(state: &Value, text: &str) -> bool {
    let log = state["log"].as_array();
    log.is_some_and(|log| log.iter().any(|e| e["who"] == "you" && e["text"] == text))
}

#[test]
fn the_session_says_that_vega_runs_and_how_to_open_it() {
    let scene = scene();
    let dir = scene.dir.path();
    let terminal = Terminal::open(&mut vega_on(dir, &dir.join("history")), dir.join("home"));
    let screen = terminal.until("vega start` in a terminal");
    assert!(screen.contains("VEGA runs here"), "{screen}");
    let store = dir.join("fleet/fleet.toml").display().to_string();
    let shown = screen.replace("\r\n", "");
    assert!(
        shown.contains(&store),
        "it names a store of its own: {shown}"
    );
    let url = fs::read_to_string(dir.join("home/window-url")).expect("the address");
    assert!(!terminal.screen().contains(url.trim()), "the key stays out");
}

#[test]
fn claude_gets_the_terminal_and_vega_takes_back_what_was_typed_there() {
    let scene = scene();
    let mut terminal = opened(&scene);
    terminal.state("the raw agent", |state| state["agent"] == "raw");
    terminal.press("every key of this line arrives\r");
    let after = terminal.state("the same conversation", |state| {
        state["agent"] == "ready" && said(state, "every key of this line arrives")
    });
    assert!(said(&after, "said before"), "{after}");
    terminal.until("Back from Claude's own screen.");
    terminal.press("\u{1b}[200~pasted by Fleet\rin two lines\u{1b}[201~\r");
    terminal.state("the pasted message", |state| {
        said(state, "pasted by Fleet\nin two lines")
    });
    terminal.press("\u{3}");
    terminal.ended();
    assert!(terminal.cooked(), "the terminal is left without echo");
}

#[test]
fn ctrl_c_on_claudes_screen_belongs_to_claude() {
    let scene = scene();
    let mut terminal = opened(&scene);
    terminal.press("\u{3}");
    thread::sleep(Duration::from_millis(300));
    terminal.press("still here\r");
    terminal.state("the conversation after it", |state| {
        said(state, "still here")
    });
}

#[test]
fn a_crash_of_claudes_screen_leaves_the_terminal_as_it_was() {
    let scene = scene();
    let mut terminal = opened(&scene);
    terminal.press("crash\r");
    terminal.state("why it ended", |state| {
        state["agent"] == "ready"
            && state["log"]
                .to_string()
                .contains("Claude's own screen: it ended with an error")
    });
    terminal.press("\u{3}");
    terminal.ended();
    assert!(terminal.cooked(), "the terminal is left without echo");
}

#[test]
fn a_stop_on_claudes_screen_ends_both_and_starts_no_agent() {
    let scene = scene();
    let mut terminal = opened(&scene);
    let vega = terminal.vega();
    rustix::process::kill_process(vega, rustix::process::Signal::TERM).expect("a signal");
    terminal.ended();
    assert!(terminal.cooked(), "the terminal is left without echo");
    let heard = fs::read_to_string(scene.home("heard.jsonl")).expect("what was heard");
    assert_eq!(heard.matches("\"initialize\"").count(), 1, "{heard}");
    assert!(!scene.home("home").join("window-url").exists());
}

#[test]
fn an_action_sent_while_claudes_screen_is_open_is_refused_at_once() {
    let scene = scene();
    let mut terminal = opened(&scene);
    let url = fs::read_to_string(scene.home("home").join("window-url")).expect("the address");
    let asked = r#"{"op":"say","text":"too early"}"#;
    let answer = page(url.trim_end(), "POST", "act", asked).expect("an answer");
    assert_eq!(answer.status, 409, "{}", answer.body);
    assert!(
        answer.body.contains("Claude's own screen"),
        "{}",
        answer.body
    );
    terminal.press("back\r");
    let after = terminal.state("the conversation", |state| said(state, "back"));
    assert!(!said(&after, "too early") && after["queued"] == serde_json::json!([]));
}

const STREAM: &str = "#!/bin/sh\ncat \"$SHOWN\"\ncat > \"$HEARD\"\n";

fn frame(kind: u8, payload: &str) -> Vec<u8> {
    let length = u32::try_from(payload.len()).expect("a short frame");
    let head = [&[kind][..], &length.to_be_bytes()].concat();
    [&head, payload.as_bytes()].concat()
}

fn looks_at(scene: &Scene, script: &str) -> (Terminal, PathBuf) {
    let dir = scene.dir.path();
    let heard = dir.join("frames");
    let stream = dir.join("stream");
    let shown = dir.join("shown");
    let hello = r#"{"version":1,"capabilities":["snapshot"]}"#;
    let snapshot =
        r#"{"cols":80,"rows":2,"cursor":[3,1],"normal":["row one","row two"],"alternate":null}"#;
    let frames = [frame(1, hello), frame(2, snapshot), frame(3, "then this!")];
    fs::write(&shown, frames.concat()).expect("the frames");
    let fleet = dir.join("fleet-that-attaches");
    let attached = serde_json::json!({"stream": {"argv": [stream]}}).to_string();
    for (file, script) in [
        (&stream, script.to_owned()),
        (&fleet, format!("#!/bin/sh\necho '{attached}'\n")),
    ] {
        fs::write(file, script).expect("a script");
        rustix::fs::chmod(file, Mode::RWXU).expect("it may run");
    }
    let mut command = Command::new("python3");
    command
        .args(["-c", OWNS_ITS_TERMINAL, env!("CARGO_BIN_EXE_vega")])
        .args(["look", "export"])
        .env("FLEET_BIN", fleet)
        .env("FLEET_CONFIG", scene.client.config())
        .env("SHOWN", &shown)
        .env("HEARD", &heard)
        .env_remove("FLEET_TASK");
    (Terminal::open(&mut command, scene.home("home")), heard)
}

#[test]
fn look_shows_a_worker_in_this_terminal_and_leaves_it_running() {
    for leave in ["\u{1d}", "\u{1b}[93;5u", "\u{1b}[93;133u"] {
        let scene = scene();
        let (mut terminal, heard) = looks_at(&scene, STREAM);
        let screen = terminal.until("then this!");
        assert!(screen.contains("row one"), "{screen}");
        assert!(
            screen.contains("row two\u{1b}[0m\u{1b}[2;4H"),
            "the cursor stands where the worker has it: {screen:?}"
        );
        terminal.press("hello\r");
        let frames = soon("the keys", || {
            fs::read(&heard)
                .ok()
                .filter(|frames| frames.ends_with(b"\x81\0\0\0\x06hello\r"))
        });
        let sized = b"\x83\0\0\0\x15{\"cols\":80,\"rows\":24}";
        assert!(frames.starts_with(sized), "{frames:?}");
        terminal.press(leave);
        terminal.until("You left the session of export. The worker goes on.");
        terminal.ended();
        let frames = fs::read(&heard).expect("the frames");
        assert!(frames.ends_with(b"\x84\0\0\0\0"), "{frames:?}");
        assert!(terminal.cooked(), "the terminal is left without echo");
    }
}

#[test]
fn look_says_why_a_session_cannot_be_seen_and_when_it_ends() {
    let gone = "#!/bin/sh\necho 'no such pane' >&2\nexit 1\n";
    let exits = "#!/bin/sh\nprintf '\\010\\000\\000\\000\\024%s' '{\"known\":{\"code\":0}}'\ncat\n";
    let held = "#!/bin/sh\nhead -c 26 > /dev/null\nsleep 8 &\necho 'no such place' >&2\nexit 1\n";
    for (script, told) in [
        (
            held,
            "the session of export could not be shown: no such place",
        ),
        (
            gone,
            "the session of export could not be shown: no such pane",
        ),
        (exits, "The session of export ended."),
    ] {
        let scene = scene();
        let (mut terminal, _) = looks_at(&scene, script);
        let asked = Instant::now();
        let screen = terminal.until(told);
        assert!(asked.elapsed() < Duration::from_secs(5), "it does not hang");
        assert!(!screen.contains("goes on"), "{screen}");
        terminal.ended();
    }
}

#[test]
fn look_shows_a_session_whose_stream_complains_a_lot() {
    let scene = scene();
    let noisy =
        "#!/bin/sh\nhead -c 200000 /dev/zero | tr '\\0' x >&2\ncat \"$SHOWN\"\ncat > \"$HEARD\"\n";
    let (mut terminal, _) = looks_at(&scene, noisy);
    terminal.until("then this!");
    terminal.press("\u{1d}");
    terminal.until("The worker goes on.");
    terminal.ended();
}
