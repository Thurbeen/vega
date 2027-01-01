use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vega::desk::{Action, Card, Entry, View, Who};
use vega::web::{self, Act, Hub, Limits, Refusal, Window};

const PATIENCE: Duration = Duration::from_secs(10);
const JSON: (&str, &str) = ("Content-Type", "application/json");
const PICK: &str = r#"{"op":"pick","plan":"p","version":"v","item":"i","key":"A"}"#;

type Headers<'a> = Vec<(&'a str, &'a str)>;

struct Site {
    window: Option<Window>,
    hub: Arc<Hub>,
    acted: Arc<Mutex<Vec<Action>>>,
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (field, value) = line.split_once(':')?;
            field.eq_ignore_ascii_case(name).then_some(value.trim())
        })
    }
}

fn said(who: Who, text: &str) -> Arc<Entry> {
    Arc::new(Entry::new(who, text.to_owned()))
}

fn showing(log: Vec<Arc<Entry>>, busy: bool) -> View {
    View {
        log,
        rest: json!({"agent": "ready", "busy": busy}),
        ..View::default()
    }
}

fn site_with(limits: Limits) -> Site {
    let hub = Arc::new(Hub::default());
    hub.show(showing(
        vec![said(Who::Vega, "<script>alert(1)</script>")],
        false,
    ));
    let acted = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&acted);
    let act: Act = Box::new(move |action, done| {
        let refused = matches!(&action, Action::Pick { key, .. } if key == "Z");
        let answer = if refused {
            Err(Refusal {
                status: 409,
                why: "this decision does not offer that option".to_owned(),
            })
        } else {
            kept.lock().expect("the record").push(action);
            Ok(())
        };
        done.send(answer).expect("the window waits for the answer");
    });
    let window = web::open_window(Arc::clone(&hub), act, limits).expect("the window is served");
    Site {
        window: Some(window),
        hub,
        acted,
    }
}

fn site() -> Site {
    site_with(Limits::default())
}

fn hurried(connections: usize) -> Site {
    site_with(Limits {
        patience: Duration::from_millis(300),
        connections,
    })
}

impl Site {
    fn url(&self) -> String {
        self.window.as_ref().expect("an open window").url()
    }

    fn host(&self) -> String {
        let url = self.url();
        let rest = url.strip_prefix("http://").expect("a plain local address");
        rest.split('/').next().expect("a host").to_owned()
    }

    fn origin(&self) -> String {
        format!("http://{}", self.host())
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(self.host()).expect("the page answers on this machine");
        stream
            .set_read_timeout(Some(PATIENCE))
            .expect("a read timeout");
        stream
    }

    fn answer(mut stream: TcpStream) -> Option<Reply> {
        let mut all = Vec::new();
        stream.read_to_end(&mut all).ok()?;
        let all = String::from_utf8_lossy(&all).into_owned();
        let (head, body) = all.split_once("\r\n\r\n")?;
        Some(Reply {
            status: head.split(' ').nth(1)?.parse().ok()?,
            head: head.to_owned(),
            body: body.to_owned(),
        })
    }

    fn try_raw(&self, request: &str) -> Option<Reply> {
        let mut stream = TcpStream::connect(self.host()).ok()?;
        stream.set_read_timeout(Some(PATIENCE)).ok()?;
        stream.write_all(request.as_bytes()).ok()?;
        Self::answer(stream)
    }

    fn raw(&self, request: &str) -> Reply {
        self.try_raw(request).expect("a reply with a status")
    }

    fn close(&mut self) {
        self.window.take();
    }

    fn acted(&self) -> usize {
        self.acted.lock().expect("the record").len()
    }

    fn target(&self, route: &str) -> String {
        format!("{}{route}", self.url().replace(&self.origin(), ""))
    }

    fn page_request(&self) -> String {
        format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\n\r\n",
            self.target("state"),
            self.host()
        )
    }

    fn act_head(&self, more: &str) -> String {
        format!(
            "POST {} HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nContent-Type: application/json\r\n{more}\r\n",
            self.target("act"),
            self.host(),
            self.origin()
        )
    }

    fn answers_again(&self) -> bool {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if self
                .try_raw(&self.page_request())
                .is_some_and(|reply| reply.status == 200)
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn ask(&self, method: &str, url: &str, headers: &[(&str, &str)], body: &str) -> Reply {
        let origin = self.origin();
        let target = url.strip_prefix(origin.as_str()).expect("a local address");
        let mut request = format!("{method} {target} HTTP/1.1\r\nConnection: close\r\n");
        if !headers.iter().any(|(name, _)| *name == "Host") {
            request.push_str(&format!("Host: {}\r\n", self.host()));
        }
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if method == "POST" {
            request.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        self.raw(&format!("{request}\r\n{body}"))
    }

    fn get(&self, url: &str) -> Reply {
        self.ask("GET", url, &[], "")
    }

    fn act(&self, body: &str) -> Reply {
        let origin = self.origin();
        self.ask(
            "POST",
            &format!("{}act", self.url()),
            &[JSON, ("Origin", &origin)],
            body,
        )
    }
}

#[test]
fn the_page_listens_on_this_machine_only_behind_a_random_path() {
    let (one, other) = (site(), site());
    let token = |site: &Site| {
        let url = site.url();
        let rest = url
            .strip_prefix("http://127.0.0.1:")
            .expect("the loopback address");
        let (_, path) = rest.split_once("/s/").expect("a token path");
        path.strip_suffix('/').expect("a folder").to_owned()
    };
    assert_eq!(token(&one).len(), 32);
    assert!(token(&one).chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(token(&one), token(&other));
    assert!(!format!("{:?}", one.window).contains(&token(&one)));
}

#[test]
fn the_page_is_reachable_from_this_machine_only() {
    let s = site();
    let (url, origin, host) = (s.url(), s.origin(), s.host());
    let port = host.rsplit(':').next().expect("a port").to_owned();
    let act = format!("{url}act");
    let state = format!("{url}state");
    let from = ("Origin", origin.as_str());
    let local = format!("localhost:{port}");
    let local_origin = format!("http://{local}");
    let other_port = format!("127.0.0.1:{}", if port == "9" { "10" } else { "9" });
    let other_port_origin = format!("http://{other_port}");
    let tls_origin = format!("https://{host}");
    let nested_origin = format!("{origin}.evil.test");
    let token = url
        .strip_suffix('/')
        .and_then(|u| u.rsplit('/').next())
        .expect("a token")
        .to_owned();
    let page = url.as_str();
    let under = |token: &str, rest: &str| format!("{origin}/s/{token}/{rest}");
    let gets: Vec<(&str, String, Headers, u16)> = vec![
        ("the state", state.clone(), vec![], 200),
        (
            "the state by its local name",
            state.clone(),
            vec![("Host", &local)],
            200,
        ),
        ("a wrong token", under(&"0".repeat(32), ""), vec![], 404),
        (
            "the start of the token",
            under(&token[..31], ""),
            vec![],
            404,
        ),
        (
            "the token and more",
            under(&format!("{token}0"), ""),
            vec![],
            404,
        ),
        ("an empty token", under("", ""), vec![], 404),
        (
            "the token as a query",
            format!("{origin}/s/?{token}/"),
            vec![],
            404,
        ),
        ("no token", format!("{origin}/"), vec![], 404),
        (
            "the token without the folder",
            format!("{origin}/s/{token}"),
            vec![],
            404,
        ),
        (
            "the state behind a wrong token",
            under(&"f".repeat(32), "state"),
            vec![],
            404,
        ),
        (
            "another host name (DNS rebinding)",
            state.clone(),
            vec![("Host", "evil.test")],
            403,
        ),
        (
            "another host name that forwards ours",
            state.clone(),
            vec![("Host", "evil.test:80"), ("X-Forwarded-Host", &host)],
            403,
        ),
        (
            "another port",
            state.clone(),
            vec![("Host", &other_port)],
            403,
        ),
        (
            "this machine with no port",
            state.clone(),
            vec![("Host", "127.0.0.1")],
            403,
        ),
        (
            "two host names",
            state.clone(),
            vec![("Host", &host), ("host", "evil.test")],
            403,
        ),
        ("reading the action address", act.clone(), vec![], 404),
        (
            "an address the page does not have",
            format!("{url}shell"),
            vec![],
            404,
        ),
        ("a broken escape", format!("{url}%zz"), vec![], 400),
        (
            "a plan that is not open",
            format!("{url}plan/none"),
            vec![],
            404,
        ),
    ];
    for (name, url, headers, want) in gets {
        let got = s.ask("GET", &url, &headers, "");
        assert_eq!(got.status, want, "{name}");
        assert!(want == 200 || !got.body.contains("alert"), "{name}");
    }
    let form = ("Content-Type", "application/x-www-form-urlencoded");
    let posts: Vec<(&str, &str, Headers, &str, u16)> = vec![
        (
            "a post under another host name",
            &act,
            vec![("Host", "evil.test"), JSON, from],
            PICK,
            403,
        ),
        ("a post with no origin", &act, vec![JSON], PICK, 403),
        (
            "a post from another site",
            &act,
            vec![JSON, ("Origin", "http://evil.test")],
            PICK,
            403,
        ),
        (
            "a post from a sandboxed frame",
            &act,
            vec![JSON, ("Origin", "null")],
            PICK,
            403,
        ),
        (
            "a post from another port",
            &act,
            vec![JSON, ("Origin", &other_port_origin)],
            PICK,
            403,
        ),
        (
            "a post from a page of a worker",
            &act,
            vec![JSON, ("Origin", "http://0f.localhost:4000")],
            PICK,
            403,
        ),
        (
            "a post from an https page",
            &act,
            vec![JSON, ("Origin", &tls_origin)],
            PICK,
            403,
        ),
        (
            "a post from a look-alike site",
            &act,
            vec![JSON, ("Origin", &nested_origin)],
            PICK,
            403,
        ),
        (
            "a post from two origins",
            &act,
            vec![JSON, from, ("Origin", "http://evil.test")],
            PICK,
            403,
        ),
        ("a form post", &act, vec![from], "op=pick", 415),
        (
            "a form post that says so",
            &act,
            vec![from, form],
            "op=pick",
            415,
        ),
        (
            "a plain text post",
            &act,
            vec![from, ("Content-Type", "text/plain")],
            PICK,
            415,
        ),
        (
            "an unknown action",
            &act,
            vec![JSON, from],
            r#"{"op":"shell"}"#,
            400,
        ),
        ("no action", &act, vec![JSON, from], "{}", 400),
        (
            "a body that is not JSON",
            &act,
            vec![JSON, from],
            "op=pick",
            400,
        ),
        (
            "an action that is not an object",
            &act,
            vec![JSON, from],
            r#"["pick"]"#,
            400,
        ),
        (
            "a verdict that is no verdict",
            &act,
            vec![JSON, from],
            r#"{"op":"decide","id":"p","verdict":1}"#,
            400,
        ),
        ("posting to the page", page, vec![JSON, from], PICK, 404),
        ("posting to the state", &state, vec![JSON, from], PICK, 404),
        ("the user's pick", &act, vec![JSON, from], PICK, 204),
        (
            "the user's pick by the local name",
            &act,
            vec![
                ("Host", &local),
                ("Content-Type", "application/json; charset=utf-8"),
                ("Origin", &local_origin),
            ],
            PICK,
            204,
        ),
    ];
    for (name, url, headers, body, want) in posts {
        assert_eq!(s.ask("POST", url, &headers, body).status, want, "{name}");
    }
    let old = s.raw(&format!(
        "GET {} HTTP/1.0\r\n\r\n",
        url.replace(&origin, "")
    ));
    assert_eq!(old.status, 403, "a request that names no host");
}

#[test]
fn a_refused_request_changes_nothing() {
    let s = site();
    let (url, origin) = (s.url(), s.origin());
    let act = format!("{url}act");
    s.ask("POST", &act, &[JSON], PICK);
    s.ask("POST", &act, &[JSON, ("Origin", "http://evil.test")], PICK);
    s.ask("POST", &act, &[("Origin", &origin)], PICK);
    s.ask(
        "POST",
        &act,
        &[("Host", "evil.test"), JSON, ("Origin", "http://evil.test")],
        PICK,
    );
    s.ask(
        "POST",
        &format!("{origin}/s/{}/act", "0".repeat(32)),
        &[JSON, ("Origin", &origin)],
        PICK,
    );
    s.ask("GET", &format!("{act}?op=pick&item=i&key=A"), &[], "");
    assert_eq!(
        s.act(r#"{"op":"pick","plan":"p","version":"v","item":"i","key":"Z"}"#)
            .status,
        409
    );
    assert_eq!(s.acted(), 0);
    assert_eq!(s.act(PICK).status, 204);
    assert_eq!(s.acted(), 1);
}

#[test]
fn an_action_larger_than_the_page_ever_sends_is_never_read() {
    let s = site();
    let fits = format!(r#"{{"op":"say","text":"{}"}}"#, "a".repeat(1000 << 10));
    assert_eq!(s.act(&fits).status, 204);
    assert_eq!(s.acted(), 1);
    let target = s.target("act");
    for (host, size) in [
        (s.host(), ((1 << 20) + 1).to_string()),
        (s.host(), (usize::MAX / 4).to_string()),
        ("evil.test".to_owned(), (usize::MAX / 4).to_string()),
        (s.host(), "9".repeat(40)),
    ] {
        let head = format!(
            "POST {target} HTTP/1.1\r\nHost: {host}\r\nOrigin: {}\r\nContent-Type: application/json\r\nContent-Length: {size}\r\n\r\n{PICK}",
            s.origin()
        );
        let reply = s.raw(&head);
        assert_eq!(reply.status, 413, "a body of {size} bytes");
        assert_eq!(reply.header("Connection"), Some("close"));
    }
    let unsent = s.raw(&s.act_head(&format!("Content-Length: {}\r\n", (1 << 20) + 1)));
    assert_eq!(unsent.status, 413, "the body was waited for");
    for length in ["-1", "1 1", "0x10", "", "1\r\nContent-Length: 1"] {
        let odd = s.raw(&s.act_head(&format!("Content-Length: {length}\r\n")));
        assert_eq!(odd.status, 400, "a length of {length:?}");
    }
    assert_eq!(s.acted(), 1);
    assert!(s.answers_again(), "the window still answers");
}

#[test]
fn a_closed_page_no_longer_changes_the_review() {
    let mut s = site();
    let host = s.host();
    s.close();
    let answered = TcpStream::connect(&host).is_ok_and(|mut stream| {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
        let asked = stream.write_all(format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes());
        let mut reply = [0u8; 1];
        asked.is_ok() && stream.read(&mut reply).is_ok_and(|n| n > 0)
    });
    assert!(!answered, "a closed page still answers");
}

#[test]
fn a_cookie_of_another_server_on_this_machine_does_not_shut_the_window() {
    let s = site();
    let (state, host) = (s.target("state"), s.host());
    let with = |cookie: &str| {
        let get = format!("GET {state} HTTP/1.1\r\nHost: {host}\r\ncOOkie: {cookie}\r\n\r\n");
        s.raw(&get).status
    };
    assert_eq!(with("name=Zo\u{eb}"), 200, "browsers send it as it was set");
    let chunked = format!("part={}; ", "a".repeat(4 << 10)).repeat(180);
    assert_eq!(with(&chunked), 200, "as many as a browser keeps");
    let sign_in = format!("Cookie: {chunked}\r\nContent-Length: 13\r\n");
    let act = format!("{}{{\"op\":\"stop\"}}", s.act_head(&sign_in));
    assert_eq!(s.raw(&act).status, 204);
    let endless = "a".repeat(2 << 20);
    let endless = format!("GET {state} HTTP/1.1\r\nHost: {host}\r\nCookie: {endless}\r\n\r\n");
    let refused = s.try_raw(&endless);
    assert!(
        refused.is_none_or(|reply| reply.status == 431),
        "but not without an end"
    );
    assert!(s.answers_again());
}

#[test]
fn a_request_head_larger_than_a_browser_sends_is_refused() {
    let s = site();
    let (target, host) = (s.target("state"), s.host());
    let fits = format!(
        "GET {target} HTTP/1.1\r\nHost: {host}\r\nX-Pad: {}\r\n\r\n",
        "a".repeat(15 << 10)
    );
    assert_eq!(s.raw(&fits).status, 200);
    let long = format!(
        "GET {target} HTTP/1.1\r\nHost: {host}\r\nX-Pad: {}\r\n\r\n",
        "a".repeat(17 << 10)
    );
    assert_eq!(s.raw(&long).status, 431, "one long header");
    let endless = format!("GET {target} HTTP/1.1\r\nHost: {}", "a".repeat(17 << 10));
    assert_eq!(s.raw(&endless).status, 431, "a header with no end");
    let many = format!(
        "GET {target} HTTP/1.1\r\nHost: {host}\r\n{}\r\n",
        "X-Pad: a\r\n".repeat(100)
    );
    assert_eq!(s.raw(&many).status, 431, "a hundred headers");
    for (name, broken) in [
        ("no request line", "\r\n\r\n".to_owned()),
        ("one word", "GET\r\n\r\n".to_owned()),
        (
            "no version",
            format!("GET {target}\r\nHost: {host}\r\n\r\n"),
        ),
        (
            "another protocol",
            format!("GET {target} HTTP/2.0\r\nHost: {host}\r\n\r\n"),
        ),
        (
            "a header with no colon",
            format!("GET {target} HTTP/1.1\r\nHost {host}\r\n\r\n"),
        ),
        (
            "a folded header",
            format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n evil.test\r\n\r\n"),
        ),
        (
            "a bare line feed",
            format!("GET {target} HTTP/1.1\r\nHost: {host}\nX: y\r\n\r\n"),
        ),
        (
            "bytes that are no text",
            format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nX: \u{0}\u{e9}\r\n\r\n"),
        ),
        (
            "half a head",
            format!("GET {target} HTTP/1.1\r\nHost: {host}"),
        ),
    ] {
        let mut stream = s.connect();
        stream
            .write_all(broken.as_bytes())
            .expect("the request is sent");
        stream.shutdown(Shutdown::Write).expect("the request ends");
        let reply = Site::answer(stream).expect("a reply with a status");
        assert_eq!(reply.status, 400, "{name}");
        assert_eq!(reply.header("Connection"), Some("close"), "{name}");
    }
    assert!(s.answers_again());
}

#[test]
fn a_body_sent_in_chunks_is_refused() {
    let s = site();
    let chunked = format!(
        "{}{:x}\r\n{PICK}\r\n0\r\n\r\n",
        s.act_head("Transfer-Encoding: chunked\r\n"),
        PICK.len()
    );
    assert_eq!(s.raw(&chunked).status, 411);
    let both = format!(
        "{}{PICK}",
        s.act_head(&format!(
            "Content-Length: {}\r\nTransfer-Encoding: chunked\r\n",
            PICK.len()
        ))
    );
    assert_eq!(s.raw(&both).status, 411);
    assert_eq!(s.acted(), 0);
    assert_eq!(s.act(PICK).status, 204);
}

#[test]
fn a_body_cut_short_changes_nothing() {
    let s = hurried(4);
    let head = s.act_head(&format!("Content-Length: {}\r\n", PICK.len()));
    let half = &PICK[..PICK.len() / 2];
    let mut ended = s.connect();
    ended
        .write_all(format!("{head}{half}").as_bytes())
        .expect("half an action is sent");
    ended.shutdown(Shutdown::Write).expect("the request ends");
    assert_eq!(
        Site::answer(ended).map(|reply| reply.status),
        Some(400),
        "a body that ended early"
    );
    let mut stalled = s.connect();
    stalled
        .write_all(format!("{head}{half}").as_bytes())
        .expect("half an action is sent");
    let waited = Instant::now();
    let mut rest = Vec::new();
    let end = stalled.read_to_end(&mut rest);
    assert!(
        !matches!(end, Ok(n) if n > 0) && waited.elapsed() < PATIENCE,
        "a body that stalled was answered or waited for: {end:?}"
    );
    assert_eq!(s.acted(), 0);
    assert_eq!(s.act(PICK).status, 204);
}

#[test]
fn a_silent_visitor_is_shown_out() {
    let roomy = hurried(8);
    let _silent = roomy.connect();
    let mut slow = roomy.connect();
    slow.write_all(b"GET /").expect("the start of a request");
    assert_eq!(roomy.raw(&roomy.page_request()).status, 200);

    let s = hurried(1);
    let mut silent = s.connect();
    let waited = Instant::now();
    let mut reply = [0u8; 1];
    for stream in [&mut silent, &mut slow] {
        assert!(
            !stream.read(&mut reply).is_ok_and(|n| n > 0),
            "a visitor who asked nothing was answered"
        );
    }
    assert!(waited.elapsed() < PATIENCE, "the visitors were waited for");
    assert!(s.answers_again(), "the visitor kept the only place");
}

#[test]
fn more_visitors_than_places_are_turned_away() {
    let s = site_with(Limits {
        connections: 4,
        patience: Duration::from_secs(60),
    });
    let seated: Vec<TcpStream> = (0..4).map(|_| s.connect()).collect();
    for _ in 0..8 {
        assert!(
            s.try_raw(&s.page_request()).is_none(),
            "a visitor was let in past the last place"
        );
    }
    drop(seated);
    assert!(s.answers_again(), "the places were never given back");

    let patient = site();
    let seated: Vec<TcpStream> = (0..31).map(|_| patient.connect()).collect();
    assert_eq!(patient.raw(&patient.page_request()).status, 200);
    drop(seated);
}

#[test]
fn two_hundred_refused_actions_leave_the_page_answering() {
    let s = site();
    let head = s.act_head(&format!("Content-Length: {}\r\n", u64::MAX));
    for round in 0..200 {
        assert_eq!(s.raw(&head).status, 413, "round {round}");
    }
    assert!(s.answers_again());
    assert_eq!(s.act(PICK).status, 204);
}

#[test]
fn a_closed_page_lets_its_visitors_go() {
    let mut s = hurried(8);
    let mut silent = s.connect();
    let host = s.host();
    let closing = Instant::now();
    s.close();
    assert!(closing.elapsed() < PATIENCE, "closing waited for a visitor");
    assert!(
        TcpStream::connect(&host).is_err(),
        "a closed page still listens"
    );
    let mut reply = [0u8; 1];
    assert!(!silent.read(&mut reply).is_ok_and(|n| n > 0));
    assert!(closing.elapsed() < PATIENCE, "a visitor outlived the page");
}

#[test]
fn worker_text_is_sent_as_plain_data_and_never_to_another_site() {
    let s = site();
    let state = s.get(&format!("{}state", s.url()));
    assert_eq!(state.header("Content-Type"), Some("application/json"));
    let shown: Value = serde_json::from_str(&state.body).expect("the state is JSON");
    assert_eq!(shown["log"][0]["text"], "<script>alert(1)</script>");
    let refused = s.get(&format!("{}absent", s.url()));
    for reply in [&state, &refused] {
        assert_eq!(reply.header("X-Content-Type-Options"), Some("nosniff"));
        assert_eq!(reply.header("Cache-Control"), Some("no-store"));
        assert_eq!(reply.header("Referrer-Policy"), Some("no-referrer"));
        assert_eq!(reply.header("Origin-Agent-Cluster"), Some("?1"));
        assert_eq!(reply.header("Access-Control-Allow-Origin"), None);
    }
}

#[test]
fn the_window_hears_each_change_and_only_what_is_new_of_the_conversation() {
    let mut s = site();
    let mut stream = s.connect();
    let head = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\n\r\n",
        s.target("events"),
        s.host()
    );
    stream
        .write_all(head.as_bytes())
        .expect("the window asks for changes");
    let mut stream = BufReader::new(stream);
    let mut line = || {
        let mut line = String::new();
        stream.read_line(&mut line).expect("the stream is open");
        line
    };
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        head.push_str(&line());
    }
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    assert!(head.contains("Content-Type: text/event-stream\r\n"));
    let event = |line: &mut dyn FnMut() -> String| -> Value {
        loop {
            let line = line();
            assert!(!line.is_empty(), "the stream ended");
            if let Some(data) = line.strip_prefix("data: ") {
                return serde_json::from_str(data).expect("an event is JSON");
            }
        }
    };
    let first = event(&mut line);
    assert_eq!((&first["from"], &first["busy"]), (&json!(0), &json!(false)));

    let before = said(Who::Vega, "<script>alert(1)</script>");
    s.hub
        .show(showing(vec![before, said(Who::You, "hello")], true));
    let next = event(&mut line);
    assert_eq!(
        next,
        json!({"agent": "ready", "busy": true, "from": 1, "log": [{"who": "you", "text": "hello"}]})
    );

    s.close();
    let mut rest = String::new();
    while !rest.ends_with("0\r\n\r\n") {
        let more = line();
        assert!(!more.is_empty(), "the stream was cut, not ended: {rest:?}");
        rest.push_str(&more);
    }
}

#[test]
fn the_address_is_the_users_alone_and_goes_with_the_window() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let file = dir.path().join("window-url");
    let mut s = site();
    let window = s.window.as_mut().expect("an open window");
    window.publish(&file).expect("the address is written");
    let kept = std::fs::read_to_string(&file).expect("the address");
    assert_eq!(kept.trim_end(), s.url());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file)
            .expect("the file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }
    s.close();
    assert!(!file.exists(), "the address outlived the window");
}

fn ferry(id: &str) -> Card {
    Card {
        id: id.to_owned(),
        who: "ferry".to_owned(),
        asks: "Which berth?".to_owned(),
    }
}

fn with_cards(cards: &[Card], busy: bool) -> View {
    View {
        waiting: cards.to_vec(),
        ..showing(Vec::new(), busy)
    }
}

fn next_line(held: &mut BufReader<TcpStream>) -> std::io::Result<String> {
    let mut line = String::new();
    held.read_line(&mut line).map(|_| line)
}

#[test]
fn a_phone_hears_of_cards_alone_and_is_not_an_open_window() {
    let s = site_with(Limits {
        connections: 1,
        ..Limits::default()
    });
    s.hub.show(with_cards(&[ferry("one")], false));
    let mut stream = s.connect();
    write!(
        stream,
        "GET {} HTTP/1.0\r\nHost: {}\r\n\r\n",
        s.target("waiting"),
        s.host()
    )
    .expect("it is sent");
    let mut held = BufReader::new(stream);
    let mut told = || loop {
        let line = next_line(&mut held).expect("a line");
        if let Some(cards) = line.strip_prefix("data: ") {
            return serde_json::from_str::<Value>(cards).expect("JSON");
        }
    };
    let one = json!({"cards": [{"id": "one", "who": "ferry", "asks": "Which berth?"}]});
    assert_eq!(told(), one);
    assert!(!s.hub.is_watched());

    s.hub.show(with_cards(&[ferry("one")], true));
    s.hub.show(with_cards(&[], true));
    assert_eq!(
        told(),
        json!({"cards": []}),
        "only a change of cards is told"
    );

    held.get_ref()
        .set_read_timeout(Some(Duration::from_secs(4)))
        .expect("a read timeout");
    assert_eq!(next_line(&mut held).expect("the end of the event"), "\n");
    let beat = next_line(&mut held);
    assert!(beat.is_err(), "it lets a phone sleep: {beat:?}");

    drop(held);
    assert!(s.answers_again(), "a phone that left takes no connection");
}
