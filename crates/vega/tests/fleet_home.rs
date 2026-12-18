use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use vega::fleet::{self, Board, Client, Role};
use vega::home::{Home, Line};
use vega::paths;
use vega::text;

const SCRATCH: &str =
    "version = 1\n[data]\ndir = \"data\"\n[runtime]\nkind = \"fake\"\ndir = \"fake-host\"\n";

fn fleet_bin() -> OsString {
    std::env::var_os("FLEET_BIN")
        .expect("Set FLEET_BIN to a Fleet v3 binary; integration is required")
}

fn store(config: &str) -> (tempfile::TempDir, Client) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("fleet.toml");
    fs::write(&path, config).expect("the config is written");
    let client = Client::new(&path, Some(fleet_bin())).expect("a client");
    (dir, client)
}

fn task(name: &str, parent: Option<(&str, &str)>, dispatch: bool) -> serde_json::Value {
    let labels = parent.map_or(json!({}), |(parent, uid)| {
        json!({"gateway.fleet.dev/parent": parent, "gateway.fleet.dev/parent-uid": uid})
    });
    json!({"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": {"name": name, "labels": labels},
        "spec": {"harness": "claude", "brief": "Use the thurstack skill.\n\nInvented work.", "workspace": [], "dispatch": dispatch}})
}

fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |name| {
        pairs
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| (*v).to_owned())
    }
}

#[test]
fn only_a_runtime_table_saying_fake_makes_a_store_scratch() {
    let cases = [
        (SCRATCH, true),
        ("runtime.kind = \"fake\"\n", true),
        ("runtime = { kind = 'fake' }\n", true),
        (
            "# kind = \"fake\"\n[runtimes.mux]\nprogram = \"runtime-mux\"\n",
            false,
        ),
        (
            "[runtime]\nkind = \"fake\"\n[runtimes.mux]\nprogram = \"runtime-mux\"\n",
            false,
        ),
        (
            "[runtime]\nkind = \"fake\"\n[runtimes . mux]\nprogram = \"runtime-mux\"\n",
            false,
        ),
        (
            "[runtime]\nkind = \"fake\"\n[\"runtimes\".mux]\nprogram = \"runtime-mux\"\n",
            false,
        ),
        (
            "'runtimes'.mux.program = \"runtime-mux\"\n[runtime]\nkind = \"fake\"\n",
            false,
        ),
        (
            "note = \"\"\"\n[runtime]\nkind = \"fake\"\n\"\"\"\n[runtimes.mux]\nprogram = \"runtime-mux\"\n",
            false,
        ),
        ("note = \"\"\"\n[runtime]\nkind = \"fake\"\n\"\"\"\n", false),
        (
            "[forge.hosts]\n\"example.test\" = { kind = \"fake\" }\n[runtime]\nkind = \"mux\"\n",
            false,
        ),
        ("[gateway]\nkind = \"fake\"\n", false),
        ("[runtime\nkind = \"fake\"\n", false),
        ("", false),
    ];
    for (config, want) in cases {
        assert_eq!(fleet::fake_only(config), want, "{config:?}");
    }
}

#[test]
fn fleets_own_config_path_counts_as_guessed_even_when_named() {
    let unset = env_of(&[("HOME", "/home/ada")]);
    let found = paths::fleet_config(&unset, false).expect("a path");
    assert_eq!(
        found.path,
        PathBuf::from("/home/ada/.config/fleet/config.toml")
    );
    assert!(found.guessed);

    let named_native = env_of(&[
        ("HOME", "/home/ada"),
        ("FLEET_CONFIG", "/home/ada/.config/./fleet/config.toml"),
    ]);
    assert!(
        paths::fleet_config(&named_native, false)
            .expect("a path")
            .guessed
    );

    let scratch = env_of(&[
        ("HOME", "/home/ada"),
        ("FLEET_CONFIG", "/tmp/try/fleet.toml"),
    ]);
    let found = paths::fleet_config(&scratch, false).expect("a path");
    assert_eq!(found.path, PathBuf::from("/tmp/try/fleet.toml"));
    assert!(!found.guessed);

    let xdg = env_of(&[("HOME", "/home/ada"), ("XDG_CONFIG_HOME", "/cfg")]);
    assert_eq!(
        paths::fleet_config(&xdg, false).expect("a path").path,
        PathBuf::from("/cfg/fleet/config.toml")
    );
    assert_eq!(
        paths::vega_home(&xdg, false, "vega"),
        Some(PathBuf::from("/cfg/vega"))
    );

    let windows = env_of(&[
        ("APPDATA", "C:\\Users\\ada\\AppData\\Roaming"),
        ("HOME", "/home/ada"),
    ]);
    let found = paths::fleet_config(&windows, true).expect("a path");
    assert_eq!(
        found.path,
        Path::new("C:\\Users\\ada\\AppData\\Roaming")
            .join("fleet")
            .join("config.toml")
    );

    assert_eq!(paths::fleet_config(&env_of(&[]), false), None);
    assert_eq!(
        paths::vega_home(&env_of(&[("VEGA_HOME", "/tmp/h")]), false, "vega"),
        Some(PathBuf::from("/tmp/h"))
    );
}

#[test]
fn one_window_holds_the_home_and_a_leftover_lock_file_blocks_nobody() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    fs::write(dir.path().join("open.lock"), "999999999").expect("a leftover lock file");
    let mut first = Home::open(dir.path()).expect("the home opens");
    let mut second = Home::open(dir.path()).expect("the home opens twice");
    assert!(
        first.lock(),
        "a lock file left by a dead window blocked VEGA"
    );
    assert!(first.lock(), "taking it twice is harmless");
    assert!(!second.lock(), "a second window took the home");
    first.unlock();
    assert!(
        second.lock(),
        "the home stayed taken after the first window left"
    );
    drop(second);
    assert!(
        Home::open(dir.path()).expect("the home opens").lock(),
        "a dropped home kept the lock"
    );
}

#[test]
fn a_window_that_takes_the_home_later_reads_what_the_first_one_was_given() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut first = Home::open(dir.path()).expect("the home opens");
    let mut second = Home::open(dir.path()).expect("the home opens twice");
    assert!(first.lock() && !second.lock());
    first
        .queue()
        .arrive("given to the first window")
        .expect("kept");
    drop(first);
    assert!(second.lock(), "the home stayed taken");
    let waiting: Vec<String> = second.waiting().into_iter().map(|w| w.text).collect();
    assert_eq!(waiting, ["given to the first window"]);
}

#[test]
fn the_home_keeps_the_profile_the_state_and_the_last_lines() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut home = Home::open(dir.path()).expect("the home opens");
    assert_eq!(
        (home.profile.voice.as_str(), home.profile.limits.as_str()),
        ("plain", "draft")
    );
    home.profile.name = "Ada".to_owned();
    home.state.setup_done = true;
    home.state
        .sessions
        .insert("claude".to_owned(), "abc".to_owned());
    home.save().expect("the home is saved");
    let lines: Vec<Line> = (0..100)
        .map(|n| Line {
            who: "you".to_owned(),
            text: n.to_string(),
        })
        .collect();
    home.save_transcript(&lines).expect("the lines are saved");

    let again = Home::open(dir.path()).expect("the home opens again");
    assert_eq!(again.profile, home.profile);
    assert_eq!(again.state, home.state);
    let kept = again.transcript();
    assert_eq!(
        (kept.len(), kept[0].text.as_str(), kept[79].text.as_str()),
        (80, "20", "99")
    );
    assert!(
        fs::read_to_string(dir.path().join("state.json"))
            .expect("state")
            .contains("\"setupDone\": true")
    );
    assert_ne!(home.draft("a", "b"), home.draft("ab", ""));
    fs::write(
        dir.path().join("state.json"),
        r#"{"setupDone": true, "sessions": null, "opened": -4, "later": 1}"#,
    )
    .expect("a damaged state");
    let damaged = Home::open(dir.path()).expect("the home opens with a damaged state");
    assert!(
        damaged.state.setup_done,
        "one bad field reset the whole state"
    );
    assert_eq!((damaged.state.opened, damaged.state.sessions.len()), (0, 0));
    assert!(Home::open(Path::new("")).is_err());
}

#[test]
fn a_plan_file_cannot_leave_its_workspace() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let root = dir.path().join("workspaces").join("w");
    fs::create_dir_all(&root).expect("the workspace");
    fs::write(root.join("plan.md"), "# Plan").expect("the plan");
    fs::write(dir.path().join("secret.txt"), "outside").expect("a file outside");
    let roots = [dir.path().join("missing"), root.clone()];

    let (raw, _) =
        fleet::read_workspace_file(&roots, "plan.md", 1 << 20).expect("the plan is read");
    assert_eq!(raw, b"# Plan");
    let (raw, _) = fleet::read_workspace_file(&roots, "/plan.md", 1 << 20)
        .expect("a leading slash stays inside");
    assert_eq!(raw, b"# Plan");
    for path in ["../../secret.txt", "..", "", "missing.md"] {
        assert!(
            fleet::read_workspace_file(&roots, path, 1 << 20).is_err(),
            "{path:?} was read"
        );
    }
    assert!(
        fleet::read_workspace_file(&roots, "plan.md", 3).is_err(),
        "a file over the limit was read"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path().join("secret.txt"), root.join("link.md"))
            .expect("a link");
        assert!(matches!(
            fleet::read_workspace_file(&roots, "link.md", 1 << 20),
            Err(fleet::Error::Outside)
        ));
    }
}

#[test]
fn text_from_a_worker_cannot_draw_on_the_screen() {
    let hostile =
        "ok\u{1b}[2J\u{202e}evil\u{200b}\u{feff}\u{e0041}\u{2066}\u{ad}\u{9b}31m\ttab\nline";
    assert_eq!(
        text::clean("a\u{200d}b\u{200c}c"),
        "a\u{200d}b\u{200c}c",
        "joiners that scripts and emoji need were stripped"
    );
    assert_eq!(text::clean(hostile), "ok[2Jevil31m tab line");
    assert_eq!(text::clean_lines(hostile), "ok[2Jevil31m tab\nline");
    assert_eq!(text::quote("</fleet-message>"), "‹/fleet-message›");
}

#[test]
fn the_board_is_read_from_a_real_fleet_store() {
    let (dir, client) = store(SCRATCH);
    assert!(client.fake());
    assert!(
        client
            .version()
            .expect("fleet answers its version")
            .starts_with("fleet 3.")
    );
    assert_eq!(client.tasks().expect("an empty store lists"), vec![]);
    let (role, note) = client.where_am_i("vega", None);
    assert_eq!(role, Role::Reader);
    assert!(note.contains("first run creates it"), "{note}");

    client
        .apply(&task("vega", None, false))
        .expect("vega is applied");
    let (role, note) = client.where_am_i("vega", None);
    assert_eq!(role, Role::Scratch, "{note}");
    assert_eq!(client.where_am_i("vega", Some("vega")).0, Role::Task);
    assert_eq!(
        client.where_am_i("vega", Some("some-worker")).0,
        Role::Scratch
    );

    let uid = client.tasks().expect("tasks")[0].metadata.uid.clone();
    for name in ["export-pipeline", "docs-refresh", "fix-login"] {
        client
            .apply(&task(name, Some(("vega", &uid)), true))
            .expect("a worker is applied");
    }
    client
        .apply(&task("someone-elses", None, true))
        .expect("an unrelated Task is applied");
    client.reconcile().expect("fleet reconciles");
    client
        .declare("export-pipeline", &json!({"kind": "Question", "id": "gate-approval-g1",
            "text": "1. Queue: A table, B streams.\u{1b}[31m",
            "items": [{"id": "queue", "title": "Queue backend", "anchor": "Queue", "recommend": "A",
                "options": [{"key": "A", "label": "Postgres table"}, {"key": "B", "label": "Redis Streams"}]}]}))
        .expect("a Question is declared");
    client
        .declare("export-pipeline", &json!({"kind": "Artifact", "id": "plan", "title": "Export plan", "revision": 1,
            "source": {"path": "plan.md", "media": "text/markdown"}, "questions": ["gate-approval-g1"]}))
        .expect("an Artifact is declared");
    client
        .result(
            "docs-refresh",
            "stuck",
            "The build needs a <token> it does not have.",
        )
        .expect("a result is recorded");
    client
        .result("fix-login", "shipped", "Merged.")
        .expect("a result is recorded");

    let tasks = client.tasks().expect("tasks");
    let board = Board::build(&tasks, "vega");
    let names: Vec<&str> = board.workers.iter().map(|t| t.name()).collect();
    assert_eq!(names, ["docs-refresh", "export-pipeline", "fix-login"]);
    assert_eq!((board.running, board.waiting, board.done), (0, 1, 2));
    let kinds: Vec<(&str, &str)> = board
        .needs
        .iter()
        .map(|n| (n.kind.as_str(), n.task.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [("question", "export-pipeline"), ("stuck", "docs-refresh")]
    );
    assert_eq!(board.needs[0].artifact, "plan");
    assert!(!board.needs[0].text.contains('\u{1b}'));
    let asking = tasks
        .iter()
        .find(|t| t.name() == "export-pipeline")
        .expect("the worker");
    assert_eq!(
        asking.open_questions()[0].items[0].options[1].label,
        "Redis Streams"
    );
    assert_eq!(
        asking
            .artifact("gate-approval-g1")
            .expect("its Artifact")
            .source
            .as_ref()
            .expect("a source")
            .path,
        "plan.md"
    );
    assert_eq!(
        client.workspace_roots(asking)[0],
        dir.path().join("workspaces").join("export-pipeline")
    );

    let digest = board.digest();
    assert!(
        digest.contains("export-pipeline: asks; open Question gate-approval-g1"),
        "{digest}"
    );
    assert!(
        digest.contains("docs-refresh: stuck (The build needs a ‹token› it does not have.)"),
        "{digest}"
    );
    assert!(!digest.contains("someone-elses"));

    client
        .send("export-pipeline", &["--answers", "gate-approval-g1"], "1 A")
        .expect("the answer is sent");
    let answered = client.tasks().expect("tasks");
    let board = Board::build(&answered, "vega");
    assert!(
        board.needs.iter().all(|n| n.kind != "question"),
        "the Question stayed open after its answer"
    );
}

#[test]
fn a_store_that_is_not_scratch_is_only_read() {
    let (_dir, client) = store("version = 1\n[data]\ndir = \"data\"\n");
    assert!(!client.fake());
    client
        .apply(&task("vega", None, false))
        .expect("vega is applied");
    let (role, note) = client.where_am_i("vega", None);
    assert_eq!(role, Role::Reader, "{note}");
    assert_eq!(client.where_am_i("vega", Some("vega")).0, Role::Task);

    let refused = client.declare(
        "no-such-task",
        &json!({"kind": "Comment", "id": "c", "text": "x"}),
    );
    assert!(
        matches!(refused, Err(fleet::Error::Refused { .. })),
        "{refused:?}"
    );
    assert!(Client::new(Path::new(""), None).is_err());
    let missing = Client::new(Path::new("fleet.toml"), Some("no-such-fleet-binary".into()))
        .expect("a client");
    assert!(matches!(missing.tasks(), Err(fleet::Error::Start(_))));
}

#[cfg(unix)]
#[test]
fn a_fleet_that_never_answers_or_keeps_its_pipe_open_is_given_up_on() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("a temporary directory");
    let holds_pipe = dir.path().join("fleet");
    fs::write(&holds_pipe, "#!/bin/sh\nsleep 20 &\nexit 0\n")
        .expect("a program that leaves a child on its pipe");
    fs::set_permissions(&holds_pipe, fs::Permissions::from_mode(0o755)).expect("it is executable");
    let client =
        Client::new(&dir.path().join("fleet.toml"), Some(holds_pipe.into())).expect("a client");
    let started = std::time::Instant::now();
    assert!(
        matches!(client.tasks(), Err(fleet::Error::Slow { .. })),
        "a held pipe was waited on"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(15));
    assert!(
        matches!(client.tasks(), Err(fleet::Error::Slow { .. })),
        "the next call was blocked"
    );
}
