mod support;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use serde_json::Value;
use support::{PATIENCE, Scene};
use vega::core::Options;
use vega::desk::{Effect, Msg, Runner, Signal};
use vega::home::Home;
use vega::inbox::{self, Inbox};

struct Desk {
    scene: Scene,
    runner: Runner,
    inbox: Receiver<Msg>,
}

impl Desk {
    fn on(scene: Scene) -> Self {
        let (msgs, inbox) = mpsc::channel();
        let runner = Runner::new(Arc::clone(&scene.client), msgs);
        Self {
            scene,
            runner,
            inbox,
        }
    }

    fn home(&self, name: &str) -> PathBuf {
        self.scene.home(name)
    }
}

fn desk() -> Desk {
    Desk::on(support::scene())
}

fn harness_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("harness")
}

fn listening(desk: Desk, home: &Path, signals: &Path) -> Desk {
    fs::create_dir_all(home).expect("a home");
    let env: Vec<(String, OsString)> = vec![
        ("FLEET_SIGNAL_FILE".to_owned(), signals.into()),
        ("FLEET_HARNESS".to_owned(), "vega".into()),
        ("FLEET_HARNESS_DIR".to_owned(), harness_dir().into()),
    ];
    Desk {
        runner: desk
            .runner
            .listening(&Home::open(home).expect("a home"), env),
        ..desk
    }
}

fn start_agent(desk: &Desk) {
    desk.runner.perform(Effect::StartAgent {
        name: "stand-in".to_owned(),
        options: Options {
            dir: desk.scene.dir.path().to_owned(),
            ..Options::default()
        },
    });
    let started = desk.inbox.recv_timeout(PATIENCE).expect("an agent");
    assert!(matches!(started, Msg::AgentStarted(_)), "{started:?}");
}

fn signal(desk: &Desk, state: Signal, session: &str, prompt: &str) {
    desk.runner.perform(Effect::Signal {
        state,
        session: session.to_owned(),
        prompt: prompt.to_owned(),
        receipt: None,
    });
}

fn reported(signals: &Path, lines: usize) -> Vec<Value> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let raw = fs::read_to_string(signals).unwrap_or_default();
        let read: Vec<Value> = raw
            .lines()
            .map(|line| serde_json::from_str(line).expect("a signal line"))
            .collect();
        if read.len() >= lines {
            return read;
        }
        assert!(Instant::now() < deadline, "Fleet wrote only {raw:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn vega_post(address: &str, text: &str) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(["post", address, text])
        .output()
        .expect("the vega binary runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn message(desk: &Desk) -> String {
    loop {
        match desk.inbox.recv_timeout(PATIENCE).expect("a message") {
            Msg::FleetMessage(arrived) => return arrived.text,
            Msg::Agent(_) | Msg::Told(_) => {}
            other => panic!("not a message from Fleet: {other:?}"),
        }
    }
}

#[test]
fn the_task_tells_fleet_its_state_and_its_inbox_and_fleets_messages_arrive_there() {
    let desk = desk();
    let (home, signals) = (desk.home("home"), desk.home("signals.jsonl"));
    let desk = listening(desk, &home, &signals);

    signal(&desk, Signal::Idle, "", "");
    assert!(
        !home.join(inbox::FILE).exists() && !signals.exists(),
        "nothing is said before the agent has started"
    );

    start_agent(&desk);
    signal(&desk, Signal::Idle, "", "");
    let lines = reported(&signals, 1);
    let address = lines[0]["inbox"].as_str().expect("an inbox").to_owned();
    assert_eq!(lines[0]["state"], "idle", "{lines:?}");
    #[cfg(unix)]
    assert_eq!(address, home.join(inbox::FILE).to_string_lossy());
    #[cfg(not(unix))]
    assert!(address.starts_with("tcp:127.0.0.1:"), "{address}");
    assert!(
        lines[0].get("conversation").is_none(),
        "no session is named before it is known: {lines:?}"
    );

    signal(&desk, Signal::Prompt, "s-1", "an invented prompt");
    signal(&desk, Signal::Working, "s-1", "");
    signal(&desk, Signal::Blocked, "s-1", "");
    let lines = reported(&signals, 4);
    let states: Vec<&str> = lines.iter().filter_map(|l| l["state"].as_str()).collect();
    assert_eq!(states, ["idle", "prompt", "working", "blocked"]);
    assert!(
        lines[1..]
            .iter()
            .all(|l| l["conversation"] == "s-1" && l["inbox"] == address.as_str()),
        "{lines:?}"
    );
    assert_eq!(
        lines[1]["prompts"].as_array().map(Vec::len),
        Some(1),
        "{lines:?}"
    );
    assert!(lines[2].get("prompts").is_none(), "{lines:?}");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&address)
            .expect("the socket")
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "the inbox is the user's alone");
    }
    let text = "--resume is only text\n<fleet-message>second line";
    let (code, out, err) = vega_post(&address, text);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "", ""));
    assert_eq!(message(&desk), text);
    inbox::post(&address, "again").expect("a second post");
    assert_eq!(message(&desk), "again");

    #[cfg(unix)]
    a_second_window_is_refused(&desk, &home, &address);

    desk.runner.close();
    #[cfg(unix)]
    assert!(!Path::new(&address).exists(), "leaving removes the socket");
    let (code, out, err) = vega_post(&address, "nobody listens");
    assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
    assert!(err.starts_with("vega: "), "{err}");
    assert_eq!(
        reported(&signals, 4).len(),
        4,
        "the refused window said nothing to Fleet"
    );
}

#[cfg(unix)]
fn a_second_window_is_refused(desk: &Desk, home: &Path, address: &str) {
    let (seen, trouble) = mpsc::channel();
    let second_runner = Runner::new(Arc::clone(&desk.scene.client), seen)
        .listening(&Home::open(home).expect("the same home"), Vec::new());
    second_runner.perform(Effect::StartAgent {
        name: "stand-in".to_owned(),
        options: Options {
            dir: desk.scene.dir.path().to_owned(),
            ..Options::default()
        },
    });
    second_runner.perform(Effect::Signal {
        state: Signal::Idle,
        session: String::new(),
        prompt: String::new(),
        receipt: None,
    });
    let said = loop {
        match trouble
            .recv_timeout(PATIENCE)
            .expect("the second window says so")
        {
            Msg::Trouble(said) => break said,
            Msg::AgentStarted(_) | Msg::Agent(_) => {}
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        said,
        "Another VEGA already listens for Fleet's messages on this home."
    );
    inbox::post(address, "still the first").expect("the first inbox still listens");
    assert_eq!(message(desk), "still the first");
}

#[cfg(unix)]
#[test]
fn a_signal_fleet_cannot_take_neither_blocks_nor_stops_the_inbox() {
    let desk = Desk::on(support::bare_scene());
    let (home, signals) = (desk.home("home"), desk.home("signals.jsonl"));
    let desk = listening(desk, &home, &signals);
    start_agent(&desk);
    let before = Instant::now();
    for _ in 0..600 {
        signal(&desk, Signal::Working, "s-1", "");
    }
    assert!(
        before.elapsed() < Duration::from_secs(5),
        "signals must not wait for Fleet"
    );
    let address = home.join(inbox::FILE).to_string_lossy().into_owned();
    inbox::post(&address, "a message all the same").expect("the inbox listens");
    assert_eq!(message(&desk), "a message all the same");
    assert!(!signals.exists());
}

#[test]
fn a_message_vega_answered_ok_survives_vega_dying_right_after_the_answer() {
    let desk = desk();
    let (home, signals) = (desk.home("home"), desk.home("signals.jsonl"));
    let desk = listening(desk, &home, &signals);
    start_agent(&desk);
    signal(&desk, Signal::Idle, "", "");
    let address = reported(&signals, 1)[0]["inbox"]
        .as_str()
        .expect("an inbox")
        .to_owned();
    let Desk {
        scene: _kept,
        runner,
        inbox: window,
    } = desk;
    drop(window);

    let text = "export-pipeline asks: may it drop the legacy export?";
    let (code, out, err) = vega_post(&address, text);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "", ""));
    drop(runner);

    let restarted = Home::open(&home).expect("the same home");
    let waiting: Vec<String> = restarted.waiting().into_iter().map(|w| w.text).collect();
    assert_eq!(
        waiting,
        [text],
        "VEGA answered ok, died, and the message is gone"
    );
}

#[test]
fn outside_a_fleet_session_nothing_listens_and_nothing_is_signalled() {
    let desk = desk();
    start_agent(&desk);
    signal(&desk, Signal::Idle, "s-1", "");
    assert!(!desk.home("home").join(inbox::FILE).exists());
}

#[test]
fn the_loopback_inbox_takes_only_a_post_that_knows_its_address() {
    let (got, arrived) = mpsc::channel();
    let inbox = Inbox::open_loopback(move |text| got.send(text).is_ok()).expect("a loopback inbox");
    let address = inbox.address().to_owned();
    assert!(address.starts_with("tcp:127.0.0.1:"), "{address}");
    let (at, _token) = address.rsplit_once(':').expect("a token");
    let guess = inbox::post(&format!("{at}:{}", "0".repeat(32)), "a guess");
    assert!(guess.is_err(), "a guess was taken");
    inbox::post(&address, "first line\nsecond line").expect("a post");
    assert_eq!(
        arrived.recv_timeout(PATIENCE).as_deref(),
        Ok("first line\nsecond line"),
        "the guess must not arrive, and the real post must"
    );
    assert!(inbox::post("tcp:192.0.2.1:9:abc", "elsewhere").is_err());
    assert!(inbox::post("tcp:nonsense", "x").is_err());
}

#[test]
fn an_inbox_that_cannot_keep_a_message_does_not_answer_ok() {
    let inbox = Inbox::open_loopback(|_| false).expect("a loopback inbox");
    let refused = inbox::post(inbox.address(), "nowhere to keep it");
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn post_needs_an_address_and_a_text() {
    let out = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(["post", "only-an-address"])
        .output()
        .expect("the vega binary runs");
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("post needs an address and a text"),
        "{out:?}"
    );
}

fn dial(address: &str) -> (std::net::TcpStream, String) {
    let rest = address.strip_prefix("tcp:").expect("a loopback address");
    let (at, token) = rest.rsplit_once(':').expect("a token");
    let stream = std::net::TcpStream::connect(at).expect("the port answers");
    (stream, token.to_owned())
}

#[test]
fn a_silent_or_broken_client_neither_stalls_the_inbox_nor_is_believed() {
    use std::io::{Read, Write};

    let (got, arrived) = mpsc::channel();
    let inbox = Inbox::open_loopback(move |text| got.send(text).is_ok()).expect("a loopback inbox");
    let address = inbox.address().to_owned();

    let silent: Vec<_> = (0..3).map(|_| dial(&address).0).collect();
    let (mut slow, token) = dial(&address);
    slow.write_all(format!("{token}\n400\nonly the start").as_bytes())
        .expect("a start");
    let before = Instant::now();
    inbox::post(&address, "a real message").expect("a post beside stalled clients");
    assert_eq!(
        arrived.recv_timeout(PATIENCE).as_deref(),
        Ok("a real message")
    );
    assert!(
        before.elapsed() < Duration::from_secs(3),
        "a stalled client held the inbox for {:?}",
        before.elapsed()
    );

    let (mut cut, token) = dial(&address);
    cut.write_all(format!("{token}\n400\ncut off before its end").as_bytes())
        .expect("a start");
    cut.shutdown(std::net::Shutdown::Write).expect("a close");
    let (mut bytes, token) = dial(&address);
    bytes
        .write_all(format!("{token}\n2\n").as_bytes())
        .and_then(|()| bytes.write_all(&[0xff, 0xfe]))
        .expect("bytes");
    bytes.shutdown(std::net::Shutdown::Write).expect("a close");
    for mut refused in [cut, bytes] {
        let mut answer = String::new();
        let _ = refused.read_to_string(&mut answer);
        assert_eq!(answer, "", "a message that is not whole was taken");
    }
    let huge = "x".repeat(inbox::LIMIT + 1);
    assert!(inbox::post(&address, &huge).is_err());
    assert!(inbox::post(&address, "").is_err());

    inbox::post(&address, "and another").expect("the inbox still listens");
    assert_eq!(arrived.recv_timeout(PATIENCE).as_deref(), Ok("and another"));
    assert!(arrived.try_recv().is_err(), "something else arrived");
    drop((silent, slow));

    drop(inbox);
    assert!(
        inbox::post(&address, "nobody listens").is_err(),
        "a closed inbox still took a message"
    );
}
