use std::io::{self, Read, Write};
use std::num::NonZeroU16;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use term_stream::{Capability, Down, Exit, Hello, Size, Snapshot, Up};
use vega::tui::{LEAVE_NAME, Msg, Pumped, encode, encode_mouse, paint, pump};

const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Shared {
    fn raw(&self) -> Vec<u8> {
        self.0.lock().expect("the buffer").clone()
    }

    fn text(&self) -> String {
        String::from_utf8(self.raw()).expect("text")
    }
}

impl Write for Shared {
    fn write(&mut self, raw: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("the buffer").extend_from_slice(raw);
        Ok(raw.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Blocked;

impl Read for Blocked {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        loop {
            thread::park();
        }
    }
}

struct View {
    up: Shared,
    screen: Shared,
    keys: Sender<Msg>,
    pumped: JoinHandle<Pumped>,
}

fn view(frames: &[Down], open: bool) -> View {
    let mut down = Vec::new();
    for frame in frames {
        down.extend(term_stream::to_bytes(frame));
    }
    let (up, screen) = (Shared::default(), Shared::default());
    let (keys, inbox) = mpsc::channel();
    let (to, mut glass, msgs) = (up.clone(), screen.clone(), keys.clone());
    let pumped = thread::spawn(move || {
        let down: Box<dyn Read + Send> = if open {
            Box::new(io::Cursor::new(down).chain(Blocked))
        } else {
            Box::new(io::Cursor::new(down))
        };
        pump(to, down, &msgs, &inbox, &mut glass, 24, 80)
    });
    View {
        up,
        screen,
        keys,
        pumped,
    }
}

fn drawn(raw: &[u8]) -> vt100::Parser {
    let side = |cells| NonZeroU16::new(cells).expect("a size");
    let mut terminal = vt100::Parser::new(side(24), side(80), 0);
    terminal.process(raw);
    terminal
}

fn until(shows: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + PATIENCE;
    while !shows() {
        assert!(Instant::now() < deadline, "never: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn typed(code: KeyCode, modifiers: KeyModifiers) -> Msg {
    Msg::Key(KeyEvent::new(code, modifiers))
}

fn sent(up: &Shared) -> Vec<Up> {
    let raw = up.raw();
    let mut raw = raw.as_slice();
    let mut frames = Vec::new();
    while let Some(frame) = term_stream::read::<Up>(&mut raw).expect("a frame") {
        frames.push(frame);
    }
    frames
}

const CAPTURE_IS_WRITTEN: bool = !cfg!(windows);

fn ready() -> Down {
    Down::Output(b"ready".to_vec())
}

fn snapshot() -> Snapshot {
    Snapshot {
        cols: 20,
        rows: 2,
        cursor: (3, 1),
        normal: vec![
            "old".to_owned(),
            "line one".to_owned(),
            "line two".to_owned(),
        ],
        alternate: None,
    }
}

#[test]
fn a_view_sizes_first_paints_the_screen_types_and_leaves_without_stopping_the_session() {
    let view = view(
        &[
            Down::Hello(Hello {
                version: 1,
                capabilities: vec![Capability::Snapshot],
            }),
            Down::Snapshot(snapshot()),
            Down::Output(b"typed".to_vec()),
            Down::SizedElsewhere(false),
        ],
        true,
    );
    until(
        || {
            drawn(&view.screen.raw())
                .screen()
                .contents()
                .contains("typed")
        },
        "the output is drawn",
    );
    for msg in [
        typed(KeyCode::Char('h'), KeyModifiers::NONE),
        Msg::At(
            Instant::now(),
            Box::new(typed(KeyCode::Char('i'), KeyModifiers::NONE)),
        ),
        Msg::Tick,
        typed(KeyCode::Char('5'), KeyModifiers::CONTROL),
    ] {
        view.keys.send(msg).expect("the view listens");
    }
    let _ = view
        .keys
        .send(typed(KeyCode::Char('n'), KeyModifiers::NONE));
    let pumped = view.pumped.join().expect("the view ends");
    assert_eq!(pumped.ended, Ok(()));
    assert!(pumped.kept.is_empty(), "{:?}", pumped.kept);
    assert_eq!(
        sent(&view.up),
        [
            Up::Resize(Size { rows: 24, cols: 80 }),
            Up::Input(b"h".to_vec()),
            Up::Input(b"i".to_vec()),
            Up::Detach
        ],
        "the size comes first, the leave key detaches and nothing follows it"
    );
    let terminal = drawn(&view.screen.raw());
    let shown = terminal.screen().contents();
    assert_eq!(shown, "line one\nlintyped", "{shown:?}");
    assert_eq!(terminal.screen().cursor_position(), (1, 8));
    assert_eq!(LEAVE_NAME, "alt+q or ctrl+]");
}

#[test]
fn a_snapshot_is_painted_from_the_rows_on_screen() {
    assert_eq!(
        paint(&snapshot()),
        "\x1b[0m\x1b[2J\x1b[Hline one\x1b[0m\r\nline two\x1b[0m\x1b[2;4H"
    );
    let other = Snapshot {
        alternate: Some(vec!["the other screen".to_owned()]),
        ..snapshot()
    };
    assert!(paint(&other).contains("\x1b[Hthe other screen\x1b[0m"));
}

#[test]
fn the_attached_terminal_draws_cells_and_nothing_else_on_the_users_terminal() {
    let hostile = "\x1b]0;an invented title\x07\x1b]2;another\x1b\\\x1b]52;c;aW52ZW50ZWQ=\x07\
        \x1b[?1000h\x1b[?1006h\x1b[?2004h\x1b[?1004h\x1b[?1049h\x1b[6n\x1b[c\x1b[>0q\x1b[5 q\
        \x1bP+q544e\x1b\\\x1b[999;999Hend\x1b[2;2Ha\u{9b}31mb\u{202e}c\u{200b}d\x07";
    let view = view(
        &[
            Down::Snapshot(snapshot()),
            Down::State(b"\x1b]0;a title in a state frame\x07\x1b[?1h".to_vec()),
            Down::Output(hostile.as_bytes().to_vec()),
            Down::Resync(Snapshot {
                normal: vec!["\x1b]0;a title in a row\x07safe row".to_owned()],
                ..snapshot()
            }),
            Down::Exit(Exit::Known { code: Some(0) }),
        ],
        true,
    );
    let pumped = view.pumped.join().expect("the view ends");
    assert_eq!(pumped.ended, Err("the session ended".to_owned()));
    let wire = view.screen.text();
    for (at, _) in wire.match_indices('\x1b') {
        assert_eq!(
            wire[at + 1..].chars().next(),
            Some('['),
            "an escape that is not a plain sequence: {wire:?}"
        );
    }
    for sequence in wire.split("\x1b[").skip(1) {
        let end = sequence
            .find(|c: char| !(c.is_ascii_digit() || c == ';' || c == '?'))
            .expect("a sequence ends");
        let (numbers, last) = (&sequence[..end], &sequence[end..end + 1]);
        let private = numbers.starts_with('?');
        assert!(
            if private {
                matches!(
                    numbers,
                    "?25" | "?1000" | "?1002" | "?1003" | "?1006" | "?1015"
                ) && matches!(last, "h" | "l")
            } else {
                matches!(
                    last,
                    "m" | "H" | "J" | "K" | "C" | "D" | "A" | "B" | "G" | "X"
                )
            },
            "the view wrote \\x1b[{numbers}{last}: {wire:?}"
        );
    }
    for hidden in [
        "title",
        "another",
        "aW52",
        '\u{9b}'.to_string().as_str(),
        "\u{202e}",
        "\u{200b}",
        "\x07",
    ] {
        assert!(
            !wire.contains(hidden),
            "{hidden:?} reached the terminal: {wire:?}"
        );
    }
    assert_eq!(drawn(wire.as_bytes()).screen().contents(), "safe row");
}

#[test]
fn a_view_sends_a_paste_and_a_new_size_and_keeps_what_is_not_for_it() {
    let view = view(&[Down::Snapshot(snapshot())], true);
    for msg in [
        Msg::Paste("two\nlines".to_owned()),
        Msg::Resize(100, 40),
        Msg::FleetMessage(vega::home::Waiting {
            id: 1,
            text: "an invented message".to_owned(),
            told: false,
        }),
        Msg::Remote(0, vega::tui::Remote::End),
        typed(KeyCode::Up, KeyModifiers::NONE),
        Msg::Stop(String::new()),
    ] {
        view.keys.send(msg).expect("the view listens");
    }
    let pumped = view.pumped.join().expect("the view ends");
    assert_eq!(pumped.ended, Ok(()));
    assert!(
        matches!(
            &pumped.kept[..],
            [Msg::Resize(100, 40), Msg::FleetMessage(arrived), Msg::Stop(_)] if arrived.text == "an invented message"
        ),
        "{:?}",
        pumped.kept
    );
    assert_eq!(
        sent(&view.up),
        [
            Up::Resize(Size { rows: 24, cols: 80 }),
            Up::Paste("two\nlines".to_owned()),
            Up::Resize(Size {
                rows: 40,
                cols: 100
            }),
            Up::Input(b"\x1b[A".to_vec()),
        ],
        "a stop leaves without a detach: the stream closes with the view"
    );
}

#[test]
fn a_stream_that_closes_on_its_own_is_not_reported_as_a_way_out() {
    let view = view(&[Down::Output(b"gone".to_vec())], false);
    let pumped = view.pumped.join().expect("the view ends");
    assert_eq!(pumped.ended, Err("the stream to VEGA closed".to_owned()));
}

#[test]
fn keys_are_sent_as_a_terminal_would_send_them() {
    let key = |code, modifiers| KeyEvent::new(code, modifiers);
    let none = KeyModifiers::NONE;
    for (code, modifiers, application, want) in [
        (KeyCode::Char('é'), none, false, "é".as_bytes()),
        (KeyCode::Char('c'), KeyModifiers::CONTROL, false, b"\x03"),
        (KeyCode::Char('x'), KeyModifiers::ALT, false, b"\x1bx"),
        (
            KeyCode::Char('@'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
            false,
            b"@",
        ),
        (KeyCode::Enter, none, false, b"\r"),
        (KeyCode::Backspace, none, false, b"\x7f"),
        (KeyCode::Esc, none, false, b"\x1b"),
        (KeyCode::Up, none, false, b"\x1b[A"),
        (KeyCode::Up, none, true, b"\x1bOA"),
        (KeyCode::Left, KeyModifiers::CONTROL, true, b"\x1b[1;5D"),
        (KeyCode::PageDown, none, false, b"\x1b[6~"),
        (KeyCode::F(1), none, false, b"\x1bOP"),
        (KeyCode::F(5), none, false, b"\x1b[15~"),
    ] {
        assert_eq!(
            encode(&key(code, modifiers), application).as_deref(),
            Some(want),
            "{code:?} {modifiers:?}"
        );
    }
    assert_eq!(encode(&key(KeyCode::CapsLock, none), false), None);
    for held in [KeyModifiers::SUPER, KeyModifiers::HYPER, KeyModifiers::META] {
        assert_eq!(
            encode(&key(KeyCode::Char('k'), held), false),
            None,
            "a {held:?} chord the terminal reports is not typed into the remote"
        );
    }
}

#[test]
fn f12_belongs_to_the_pane_and_does_not_leave() {
    let view = view(
        &[
            Down::Snapshot(snapshot()),
            Down::Resized(Size { rows: 10, cols: 40 }),
        ],
        true,
    );
    view.keys
        .send(typed(KeyCode::F(12), KeyModifiers::NONE))
        .expect("the view listens");
    view.keys
        .send(typed(KeyCode::Char('q'), KeyModifiers::ALT))
        .expect("the view listens");
    let pumped = view.pumped.join().expect("the view ends");
    assert_eq!(pumped.ended, Ok(()));
    assert!(
        sent(&view.up).contains(&Up::Input(b"\x1b[24~".to_vec())),
        "F12 did not reach the pane: {:?}",
        sent(&view.up)
    );
}

#[test]
fn alt_q_leaves_too_for_keyboards_where_the_bracket_needs_altgr() {
    let view = view(
        &[
            Down::Snapshot(snapshot()),
            Down::Resized(Size { rows: 10, cols: 40 }),
        ],
        true,
    );
    view.keys
        .send(typed(
            KeyCode::Char(']'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ))
        .expect("the view listens");
    view.keys
        .send(typed(KeyCode::Char('q'), KeyModifiers::ALT))
        .expect("the view listens");
    let pumped = view.pumped.join().expect("the view ends");
    assert_eq!(pumped.ended, Ok(()));
    assert_eq!(sent(&view.up).last(), Some(&Up::Detach));
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn the_mouse_reaches_vega_only_while_it_asks_for_it_and_the_terminal_gets_it_back() {
    let click = mouse(MouseEventKind::Down(MouseButton::Left), 9, 4);
    let view = view(&[Down::Snapshot(snapshot())], true);
    until(|| view.screen.text().contains("line two"), "the snapshot");
    view.keys.send(Msg::Mouse(click)).expect("a click");
    view.keys
        .send(typed(KeyCode::Char('a'), KeyModifiers::NONE))
        .expect("a key");
    until(|| sent(&view.up).len() == 2, "the key");
    assert_eq!(
        sent(&view.up)[1],
        Up::Input(b"a".to_vec()),
        "a click went to a program that did not ask for the mouse"
    );
    assert!(!view.screen.text().contains("?1000h"));
    view.keys
        .send(typed(KeyCode::Char(']'), KeyModifiers::CONTROL))
        .expect("the way out");
    view.pumped.join().expect("the view ends");

    let asks = Down::State(b"\x1b[?1003h\x1b[?1006h".to_vec());
    let view = self::view(&[Down::Snapshot(snapshot()), asks, ready()], true);
    until(|| view.screen.text().contains("ready"), "the program asked");
    assert!(
        !CAPTURE_IS_WRITTEN || view.screen.text().contains("?1000h"),
        "the terminal was not asked for the mouse"
    );
    view.keys.send(Msg::Mouse(click)).expect("a click");
    view.keys
        .send(Msg::Mouse(mouse(MouseEventKind::ScrollUp, 0, 0)))
        .expect("the wheel");
    until(|| sent(&view.up).len() == 3, "the mouse");
    assert_eq!(
        sent(&view.up)[1..],
        [
            Up::Input(b"\x1b[<0;10;5M".to_vec()),
            Up::Input(b"\x1b[<64;1;1M".to_vec())
        ]
    );
    view.keys
        .send(typed(KeyCode::Char(']'), KeyModifiers::CONTROL))
        .expect("the way out");
    view.pumped.join().expect("the view ends");
}

#[test]
fn a_mouse_event_is_written_as_the_program_asked() {
    use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};
    let press = mouse(MouseEventKind::Down(MouseButton::Right), 2, 3);
    let lift = mouse(MouseEventKind::Up(MouseButton::Left), 2, 3);
    let moved = mouse(MouseEventKind::Moved, 0, 0);
    let drag = mouse(MouseEventKind::Drag(MouseButton::Left), 1, 1);
    assert_eq!(encode_mouse(&press, Mode::None, Encoding::Sgr), None);
    assert_eq!(
        encode_mouse(&press, Mode::Press, Encoding::Sgr),
        Some(b"\x1b[<2;3;4M".to_vec())
    );
    assert_eq!(encode_mouse(&lift, Mode::Press, Encoding::Sgr), None);
    assert_eq!(
        encode_mouse(&lift, Mode::PressRelease, Encoding::Sgr),
        Some(b"\x1b[<0;3;4m".to_vec())
    );
    assert_eq!(
        encode_mouse(&moved, Mode::ButtonMotion, Encoding::Sgr),
        None
    );
    assert_eq!(
        encode_mouse(&drag, Mode::ButtonMotion, Encoding::Sgr),
        Some(b"\x1b[<32;2;2M".to_vec())
    );
    assert_eq!(
        encode_mouse(&moved, Mode::AnyMotion, Encoding::Sgr),
        Some(b"\x1b[<35;1;1M".to_vec())
    );
    assert_eq!(
        encode_mouse(&lift, Mode::PressRelease, Encoding::Default),
        Some(vec![0x1b, b'[', b'M', 35, 35, 36])
    );
    let far = mouse(MouseEventKind::Down(MouseButton::Left), 300, 3);
    assert_eq!(encode_mouse(&far, Mode::Press, Encoding::Default), None);
    assert_eq!(encode_mouse(&press, Mode::Press, Encoding::Utf8), None);
}

#[test]
fn the_terminal_gets_its_mouse_back_when_the_program_stops_asking() {
    let on = Down::State(b"\x1b[?1000h\x1b[?1006h".to_vec());
    let off = Down::State(b"\x1b[?1000l".to_vec());
    let view = view(&[Down::Snapshot(snapshot()), on, off, ready()], true);
    until(
        || view.screen.text().contains("ready"),
        "the program stopped asking",
    );
    let text = view.screen.text();
    assert!(
        !CAPTURE_IS_WRITTEN
            || text
                .find("?1000h")
                .is_some_and(|at| text[at..].contains("?1000l")),
        "the mouse was not given back: {text:?}"
    );
    view.keys
        .send(typed(KeyCode::Char(']'), KeyModifiers::CONTROL))
        .expect("the way out");
    view.pumped.join().expect("the view ends");
}

#[test]
fn a_mouse_event_carries_its_modifiers() {
    use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};
    let held = |kind, modifiers| MouseEvent {
        kind,
        column: 0,
        row: 0,
        modifiers,
    };
    let cases = [
        (
            MouseEventKind::Down(MouseButton::Left),
            KeyModifiers::SHIFT,
            "4",
        ),
        (
            MouseEventKind::Down(MouseButton::Left),
            KeyModifiers::ALT,
            "8",
        ),
        (
            MouseEventKind::Down(MouseButton::Left),
            KeyModifiers::CONTROL,
            "16",
        ),
        (
            MouseEventKind::ScrollUp,
            KeyModifiers::SHIFT | KeyModifiers::ALT | KeyModifiers::CONTROL,
            "92",
        ),
    ];
    for (kind, modifiers, code) in cases {
        assert_eq!(
            encode_mouse(&held(kind, modifiers), Mode::AnyMotion, Encoding::Sgr),
            Some(format!("\x1b[<{code};1;1M").into_bytes()),
            "{kind:?} with {modifiers:?}"
        );
    }
}
