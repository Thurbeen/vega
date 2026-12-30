use std::io::{self, IsTerminal, Read, Write};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::terminal::{disable_raw_mode, enable_raw_mode, size};
use serde::Deserialize;
use serde_json::json;

use crate::fleet::Client;
use crate::text::clean;

const LEAVE: u8 = 0x1d;
const LEAVE_KEY: &str = "93";
const CTRL: u8 = 4;
const LOCKS: u8 = 64 | 128;
const LONGEST_REASON: usize = 2000;
const LOOKS_AT_THE_SIZE: Duration = Duration::from_millis(200);
const LETS_GO_WITHIN: Duration = Duration::from_secs(1);
const LARGEST_FRAME: usize = 64 * 1024 * 1024;
const PLAIN_SCREEN: &str = "\x1b[?1049l\x1b[?2004l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1004l\x1b[?1006l\x1b[<u\x1b[>4m\x1b[?1l\x1b>\x1b7\x1b[r\x1b8\x1b[?25h\x1b[0m";

const SNAPSHOT: u8 = 0x02;
const OUTPUT: u8 = 0x03;
const RESYNC: u8 = 0x06;
const STATE: u8 = 0x07;
const EXIT: u8 = 0x08;
const INPUT: u8 = 0x81;
const RESIZE: u8 = 0x83;
const DETACH: u8 = 0x84;

#[derive(Deserialize)]
struct Snapshot {
    cursor: (u16, u16),
    normal: Vec<String>,
    alternate: Option<Vec<String>>,
}

impl Snapshot {
    fn draw(&self) -> String {
        let (screen, rows) = match &self.alternate {
            Some(rows) => ("\x1b[?1049h", rows),
            None => ("\x1b[?1049l", &self.normal),
        };
        let (column, row) = self.cursor;
        format!(
            "{screen}\x1b[0m\x1b[H\x1b[2J{}\x1b[0m\x1b[{};{}H",
            rows.join("\x1b[0m\r\n"),
            row.saturating_add(1),
            column.saturating_add(1)
        )
    }
}

enum End {
    Left,
    Exited,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Exit {
    Known {},
    Unknown { why: String },
}

enum Heard {
    Typed(Vec<u8>),
    Ended(io::Result<End>),
}

struct RawTerminal;

impl RawTerminal {
    fn take() -> io::Result<Self> {
        enable_raw_mode().map(|()| Self)
    }
}

impl Drop for RawTerminal {
    fn drop(&mut self) {
        let _ = write!(io::stdout(), "{PLAIN_SCREEN}\r\n");
        let _ = io::stdout().flush();
        let _ = disable_raw_mode();
    }
}

fn send(stream: &mut ChildStdin, kind: u8, payload: &[u8]) -> io::Result<()> {
    let length = u32::try_from(payload.len()).map_err(io::Error::other)?;
    stream.write_all(&[kind])?;
    stream.write_all(&length.to_be_bytes())?;
    stream.write_all(payload)?;
    stream.flush()
}

fn next_frame(stream: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0; 5];
    stream.read_exact(&mut head)?;
    let [kind, length @ ..] = head;
    let length = u32::from_be_bytes(length) as usize;
    if length > LARGEST_FRAME {
        return Err(io::Error::other("a frame is too large"));
    }
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload)?;
    Ok((kind, payload))
}

fn show(mut stream: ChildStdout) -> io::Result<End> {
    let mut screen = io::stdout();
    loop {
        let (kind, payload) = next_frame(&mut stream)?;
        match kind {
            SNAPSHOT | RESYNC => {
                let snapshot: Snapshot = serde_json::from_slice(&payload)?;
                screen.write_all(snapshot.draw().as_bytes())?;
            }
            OUTPUT | STATE => screen.write_all(&payload)?,
            EXIT => {
                return match serde_json::from_slice(&payload)? {
                    Exit::Known {} => Ok(End::Exited),
                    Exit::Unknown { why } => Err(io::Error::other(clean(&why))),
                };
            }
            _ => {}
        }
        screen.flush()?;
    }
}

fn listen(heard: &Sender<Heard>) {
    let mut keys = [0; 4096];
    while let Some(read) = io::stdin().read(&mut keys).ok().filter(|read| *read > 0) {
        if heard.send(Heard::Typed(keys[..read].to_vec())).is_err() {
            return;
        }
    }
    let _ = heard.send(Heard::Ended(Ok(End::Left)));
}

fn is_ctrl(modifiers: &str) -> bool {
    let (held, event) = modifiers.split_once(':').unwrap_or((modifiers, "1"));
    let held = held.parse::<u8>().ok().and_then(|held| held.checked_sub(1));
    event != "3" && held.is_some_and(|held| held & !LOCKS == CTRL)
}

fn leaves(keys: &[u8]) -> bool {
    let typed = String::from_utf8_lossy(keys);
    let mut sequences = typed.split("\x1b[").skip(1).filter_map(|rest| {
        let end = rest.find(['u', '~'])?;
        Some(rest[..end].split(';').collect::<Vec<_>>())
    });
    keys.contains(&LEAVE)
        || sequences.any(|parts| match parts[..] {
            ["27", modifiers, LEAVE_KEY] => is_ctrl(modifiers),
            [key, modifiers, ..] => key.split(':').next() == Some(LEAVE_KEY) && is_ctrl(modifiers),
            _ => false,
        })
}

fn relay(child: &mut Child, stream: &mut ChildStdin, heard: &Receiver<Heard>) -> io::Result<End> {
    let mut shown = None;
    let mut has_ended = false;
    loop {
        let now = size()?;
        if shown.replace(now) != Some(now) {
            let (cols, rows) = now;
            let sized = json!({"rows": rows, "cols": cols}).to_string();
            send(stream, RESIZE, sized.as_bytes())?;
        }
        match heard.recv_timeout(LOOKS_AT_THE_SIZE) {
            Ok(Heard::Typed(keys)) if leaves(&keys) => {
                return send(stream, DETACH, &[]).map(|()| End::Left);
            }
            Ok(Heard::Typed(keys)) => send(stream, INPUT, &keys)?,
            Ok(Heard::Ended(end)) => return end,
            Err(RecvTimeoutError::Disconnected) => return Ok(End::Left),
            Err(RecvTimeoutError::Timeout) if has_ended => {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            Err(RecvTimeoutError::Timeout) => has_ended = child.try_wait()?.is_some(),
        }
    }
}

fn open(argv: &[String]) -> io::Result<Child> {
    let [program, args @ ..] = argv else {
        return Err(io::Error::other("it named no program"));
    };
    Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

fn end(mut stream: Child) {
    let deadline = Instant::now() + LETS_GO_WITHIN;
    while Instant::now() < deadline {
        if matches!(stream.try_wait(), Ok(Some(_))) {
            return;
        }
        thread::sleep(LETS_GO_WITHIN / 50);
    }
    let _ = stream.kill();
    let _ = stream.wait();
}

struct Reason {
    last: Arc<Mutex<Vec<u8>>>,
    ended: Receiver<()>,
}

impl Reason {
    fn of(mut stderr: ChildStderr) -> Self {
        let last = Arc::new(Mutex::new(Vec::new()));
        let (done, ended) = mpsc::channel();
        let kept = Arc::clone(&last);
        thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Some(read) = stderr.read(&mut chunk).ok().filter(|read| *read > 0) {
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                kept.extend_from_slice(&chunk[..read]);
                let older = kept.len().saturating_sub(LONGEST_REASON);
                kept.drain(..older);
            }
            let _ = done.send(());
        });
        Self { last, ended }
    }

    fn told(self) -> String {
        let _ = self.ended.recv_timeout(LETS_GO_WITHIN);
        let last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        clean(String::from_utf8_lossy(&last).trim())
    }
}

pub fn look(client: &Client, task: &str) -> Result<String, String> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("look needs a terminal".to_owned());
    }
    let argv = client.stream(task).map_err(|why| clean(&why.to_string()))?;
    let failed = |why: io::Error| format!("the session of {task} could not be shown: {why}");
    let mut stream = open(&argv).map_err(failed)?;
    let (Some(mut keys), Some(screen)) = (stream.stdin.take(), stream.stdout.take()) else {
        return Err(failed(io::Error::other("it has no pipes")));
    };
    let reason = stream.stderr.take().map(Reason::of);
    let terminal = RawTerminal::take().map_err(failed)?;
    let (heard, relayed) = mpsc::channel();
    let ended = heard.clone();
    thread::spawn(move || listen(&heard));
    thread::spawn(move || {
        let _ = ended.send(Heard::Ended(show(screen)));
    });
    let ended = relay(&mut stream, &mut keys, &relayed);
    drop(keys);
    end(stream);
    drop(terminal);
    match ended {
        Ok(End::Left) => Ok(format!(
            "You left the session of {task}. The worker goes on."
        )),
        Ok(End::Exited) => Ok(format!("The session of {task} ended.")),
        Err(why) => {
            let told = reason.map(Reason::told).unwrap_or_default();
            Err(failed(if told.is_empty() {
                why
            } else {
                io::Error::other(told)
            }))
        }
    }
}
