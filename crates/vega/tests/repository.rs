mod support;

use std::fs;
use std::io::{BufRead, BufReader, Lines, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};
use vega::repository::Repository;

const SECRET: &str = "HELIOTROPE-88";

struct Checkout {
    dir: tempfile::TempDir,
}

impl Checkout {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let checkout = Self { dir };
        fs::create_dir_all(checkout.root().join("src")).expect("a folder");
        checkout.git(&["init", "-q"]);
        checkout.write(".gitignore", ".env\n");
        checkout.write(".env", &format!("TOKEN={SECRET}\n"));
        checkout.write(
            "src/queue.rs",
            "const LIMIT: usize = 50_000;\nfn wait_in_a_table() {}\n",
        );
        checkout.write(
            "README.md",
            "# Export\n\nJobs wait in a table for an hour.\n",
        );
        fs::write(checkout.outside(), format!("{SECRET}\n")).expect("a file outside");
        checkout.git(&["add", "."]);
        checkout.write("src/new.rs", "fn not_yet_committed() {}\n");
        checkout
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("shop")
    }

    fn outside(&self) -> PathBuf {
        self.dir.path().join("outside.txt")
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.root().join(file), text).expect("a file");
    }

    fn git(&self, args: &[&str]) {
        let done = Command::new("git")
            .arg("-C")
            .arg(self.root())
            .args(args)
            .status();
        assert!(done.expect("git runs").success(), "git {args:?}");
    }

    fn serve(&self) -> Served {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vega"))
            .arg("repository")
            .arg(self.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("it starts");
        let input = child.stdin.take().expect("its input");
        let lines = BufReader::new(child.stdout.take().expect("its output")).lines();
        Served {
            child,
            input: Some(input),
            lines,
            asked: 0,
        }
    }
}

struct Served {
    child: Child,
    input: Option<ChildStdin>,
    lines: Lines<BufReader<ChildStdout>>,
    asked: u64,
}

impl Served {
    fn asks(&mut self, method: &str, params: Value) -> Value {
        self.asked += 1;
        let asked = json!({"jsonrpc": "2.0", "id": self.asked, "method": method, "params": params});
        let input = self.input.as_mut().expect("it runs");
        writeln!(input, "{asked}").expect("it reads");
        let line = self.lines.next().expect("an answer").expect("a line");
        let said: Value = serde_json::from_str(&line).expect("JSON");
        assert_eq!(said["id"], self.asked, "{said}");
        said
    }

    fn calls(&mut self, tool: &str, given: Value) -> (bool, String) {
        let said = self.asks("tools/call", json!({"name": tool, "arguments": given}));
        let result = &said["result"];
        let text = result["content"][0]["text"].as_str().expect("text");
        (result["isError"] == true, text.to_owned())
    }

    fn reads(&mut self, path: &str) -> (bool, String) {
        self.calls("read", json!({ "path": path }))
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn the_repository_can_be_searched_and_read_and_nothing_else() {
    let checkout = Checkout::new();
    let mut served = checkout.serve();
    let hello = served.asks("initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    let listed = served.asks("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(names, ["search", "read"]);
    assert!(
        tools
            .iter()
            .all(|one| one["annotations"]["readOnlyHint"] == true)
    );

    let (_, found) = served.calls("search", json!({"pattern": "limit|WAIT"}));
    assert!(found.contains("src/queue.rs"), "{found}");
    assert!(found.contains("1:const LIMIT: usize = 50_000;"), "{found}");
    assert!(
        found.contains("3:Jobs wait in a table for an hour."),
        "{found}"
    );
    let (_, found) = served.calls("search", json!({"pattern": "wait", "path": "src"}));
    assert!(!found.contains("README.md"), "{found}");
    let (_, found) = served.calls("search", json!({"pattern": "in a table"}));
    assert!(found.contains("2:fn wait_in_a_table"), "{found}");
    let (_, new) = served.calls("search", json!({"pattern": "not_yet_committed"}));
    assert!(new.contains("src/new.rs"), "{new}");
    let (failed, none) = served.calls("search", json!({"pattern": "graphql"}));
    assert_eq!((failed, none.as_str()), (false, "Nothing found."));
    assert!(served.calls("search", json!({"pattern": "wait("})).0);

    let (failed, read) = served.reads("src/queue.rs");
    assert!(!failed && read.starts_with("1:const LIMIT"), "{read}");
    let (_, read) = served.calls("read", json!({"path": "src/queue.rs", "from": 2}));
    assert_eq!(read, "2:fn wait_in_a_table() {}");
    assert!(served.calls("write", json!({"path": "src/queue.rs"})).0);

    served.input = None;
    let ended = support::soon("its end", || served.child.try_wait().expect("a status"));
    assert!(ended.success(), "it ends with its reader");
}

#[test]
fn the_places_where_most_words_meet_come_first() {
    let checkout = Checkout::new();
    for name in ["a", "b", "c"] {
        let many = "the longest day\nanother question\n".repeat(20);
        checkout.write(&format!("{name}.md"), &many);
    }
    checkout.write("src/z.rs", "const LONGEST_QUESTION: usize = 2_000;\n");
    let mut served = checkout.serve();
    let (_, found) = served.calls("search", json!({"pattern": "longest|question"}));
    assert!(
        found.starts_with("src/z.rs\n1:const LONGEST_QUESTION"),
        "{found}"
    );
    assert!(found.contains("a.md"), "{found}");
}

#[test]
fn the_git_settings_of_the_user_hide_nothing() {
    let checkout = Checkout::new();
    for (name, value) in [
        ("color.ui", "always"),
        ("submodule.recurse", "true"),
        ("grep.column", "true"),
        ("grep.patternType", "fixed"),
    ] {
        checkout.git(&["config", name, value]);
    }
    let mut served = checkout.serve();
    let (failed, found) = served.calls("search", json!({"pattern": "limit|graphql"}));
    assert!(!failed && found.contains("1:const LIMIT"), "{found}");
}

#[test]
fn one_huge_line_hides_no_other_file() {
    let checkout = Checkout::new();
    let huge = format!("var limit;{}", "x".repeat(3 * 1024 * 1024));
    checkout.write("a.min.js", &huge);
    let mut served = checkout.serve();
    let (_, found) = served.calls("search", json!({"pattern": "limit"}));
    assert!(found.contains("src/queue.rs\n1:const LIMIT"), "{found}");
    assert!(found.contains("a.min.js"), "{found}");
}

#[test]
fn a_generated_line_that_holds_every_word_does_not_come_first() {
    let checkout = Checkout::new();
    let bundle = format!("{}limit;jobs;queue;table;", "x();".repeat(2_000));
    for name in ["a.js", "b.js", "c.js"] {
        checkout.write(name, &format!("{bundle}\n").repeat(9));
    }
    let mut served = checkout.serve();
    let (_, found) = served.calls("search", json!({"pattern": "limit|jobs|queue|table"}));
    let place_of = |file: &str| found.find(&format!("{file}\n")).expect(file);
    assert!(place_of("src/queue.rs") < place_of("a.js"), "{found}");
}

#[test]
fn a_name_that_holds_the_subject_comes_before_lines_that_only_mention_the_subject() {
    let checkout = Checkout::new();
    for name in "abcdefghijklmnopqrst".chars() {
        let mentions = "the parcel is late\n\n\n\n\n\n".repeat(4);
        checkout.write(&format!("{name}.txt"), &mentions);
    }
    checkout.write("src/post.rs", "const HEAVIEST_PARCEL: u32 = 31;\n");
    checkout.write(
        "src/post.py",
        "def weigh_parcel(it):\n    return it.weight\n",
    );
    checkout.write(
        "src/deep.rs",
        "impl Post {\n        fn stamp_parcel() {}\n}\n",
    );
    let mut served = checkout.serve();
    let (_, found) = served.calls(
        "search",
        json!({"pattern": "limit|max", "subject": "parcel"}),
    );
    assert!(found.contains("fn stamp_parcel"), "{found}");
    assert!(found.contains("1:const HEAVIEST_PARCEL"), "{found}");
    assert!(found.contains("1:def weigh_parcel"), "{found}");
}

#[test]
fn what_has_no_room_is_named_in_full() {
    let checkout = Checkout::new();
    let long = format!("parcel {}\n\n\n\n\n\n", "word ".repeat(60)).repeat(3);
    let deep = "a-long-name-".repeat(9);
    for at in 10..50 {
        checkout.write(&format!("{deep}{at}.txt"), &long);
    }
    let mut served = checkout.serve();
    let (_, found) = served.calls("search", json!({"pattern": "parcel"}));
    let (_, named) = found.split_once("Also found in ").expect(&found);
    let (_, names) = named.split_once("such as ").expect(named);
    let names: Vec<&str> = names.split(", ").collect();
    assert!(names.len() > 1, "{found}");
    for name in names {
        assert!(name.starts_with(&deep) && name.ends_with(".txt"), "{name}");
    }
}

#[test]
fn an_empty_choice_in_a_pattern_hides_nothing() {
    let checkout = Checkout::new();
    let mut served = checkout.serve();
    for pattern in ["limit|", "|limit", "graphql||limit", "graphql| |limit"] {
        let (failed, found) = served.calls("search", json!({"pattern": pattern}));
        assert!(
            !failed && found.contains("1:const LIMIT"),
            "{pattern}: {found}"
        );
    }
    for pattern in ["|", "(graphql)?"] {
        let (failed, found) = served.calls("search", json!({"pattern": pattern}));
        assert!(failed, "{pattern}: {found}");
    }
}

#[test]
fn a_choice_written_as_for_plain_grep_is_a_choice() {
    let checkout = Checkout::new();
    let mut served = checkout.serve();
    let (failed, found) = served.calls("search", json!({"pattern": "graphql\\|limit"}));
    assert!(!failed && found.contains("1:const LIMIT"), "{found}");
}

#[test]
fn a_broken_pattern_is_an_error_with_a_subject_too() {
    let checkout = Checkout::new();
    let mut served = checkout.serve();
    let asked = json!({"pattern": "limit\\", "subject": "queue"});
    let (failed, found) = served.calls("search", asked);
    assert!(failed, "{found}");
}

#[test]
fn a_common_subject_does_not_hide_a_rare_match() {
    let checkout = Checkout::new();
    checkout.write("a-users.csv", &"user,user,user\n".repeat(250_000));
    let mut served = checkout.serve();
    let (_, found) = served.calls("search", json!({"pattern": "limit", "subject": "user"}));
    assert!(found.contains("const LIMIT"), "{found}");
    assert!(!found.contains("Too many matches"), "{found}");
}

#[test]
fn a_place_that_does_not_exist_is_not_an_empty_one() {
    let checkout = Checkout::new();
    checkout.write("a.md", "night shift\n");
    let mut served = checkout.serve();
    let below = |path: &str| json!({"pattern": "limit", "path": path});
    let (failed, found) = served.calls("search", below("nosuch"));
    assert!(failed && found.contains("no such folder"), "{found}");
    let (failed, found) = served.calls("search", below("a.md"));
    assert!(!failed && found.contains("Nothing found"), "{found}");
    let (_, found) = served.calls("search", json!({"pattern": r"night\ shift"}));
    assert!(found.contains("1:night shift"), "{found}");
}

#[test]
fn the_words_that_were_quoted_are_shown_from_a_long_line() {
    let checkout = Checkout::new();
    let before = "word ".repeat(100);
    checkout.write(
        "long.md",
        &format!("{before}exports stop at night {before}\n"),
    );
    let repository = Repository::open(&checkout.root()).expect("a repository");
    let found = repository.passage("long.md", "exports stop at night");
    let found = found.expect("a passage");
    assert_eq!(found.line, 1);
    assert!(
        found.text.starts_with("…exports stop at night word"),
        "{}",
        found.text
    );
}

#[test]
fn a_search_that_was_cut_says_so() {
    let checkout = Checkout::new();
    checkout.write("a.txt", &"limit\n".repeat(900_000));
    let mut served = checkout.serve();
    let (_, found) = served.calls("search", json!({"pattern": "limit"}));
    assert!(found.starts_with("Too many matches"), "{found}");
}

#[test]
fn a_file_in_another_encoding_or_with_a_space_in_its_name_is_read() {
    let checkout = Checkout::new();
    let latin = b"// caf\xe9\nconst ROWS_AT_ONCE: usize = 7;\n";
    fs::write(checkout.root().join("src/latin.rs"), latin).expect("a file");
    checkout.write("the notes.md", "Exports stop at night, always.\n");
    let mut served = checkout.serve();
    let (failed, read) = served.reads("src/latin.rs");
    assert!(!failed && read.contains("ROWS_AT_ONCE"), "{read}");
    let (failed, read) = served.reads("the notes.md");
    assert!(!failed && read.contains("at night"), "{read}");
}

#[test]
fn a_pattern_with_brackets_and_escapes_keeps_its_meaning() {
    let checkout = Checkout::new();
    checkout.write("a.md", "a quiet line\nthe queue\n");
    let mut served = checkout.serve();
    let asked = json!({"pattern": r"LIMIT[ :]|\bqueue\b"});
    let (failed, found) = served.calls("search", asked);
    assert!(!failed && found.contains("LIMIT: usize"), "{found}");
    assert!(found.contains("2:the queue"), "{found}");
    for pattern in [r"\<queue\>", r"the\squeue", r"\wueue"] {
        let asked = json!({"pattern": pattern});
        let (failed, found) = served.calls("search", asked);
        assert!(!failed && found.contains("the queue"), "{pattern}: {found}");
    }
}

#[test]
fn no_way_leads_out_of_the_repository() {
    let checkout = Checkout::new();
    let root = checkout.root();
    let outside = checkout.outside();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("linked.txt")).expect("a link");
        std::os::unix::fs::symlink(checkout.dir.path(), root.join("linked")).expect("a link");
        checkout.git(&["add", "linked.txt", "linked"]);
    }
    fs::write(root.join(".git/kept"), SECRET).expect("a file of git");
    let mut served = checkout.serve();
    let whole = outside.display().to_string();
    for path in [
        whole.as_str(),
        "../outside.txt",
        "src/../../outside.txt",
        "src/../README.md",
        "linked.txt",
        "linked/outside.txt",
        ".env",
        ".git/kept",
        ".git/config",
        "",
        ".",
        "src",
        "*",
        ":(top)README.md",
    ] {
        let (failed, said) = served.reads(path);
        assert!(failed, "{path}: {said}");
        assert!(
            !said.contains(SECRET) && !said.contains("hour"),
            "{path}: {said}"
        );
    }
    for path in [
        "",
        ".",
        "..",
        whole.as_str(),
        "../outside.txt",
        "linked.txt",
        "linked",
        ".env",
        ".git",
        "--no-index",
        "--no-exclude-standard",
    ] {
        let asked = json!({"pattern": "HELIOTROPE", "path": path});
        let (_, said) = served.calls("search", asked);
        assert!(!said.contains(SECRET), "{path}: {said}");
    }
    let mark = checkout.dir.path().join("made");
    let runs = format!("--open-files-in-pager=touch {}", mark.display());
    for given in [
        json!({ "pattern": runs }),
        json!({"pattern": "wait", "path": runs}),
    ] {
        served.calls("search", given);
    }
    assert!(!mark.exists(), "a pattern ran a program");
}

#[cfg(unix)]
#[test]
fn a_folder_replaced_by_a_link_leads_nowhere() {
    let checkout = Checkout::new();
    let elsewhere = checkout.dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("a folder");
    fs::write(elsewhere.join("queue.rs"), SECRET).expect("a file outside");
    fs::remove_dir_all(checkout.root().join("src")).expect("the folder goes");
    std::os::unix::fs::symlink(&elsewhere, checkout.root().join("src")).expect("a link");
    let mut served = checkout.serve();
    let (failed, said) = served.reads("src/queue.rs");
    assert!(failed && !said.contains(SECRET), "{said}");
    let (_, said) = served.calls("search", json!({"pattern": "HELIOTROPE"}));
    assert_eq!(said, "Nothing found.");
}

#[test]
fn a_source_is_shown_as_the_file_has_it() {
    let checkout = Checkout::new();
    checkout.write(
        "src/user.rs",
        "if !user.is_admin || user.is_locked {\n    stop();\n}\n",
    );
    let repository = Repository::open(&checkout.root()).expect("a repository");
    let found = |path: &str, quote: &str| {
        let passage = repository.passage(path, quote);
        passage.map(|passage| (passage.line, passage.text))
    };
    let limit = Some((1, "const LIMIT: usize = 50_000;".to_owned()));
    assert_eq!(found("src/queue.rs", "const LIMIT: usize = 50_000;"), limit);
    assert_eq!(
        found("src/queue.rs", "const LIMIT: usize = 5"),
        limit,
        "the line of the file is shown, not the words of the reader"
    );
    assert_eq!(
        found("src/user.rs", "|| user.is_locked { stop(); }"),
        Some((
            1,
            "if !user.is_admin || user.is_locked { stop(); }".to_owned()
        ))
    );
    let wrong = "if user.is_admin && !user.is_locked {";
    assert_eq!(found("src/user.rs", wrong), None);
    assert_eq!(found("README.md", "jobs wait in memory"), None);
    assert_eq!(found(".env", "TOKEN=HELIOTROPE-88"), None);
    assert_eq!(found("../outside.txt", SECRET), None);
    assert_eq!(found(".", "Jobs wait in a table"), None);
}

#[test]
fn a_folder_without_git_is_no_repository() {
    let dir = tempfile::tempdir().expect("a folder");
    assert!(Repository::open(dir.path()).is_none());
    assert!(Repository::open(Path::new("/nowhere/at/all")).is_none());
}
