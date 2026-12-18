use std::io::{self, Write};

use ratatui::backend::{Backend, ClearType, CrosstermBackend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use ratatui::style::{Color, Modifier};

#[derive(Debug)]
pub struct Wire<W: Write>(CrosstermBackend<W>);

impl<W: Write> Wire<W> {
    pub fn new(to: W) -> Self {
        Self(CrosstermBackend::new(to))
    }
}

fn attributes(cell: &Cell) -> String {
    let mut codes = vec!["0".to_owned()];
    for (modifier, code) in [
        (Modifier::BOLD, "1"),
        (Modifier::DIM, "2"),
        (Modifier::UNDERLINED, "4"),
        (Modifier::REVERSED, "7"),
    ] {
        if cell.modifier.contains(modifier) {
            codes.push(code.to_owned());
        }
    }
    match cell.fg {
        Color::Red => codes.push("31".to_owned()),
        Color::Green => codes.push("32".to_owned()),
        Color::Yellow => codes.push("33".to_owned()),
        Color::Cyan => codes.push("36".to_owned()),
        Color::Rgb(r, g, b) => codes.push(format!("38;2;{r};{g};{b}")),
        _ => {}
    }
    if let Color::Rgb(r, g, b) = cell.bg {
        codes.push(format!("48;2;{r};{g};{b}"));
    }
    format!("\x1b[{}m", codes.join(";"))
}

impl<W: Write> Backend for Wire<W> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let mut out = String::new();
        let mut next = None;
        let mut look = None;
        for (x, y, cell) in content {
            if next != Some((x, y)) {
                out.push_str(&format!("\x1b[{};{}H", y + 1, x + 1));
            }
            if look != Some((cell.fg, cell.bg, cell.modifier)) {
                out.push_str(&attributes(cell));
                look = Some((cell.fg, cell.bg, cell.modifier));
            }
            out.push_str(cell.symbol());
            next = Some((x + 1, y));
        }
        if out.is_empty() {
            return Ok(());
        }
        out.push_str("\x1b[0m");
        self.0.write_all(out.as_bytes())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.0.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.0.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.0.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.0.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.0.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        self.0.clear_region(clear_type)
    }

    fn size(&self) -> io::Result<Size> {
        self.0.size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.0.window_size()
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.0)
    }
}
