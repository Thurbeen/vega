use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

pub const ADDRESS: &str = "VEGA_SOCKET";
pub const FILE: &str = "vega.sock";

const LIMIT: u64 = 1 << 20;
const READ_WAIT: Duration = Duration::from_secs(5);
const DIAL_WAIT: Duration = Duration::from_secs(1);
const LOOPBACK: &str = "tcp:";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Another VEGA already listens for Fleet's messages on this home.")]
    Taken,
    #[error("Fleet's messages cannot arrive: {0}")]
    Closed(#[from] io::Error),
}

#[derive(Debug)]
pub struct Inbox {
    address: String,
    file: Option<PathBuf>,
}

impl Inbox {
    pub fn open(home: &Path, got: impl Fn(String) + Send + 'static) -> Result<Self, Error> {
        open(home, got)
    }

    pub fn open_loopback(got: impl Fn(String) + Send + 'static) -> Result<Self, Error> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let mut raw = [0u8; 16];
        getrandom::fill(&mut raw).map_err(|why| io::Error::other(why.to_string()))?;
        let token: String = raw.iter().map(|byte| format!("{byte:02x}")).collect();
        let address = format!("{LOOPBACK}127.0.0.1:{port}:{token}");
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let _ = stream.set_read_timeout(Some(READ_WAIT));
                let raw = read(stream);
                let named = raw
                    .split_once('\n')
                    .filter(|(given, _)| same(given.as_bytes(), token.as_bytes()));
                if let Some((_, text)) = named.filter(|(_, text)| !text.is_empty()) {
                    got(text.to_owned());
                }
            }
        });
        Ok(Self {
            address,
            file: None,
        })
    }

    pub fn address(&self) -> &str {
        &self.address
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

fn read(stream: impl Read) -> String {
    let mut raw = Vec::new();
    let _ = stream.take(LIMIT).read_to_end(&mut raw);
    String::from_utf8_lossy(&raw).into_owned()
}

#[cfg(unix)]
fn open(home: &Path, got: impl Fn(String) + Send + 'static) -> Result<Inbox, Error> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    let path = home.join(FILE);
    if UnixStream::connect(&path).is_ok() {
        return Err(Error::Taken);
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let _ = stream.set_read_timeout(Some(READ_WAIT));
            let text = read(stream);
            if !text.is_empty() {
                got(text);
            }
        }
    });
    Ok(Inbox {
        address: path.to_string_lossy().into_owned(),
        file: Some(path),
    })
}

#[cfg(not(unix))]
fn open(_home: &Path, got: impl Fn(String) + Send + 'static) -> Result<Inbox, Error> {
    Inbox::open_loopback(got)
}

fn post_loopback(rest: &str, text: &str) -> io::Result<()> {
    let refused = || io::Error::new(io::ErrorKind::InvalidInput, "not an inbox address");
    let (at, token) = rest.rsplit_once(':').ok_or_else(refused)?;
    let at: SocketAddr = at.parse().map_err(|_| refused())?;
    if !at.ip().is_loopback() {
        return Err(refused());
    }
    let mut stream = TcpStream::connect_timeout(&at, DIAL_WAIT)?;
    stream.write_all(format!("{token}\n{text}").as_bytes())
}

#[cfg(unix)]
fn post_file(address: &str, text: &str) -> io::Result<()> {
    let mut stream = std::os::unix::net::UnixStream::connect(address)?;
    stream.write_all(text.as_bytes())
}

#[cfg(not(unix))]
fn post_file(_address: &str, _text: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "not an inbox address",
    ))
}

pub fn post(address: &str, text: &str) -> io::Result<()> {
    match address.strip_prefix(LOOPBACK) {
        Some(rest) => post_loopback(rest, text),
        None => post_file(address, text),
    }
}
