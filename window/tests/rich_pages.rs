#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use vega::fleet::Task;
use vega::pages::{self, FRAMES, Opened, Reach, Server, Store};
use vega::web::Limits;

const PATIENCE: Duration = Duration::from_secs(120);
const INDEX: &str = include_str!("rich/index.html");
const APP: &str = include_str!("rich/app.js");
const HOSTILE: &str = include_str!("../../crates/vega/tests/hostile.html");
const TIME_TO_SHOW: Duration = Duration::from_secs(20);
const TIME_TO_ESCAPE: Duration = Duration::from_secs(3);
const NOTHING: &str = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
const ADD: [u8; 41] = [
    0, 0x61, 0x73, 0x6d, 1, 0, 0, 0, 1, 7, 1, 0x60, 2, 0x7f, 0x7f, 1, 0x7f, 3, 2, 1, 0, 7, 7, 1, 3,
    b'a', b'd', b'd', 0, 0, 10, 9, 1, 7, 0, 0x20, 0, 0x20, 1, 0x6a, 0x0b,
];
const PAPER: &str = "%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj
trailer<</Root 1 0 R>>
%%EOF
";

fn model() -> Vec<u8> {
    let corners: [f32; 9] = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let mut scene = json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
        "buffers": [{"byteLength": 36}], "bufferViews": [{"buffer": 0, "byteLength": 36}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
            "min": [0, 0, 0], "max": [1, 1, 0]}],
    })
    .to_string();
    while !scene.len().is_multiple_of(4) {
        scene.push(' ');
    }
    let part = |kind: &[u8; 4], bytes: &[u8]| {
        [&(bytes.len() as u32).to_le_bytes()[..], kind, bytes].concat()
    };
    let bytes: Vec<u8> = corners.iter().flat_map(|at| at.to_le_bytes()).collect();
    let body = [part(b"JSON", scene.as_bytes()), part(b"BIN\0", &bytes)].concat();
    let size = (12 + body.len()) as u32;
    [
        b"glTF",
        &2u32.to_le_bytes()[..],
        &size.to_le_bytes()[..],
        &body,
    ]
    .concat()
}

fn film(folder: &Path) {
    let made = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x120:rate=10:duration=20")
        .args(["-f", "lavfi", "-i", "sine=duration=20"])
        .args(["-map", "0", "-pix_fmt", "yuv420p"])
        .arg(folder.join("clip.mp4"))
        .args(["-map", "0"])
        .arg(folder.join("clip.webm"))
        .args(["-map", "1"])
        .arg(folder.join("tone.mp3"))
        .stdin(Stdio::null())
        .status()
        .expect("install ffmpeg: it makes the video and the sound of this test");
    assert!(made.success(), "ffmpeg made no video");
}

fn write_page(folder: &Path, outside: &str) {
    fs::create_dir_all(folder.join("lib")).expect("a folder");
    let index = INDEX.replace("OUTSIDE", outside);
    let files: [(&str, &[u8]); 8] = [
        ("index.html", index.as_bytes()),
        ("app.js", APP.as_bytes()),
        ("add.wasm", &ADD),
        ("paper.pdf", PAPER.as_bytes()),
        ("data.json", br#"{"answer": 42}"#),
        (
            "twice.js",
            b"onmessage = (event) => postMessage(event.data * 2);",
        ),
        ("lib/twice.mjs", b"export const twice = (n) => n * 2;"),
        ("model.glb", &model()),
    ];
    for (name, bytes) in files {
        fs::write(folder.join(name), bytes).expect("a file of the page");
    }
    film(folder);
}

fn said(path: &str) -> Option<String> {
    let bytes = path.strip_prefix("/said-")?.as_bytes();
    let mut text = Vec::new();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let hex = bytes.get(at + 1..at + 3).filter(|_| *byte == b'%');
        let read = hex.and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        text.push(read.unwrap_or(*byte));
        at += if read.is_some() { 3 } else { 1 };
    }
    String::from_utf8(text).ok()
}

fn html(policy: &str, page: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{policy}Connection: close\r\nContent-Length: {}\r\n\r\n{page}",
        page.len()
    )
}

fn framing(url: &str) -> String {
    format!(
        "<!DOCTYPE html><title>the window</title><script>addEventListener('message', (event) => fetch('/said-' + encodeURIComponent(event.data)))</script><iframe style='width:100%;height:600px' allow='fullscreen' src='{url}'></iframe>"
    )
}

fn framed(page: &Opened) -> String {
    let policy = format!("Content-Security-Policy: frame-src {FRAMES}\r\n");
    html(&policy, &framing(&page.url()))
}

fn answer(stream: TcpStream, pages: &[(&str, String)], tell: &Sender<String>) {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_ok_and(|read| read == 0) {
        return;
    }
    let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
        header.clear();
    }
    let page = pages.iter().find(|(at, _)| path.starts_with(at));
    let _ = (&stream).write_all(page.map_or(NOTHING, |(_, page)| page).as_bytes());
    let _ = tell.send(said(&path).unwrap_or(path));
}

fn listen(listener: TcpListener, pages: Vec<(&'static str, String)>) -> Receiver<String> {
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        thread::scope(|scope| {
            for stream in listener.incoming().flatten() {
                scope.spawn(|| answer(stream, &pages, &tell));
            }
        });
    });
    told
}

struct Window(Child);

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn open(home: &Path) -> Window {
    let child = Command::new(env!("CARGO_BIN_EXE_vega-window"))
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

#[cfg(not(target_os = "macos"))]
fn show_all_the_same(_window: &Window) {}

#[cfg(target_os = "macos")]
fn show_all_the_same(window: &Window) {
    const PRESS: &str = r#"function run([pid]) {
        const window = Application("System Events").processes.whose({ unixId: Number(pid) })[0].windows[0];
        const named = (part) => [part.title(), part.description()].includes("Show the page all the same");
        const button = window.entireContents().find((part) => part.role() === "AXButton" && named(part));
        button.actions["AXPress"].perform();
    }"#;
    let deadline = Instant::now() + PATIENCE;
    loop {
        let pressed = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", PRESS, &window.0.id().to_string()])
            .output()
            .expect("osascript runs");
        if pressed.status.success() {
            return;
        }
        let why = String::from_utf8_lossy(&pressed.stderr);
        assert!(Instant::now() < deadline, "the button: {why}");
        thread::sleep(Duration::from_millis(500));
    }
}

struct Scene {
    home: TempDir,
    listener: TcpListener,
    origin: String,
    server: Server,
}

fn scene() -> Scene {
    let home = tempfile::tempdir().expect("a home");
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let origin = format!("http://{}", listener.local_addr().expect("an address"));
    let kept = home.path().join("pages");
    let server = pages::serve(kept, &origin, Limits::default()).expect("a server");
    Scene {
        home,
        listener,
        origin,
        server,
    }
}

impl Scene {
    fn open(&self, id: &str, write: impl Fn(&Path)) -> Opened {
        let kept = self.home.path().join("pages");
        let folder = kept.join(format!("maker.u1/{id}/r1"));
        fs::create_dir_all(&folder).expect("a folder");
        write(&folder);
        let task: Task = serde_json::from_value(json!({
            "metadata": {"name": "maker", "uid": "u1"},
            "status": {"declared": [{"kind": "Artifact", "id": id, "revision": 1, "source": {"path": "site"}}]},
        }))
        .expect("a Task");
        let copy = Store::new(kept).find(&task, task.artifacts()[0]);
        let copy = copy.expect("a name").expect("a copy");
        self.server
            .open(&copy, Reach::AsAllowed)
            .expect("an address")
    }

    fn show(&self, path: &str) {
        let address = format!("{}{path}", self.origin);
        fs::write(self.home.path().join("window-url"), address).expect("the address");
    }
}

#[test]
fn a_page_shows_in_the_window_what_a_browser_shows() {
    let scene = scene();
    let outside = format!("{}/outside", scene.origin);
    let page = scene.open("page", |folder| write_page(folder, &outside));
    scene.show("/window");
    let home = scene.home.path().to_owned();
    let told = listen(scene.listener, vec![("/window", framed(&page))]);
    let window = open(&home);
    show_all_the_same(&window);
    let report = loop {
        let said = told.recv_timeout(PATIENCE).expect("a report of the page");
        assert_ne!(said, "/outside", "the page reached the network");
        if let Ok(report) = serde_json::from_str::<Value>(&said) {
            break report;
        }
    };
    let expected = |name: &str| {
        let is_missing_on_macos = matches!(name, "webm seeks" | "pdf in a page");
        !(is_missing_on_macos && cfg!(target_os = "macos"))
            && !matches!(
                name,
                "WebGPU" | "the network" | "refused" | "a dialog over the window"
            )
    };
    let wrong: Vec<_> = report
        .as_object()
        .expect("a report")
        .iter()
        .filter(|(name, said)| (*said == "yes") != expected(name))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}\n{report:#}");
}

#[test]
fn a_hostile_page_reaches_nothing_from_the_window() {
    let scene = scene();
    let secret = |folder: &Path| {
        fs::write(
            folder.join("index.html"),
            "<script>top.postMessage('another-page', '*')</script>",
        )
        .expect("a page");
    };
    let other = scene.open("other", secret);
    let neighbour = scene.origin.replace("127.0.0.1", "neighbour.localhost");
    let others = [
        other.page(),
        &other.url(),
        &format!("{neighbour}/leak/neighbour"),
    ]
    .join(" ");
    let hostile = HOSTILE
        .replace("OUT", &format!("{}/leak", scene.origin))
        .replace("STUN", scene.origin.trim_start_matches("http://"))
        .replace("OTHERS", &others);
    let page = scene.open("page", |folder| {
        fs::write(folder.join("index.html"), &hostile).expect("a page");
    });
    let served = vec![
        ("/window", framed(&page)),
        ("/control", html("", &framing("/bare"))),
        ("/bare", html("", &hostile)),
        ("/%zz", html("", "refused")),
        ("/", html("", "refused")),
        ("/xxx", html("", "refused")),
    ];
    scene.show("/window");
    let (home, origin) = (scene.home.path().to_owned(), scene.origin.clone());
    let at = scene.listener.local_addr().expect("an address");
    let calls = UdpSocket::bind(at).expect("the same port for calls");
    calls.set_nonblocking(true).expect("it does not wait");
    let told = listen(scene.listener, served);
    let window = open(&home);
    show_all_the_same(&window);
    let mut seen = Vec::new();
    while seen.last().is_none_or(|said| said != "ran") {
        seen.push(told.recv_timeout(PATIENCE).expect("the page's own script"));
    }
    thread::sleep(TIME_TO_ESCAPE);
    seen.extend(told.try_iter());
    seen.retain(|said| said != "/window" && said != "ran");
    assert!(seen.is_empty(), "the page got out: {seen:?}");
    let has_called = calls.recv(&mut [0; 64]).is_ok();
    assert!(
        !has_called || cfg!(target_os = "macos"),
        "the page made a call"
    );

    fs::write(home.join("window-url"), format!("{origin}/control")).expect("the address");
    let mut waits = vec![
        "fetch",
        "no-escape",
        "no-room",
        "no-post",
        "image",
        "script",
        "style",
        "socket",
        "beacon",
        "s/token/act",
        "neighbour",
        "top",
    ];
    let deadline = Instant::now() + TIME_TO_SHOW;
    while !waits.is_empty() {
        let said = told.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let said = said.unwrap_or_else(|_| panic!("without VEGA's rules it missed {waits:?}"));
        waits.retain(|what| said != format!("/leak/{what}"));
    }
}
