use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use vega::plan::{self, Choice, QItem, Review, State};
use vega::web::{self, Server};

const PATIENCE: Duration = Duration::from_secs(10);
const JSON: (&str, &str) = ("Content-Type", "application/json");
const PICK: &str = r#"{"op":"pick","item":"i","key":"A"}"#;

type Headers<'a> = Vec<(&'a str, &'a str)>;

struct Site {
    server: Server,
    review: Review,
    _dir: tempfile::TempDir,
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

fn site_marked(mark: &str) -> Site {
    let review = Review::new(
        State {
            task: "w".to_owned(),
            artifact: "plan".to_owned(),
            revision: 1,
            question: "q".to_owned(),
            blocks: plan::parse("# T\n\n<script>alert(1)</script>\n"),
            items: vec![QItem {
                id: "i".to_owned(),
                title: "<b>x</b>".to_owned(),
                options: vec![Choice {
                    key: "A".to_owned(),
                    label: "a".to_owned(),
                    changes: String::new(),
                }],
                ..QItem::default()
            }],
            ..State::default()
        },
        None,
    );
    let dir = tempfile::tempdir().expect("a temporary directory");
    let images = dir.path().join("plan");
    fs::create_dir(&images).expect("the plan's folder");
    fs::write(images.join("chart.png"), "png").expect("an image of the plan");
    fs::write(images.join("notes.txt"), "notes").expect("a file that is no image");
    fs::write(dir.path().join("secret.png"), "secret").expect("a file outside the plan");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path().join("secret.png"), images.join("link.png"))
        .expect("a link out of the plan's folder");
    let server = web::start(review.clone(), mark, Some(&images)).expect("the page is served");
    Site {
        server,
        review,
        _dir: dir,
    }
}

fn site() -> Site {
    site_marked("")
}

impl Site {
    fn url(&self) -> String {
        self.server.url()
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

    fn raw(&self, request: &str) -> Reply {
        let mut stream = self.connect();
        stream
            .write_all(request.as_bytes())
            .expect("the request is sent");
        let mut all = Vec::new();
        stream.read_to_end(&mut all).expect("the whole reply");
        let all = String::from_utf8_lossy(&all).into_owned();
        let (head, body) = all.split_once("\r\n\r\n").expect("a reply with a head");
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .expect("a status");
        Reply {
            status,
            head: head.to_owned(),
            body: body.to_owned(),
        }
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
    assert!(!format!("{:?}", one.server).contains(&token(&one)));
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
    let img = |name: &str| format!("{url}img/{name}");
    let under = |token: &str, rest: &str| format!("{origin}/s/{token}/{rest}");
    let gets: Vec<(&str, String, Headers, u16)> = vec![
        ("the page", url.clone(), vec![], 200),
        (
            "the page by its local name",
            url.clone(),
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
            url.clone(),
            vec![("Host", "evil.test")],
            403,
        ),
        (
            "another host name that forwards ours",
            url.clone(),
            vec![("Host", "evil.test:80"), ("X-Forwarded-Host", &host)],
            403,
        ),
        (
            "another port",
            url.clone(),
            vec![("Host", &other_port)],
            403,
        ),
        (
            "this machine with no port",
            url.clone(),
            vec![("Host", "127.0.0.1")],
            403,
        ),
        (
            "two host names",
            url.clone(),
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
        ("a broken escape", img("%zz.png"), vec![], 400),
        (
            "a file outside the plan's folder",
            img("..%2Fsecret.png"),
            vec![],
            404,
        ),
        (
            "a file outside, the other way round",
            img("..%5Csecret.png"),
            vec![],
            404,
        ),
        (
            "a file outside, unescaped",
            img("../secret.png"),
            vec![],
            404,
        ),
        ("the plan's folder itself", img(""), vec![], 404),
        ("a file that is no image", img("notes.txt"), vec![], 404),
        ("an image that is not there", img("absent.png"), vec![], 404),
        (
            "a link out of the plan's folder",
            img("link.png"),
            vec![],
            404,
        ),
        ("an image of the plan", img("chart.png"), vec![], 200),
        (
            "an image of the plan, asked with a query",
            img("chart.png?v=2"),
            vec![],
            200,
        ),
    ];
    for (name, url, headers, want) in gets {
        let got = s.ask("GET", &url, &headers, "");
        assert_eq!(got.status, want, "{name}");
        assert!(want == 200 || !got.body.contains("secret"), "{name}");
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
            "a position that is not a number",
            &act,
            vec![JSON, from],
            r#"{"op":"move","block":"1"}"#,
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
    let before = s.review.snapshot();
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
    assert_eq!(s.act(r#"{"op":"pick","item":"i","key":"Z"}"#).status, 204);
    assert_eq!(s.review.snapshot(), before);
    assert_eq!(s.act(PICK).status, 204);
    assert_eq!(
        s.review.snapshot().picks.get("i").map(String::as_str),
        Some("A")
    );
}

#[test]
fn an_action_larger_than_the_page_ever_sends_is_never_read() {
    let s = site();
    let fits = format!(r#"{{"op":"comment","text":"{}"}}"#, "a".repeat(60 << 10));
    assert_eq!(s.act(&fits).status, 204);
    assert_eq!(s.review.snapshot().comments.len(), 1);
    let target = format!("{}act", s.url().replace(&s.origin(), ""));
    for (host, size) in [
        (s.host(), (64 << 10) + 1),
        (s.host(), usize::MAX / 4),
        ("evil.test".to_owned(), usize::MAX / 4),
    ] {
        let mut stream = s.connect();
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .expect("a read timeout");
        let head = format!(
            "POST {target} HTTP/1.1\r\nHost: {host}\r\nOrigin: {}\r\nContent-Type: application/json\r\nContent-Length: {size}\r\n\r\n{PICK}",
            s.origin()
        );
        stream.write_all(head.as_bytes()).expect("the head is sent");
        let mut reply = [0u8; 1];
        assert!(
            !stream.read(&mut reply).is_ok_and(|n| n > 0),
            "a body of {size} bytes was answered"
        );
    }
    assert_eq!(s.review.snapshot().comments.len(), 1);
    assert!(s.review.snapshot().picks.is_empty());
    assert_eq!(s.get(&s.url()).status, 200, "the page still answers");
}

#[test]
fn worker_text_is_data_on_the_page() {
    let s = site();
    let page = s.get(&s.url());
    let policy = page.header("Content-Security-Policy").expect("a policy");
    for want in [
        "default-src 'none'",
        "img-src 'self'",
        "connect-src 'self'",
        "base-uri 'none'",
        "form-action 'none'",
        "frame-ancestors 'none'",
    ] {
        assert!(policy.contains(want), "policy {policy:?} lacks {want:?}");
    }
    assert!(!policy.contains("unsafe"), "the policy allows inline code");
    let nonce = policy
        .split("script-src 'nonce-")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .expect("a nonce for scripts");
    assert_eq!(nonce.len(), 24);
    assert!(policy.contains(&format!("style-src 'nonce-{nonce}'")));
    assert!(page.body.contains(&format!("<script nonce=\"{nonce}\">")));
    assert!(page.body.contains(&format!("<style nonce=\"{nonce}\">")));
    assert_eq!(page.body.matches("<script").count(), 1);
    assert!(!page.body.contains("{{"), "a placeholder was left");
    let again = s.get(&s.url());
    assert!(
        !again
            .header("Content-Security-Policy")
            .expect("a policy")
            .contains(nonce),
        "the nonce was used twice"
    );
    for markup in ["innerHTML", "insertAdjacentHTML", "document.write", "eval("] {
        assert!(!page.body.contains(markup), "the page uses {markup}");
    }
    assert!(
        !page.body.contains("alert(1)") && !page.body.contains("<b>x</b>"),
        "worker text is written into the page"
    );
    assert_eq!(
        page.header("Content-Type"),
        Some("text/html; charset=utf-8")
    );

    let state = s.get(&format!("{}state", s.url()));
    assert_eq!(state.header("Content-Type"), Some("application/json"));
    assert!(state.body.contains(r#""items":["#), "{}", state.body);
    assert!(!state.body.contains('\u{1b}'));
    let shown: State = serde_json::from_str(&state.body).expect("the state is plain JSON data");
    assert_eq!(shown, s.review.snapshot());
    assert_eq!(shown.blocks[1].text, "<script>alert(1)</script>");

    let image = s.get(&format!("{}img/chart.png", s.url()));
    assert_eq!(
        (image.header("Content-Type"), image.body.as_str()),
        (Some("image/png"), "png")
    );
    let refused = s.get(&format!("{}img/absent.png", s.url()));
    for reply in [&page, &state, &image, &refused] {
        assert_eq!(reply.header("X-Content-Type-Options"), Some("nosniff"));
        assert_eq!(reply.header("Cache-Control"), Some("no-store"));
        assert_eq!(reply.header("Referrer-Policy"), Some("no-referrer"));
        assert_eq!(reply.header("Access-Control-Allow-Origin"), None);
    }
}

#[test]
fn the_terminal_s_mark_is_shown_on_the_page() {
    let s = site_marked("<svg id=\"mark-{{nonce}}\"></svg>");
    let page = s.get(&s.url());
    assert!(
        page.body
            .contains("<span class=\"logo\"><svg id=\"mark-{{nonce}}\"></svg></span>")
    );
}

#[test]
fn a_pick_in_the_page_shows_in_the_terminal_and_back() {
    let mut s = site();
    let terminal = s.review.subscribe();
    let mut stream = s.connect();
    let target = format!("{}events", s.url().replace(&s.origin(), ""));
    stream
        .write_all(format!("GET {target} HTTP/1.1\r\nHost: {}\r\n\r\n", s.host()).as_bytes())
        .expect("the page asks for changes");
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
    assert!(head.contains("X-Content-Type-Options: nosniff\r\n"));
    let event = |line: &mut dyn FnMut() -> String| {
        loop {
            let line = line();
            assert!(!line.is_empty(), "the stream ended");
            if line.starts_with("data: ") {
                return line;
            }
        }
    };
    assert!(event(&mut line).contains(r#""picks":{}"#));

    assert_eq!(s.act(PICK).status, 204);
    let seen = terminal
        .recv_timeout(PATIENCE)
        .expect("the terminal sees the page's pick");
    assert_eq!(seen.picks.get("i").map(String::as_str), Some("A"));
    assert!(event(&mut line).contains(r#""picks":{"i":"A"}"#));

    s.review.move_to(1);
    let moved = event(&mut line);
    assert!(
        moved.contains(r#""cursor":1"#),
        "the page did not see the terminal's move: {moved}"
    );

    s.server.close();
    let mut rest = String::new();
    while !rest.ends_with("0\r\n\r\n") {
        let more = line();
        assert!(!more.is_empty(), "the stream was cut, not ended: {rest:?}");
        rest.push_str(&more);
    }
}

#[test]
fn every_action_of_the_page_reaches_the_review() {
    let s = site();
    assert_eq!(s.act(r#"{"op":"move","block":1}"#).status, 204);
    assert_eq!(s.review.snapshot().cursor, 1);
    assert_eq!(s.act(r#"{"op":"move","block":-5}"#).status, 204);
    assert_eq!(s.review.snapshot().cursor, 0);
    assert_eq!(s.act(r#"{"op":"select","from":0,"to":99}"#).status, 204);
    let state = s.review.snapshot();
    assert_eq!((state.sel_from, state.cursor), (Some(0), 1));
    assert_eq!(s.act(r#"{"op":"select","from":-1,"to":0}"#).status, 204);
    assert_eq!(s.review.snapshot().sel_from, None);
    assert_eq!(s.act(r#"{"op":"focus","index":-3}"#).status, 204);
    assert_eq!(s.review.snapshot().current, 0);
    let comment = r#"{"op":"comment","from":1,"to":0,"quote":"","text":" why? "}"#;
    assert_eq!(s.act(comment).status, 204);
    assert_eq!(
        s.act(r#"{"op":"ask","item":"i","text":"sure?"}"#).status,
        204
    );
    assert_eq!(
        s.act(r#"{"op":"ask","item":"ghost","text":"x"}"#).status,
        204
    );
    let state = s.review.snapshot();
    assert_eq!(state.comments.len(), 1);
    assert_eq!((state.comments[0].from, state.comments[0].to), (0, 1));
    assert_eq!(state.comments[0].quote, "T … <script>alert(1)</script>");
    assert_eq!(state.comments[0].text, "why?");
    assert_eq!(state.ask_backs.len(), 1);
}

#[test]
fn sending_from_the_page_only_asks_the_terminal() {
    let s = site();
    assert_eq!(s.act(PICK).status, 204);
    let before = s.review.snapshot();
    for _ in 0..3 {
        assert_eq!(s.act(r#"{"op":"send"}"#).status, 204);
    }
    s.server
        .want_send()
        .recv_timeout(PATIENCE)
        .expect("the terminal is asked");
    assert!(
        s.server.want_send().try_recv().is_err(),
        "one question to the terminal is enough"
    );
    let after = s.review.snapshot();
    assert!(!after.sent, "the page sent by itself");
    assert_eq!(after, before);
    for forged in [
        r#"{"op":"sent"}"#,
        r#"{"op":"mark_sent"}"#,
        r#"{"op":"send","sent":true}"#,
        r#"{"op":"hold"}"#,
        r#"{"op":"delivered"}"#,
    ] {
        s.act(forged);
    }
    assert_eq!(s.review.snapshot(), before);

    s.review.mark_sent();
    assert_eq!(s.act(r#"{"op":"move","block":1}"#).status, 204);
    assert_eq!(s.review.snapshot().cursor, before.cursor);
}

#[test]
fn a_closed_page_no_longer_changes_the_review() {
    let mut s = site();
    let host = s.host();
    s.server.close();
    s.server.close();
    let answered = TcpStream::connect(&host).is_ok_and(|mut stream| {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
        let asked = stream.write_all(format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes());
        let mut reply = [0u8; 1];
        asked.is_ok() && stream.read(&mut reply).is_ok_and(|n| n > 0)
    });
    assert!(!answered, "a closed page still answers");
}
