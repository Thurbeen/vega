pub fn clean(s: &str) -> String {
    strip(s, false)
}

pub fn clean_lines(s: &str) -> String {
    strip(s, true)
}

fn strip(s: &str, keep_lines: bool) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\n' if keep_lines => Some(c),
            '\n' | '\t' => Some(' '),
            c if unsafe_to_show(c) => None,
            c => Some(c),
        })
        .collect()
}

fn unsafe_to_show(c: char) -> bool {
    let n = c as u32;
    n < 0x20
        || n == 0x7f
        || (0x80..0xa0).contains(&n)
        || n == 0x2028
        || n == 0x2029
        || (0x202a..=0x202e).contains(&n)
        || (0x2066..=0x2069).contains(&n)
        || (0x200b..=0x200f).contains(&n)
        || n == 0xfeff
}

pub fn quote(s: &str) -> String {
    s.replace('<', "‹").replace('>', "›")
}
