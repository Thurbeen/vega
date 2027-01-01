use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const HEAD_LIMIT: usize = 16 << 10;
const COOKIES_LIMIT: usize = 1 << 20;
const COOKIE: &[u8] = b"cookie:";
const LINE_END: &[u8] = b"\r\n";
const HEADER_LIMIT: usize = 64;
const DRAIN_LIMIT: usize = 64 << 10;
const LINGER: Duration = Duration::from_secs(1);
pub(crate) const POLICY: &str = "Content-Security-Policy";
const PIECE: usize = 64 << 10;
const FULL: Duration = Duration::from_millis(5);
const END: &[u8] = b"\r\n\r\n";

#[derive(Debug)]
pub(super) struct Refusal {
    pub(super) status: u16,
    pub(super) why: &'static str,
}

fn refusal(status: u16, why: &'static str) -> Option<Refusal> {
    Some(Refusal { status, why })
}

#[derive(Debug)]
pub(crate) struct Request {
    pub(crate) method: String,
    pub(super) target: String,
    pub(super) modern: bool,
    pub(super) length: usize,
    headers: Vec<(String, String)>,
}

impl Request {
    pub(crate) fn query(&self) -> &str {
        let target = self.target.split('#').next().unwrap_or_default();
        target.find('?').map_or("", |at| &target[at..])
    }

    pub(crate) fn only(&self, name: &str) -> Option<&str> {
        let mut found = self
            .headers
            .iter()
            .filter(|(field, _)| field.eq_ignore_ascii_case(name));
        let (_, first) = found.next()?;
        found.next().is_none().then_some(first.as_str())
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(field, _)| field.eq_ignore_ascii_case(name))
    }
}

pub(crate) type Rules = Vec<(&'static str, String)>;

#[derive(Debug)]
pub(crate) struct Exchange {
    stream: TcpStream,
    rules: Rules,
    patience: Duration,
    deadline: Instant,
    spare: Vec<u8>,
}

fn token(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn without_cookies(head: &[u8]) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut rest = head;
    while !rest.is_empty() {
        let end = rest.windows(LINE_END.len()).position(|at| at == LINE_END);
        let (line, after) = rest.split_at(end.map_or(rest.len(), |at| at + LINE_END.len()));
        let is_cookie = line
            .get(..COOKIE.len())
            .is_some_and(|name| name.eq_ignore_ascii_case(COOKIE));
        if !is_cookie {
            kept.extend_from_slice(line);
        }
        rest = after;
    }
    kept
}

fn is_too_large(head: &[u8]) -> bool {
    head.len() >= HEAD_LIMIT
        && (head.len() >= COOKIES_LIMIT || without_cookies(head).len() >= HEAD_LIMIT)
}

fn parse(head: &[u8], body_limit: usize) -> Result<Request, Option<Refusal>> {
    let bad = || refusal(400, "bad request");
    if !head
        .iter()
        .all(|b| matches!(b, b' '..=b'~' | b'\t' | b'\r' | b'\n'))
    {
        return Err(bad());
    }
    let head = std::str::from_utf8(head).map_err(|_| bad())?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return Err(bad());
    };
    let modern = match version {
        "HTTP/1.1" => true,
        "HTTP/1.0" => false,
        _ => return Err(bad()),
    };
    if !token(method) || target.is_empty() || target.contains(['\r', '\n', '\t']) {
        return Err(bad());
    }
    let mut headers = Vec::new();
    for line in lines {
        if headers.len() >= HEADER_LIMIT {
            return Err(refusal(431, "too many headers"));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(bad());
        };
        if !token(name) || value.contains(['\r', '\n']) {
            return Err(bad());
        }
        headers.push((name.to_owned(), value.trim_matches([' ', '\t']).to_owned()));
    }
    let mut request = Request {
        method: method.to_owned(),
        target: target.to_owned(),
        modern,
        length: 0,
        headers,
    };
    if request.has("Transfer-Encoding") {
        return Err(refusal(411, "a body needs a length"));
    }
    if request.has("Content-Length") {
        let digits = request
            .only("Content-Length")
            .filter(|size| !size.is_empty() && size.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(bad)?;
        request.length = digits
            .parse()
            .ok()
            .filter(|size| *size <= body_limit)
            .ok_or_else(|| refusal(413, "body too large"))?;
    }
    Ok(request)
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        206 => "Partial Content",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Refused",
    }
}

pub(super) fn waits(why: &io::Error) -> bool {
    matches!(
        why.kind(),
        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
    )
}

impl Exchange {
    pub(super) fn new(stream: TcpStream, patience: Duration, rules: Rules) -> Self {
        let _ = stream.set_nodelay(true);
        let now = Instant::now();
        Self {
            stream,
            rules,
            patience,
            deadline: now.checked_add(patience).unwrap_or(now),
            spare: Vec::new(),
        }
    }

    pub(crate) fn ruled_by(mut self, rules: Rules) -> Self {
        self.rules = rules;
        self
    }

    pub(crate) fn under(mut self, policy: String) -> Self {
        self.rules = vec![(POLICY, policy)];
        self
    }

    fn head_of(&self, status: u16, headers: &[(&str, &str)], length: u64) -> String {
        let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
        let rules = self.rules.iter().map(|(name, rule)| (*name, rule.as_str()));
        for (name, value) in headers.iter().copied().chain(rules) {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        if status != 204 {
            head.push_str(&format!("Content-Length: {length}\r\n"));
        }
        head.push_str("Connection: close\r\n\r\n");
        head
    }

    fn left(&self) -> io::Result<Duration> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(left)
    }

    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        loop {
            self.stream.set_read_timeout(Some(self.left()?))?;
            match self.stream.read(into) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                done => return done,
            }
        }
    }

    fn send(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            self.stream.set_write_timeout(Some(self.left()?))?;
            match self.stream.write(bytes) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(sent) => bytes = bytes.get(sent..).unwrap_or_default(),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    pub(super) fn head(&mut self, body_limit: usize) -> Result<Request, Option<Refusal>> {
        let mut raw = Vec::new();
        let mut chunk = [0u8; HEAD_LIMIT];
        let mut seen = 0usize;
        let end = loop {
            let from = seen.saturating_sub(END.len() - 1);
            let found = raw
                .get(from..)
                .and_then(|tail: &[u8]| tail.windows(END.len()).position(|w| w == END));
            if let Some(at) = found {
                break from + at;
            }
            seen = raw.len();
            if is_too_large(&raw) {
                return Err(refusal(431, "head too large"));
            }
            match self.read(&mut chunk) {
                Ok(0) if raw.is_empty() => return Err(None),
                Ok(0) => return Err(refusal(400, "bad request")),
                Ok(size) => raw.extend_from_slice(chunk.get(..size).ok_or(None)?),
                Err(_) => return Err(None),
            }
        };
        self.spare = raw.split_off(end + END.len());
        let head = without_cookies(raw.get(..end + LINE_END.len()).ok_or(None)?);
        let head = head.strip_suffix(LINE_END).unwrap_or(&head);
        if head.len() >= HEAD_LIMIT {
            return Err(refusal(431, "head too large"));
        }
        parse(head, body_limit)
    }

    pub(super) fn body(&mut self, length: usize) -> Result<Vec<u8>, Option<Refusal>> {
        let mut body = std::mem::take(&mut self.spare);
        body.truncate(length);
        let mut chunk = [0u8; 4096];
        while body.len() < length {
            let room = (length - body.len()).min(chunk.len());
            let part = chunk.get_mut(..room).ok_or(None)?;
            match self.read(part) {
                Ok(0) => return Err(refusal(400, "body cut short")),
                Ok(size) => body.extend_from_slice(part.get(..size).ok_or(None)?),
                Err(_) => return Err(None),
            }
        }
        Ok(body)
    }

    pub(super) fn body_into(
        &mut self,
        length: usize,
        patience: Duration,
        out: &mut impl Write,
    ) -> io::Result<()> {
        self.patience = patience;
        let mut part = std::mem::take(&mut self.spare);
        part.truncate(length);
        out.write_all(&part)?;
        let mut left = length - part.len();
        part.resize(PIECE, 0);
        while left > 0 {
            self.renew();
            let room = part.get_mut(..left.min(PIECE)).unwrap_or_default();
            let size = self.read(room)?;
            if size == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            out.write_all(room.get(..size).unwrap_or_default())?;
            left -= size;
        }
        self.renew();
        Ok(())
    }

    pub(super) fn renew(&mut self) {
        let now = Instant::now();
        self.deadline = now.checked_add(self.patience).unwrap_or(now);
    }

    pub(super) fn reply(mut self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        let mut out = self
            .head_of(status, headers, body.len() as u64)
            .into_bytes();
        out.extend_from_slice(body);
        if self.send(&out).is_ok() {
            self.linger();
        }
    }

    pub(super) fn reply_in_pieces(
        mut self,
        status: u16,
        headers: &[(&str, &str)],
        body: impl Read,
        length: u64,
        closed: &AtomicBool,
    ) {
        let head = self.head_of(status, headers, length);
        let sent = self
            .send(head.as_bytes())
            .and_then(|()| self.pour(body.take(length), closed));
        if sent.is_ok() {
            self.renew();
            self.linger();
        }
    }

    fn pour(&mut self, mut body: impl Read, closed: &AtomicBool) -> io::Result<()> {
        self.stream.set_nonblocking(true)?;
        let mut piece = vec![0u8; PIECE];
        loop {
            let size = body.read(&mut piece)?;
            let mut left = piece.get(..size).unwrap_or_default();
            if left.is_empty() {
                return self.stream.set_nonblocking(false);
            }
            while !left.is_empty() {
                if closed.load(Ordering::SeqCst) {
                    return Err(io::ErrorKind::ConnectionAborted.into());
                }
                match self.stream.write(left) {
                    Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                    Ok(sent) => left = left.get(sent..).unwrap_or_default(),
                    Err(e) if waits(&e) => thread::sleep(FULL),
                    Err(e) => return Err(e),
                }
            }
        }
    }

    fn linger(mut self) {
        let _ = self.stream.shutdown(Shutdown::Write);
        let now = Instant::now();
        self.deadline = self.deadline.min(now.checked_add(LINGER).unwrap_or(now));
        let mut chunk = [0u8; 1024];
        let mut drained = 0;
        while drained < DRAIN_LIMIT {
            match self.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(size) => drained += size,
            }
        }
    }

    pub(super) fn stream(self) -> io::Result<TcpStream> {
        self.stream.set_write_timeout(Some(self.patience))?;
        Ok(self.stream)
    }
}
