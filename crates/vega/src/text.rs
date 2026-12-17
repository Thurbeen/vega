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
        || (0x7f..0xa0).contains(&n)
        || matches!(n, 0xad | 0x61c | 0x180e | 0x200b | 0x200e | 0x200f | 0xfeff)
        || (0x2028..=0x202e).contains(&n)
        || (0x2060..=0x206f).contains(&n)
        || (0xfff9..=0xfffb).contains(&n)
        || (0xe0000..=0xe007f).contains(&n)
}

pub fn quote(s: &str) -> String {
    s.replace('<', "‹").replace('>', "›")
}
