use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const ADDRESS: &str = "VEGA_SOCKET";
pub const FILE: &str = "vega.sock";
pub const LIMIT: usize = 1 << 20;

const WHOLE_WAIT: Duration = Duration::from_secs(5);
const TOKEN_WAIT: Duration = Duration::from_secs(1);
const DIAL_WAIT: Duration = Duration::from_secs(1);
const TAKEN_WAIT: Duration = Duration::from_secs(8);
const AT_ONCE: usize = 8;
const TOKEN: usize = 32;
const LOOPBACK: &str = "tcp:";
const TAKEN: &[u8] = b"ok\n";
const NOT_TAKEN: &str = "VEGA did not take the message";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Another VEGA already listens for Fleet's messages on this home.")]
    Taken,
    #[error("Fleet's messages cannot arrive: {0}")]
    Closed(#[from] io::Error),
}

type Got = Arc<Mutex<Box<dyn Fn(String) -> bool + Send>>>;

trait Peer: Read + Write + Send + 'static {
    fn wait(&self, longest: Duration) -> io::Result<()>;
    fn patience(&self, longest: Duration) -> io::Result<()>;
    fn written(&self) -> io::Result<()>;
}

impl Peer for TcpStream {
    fn wait(&self, longest: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(longest))
    }

    fn patience(&self, longest: Duration) -> io::Result<()> {
        self.set_write_timeout(Some(longest))
    }

    fn written(&self) -> io::Result<()> {
        self.shutdown(Shutdown::Write)
    }
}

#[cfg(unix)]
impl Peer for std::os::unix::net::UnixStream {
    fn wait(&self, longest: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(longest))
    }

    fn patience(&self, longest: Duration) -> io::Result<()> {
        self.set_write_timeout(Some(longest))
    }

    fn written(&self) -> io::Result<()> {
        self.shutdown(Shutdown::Write)
    }
}

#[derive(Debug)]
enum Door {
    Loopback(SocketAddr),
    #[cfg(unix)]
    File(std::path::PathBuf),
}

#[derive(Debug)]
pub struct Inbox {
    address: String,
    door: Door,
    closed: Arc<AtomicBool>,
}

impl Inbox {
    pub fn open(home: &Path, got: impl Fn(String) -> bool + Send + 'static) -> Result<Self, Error> {
        open(home, shared(got))
    }

    pub fn open_loopback(got: impl Fn(String) -> bool + Send + 'static) -> Result<Self, Error> {
        let got = shared(got);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let at = listener.local_addr()?;
        let mut raw = [0u8; TOKEN / 2];
        getrandom::fill(&mut raw).map_err(|why| io::Error::other(why.to_string()))?;
        let token: String = raw.iter().map(|byte| format!("{byte:02x}")).collect();
        let address = format!("{LOOPBACK}{at}:{token}");
        let closed = Arc::new(AtomicBool::new(false));
        let (stop, busy) = (Arc::clone(&closed), Arc::new(AtomicUsize::new(0)));
        let token = Arc::new(token);
        listen(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                match stream {
                    Ok(stream) => serve(stream, Some(Arc::clone(&token)), &got, &busy),
                    Err(_) => thread::sleep(Duration::from_millis(50)),
                }
            }
        })?;
        Ok(Self {
            address,
            door: Door::Loopback(at),
            closed,
        })
    }

    pub fn address(&self) -> &str {
        &self.address
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        match &self.door {
            Door::Loopback(at) => drop(TcpStream::connect_timeout(at, DIAL_WAIT)),
            #[cfg(unix)]
            Door::File(path) => {
                drop(std::os::unix::net::UnixStream::connect(path));
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn shared(got: impl Fn(String) -> bool + Send + 'static) -> Got {
    Arc::new(Mutex::new(Box::new(got)))
}

fn listen(accept: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new()
        .name("inbox".to_owned())
        .spawn(accept)
        .map(drop)
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

fn read_some(peer: &mut impl Peer, room: &mut [u8], deadline: Instant) -> io::Result<usize> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        match peer.wait(left) {
            Err(why) if why.kind() != io::ErrorKind::InvalidInput => return Err(why),
            _ => {}
        }
        match peer.read(room) {
            Err(why) if why.kind() == io::ErrorKind::Interrupted => {}
            read => return read,
        }
    }
}

fn named(peer: &mut impl Peer, token: &str) -> bool {
    let deadline = Instant::now() + TOKEN_WAIT;
    let mut given = [0u8; TOKEN + 1];
    let mut filled = 0;
    while filled < given.len() {
        match read_some(peer, &mut given[filled..], deadline) {
            Ok(read) if read > 0 => filled += read,
            _ => return false,
        }
    }
    given[TOKEN] == b'\n' && same(&given[..TOKEN], token.as_bytes())
}

fn whole(peer: &mut impl Peer) -> Option<String> {
    let deadline = Instant::now() + WHOLE_WAIT;
    let mut all = Vec::new();
    let mut room = [0u8; 8192];
    loop {
        match read_some(peer, &mut room, deadline).ok()? {
            0 => break,
            read => all.extend_from_slice(&room[..read]),
        }
        if all.len() > LIMIT + TOKEN {
            return None;
        }
    }
    let all = String::from_utf8(all).ok()?;
    let (length, text) = all.split_once('\n')?;
    let plain = !length.is_empty() && length.bytes().all(|digit| digit.is_ascii_digit());
    let complete = plain && length.parse() == Ok(text.len());
    let sized = !text.is_empty() && text.len() <= LIMIT;
    (complete && sized).then(|| text.to_owned())
}

fn take(mut peer: impl Peer, token: Option<&str>, got: &Got) {
    if token.is_some_and(|token| !named(&mut peer, token)) {
        return;
    }
    let Some(text) = whole(&mut peer) else {
        return;
    };
    let kept = got.lock().unwrap_or_else(|held| held.into_inner())(text);
    if kept {
        let _ = peer.write_all(TAKEN);
    }
}

struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn serve(peer: impl Peer, token: Option<Arc<String>>, got: &Got, busy: &Arc<AtomicUsize>) {
    if busy.fetch_add(1, Ordering::SeqCst) >= AT_ONCE {
        busy.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let (got, counted) = (Arc::clone(got), Arc::clone(busy));
    let started = thread::Builder::new()
        .name("inbox-message".to_owned())
        .spawn(move || {
            let _slot = Slot(counted);
            take(peer, token.as_ref().map(|token| token.as_str()), &got);
        });
    if started.is_err() {
        busy.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(unix)]
fn open(home: &Path, got: Got) -> Result<Inbox, Error> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    let path = home.join(FILE);
    if UnixStream::connect(&path).is_ok() {
        return Err(Error::Taken);
    }
    std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700))?;
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    let closed = Arc::new(AtomicBool::new(false));
    let (stop, busy) = (Arc::clone(&closed), Arc::new(AtomicUsize::new(0)));
    listen(move || {
        for stream in listener.incoming() {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            match stream {
                Ok(stream) => serve(stream, None, &got, &busy),
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        }
    })?;
    Ok(Inbox {
        address: path.to_string_lossy().into_owned(),
        door: Door::File(path),
        closed,
    })
}

#[cfg(not(unix))]
fn open(_home: &Path, got: Got) -> Result<Inbox, Error> {
    let got = Arc::clone(&got);
    Inbox::open_loopback(move |text| {
        let got = got.lock().unwrap_or_else(|held| held.into_inner());
        got(text)
    })
}

fn hand_over(mut peer: impl Peer, head: &str, text: &str) -> io::Result<()> {
    peer.patience(WHOLE_WAIT)?;
    peer.write_all(format!("{head}{}\n", text.len()).as_bytes())?;
    peer.write_all(text.as_bytes())?;
    match peer.written() {
        Err(why) if why.kind() != io::ErrorKind::NotConnected => return Err(why),
        _ => {}
    }
    let deadline = Instant::now() + TAKEN_WAIT;
    let mut answer = [0u8; TAKEN.len()];
    let mut filled = 0;
    while filled < answer.len() {
        match read_some(&mut peer, &mut answer[filled..], deadline) {
            Ok(read) if read > 0 => filled += read,
            Ok(_) => return Err(io::Error::other(NOT_TAKEN)),
            Err(why) => return Err(io::Error::other(format!("{NOT_TAKEN}: {why}"))),
        }
    }
    if answer == TAKEN {
        Ok(())
    } else {
        Err(io::Error::other(NOT_TAKEN))
    }
}

fn post_loopback(rest: &str, text: &str) -> io::Result<()> {
    let refused = || io::Error::new(io::ErrorKind::InvalidInput, "not an inbox address");
    let (at, token) = rest.rsplit_once(':').ok_or_else(refused)?;
    let at: SocketAddr = at.parse().map_err(|_| refused())?;
    if !at.ip().is_loopback() {
        return Err(refused());
    }
    let stream = TcpStream::connect_timeout(&at, DIAL_WAIT)?;
    hand_over(stream, &format!("{token}\n"), text)
}

#[cfg(unix)]
fn post_file(address: &str, text: &str) -> io::Result<()> {
    hand_over(std::os::unix::net::UnixStream::connect(address)?, "", text)
}

#[cfg(not(unix))]
fn post_file(_address: &str, _text: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "not an inbox address",
    ))
}

pub fn post(address: &str, text: &str) -> io::Result<()> {
    if text.is_empty() || text.len() > LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a message is between one byte and one mebibyte",
        ));
    }
    match address.strip_prefix(LOOPBACK) {
        Some(rest) => post_loopback(rest, text),
        None => post_file(address, text),
    }
}
