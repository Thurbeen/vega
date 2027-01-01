#![cfg(target_os = "linux")]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, MOTION_NOTIFY_EVENT};
use x11rb::protocol::xtest::ConnectionExt as _;

const PATIENCE: Duration = Duration::from_secs(60);
const BETWEEN: Duration = Duration::from_millis(60);
const TIME_TO_LEAVE: Duration = Duration::from_secs(2);
const INDEX: &str = include_str!("../../crates/vega/page/index.html");
const STYLE: &str = include_str!("../../crates/vega/page/style.css");
const SCRIPT: &str = include_str!("../../crates/vega/page/built/app.js");
const TELL_WHERE: &str = r#"
Object.assign(document.getElementById("answer").style, { position: "fixed", top: 0, left: 0, zIndex: 9 });
setInterval(() => {
  const links = [...document.querySelectorAll('#answer a')].map((link) => {
    const { x, y, width, height } = link.getClientRects()[0];
    return `${Math.round(x + width / 2)}-${Math.round(y + height / 2)}`;
  });
  fetch(`links/${links.join('/')}`);
}, 300);"#;
const WRITTEN: &str = "https://example.test/written?a=1&b=2";
const BARE: &str = "https://example.test/bare?a=1&b=2";

struct Window(Child);

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn state() -> String {
    let text = |text: &str| json!({"kind": "text", "text": text});
    let link = json!({"kind": "link", "href": WRITTEN, "spans": [text("written")]});
    let blocks = json!([
        {"kind": "para", "spans": [link]},
        {"kind": "para", "spans": [text(BARE)]},
    ]);
    json!({
        "from": 0, "log": [], "agent": "ready", "name": "Claude", "task": "vega", "busy": false,
        "stopping": false, "asking": "", "finished": [], "news": false, "fleetError": "", "away": "",
        "answers": [{"id": 1, "who": "vega", "text": "links", "blocks": blocks}],
        "workers": [], "ended": [], "held": null, "unsent": [], "commands": [], "requests": [],
        "queued": [], "plans": [], "artifacts": [], "reads": false, "asked": [], "threads": [],
        "paneWidth": null, "opened": null, "look": {"calm": true, "theme": "dark"},
        "cleaning": {"pace": "on", "read": true, "endsSessions": true, "removesOutput": true, "done": []},
    })
    .to_string()
}

fn answer(mut stream: TcpStream, tell: &Sender<String>) {
    let mut reader = BufReader::new(&stream);
    let mut asked = String::new();
    let _ = reader.read_line(&mut asked);
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
        header.clear();
    }
    let path = asked.split(' ').nth(1).unwrap_or_default();
    let route = path.trim_start_matches("/s/token/");
    let (kind, body) = match route {
        "" => ("text/html; charset=utf-8", INDEX.to_owned()),
        "style.css" => ("text/css", STYLE.to_owned()),
        "app.js" => ("text/javascript", format!("{SCRIPT}{TELL_WHERE}")),
        "events" => ("text/event-stream", format!("data: {}\n\n", state())),
        _ => ("text/plain", String::new()),
    };
    if route.is_empty() || route.starts_with("links/") {
        let _ = tell.send(route.to_owned());
    }
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn serve() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tell = tell.clone();
            thread::spawn(move || answer(stream, &tell));
        }
    });
    (format!("http://127.0.0.1:{port}/s/token/"), told)
}

fn open(home: &Path) -> Window {
    let browser = home.join("xdg-open");
    let script = format!(
        "#!/bin/sh\necho \"$1\" >>{}\n",
        home.join("opened").display()
    );
    fs::write(&browser, script).expect("a stand-in for the browser");
    fs::set_permissions(&browser, fs::Permissions::from_mode(0o700)).expect("it may run");
    let path = std::env::var("PATH").expect("a PATH");
    let child = Command::new(env!("CARGO_BIN_EXE_vega-window"))
        .env("PATH", format!("{}:{path}", home.display()))
        .env("VEGA_HOME", home)
        .env("VEGA_BIN", home.join("no-vega"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("GDK_BACKEND", "x11")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("VEGA_TASK")
        .stdin(Stdio::null())
        .spawn()
        .expect("the window starts");
    Window(child)
}

fn click((x, y): (i16, i16)) {
    let (screen, at) = x11rb::connect(None).expect("a screen: run this with xvfb-run");
    let root = screen.setup().roots[at].root;
    for (event, detail) in [
        (MOTION_NOTIFY_EVENT, 0),
        (BUTTON_PRESS_EVENT, 1),
        (BUTTON_RELEASE_EVENT, 1),
    ] {
        screen
            .xtest_fake_input(event, detail, 0, root, x, y, 0)
            .expect("asked")
            .check()
            .expect("the screen takes it");
        thread::sleep(BETWEEN);
    }
}

fn places(route: &str) -> Vec<(i16, i16)> {
    let read = |place: &str| {
        let (x, y) = place.split_once('-')?;
        Some((x.parse().ok()?, y.parse().ok()?))
    };
    let links = route.trim_start_matches("links/");
    links.split('/').filter_map(read).collect()
}

fn settled(told: &Receiver<String>) -> Vec<(i16, i16)> {
    let mut before = Vec::new();
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < PATIENCE, "no links in place: {before:?}");
        let route = told.recv_timeout(PATIENCE).expect("the page tells");
        let now = places(&route);
        if !now.is_empty() && now == before {
            return now;
        }
        before = now;
    }
}

#[test]
fn a_link_opens_in_the_browser_and_the_window_stays() {
    let home = tempfile::tempdir().expect("a home");
    let (address, told) = serve();
    fs::write(home.path().join("window-url"), address).expect("the address");
    let _window = open(home.path());
    let links = settled(&told);
    assert_eq!(links.len(), 2, "a written link and a bare address");
    let opened = || fs::read_to_string(home.path().join("opened")).unwrap_or_default();
    for (at, link) in links.into_iter().zip([WRITTEN, BARE]) {
        click(at);
        let start = Instant::now();
        while !opened().ends_with(&format!("{link}\n")) {
            assert!(start.elapsed() < PATIENCE, "{link}: {:?}", opened());
            thread::sleep(BETWEEN);
        }
    }
    while told.try_recv().is_ok() {}
    thread::sleep(TIME_TO_LEAVE);
    let after: Vec<String> = told.try_iter().collect();
    assert!(!after.is_empty(), "the page is gone");
    assert!(!after.contains(&String::new()), "the page was loaded again");
    assert_eq!(opened(), format!("{WRITTEN}\n{BARE}\n"));
}
