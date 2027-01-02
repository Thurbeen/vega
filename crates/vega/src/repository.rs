use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::text::{cut, tidy_line};
use crate::web::plain_file;

pub const TOOLS: [&str; 2] = [SEARCH, READ];
const SEARCH: &str = "search";
const READ: &str = "read";
const GIT_WAIT: Duration = Duration::from_secs(10);
const LONGEST_OUTPUT: u64 = 8 * 1024 * 1024;
const LARGEST_FILE: u64 = 8 * 1024 * 1024;
const IN_ITS_NAME: usize = 3;
const DEFINED_WITHIN: usize = 8;
const DEFINES: [&str; 13] = [
    "const",
    "static",
    "fn",
    "func",
    "function",
    "def",
    "class",
    "struct",
    "enum",
    "trait",
    "interface",
    "type",
    "macro_rules",
];
const LINES_WEIGHED: usize = 50;
pub(crate) const GIT_LOCATION: [&str; 10] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
];
const LONGEST_REPLY: usize = 8_000;
const ROOM_FOR_PLACES: usize = 7_000;
const LONGEST_LINE: usize = 240;
const PLACES_SHOWN: usize = 46;
const SHOWN_WITH_LINES_AROUND: usize = 6;
const LINE_ALONE: usize = 120;
const PLACES_IN_A_FILE: usize = 3;
const LINES_AROUND: usize = 2;
const SHORTEST_WORD: usize = 3;
const FILES_NAMED: usize = 20;
const LINES_READ: usize = 120;
const BETWEEN_WORDS: &str = "[ _-]*";
const NOTHING: &str = "Nothing found.";
const CUT: &str = "Too many matches: this is only a part of them. Search for something narrower.";
const MATCHES_NO_TEXT: &str = "The pattern also matches no text at all, so it finds nothing. Leave out what makes all of it optional.";
const TOO_LARGE: &str = "This file is too large to read here.";
const NO_SUCH_PLACE: &str = "The repository has no such folder or file to search in.";
const NO_SUCH_FILE: &str = "The repository has no such file.";
const INVALID: i64 = -32602;
const NO_SUCH_METHOD: i64 = -32601;

#[derive(Debug, Clone)]
pub struct Repository {
    folder: PathBuf,
    root: PathBuf,
}

#[derive(Debug, Default)]
struct Said {
    text: String,
    has_succeeded: bool,
    is_whole: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub line: usize,
    pub text: String,
}

#[derive(Debug)]
struct Place<'a> {
    file: &'a str,
    line: usize,
    score: usize,
    own: String,
    text: String,
}

#[derive(Debug)]
struct Wanted {
    words: Vec<String>,
    subject: Vec<String>,
}

impl Repository {
    pub fn open(folder: &Path) -> Option<Self> {
        let folder = std::path::absolute(folder).ok()?;
        let root = fs::canonicalize(&folder).ok()?;
        root.join(".git").exists().then_some(Self { folder, root })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn git(&self, args: &[&str]) -> Result<Said, String> {
        let failed = |why: io::Error| format!("git did not run: {why}");
        let mut command = Command::new("git");
        for name in GIT_LOCATION {
            command.env_remove(name);
        }
        let mut child = command
            .args(["-c", "core.fsmonitor=false", "-C"])
            .arg(&self.folder)
            .args(args)
            .env("GIT_LITERAL_PATHSPECS", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let (tell, told) = mpsc::channel();
        if let Some(stdout) = child.stdout.take() {
            thread::spawn(move || {
                let mut said = Vec::new();
                let read = stdout.take(LONGEST_OUTPUT).read_to_end(&mut said);
                let _ = tell.send(read.map(|_| said));
            });
        }
        let said = told.recv_timeout(GIT_WAIT);
        let is_whole = matches!(&said, Ok(Ok(said)) if (said.len() as u64) < LONGEST_OUTPUT);
        if !is_whole {
            let _ = child.kill();
        }
        let status = child.wait().map_err(failed)?;
        let said = said
            .map_err(|_| "This took too long. Search for something narrower.".to_owned())?
            .map_err(failed)?;
        if is_whole && !matches!(status.code(), Some(0 | 1)) {
            return Err("git refused this. A pattern is an extended regular expression, and a path is one inside the repository.".to_owned());
        }
        Ok(Said {
            text: String::from_utf8_lossy(&said).into_owned(),
            has_succeeded: status.success(),
            is_whole,
        })
    }

    fn is_own(&self, path: &str) -> bool {
        let named = path
            .split('/')
            .fold(self.root.clone(), |at, part| at.join(part));
        fs::canonicalize(&named).is_ok_and(|real| real == named && real.is_file())
    }

    fn listed(&self, path: &str) -> Result<String, String> {
        let list = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            path,
        ];
        Ok(self.git(&list)?.text)
    }

    fn file(&self, path: &str) -> Result<String, String> {
        if path.is_empty() || !self.is_own(path) {
            return Err(NO_SUCH_FILE.to_owned());
        }
        if !self.listed(path)?.split('\0').any(|name| name == path) {
            return Err(NO_SUCH_FILE.to_owned());
        }
        let raw = plain_file(&self.root.join(path), LARGEST_FILE).ok_or(TOO_LARGE)?;
        Ok(String::from_utf8_lossy(&raw).into_owned())
    }

    pub fn search(&self, pattern: &str, subject: &str, below: &str) -> Result<String, String> {
        let pattern = without_empty_choices(&pattern.replace("\\|", "|"));
        if pattern.is_empty() {
            return Err("The pattern is empty.".to_owned());
        }
        let subject = words_of(subject);
        let mut words = words_of(&pattern);
        words.extend(subject.iter().cloned());
        words.sort_unstable();
        words.dedup();
        let wanted = Wanted { words, subject };
        let pattern = if pattern.contains('[') {
            pattern
        } else {
            pattern.replace("\\ ", " ").replace(' ', BETWEEN_WORDS)
        };
        let any_subject = wanted.subject.join("|");
        let of_pattern = self.grep(&pattern, below)?;
        let of_subject = if any_subject.is_empty() {
            Said::default()
        } else {
            self.grep(&any_subject, below).unwrap_or_default()
        };
        let mut files: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for line in of_pattern.text.lines().chain(of_subject.text.lines()) {
            let mut parts = line.splitn(3, '\0');
            if let (Some(file), Some(Ok(line))) = (parts.next(), parts.next().map(str::parse)) {
                files.entry(file).or_default().insert(line);
            }
        }
        files.retain(|file, _| self.is_own(file));
        if files.is_empty() {
            if !below.is_empty() && self.listed(below)?.is_empty() {
                return Err(NO_SUCH_PLACE.to_owned());
            }
            return Ok(NOTHING.to_owned());
        }
        let shown = self.best_places(&files, &wanted);
        Ok(if of_pattern.is_whole {
            shown
        } else {
            format!("{CUT}\n\n{shown}")
        })
    }

    fn grep(&self, pattern: &str, below: &str) -> Result<Said, String> {
        let pattern = &as_this_system_writes_it(pattern);
        let mut find = vec![
            "grep",
            "--untracked",
            "--no-recurse-submodules",
            "--no-color",
            "--no-column",
            "-I",
            "-i",
            "-E",
            "-n",
            "-o",
            "-z",
            "-e",
            pattern,
            "--",
        ];
        find.extend(Some(below).filter(|below| !below.is_empty()));
        let said = self.git(&find)?;
        if said.has_succeeded && said.text.is_empty() {
            return Err(MATCHES_NO_TEXT.to_owned());
        }
        Ok(said)
    }

    fn best_places(&self, files: &BTreeMap<&str, BTreeSet<usize>>, wanted: &Wanted) -> String {
        let mut places: Vec<Place<'_>> = files
            .iter()
            .flat_map(|(file, found)| self.places_in(file, found, wanted))
            .collect();
        places.sort_by_key(|place| Reverse(place.score));
        let mut shown = String::new();
        let mut named = BTreeSet::new();
        for (at, place) in places.iter().take(PLACES_SHOWN).enumerate() {
            let fits = |text: &String| shown.len() + text.len() <= ROOM_FOR_PLACES;
            let around = format!("{}\n{}\n\n", place.file, place.text);
            let alone = format!("{}:{}:{}\n", place.file, place.line, place.own);
            let around = (at < SHOWN_WITH_LINES_AROUND).then_some(around);
            let Some(text) = around.filter(fits).or(Some(alone).filter(fits)) else {
                break;
            };
            named.insert(place.file);
            shown.push_str(&text);
        }
        let others: Vec<&str> = files
            .keys()
            .copied()
            .filter(|file| !named.contains(file))
            .collect();
        if !others.is_empty() {
            shown.push_str(&format!("Also found in {} other files", others.len()));
            let mut before = ", such as ";
            for file in others.iter().take(FILES_NAMED) {
                if shown.len() + before.len() + file.len() > LONGEST_REPLY {
                    break;
                }
                shown.push_str(before);
                shown.push_str(file);
                before = ", ";
            }
        }
        cut(shown.trim_end(), LONGEST_REPLY)
    }

    fn places_in<'a>(
        &self,
        file: &'a str,
        found: &BTreeSet<usize>,
        Wanted { words, subject }: &Wanted,
    ) -> Vec<Place<'a>> {
        let raw = plain_file(&self.root.join(file), LARGEST_FILE).unwrap_or_default();
        let text = String::from_utf8_lossy(&raw);
        let shown: Vec<String> = text.lines().map(|line| cut(line, LONGEST_LINE)).collect();
        let lines: Vec<&str> = shown.iter().map(String::as_str).collect();
        let in_name = meets(words, file);
        let own = |line: usize| lines.get(line - 1).copied().unwrap_or_default();
        let mut best: Vec<usize> = found.iter().copied().filter(|line| *line > 0).collect();
        let weight = |line: usize| {
            3 * meets(words, own(line)) + IN_ITS_NAME * meets(subject, defined_in(own(line)))
        };
        best.sort_by_cached_key(|line| Reverse(weight(*line)));
        best.truncate(LINES_WEIGHED);
        let mut places: Vec<Place<'_>> = Vec::new();
        for line in best {
            let from = line.saturating_sub(1 + LINES_AROUND);
            let until = (line + LINES_AROUND).min(lines.len());
            let Some(around) = lines.get(from..until) else {
                continue;
            };
            places.push(Place {
                file,
                line,
                score: weight(line) + meets(words, &around.join("\n")) + in_name,
                own: cut(own(line).trim(), LINE_ALONE),
                text: numbered(around, from),
            });
        }
        places.sort_by_key(|place| Reverse(place.score));
        let mut apart: Vec<Place<'_>> = Vec::new();
        for place in places {
            let is_apart = |other: &Place<'_>| other.line.abs_diff(place.line) > 2 * LINES_AROUND;
            if apart.len() < PLACES_IN_A_FILE && apart.iter().all(is_apart) {
                apart.push(place);
            }
        }
        apart
    }

    pub fn read(&self, path: &str, from: usize) -> Result<String, String> {
        let text = self.file(path)?;
        let from = from.saturating_sub(1);
        let lines: Vec<&str> = text.lines().skip(from).take(LINES_READ).collect();
        Ok(cut(&numbered(&lines, from), LONGEST_REPLY))
    }

    pub fn passage(&self, path: &str, quote: &str) -> Option<Passage> {
        let wanted = tidy_line(quote);
        let text = self.file(path).ok()?;
        let lines: Vec<String> = text.lines().map(tidy_line).collect();
        let mut all = String::new();
        let mut starts = Vec::new();
        for line in &lines {
            starts.push(all.len());
            if !line.is_empty() {
                all.push_str(line);
                all.push(' ');
            }
        }
        let at = all.find(&wanted).filter(|_| !wanted.is_empty())?;
        let first = starts.partition_point(|start| *start <= at);
        let last = starts.partition_point(|start| *start < at + wanted.len());
        let from = *starts.get(first - 1)?;
        let until = starts.get(last).copied().unwrap_or(all.len());
        let whole = all.get(from..until)?.trim_end();
        let is_seen = all.get(from..at)?.chars().count() + wanted.chars().count() < LONGEST_LINE;
        let text = if is_seen {
            cut(whole, LONGEST_LINE)
        } else {
            cut(
                &format!("…{}", all.get(at..until)?.trim_end()),
                LONGEST_LINE,
            )
        };
        Some(Passage { line: first, text })
    }

    fn call(&self, params: &Value) -> Result<String, String> {
        let given = |name: &str| params["arguments"][name].as_str().unwrap_or_default();
        match params["name"].as_str() {
            Some(SEARCH) => self.search(given("pattern"), given("subject"), given("path")),
            Some(READ) => {
                let from = params["arguments"]["from"].as_u64().unwrap_or(1);
                self.read(given("path"), usize::try_from(from).unwrap_or(1))
            }
            _ => Err("VEGA has no such tool.".to_owned()),
        }
    }

    fn answer(&self, asked: &Value) -> Result<Value, (i64, &'static str)> {
        match asked["method"].as_str().unwrap_or_default() {
            "initialize" => Ok(json!({
                "protocolVersion": asked["params"]["protocolVersion"],
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "vega", "version": crate::version()}})),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" if asked["params"].is_object() => {
                let said = self.call(&asked["params"]);
                let is_error = said.is_err();
                let text = said.unwrap_or_else(|why| why);
                Ok(json!({"content": [{"type": "text", "text": text}], "isError": is_error}))
            }
            "tools/call" => Err((INVALID, "a call names a tool")),
            _ => Err((NO_SUCH_METHOD, "VEGA has no such method")),
        }
    }

    pub fn serve(&self, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        for line in input.lines() {
            let Ok(asked) = serde_json::from_str::<Value>(&line?) else {
                continue;
            };
            let Some(id) = asked.get("id") else {
                continue;
            };
            let said = match self.answer(&asked) {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err((code, message)) => json!({"jsonrpc": "2.0", "id": id,
                    "error": {"code": code, "message": message}}),
            };
            writeln!(output, "{said}")?;
            output.flush()?;
        }
        Ok(())
    }
}

fn numbered(lines: &[&str], from: usize) -> String {
    let lines = lines.iter().zip(from + 1..);
    let lines = lines.map(|(line, at)| format!("{at}:{}", cut(line, LONGEST_LINE)));
    lines.collect::<Vec<_>>().join("\n")
}

fn defined_in(line: &str) -> &str {
    let names = line.split(|c: char| !c.is_alphanumeric() && c != '_');
    let mut names = names.filter(|name| !name.is_empty());
    let is_a_definition = names
        .by_ref()
        .take(DEFINED_WITHIN)
        .any(|word| DEFINES.contains(&word));
    let mut names = names.filter(|name| !DEFINES.contains(name));
    names.next().filter(|_| is_a_definition).unwrap_or_default()
}

fn as_this_system_writes_it(pattern: &str) -> String {
    const ESCAPES_MACOS_LACKS: [(&str, &str); 5] = [
        (r"\b", "([[:<:]]|[[:>:]])"),
        (r"\<", "[[:<:]]"),
        (r"\>", "[[:>:]]"),
        (r"\w", "[[:alnum:]_]"),
        (r"\s", "[[:space:]]"),
    ];
    if !cfg!(target_os = "macos") {
        return pattern.to_owned();
    }
    ESCAPES_MACOS_LACKS
        .iter()
        .fold(pattern.to_owned(), |text, (escape, class)| {
            text.replace(escape, class)
        })
}

fn without_empty_choices(pattern: &str) -> String {
    if pattern.contains('[') {
        return pattern.to_owned();
    }
    let choices = pattern.split('|');
    let choices: Vec<&str> = choices.filter(|one| !one.trim().is_empty()).collect();
    choices.join("|")
}

fn words_of(pattern: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut signs = pattern.chars();
    while let Some(sign) = signs.next() {
        if sign == '\\' {
            signs.next();
        }
        plain.push(if sign == '\\' { ' ' } else { sign });
    }
    let words = plain.split(|c: char| !c.is_alphanumeric());
    let words: BTreeSet<String> = words
        .filter(|word| word.len() >= SHORTEST_WORD)
        .map(str::to_lowercase)
        .collect();
    words.into_iter().collect()
}

fn meets(words: &[String], text: &str) -> usize {
    let text = text.to_lowercase();
    words.iter().filter(|word| text.contains(*word)).count()
}

fn tools() -> Value {
    let read_only = json!({"readOnlyHint": true, "openWorldHint": false});
    json!([
        {"name": SEARCH, "annotations": read_only,
            "description": "Search the text files that git lists in the repository, without submodules, ignoring case, with an extended regular expression. The places where most of your words meet come first: a few with two lines around them, then more as one line each. Use short single words, since code rarely holds a phrase, and put alternatives in one call: a|b|c. A space also matches _ and -.",
            "inputSchema": {"type": "object", "required": ["pattern", "subject"], "properties": {
                "subject": {"type": "string", "description": "The thing the question is about, in one or two of its own words: upload, for a question about the largest upload."},
                "pattern": {"type": "string"},
                "path": {"type": "string", "description": "Search only this folder or file."}}}},
        {"name": READ, "annotations": read_only,
            "description": "Read 120 lines of one file of the repository, from a line.",
            "inputSchema": {"type": "object", "required": ["path"], "properties": {
                "path": {"type": "string"},
                "from": {"type": "integer", "minimum": 1}}}}
    ])
}
