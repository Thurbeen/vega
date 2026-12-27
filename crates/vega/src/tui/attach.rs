use std::io::{self, IsTerminal, Read, Write};
use std::num::NonZeroU16;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, KeyCode, KeyEvent, KeyModifiers, MouseButton,
    MouseEvent, MouseEventKind,
};
use crossterm::queue;
use term_stream::{Down, Size, Snapshot, Up};
use vt100::{MouseProtocolEncoding, MouseProtocolMode};

use super::Msg;
use crate::text::{clean, unsafe_to_show};

pub const LEAVE_NAME: &str = "alt+q or ctrl+]";

const CLEAR: &str = "\x1b[0m\x1b[2J\x1b[H\x1b[?25h";
const ENDED: &str = "the session ended";
const CLOSED: &str = "the stream to VEGA closed";
const SAID: usize = 2048;
const NO_TERMINAL: &str = "this needs a terminal";
const EXIT_GRACE: Duration = Duration::from_secs(2);
const SAID_WAIT: Duration = Duration::from_millis(300);

static VIEWS: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub enum Remote {
    Frame(Down),
    End,
}

#[derive(Debug)]
pub struct Pumped {
    pub ended: Result<(), String>,
    pub kept: Vec<Msg>,
}

fn alt_q(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::ALT)
        && !key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('q' | 'Q'))
}

fn leaves(key: &KeyEvent) -> bool {
    let chord = key.modifiers.contains(KeyModifiers::CONTROL)
        && !key.modifiers.contains(KeyModifiers::ALT)
        && matches!(key.code, KeyCode::Char(']' | '5'));
    chord || alt_q(key)
}

fn held(modifiers: KeyModifiers) -> u8 {
    1 + u8::from(modifiers.contains(KeyModifiers::SHIFT))
        + 2 * u8::from(modifiers.contains(KeyModifiers::ALT))
        + 4 * u8::from(modifiers.contains(KeyModifiers::CONTROL))
}

fn control(c: char) -> Option<u8> {
    match c {
        'a'..='z' | 'A'..='Z' => Some(c as u8 & 0x1f),
        '@' | ' ' | '2' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

fn arrow(letter: char, modifiers: KeyModifiers, application: bool) -> Vec<u8> {
    match (held(modifiers), application) {
        (1, true) => format!("\x1bO{letter}"),
        (1, false) => format!("\x1b[{letter}"),
        (held, _) => format!("\x1b[1;{held}{letter}"),
    }
    .into_bytes()
}

fn tilde(number: u8, modifiers: KeyModifiers) -> Vec<u8> {
    match held(modifiers) {
        1 => format!("\x1b[{number}~"),
        held => format!("\x1b[{number};{held}~"),
    }
    .into_bytes()
}

fn prefixed(alt: bool, mut bytes: Vec<u8>) -> Vec<u8> {
    if alt {
        bytes.insert(0, 0x1b);
    }
    bytes
}

pub fn encode(key: &KeyEvent, application: bool) -> Option<Vec<u8>> {
    let modifiers = key.modifiers;
    let alt = modifiers.contains(KeyModifiers::ALT);
    let ctrl = modifiers.contains(KeyModifiers::CONTROL);
    if modifiers.intersects(KeyModifiers::SUPER | KeyModifiers::HYPER | KeyModifiers::META) {
        return None;
    }
    Some(match key.code {
        KeyCode::Char(c) if ctrl && !alt => vec![control(c)?],
        KeyCode::Char(c) => prefixed(alt && !ctrl, c.to_string().into_bytes()),
        KeyCode::Enter => prefixed(alt, vec![b'\r']),
        KeyCode::Tab => prefixed(alt, vec![b'\t']),
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace => prefixed(alt, vec![0x7f]),
        KeyCode::Esc => prefixed(alt, vec![0x1b]),
        KeyCode::Up => arrow('A', modifiers, application),
        KeyCode::Down => arrow('B', modifiers, application),
        KeyCode::Right => arrow('C', modifiers, application),
        KeyCode::Left => arrow('D', modifiers, application),
        KeyCode::Home => arrow('H', modifiers, application),
        KeyCode::End => arrow('F', modifiers, application),
        KeyCode::Insert => tilde(2, modifiers),
        KeyCode::Delete => tilde(3, modifiers),
        KeyCode::PageUp => tilde(5, modifiers),
        KeyCode::PageDown => tilde(6, modifiers),
        KeyCode::F(n @ 1..=4) => vec![0x1b, b'O', b'P' + n - 1],
        KeyCode::F(n @ 5..=12) => {
            let number = [15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)];
            tilde(number, modifiers)
        }
        _ => return None,
    })
}

pub fn encode_mouse(
    event: &MouseEvent,
    mode: MouseProtocolMode,
    encoding: MouseProtocolEncoding,
) -> Option<Vec<u8>> {
    let button = |button: MouseButton| match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    };
    let (code, released, moving) = match event.kind {
        MouseEventKind::Down(pressed) => (button(pressed), false, false),
        MouseEventKind::Up(lifted) => (button(lifted), true, false),
        MouseEventKind::Drag(held) => (button(held) + 32, false, true),
        MouseEventKind::Moved => (35, false, true),
        MouseEventKind::ScrollUp => (64, false, false),
        MouseEventKind::ScrollDown => (65, false, false),
        MouseEventKind::ScrollLeft => (66, false, false),
        MouseEventKind::ScrollRight => (67, false, false),
    };
    let wanted = match mode {
        MouseProtocolMode::None => false,
        MouseProtocolMode::Press => !released && !moving,
        MouseProtocolMode::PressRelease => !moving,
        MouseProtocolMode::ButtonMotion => event.kind != MouseEventKind::Moved,
        MouseProtocolMode::AnyMotion => true,
    };
    if !wanted {
        return None;
    }
    let code = code + 4 * (held(event.modifiers) - 1);
    let (column, row) = (u32::from(event.column) + 1, u32::from(event.row) + 1);
    match encoding {
        MouseProtocolEncoding::Sgr => {
            let end = if released { 'm' } else { 'M' };
            Some(format!("\x1b[<{code};{column};{row}{end}").into_bytes())
        }
        MouseProtocolEncoding::Default => {
            let code = if released { 3 + (code & !3) } else { code };
            let byte = |value: u32| u8::try_from(value + 32).ok();
            Some(vec![
                0x1b,
                b'[',
                b'M',
                byte(u32::from(code))?,
                byte(column)?,
                byte(row)?,
            ])
        }
        MouseProtocolEncoding::Utf8 => None,
    }
}

pub fn paint(snapshot: &Snapshot) -> String {
    let rows = match &snapshot.alternate {
        Some(rows) => rows.as_slice(),
        None => {
            let all = snapshot.normal.as_slice();
            let shown = usize::from(snapshot.rows);
            if shown > 0 && all.len() > shown {
                &all[all.len() - shown..]
            } else {
                all
            }
        }
    };
    format!(
        "\x1b[0m\x1b[2J\x1b[H{}\x1b[0m\x1b[{};{}H",
        rows.join("\x1b[0m\r\n"),
        u32::from(snapshot.cursor.1) + 1,
        u32::from(snapshot.cursor.0) + 1
    )
}

fn shown(drawn: &str) -> String {
    drawn
        .chars()
        .filter(|&c| c < '\x7f' || !unsafe_to_show(c))
        .collect()
}

fn side(cells: u16) -> NonZeroU16 {
    NonZeroU16::new(cells).unwrap_or(NonZeroU16::MIN)
}

struct Glass<'a, W: Write> {
    parser: vt100::Parser,
    last: vt100::Screen,
    screen: &'a mut W,
    mouse: bool,
}

impl<'a, W: Write> Glass<'a, W> {
    fn new(screen: &'a mut W, rows: u16, cols: u16) -> io::Result<Self> {
        let parser = vt100::Parser::new(side(rows), side(cols), 0);
        let last = parser.screen().clone();
        screen.write_all(CLEAR.as_bytes())?;
        screen.flush()?;
        Ok(Self {
            parser,
            last,
            screen,
            mouse: false,
        })
    }

    fn follow_mouse(&mut self) {
        let wanted = self.parser.screen().mouse_protocol_mode() != MouseProtocolMode::None;
        if wanted != self.mouse {
            self.mouse = wanted;
            let _ = if wanted {
                queue!(self.screen, EnableMouseCapture)
            } else {
                queue!(self.screen, DisableMouseCapture)
            };
        }
    }

    fn mouse(&self, event: &MouseEvent) -> Option<Vec<u8>> {
        let screen = self.parser.screen();
        encode_mouse(
            event,
            screen.mouse_protocol_mode(),
            screen.mouse_protocol_encoding(),
        )
    }

    fn feed(&mut self, raw: &[u8]) -> io::Result<()> {
        self.parser.process(raw);
        let now = self.parser.screen().clone();
        let drawn = shown(&now.contents_diff(&self.last));
        self.last = now;
        self.screen.write_all(drawn.as_bytes())?;
        self.follow_mouse();
        self.screen.flush()
    }

    fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        self.parser.screen_mut().set_size(side(rows), side(cols));
        let now = self.parser.screen().clone();
        let drawn = format!("{CLEAR}{}", shown(&now.contents_formatted()));
        self.last = now;
        self.screen.write_all(drawn.as_bytes())?;
        self.screen.flush()
    }

    fn application(&self) -> bool {
        self.parser.screen().application_cursor()
    }
}

fn follow(view: u64, mut down: impl Read + Send + 'static, msgs: Sender<Msg>) {
    thread::spawn(move || {
        loop {
            let remote = match term_stream::read::<Down>(&mut down) {
                Ok(Some(frame)) => Remote::Frame(frame),
                Ok(None) | Err(_) => Remote::End,
            };
            let last = matches!(remote, Remote::End);
            if msgs.send(Msg::Remote(view, remote)).is_err() || last {
                return;
            }
        }
    });
}

pub fn pump(
    mut up: impl Write,
    down: impl Read + Send + 'static,
    msgs: &Sender<Msg>,
    inbox: &Receiver<Msg>,
    screen: &mut impl Write,
    rows: u16,
    cols: u16,
) -> Pumped {
    let mut kept = Vec::new();
    let ended = (|| -> io::Result<Result<(), String>> {
        term_stream::write(&mut up, &Up::Resize(Size { rows, cols }))?;
        let view = VIEWS.fetch_add(1, Ordering::Relaxed);
        follow(view, down, msgs.clone());
        let mut glass = Glass::new(screen, rows, cols)?;
        loop {
            let Ok(msg) = inbox.recv() else {
                return Ok(Ok(()));
            };
            let (at, msg) = match msg {
                Msg::At(at, msg) => (Some(at), *msg),
                msg => (None, msg),
            };
            match msg {
                Msg::Key(key) if leaves(&key) => {
                    let _ = term_stream::write(&mut up, &Up::Detach);
                    return Ok(Ok(()));
                }
                Msg::Key(key) => {
                    if let Some(typed) = encode(&key, glass.application()) {
                        term_stream::write(&mut up, &Up::Input(typed))?;
                    }
                }
                Msg::Mouse(event) => {
                    if let Some(moved) = glass.mouse(&event) {
                        term_stream::write(&mut up, &Up::Input(moved))?;
                    }
                }
                Msg::Paste(text) => term_stream::write(&mut up, &Up::Paste(text))?,
                Msg::Resize(cols, rows) => {
                    let _ = term_stream::write(&mut up, &Up::Resize(Size { rows, cols }));
                    glass.resize(rows, cols)?;
                    kept.push(Msg::Resize(cols, rows));
                }
                Msg::Remote(from, remote) if from == view => match remote {
                    Remote::Frame(Down::Snapshot(snapshot) | Down::Resync(snapshot)) => {
                        glass.feed(paint(&snapshot).as_bytes())?;
                    }
                    Remote::Frame(Down::Output(raw) | Down::State(raw)) => glass.feed(&raw)?,
                    Remote::Frame(Down::Exit(_)) => return Ok(Err(ENDED.to_owned())),
                    Remote::Frame(Down::Resized(size)) => glass.resize(size.rows, size.cols)?,
                    Remote::Frame(_) => {}
                    Remote::End => return Ok(Err(CLOSED.to_owned())),
                },
                Msg::Tick | Msg::Remote(..) => {}
                Msg::Stop(why) => {
                    kept.push(Msg::Stop(why));
                    return Ok(Ok(()));
                }
                other => kept.push(match at {
                    Some(at) => Msg::At(at, Box::new(other)),
                    None => other,
                }),
            }
        }
    })();
    Pumped {
        ended: ended.unwrap_or_else(|why| Err(format!("{CLOSED}: {why}"))),
        kept,
    }
}

pub(super) fn settle(mut child: Child) {
    let deadline = Instant::now() + EXIT_GRACE;
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(Duration::from_millis(15));
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub(super) fn view(argv: &[String], msgs: &Sender<Msg>, inbox: &Receiver<Msg>) -> Pumped {
    let refused = |why: String| Pumped {
        ended: Err(why),
        kept: Vec::new(),
    };
    let Some((program, args)) = argv.split_first() else {
        return refused("fleet named no way to open the session".to_owned());
    };
    let size = crossterm::terminal::size().ok();
    let (Some((cols, rows)), true) = (size, io::stdin().is_terminal()) else {
        return refused(NO_TERMINAL.to_owned());
    };
    let started = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(why) => return refused(why.to_string()),
    };
    let (Some(up), Some(down)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return refused("the session's stream could not be opened".to_owned());
    };
    let said = said(child.stderr.take());
    let mut screen = io::stdout();
    let mut pumped = pump(up, down, msgs, inbox, &mut screen, rows, cols);
    let _ = screen.write_all(b"\x1b[0m");
    let _ = queue!(screen, DisableMouseCapture);
    let _ = screen.flush();
    settle(child);
    if let Err(why) = &mut pumped.ended {
        let said = said.recv_timeout(SAID_WAIT).unwrap_or_default();
        let said = clean(said.trim());
        if !said.is_empty() {
            why.push_str(": ");
            why.push_str(&said);
        }
    }
    pumped
}

fn said(pipe: Option<impl Read + Send + 'static>) -> Receiver<String> {
    let (tell, told) = std::sync::mpsc::channel();
    let _ = thread::Builder::new().spawn(move || {
        let mut last = Vec::new();
        let mut room = [0u8; 1024];
        if let Some(mut pipe) = pipe {
            while let Ok(read @ 1..) = pipe.read(&mut room) {
                last.extend_from_slice(&room[..read]);
                let extra = last.len().saturating_sub(SAID);
                last.drain(..extra);
            }
        }
        let _ = tell.send(String::from_utf8_lossy(&last).into_owned());
    });
    told
}
