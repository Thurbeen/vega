use std::collections::HashMap;

use sha2::{Digest, Sha256};
use vega::logo::{
    self, Depth, LIGHT, LINE_WIDTH, REFERENCE, START_FRAMES, STILL_FRAME, Size, State,
};

const DEPTHS: [(Depth, &str); 4] = [
    (Depth::Plain, "0"),
    (Depth::Named, "16"),
    (Depth::Indexed, "256"),
    (Depth::True, "24"),
];
type Vars<'a> = &'a [(&'a str, &'a str)];

const SIZES: [Size; 2] = [Size::Large, Size::Compact];

fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut escaped = false;
    for c in s.chars() {
        match (escaped, c) {
            (false, '\x1b') => escaped = true,
            (false, c) => out.push(c),
            (true, 'm') => escaped = false,
            (true, _) => {}
        }
    }
    out
}

fn still(depth: Depth) -> String {
    let mut lines = vec![String::new(), "  FORGE  ".to_owned(), String::new()];
    for size in SIZES {
        for line in logo::render(size, STILL_FRAME, State::Calm, depth) {
            lines.push(format!("  {line}"));
        }
        lines.push(String::new());
    }
    lines.push(format!("  {}", logo::line(STILL_FRAME, State::Calm, depth)));
    lines.push(String::new());
    lines.join("\n") + "\n"
}

fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> String {
    let vars: HashMap<String, String> = vars
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |name| vars.get(name).cloned().unwrap_or_default()
}

#[test]
fn the_mark_fits_its_width_at_every_depth_and_frame() {
    for size in SIZES {
        for (depth, _) in DEPTHS {
            for frame in [0, 7, START_FRAMES - 1, START_FRAMES + 40] {
                for state in State::ALL {
                    for line in logo::render(size, frame, state, depth) {
                        assert!(
                            depth != Depth::Plain || !line.contains('\x1b'),
                            "plain text carries an escape: {line:?}"
                        );
                        let wide = plain(&line).chars().count();
                        assert!(
                            wide <= logo::width(size),
                            "{size:?}: a line is {wide} wide, over {}",
                            logo::width(size)
                        );
                    }
                }
            }
        }
    }
    let line = logo::line(3, State::Waiting, Depth::True);
    assert_eq!(plain(&line).chars().count(), LINE_WIDTH);
}

#[test]
fn the_mark_reads_in_plain_text() {
    let ink: usize = logo::render(Size::Large, START_FRAMES, State::Calm, Depth::Plain)
        .iter()
        .map(|line| line.matches(['█', '▀', '▄']).count())
        .sum();
    assert!(ink >= 150, "almost nothing in plain text ({ink} cells)");
}

#[test]
fn depth_follows_the_terminal() {
    let cases: [(Vars, bool, Depth); 9] = [
        (&[("COLORTERM", "truecolor")], true, Depth::Named),
        (&[("TERM", "xterm-256color")], true, Depth::Named),
        (
            &[("COLORTERM", "truecolor"), ("VEGA_COLOURS", "24")],
            true,
            Depth::True,
        ),
        (
            &[("COLORTERM", "truecolor"), ("NO_COLOR", "1")],
            true,
            Depth::Plain,
        ),
        (&[("COLORTERM", "truecolor")], false, Depth::Plain),
        (&[("TERM", "dumb")], true, Depth::Plain),
        (&[("VEGA_COLOURS", "256")], false, Depth::Indexed),
        (
            &[("VEGA_COLOURS", "16"), ("NO_COLOR", "1")],
            false,
            Depth::Named,
        ),
        (&[("VEGA_COLOURS", "0")], true, Depth::Plain),
    ];
    for (vars, terminal, want) in cases {
        assert_eq!(
            logo::depth(env(vars), terminal),
            want,
            "{vars:?} terminal={terminal}"
        );
    }
}

#[test]
fn the_animated_mark_moves_without_inline_styles_and_the_still_does_not() {
    let animated = logo::svg(&REFERENCE, true);
    assert!(animated.contains("<animate"), "{animated}");
    assert!(!animated.contains("style="), "{animated}");
    assert!(!logo::svg(&REFERENCE, false).contains("<animate"));
}

#[test]
fn the_terminal_gets_only_named_colours_and_no_background() {
    for size in SIZES {
        for state in State::ALL {
            for frame in 0..START_FRAMES + 60 {
                let mut lines = logo::render(size, frame, state, Depth::Named);
                lines.push(logo::line(frame, state, Depth::Named));
                for line in lines {
                    assert!(
                        !line.contains("38;") && !line.contains("48;") && !line.contains("\x1b[4"),
                        "{line:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_still_frame_matches_the_go_program_at_every_depth() {
    let fixtures = [
        include_str!("fixtures/logo/still-0.txt"),
        include_str!("fixtures/logo/still-16.txt"),
        include_str!("fixtures/logo/still-256.txt"),
        include_str!("fixtures/logo/still-24.txt"),
    ];
    for ((depth, name), want) in DEPTHS.into_iter().zip(fixtures) {
        assert_eq!(still(depth), want, "VEGA_COLOURS={name}");
    }
}

#[test]
fn the_start_sequence_matches_the_go_program_in_plain_text() {
    let mut got = String::new();
    for frame in [0, 3, 6, 9, 12, 15, 18, 21, 24, 29] {
        got.push_str(&format!("frame {frame}\n"));
        for line in logo::render(Size::Large, frame, State::Calm, Depth::Plain) {
            got.push_str(&line);
            got.push('\n');
        }
    }
    assert_eq!(got, include_str!("fixtures/logo/start-plain.txt"));
}

#[test]
fn every_idle_state_matches_the_go_program_in_named_colours() {
    let frame = START_FRAMES + 4;
    let mut got = String::new();
    for state in State::ALL {
        got.push_str(state.name());
        got.push('\n');
        for line in logo::render(Size::Compact, frame, state, Depth::Named) {
            got.push_str(&line);
            got.push('\n');
        }
        got.push_str(&logo::line(frame, state, Depth::Named));
        got.push('\n');
    }
    assert_eq!(got, include_str!("fixtures/logo/idle-named.txt"));
}

#[test]
fn six_hundred_frames_of_every_state_match_the_go_program() {
    let mut got = String::new();
    for (depth, name) in DEPTHS {
        for state in State::ALL {
            let mut sum = Sha256::new();
            for frame in 0..600 {
                for size in SIZES {
                    for line in logo::render(size, frame, state, depth) {
                        sum.update(format!("{line}\n"));
                    }
                }
                sum.update(format!("{}\n", logo::line(frame, state, depth)));
                sum.update(format!("{}\n", logo::pulse(state, frame)));
            }
            let hex: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
            got.push_str(&format!("{name} {} {hex}\n", state.name()));
        }
    }
    assert_eq!(got, include_str!("fixtures/logo/frames.sha256"));
}

#[test]
fn the_svg_matches_the_go_program_in_both_palettes() {
    let cases = [
        (
            &REFERENCE,
            false,
            include_str!("fixtures/logo/reference.svg"),
        ),
        (
            &REFERENCE,
            true,
            include_str!("fixtures/logo/reference-animated.svg"),
        ),
        (&LIGHT, false, include_str!("fixtures/logo/light.svg")),
        (
            &LIGHT,
            true,
            include_str!("fixtures/logo/light-animated.svg"),
        ),
    ];
    for (palette, animated, want) in cases {
        assert_eq!(logo::svg(palette, animated) + "\n", want);
    }
}

fn sgr(tone: logo::Tone) -> &'static str {
    match tone {
        logo::Tone::Plain => "",
        logo::Tone::Bold => "1",
        logo::Tone::Dim => "2",
        logo::Tone::Cyan => "36",
        logo::Tone::Yellow => "33",
        logo::Tone::Red => "31",
        logo::Tone::BoldRed => "1;31",
        logo::Tone::DimRed => "2;31",
    }
}

fn written(cells: &[logo::Cell]) -> String {
    let line: String = cells
        .iter()
        .map(|cell| match sgr(cell.tone) {
            "" => cell.glyph.to_string(),
            code => format!("\x1b[{code}m{}\x1b[0m", cell.glyph),
        })
        .collect();
    line.trim_end_matches(' ').to_owned()
}

#[test]
fn the_cells_a_screen_draws_are_the_same_logo_as_the_printed_one() {
    for state in State::ALL {
        for frame in (0..logo::START_FRAMES + 40).step_by(3) {
            for (colour, depth) in [(true, Depth::Named), (false, Depth::Plain)] {
                for size in [Size::Large, Size::Compact] {
                    let cells: Vec<String> = logo::render_cells(size, frame, state, colour)
                        .iter()
                        .map(|row| written(row))
                        .collect();
                    assert_eq!(cells, logo::render(size, frame, state, depth));
                }
                assert_eq!(
                    written(&logo::line_cells(frame, state, colour)),
                    logo::line(frame, state, depth).trim_end_matches(' ')
                );
            }
        }
    }
}
