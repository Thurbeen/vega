#![cfg(target_os = "linux")]

mod support;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::num::NonZero;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rustix::fs::{Mode, OFlags};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{Winsize, tcsetwinsize};
use support::{ADAPTER, stand_in_named};
use vega::home::Home;

const PATIENCE: Duration = Duration::from_secs(25);
const ROWS: NonZero<u16> = NonZero::new(24).expect("rows");
const COLS: NonZero<u16> = NonZero::new(80).expect("columns");

struct Window {
    keys: File,
    seen: Arc<Mutex<vt100::Parser>>,
    child: Child,
}

impl Window {
    fn open(command: &mut Command) -> Self {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("a terminal");
        grantpt(&master).expect("the terminal is granted");
        unlockpt(&master).expect("the terminal is unlocked");
        let size = Winsize {
            ws_row: ROWS.get(),
            ws_col: COLS.get(),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&master, size).expect("the terminal has a size");
        let name = ptsname(&master, Vec::new()).expect("the terminal has a name");
        let side = || -> Stdio {
            let opened = rustix::fs::open(&name, OFlags::RDWR | OFlags::NOCTTY, Mode::empty());
            opened.expect("the terminal opens").into()
        };
        let child = command
            .stdin(side())
            .stdout(side())
            .stderr(side())
            .spawn()
            .expect("vega starts");
        let keys = File::from(master);
        let mut out = keys.try_clone().expect("a second handle");
        let seen = Arc::new(Mutex::new(vt100::Parser::new(ROWS, COLS, 0)));
        let drawn = Arc::clone(&seen);
        thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Some(read) = out.read(&mut chunk).ok().filter(|read| *read > 0) {
                drawn.lock().expect("the screen").process(&chunk[..read]);
            }
        });
        Self { keys, seen, child }
    }

    fn screen(&self) -> String {
        self.seen.lock().expect("the screen").screen().contents()
    }

    fn until(&self, wanted: &str) -> String {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let view = self.screen();
            if view.contains(wanted) {
                return view;
            }
            assert!(Instant::now() < deadline, "no {wanted:?} in:\n{view}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn press(&mut self, keys: &str) {
        self.keys
            .write_all(keys.as_bytes())
            .expect("keys are typed");
    }
}

impl Drop for Window {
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
    let mut command = Command::new("setsid");
    command
        .args(["--ctty", "--wait", env!("CARGO_BIN_EXE_vega"), "--quiet"])
        .args(["--agent", "claude", "--still"])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("FLEET_BIN", support::fleet_bin())
        .env("FLEET_CONFIG", dir.join("fleet").join("fleet.toml"))
        .env("VEGA_HOME", dir.join("home"))
        .env("VEGA_TEST_HISTORY", history)
        .env("TERM", "xterm-256color")
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .env_remove("FLEET_SIGNAL_FILE");
    command
}

#[test]
fn alt_r_gives_the_terminal_to_claude_and_takes_it_back_with_what_was_typed_there() {
    let desk = support::desk();
    let mut home = Home::open(&desk.home("home")).expect("a home");
    home.state.setup_done = true;
    home.state
        .sessions
        .insert("claude".to_owned(), "s-1".to_owned());
    home.save().expect("the home is saved");
    let history = desk.dir.path().join("history.jsonl");
    let before = r#"{"sessionUpdate":"user_message_chunk","messageId":"m-1","content":{"type":"text","text":"said before"}}"#;
    fs::write(&history, format!("{before}\n")).expect("the history is written");

    let mut window = Window::open(&mut vega_on(desk.dir.path(), &history));
    window.until("❯ said before");
    window.until("claude · default");
    window.press("\u{1b}r");
    let raw = window.until("CLAUDE ITSELF on s-1");
    assert!(!raw.contains("V E G A"), "VEGA still draws:\n{raw}");

    window.press("every key of this line arrives\r");
    let back = window.until("❯ every key of this line arrives");
    assert!(
        back.contains("V E G A") && back.contains("❯ said before"),
        "{back}"
    );
    window.until("claude · default");
    window.press("typed after");
    window.until("❯ typed after");
}
