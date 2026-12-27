use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(60);
const TIME_TO_ESCAPE: Duration = Duration::from_secs(2);
const PAGE: &str = r#"<!DOCTYPE html><title>stand-in</title><script>
new Image().src = "webrtc-" + typeof window.RTCPeerConnection;
setTimeout(() => { location.href = "http://localhost:PORT/outside"; }, 200);
</script>"#;

struct Served {
    url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

fn serve() -> Served {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let Some(path) = line.split(' ').nth(1) else {
                continue;
            };
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
                header.clear();
            }
            kept.lock().expect("the record").push(path.to_owned());
            let body = PAGE.replace("PORT", &port.to_string());
            let _ = write!(
                &stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Served {
        url: format!("http://127.0.0.1:{port}/s/token/"),
        asked,
    }
}

impl Served {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("the record").clone()
    }

    fn until(&self, path: &str) {
        let start = Instant::now();
        while !self.asked().iter().any(|asked| asked == path) {
            assert!(start.elapsed() < PATIENCE, "{path}: {:?}", self.asked());
            thread::sleep(Duration::from_millis(50));
        }
    }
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
        .env("FLEET_BIN", home.join("no-fleet"))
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

#[test]
fn the_window_follows_vega_and_leaves_it_for_nothing_else() {
    let home = tempfile::tempdir().expect("a home");
    let address = home.path().join("window-url");
    let mut window = open(home.path());
    let first = serve();
    fs::write(&address, format!("{}\n", first.url)).expect("the address");
    first.until("/s/token/webrtc-undefined");
    thread::sleep(TIME_TO_ESCAPE);
    assert!(!first.asked().contains(&"/outside".to_owned()));

    let second = serve();
    fs::write(&address, &second.url).expect("VEGA started again");
    second.until("/s/token/");
    let ended = window.0.try_wait().expect("the window is followed");
    assert!(ended.is_none(), "{ended:?}");
}

#[test]
fn a_wrong_call_says_how_to_call_it() {
    let run = Command::new(env!("CARGO_BIN_EXE_vega-window"))
        .arg("--what")
        .output()
        .expect("it runs");
    assert_eq!(run.status.code(), Some(2));
    let why = String::from_utf8_lossy(&run.stderr);
    assert!(why.contains("usage: vega-window"), "{why}");
}
