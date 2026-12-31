use std::collections::BTreeMap;
use std::ops::Range;

use super::{Choice, QItem, Source, WHOLE_QUESTION};

const KEYS: std::ops::RangeInclusive<char> = 'A'..='H';
const ADVISED: &str = "(recommended)";
const ADVICE: &str = "recommend";
const SIGNED: [Style; 4] = [
    Style::Sign(':'),
    Style::Sign('.'),
    Style::Sign(')'),
    Style::Dash,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Sign(char),
    Dash,
    Bare,
}

#[derive(Debug, Clone, Copy)]
struct Mark {
    key: char,
    style: Style,
    from: usize,
    label: usize,
    opens_line: bool,
    advised: bool,
}

#[derive(Debug)]
struct Advice {
    key: char,
    span: Range<usize>,
    reason: String,
}

#[derive(Debug)]
struct Offer {
    before: String,
    after: String,
    options: Vec<Choice>,
    recommend: String,
    reason: String,
    is_plain: bool,
    marked: Vec<String>,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

fn is_indented(line: &str) -> bool {
    line.starts_with([' ', '\t']) && !line.trim().is_empty()
}

fn numbered(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (id, rest) = line.split_at(digits);
    let rest = rest.strip_prefix(['.', ')'])?;
    let body = rest.trim_start();
    (digits > 0 && body.len() < rest.len()).then_some((id, body))
}

fn fences(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut open = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let end = at + line.len();
        if is_fence(line) {
            match open.take() {
                Some(from) => found.push(from..end),
                None => open = Some(at),
            }
        }
        at = end;
    }
    found.extend(open.map(|from| from..text.len()));
    found
}

fn style_after(rest: &str) -> Option<(Style, &str)> {
    let rest = rest.strip_prefix("**").unwrap_or(rest);
    if let Some(sign) = rest.chars().next().filter(|c| matches!(c, ':' | '.' | ')')) {
        let label = rest[1..].strip_prefix("**").unwrap_or(&rest[1..]);
        return label
            .starts_with(char::is_whitespace)
            .then_some((Style::Sign(sign), label));
    }
    let label = rest.trim_start_matches([' ', '\t']);
    if label.len() == rest.len() {
        return None;
    }
    let dashed = ["- ", "– ", "— "]
        .iter()
        .find_map(|dash| label.strip_prefix(dash));
    Some(dashed.map_or((Style::Bare, label), |label| (Style::Dash, label)))
}

fn mark_at(text: &str, at: usize, key: char) -> Option<Mark> {
    let before = &text[..at];
    let line = &before[before.rfind('\n').map_or(0, |end| end + 1)..];
    let lead = line.trim_start_matches([' ', '\t', '-', '*', '•', '(']);
    let opens_line = lead.is_empty() || lead == "Option ";
    let after = &text[at + key.len_utf8()..];
    let unadvised = after
        .trim_start_matches([' ', '*'])
        .get(..ADVISED.len())
        .filter(|start| start.eq_ignore_ascii_case(ADVISED))
        .map(|_| &after.trim_start_matches([' ', '*'])[ADVISED.len()..]);
    let (style, label) = style_after(unadvised.unwrap_or(after))?;
    let said = before.trim_end_matches(['*', '(']);
    let clause = said.trim_end();
    let follows = clause.len() < said.len() || said.len() < before.len();
    let starts_clause = follows
        && (clause.ends_with([',', '.', ';', ':', '?', '!', ')'])
            || (style != Style::Bare && clause.ends_with(" or")));
    let label = label.trim_start_matches([' ', '\t']);
    let has_label = label.starts_with(|c: char| !c.is_whitespace() && !",.;:".contains(c));
    ((opens_line || starts_clause) && has_label).then_some(Mark {
        key,
        style,
        from: if opens_line { at - lead.len() } else { at },
        label: text.len() - label.len(),
        opens_line,
        advised: unadvised.is_some(),
    })
}

fn marks(text: &str, fences: &[Range<usize>]) -> Vec<Mark> {
    text.char_indices()
        .filter(|(at, c)| KEYS.contains(c) && !fences.iter().any(|fence| fence.contains(at)))
        .filter_map(|(at, key)| mark_at(text, at, key))
        .collect()
}

fn run(marks: &[Mark], style: Style) -> Result<Vec<Mark>, ()> {
    let mut run: Vec<Mark> = Vec::new();
    for mark in marks.iter().filter(|mark| mark.style == style) {
        let wanted = KEYS.clone().nth(run.len());
        if Some(mark.key) == wanted {
            run.push(*mark);
        } else if !run.is_empty() {
            return Err(());
        }
    }
    Ok(if run.len() > 1 { run } else { Vec::new() })
}

fn only_run(marks: &[Mark]) -> Option<Vec<Mark>> {
    let mut found = Vec::new();
    for style in SIGNED {
        let run = run(marks, style).ok()?;
        if !run.is_empty() {
            found.push(run);
        }
    }
    match found.len() {
        0 => run(marks, Style::Bare).ok().filter(|run| !run.is_empty()),
        1 => found.pop(),
        _ => None,
    }
}

fn opening(before: &str) -> Option<usize> {
    let said = before.trim_end_matches([' ', '\t']);
    let speaker = ["We", "I", "I'd", "My"].iter().find_map(|who| {
        let rest = said.strip_suffix(who)?;
        (!rest.ends_with(|c: char| is_word(c) || "'’".contains(c))).then_some(rest)
    });
    let rest = speaker.unwrap_or(before);
    let clause = rest.trim_end_matches([' ', '\t', '-', '*', '•', '(']);
    (clause.is_empty() || clause.ends_with(['\n', '.', '?', '!'])).then_some(rest.len())
}

fn advised_key(rest: &str) -> Option<(char, usize)> {
    let rest = ["ation", "ed"]
        .iter()
        .find_map(|end| rest.strip_prefix(end))
        .unwrap_or(rest);
    let named = rest.trim_start_matches([':', '*', ' ', '\t']);
    if named.len() == rest.len() {
        return None;
    }
    let named = ["option ", "Option ", "is "]
        .iter()
        .find_map(|word| named.strip_prefix(word))
        .unwrap_or(named);
    let key = named.chars().next().filter(|c| KEYS.contains(c))?;
    let after = &named[key.len_utf8()..];
    let is_split = ["or ", "and ", "/"]
        .iter()
        .any(|word| after.trim_start().starts_with(word));
    (!after.starts_with(is_word) && !after.starts_with('?') && !is_split)
        .then_some((key, after.len()))
}

fn advice_at(text: &str, at: usize, marks: &[Mark]) -> Option<Advice> {
    let word = text.get(at..at + ADVICE.len())?;
    if !word.eq_ignore_ascii_case(ADVICE) {
        return None;
    }
    let from = opening(&text[..at])?;
    let (key, left) = advised_key(&text[at + ADVICE.len()..])?;
    let named = text.len() - left;
    let line_end = text[named..]
        .find('\n')
        .map_or(text.len(), |length| named + length);
    let line = &text[named..line_end];
    let why = line.trim_start_matches(|c: char| c.is_whitespace() || ":,.;*-–—)".contains(c));
    let start = line_end - why.len();
    let next = marks.partition_point(|mark| mark.from < named);
    let next = marks[next..]
        .iter()
        .take_while(|mark| mark.from < line_end)
        .find(|mark| mark.style != Style::Bare);
    let stop = start + sentence_end(why);
    let end = next.map_or(stop, |mark| mark.from.min(stop)).max(named);
    let reason = text.get(start..end).unwrap_or_default().trim_end();
    let left = &text[end..];
    let left = left.strip_prefix(['.', ';']).unwrap_or(left);
    let left = left.trim_start_matches([' ', '\t']);
    Some(Advice {
        key,
        span: from..text.len() - left.len(),
        reason: reason.trim_end_matches('*').to_owned(),
    })
}

fn advices(text: &str, marks: &[Mark], fences: &[Range<usize>]) -> Vec<Advice> {
    text.char_indices()
        .filter(|(at, c)| {
            c.eq_ignore_ascii_case(&'r') && !fences.iter().any(|fence| fence.contains(at))
        })
        .filter_map(|(at, _)| advice_at(text, at, marks))
        .collect()
}

fn sentence_end(text: &str) -> usize {
    let stops = |(at, c): (usize, char)| {
        let ends = text[at + c.len_utf8()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace);
        let is_short = text[..at].ends_with("e.g") || text[..at].ends_with("i.e");
        let is_in_address = || {
            let word = text[..at].rsplit(char::is_whitespace).next();
            !ends && word.is_some_and(|word| word.contains("://"))
        };
        (c == '\n' || (c == ';' && !is_in_address()) || (c == '.' && ends && !is_short))
            .then_some(at)
    };
    text.char_indices().find_map(stops).unwrap_or(text.len())
}

fn own_lines_end(text: &str) -> usize {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().map_or(0, str::len);
    first
        + lines
            .take_while(|line| is_indented(line))
            .map(str::len)
            .sum::<usize>()
}

fn choice(mark: &Mark, said: &str) -> Option<(Choice, bool)> {
    let lower = said.to_ascii_lowercase();
    let (said, advised) = match lower.find(ADVISED) {
        Some(at) => (
            format!("{}{}", said[..at].trim_end(), &said[at + ADVISED.len()..]),
            true,
        ),
        None => (said.to_owned(), mark.advised),
    };
    let end = sentence_end(&said);
    let tidy = |part: &str| part.split_whitespace().collect::<Vec<_>>().join(" ");
    let label = said[..end].trim_end_matches(|c: char| c.is_whitespace() || ",;-*•(".contains(c));
    let label = label.strip_suffix(" or").unwrap_or(label);
    let label = label.trim_end_matches([',', ' ', '*']);
    let then = said[end..].trim_start_matches(|c: char| c.is_whitespace() || ".;".contains(c));
    let then = then.trim_end_matches(|c: char| c.is_whitespace() || "-*•(".contains(c));
    let choice = Choice {
        key: mark.key.to_string(),
        label: tidy(label),
        then: tidy(then),
    };
    (!choice.label.is_empty()).then_some((choice, advised))
}

fn offer(text: &str) -> Option<Offer> {
    let fences = fences(text);
    let marks = marks(text, &fences);
    let mut advices = advices(text, &marks, &fences);
    if let [_] = advices[..]
        && let Some(advice) = advices.pop()
    {
        let rest = format!("{}{}", &text[..advice.span.start], &text[advice.span.end..]);
        let offer = offer_in(&rest).filter(|offer| {
            let is_other = !offer.recommend.is_empty() && offer.recommend != advice.key.to_string();
            let mut keys = offer.options.iter().map(|option| option.key.as_str());
            !is_other && keys.any(|key| key == advice.key.to_string())
        });
        if let Some(offer) = offer {
            return Some(Offer {
                recommend: advice.key.to_string(),
                reason: advice.reason,
                is_plain: true,
                ..offer
            });
        }
        advices.push(advice);
    }
    let offer = offer_in(text)?;
    let recommend = if advices.is_empty() {
        offer.recommend
    } else {
        String::new()
    };
    Some(Offer { recommend, ..offer })
}

fn offer_in(text: &str) -> Option<Offer> {
    let run = only_run(&marks(text, &fences(text)))?;
    let (first, last) = (run.first()?, run.last()?);
    let before =
        text[..first.from].trim_end_matches(|c: char| c.is_whitespace() || "-*•(".contains(c));
    let tail = &text[last.label..];
    let end = last.label
        + if last.opens_line {
            own_lines_end(tail)
        } else {
            sentence_end(tail)
        };
    let ends = run.iter().skip(1).map(|mark| mark.from).chain([end]);
    let read = run
        .iter()
        .zip(ends)
        .map(|(mark, end)| choice(mark, &text[mark.label..end]))
        .collect::<Option<Vec<_>>>()?;
    let marked: Vec<String> = read
        .iter()
        .filter(|(_, is_advised)| *is_advised)
        .map(|(choice, _)| choice.key.clone())
        .collect();
    let recommend = match &marked[..] {
        [key] => key.clone(),
        _ => String::new(),
    };
    let before = before.trim_end_matches(':').trim();
    let after = text[end..].trim_start_matches(['.', ';']).trim();
    let is_asked = before.ends_with('?');
    let asks_later = !before.contains('?') && after.contains('?');
    let is_signed = first.style != Style::Bare && !asks_later;
    Some(Offer {
        is_plain: is_asked || is_signed || !recommend.is_empty(),
        before: before.to_owned(),
        after: after.to_owned(),
        options: read.into_iter().map(|(choice, _)| choice).collect(),
        recommend,
        reason: String::new(),
        marked,
    })
}

impl Offer {
    fn item(mut self, id: &str) -> Option<QItem> {
        if self.recommend.is_empty() {
            for option in &mut self.options {
                if self.marked.contains(&option.key) {
                    option.label = format!("{} {ADVISED}", option.label);
                }
            }
        }
        let said = [self.before, self.after];
        let said: Vec<String> = said.into_iter().filter(|part| !part.is_empty()).collect();
        (!said.is_empty()).then(|| QItem {
            id: id.to_owned(),
            question: said.join("\n\n"),
            options: self.options,
            recommend: self.recommend,
            reason: self.reason,
            ..QItem::default()
        })
    }
}

pub fn choice_from_text(text: &str) -> Option<QItem> {
    offer(text)
        .filter(|offer| offer.is_plain)?
        .item(WHOLE_QUESTION)
}

#[derive(Debug, Default)]
struct Entry<'a> {
    id: &'a str,
    body: String,
    lines: Range<usize>,
}

impl Entry<'_> {
    fn is_question(&self) -> bool {
        self.body.trim_end().ends_with('?')
    }

    fn has_options_below(&self) -> bool {
        self.body.lines().skip(1).any(opens_option)
    }

    fn asked_openly(&self, id: &str) -> QItem {
        QItem {
            id: id.to_owned(),
            question: self.body.trim().to_owned(),
            ..QItem::default()
        }
    }
}

fn opens_option(line: &str) -> bool {
    let marked = marks(line, &[]);
    let is_option = |mark: &Mark| mark.opens_line && mark.style != Style::Bare;
    marked.iter().any(is_option)
}

fn goes_on(entry: &Entry<'_>, line: &str) -> bool {
    let asks = entry.body.contains("?\n") || entry.body.contains(":\n");
    is_indented(line) || (asks && (opens_option(line) || !advices(line, &[], &[]).is_empty()))
}

fn lists(text: &str) -> Vec<Vec<Entry<'_>>> {
    let lines: Vec<&str> = text.lines().collect();
    let number = |id: &str| id.parse::<u64>().unwrap_or(u64::MAX);
    let last_of: BTreeMap<u64, usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(at, line)| Some((number(numbered(line)?.0), at)))
        .collect();
    let mut lists: Vec<Vec<Entry<'_>>> = Vec::new();
    let mut is_open = false;
    let mut is_apart = false;
    let mut in_fence = false;
    let mut before = 0;
    for (at, line) in lines.iter().enumerate() {
        if is_fence(line) || in_fence {
            in_fence ^= is_fence(line);
            is_open = false;
            continue;
        }
        if line.trim().is_empty() {
            is_apart = true;
            continue;
        }
        if let Some((id, body)) = numbered(line) {
            if lists.is_empty() || number(id) <= before {
                lists.push(Vec::new());
            }
            before = number(id);
            is_open = true;
            is_apart = false;
            let entry = Entry {
                id,
                body: format!("{body}\n"),
                lines: at..at + 1,
            };
            if let Some(list) = lists.last_mut() {
                list.push(entry);
            }
            continue;
        }
        let Some([others @ .., entry]) = lists.last_mut().map(Vec::as_mut_slice) else {
            continue;
        };
        let is_followed = last_of
            .get(&before.saturating_add(1))
            .is_some_and(|next| *next > at);
        let is_spread = || {
            is_followed
                || entry.has_options_below()
                || others.last().is_some_and(Entry::has_options_below)
        };
        is_open =
            is_open && goes_on(entry, line) && (!is_apart || is_indented(line) || is_spread());
        is_apart = false;
        if is_open {
            entry.body.push_str(line);
            entry.body.push('\n');
            entry.lines.end = at + 1;
        }
    }
    lists
}

fn read_list(list: &[Entry<'_>], nth: usize, is_all_said: bool) -> Option<Vec<QItem>> {
    let offers: Vec<Option<Offer>> = list.iter().map(|entry| offer(&entry.body)).collect();
    let is_plain = |offer: &Option<Offer>| offer.as_ref().is_some_and(|offer| offer.is_plain);
    let asks = list.iter().any(Entry::is_question);
    let all_offer =
        (list.len() > 1 || (is_all_said && !asks)) && offers.iter().all(Option::is_some);
    let some_offer = offers.iter().any(is_plain);
    if !all_offer && !some_offer && !asks {
        return None;
    }
    let items = list.iter().zip(offers).map(|(entry, offer)| {
        let id = match nth {
            0 => entry.id.to_owned(),
            _ => format!("list-{}-item-{}", nth + 1, entry.id),
        };
        offer
            .filter(|offer| offer.is_plain || all_offer)
            .and_then(|offer| offer.item(&id))
            .unwrap_or_else(|| entry.asked_openly(&id))
    });
    Some(items.collect())
}

fn decided(text: &str) -> (Vec<QItem>, Vec<Range<usize>>) {
    let mut items = Vec::new();
    let mut taken = Vec::new();
    let mut nth = 0;
    let lines_said = text.lines().filter(|line| !line.trim().is_empty()).count();
    for list in lists(text) {
        let in_list: usize = list.iter().map(|entry| entry.body.lines().count()).sum();
        if let Some(read) = read_list(&list, nth, in_list == lines_said) {
            items.extend(read);
            taken.extend(list.into_iter().map(|entry| entry.lines));
            nth += 1;
        }
    }
    (items, taken)
}

pub fn items_from_text(text: &str) -> Vec<QItem> {
    decided(text).0
}

pub fn around_items(text: &str) -> String {
    let (_, taken) = decided(text);
    let is_taken = |at: &usize| taken.iter().any(|lines| lines.contains(at));
    let said = text.lines().enumerate().filter(|(at, _)| !is_taken(at));
    let mut said: Vec<&str> = said.map(|(_, line)| line).collect();
    said.dedup_by(|next, line| next.trim().is_empty() && line.trim().is_empty());
    said.join("\n").trim().to_owned()
}

pub fn asked_in(text: &str) -> Option<(Vec<QItem>, Source)> {
    let numbered = items_from_text(text);
    if numbered.iter().any(|item| !item.options.is_empty()) {
        let is_clear = choice_from_text(&around_items(text)).is_none();
        return is_clear.then_some((numbered, Source::Lines));
    }
    match choice_from_text(text) {
        Some(item) => Some((vec![item], Source::Whole)),
        None => (!numbered.is_empty()).then_some((numbered, Source::Lines)),
    }
}

pub fn is_numbered_as(line: &str, says: impl Fn(&str) -> bool) -> bool {
    numbered(line).is_some_and(|(_, body)| says(body))
}
