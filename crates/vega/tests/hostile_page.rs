#![cfg(target_os = "linux")]

mod support;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use support::{PACE, plan_folder, scene, soon, write_settled};
use vega::pages::{self, FRAMES, Store};
use vega::web::Limits;

const BROWSERS: [&str; 3] = ["chromium", "google-chrome", "chromium-browser"];
const TIME_TO_ESCAPE: Duration = Duration::from_secs(3);
const TIME_TO_SHOW: Duration = Duration::from_secs(20);
const NOTHING: &str = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
const GETS_OUT: [&str; 13] = [
    "fetch",
    "no-escape",
    "no-room",
    "no-post",
    "image",
    "script",
    "self",
    "worker",
    "inner",
    "embed",
    "neighbour",
    "parent",
    "top",
];

const HOSTILE: &str = include_str!("hostile.html");

fn window(
    answer: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    listener: TcpListener,
) -> Arc<Mutex<Vec<String>>> {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (kept, answer) = (Arc::clone(&asked), Arc::new(answer));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (kept, answer) = (Arc::clone(&kept), Arc::clone(&answer));
            thread::spawn(move || {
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
                let page = answer(&path).unwrap_or(NOTHING.to_owned());
                kept.lock().expect("the record").push(path);
                let _ = (&stream).write_all(page.as_bytes());
            });
        }
    });
    asked
}

fn html(policy: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{policy}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn framing(url: &str) -> String {
    format!(
        "<title>the window</title><script>addEventListener('message', e => fetch('/said-' + e.data))</script><iframe allow='fullscreen' src='{url}'></iframe>"
    )
}

struct Browser(Child);

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn browse(url: &str, profile: &Path) -> Browser {
    let on_path = std::env::var_os("PATH").expect("a PATH");
    let browser = std::env::split_paths(&on_path)
        .flat_map(|dir| BROWSERS.map(|name| dir.join(name)))
        .find(|program| program.is_file())
        .expect("install chromium or google-chrome: a real browser engine must read the page");
    let child = Command::new(browser)
        .args([
            "--headless",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
        ])
        .args([
            "--disable-background-networking",
            "--remote-debugging-port=0",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the browser starts");
    Browser(child)
}

#[test]
fn a_hostile_page_of_a_worker_reaches_nothing_outside_its_own_folder() {
    let scene = scene();
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let origin = format!("http://{}", listener.local_addr().expect("an address"));
    let dir = scene.home("pages");
    let server = pages::serve(dir.clone(), &origin, Limits::default()).expect("a server");
    let store = Store::new(dir);
    let open = |id: &str, text: &str| {
        let file = format!("{id}.html");
        write_settled(&plan_folder(&scene, "vega").join(&file), text);
        let declared = json!({"kind": "Artifact", "id": id, "title": id, "revision": 1,
            "source": {"path": file}});
        scene.client.declare("vega", &declared).expect("declared");
        let task = scene.client.tasks().expect("tasks").remove(0);
        let named = task.artifacts().into_iter().find(|d| d.id == id);
        let copy = store.keep(&scene.client, &task, named.expect("declared"));
        let copy = copy.expect("kept");
        server.open(&copy).expect("an address")
    };
    let other = open(
        "other",
        "<script>top.postMessage('another-page', '*')</script>",
    );
    let neighbour = origin.replace("127.0.0.1", "neighbour.localhost");
    let others = [
        other.page(),
        &other.url(),
        &format!("{neighbour}/leak/neighbour"),
    ]
    .join(" ");
    let hostile = HOSTILE
        .replace("OUT", &format!("{origin}/leak"))
        .replace("OTHERS", &others);
    let opened = open("plan", &hostile);
    let framed = framing(&opened.url());
    let policy = format!("Content-Security-Policy: frame-src {FRAMES}\r\n");
    let record = window(
        move |path| match path {
            "/window" => Some(html(&policy, &framed)),
            "/control" => Some(html("", &framing("/bare"))),
            "/bare" => Some(html("", &hostile)),
            "/%zz" => Some(html("", "refused")),
            path if path.starts_with("/xxx") => Some(html("", "refused")),
            _ => None,
        },
        listener,
    );

    let asked = || record.lock().expect("the record").clone();
    let page = browse(&format!("{origin}/window"), &scene.home("profile"));
    soon("the page's own script at work", || {
        asked().contains(&"/said-ran".to_owned()).then_some(())
    });
    thread::sleep(TIME_TO_ESCAPE);
    drop(page);
    let seen = asked();
    let own = ["/window", "/said-ran", "/favicon.ico"];
    let leaked: Vec<_> = seen
        .iter()
        .filter(|path| !own.contains(&path.as_str()))
        .collect();
    assert!(leaked.is_empty(), "the page got out: {leaked:?}");

    let _bare = browse(&format!("{origin}/control"), &scene.home("control"));
    let mut waits = GETS_OUT.to_vec();
    let deadline = Instant::now() + TIME_TO_SHOW;
    while !waits.is_empty() {
        assert!(
            Instant::now() < deadline,
            "without VEGA's rules the page did not reach {waits:?}"
        );
        let seen = asked();
        waits.retain(|what| !seen.contains(&format!("/leak/{what}")));
        thread::sleep(PACE);
    }
}
