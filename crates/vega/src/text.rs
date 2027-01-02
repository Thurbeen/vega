pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn cut(s: &str, most: usize) -> String {
    if s.chars().count() <= most {
        return s.to_owned();
    }
    let kept: String = s.chars().take(most.saturating_sub(1)).collect();
    format!("{kept}…")
}

pub fn clean(s: &str) -> String {
    strip(s, false)
}

pub fn clean_lines(s: &str) -> String {
    strip(s, true)
}

pub fn clean_typed(s: &str) -> String {
    s.chars()
        .filter(|c| matches!(c, '\n' | '\t') || !unsafe_to_show(*c))
        .collect()
}

pub fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn tidy(s: &str) -> String {
    let lines: Vec<String> = clean_lines(s).lines().map(tidy_line).collect();
    let first = lines.iter().position(|line| !line.is_empty());
    let last = lines.iter().rposition(|line| !line.is_empty());
    match (first, last) {
        (Some(first), Some(last)) => lines[first..=last].join("\n"),
        _ => String::new(),
    }
}

pub fn tidy_line(s: &str) -> String {
    let cleaned = clean(s);
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    words.join(" ")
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

pub(crate) fn unsafe_to_show(c: char) -> bool {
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

pub(crate) fn decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        let hex = after.get(..2).and_then(|two| std::str::from_utf8(two).ok());
        let byte = hex.and_then(|two| u8::from_str_radix(two, 16).ok());
        match byte.filter(|_| *first == b'%') {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
