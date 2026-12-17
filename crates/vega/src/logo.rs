use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Calm,
    Waiting,
    Thinking,
    Speaking,
    Trouble,
}

impl State {
    pub const ALL: [Self; 5] = [
        Self::Calm,
        Self::Waiting,
        Self::Thinking,
        Self::Speaking,
        Self::Trouble,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Waiting => "waiting for you",
            Self::Thinking => "thinking",
            Self::Speaking => "speaking",
            Self::Trouble => "a worker in trouble",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Large,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Plain,
    Named,
    Indexed,
    True,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Bold,
    Dim,
    Cyan,
    Yellow,
    Red,
    BoldRed,
    DimRed,
}

impl Tone {
    fn of(role: &str) -> Self {
        match role {
            "36" => Self::Cyan,
            "33" => Self::Yellow,
            "1;31" => Self::BoldRed,
            "31" => Self::Red,
            "2;31" => Self::DimRed,
            "2" => Self::Dim,
            "1" => Self::Bold,
            _ => Self::Plain,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub glyph: char,
    pub tone: Tone,
}

impl Cell {
    const BLANK: Self = Self {
        glyph: ' ',
        tone: Tone::Plain,
    };

    fn plain(glyph: char) -> Self {
        Self {
            glyph,
            tone: Tone::Plain,
        }
    }

    fn named(colour: bool, of: Rgb, glyph: char) -> Self {
        match named(of) {
            _ if !colour => Self::plain(glyph),
            "" => Self::BLANK,
            role => Self {
                glyph,
                tone: Tone::of(role),
            },
        }
    }

    fn halves(colour: bool, top: Option<Rgb>, bottom: Option<Rgb>) -> Self {
        match (top, bottom) {
            (None, None) => Self::BLANK,
            (Some(_), Some(_)) if !colour => Self::plain('█'),
            (Some(top), Some(bottom)) if named(top).is_empty() => Self::named(colour, bottom, '▄'),
            (Some(top), Some(bottom)) if named(bottom).is_empty() => Self::named(colour, top, '▀'),
            (Some(top), Some(_)) => Self::named(colour, top, '█'),
            (Some(top), None) => Self::named(colour, top, '▀'),
            (None, Some(bottom)) => Self::named(colour, bottom, '▄'),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    pub const fn hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xff) as f64,
            g: ((value >> 8) & 0xff) as f64,
            b: (value & 0xff) as f64,
        }
    }

    fn css(self) -> String {
        format!(
            "#{:02x}{:02x}{:02x}",
            self.r as i64, self.g as i64, self.b as i64
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub needs: Rgb,
    pub error: Rgb,
    pub border: Rgb,
}

pub const REFERENCE: Palette = Palette {
    background: Rgb::hex(0x1c2027),
    text: Rgb::hex(0xdde1e8),
    muted: Rgb::hex(0xa0a8b6),
    accent: Rgb::hex(0x93b8de),
    needs: Rgb::hex(0xe5b567),
    error: Rgb::hex(0xe06c75),
    border: Rgb::hex(0x5b6474),
};

pub const LIGHT: Palette = Palette {
    background: Rgb::hex(0xffffff),
    text: Rgb::hex(0x1f2328),
    muted: Rgb::hex(0x59636e),
    accent: Rgb::hex(0x0969da),
    needs: Rgb::hex(0x9a6700),
    error: Rgb::hex(0xcf222e),
    border: Rgb::hex(0x8c959f),
};

pub const START_FRAMES: u32 = 30;
pub const STILL_FRAME: u32 = START_FRAMES + 11;
pub const LINE_WIDTH: usize = 9;

const RED: Rgb = Rgb::hex(0xb8231b);
const WHITE: Rgb = Rgb::hex(0xffffff);

type Point = (f64, f64);

struct Glyph {
    width: f64,
    outer: &'static [Point],
    hole: &'static [Point],
}

const GLYPHS: [Glyph; 4] = [
    Glyph {
        width: 1.0,
        outer: &[
            (0.0, 0.0),
            (0.31, 0.0),
            (0.5, 0.60),
            (0.69, 0.0),
            (1.0, 0.0),
            (0.63, 1.0),
            (0.37, 1.0),
        ],
        hole: &[],
    },
    Glyph {
        width: 0.80,
        outer: &[
            (0.0, 0.0),
            (1.0, 0.0),
            (0.86, 0.23),
            (0.38, 0.23),
            (0.38, 0.39),
            (0.80, 0.39),
            (0.70, 0.61),
            (0.38, 0.61),
            (0.38, 0.77),
            (0.86, 0.77),
            (1.0, 1.0),
            (0.0, 1.0),
        ],
        hole: &[],
    },
    Glyph {
        width: 0.92,
        outer: &[
            (0.20, 0.0),
            (1.0, 0.0),
            (0.86, 0.23),
            (0.34, 0.23),
            (0.34, 0.77),
            (0.66, 0.77),
            (0.66, 0.62),
            (0.48, 0.62),
            (0.57, 0.42),
            (1.0, 0.42),
            (1.0, 0.82),
            (0.80, 1.0),
            (0.20, 1.0),
            (0.0, 0.82),
            (0.0, 0.18),
        ],
        hole: &[],
    },
    Glyph {
        width: 1.0,
        outer: &[
            (0.37, 0.0),
            (0.63, 0.0),
            (1.0, 1.0),
            (0.70, 1.0),
            (0.635, 0.80),
            (0.365, 0.80),
            (0.30, 1.0),
            (0.0, 1.0),
        ],
        hole: &[(0.5, 0.30), (0.59, 0.60), (0.41, 0.60)],
    },
];

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    Rgb {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
    }
}

fn inside(poly: &[Point], x: f64, y: f64) -> bool {
    let mut within = false;
    for (i, a) in poly.iter().enumerate() {
        let b = poly[(i + poly.len() - 1) % poly.len()];
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            within = !within;
        }
    }
    within
}

#[derive(Debug)]
struct Raster {
    w: usize,
    h: usize,
    mask: Vec<Vec<bool>>,
    letter: Vec<Vec<i64>>,
    core_x: i64,
    core_y: i64,
}

impl Raster {
    fn on(&self, x: i64, y: i64) -> bool {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return false;
        };
        self.mask
            .get(y)
            .and_then(|row| row.get(x))
            .copied()
            .unwrap_or(false)
    }
}

fn rasterise(height: usize) -> Raster {
    let unit = height as f64 * 0.95;
    let gap = (height / 8).max(1);
    let widths: Vec<usize> = GLYPHS
        .iter()
        .map(|g| (g.width * unit).round() as usize)
        .collect();
    let total = widths.iter().sum::<usize>() + gap * (GLYPHS.len() - 1);
    let mut raster = Raster {
        w: total,
        h: height,
        mask: vec![vec![false; total]; height],
        letter: vec![vec![0; total]; height],
        core_x: 0,
        core_y: 0,
    };
    let mut x0 = 0;
    for ((g, &width), index) in GLYPHS.iter().zip(&widths).zip(0..) {
        for y in 0..height {
            for x in 0..width {
                let mut hits = 0;
                for sy in 0..3 {
                    for sx in 0..3 {
                        let px = (x as f64 + (f64::from(sx) + 0.5) / 3.0) / width as f64;
                        let py = (y as f64 + (f64::from(sy) + 0.5) / 3.0) / height as f64;
                        if inside(g.outer, px, py) && !inside(g.hole, px, py) {
                            hits += 1;
                        }
                    }
                }
                raster.mask[y][x0 + x] = hits >= 5;
                raster.letter[y][x0 + x] = index;
            }
        }
        if !g.hole.is_empty() {
            raster.core_x = (x0 + width / 2) as i64;
            raster.core_y = (height as f64 * 0.50) as i64;
        }
        x0 += width + gap;
    }
    raster
}

fn raster_for(size: Size) -> &'static Raster {
    static LARGE: OnceLock<Raster> = OnceLock::new();
    static COMPACT: OnceLock<Raster> = OnceLock::new();
    match size {
        Size::Large => LARGE.get_or_init(|| rasterise(16)),
        Size::Compact => COMPACT.get_or_init(|| rasterise(8)),
    }
}

fn state_colour(p: &Palette, state: State) -> Rgb {
    match state {
        State::Waiting => p.needs,
        State::Thinking => p.accent,
        State::Speaking => p.text,
        State::Trouble => p.error,
        State::Calm => mix(p.accent, p.muted, 0.5),
    }
}

const SIN: [u64; 6] = [
    0x3de5_d8fd_1fd1_9ccd,
    0xbe5a_e5e5_a929_1f5d,
    0x3ec7_1de3_567d_48a1,
    0xbf2a_01a0_19bf_df03,
    0x3f81_1111_1110_f7d0,
    0xbfc5_5555_5555_5548,
];
const COS: [u64; 6] = [
    0xbda8_fa49_a086_1a9b,
    0x3e21_ee9d_7b4e_3f05,
    0xbe92_7e4f_7eac_4bc6,
    0x3efa_01a0_19c8_44f5,
    0xbf56_c16c_16c1_4f91,
    0x3fa5_5555_5555_554b,
];
const PI4: [u64; 3] = [
    0x3fe9_21fb_4000_0000,
    0x3e64_442d_0000_0000,
    0x3ce8_4698_98cc_5170,
];
const REDUCE_THRESHOLD: f64 = 536_870_912.0;

fn horner(coefficients: [u64; 6], zz: f64) -> f64 {
    coefficients
        .into_iter()
        .map(f64::from_bits)
        .reduce(|sum, next| sum * zz + next)
        .unwrap_or(0.0)
}

fn sin(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() || x.abs() >= REDUCE_THRESHOLD {
        return x.sin();
    }
    let mut negative = x < 0.0;
    let x = x.abs();
    let mut j = (x * (2.0 * std::f64::consts::FRAC_2_PI)) as u64;
    if j & 1 == 1 {
        j += 1;
    }
    let y = j as f64;
    j &= 7;
    let [a, b, c] = PI4.map(f64::from_bits);
    let z = ((x - y * a) - y * b) - y * c;
    if j > 3 {
        negative = !negative;
        j -= 4;
    }
    let zz = z * z;
    let value = if j == 1 || j == 2 {
        1.0 - 0.5 * zz + zz * zz * horner(COS, zz)
    } else {
        z + z * zz * horner(SIN, zz)
    };
    if negative { -value } else { value }
}

pub fn pulse(state: State, frame: u32) -> f64 {
    let t = f64::from(frame);
    match state {
        State::Waiting => 0.55 + 0.45 * sin(t / 4.5),
        State::Thinking => 0.55 + 0.45 * sin(t / 1.4),
        State::Speaking => 0.6 + 0.4 * sin(t / 0.9) * sin(t / 2.3),
        State::Trouble => {
            let beat = t % 10.0;
            if beat < 1.5 || (beat > 3.0 && beat < 4.5) {
                1.0
            } else {
                0.25
            }
        }
        State::Calm => 0.45 + 0.15 * sin(t / 7.0),
    }
}

struct Canvas {
    w: usize,
    px: Vec<Vec<Option<Rgb>>>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            px: vec![vec![None; w]; h],
        }
    }

    fn set(&mut self, x: i64, y: i64, colour: Rgb) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if let Some(cell) = self.px.get_mut(y).and_then(|row| row.get_mut(x)) {
            *cell = Some(colour);
        }
    }

    fn cells(&self, colour: bool) -> Vec<Vec<Cell>> {
        self.px
            .chunks(2)
            .map(|rows| {
                (0..self.w)
                    .map(|x| Cell::halves(colour, rows[0][x], rows.get(1).and_then(|row| row[x])))
                    .collect()
            })
            .collect()
    }

    fn lines(&self, depth: Depth) -> Vec<String> {
        self.px
            .chunks(2)
            .map(|rows| {
                let mut line = String::new();
                for x in 0..self.w {
                    let top = rows[0][x];
                    let bottom = rows.get(1).and_then(|row| row[x]);
                    line.push_str(&cell(depth, top, bottom));
                }
                line.trim_end_matches(' ').to_owned()
            })
            .collect()
    }
}

fn cell(depth: Depth, top: Option<Rgb>, bottom: Option<Rgb>) -> String {
    match (top, bottom) {
        (None, None) => " ".to_owned(),
        (Some(_), Some(_)) if depth == Depth::Plain => "█".to_owned(),
        (Some(top), Some(bottom)) if depth == Depth::Named => {
            if named(top).is_empty() {
                paint(depth, Some(bottom), None, "▄")
            } else if named(bottom).is_empty() {
                paint(depth, Some(top), None, "▀")
            } else {
                paint(depth, Some(top), None, "█")
            }
        }
        (Some(top), Some(bottom)) => paint(depth, Some(top), Some(bottom), "▀"),
        (Some(top), None) => paint(depth, Some(top), None, "▀"),
        (None, Some(bottom)) => paint(depth, Some(bottom), None, "▄"),
    }
}

pub fn render(size: Size, frame: u32, state: State, depth: Depth) -> Vec<String> {
    forge(raster_for(size), frame, state, &REFERENCE).lines(depth)
}

pub fn render_cells(size: Size, frame: u32, state: State, colour: bool) -> Vec<Vec<Cell>> {
    forge(raster_for(size), frame, state, &REFERENCE).cells(colour)
}

fn forge(r: &Raster, frame: u32, state: State, p: &Palette) -> Canvas {
    let mut c = Canvas::new(r.w, r.h + 2);
    let starting = frame < START_FRAMES;
    let level = if starting {
        ((f64::from(frame) - 18.0) / 10.0).max(0.0)
    } else {
        pulse(state, frame)
    };
    let frame = i64::from(frame);
    let (w, h) = (r.w as i64, r.h as i64);
    let ember = mix(p.error, p.needs, 0.35);
    let heat = if starting {
        (1.15 - (frame as f64 - 15.0).abs() / 9.0).max(0.22)
    } else {
        0.22
    };
    for (y, letters) in (0..h).zip(&r.letter) {
        for (x, &letter) in (0..w).zip(letters) {
            let land = 3 + letter * 3;
            let drop = if starting && frame < land {
                (land - frame) * (h / 4)
            } else {
                0
            };
            if !r.on(x, y) || drop > y {
                continue;
            }
            let depth_y = y as f64 / (h - 1) as f64;
            let mut col = mix(
                mix(RED, p.text, 0.25),
                mix(RED, p.background, 0.45),
                depth_y,
            );
            let glow = (depth_y - (1.0 - heat)) * 2.2;
            col = mix(col, ember, glow);
            if glow > 0.9 {
                col = mix(col, p.needs, (glow - 0.9) * 1.5);
            }
            if !r.on(x, y - 1) {
                col = mix(col, p.text, 0.45);
            } else if !r.on(x, y + 1) {
                col = mix(col, p.background, 0.45);
            } else if !r.on(x - 1, y) {
                col = mix(col, p.text, 0.18);
            }
            if starting && drop == 0 && frame == land {
                col = mix(col, p.text, 0.7);
            }
            c.set(x, y - drop, col);
        }
    }
    let light = if state == State::Trouble {
        WHITE
    } else {
        state_colour(p, state)
    };
    let core = mix(p.background, light, level);
    if frame >= 18 {
        c.set(r.core_x, r.core_y, core);
        c.set(r.core_x - 1, r.core_y, core);
        if h > 8 {
            c.set(r.core_x, r.core_y + 1, core);
            c.set(r.core_x - 1, r.core_y + 1, core);
        }
        let half = (level * w as f64 / 2.0) as i64;
        for x in r.core_x - half..=r.core_x + half {
            let fade = 1.0 - ((x - r.core_x) as f64).abs() / (half + 1) as f64;
            c.set(x, h + 1, mix(p.background, light, fade * level));
        }
    }
    c
}

pub fn line(frame: u32, state: State, depth: Depth) -> String {
    let p = &REFERENCE;
    let core = mix(p.muted, state_colour(p, state), pulse(state, frame));
    let mut out = paint(depth, Some(core), None, "◆") + " ";
    for (i, letter) in ["V", "E", "G", "A"].into_iter().enumerate() {
        let col = mix(
            mix(p.text, p.border, 0.2),
            mix(p.error, p.needs, 0.4),
            i as f64 / 5.0,
        );
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&paint(depth, Some(col), None, letter));
    }
    out
}

pub fn line_cells(frame: u32, state: State, colour: bool) -> Vec<Cell> {
    let p = &REFERENCE;
    let core = mix(p.muted, state_colour(p, state), pulse(state, frame));
    let mut out = vec![Cell::named(colour, core, '◆'), Cell::BLANK];
    for (i, letter) in ['V', 'E', 'G', 'A'].into_iter().enumerate() {
        let col = mix(
            mix(p.text, p.border, 0.2),
            mix(p.error, p.needs, 0.4),
            i as f64 / 5.0,
        );
        if i > 0 {
            out.push(Cell::BLANK);
        }
        out.push(Cell::named(colour, col, letter));
    }
    out
}

pub fn width(size: Size) -> usize {
    raster_for(size).w
}

fn named(c: Rgb) -> &'static str {
    let high = c.r.max(c.g.max(c.b));
    let low = c.r.min(c.g.min(c.b));
    let luma = 0.3 * c.r + 0.59 * c.g + 0.11 * c.b;
    let vivid = high - low >= 45.0;
    if luma < 40.0 || (luma < 70.0 && !vivid) {
        ""
    } else if vivid && c.b == high {
        "36"
    } else if vivid && c.g > 0.72 * c.r {
        "33"
    } else if vivid && luma >= 118.0 {
        "1;31"
    } else if vivid && luma >= 68.0 {
        "31"
    } else if vivid {
        "2;31"
    } else if luma < 118.0 {
        "2"
    } else if luma < 175.0 {
        "0"
    } else {
        "1"
    }
}

fn cube256(c: Rgb) -> i64 {
    let q = |v: f64| (v / 255.0 * 5.0).round() as i64;
    let (r, g, b) = (q(c.r), q(c.g), q(c.b));
    if r == g && g == b {
        let grey = (((c.r + c.g + c.b) / 3.0 - 8.0).round() / 10.0) as i64;
        if (0..24).contains(&grey) {
            return 232 + grey;
        }
    }
    16 + 36 * r + 6 * g + b
}

fn code(depth: Depth, c: Rgb, background: bool) -> String {
    let base = if background { 48 } else { 38 };
    match depth {
        Depth::True => format!("{base};2;{};{};{}", c.r as i64, c.g as i64, c.b as i64),
        Depth::Indexed => format!("{base};5;{}", cube256(c)),
        Depth::Named | Depth::Plain => named(c).to_owned(),
    }
}

fn paint(depth: Depth, fg: Option<Rgb>, bg: Option<Rgb>, text: &str) -> String {
    if depth == Depth::Plain || (fg.is_none() && bg.is_none()) {
        return text.to_owned();
    }
    if depth == Depth::Named {
        return match fg.map(named) {
            None | Some("") => " ".to_owned(),
            Some("0") => text.to_owned(),
            Some(role) => format!("\x1b[{role}m{text}\x1b[0m"),
        };
    }
    let codes: Vec<String> = [(fg, false), (bg, true)]
        .into_iter()
        .filter_map(|(colour, background)| Some(code(depth, colour?, background)))
        .collect();
    format!("\x1b[{}m{text}\x1b[0m", codes.join(";"))
}

pub fn depth(env: impl Fn(&str) -> String, terminal: bool) -> Depth {
    match env("VEGA_COLOURS").as_str() {
        "24" => return Depth::True,
        "256" => return Depth::Indexed,
        "16" => return Depth::Named,
        "0" => return Depth::Plain,
        _ => {}
    }
    if !env("NO_COLOR").is_empty() || !terminal || env("TERM") == "dumb" {
        Depth::Plain
    } else {
        Depth::Named
    }
}

pub fn svg(p: &Palette, animated: bool) -> String {
    const UNIT: f64 = 100.0;
    const GAP: f64 = 14.0;
    const TOP: f64 = 20.0;
    let (mut paths, mut holes) = (String::new(), String::new());
    let (mut x, mut core_x, mut core_y) = (20.0, 0.0, 0.0);
    for g in &GLYPHS {
        let w = g.width * UNIT;
        let trace = |poly: &[Point]| {
            let mut d = String::new();
            for (i, point) in poly.iter().enumerate() {
                let cmd = if i == 0 { "M" } else { "L" };
                d.push_str(&format!(
                    "{cmd}{:.1} {:.1}",
                    x + point.0 * w,
                    TOP + point.1 * UNIT
                ));
            }
            d + "Z"
        };
        paths.push_str(&trace(g.outer));
        if !g.hole.is_empty() {
            holes.push_str(&trace(g.hole));
            (core_x, core_y) = (x + w / 2.0, TOP + 0.50 * UNIT);
        }
        x += w + GAP;
    }
    let width = x - GAP + 20.0;
    let ember = mix(p.error, p.needs, 0.35);
    let pulse = |from: &str, to: &str| {
        if animated {
            format!(
                r#"<animate attributeName="opacity" values="{from};{to};{from}" dur="3.2s" repeatCount="indefinite"/>"#
            )
        } else {
            String::new()
        }
    };
    let id = format!("m{}", &p.background.css()[1..]);
    let body = format!(
        r#"<path d="{paths}{holes}" fill-rule="evenodd" fill="url(#{id})" stroke="{}" stroke-width="1.5"/><circle cx="{core_x:.1}" cy="{core_y:.1}" r="6" fill="{}">{}</circle><rect x="{:.1}" y="{:.0}" width="{:.1}" height="3" fill="{}" opacity="0.7">{}</rect>"#,
        mix(RED, p.text, 0.5).css(),
        p.accent.css(),
        pulse("0.3", "1"),
        width * 0.2,
        TOP + UNIT + 14.0,
        width * 0.6,
        p.accent.css(),
        pulse("0.15", "0.8"),
    );
    let stops = format!(
        r#"<stop offset="0" stop-color="{}"/><stop offset="0.55" stop-color="{}"/><stop offset="1" stop-color="{}"/>"#,
        mix(RED, p.text, 0.35).css(),
        mix(RED, p.background, 0.3).css(),
        ember.css(),
    );
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width:.0} {:.0}" role="img" aria-label="VEGA"><defs><linearGradient id="{id}" x1="0" y1="0" x2="0" y2="1">{stops}</linearGradient></defs><rect width="100%" height="100%" fill="{}"/>{body}</svg>"#,
        UNIT + 60.0,
        p.background.css(),
    )
}
