mod support;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use support::{PATIENCE, Scene, plan_folder, scene, soon, write_settled};
use vega::address::Place;
use vega::fleet::{Board, Task};
use vega::follow::{self, Loaded, Reader, Shown};
use vega::pages::{self, Interface, Opened, Outside, Reach, Server, Store};
use vega::web::Limits;

const FRAME: &str = "http://127.0.0.1:9";

struct Pages {
    scene: Scene,
    store: Store,
    server: Arc<Server>,
}

fn pages_of(files: &[(&str, &str)], source: &str) -> Pages {
    let scene = scene();
    let uid = task(&scene, "vega").metadata.uid;
    scene
        .client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": "exporter", "labels": {
                "gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": uid}},
            "spec": {"harness": "claude", "brief": "Export.", "workspace": [], "dispatch": true}}))
        .expect("a worker");
    scene.client.reconcile().expect("the store reconciles");
    let folder = plan_folder(&scene, "exporter");
    for (name, text) in files {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        write_settled(&file, text);
    }
    let store = Store::new(scene.home("pages"));
    let server = pages::serve(scene.home("pages"), FRAME, Limits::default()).expect("a server");
    let pages = Pages {
        scene,
        store,
        server: Arc::new(server),
    };
    pages.declare(1, source);
    pages
}

fn task(scene: &Scene, name: &str) -> Task {
    let tasks = scene.client.tasks().expect("tasks");
    tasks
        .into_iter()
        .find(|t| t.name() == name)
        .expect("the Task")
}

impl Pages {
    fn declare(&self, revision: u64, source: &str) {
        self.scene
            .client
            .declare(
                "exporter",
                &json!({"kind": "Artifact", "id": "plan", "title": "Plan", "revision": revision,
                    "source": {"path": source}}),
            )
            .expect("an Artifact");
    }

    fn keep(&self) -> Result<String, pages::Error> {
        soon("a settled source", || match self.keep_now() {
            Err(pages::Error::Unsettled) => None,
            kept => Some(kept),
        })
    }

    fn keep_now(&self) -> Result<String, pages::Error> {
        let worker = task(&self.scene, "exporter");
        let latest = worker.artifacts()[0].clone();
        let copy = self.store.keep(&self.scene.client, &worker, &latest)?;
        Ok(self.server.url(&copy))
    }

    fn open(&self) -> Opened {
        self.open_to(Reach::AsAllowed)
    }

    fn open_to(&self, reach: Reach) -> Opened {
        self.server.open(&self.copy(), reach).expect("an address")
    }

    fn outside(&self) -> Outside {
        let taken = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = taken.local_addr().expect("its number").port();
        drop(taken);
        let origin = format!("http://made.localhost:{port}");
        let place = Place { origin, port };
        Outside::open(Arc::clone(&self.server), place, FRAME, Instant::now())
            .expect("a second address")
    }

    fn copy(&self) -> pages::Copy {
        self.keep().expect("kept");
        let worker = task(&self.scene, "exporter");
        let copy = self.store.find(&worker, worker.artifacts()[0]);
        copy.expect("a name").expect("a copy")
    }

    fn reader(&self) -> Reader {
        Reader {
            client: Arc::clone(&self.scene.client),
            parent: "vega".to_owned(),
            store: self.store.clone(),
            pages: Arc::clone(&self.server),
        }
    }

    fn worker_folder(&self) -> PathBuf {
        plan_folder(&self.scene, "exporter")
    }
}

fn get(url: &str) -> (u16, String, String) {
    let rest = url.strip_prefix("http://").expect("a local address");
    let (host, path) = rest.split_once('/').expect("a path");
    let mut stream = TcpStream::connect(host).expect("the pages are served");
    stream.set_read_timeout(Some(PATIENCE)).expect("a timeout");
    let asked = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(asked.as_bytes())
        .expect("the request goes");
    let mut all = String::new();
    stream.read_to_string(&mut all).expect("an answer");
    let (head, body) = all.split_once("\r\n\r\n").expect("a head");
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    (status.expect("a status"), head.to_owned(), body.to_owned())
}

#[test]
fn a_page_is_served_as_declared_after_its_worker_changed_or_removed_it() {
    let pages = pages_of(
        &[("site/index.html", "<h1>one</h1>"), ("site/js/a.js", "1")],
        "site",
    );
    let first = pages.keep().expect("kept");
    assert_eq!(get(&first).2, "<h1>one</h1>");
    assert_eq!(get(&format!("{first}js/a.js")).0, 200);

    let folder = pages.worker_folder().join("site");
    write_settled(&folder.join("index.html"), "<h1>two</h1>");
    assert_eq!(get(&pages.keep().expect("kept")).2, "<h1>one</h1>");
    pages.declare(2, "site");
    let second = pages.keep().expect("kept");
    fs::remove_dir_all(folder).expect("the worker cleans up");
    assert_eq!(get(&second).2, "<h1>two</h1>");
    assert_eq!(get(&first).2, "<h1>one</h1>");
}

#[test]
fn a_store_that_was_deleted_is_made_again_while_the_source_is_there() {
    let pages = pages_of(&[("plan.md", "# Plan")], "plan.md");
    let url = pages.keep().expect("kept");
    fs::remove_dir_all(pages.scene.home("pages")).expect("deleted by hand");
    assert_eq!(get(&url).0, 404);
    assert_eq!(pages.keep().expect("kept again"), url);
    assert_eq!(get(&url).2, "# Plan");
}

#[test]
fn a_page_reaches_its_own_folder_and_nothing_else() {
    let pages = pages_of(
        &[
            ("site/index.html", "<p>page</p>"),
            ("site/.env", "hidden"),
            ("secret.txt", "secret"),
        ],
        "site",
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        pages.worker_folder().join("secret.txt"),
        pages.worker_folder().join("site").join("link.txt"),
    )
    .expect("a link");
    let url = pages.keep().expect("kept");
    for outside in [
        "../../secret.txt",
        "..%2F..%2Fsecret.txt",
        "..%5Csecret.txt",
        "%2Fetc%2Fpasswd",
        ".env",
        "link.txt",
        "absent.html",
    ] {
        assert_eq!(get(&format!("{url}{outside}")).0, 404, "{outside}");
    }
    let token = url.split('/').nth(3).expect("a token");
    assert_eq!(get(&url.replace(token, &"0".repeat(32))).0, 404);
    assert_eq!(get(&url.replace("/plan/r1/", "/plan/r2/")).0, 404);
}

fn ask(url: &str, headers: &str) -> (u16, String, Vec<u8>) {
    let rest = url.strip_prefix("http://").expect("a local address");
    let (host, path) = rest.split_once('/').expect("a path");
    let port = host.rsplit(':').next().expect("a port");
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).expect("it is served");
    stream.set_read_timeout(Some(PATIENCE)).expect("a timeout");
    let asked = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n{headers}\r\n");
    stream.write_all(asked.as_bytes()).expect("it is asked");
    let mut all = Vec::new();
    stream.read_to_end(&mut all).expect("an answer");
    let end = all.windows(4).position(|four| four == b"\r\n\r\n");
    let body = all.split_off(end.expect("a head") + 4);
    let head = String::from_utf8(all).expect("a head");
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    (status.expect("a status"), head, body)
}

const SHOWN: &str = "Accept: text/html,*/*\r\n";

#[test]
fn an_open_page_runs_with_no_way_out_and_its_port_closes_with_it() {
    let pages = pages_of(&[("page.html", "<p>page</p>")], "page.html");
    let (one, other) = (pages.open(), pages.open());
    let port = |url: &str| url.rsplit(':').next().map(str::to_owned);
    assert_ne!(port(&one.url()), port(&other.url()));

    let policy = |url: &str| {
        let (status, head, _) = ask(url, SHOWN);
        assert_eq!(status, 200, "{url}");
        let named = |line: &str| {
            line.strip_prefix("Content-Security-Policy: ")
                .map(str::to_owned)
        };
        head.lines().find_map(named).expect("a policy")
    };
    let own = one.page().trim_end_matches("/page.html");
    let rules = policy(one.page());
    for want in [
        "sandbox allow-scripts allow-same-origin allow-forms;".to_owned(),
        format!("default-src {own} data: blob: 'unsafe-inline' 'unsafe-eval';"),
        format!("form-action {own};"),
        format!(
            "frame-ancestors {own} {} {FRAME}",
            one.url().trim_end_matches('/')
        ),
    ] {
        assert!(rules.contains(&want), "{rules} lacks {want}");
    }
    let held = policy(&one.url());
    assert!(held.contains(&format!("frame-src {own};")), "{held}");

    let place = one.page().replace(own, "");
    let stranger = other.url().trim_end_matches('/').replace("http://", "");
    let mixed = format!("http://{}{place}", stranger.replace(':', ".x:"));
    assert_eq!(ask(&mixed, SHOWN).0, 403, "a name that is not its own");
    assert_eq!(ask(one.page(), "Service-Worker: script\r\n").0, 404);

    let at = format!(
        "127.0.0.1:{}",
        port(&one.url()).expect("a port").trim_end_matches('/')
    );
    drop(one);
    assert!(
        TcpStream::connect(at).is_err(),
        "a closed page still listens"
    );
    assert_eq!(ask(other.page(), SHOWN).0, 200);
}

#[test]
fn every_answer_of_a_page_carries_its_rules() {
    let pages = pages_of(&[("site/index.html", "<p>page</p>")], "site");
    let page = pages.open();
    let long = "x".repeat(20 << 10);
    for (path, headers, status) in [
        ("", SHOWN, 200),
        ("absent.txt", "", 404),
        ("%zz", "", 400),
        (long.as_str(), "", 431),
        ("", "Transfer-Encoding: chunked\r\n", 411),
        ("", "Content-Length: 99999999\r\n", 413),
        ("", "Service-Worker: script\r\n", 404),
        ("", "Range: bytes=99-\r\n", 416),
    ] {
        let (got, head, _) = ask(&format!("{}{path}", page.page()), headers);
        assert_eq!(got, status, "{headers}{}", path.get(..9).unwrap_or(path));
        assert!(
            head.contains("Content-Security-Policy: sandbox allow-scripts"),
            "{head}"
        );
    }
}

#[test]
fn a_page_reaches_the_hosts_it_names_only_once_it_may() {
    let page = ("site/index.html", "<p>page</p>");
    let asks = ("site/vega.json", r#"{"reach": ["api.example.com"]}"#);
    let pages = pages_of(&[page, asks], "site");
    let policy = |opened: &Opened| ask(opened.page(), "").1;
    let hosts = |opened: &Opened| (opened.reaches().to_vec(), opened.asks().to_vec());
    let api = || vec!["api.example.com".to_owned()];

    let first = pages.open();
    assert_eq!(hosts(&first), (vec![], api()));
    assert!(!policy(&first).contains("example.com"));
    let once = pages.open_to(Reach::Once);
    assert_eq!(hosts(&once), (api(), vec![]));
    assert!(policy(&once).contains("https://api.example.com wss://api.example.com; frame-src"));
    let connections = r#"(response-origin "https://api.example.com/*" "wss://api.example.com/*")"#;
    assert!(policy(&once).contains(&format!("Connection-Allowlist: {connections}")));
    assert_eq!(hosts(&pages.open()), (vec![], api()));

    pages.open_to(Reach::ForTask);
    let more = r#"{"reach": ["api.example.com", "tiles.example.com:8443"]}"#;
    write_settled(&pages.worker_folder().join("site/vega.json"), more);
    pages.declare(2, "site");
    let next = pages.open();
    assert_eq!(
        hosts(&next),
        (api(), vec!["tiles.example.com:8443".to_owned()])
    );
    pages.open_to(Reach::Never);
    assert_eq!(pages.open().reaches(), [""; 0]);
}

#[test]
fn a_page_whose_wish_cannot_be_read_says_so() {
    let page = ("site/index.html", "<p>page</p>");
    let pages = pages_of(&[page, ("site/vega.json", r#"{"reach": ["*"]}"#)], "site");
    let opened = pages.open_to(Reach::ForTask);
    assert!(
        opened
            .mistake()
            .is_some_and(|why| why.contains("vega.json"))
    );
    assert_eq!((opened.reaches().len(), opened.asks().len()), (0, 0));
}

#[cfg(unix)]
#[test]
fn a_pipe_in_the_place_of_a_file_is_refused_and_not_waited_for() {
    use std::process::Command;

    let pages = pages_of(&[("plan.html", "<p>one</p>")], "plan.html");
    pages.keep().expect("kept");
    let file = pages.worker_folder().join("plan.html");
    fs::remove_file(&file).expect("removed");
    let made = Command::new("mkfifo").arg(&file).status();
    assert!(made.expect("mkfifo runs").success());
    let old = ["-d", "2020-01-01"];
    let aged = Command::new("touch").args(old).arg(&file).status();
    assert!(aged.expect("touch runs").success());
    pages.declare(2, "plan.html");
    let (told, answer) = mpsc::channel();
    thread::spawn(move || told.send(pages.keep_now().is_err()));
    let refused = answer.recv_timeout(Duration::from_secs(10));
    assert_eq!(refused, Ok(true), "VEGA waits for the pipe");
}

#[test]
fn an_interface_is_at_this_machine_or_at_an_https_name() {
    let at = |url: &str| Interface::at(url).map(|shown| shown.url().to_owned());
    for (declared, shown) in [
        ("http://127.0.0.1:18744/#a", "http://127.0.0.1:18744/#a"),
        ("http://localhost:18744?b=1", "http://127.0.0.1:18744/?b=1"),
        ("http://localhost", "http://127.0.0.1:80/"),
        ("https://Lanterns.example/#a", "https://Lanterns.example/#a"),
        ("https://lanterns.lan:8443", "https://lanterns.lan:8443"),
    ] {
        assert_eq!(at(declared).as_deref(), Some(shown), "{declared}");
    }
    for other in [
        "https://127.0.0.1:18744/",
        "https://localhost/",
        "https://vega.localhost/",
        "https://lanterns/",
        "https://me@lanterns.example/",
        "https://lanterns.example:443@evil.example/",
        "https://lanterns.example\\@evil.example/",
        "https://lanterns.example;script-src/",
        "https://*.example/",
        "https://[::1]/",
        "https://lanterns.example:0/",
        "http://lanterns.example/",
        "http://127.0.0.1.lanterns.example/",
        "http://127.0.0.1@lanterns.example/",
        "http://127.0.0.1:80@lanterns.example/",
        "http://lanterns.example\\@127.0.0.1/",
        "http://127.0.0.1:80\\@lanterns.example/",
        "http://x.localhost:18744/",
        "http://127.1:18744/",
        "http://127.0.0.1:0/",
        "http://127.0.0.1:/",
        "http://127.0.0.1:99999/",
        "http://127.0.0.1:+80/",
        "http://0.0.0.0:18744/",
        "javascript:alert(1)",
        "",
    ] {
        assert_eq!(at(other), None, "{other}");
    }
}

#[test]
fn an_outside_address_is_named_as_a_browser_names_it() {
    for (declared, host) in [
        ("https://Lanterns.example:443/#a", "lanterns.example"),
        ("https://lanterns.example?b=1", "lanterns.example"),
        ("https://lanterns.example:08443/", "lanterns.example:8443"),
    ] {
        let interface = Interface::at(declared).expect("an interface");
        let outside = interface.outside().expect("an outside address");
        assert!(outside.is_at(host), "{declared}");
        assert!(!outside.is_at("example"), "{declared}");
    }
}

#[test]
fn the_interface_of_a_worker_on_another_host_stays_a_link() {
    let pages = pages_of(&[("plan.html", "<p>plan</p>")], "plan.html");
    let shown = |spec: Value, session: Value, workspace: Value| {
        let url = "http://127.0.0.1:18744/";
        let worker: Task = serde_json::from_value(json!({
            "metadata": {"name": "lanterns", "uid": "u1"},
            "spec": spec,
            "status": {"session": session, "workspace": workspace, "declared": [{"kind": "Artifact",
                "id": "review", "revision": 1, "renders": [{"renderer": "live", "url": url}]}]},
        }))
        .expect("a Task");
        let board = Board {
            workers: vec![worker],
            ..Board::default()
        };
        let one = pages.reader().read(board, &[]).artifacts.remove(0);
        assert_eq!(one.links, [url]);
        one.live.is_some()
    };
    let on = |host: &str| json!({"host": host, "dirs": []});
    let unsaid = || json!({});
    for here in ["local", "runtime-mux/local"] {
        assert!(shown(unsaid(), on(here), on(here)), "{here}");
        assert!(shown(unsaid(), on(here), Value::Null), "{here}");
        assert!(shown(on(here), Value::Null, Value::Null), "{here}");
    }
    let far = || on("runtime-mux/far");
    assert!(!shown(unsaid(), far(), far()));
    assert!(!shown(far(), Value::Null, Value::Null));
    assert!(
        !shown(unsaid(), far(), Value::Null),
        "a TaskConfig chose it"
    );
}

fn serving(facts: &Value) -> Task {
    serde_json::from_value(json!({
        "metadata": {"name": "lanterns", "uid": "u1"}, "status": {"declared": facts},
    }))
    .expect("a Task")
}

fn interface(revision: u64, more: &Value) -> Value {
    let mut fact = json!({"kind": "Artifact", "id": "review", "revision": revision,
        "renders": [{"renderer": "live", "url": "http://127.0.0.1:18744/"}]});
    let fields = fact.as_object_mut().expect("an object");
    fields.extend(more.as_object().expect("an object").clone());
    fact
}

#[test]
fn an_interface_is_in_use_until_you_are_done_with_its_last_revision() {
    let home = tempfile::tempdir().expect("a folder");
    let store = Store::new(home.path().join("pages"));
    let first = serving(&json!([interface(1, &json!({}))]));
    let second = serving(&json!([interface(1, &json!({})), interface(2, &json!({}))]));
    assert!(store.is_in_use(&first));
    store.finish(&first, "review", 1).expect("kept");
    let file = home.path().join("pages/lanterns.u1/review/done");
    assert_eq!(fs::read_to_string(&file).expect("the file").trim(), "1");
    assert!(!store.is_in_use(&first));
    assert!(store.is_in_use(&second), "a new revision is served again");
    store.resume(&first, "review").expect("taken back");
    store.resume(&first, "review").expect("twice is once");
    assert!(store.is_in_use(&first));
    fs::write(&file, "soon").expect("written");
    assert!(store.is_in_use(&first), "VEGA cannot tell");
    let page = json!([{"kind": "Artifact", "id": "plan", "revision": 1}]);
    assert!(!store.is_in_use(&serving(&page)));
    let at = |url: &str| {
        let renders = json!({"renders": [{"renderer": "live", "url": url}]});
        serving(&json!([interface(1, &renders)]))
    };
    fs::remove_file(&file).expect("nothing done");
    let outside = at("https://lanterns.example/");
    assert!(store.is_in_use(&outside), "it may be open in a browser");
    store.finish(&outside, "review", 1).expect("kept");
    assert!(!store.is_in_use(&outside));
    let link = at("https://192.0.2.7/");
    assert!(
        !store.is_in_use(&link),
        "it is a link, with nothing to be done with"
    );
    let unread = json!([{"kind": "Artifact", "id": "plan", "revision": 1, "renders": "live"}]);
    assert!(store.is_in_use(&serving(&unread)), "VEGA cannot tell");
}

#[test]
fn the_files_an_interface_saved_are_all_named_or_none_is() {
    let saved = |facts: &Value| pages::saved_files(&serving(facts), "review");
    let names = |named: &[&str]| named.iter().map(PathBuf::from).collect::<BTreeSet<_>>();
    assert_eq!(
        saved(&json!([interface(1, &json!({}))])).expect("none"),
        names(&[])
    );
    let moved = json!([
        interface(1, &json!({"live": {"saved": ["review/saved.json"]}})),
        interface(2, &json!({"live": {"saved": ["review/new.json"]}})),
    ]);
    assert_eq!(
        saved(&moved).expect("both"),
        names(&["review/saved.json", "review/new.json"])
    );
    for wrong in [
        json!({"saved": "review/saved.json"}),
        json!({"saved": ["/etc/hosts"]}),
        json!({"saved": ["../saved.json"]}),
        json!({"saved": [""]}),
        json!("review/saved.json"),
        json!({"save": ["review/saved.json"]}),
    ] {
        let facts = json!([interface(1, &json!({"live": wrong}))]);
        assert!(saved(&facts).is_err(), "{facts}");
    }
}

#[test]
fn a_page_cannot_ask_for_this_machine_its_network_or_every_host() {
    let folder = tempfile::tempdir().expect("a folder");
    let asks = |hosts: &str| {
        let text = format!(r#"{{"reach": [{hosts}]}}"#);
        fs::write(folder.path().join("vega.json"), text).expect("written");
        pages::asked_by(folder.path())
    };
    assert_eq!(asks(r#""api.example.com""#).expect("a host").len(), 1);
    for wrong in [
        "*",
        "*.example.com",
        "localhost",
        "x.localhost",
        "127.0.0.1",
        "[::1]",
        "0x7f.1",
        "nas",
        "nas.local",
        "router.lan",
        "db.internal",
        "https://example.com",
        "example.com/x",
        "example.com;",
        "example.com 'unsafe-inline'",
        "example.com:0",
        "example.com:+443",
        "example.com:x",
        "Example.com",
        "a..com",
        "",
        "example.com.",
    ] {
        assert!(asks(&format!("{wrong:?}")).is_err(), "{wrong}");
    }
    let nine = [r#""a.example.com""#; 9].join(",");
    assert!(asks(&nine).is_err());
}

#[test]
fn a_reader_who_pauses_gets_every_byte_and_one_whose_page_closes_is_let_go() {
    let film: String = (0..2_000_000)
        .map(|n| char::from(b'a' + (n % 23) as u8))
        .collect();
    let film = film.repeat(4);
    let files = [
        ("site/index.html", "<p>page</p>"),
        ("site/film.mp4", film.as_str()),
    ];
    let pages = pages_of(&files, "site");
    let copy = pages.copy();
    let hurried = Limits {
        patience: Duration::from_millis(200),
        ..Limits::default()
    };
    let server = pages::serve(pages.scene.home("pages"), FRAME, hurried).expect("a server");
    let page = server.open(&copy, Reach::AsAllowed).expect("an address");
    let start = |page: &Opened| {
        let address = page.page().trim_start_matches("http://");
        let (host, path) = address.split_once('/').expect("a path");
        let port = host.rsplit(':').next().expect("a port");
        let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).expect("it is served");
        stream.set_read_timeout(Some(PATIENCE)).expect("a timeout");
        write!(
            stream,
            "GET /{path}film.mp4 HTTP/1.1\r\nHost: {host}\r\n\r\n"
        )
        .expect("asked");
        thread::sleep(Duration::from_secs(1));
        stream
    };
    let mut all = Vec::new();
    start(&page).read_to_end(&mut all).expect("the film");
    assert!(all.ends_with(film.as_bytes()), "bytes are missing");

    let outside = pages.outside();
    let lent = outside.show(&copy, Reach::AsAllowed).expect("an address");
    for page in [page, lent] {
        let mut left = start(&page);
        let at = page.page().to_owned();
        drop(page);
        let mut some = Vec::new();
        let _ = left.read_to_end(&mut some);
        assert!(some.len() < film.len(), "a closed page went on: {at}");
    }
}

#[test]
fn a_page_at_the_second_address_keeps_to_its_own_path_and_to_the_hosts_it_was_granted() {
    let files = [
        ("site/index.html", "<p>page</p>"),
        ("site/docs/index.html", "its docs"),
        ("site/model.glb", "glTF"),
        ("site/vega.json", r#"{"reach": ["api.example.com"]}"#),
    ];
    let pages = pages_of(&files, "site");
    let (copy, outside) = (pages.copy(), pages.outside());
    let plain = outside.show(&copy, Reach::AsAllowed).expect("an address");
    let at = plain.page().to_owned();
    let root = at.trim_start_matches(outside.origin()).to_owned();
    assert!(root.ends_with("/page/"), "{root}");

    let (status, head, _) = ask(&at, "Sec-Fetch-Dest: document\r\n");
    assert_eq!(status, 308, "{head}");
    let holder = format!("Location: {}\r\n", plain.url());
    assert!(head.contains(&holder), "{head}");
    let (status, head, _) = ask(&format!("{at}docs?tab=2"), SHOWN);
    assert_eq!(status, 308, "{head}");
    let moved = format!("Location: {root}docs/?tab=2\r\n");
    assert!(head.contains(&moved), "{head}");
    let (_, _, viewer) = ask(&format!("{at}model.glb"), SHOWN);
    let viewer = String::from_utf8(viewer).expect("text");
    let script = format!("{root}.vega/model.js");
    assert!(viewer.contains(&format!("src=\"{script}\"")), "{viewer}");
    assert_eq!(ask(&format!("{at}.vega/model.js"), "").0, 200);

    let head = ask(&at, "").1;
    assert!(!head.contains("example.com"), "{head}");
    let granted = outside.show(&copy, Reach::Once).expect("an address");
    let head = ask(granted.page(), "").1;
    let hosts = "https://api.example.com wss://api.example.com; frame-src";
    assert!(head.contains(hosts), "{head}");
    let connections = r#"(response-origin "https://api.example.com/*" "wss://api.example.com/*")"#;
    assert!(
        head.contains(&format!("Connection-Allowlist: {connections}")),
        "{head}"
    );
}

#[test]
fn a_part_of_a_file_is_served_as_asked() {
    let files = [
        ("site/index.html", "<p>page</p>"),
        ("site/clip.mp4", "0123456789"),
    ];
    let pages = pages_of(&files, "site");
    let page = pages.open();
    let clip = format!("{}clip.mp4", page.page());
    let whole = "0123456789";
    for (range, status, said, body) in [
        ("", 200, "Accept-Ranges: bytes", whole),
        (
            "Range: bytes=2-4\r\n",
            206,
            "Content-Range: bytes 2-4/10",
            "234",
        ),
        (
            "Range: bytes=7-\r\n",
            206,
            "Content-Range: bytes 7-9/10",
            "789",
        ),
        (
            "Range: bytes=-3\r\n",
            206,
            "Content-Range: bytes 7-9/10",
            "789",
        ),
        (
            "Range: bytes=-99\r\n",
            206,
            "Content-Range: bytes 0-9/10",
            whole,
        ),
        (
            "Range: bytes=8-99\r\n",
            206,
            "Content-Range: bytes 8-9/10",
            "89",
        ),
        ("Range: bytes=10-\r\n", 416, "Content-Range: bytes */10", ""),
        ("Range: bytes=-0\r\n", 416, "Content-Range: bytes */10", ""),
        ("Range: bytes=4-2\r\n", 200, "Content-Length: 10", whole),
        ("Range: bytes=0-1,4-5\r\n", 200, "Content-Length: 10", whole),
        ("Range: lines=0-1\r\n", 200, "Content-Length: 10", whole),
    ] {
        let (got, head, sent) = ask(&clip, range);
        assert_eq!((got, sent.as_slice()), (status, body.as_bytes()), "{range}");
        assert!(head.contains(&format!("{said}\r\n")), "{range}: {head}");
        assert!(head.contains("Content-Type: video/mp4\r\n"), "{head}");
    }
}

#[test]
fn a_route_of_an_app_gives_its_index_and_a_missing_file_does_not() {
    let files = [
        ("site/index.html", "the app"),
        ("site/docs/index.html", "its docs"),
        ("site/model.glb", "glTF"),
        ("site/add.wasm", "wasm"),
    ];
    let pages = pages_of(&files, "site");
    let page = pages.open();
    let body = |path: &str, headers: &str| {
        let (status, _, body) = ask(&format!("{}{path}", page.page()), headers);
        (status, String::from_utf8(body).expect("text"))
    };
    let app = (200, "the app".to_owned());
    let (moved, head, _) = ask(&format!("{}docs", page.page()), SHOWN);
    assert!(
        moved == 308 && head.contains("Location: /docs/\r\n"),
        "{head}"
    );
    let (_, head, _) = ask(&format!("{}docs?tab=2", page.page()), SHOWN);
    assert!(head.contains("Location: /docs/?tab=2\r\n"), "{head}");
    for route in ["", "route/one", "route/../../x", ".hidden"] {
        assert_eq!(body(route, SHOWN), app, "{route}");
    }
    assert_eq!(body("docs/", SHOWN), (200, "its docs".to_owned()));
    for missing in ["route/one", "absent.json", ".hidden", "../r1/index.html"] {
        assert_eq!(body(missing, "Accept: */*\r\n").0, 404, "{missing}");
    }
    let wasm = ask(&format!("{}add.wasm", page.page()), "").1;
    assert!(
        wasm.contains("Content-Type: application/wasm\r\n"),
        "{wasm}"
    );
    assert_eq!(
        body("model.glb", "Accept: */*\r\n"),
        (200, "glTF".to_owned())
    );
    let viewer = body("model.glb", SHOWN).1;
    assert!(viewer.contains("/.vega/model.js"), "{viewer}");
    assert_eq!(body(".vega/model.js", "").0, 200);
}

#[test]
fn a_film_a_sound_and_a_picture_open_in_the_viewer_of_vega() {
    for (file, tag) in [
        ("film.mp4", "video"),
        ("talk.mp3", "audio"),
        ("shot.png", "img"),
    ] {
        let pages = pages_of(&[(file, "its own bytes")], file);
        let page = pages.open();
        let body = |headers: &str| {
            let (_, _, body) = ask(page.page(), headers);
            String::from_utf8(body).expect("text")
        };
        let viewer = body(SHOWN);
        assert!(
            viewer.contains(&format!("data-shows=\"{tag}\"")),
            "{viewer}"
        );
        assert_eq!(body("Accept: */*\r\n"), "its own bytes");
        assert_eq!(pages.copy().places(), Some(tag));
    }
}

#[test]
fn what_a_page_embeds_and_a_drawing_with_a_script_stay_as_they_are() {
    let files = [
        ("site/index.html", "the app"),
        ("site/film.mp4", "a film"),
        ("site/shot.png", "a picture"),
        ("chart.svg", "<svg/>"),
    ];
    let pages = pages_of(&files, "site");
    let page = pages.open();
    for (file, own) in [("film.mp4", "a film"), ("shot.png", "a picture")] {
        let (_, _, body) = ask(&format!("{}{file}", page.page()), SHOWN);
        assert_eq!(String::from_utf8(body).expect("text"), own);
    }
    assert_eq!(pages.copy().places(), None);
    let pages = pages_of(&files, "chart.svg");
    let page = pages.open();
    let (_, _, body) = ask(page.page(), SHOWN);
    assert_eq!(String::from_utf8(body).expect("text"), "<svg/>");
    assert_eq!(pages.copy().places(), None);
}

#[test]
fn a_source_vega_cannot_keep_says_why() {
    let files = [("site/other.html", "x"), ("plan.md", "# Plan")];
    let pages = pages_of(&files, "site");
    assert!(matches!(pages.keep(), Err(pages::Error::NoIndex)));
    pages.declare(2, "../../../secret.txt");
    assert!(matches!(pages.keep(), Err(pages::Error::Source(_))));
    let left = fs::read_dir(pages.scene.home("pages")).map_or(0, Iterator::count);
    assert_eq!(left, 0, "a refused source left files behind");
}

#[test]
fn an_html_file_brings_the_files_it_names_and_the_files_those_name() {
    let pages = pages_of(
        &[
            (
                "site/page.html",
                r#"<link rel="stylesheet" href="look/page.css?v=2"><script type="module" src="./run.js"></script>
<img src="one.jpg"><img src="my%20shot.png"><img srcset="img/small.webp 1x, img/large.webp 2x">"#,
            ),
            ("site/one.jpg", "one"),
            ("site/my shot.png", "a name with a blank"),
            ("site/img/small.webp", "small"),
            ("site/img/large.webp", "large"),
            (
                "site/look/page.css",
                "@font-face { src: url(type.woff2) } body { background: url(../img/sky.svg#a) }",
            ),
            ("site/look/type.woff2", "a font"),
            ("site/img/sky.svg", "<svg/>"),
            ("site/run.js", "import './more.js';"),
            ("site/more.js", "more"),
        ],
        "site/page.html",
    );
    let url = pages.keep().expect("kept");
    let page = pages.open();
    for (file, text) in [
        ("one.jpg", "one"),
        ("my%20shot.png", "a name with a blank"),
        ("img/small.webp", "small"),
        ("img/large.webp", "large"),
        ("look/type.woff2", "a font"),
        ("img/sky.svg", "<svg/>"),
        ("more.js", "more"),
    ] {
        let (status, _, body) = get(&url.replace("page.html", file));
        assert_eq!((status, body.as_str()), (200, text), "{file}");
        let (status, _, _) = ask(&page.page().replace("page.html", file), "Accept: */*\r\n");
        assert_eq!(status, 200, "{file} beside the open page");
    }
}

#[test]
fn a_page_as_large_as_a_report_with_its_library_inside_brings_its_pictures() {
    let drawings = r##"<svg><image href="shot.png"/><image xlink:href="old.png"/><use href="icons.svg#a"/><use href="#b"/></svg>"##;
    let library = "x".repeat(9 << 20);
    let html = format!("<script>/*{library}*/</script>{drawings}");
    let files = [
        ("page.html", html.as_str()),
        ("shot.png", "1"),
        ("old.png", "2"),
        ("icons.svg", "<svg/>"),
    ];
    let pages = pages_of(&files, "page.html");
    let url = pages.keep().expect("kept");
    for file in ["shot.png", "old.png", "icons.svg"] {
        assert_eq!(get(&url.replace("page.html", file)).0, 200, "{file}");
    }
}

#[test]
fn a_page_made_to_be_slow_to_read_does_not_hold_up_the_window() {
    for (text, times) in [
        ("import,", 300_000),
        ("//import\n", 230_000),
        ("x//import\n", 210_000),
        ("import/*import*/", 130_000),
        ("import{import,", 150_000),
    ] {
        let html = format!("<script>{}</script>", text.repeat(times));
        let pages = pages_of(&[("page.html", &html)], "page.html");
        let started = Instant::now();
        pages.keep().expect("kept");
        assert!(started.elapsed() < PATIENCE, "{text:?}");
    }
}

#[test]
fn a_markdown_file_brings_a_picture_from_a_folder_beside_it() {
    let pages = pages_of(
        &[
            ("plan.md", "# Plan\n\n![a](img/a.png)\n"),
            ("img/a.png", "png"),
        ],
        "plan.md",
    );
    let url = pages.keep().expect("kept");
    assert_eq!(get(&url.replace("plan.md", "img/a.png")).0, 200);
}

#[test]
fn an_html_file_brings_nothing_it_does_not_load_or_that_lies_outside_its_folder() {
    let pages = pages_of(
        &[
            (
                "site/page.html",
                r#"<img src="../above.png"><img src="%2e%2e/above.png"><img src="/etc/logo.png"><img src=".hidden.png">
<img src=".git/a.png"><img src="notes.txt"><img src="keys.json"><img src="deploy.yml"><img src="linked.png"><img src="far/above.png">
<img src="..\above.png"><a href="other.html">other</a><a href="full.png">full</a><p>unnamed.png "unnamed.png"</p>"#,
            ),
            ("above.png", "above"),
            ("site/.hidden.png", "hidden"),
            ("site/.git/a.png", "hidden"),
            ("site/notes.txt", "notes"),
            ("site/keys.json", "{}"),
            ("site/deploy.yml", "deploy"),
            ("site/other.html", "other"),
            ("site/full.png", "full"),
            ("site/unnamed.png", "unnamed"),
        ],
        "site/page.html",
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let folder = pages.worker_folder();
        symlink(folder.join("above.png"), folder.join("site/linked.png")).expect("a link");
        symlink(&folder, folder.join("site/far")).expect("a linked folder");
    }
    let copy = pages.copy();
    let folder = copy.main.parent().expect("its folder");
    let kept = fs::read_dir(folder).expect("the copy").flatten();
    let kept: Vec<_> = kept.map(|entry| entry.file_name()).collect();
    assert_eq!(kept, ["page.html"]);
}

#[test]
fn prune_removes_only_the_pages_of_tasks_fleet_no_longer_knows() {
    let pages = pages_of(&[("plan.md", "# Plan")], "plan.md");
    let url = pages.keep().expect("kept");
    let gone = pages.scene.home("pages").join("gone.u000-1").join("plan");
    fs::create_dir_all(&gone).expect("an old Task's pages");
    let known = BTreeSet::from([task(&pages.scene, "exporter").metadata.uid]);
    assert_eq!(pages.store.prune(&known).expect("pruned"), 1);
    assert!(!gone.exists());
    assert_eq!(get(&url).0, 200);
}

fn plan_shown(loaded: &Loaded) -> Option<&Shown> {
    loaded.artifacts.first()
}

fn blank(file: &Path, size: u64) {
    fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
    let opened = File::create(file).expect("a file");
    opened.set_len(size).expect("a size");
    let old = SystemTime::now() - Duration::from_secs(60);
    opened.set_modified(old).expect("an old time");
}

#[test]
fn a_large_folder_is_kept_and_what_is_over_the_limit_is_refused() {
    let pages = pages_of(&[("site/index.html", "<p>page</p>")], "site");
    let folder = pages.worker_folder().join("site");
    for n in 0..4 {
        blank(&folder.join(format!("film{n}.mp4")), 255 << 20);
    }
    for n in 0..4_000 {
        write_settled(&folder.join(format!("tile{n}.txt")), "");
    }
    let kept = pages.keep().expect("kept");
    assert_eq!(get(&format!("{kept}tile9.txt")).0, 200);

    pages.declare(2, "site");
    blank(&folder.join("film4.mp4"), 255 << 20);
    assert!(matches!(pages.keep(), Err(pages::Error::TooLarge)));
    fs::remove_file(folder.join("film4.mp4")).expect("removed");
    blank(&folder.join("film0.mp4"), (256 << 20) + 1);
    assert!(matches!(pages.keep(), Err(pages::Error::TooLarge)));
}

#[cfg(unix)]
#[test]
fn a_file_that_did_not_change_between_revisions_is_stored_once() {
    use std::os::unix::fs::MetadataExt;
    let files = [
        ("site/index.html", "<p>one</p>"),
        ("site/media/film.mp4", "the same film"),
    ];
    let pages = pages_of(&files, "site");
    let one = pages.keep().expect("kept");
    let folder = pages.worker_folder().join("site");
    write_settled(&folder.join("index.html"), "<p>two</p>");
    write_settled(&folder.join("media/film.mp4"), "the same film");
    pages.declare(2, "site");
    let two = pages.keep().expect("kept");
    assert_eq!(get(&one).2, "<p>one</p>");
    assert_eq!(get(&two).2, "<p>two</p>");
    let worker = task(&pages.scene, "exporter");
    let copy = pages.store.find(&worker, worker.artifacts()[0]);
    let kept = copy.expect("a name").expect("a copy").main;
    let kept = kept.parent().expect("a folder").to_owned();
    let links = |file: &str| fs::metadata(kept.join(file)).expect("kept").nlink();
    assert_eq!((links("media/film.mp4"), links("index.html")), (2, 1));

    write_settled(&folder.join("media/film.mp4"), "a longer film, cut again");
    assert_eq!(get(&format!("{two}media/film.mp4")).2, "the same film");
}

#[test]
fn a_change_in_fleet_is_told_once_and_a_quiet_fleet_tells_nothing() {
    let pages = pages_of(
        &[("plan.md", "# Plan\n\n![a](a.png)\n"), ("a.png", "png")],
        "plan.md",
    );
    let (tell, told) = mpsc::channel();
    let following = follow::follow(pages.reader(), move |loaded| tell.send(loaded).is_ok())
        .expect("Fleet is followed");
    let first = told
        .recv_timeout(PATIENCE)
        .expect("the store as it is")
        .expect("Fleet answers");
    let shown = plan_shown(&first).expect("the plan");
    assert_eq!((shown.revision, shown.copies.len()), (1, 1));
    let url = &shown.copies[0].url;
    assert_eq!(get(&url.replace("plan.md", "a.png")).0, 200, "its picture");
    assert!(told.recv_timeout(Duration::from_millis(1500)).is_err());

    pages.declare(2, "plan.md");
    let both = soon("the second revision", || {
        let loaded = told.recv_timeout(PATIENCE).ok()?.ok()?;
        let shown = plan_shown(&loaded)?.clone();
        (shown.revision == 2).then_some(shown)
    });
    let kept: Vec<u64> = both.copies.iter().map(|copy| copy.revision).collect();
    assert_eq!(kept, [1, 2]);
    drop(following);
}

#[cfg(unix)]
#[test]
fn a_linked_source_is_kept_under_the_name_it_was_declared_with() {
    let pages = pages_of(
        &[
            ("docs/v2.md", "# Two\n\n![a](a.png)\n"),
            ("docs/a.png", "png"),
        ],
        "docs/v2.md",
    );
    let folder = pages.worker_folder();
    std::os::unix::fs::symlink("docs/v2.md", folder.join("plan.md")).expect("a link");
    pages.declare(2, "plan.md");
    let url = pages.keep().expect("a copy");
    assert!(url.ends_with("/r2/plan.md"), "{url}");
    assert_eq!(get(&url.replace("plan.md", "a.png")).0, 200);
    assert_eq!(pages.keep().expect("the same copy"), url);
}

#[test]
fn a_copy_cut_short_leaves_nothing_once_vega_starts_again() {
    let pages = pages_of(&[("plan.md", "# Plan\n")], "plan.md");
    let url = pages.keep().expect("a copy");
    let store = pages.scene.home("pages");
    let torn = store.join(".taking-left");
    fs::create_dir(&torn).expect("a torn copy");
    fs::write(torn.join("plan.md"), "# Pl").expect("a torn copy");
    pages.store.sweep();
    assert!(!torn.exists());
    assert_eq!(get(&url).0, 200);
}

type Told = mpsc::Receiver<Result<Loaded, String>>;

fn following(pages: &Pages) -> (follow::Following, Told) {
    let (tell, told) = mpsc::channel();
    let following = follow::follow(pages.reader(), move |loaded| tell.send(loaded).is_ok())
        .expect("Fleet is followed");
    (following, told)
}

#[test]
fn a_file_written_after_its_declaration_is_shown_without_a_change_in_fleet() {
    let pages = pages_of(&[], "late.md");
    let (_following, told) = following(&pages);
    let first = told
        .recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    assert!(!plan_shown(&first).expect("the plan").missing.is_empty());
    write_settled(&pages.worker_folder().join("late.md"), "# Late\n");
    let next = told
        .recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    let shown = plan_shown(&next).expect("the plan");
    assert_eq!((shown.missing.as_str(), shown.copies.len()), ("", 1));
}

#[cfg(unix)]
#[test]
fn a_store_fleet_cannot_read_is_named_until_it_can() {
    use std::os::unix::fs::PermissionsExt;
    let pages = pages_of(&[("plan.md", "# Plan\n")], "plan.md");
    let (_following, told) = following(&pages);
    told.recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    let config = pages.scene.client.config();
    let data = config.parent().expect("a folder").join("data");
    let allow = |mode| {
        fs::set_permissions(&data, fs::Permissions::from_mode(mode)).expect("the mode changes");
    };
    allow(0o000);
    let refused = told.recv_timeout(PATIENCE);
    allow(0o700);
    let why = refused.expect("told").expect_err("Fleet cannot read");
    assert!(why.contains("could not read the Tasks"), "{why}");
    soon("Fleet again", || told.recv_timeout(PATIENCE).ok()?.ok());
}

#[test]
fn a_page_still_being_written_is_kept_only_once_it_is_whole() {
    let pages = pages_of(&[], "site");
    let folder = pages.worker_folder().join("site");
    fs::create_dir(&folder).expect("a folder");
    fs::write(folder.join("index.html"), "<h1>one</h1>").expect("a file");
    let (_following, told) = following(&pages);
    thread::sleep(Duration::from_secs(1));
    fs::write(folder.join("app.js"), "1").expect("a second file");
    let kept = soon("the page", || {
        let loaded = told.recv_timeout(PATIENCE).ok()?.ok()?;
        Some(plan_shown(&loaded)?.copies.first()?.url.clone())
    });
    assert_eq!(get(&format!("{kept}app.js")).0, 200);
}

#[cfg(unix)]
#[test]
fn a_source_that_could_not_be_kept_is_tried_again_once_it_can_be() {
    use std::os::unix::fs::PermissionsExt;
    let pages = pages_of(&[("plan.md", "# Plan\n")], "plan.md");
    let file = pages.worker_folder().join("plan.md");
    let allow = |mode| {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).expect("the mode changes");
    };
    allow(0o000);
    let refused = pages.keep();
    allow(0o600);
    assert!(matches!(refused, Err(pages::Error::Io(_))), "{refused:?}");
    blank(&file, (256 << 20) + 1);
    assert!(matches!(pages.keep(), Err(pages::Error::TooLarge)));
    write_settled(&file, "# Plan\n");
    pages.keep().expect("a copy");
}

#[test]
fn a_folder_that_just_got_a_file_with_an_old_time_is_not_whole_yet() {
    let pages = pages_of(&[("site/index.html", "<h1>one</h1>")], "site");
    write_settled(&pages.worker_folder().join("site").join("app.js"), "1");
    let early = pages.keep_now();
    assert!(matches!(early, Err(pages::Error::Unsettled)), "{early:?}");
    let kept = pages.keep().expect("a copy");
    assert_eq!(get(&format!("{kept}app.js")).0, 200);
}

#[test]
fn a_busy_fleet_does_not_put_off_a_page_that_is_whole() {
    let pages = pages_of(&[], "late.md");
    let (_following, told) = following(&pages);
    told.recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    write_settled(&pages.worker_folder().join("late.md"), "# Late\n");
    let kept = (0..20).any(|turn| {
        let other = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": format!("other-{turn}")},
            "spec": {"harness": "claude", "brief": "Else.", "workspace": [], "dispatch": false}});
        pages.scene.client.apply(&other).expect("another Task");
        thread::sleep(Duration::from_millis(500));
        told.try_iter()
            .flatten()
            .any(|loaded| plan_shown(&loaded).is_some_and(|plan| !plan.copies.is_empty()))
    });
    assert!(kept, "the page waited for a quiet Fleet");
}

#[cfg(unix)]
#[test]
fn a_folder_with_a_file_vega_cannot_read_is_refused_before_anything_is_written() {
    use std::os::unix::fs::PermissionsExt;
    let pages = pages_of(
        &[("site/index.html", "<h1>one</h1>"), ("site/key", "x")],
        "site",
    );
    let locked = pages.worker_folder().join("site").join("key");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("the mode changes");
    let store = pages.scene.home("pages");
    fs::create_dir_all(&store).expect("the store");
    let asked = pages.keep();
    assert!(matches!(asked, Err(pages::Error::Io(_))), "{asked:?}");
    let before = fs::metadata(&store)
        .expect("the store")
        .modified()
        .expect("a time");
    thread::sleep(Duration::from_millis(20));
    pages.keep().expect_err("still refused");
    let after = fs::metadata(&store)
        .expect("the store")
        .modified()
        .expect("a time");
    assert_eq!(before, after, "a refused folder was written");
}
