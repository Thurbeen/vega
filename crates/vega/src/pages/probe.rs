use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const CONNECTS_WITHIN: Duration = Duration::from_millis(500);
const ANSWERS_WITHIN: Duration = Duration::from_secs(3);
const HEAD_LIMIT: usize = 64 << 10;
const REDIRECTS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Found {
    Shows,
    Silent,
    Forbids,
    Leaves,
}

fn end_of_head(raw: &[u8]) -> Option<usize> {
    let ends = [b"\n\r\n".as_slice(), b"\n\n"];
    let found = ends.iter().filter_map(|end| {
        let at = raw.windows(end.len()).position(|piece| piece == *end)?;
        Some(at + end.len())
    });
    found.min()
}

fn final_head(mut raw: &[u8]) -> Option<&[u8]> {
    loop {
        let (head, rest) = raw.split_at(end_of_head(raw)?);
        let is_interim = head.starts_with(b"HTTP/1.1 1");
        if !is_interim {
            return Some(head);
        }
        raw = rest;
    }
}

fn head(port: u16, target: &str, deadline: Instant) -> io::Result<String> {
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&at, CONNECTS_WITHIN)?;
    stream.set_write_timeout(Some(CONNECTS_WITHIN))?;
    let request = format!(
        "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/html\r\nSec-Fetch-Dest: iframe\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes())?;
    let mut raw = Vec::new();
    let mut piece = [0; 4096];
    let head = loop {
        if let Some(head) = final_head(&raw) {
            break String::from_utf8_lossy(head).into_owned();
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || raw.len() > HEAD_LIMIT {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut piece)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            read => raw.extend_from_slice(&piece[..read]),
        }
    };
    if head.starts_with("HTTP/1.") {
        Ok(head)
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn fields(head: &str) -> impl Iterator<Item = (&str, &str)> {
    let lines = head.lines().skip(1);
    lines.filter_map(|line| line.split_once(':'))
}

enum Step {
    Stays,
    Goes(String),
    Leaves,
}

pub(super) fn encoded(address: &str) -> String {
    let part = |byte: u8| match byte {
        byte if byte.is_ascii_graphic() => char::from(byte).to_string(),
        byte => format!("%{byte:02X}"),
    };
    address.bytes().map(part).collect()
}

fn without_dots(target: &str) -> String {
    let (path, query) = target.split_at(target.find('?').unwrap_or(target.len()));
    let mut parts = Vec::new();
    for part in path.split('/').skip(1) {
        match part {
            "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    if path.ends_with("/.") || path.ends_with("/..") {
        parts.push("");
    }
    format!("/{}{query}", parts.join("/"))
}

fn within(place: &str, port: u16, from: &str) -> Option<String> {
    let own = format!("//127.0.0.1:{port}");
    let whole = place.strip_prefix("http:").unwrap_or(place);
    let rest = whole.strip_prefix(&own);
    let rest = rest.filter(|rest| rest.is_empty() || rest.starts_with(['/', '?']));
    if let Some(rest) = rest {
        let slash = if rest.starts_with('/') { "" } else { "/" };
        return Some(format!("{slash}{rest}"));
    }
    let first = place.split(['/', '?']).next().unwrap_or_default();
    if place.starts_with("//") || first.contains(':') {
        return None;
    }
    let page = from.split('?').next().unwrap_or_default();
    let folder = page.rsplit_once('/').map_or("", |(folder, _)| folder);
    Some(match place.chars().next() {
        None => from.to_owned(),
        Some('/') => place.to_owned(),
        Some('?') => format!("{page}{place}"),
        Some(_) => format!("{folder}/{place}"),
    })
}

fn step(head: &str, port: u16, from: &str) -> Step {
    let status = head.split_whitespace().nth(1).unwrap_or_default();
    let place = fields(head).find(|(name, _)| name.eq_ignore_ascii_case("Location"));
    match place {
        Some((_, place)) if ["301", "302", "303", "307", "308"].contains(&status) => {
            let place = place.trim().split('#').next().unwrap_or_default();
            within(&encoded(place), port, from).map_or(Step::Leaves, Step::Goes)
        }
        _ => Step::Stays,
    }
}

fn admits(source: &str, window: &str) -> bool {
    let source = source.to_ascii_lowercase();
    if ["*", "http:"].contains(&source.as_str()) {
        return true;
    }
    let host = match source.split_once("://") {
        Some(("http", host)) => host,
        Some(_) => return false,
        None => &source,
    };
    let host = host.split('/').next().unwrap_or_default();
    let (Some((name, port)), Some((own_name, own_port))) =
        (host.split_once(':'), window.split_once(':'))
    else {
        return false;
    };
    [own_name, "*"].contains(&name) && [own_port, "*"].contains(&port)
}

fn may_be_framed(head: &str, window: &str) -> bool {
    let named = |name: &'static str| {
        fields(head)
            .filter(move |(field, _)| field.eq_ignore_ascii_case(name))
            .flat_map(|(_, value)| value.split(','))
    };
    let ancestors: Vec<&str> = named("Content-Security-Policy")
        .filter_map(|policy| {
            policy.split(';').find_map(|rule| {
                let (name, sources) = rule.trim().split_once(' ').unwrap_or((rule.trim(), ""));
                name.eq_ignore_ascii_case("frame-ancestors")
                    .then_some(sources)
            })
        })
        .collect();
    if ancestors.is_empty() {
        return !named("X-Frame-Options").any(|rule| {
            ["deny", "sameorigin"].contains(&rule.trim().to_ascii_lowercase().as_str())
        });
    }
    ancestors.iter().all(|sources| {
        sources
            .split_whitespace()
            .any(|source| admits(source, window))
    })
}

pub(super) fn ask(port: u16, target: &str, window: &str) -> Found {
    let deadline = Instant::now() + ANSWERS_WITHIN;
    let mut target = without_dots(target);
    for _ in 0..REDIRECTS {
        let Ok(head) = head(port, &target, deadline) else {
            return Found::Silent;
        };
        match step(&head, port, &target) {
            Step::Goes(next) => target = without_dots(&next),
            Step::Leaves => return Found::Leaves,
            Step::Stays if may_be_framed(&head, window) => return Found::Shows,
            Step::Stays => return Found::Forbids,
        }
    }
    Found::Silent
}

#[cfg(test)]
mod tests {
    use super::{may_be_framed, within, without_dots};

    #[test]
    fn a_path_is_asked_for_as_a_browser_writes_it() {
        for (path, asked) in [
            ("/in/../map?at=../x", "/map?at=../x"),
            ("/in/./map", "/in/map"),
            ("/in/deep/..", "/in/"),
            ("/../..", "/"),
            ("/in//map/", "/in//map/"),
        ] {
            assert_eq!(without_dots(path), asked, "{path}");
        }
    }

    #[test]
    fn a_redirect_stays_at_the_port_it_came_from() {
        let from = "/in/page?x=1";
        let own = |place: &str| within(place, 80, from);
        for (place, next) in [
            ("/map", "/map"),
            ("map?y=2", "/in/map?y=2"),
            ("?y=2", "/in/page?y=2"),
            ("", from),
            (
                "/login?next=http://a.example/",
                "/login?next=http://a.example/",
            ),
            ("http://127.0.0.1:80", "/"),
            ("http://127.0.0.1:80?y=2", "/?y=2"),
            ("//127.0.0.1:80/map", "/map"),
        ] {
            assert_eq!(own(place).as_deref(), Some(next), "{place}");
        }
        for place in [
            "http://127.0.0.1:8080/map",
            "http://127.0.0.1:80@a.example/",
            "http://localhost:80/map",
            "https://127.0.0.1:80/map",
            "//a.example/map",
            "javascript:alert(1)",
        ] {
            assert_eq!(own(place), None, "{place}");
        }
    }

    #[test]
    fn a_server_is_read_as_a_browser_reads_it() {
        let window = "127.0.0.1:4000";
        let csp = |sources: &str| {
            format!("Content-Security-Policy: default-src 'self'; frame-ancestors {sources}")
        };
        for (headers, framed) in [
            (String::new(), true),
            ("X-Frame-Options: DENY".to_owned(), false),
            ("x-frame-options: SameOrigin".to_owned(), false),
            ("X-Frame-Options: ALLOWALL".to_owned(), true),
            (
                "Content-Security-Policy: default-src 'self'".to_owned(),
                true,
            ),
            (csp("'none'"), false),
            (csp("'self'"), false),
            (csp("*"), true),
            (csp("http://127.0.0.1:*"), true),
            (csp("127.0.0.1:4000"), true),
            (csp("http://127.0.0.1:4001"), false),
            (csp("http://127.0.0.1"), false),
            (csp("https://127.0.0.1:*"), false),
            (csp("http://lanterns.example:*"), false),
            (csp("'self' http://127.0.0.1:*"), true),
            (
                csp("http://127.0.0.1:*") + "\r\nX-Frame-Options: DENY",
                true,
            ),
            (
                csp("http://127.0.0.1:*") + ", frame-ancestors 'none'",
                false,
            ),
            (csp("*") + "\r\n" + &csp("'none'"), false),
        ] {
            let head = format!("HTTP/1.1 200 OK\r\n{headers}\r\n\r\n");
            assert_eq!(may_be_framed(&head, window), framed, "{headers}");
        }
    }
}
