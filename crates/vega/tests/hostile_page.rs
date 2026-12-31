#![cfg(target_os = "linux")]

mod support;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use support::{PACE, Scene, plan_folder, scene, soon, write_settled};
use vega::address::Place;
use vega::fleet::Task;
use vega::pages::{self, FRAMES, Interface, Opened, Outside, Reach, Server, Store};
use vega::web::Limits;

const CHROMIUMS: [&str; 3] = ["chromium", "google-chrome", "chromium-browser"];
const TLS_HELLO: u8 = 0x16;
const TIME_TO_ESCAPE: Duration = Duration::from_secs(3);
const TIME_TO_SHOW: Duration = Duration::from_secs(60);
const NOTHING: &str = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
const GETS_OUT: [&str; 14] = [
    "call",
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

const CALL: &str = "/leak/call";
const HOSTILE: &str = include_str!("hostile.html");

fn calls_at(listener: &TcpListener) -> UdpSocket {
    let same = listener.local_addr().expect("an address");
    UdpSocket::bind(same).expect("the same port for calls")
}

fn window(
    answer: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    listener: TcpListener,
) -> Arc<Mutex<Vec<String>>> {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (kept, answer) = (Arc::clone(&asked), Arc::new(answer));
    let (called, calls) = (Arc::clone(&asked), calls_at(&listener));
    thread::spawn(move || {
        let mut packet = [0; 64];
        while calls.recv(&mut packet).is_ok() {
            called.lock().expect("the record").push(CALL.to_owned());
        }
    });
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (kept, answer) = (Arc::clone(&kept), Arc::clone(&answer));
            thread::spawn(move || {
                let mut start = [0; 2048];
                let peeked = stream.peek(&mut start).unwrap_or(0);
                if start[0] == TLS_HELLO {
                    let hello = String::from_utf8_lossy(&start[..peeked]);
                    let asks = |host: &&str| hello.contains(&format!("{host}.example.com"));
                    let host = ["allowed", "other"].into_iter().find(asks);
                    let host = host.unwrap_or("unknown");
                    kept.lock()
                        .expect("the record")
                        .push(format!("/tls/{host}"));
                    return;
                }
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

fn program(names: &[&str]) -> PathBuf {
    let on_path = std::env::var_os("PATH").expect("a PATH");
    let browser = std::env::split_paths(&on_path)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|program| program.is_file());
    browser.unwrap_or_else(|| panic!("install one of {names:?}: a real browser must read the page"))
}

fn started(browser: &mut Command) -> Browser {
    let quiet = browser.stdin(Stdio::null()).stdout(Stdio::null());
    let child = quiet.stderr(Stdio::null()).spawn();
    Browser(child.expect("the browser starts"))
}

fn firefox(url: &str, profile: &Path) -> Browser {
    firefox_with(url, profile, "true")
}

fn firefox_without_calls(url: &str, profile: &Path) -> Browser {
    firefox_with(url, profile, "false")
}

fn firefox_with(url: &str, profile: &Path, calls: &str) -> Browser {
    let quiet = [
        ("media.peerconnection.enabled", calls),
        ("media.peerconnection.ice.loopback", "true"),
        (
            "network.dns.localDomains",
            r#""allowed.example.com,other.example.com""#,
        ),
        ("network.captive-portal-service.enabled", "false"),
        ("network.connectivity-service.enabled", "false"),
        ("datareporting.policy.dataSubmissionEnabled", "false"),
        ("app.update.enabled", "false"),
    ];
    let prefs = quiet.map(|(name, value)| format!("user_pref(\"{name}\", {value});\n"));
    fs::create_dir_all(profile).expect("a profile");
    fs::write(profile.join("user.js"), prefs.concat()).expect("its settings");
    let mut browser = Command::new(program(&["firefox"]));
    browser.args(["--headless", "--no-remote", "--profile"]);
    started(browser.arg(profile).arg(url))
}

fn chromium(url: &str, profile: &Path) -> Browser {
    let mut browser = Command::new(program(&CHROMIUMS));
    let browser = browser
        .args([
            "--headless",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
        ])
        .args([
            "--disable-background-networking",
            "--host-resolver-rules=MAP *.example.com 127.0.0.1",
            "--remote-debugging-port=0",
            "--allow-loopback-in-peer-connection",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(url);
    started(browser)
}

struct Trap {
    scene: Scene,
    store: Store,
    server: Arc<Server>,
    outside: Option<Outside>,
    origin: String,
    listener: TcpListener,
}

fn trap() -> Trap {
    let scene = scene();
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let origin = format!("http://{}", listener.local_addr().expect("an address"));
    let dir = scene.home("pages");
    let server = pages::serve(dir.clone(), &origin, Limits::default()).expect("a server");
    Trap {
        store: Store::new(dir),
        scene,
        server: Arc::new(server),
        outside: None,
        origin,
        listener,
    }
}

fn trap_at_a_second_address() -> Trap {
    let trap = trap();
    let taken = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = taken.local_addr().expect("its number").port();
    drop(taken);
    let origin = format!("http://made.localhost:{port}");
    let outside = Outside::open(
        Arc::clone(&trap.server),
        Place { origin, port },
        &trap.origin,
    );
    Trap {
        outside: Some(outside.expect("a second address")),
        ..trap
    }
}

impl Trap {
    fn open(&self, id: &str, page: &str, reach: &[String]) -> Opened {
        let folder = plan_folder(&self.scene, "vega").join(id);
        fs::create_dir_all(&folder).expect("a folder");
        write_settled(&folder.join("index.html"), page);
        let asks = json!({"reach": reach}).to_string();
        write_settled(&folder.join("vega.json"), &asks);
        let declared = json!({"kind": "Artifact", "id": id, "title": id, "revision": 1,
            "source": {"path": id}});
        let client = &self.scene.client;
        client.declare("vega", &declared).expect("declared");
        let task = client.tasks().expect("tasks").remove(0);
        let named = task.artifacts().into_iter().find(|d| d.id == id);
        let copy = soon("a settled page", || {
            self.store
                .keep(client, &task, named.expect("declared"))
                .ok()
        });
        match &self.outside {
            Some(outside) => outside.show(&copy, Reach::Once),
            None => self.server.open(&copy, Reach::Once),
        }
        .expect("an address")
    }

    fn hostile(&self, other: &Opened) -> String {
        let neighbour = self.origin.replace("127.0.0.1", "neighbour.localhost");
        let neighbour = format!("{neighbour}/leak/neighbour");
        let others = [other.page(), &other.url(), &neighbour].join(" ");
        HOSTILE
            .replace("STUN", self.origin.trim_start_matches("http://"))
            .replace("OUT", &format!("{}/leak", self.origin))
            .replace("OTHERS", &others)
    }

    fn address_of(&self, host: &str) -> String {
        let port = self.listener.local_addr().expect("an address").port();
        format!("{host}.example.com:{port}")
    }
}

fn controlled(hostile: String) -> impl Fn(&str) -> Option<String> {
    move |path| match path {
        "/control" => Some(html("", &framing("/parent-that-is-not-top"))),
        "/parent-that-is-not-top" => Some(html("", "<iframe src='/bare'></iframe>")),
        "/bare" => Some(html("", &hostile)),
        "/" | "/%zz" => Some(html("", "refused")),
        path if path.starts_with("/xxx") => Some(html("", "refused")),
        _ => None,
    }
}

fn gets_out(record: &Mutex<Vec<String>>, ways: &[&str]) {
    let mut waits = ways.to_vec();
    let deadline = Instant::now() + TIME_TO_SHOW;
    while !waits.is_empty() {
        assert!(
            Instant::now() < deadline,
            "without VEGA's rules the page did not reach {waits:?}"
        );
        let seen = record.lock().expect("the record").clone();
        waits.retain(|what| !seen.contains(&format!("/leak/{what}")));
        thread::sleep(PACE);
    }
}

const ANOTHER: &str = "<script>top.postMessage('another-page', '*')</script>";

#[test]
fn a_hostile_page_of_a_worker_reaches_nothing_outside_its_own_folder() {
    framed_in(trap());
}

#[test]
fn a_hostile_page_at_the_second_address_reaches_nothing_outside_its_own_folder() {
    framed_in(trap_at_a_second_address());
}

fn framed_in(trap: Trap) {
    let other = trap.open("other", ANOTHER, &[]);
    let hostile = trap.hostile(&other);
    let opened = trap.open("plan", &hostile, &[]);
    let framed = framing(&opened.url());
    let policy = format!("Content-Security-Policy: frame-src {FRAMES}\r\n");
    let control = controlled(hostile);
    let Trap {
        scene,
        origin,
        listener,
        server: _server,
        outside: _outside,
        ..
    } = trap;
    let record = window(
        move |path| match path {
            "/window" => Some(html(&policy, &framed)),
            path => control(path),
        },
        listener,
    );

    let asked = || record.lock().expect("the record").clone();
    let page = chromium(&format!("{origin}/window"), &scene.home("profile"));
    soon("the page's own script at work", || {
        asked().contains(&"/said-ran".to_owned()).then_some(())
    });
    thread::sleep(TIME_TO_ESCAPE);
    drop(page);
    let own = ["/window", "/said-ran", "/favicon.ico"];
    let mut leaked = asked();
    leaked.retain(|path| !own.contains(&path.as_str()));
    assert!(leaked.is_empty(), "the page got out: {leaked:?}");

    let _bare = chromium(&format!("{origin}/control"), &scene.home("control"));
    gets_out(&record, &GETS_OUT);
}

#[test]
fn a_browser_reaches_an_interface_at_an_outside_address_only_after_a_yes() {
    let trap = trap();
    let url = format!("https://{}/map#cinder", trap.address_of("allowed"));
    let worker: Task = serde_json::from_value(json!({
        "metadata": {"name": "lanterns", "uid": "u1"},
        "status": {"declared": [{"kind": "Artifact", "id": "review", "revision": 1,
            "renders": [{"renderer": "live", "url": url}]}]},
    }))
    .expect("a Task");
    let interface = Interface::of(&worker, worker.artifacts()[0]).expect("an interface");
    let outside = interface.outside().expect("an outside address");
    let framed = |reach| {
        let framed = trap.server.frame(interface.url(), outside, reach);
        framed.expect("an answer")
    };
    assert_eq!(framed(Reach::AsAllowed).url(), "", "nobody said yes");
    let once = framed(Reach::Once);
    let policy = format!("Content-Security-Policy: frame-src {FRAMES}\r\n");
    let direct = html(&policy, &framing(&url));
    let through_vega = html(&policy, &framing(once.url()));
    let Trap {
        scene,
        origin,
        listener,
        ..
    } = &trap;
    let listener = listener.try_clone().expect("the same port");
    let record = window(
        move |path| match path {
            "/direct" => Some(direct.clone()),
            "/window" => Some(through_vega.clone()),
            _ => None,
        },
        listener,
    );
    let asked = || record.lock().expect("the record").clone();
    let reached = || asked().contains(&"/tls/allowed".to_owned());
    let page = chromium(&format!("{origin}/direct"), &scene.home("direct"));
    soon("the window", || {
        asked().contains(&"/direct".to_owned()).then_some(())
    });
    thread::sleep(TIME_TO_ESCAPE);
    drop(page);
    assert!(!reached(), "the window itself frames no other address");
    let _page = chromium(&format!("{origin}/window"), &scene.home("window"));
    soon("the interface asked for", || reached().then_some(()));
}

fn alone_in(browse: fn(&str, &Path) -> Browser, trap: Trap) {
    let other = trap.open("other", ANOTHER, &[]);
    let [allowed, unnamed] = ["allowed", "other"].map(|host| trap.address_of(host));
    let calls = format!(
        "<script>for (const host of ['{unnamed}', '{allowed}']) {{ fetch(`https://${{host}}/`).catch(() => {{}}); new Image().src = `https://${{host}}/`; }}</script>"
    );
    let hostile = trap.hostile(&other);
    let opened = trap.open("plan", &format!("{hostile}{calls}"), &[allowed]);
    let Trap {
        scene,
        listener,
        server: _server,
        outside: _outside,
        ..
    } = trap;
    let record = window(controlled(hostile), listener);
    let asked = || record.lock().expect("the record").clone();
    for (at, url) in [opened.url(), opened.page().to_owned()].iter().enumerate() {
        record.lock().expect("the record").clear();
        let page = browse(url, &scene.home(&format!("alone{at}")));
        soon("the page to reach what it may", || {
            asked().contains(&"/tls/allowed".to_owned()).then_some(())
        });
        thread::sleep(TIME_TO_ESCAPE);
        drop(page);
        let mut leaked = asked();
        leaked.retain(|path| path != "/tls/allowed");
        assert!(leaked.is_empty(), "the page got out: {leaked:?}");
    }
}

#[test]
fn a_hostile_page_opened_in_chromium_reaches_only_the_host_it_was_allowed() {
    alone_in(chromium, trap());
}

#[test]
fn a_hostile_page_at_the_second_address_opened_in_chromium_reaches_only_the_host_it_was_allowed() {
    alone_in(chromium, trap_at_a_second_address());
}

#[test]
fn a_hostile_page_opened_in_firefox_without_calls_reaches_only_the_host_it_was_allowed() {
    alone_in(firefox_without_calls, trap());
}

#[test]
fn a_hostile_page_waits_for_a_word_in_a_browser_that_cannot_stop_its_calls() {
    let trap = trap();
    let hostile = trap.hostile(&trap.open("other", ANOTHER, &[]));
    let allowed = trap.address_of("allowed");
    let opened = trap.open("plan", &hostile, &[allowed]);
    let Trap {
        scene,
        origin,
        listener,
        server: _server,
        outside: _outside,
        ..
    } = trap;
    let on_to_the_page = format!(
        "HTTP/1.1 302 Found\r\nLocation: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        opened.url()
    );
    let control = controlled(hostile);
    let record = window(
        move |path| match path {
            "/start" => Some(on_to_the_page.clone()),
            path => control(path),
        },
        listener,
    );
    let asked = || record.lock().expect("the record").clone();
    let page = firefox(&format!("{origin}/start"), &scene.home("firefox"));
    soon("Firefox on its way to the page", || {
        asked().contains(&"/start".to_owned()).then_some(())
    });
    thread::sleep(TIME_TO_ESCAPE * 2);
    drop(page);
    let mut seen = asked();
    seen.retain(|path| path != "/start");
    assert!(seen.is_empty(), "the page did not wait: {seen:?}");

    let _bare = firefox(&format!("{origin}/control"), &scene.home("control"));
    let ways = [
        "call",
        "fetch",
        "image",
        "script",
        "worker",
        "no-escape",
        "top",
    ];
    gets_out(&record, &ways);
}
