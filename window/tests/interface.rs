#![cfg(target_os = "linux")]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vega::pages::{FRAMES, SANDBOX};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const PATIENCE: Duration = Duration::from_secs(120);
const INTERFACE: &str = include_str!("rich/interface.html");
const FIELD: (i16, i16) = (300, 150);
const SHIFT: u32 = 0xffe1;
const BETWEEN_KEYS: Duration = Duration::from_millis(40);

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

struct Person {
    screen: RustConnection,
    root: u32,
}

impl Person {
    fn at_a_virtual_screen() -> Self {
        let (screen, at) = x11rb::connect(None).expect("a screen: run this with xvfb-run");
        let root = screen.setup().roots[at].root;
        let managed = screen
            .intern_atom(false, b"_NET_SUPPORTING_WM_CHECK")
            .expect("asked")
            .reply()
            .expect("an atom");
        let manager = screen
            .get_property(false, root, managed.atom, AtomEnum::ANY, 0, 1)
            .expect("asked")
            .reply()
            .expect("a property");
        assert_eq!(
            manager.value_len, 0,
            "this test types: run it with xvfb-run, not on the screen of a person"
        );
        Self { screen, root }
    }

    fn does(&self, event: u8, detail: u8, (x, y): (i16, i16)) {
        self.screen
            .xtest_fake_input(event, detail, 0, self.root, x, y, 0)
            .expect("asked")
            .check()
            .expect("the screen takes it");
        thread::sleep(BETWEEN_KEYS);
    }

    fn presses(&self, at: (i16, i16)) {
        self.does(MOTION_NOTIFY_EVENT, 0, at);
        self.does(BUTTON_PRESS_EVENT, 1, at);
        self.does(BUTTON_RELEASE_EVENT, 1, at);
    }

    fn strikes(&self, sign: u32) {
        let setup = self.screen.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let keys = self
            .screen
            .get_keyboard_mapping(first, last - first + 1)
            .expect("asked")
            .reply()
            .expect("the keys");
        let width = usize::from(keys.keysyms_per_keycode);
        let mut rows = keys.keysyms.chunks(width);
        let at = rows.position(|row| row.first() == Some(&sign));
        let key = first + u8::try_from(at.expect("a key")).expect("a keycode");
        self.does(KEY_PRESS_EVENT, key, (0, 0));
        self.does(KEY_RELEASE_EVENT, key, (0, 0));
    }

    fn types(&self, word: &str) {
        word.bytes().for_each(|letter| self.strikes(letter.into()));
    }

    fn waits_until_keys_are_heard(&self, told: &Receiver<String>) {
        let start = Instant::now();
        while told.recv_timeout(Duration::from_secs(1)).is_err() {
            assert!(start.elapsed() < PATIENCE, "the field never heard a key");
            self.strikes(SHIFT);
        }
    }
}

fn film() -> Vec<u8> {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("film.webm");
    let made = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x120:rate=10:duration=20")
        .arg(&file)
        .stdin(Stdio::null())
        .status()
        .expect("install ffmpeg: it makes the film of this test");
    assert!(made.success(), "ffmpeg made no film");
    fs::read(file).expect("the film")
}

struct Server {
    film: Vec<u8>,
    saved: Mutex<String>,
}

impl Server {
    fn answer(&self, mut stream: TcpStream, tell: &Sender<String>) {
        let mut reader = BufReader::new(stream.try_clone().expect("a stream"));
        let mut asked = String::new();
        let mut line = String::new();
        while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
            asked.push_str(&line);
            line.clear();
        }
        let header = |name: &str| {
            let named = |line: &&str| line.to_ascii_lowercase().starts_with(name);
            let line = asked.lines().find(named)?;
            Some(line.split_once(": ")?.1.to_owned())
        };
        let path = asked.split(' ').nth(1).unwrap_or_default();
        let (status, kind, body) = if asked.starts_with("PUT ") {
            let length = header("content-length").and_then(|size| size.parse().ok());
            let mut body = vec![0; length.unwrap_or_default()];
            reader.read_exact(&mut body).expect("the entry");
            let entry = String::from_utf8(body).expect("text");
            self.saved.lock().expect("the entries").clone_from(&entry);
            let _ = tell.send(format!("saved {entry}"));
            ("204 No Content".to_owned(), "text/plain", Vec::new())
        } else if let Some(said) = path.strip_prefix("/said-") {
            let _ = tell.send(said.replace("%20", " ").replace("%3D", "="));
            ("204 No Content".to_owned(), "text/plain", Vec::new())
        } else if path == "/saved" {
            let saved = self.saved.lock().expect("the entries").clone();
            ("200 OK".to_owned(), "text/plain", saved.into_bytes())
        } else if path == "/film.webm" {
            let size = self.film.len();
            let range = header("range").unwrap_or_default();
            let (from, to) = range
                .trim_start_matches("bytes=")
                .split_once('-')
                .unwrap_or(("0", ""));
            let from: usize = from.parse().unwrap_or_default();
            let to = to.parse().map_or(size - 1, |to: usize| to.min(size - 1));
            let part = self.film.get(from..=to).unwrap_or_default().to_vec();
            let status = format!(
                "206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {from}-{to}/{size}"
            );
            (status, "video/webm", part)
        } else {
            let page = INTERFACE.as_bytes().to_vec();
            ("200 OK".to_owned(), "text/html", page)
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(&[head.as_bytes(), &body].concat());
    }
}

fn serve() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    let server = Arc::new(Server {
        film: film(),
        saved: Mutex::default(),
    });
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (server, tell) = (Arc::clone(&server), tell.clone());
            thread::spawn(move || server.answer(stream, &tell));
        }
    });
    (address, told)
}

fn window_around(interface: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut asked = String::new();
            let _ = reader.read_line(&mut asked);
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
                header.clear();
            }
            let name = asked.split(['/', ' ']).nth(2).unwrap_or_default();
            let page = format!(
                "<!DOCTYPE html><title>the window</title><style>body {{ margin: 0; }}</style><iframe style='border:0;width:100%;height:700px' sandbox='{SANDBOX}' allow='fullscreen' referrerpolicy='no-referrer' src='{interface}/#{name}'></iframe>"
            );
            let _ = write!(
                &stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Security-Policy: frame-src {FRAMES}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                page.len()
            );
        }
    });
    address
}

fn hears(told: &Receiver<String>, last: &str) -> Vec<String> {
    let mut all = Vec::new();
    while all.last().is_none_or(|said| said != last) {
        let said = told.recv_timeout(PATIENCE);
        all.push(said.unwrap_or_else(|_| panic!("never heard “{last}” after {all:?}")));
    }
    all
}

#[test]
fn an_interface_works_in_the_window_as_in_a_browser_and_keeps_what_was_typed() {
    let person = Person::at_a_virtual_screen();
    let (interface, told) = serve();
    let home = tempfile::tempdir().expect("a home");
    let window = window_around(interface);
    let show = |name: &str| {
        let address = format!("{window}/{name}");
        fs::write(home.path().join("window-url"), address).expect("the address");
    };
    show("cinder");
    let _window = open(home.path());
    let first = hears(&told, "ready to type");
    let expected = [
        "name cinder",
        "kept  null ",
        "film at 15",
        "referrer ",
        "ready to type",
    ];
    assert_eq!(first, expected, "a line with “got” is a way out");

    person.presses(FIELD);
    person.waits_until_keys_are_heard(&told);
    person.types("violet");
    hears(&told, "saved violet");

    show("ember");
    let second = hears(&told, "ready to type");
    assert_eq!(second[0], "name ember");
    assert_eq!(second[1], "kept violet before seen=yes");
}
