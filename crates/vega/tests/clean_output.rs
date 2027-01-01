#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use support::{Scene, scene};
use vega::clean::{Cleaner, Loss, Order, Pace, Pacing, cleaned};
use vega::fleet::{Client, Task};
use vega::pages::Store;

const MINUTE: u64 = 60_000;
const CACHE_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n";

fn pages(client: &Client) -> Store {
    Store::new(client.config().with_file_name("pages"))
}

fn cleaner(client: Arc<Client>, pace: impl Into<Pacing>) -> Cleaner {
    let pages = pages(&client);
    Cleaner::new(client, "vega", pace, pages)
}

struct Work {
    scene: Scene,
    checkout: PathBuf,
    managers: RefCell<Vec<Child>>,
}

impl Drop for Work {
    fn drop(&mut self) {
        for manager in self.managers.get_mut() {
            let _ = manager.kill();
            let _ = manager.wait();
        }
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
    fs::write(path, text).expect("a file");
}

fn git(checkout: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(checkout)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn make_checkout(at: &Path) -> PathBuf {
    write(&at.join(".gitignore"), "target/\nvendor/\n");
    write(&at.join("Cargo.toml"), "[workspace]\n");
    git(at, &["init", "-q"]);
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "Start"]);
    build(at);
    write(&at.with_file_name(".fleet-workspace.json"), "{}");
    at.to_owned()
}

const PROGRAM: &str = "debug/build/site/0123456789abcdef/out/site";

fn build(at: &Path) {
    write(&at.join("target/CACHEDIR.TAG"), CACHE_TAG);
    write(&at.join("target/doc/logo.svg"), "from rustdoc");
    build_profile(&at.join("target"));
}

fn build_profile(target: &Path) {
    let program = target.join("debug/site");
    write(&target.join("debug/.cargo-lock"), "");
    write(
        &target.join("debug/deps/libsite-0123456789abcdef.rlib"),
        "code",
    );
    write(
        &target.join("debug/incremental/site-1znxxg01p6xtg/s/dep-graph.bin"),
        "graph",
    );
    write(
        &target.join("debug/build/site/0123456789abcdef/fingerprint/lib"),
        "fresh",
    );
    write(&target.join(PROGRAM), "a program");
    fs::hard_link(target.join(PROGRAM), &program).expect("a link");
    let hashed = target.join("debug/site-0123456789abcdef");
    fs::hard_link(target.join(PROGRAM), hashed).expect("a link");
    let list = format!("{}: src/main.rs", program.display());
    write(&target.join("debug/site.d"), &list);
}

fn task_file(folder: &Path, name: &str) -> Option<PathBuf> {
    let mut paths = fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path());
    paths.find_map(|path| {
        if path.is_dir() {
            return task_file(&path, name);
        }
        let task: Value = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
        (task["kind"] == "Task" && task["metadata"]["name"] == name).then_some(path)
    })
}

impl Work {
    fn new() -> Self {
        let scene = scene();
        let uid = scene.client.tasks().expect("Tasks");
        let uid = uid.iter().find(|task| task.name() == "vega");
        let uid = uid.expect("VEGA's Task").metadata.uid.clone();
        let task = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": "docs", "labels": {"gateway.fleet.dev/parent": "vega",
                "gateway.fleet.dev/parent-uid": uid}},
            "spec": {"harness": "claude", "brief": "Do it.", "workspace": [], "dispatch": true}});
        scene.client.apply(&task).expect("a worker");
        scene.client.reconcile().expect("reconciled");
        let checkout = make_checkout(&scene.dir.path().join("key/site"));
        let managers = RefCell::default();
        let work = Self {
            scene,
            checkout,
            managers,
        };
        work.signal("idle");
        work.scene
            .client
            .result("docs", "shipped", "Done.")
            .expect("a result");
        work.scene.client.reconcile().expect("reconciled");
        let checkout = work.checkout.clone();
        work.change(|task| {
            task["spec"]["workspace"] = json!(["git+https://example.invalid/site"]);
            task["status"]["workspace"] =
                json!({"key": "key", "host": "local", "dirs": [checkout]});
        });
        work.scene.fleet(&["pause", "docs"]);
        work.scene.client.reconcile().expect("reconciled");
        work
    }

    fn signal(&self, state: &str) {
        let folder = self.scene.client.config().parent().expect("a folder");
        let raw = fs::read(folder.join("fake-host/state.json")).expect("the fake host");
        let host: Value = serde_json::from_slice(&raw).expect("JSON");
        for session in host["sessions"].as_object().expect("sessions").values() {
            let file = session["env"]["FLEET_SIGNAL_FILE"]
                .as_str()
                .expect("a file");
            let env = [("FLEET_SIGNAL_FILE".to_owned(), file.into())];
            self.scene
                .client
                .signal(state, "{}", &env)
                .expect("a signal");
        }
        self.scene.client.reconcile().expect("reconciled");
    }

    fn change(&self, change: impl FnOnce(&mut Value)) {
        self.change_of("docs", change);
    }

    fn change_of(&self, name: &str, change: impl FnOnce(&mut Value)) {
        let folder = self.scene.client.config().parent().expect("a folder");
        let path = task_file(folder, name).expect("the Task");
        let mut task = serde_json::from_slice(&fs::read(&path).expect("read")).expect("JSON");
        change(&mut task);
        fs::write(&path, task.to_string()).expect("written");
    }

    fn after(&self, minutes: u64) -> u64 {
        let tasks = self.scene.client.tasks().expect("Tasks");
        let docs = tasks
            .iter()
            .find(|task| task.name() == "docs")
            .expect("docs");
        docs.status.concluded_at().max(docs.status.activity.at) + minutes * MINUTE
    }

    fn look(&self, pace: Pace, now: u64) {
        let client = Arc::clone(&self.scene.client);
        cleaner(client, pace)
            .with_disk(|_| false)
            .pass(now)
            .expect("a pass");
    }

    fn has(&self, path: &str) -> bool {
        self.checkout.join(path).exists()
    }
}

fn dirs(work: &Work, dirs: &[PathBuf]) {
    work.change(|task| {
        task["status"]["workspace"]["dirs"] = json!(dirs);
        task["spec"]["workspace"] = json!(vec!["git+https://example.invalid/site"; dirs.len()]);
    });
}

#[test]
fn a_nearly_full_disk_takes_cargo_output_at_once_but_only_of_a_finished_worker() {
    let work = Work::new();
    let on_a_full_disk = |pace| {
        let client = Arc::clone(&work.scene.client);
        let cleaner = cleaner(client, pace).with_disk(|_| true);
        cleaner.pass(work.after(1)).expect("a pass");
    };
    let mut result = Value::Null;
    work.change(|task| result = task["status"]["result"].take());
    on_a_full_disk(Pace::On);
    assert!(work.has("target/debug"), "it still works");
    work.change(|task| task["status"]["result"] = result.clone());
    on_a_full_disk(Pace::Off);
    assert!(work.has("target/debug"), "the person said off");
    on_a_full_disk(Pace::Slower);
    assert!(!work.has("target/debug"));
}

#[test]
fn cargo_output_goes_an_hour_after_the_result_and_nothing_else_does() {
    let work = Work::new();
    write(&work.checkout.join("notes.txt"), "not committed");
    write(&work.checkout.join("node_modules/.package-lock.json"), "{}");
    work.look(Pace::On, work.after(59));
    work.look(Pace::Off, work.after(60 * 24 * 90));
    work.look(Pace::Slower, work.after(60 * 24 * 7 - 1));
    assert!(work.has("target/debug"));
    work.look(Pace::On, work.after(60));
    assert!(!work.has("target/debug"));
    assert!(work.has("notes.txt") && work.has("node_modules") && work.has(".git"));
    assert!(work.has("target/doc/logo.svg") && work.has("target/CACHEDIR.TAG"));
    let told = cleaned(&work.scene.client).expect("the list");
    let told: Vec<_> = told.iter().map(|one| one.what.as_str()).collect();
    assert_eq!(told, ["removed target/debug (1 MB)"]);
}

#[test]
fn a_target_that_is_not_proven_to_be_only_a_build_stays() {
    type Change = fn(&Path);
    let cases: [(&str, Change); 23] = [
        ("a date and no ending", |at| {
            write(&at.join("target/debug/deps/run-20261230143000"), "mine");
        }),
        ("a folder in build", |at| {
            write(&at.join("target/debug/build/mine/a.txt"), "mine")
        }),
        ("a folder in incremental", |at| {
            write(&at.join("target/debug/incremental/mine/a.txt"), "mine");
        }),
        ("a finer time in a name", |at| {
            write(
                &at.join("target/debug/examples/out-1767110400000000.log"),
                "mine",
            );
        }),
        ("a time in a name", |at| {
            write(
                &at.join("target/debug/examples/out-1767110400000.log"),
                "mine",
            );
        }),
        ("a date in a name", |at| {
            write(&at.join("target/debug/deps/run-20261230143000.csv"), "mine");
        }),
        ("a log beside the program", |at| {
            write(&at.join("target/debug/site.log"), "mine")
        }),
        ("a list of a person", |at| {
            write(&at.join("target/debug/to-do.d"), "to-do: mine")
        }),
        ("a file in examples", |at| {
            write(&at.join("target/debug/examples/a.txt"), "mine")
        }),
        ("a file in deps", |at| {
            write(&at.join("target/debug/deps/my-measurements.csv"), "1")
        }),
        ("a file in a profile", |at| {
            write(&at.join("target/debug/notes.txt"), "mine")
        }),
        ("a folder in a profile", |at| {
            write(&at.join("target/debug/mine/a.txt"), "mine")
        }),
        ("a film deep down", |at| {
            write(
                &at.join("target")
                    .join(PROGRAM)
                    .with_file_name("doc/film.MP4"),
                "x",
            );
        }),
        ("a repository inside", |at| {
            write(
                &at.join("target")
                    .join(PROGRAM)
                    .with_file_name("lib/.git/HEAD"),
                "ref",
            );
        }),
        ("no tag", |at| {
            fs::remove_file(at.join("target/CACHEDIR.TAG")).expect("gone")
        }),
        ("no crate", |at| {
            fs::remove_file(at.join("Cargo.toml")).expect("gone")
        }),
        ("not ignored", |at| write(&at.join(".gitignore"), "")),
        ("a tracked file", |at| {
            git(at, &["add", "-f", "target/debug"]);
        }),
        ("a source of a person", |at| {
            fs::remove_file(at.with_file_name(".fleet-workspace.json")).expect("gone");
        }),
        ("a link", |at| {
            fs::rename(at.join("target"), at.join("../shared")).expect("moved");
            std::os::unix::fs::symlink("../shared", at.join("target")).expect("a link");
        }),
        ("a build that runs", |_| ()),
        ("a nested repository", |at| {
            fs::rename(at.join("target"), at.join("../aside")).expect("moved");
            write(&at.join("vendor/lib/Cargo.toml"), "[workspace]\n");
            git(&at.join("vendor/lib"), &["init", "-q"]);
            fs::rename(at.join("../aside"), at.join("vendor/lib/target")).expect("moved");
        }),
        ("untouched", |_| ()),
    ];
    let work = Work::new();
    let key = work.checkout.parent().expect("a folder").to_owned();
    let made = cases.map(|(why, change)| {
        let checkout = make_checkout(&key.join(why.replace(' ', "-")).join("site"));
        change(&checkout);
        (why, checkout)
    });
    let all: Vec<PathBuf> = made.iter().map(|(_, checkout)| checkout.clone()).collect();
    dirs(&work, &all);
    let building = key.join("a-build-that-runs/site/target/debug/.cargo-lock");
    let lock = fs::File::open(building).expect("the lock of Cargo");
    lock.lock().expect("locked");
    work.look(Pace::On, work.after(60 * 24));
    for (why, checkout) in made {
        let place = if why == "a nested repository" {
            "vendor/lib/target"
        } else {
            "target"
        };
        let code = checkout.join(place).join("debug/site");
        assert_eq!(code.exists(), why != "untouched", "{why}");
    }
}

#[test]
fn a_checkout_that_another_task_or_a_person_works_in_is_not_touched() {
    let work = Work::new();
    work.change(|task| task["spec"]["workspace"] = json!(["file:///srv/site"]));
    work.look(Pace::On, work.after(60 * 24));
    assert!(work.has("target/debug"), "a folder of a person");
    dirs(&work, std::slice::from_ref(&work.checkout));
    let source = format!("file://{}", work.checkout.display());
    let other = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
        "metadata": {"name": "guest"},
        "spec": {"harness": "claude", "brief": "Look.", "workspace": [source], "dispatch": false}});
    work.scene.client.apply(&other).expect("another Task");
    work.look(Pace::On, work.after(60 * 24));
    assert!(work.has("target/debug"), "another Task has it");
    work.scene.client.delete_now("guest").expect("deleted");
    work.scene.client.reconcile().expect("reconciled");
    work.look(Pace::On, work.after(60 * 24));
    assert!(!work.has("target/debug"));
}

#[test]
fn a_program_that_works_in_the_checkout_keeps_its_build_output() {
    let work = Work::new();
    let mut server = Command::new("sleep")
        .arg("300")
        .current_dir(&work.checkout)
        .stdin(Stdio::null())
        .spawn()
        .expect("a program");
    work.look(Pace::On, work.after(60 * 24));
    let kept = work.has("target/debug/site");
    let _ = server.kill();
    let _ = server.wait();
    assert!(kept);
    work.look(Pace::On, work.after(60 * 24));
    assert!(!work.has("target/debug"));
}

#[test]
fn an_awake_worker_and_one_with_new_work_keep_their_build_output() {
    let work = Work::new();
    work.scene
        .client
        .send("docs", &[], "One more thing.")
        .expect("sent");
    work.look(Pace::On, work.after(60 * 24));
    assert!(work.has("target/debug"), "a message waits");
    work.scene.client.reconcile().expect("reconciled");
    work.look(Pace::On, work.after(60 * 24));
    assert!(work.has("target/debug"), "it is awake");
}

fn when_vega_looks(work: &Work, time: u8, happens: &str) -> (Arc<vega::fleet::Client>, PathBuf) {
    let config = work.scene.client.config().display().to_string();
    let real = support::fleet_bin();
    let real = real.to_string_lossy();
    let script = work.scene.dir.path().join("fleet.sh");
    let looks = work.scene.dir.path().join("looks");
    let happens = happens.replace("FLEET", &format!("'{real}' --config '{config}'"));
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *tasks*|*'get task'*|*'list task'*) echo look >> '{0}'; [ \"$(wc -l < '{0}')\" -eq {time} ] && {happens};; esac\nexec '{real}' \"$@\"\n",
        looks.display(),
    );
    write(&script, &text);
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("runnable");
    let client = vega::fleet::Client::new(Path::new(&config), Some(script.into()));
    (Arc::new(client.expect("a client")), looks)
}

#[test]
fn a_message_that_arrives_just_before_the_removal_stops_it() {
    let work = Work::new();
    let (client, looks) = when_vega_looks(&work, 2, "FLEET send docs More. >/dev/null");
    cleaner(client, Pace::On)
        .with_disk(|_| false)
        .pass(work.after(60))
        .expect("a pass");
    let looks = fs::read_to_string(looks).expect("it looked");
    assert_eq!(looks.lines().count(), 3);
    assert!(work.has("target/debug/site"));
}

#[test]
fn a_new_pace_holds_for_a_pass_that_runs_but_not_for_a_person() {
    for pace in [Pace::Off, Pace::Slower] {
        let work = Work::new();
        let home = work.scene.dir.path().join("home");
        write(&home.join("cleaning"), "on\n");
        let kept = home.join("cleaning");
        let happens = format!("echo {} > '{}'", pace.name(), kept.display());
        let (client, _) = when_vega_looks(&work, 3, &happens);
        let cleaner = cleaner(client, Pacing::KeptIn(home.clone())).with_disk(|_| false);
        cleaner.pass(work.after(60)).expect("a pass");
        assert_eq!(vega::home::pace(&home), pace, "it was set in the middle");
        assert!(work.has("target/debug/site"), "{pace:?}");
        let told = cleaner.clean_now("docs").expect("cleaned");
        assert!(told.contains("removed target/debug"), "{told}");
    }
}

#[test]
fn a_removal_that_was_cut_short_goes_on_and_one_that_fails_stops_no_other() {
    let work = Work::new();
    let target = work.checkout.join("target");
    write(
        &target.join("x86_64-unknown-linux-musl/CACHEDIR.TAG"),
        CACHE_TAG,
    );
    build_profile(&target.join("x86_64-unknown-linux-musl"));
    let unit = target.join("debug/build/site/0123456789abcdef");
    let examples = target.join("debug/examples");
    let closed = examples.join("held-0123456789abcdef");
    write(&closed.join("part"), "code");
    for number in 0..20 {
        let built = examples.join(format!("demo{number}-0123456789abcdef"));
        write(&built, "a program");
        fs::hard_link(&built, examples.join(format!("demo{number}"))).expect("a link");
    }
    let allow = |mode| fs::set_permissions(&closed, fs::Permissions::from_mode(mode));
    allow(0o555).expect("closed");
    let client = Arc::clone(&work.scene.client);
    let looked = cleaner(client, Pace::On)
        .with_disk(|_| false)
        .pass(work.after(60));
    assert!(looked.is_err(), "the failure is told");
    assert!(!work.has("target/x86_64-unknown-linux-musl/debug"));
    assert!(work.has("target/debug/.cargo-lock") && closed.join("part").exists());
    assert!(
        !unit.join("fingerprint").exists(),
        "Cargo must not call the rest fresh"
    );
    let left = (0..20).filter(|number| examples.join(format!("demo{number}")).exists());
    assert_eq!(
        left.count(),
        0,
        "a program goes before the file that proves it"
    );
    assert!(!work.has("target/debug/site"));
    allow(0o755).expect("open");
    work.look(Pace::On, work.after(60));
    assert!(!work.has("target/debug"));
}

#[test]
fn a_program_is_seen_when_the_path_of_the_checkout_holds_a_link() {
    let work = Work::new();
    let linked = work.scene.dir.path().join("linked");
    std::os::unix::fs::symlink(work.scene.dir.path().join("key"), &linked).expect("a link");
    dirs(&work, &[linked.join("site")]);
    let mut server = Command::new("sleep")
        .arg("300")
        .current_dir(&work.checkout)
        .stdin(Stdio::null())
        .spawn()
        .expect("a program");
    work.look(Pace::On, work.after(60));
    let kept = work.has("target/debug/site");
    let _ = server.kill();
    let _ = server.wait();
    assert!(kept);
    work.look(Pace::On, work.after(60));
    assert!(!work.has("target/debug"));
}

#[test]
fn clean_names_the_build_output_and_removes_it_when_asked() {
    let work = Work::new();
    let client = Arc::clone(&work.scene.client);
    let cleaner = cleaner(client, Pace::On).with_disk(|_| false);
    let told = cleaner.report().expect("a report");
    assert!(
        told.contains("Its build output (target/debug, 1 MB) goes in"),
        "{told}"
    );
    let told = cleaner.clean_now("docs").expect("cleaned");
    assert!(
        told.starts_with("docs: removed target/debug (1 MB). Then: "),
        "{told}"
    );
    assert!(!work.has("target/debug"));
}

fn cargo_build(checkout: &Path, cargo_home: &Path) {
    let out = Command::new(env!("CARGO"))
        .args(["build", "--offline", "--quiet"])
        .current_dir(checkout)
        .env("CARGO_HOME", cargo_home)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .output()
        .expect("Cargo runs");
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn what_the_real_cargo_builds_is_recognised_and_built_again() {
    let work = Work::new();
    let crate_folder = work.checkout.clone();
    let cargo_home = work.scene.dir.path().join("cargo");
    fs::remove_dir_all(crate_folder.join("target")).expect("gone");
    let manifest =
        "[package]\nname = \"site\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n";
    write(&crate_folder.join("Cargo.toml"), manifest);
    write(&crate_folder.join("src/lib.rs"), "pub fn one() -> u8 { 1 }");
    write(
        &crate_folder.join("src/main.rs"),
        "fn main() { println!(\"{}\", site::one()); }",
    );
    cargo_build(&crate_folder, &cargo_home);
    assert!(work.has("target/debug/site"));
    work.look(Pace::On, work.after(60));
    assert!(!work.has("target/debug"));
    cargo_build(&crate_folder, &cargo_home);
    assert!(work.has("target/debug/site"));
}

#[test]
fn a_link_inside_a_build_leads_nowhere() {
    let work = Work::new();
    let person = work.scene.dir.path().join("person");
    write(&person.join("fingerprint/work.txt"), "mine");
    let unit = work
        .checkout
        .join("target/debug/build/site-0123456789abcdef");
    fs::create_dir(&unit).expect("a folder");
    std::os::unix::fs::symlink(&person, unit.join("side")).expect("a link");
    work.look(Pace::On, work.after(60));
    assert!(person.join("fingerprint/work.txt").exists());
    assert!(!work.has("target/debug"));
}

#[test]
fn an_awake_worker_without_new_work_keeps_its_build_output() {
    let work = Work::new();
    work.change(|task| {
        task["status"]["sessionState"] = json!("Idle");
        task["status"]["agentState"] = json!("idle");
    });
    work.look(Pace::On, work.after(60 * 24));
    assert!(work.has("target/debug/site"));
    work.change(|task| task["status"]["sessionState"] = json!("Paused"));
    work.look(Pace::On, work.after(60 * 24));
    assert!(!work.has("target/debug"));
}

impl Work {
    fn all_saved() -> Self {
        let work = Self::new();
        let remote = work.scene.dir.path().join("remote.git");
        let remote = remote.to_str().expect("a path");
        fs::remove_dir_all(work.checkout.join("target/doc")).expect("removed");
        git(&work.checkout, &["init", "-q", "--bare", remote]);
        git(&work.checkout, &["remote", "add", "origin", remote]);
        git(&work.checkout, &["push", "-q", "origin", "HEAD:work"]);
        let source = work.source();
        let source = source.to_str().expect("a path");
        git(
            &work.checkout,
            &["init", "-q", "--separate-git-dir", source],
        );
        work
    }

    fn source(&self) -> PathBuf {
        self.scene.dir.path().join("source.git")
    }

    fn told(&self) -> String {
        let cleaner = cleaner(Arc::clone(&self.scene.client), Pace::Off);
        let report = cleaner.report().expect("a report");
        let line = report.lines().find(|line| line.starts_with("docs: "));
        line.expect("the finished worker").to_owned()
    }

    fn leave_commits(&self, count: usize) -> String {
        git(&self.checkout, &["checkout", "-q", "--detach"]);
        for _ in 0..count {
            let more = ["commit", "-q", "--allow-empty", "-m", "Aside"];
            git(&self.checkout, &more);
        }
        let left = self.head();
        git(&self.checkout, &["checkout", "-q", "-"]);
        left
    }

    fn head(&self) -> String {
        git(&self.checkout, &["rev-parse", "HEAD"])
    }

    fn fleet_that_follows(&self, state: &str, head: &str) -> Arc<Client> {
        let change = json!([{"spec": {"url": CHANGE},
            "status": {"state": {"value": state}, "head": {"id": head}}}]);
        let script = self.scene.dir.path().join(format!("fleet-{state}.sh"));
        let real = support::fleet_bin();
        let real = real.to_str().expect("a path");
        write(
            &script,
            &format!(
                "#!/bin/sh\ncase \"$*\" in *'list changerequest'*) echo '{change}'; exit 0;; esac\nexec '{real}' \"$@\"\n"
            ),
        );
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("a program");
        let client = Client::new(self.scene.client.config(), Some(script.into()));
        Arc::new(client.expect("a client"))
    }
}

const CHANGE: &str = "https://example.invalid/site/pull/1";
const NOTHING_FOUND: &str = "Nothing found that would be lost with it";

#[test]
fn a_finished_worker_whose_work_is_all_saved_holds_nothing() {
    let work = Work::all_saved();
    let told = work.told();
    assert!(told.contains(NOTHING_FOUND), "{told}");
    assert!(work.has("target/debug"), "the check removes nothing");
}

fn each_is_named(cases: &[(&str, Change)]) {
    for (loss, change) in cases {
        let work = Work::all_saved();
        change(&work);
        let told = work.told();
        assert!(told.contains(loss), "{loss}: {told}");
        assert!(!told.contains(NOTHING_FOUND), "{loss}: {told}");
    }
}

#[test]
fn what_would_be_lost_with_a_finished_worker_is_named() {
    each_is_named(&[
        ("not committed: notes 1.txt", |work| {
            write(&work.checkout.join("notes 1.txt"), "mine");
        }),
        ("not committed: Cargo.toml", |work| {
            write(&work.checkout.join("Cargo.toml"), "[workspace]\n# mine\n");
        }),
        ("not committed: .gitignore", |work| {
            git(&work.checkout, &["rm", "-q", "--cached", ".gitignore"]);
        }),
        ("commits on no remote: 1", |work| {
            git(
                &work.checkout,
                &["commit", "-q", "--allow-empty", "-m", "More"],
            );
        }),
        ("commits no branch holds: 2", |work| {
            work.leave_commits(2);
        }),
        ("commits no branch holds: 1", |work| {
            let left = work.leave_commits(1);
            let aside = work.scene.dir.path().join("aside");
            let aside = aside.to_str().expect("a path");
            let args = ["worktree", "add", "-q", "--detach", aside, &left];
            git(&work.checkout, &args);
        }),
        (
            "a repository of its own, whose branches go with it",
            |work| {
                let own = work.checkout.join(".git");
                fs::remove_file(&own).expect("removed");
                fs::rename(work.source(), &own).expect("moved");
            },
        ),
        ("a checkout cannot be read", |work| {
            fs::remove_file(work.source().join("logs/HEAD")).expect("removed");
        }),
        ("a checkout cannot be read", |work| {
            let args = ["reflog", "expire", "--expire=now", "--all"];
            git(&work.checkout, &args);
        }),
        (
            "ignored by git and not proven to be a build: vendor",
            |work| {
                write(&work.checkout.join("vendor/film.mp4"), "mine");
            },
        ),
        (
            "ignored by git and not proven to be a build: target/doc",
            |work| write(&work.checkout.join("target/doc/logo.svg"), "mine"),
        ),
        (
            "ignored by git and not proven to be a build: target/debug",
            |work| write(&work.checkout.join("target/debug/site.log"), "mine"),
        ),
        ("a checkout cannot be read", |work| {
            fs::remove_file(work.source().join("HEAD")).expect("removed");
        }),
        ("a checkout cannot be read", |work| {
            dirs(work, &[work.checkout.clone(), "/nowhere/site".into()]);
        }),
    ]);
}

#[test]
fn what_else_holds_a_finished_worker_is_named() {
    each_is_named(&[
        ("files that are in no repository", |work| {
            work.change(|task| {
                task["spec"]["workspace"] = json!([]);
                let status = task["status"].as_object_mut().expect("a status");
                status.remove("workspace");
            });
            let folder = work.scene.client.scratch_workspace("docs");
            write(&folder.join("report.md"), "mine");
        }),
        ("VEGA does not know where it worked", |work| {
            work.change(|task| {
                task["spec"]["workspace"] = json!([]);
                task["status"]["workspace"]["dirs"] = json!(["/no/such/folder"]);
            });
        }),
        ("files beside its checkout", |work| {
            write(&work.checkout.with_file_name("notes.md"), "mine");
        }),
        ("files whose changes git was told not to show", |work| {
            let args = ["update-index", "--assume-unchanged", "Cargo.toml"];
            git(&work.checkout, &args);
        }),
        ("files whose changes git was told not to show", |work| {
            let args = ["update-index", "--skip-worktree", "Cargo.toml"];
            git(&work.checkout, &args);
        }),
        ("a submodule", |work| {
            let entry = format!("160000,{},library", work.head());
            let args = ["update-index", "--add", "--cacheinfo", &entry];
            git(&work.checkout, &args);
        }),
        ("it ran on another computer", |work| {
            work.change(|task| task["status"]["workspace"]["host"] = json!("elsewhere"));
        }),
        ("Not safe to remove: Fleet keeps it awake", |work| {
            work.change(|task| task["spec"]["keepAlive"] = json!(true));
        }),
        ("Not safe to remove: it has an open question", |work| {
            let fact = json!({"kind": "Question", "id": "q", "text": "Which one?"});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("Not safe to remove: a message waits for it", |work| {
            let client = &work.scene.client;
            client.send("docs", &[], "One more thing.").expect("sent");
        }),
        ("Not safe to remove: its agent still works", |work| {
            work.change(|task| {
                task["status"]["sessionState"] = json!("Running");
                task["status"]["agentState"] = json!("working");
            });
        }),
        ("a change it opened cannot be read", |work| {
            let fact = json!({"kind": "ChangeRequest", "id": "c", "url": CHANGE});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("docs-helper still works for it", |work| {
            let tasks = work.scene.client.tasks().expect("Tasks");
            let docs = tasks.iter().find(|task| task.name() == "docs");
            let uid = &docs.expect("docs").metadata.uid;
            let helper = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
                "metadata": {"name": "docs-helper",
                    "labels": {"gateway.fleet.dev/parent": "docs",
                        "gateway.fleet.dev/parent-uid": uid}},
                "spec": {"harness": "claude", "brief": "Help.", "workspace": [],
                    "dispatch": false}});
            work.scene.client.apply(&helper).expect("a helper");
        }),
    ]);
}

const ENTERED: &str = "review/saved.json";

impl Work {
    fn with_an_interface(live: &Value) -> Self {
        let work = Self::all_saved();
        let fact = json!({"kind": "Artifact", "id": "review", "title": "Review", "revision": 1,
            "renders": [{"renderer": "live", "url": "http://127.0.0.1:18744/"}], "live": live});
        work.change(|task| task["status"]["declared"] = json!([fact]));
        work
    }

    fn docs(&self) -> Task {
        let tasks = self.scene.client.tasks().expect("Tasks");
        let docs = tasks.into_iter().find(|task| task.name() == "docs");
        docs.expect("docs")
    }
}

#[test]
fn an_interface_holds_its_worker_until_you_are_done_and_what_you_entered_does_after() {
    let work = Work::with_an_interface(&json!({"saved": [ENTERED]}));
    write(&work.checkout.join(ENTERED), "mine");
    git(&work.checkout, &["add", "-A"]);
    git(&work.checkout, &["commit", "-q", "-m", "Entries"]);
    git(&work.checkout, &["push", "-q", "origin", "HEAD:work"]);
    let in_use = "you may still use its interface";
    let entered = format!("what you entered in review: {ENTERED}");
    let told = work.told();
    assert!(told.contains(in_use) && told.contains(&entered), "{told}");
    let store = pages(&work.scene.client);
    store.finish(&work.docs(), "review", 1).expect("kept");
    let told = work.told();
    assert!(!told.contains(in_use), "{told}");
    assert!(told.contains(&entered), "{told}");
}

#[test]
fn what_you_entered_is_in_doubt_when_vega_cannot_find_it() {
    let cannot_be_read = format!("what you entered in review cannot be read: {ENTERED}");
    let named = json!({"saved": [ENTERED]});
    let unsaid = "review does not say which files";
    let cases: [(Value, &str, Change); 10] = [
        (json!({}), unsaid, |_| {}),
        (json!({}), unsaid, |work| {
            work.change(|task| {
                let facts = &mut task["status"]["declared"];
                facts[0]["renders"][0]["url"] = json!("http://192.0.2.7:3000/");
            });
        }),
        (json!({}), unsaid, |work| {
            work.change(|task| {
                let facts = task["status"]["declared"].as_array_mut().expect("facts");
                for (id, revision) in [("review", 2), ("plan", 1)] {
                    facts.push(json!({"kind": "Artifact", "id": id, "title": id,
                        "revision": revision}));
                }
            });
        }),
        (
            json!({"savd": []}),
            "what review declares cannot be read",
            |_| {},
        ),
        (
            json!({"saved": ["a", "b", "c", "d"]}),
            "cannot be read: a, b, c and 1 more",
            |_| {},
        ),
        (
            json!({"saved": ["a\u{1b}[2J"]}),
            "cannot be read: a",
            |_| {},
        ),
        (
            named.clone(),
            "what you entered in review: review/saved.json",
            |work| {
                write(&work.checkout.join(ENTERED), "mine");
                work.change(|task| {
                    task["status"]["workspace"]["host"] = json!("runtime-mux/local");
                });
            },
        ),
        (named.clone(), &cannot_be_read, |_| {}),
        (named.clone(), &cannot_be_read, |work| {
            fs::create_dir_all(work.checkout.join(ENTERED)).expect("a folder");
        }),
        (named, &cannot_be_read, |work| {
            let away = work.scene.dir.path().join("away.json");
            write(&away, "mine");
            let link = work.checkout.join(ENTERED);
            fs::create_dir_all(link.parent().expect("a folder")).expect("folders");
            std::os::unix::fs::symlink(&away, link).expect("a link");
        }),
    ];
    for (live, doubt, change) in cases {
        let work = Work::with_an_interface(&live);
        change(&work);
        let store = pages(&work.scene.client);
        store.finish(&work.docs(), "review", 1).expect("kept");
        let told = work.told();
        assert!(told.contains(doubt), "{live} {doubt}: {told}");
        assert!(!told.contains('\u{1b}'), "{told}");
    }
}

#[test]
fn a_commit_left_aside_is_saved_once_a_branch_or_a_merged_change_has_it() {
    let work = Work::all_saved();
    let first = work.leave_commits(1);
    assert!(work.told().contains("commits no branch holds: 1"));
    git(&work.checkout, &["branch", "kept", &first]);
    let told = work.told();
    assert!(told.contains(NOTHING_FOUND), "{told}");
    git(&work.checkout, &["branch", "-q", "-D", "kept"]);
    git(&work.checkout, &["checkout", "-q", &first]);
    let on_top = ["commit", "-q", "--allow-empty", "-m", "On top"];
    git(&work.checkout, &on_top);
    let last = work.head();
    git(&work.checkout, &["checkout", "-q", "-"]);
    assert!(work.told().contains("commits no branch holds: 2"));
    let fact = json!({"kind": "ChangeRequest", "id": "c", "url": CHANGE});
    work.change(|task| task["status"]["declared"] = json!([fact]));
    let merged = cleaner(work.fleet_that_follows("merged", &last), Pace::Off).report();
    let merged = merged.expect("a report");
    assert!(merged.contains(NOTHING_FOUND), "{merged}");
}

#[test]
fn a_commit_that_was_written_again_on_its_branch_is_not_left_aside() {
    let work = Work::all_saved();
    let again = ["commit", "-q", "--amend", "--allow-empty", "-m", "Again"];
    git(&work.checkout, &again);
    git(&work.checkout, &["checkout", "-q", "-b", "other"]);
    git(&work.checkout, &["checkout", "-q", "-"]);
    git(&work.checkout, &again);
    git(&work.checkout, &["branch", "-q", "-D", "other"]);
    git(&work.checkout, &["reset", "-q", "--hard", "origin/work"]);
    let told = work.told();
    assert!(told.contains(NOTHING_FOUND), "{told}");
}

#[test]
fn a_folder_that_cannot_be_opened_is_not_taken_for_an_empty_one() {
    let work = Work::all_saved();
    let folder = work.checkout.join("private");
    fs::create_dir(&folder).expect("a folder");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).expect("closed");
    let told = work.told();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("open");
    assert!(told.contains("a checkout cannot be read"), "{told}");
}

#[test]
fn work_that_waits_for_a_finished_worker_is_named() {
    let work = Work::all_saved();
    let next = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
        "metadata": {"name": "docs-next", "labels": {"vega.fleet.dev/after": "docs"}},
        "spec": {"harness": "claude", "brief": "Go on.", "workspace": [], "dispatch": false}});
    work.scene.client.apply(&next).expect("a Task that waits");
    let told = work.told();
    assert!(told.contains("docs-next comes after it"), "{told}");
}

#[test]
fn commits_of_a_squashed_change_are_saved_only_when_exactly_they_were_merged() {
    let work = Work::all_saved();
    let before = work.head();
    git(
        &work.checkout,
        &["commit", "-q", "--allow-empty", "-m", "More"],
    );
    let fact = json!({"kind": "ChangeRequest", "id": "c", "url": CHANGE});
    work.change(|task| task["status"]["declared"] = json!([fact]));
    let told = |state: &str, head: &str| {
        let client = work.fleet_that_follows(state, head);
        let report = cleaner(client, Pace::Off).report();
        report.expect("a report")
    };
    let merged = told("merged", &work.head());
    assert!(merged.contains(NOTHING_FOUND), "{merged}");
    let older = told("merged", &before);
    assert!(older.contains("commits on no remote: 1"), "{older}");
    let closed = told("closed", &work.head());
    assert!(closed.contains("commits on no remote: 1"), "{closed}");
    let open = told("open", &work.head());
    assert!(open.contains("its change is open"), "{open}");
}

const DAY: u64 = 24 * 60;

impl Work {
    fn home(&self) -> PathBuf {
        self.scene.dir.path().join("home")
    }

    fn fleet_where(&self, cases: &str) -> Arc<Client> {
        let holder = self.a_manager_starts();
        let version = json!({"version": "9.1.0",
            "manager": {"held": true, "version": "9.1.0", "holder": holder}});
        let real = support::fleet_bin();
        let real = real.to_str().expect("a path");
        let config = self.scene.client.config().display().to_string();
        let cases = cases.replace("FLEET", &format!("'{real}' --config '{config}'"));
        let script = self.scene.dir.path().join("fleet-that-removes.sh");
        let deletes = self.deletes();
        write(
            &script,
            &format!(
                "#!/bin/sh\ncase \"$*\" in *'delete task'*) echo \"$*\" >> '{}';; esac\n\
                 case \"$*\" in {cases}\n*'version --json'*) echo '{version}'; exit 0;; esac\n\
                 exec '{real}' \"$@\"\n",
                deletes.display()
            ),
        );
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("a program");
        let client = Client::new(self.scene.client.config(), Some(script.into()));
        Arc::new(client.expect("a client"))
    }

    fn a_manager_starts(&self) -> String {
        thread::sleep(Duration::from_millis(100));
        let manager = Command::new("sleep").arg("600").spawn().expect("a manager");
        let holder = format!("fleet-up-{}@here", manager.id());
        self.managers.borrow_mut().push(manager);
        holder
    }

    fn at_the_second_look(&self, happens: &str) -> String {
        let looks = self.scene.dir.path().join("looks");
        let looks = looks.display();
        format!(
            "*'list changerequest'*) echo x >> '{looks}'; \
             if [ $(wc -l < '{looks}') = 2 ]; then {happens}; fi >/dev/null;;"
        )
    }

    fn a_task_as_a_file(&self, name: &str, more: Value) -> String {
        let mut task = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": name},
            "spec": {"harness": "claude", "brief": "Go.", "workspace": [], "dispatch": false}});
        for (pointer, value) in more.as_object().expect("fields") {
            let (parent, field) = pointer.rsplit_once('/').expect("a field");
            task.pointer_mut(parent).expect("a parent")[field] = value.clone();
        }
        let file = self.scene.dir.path().join(format!("{name}.json"));
        write(&file, &task.to_string());
        file.display().to_string()
    }

    fn a_child_as_a_file(&self) -> String {
        let uid = self.docs().metadata.uid;
        let labels =
            json!({"gateway.fleet.dev/parent": "docs", "gateway.fleet.dev/parent-uid": uid});
        self.a_task_as_a_file("child", json!({"/metadata/labels": labels}))
    }

    fn a_neighbour_as_a_file(&self) -> String {
        let folder = format!("file://{}", self.checkout.display());
        self.a_task_as_a_file("neighbour", json!({"/spec/workspace": [folder]}))
    }

    fn deletes(&self) -> PathBuf {
        self.scene.dir.path().join("deletes")
    }

    fn tries(&self) -> usize {
        let asked = fs::read_to_string(self.deletes()).unwrap_or_default();
        assert!(
            asked.lines().all(|one| one.contains("--if-unchanged")),
            "{asked}"
        );
        asked.lines().count()
    }

    fn remover(&self, cases: &str) -> Cleaner {
        let home = self.home();
        fs::create_dir_all(&home).expect("a home");
        let cleaner = cleaner(self.fleet_where(cases), Pacing::KeptIn(home));
        cleaner.with_disk(|_| false)
    }

    fn week_later(&self, cases: &str) -> (Cleaner, u64) {
        let cleaner = self.remover(cases);
        let start = self.after(0);
        cleaner.pass(start).expect("the clock starts");
        assert_eq!(vega::home::removes_since(&self.home()), Some(start));
        (cleaner, start + 7 * DAY * MINUTE)
    }

    fn is_there(&self) -> bool {
        self.scene.client.reconcile().expect("reconciled");
        let tasks = self.scene.client.tasks().expect("Tasks");
        tasks.iter().any(|task| task.name() == "docs")
    }

    fn noted(&self) -> Vec<String> {
        vega::clean::noted_removals(&self.scene.client).expect("the notes")
    }
}

#[test]
fn a_finished_worker_goes_after_seven_days_and_fleet_keeps_its_record() {
    let work = Work::all_saved();
    let uid = work.docs().metadata.uid;
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due - 1).expect("a pass");
    assert_eq!(work.tries(), 0);
    assert!(work.is_there());
    cleaner.pass(due).expect("a pass");
    assert!(!work.is_there());
    assert_eq!(work.noted(), std::slice::from_ref(&uid));
    let kept = work.scene.client.archived_task(&uid).expect("the archive");
    assert!(kept.is_some_and(|task| task.outcome() == Some("shipped")));
    let told = cleaned(&work.scene.client).expect("the list");
    let told = told.last().expect("the removal");
    assert_eq!(
        (told.task.as_str(), told.what.as_str()),
        ("docs", "removed, with its checkout")
    );
}

#[test]
fn the_pace_slows_the_removal_down_stops_it_and_starts_its_clock_again() {
    let work = Work::all_saved();
    let home = vega::home::Home::open(&work.home()).expect("a home");
    let (cleaner, due) = work.week_later("");
    home.keep_pace(Pace::Slower).expect("kept");
    cleaner.pass(due + 22 * DAY * MINUTE).expect("a pass");
    home.keep_pace(Pace::Off).expect("kept");
    cleaner.pass(due + 90 * DAY * MINUTE).expect("a pass");
    home.keep_pace(Pace::On).expect("kept");
    let again = due + 91 * DAY * MINUTE;
    cleaner.pass(again).expect("the clock starts again");
    cleaner.pass(again + 7 * DAY * MINUTE - 1).expect("a pass");
    assert_eq!(work.tries(), 0);
    cleaner.pass(again + 7 * DAY * MINUTE).expect("a pass");
    assert!(!work.is_there());
}

#[test]
fn a_fleet_that_cannot_remove_safely_or_keeps_no_archive_gets_no_delete() {
    let old = "*'delete --help'*) echo 'Usage: fleet delete KIND NAME'; exit 0;;";
    let other = "*'version --json'*) echo '{\"version\":\"9.1.0\",\"manager\":{\"held\":true,\"version\":\"9.0.0\"}}'; exit 0;;";
    for (cases, archive, why) in [
        (old, "", "the Fleet that runs cannot do it safely"),
        (other, "", "the Fleet that runs cannot do it safely"),
        ("", "[archive]\nenabled = false\n", "Fleet's archive is off"),
    ] {
        let work = Work::all_saved();
        let config = work.scene.client.config();
        let text = fs::read_to_string(config).expect("the config");
        fs::write(config, format!("{text}{archive}")).expect("written");
        let cleaner = work.remover(cases);
        cleaner.pass(work.after(0)).expect("a pass");
        assert_eq!(vega::home::removes_since(&work.home()), None, "{why}");
        vega::home::start_removals(&work.home(), work.after(0)).expect("a clock");
        cleaner.pass(work.after(90 * DAY)).expect("a pass");
        assert_eq!(work.tries(), 0, "{why}");
        assert!(work.is_there(), "{why}");
        assert!(cleaner.report().expect("a report").contains(why), "{why}");
    }
}

type Change = fn(&Work);

fn nothing_goes_after(cases: &[(&str, Change)]) {
    for (what, change) in cases {
        let work = Work::all_saved();
        let (cleaner, due) = work.week_later("");
        change(&work);
        cleaner.pass(due + DAY * MINUTE).expect("a pass");
        assert_eq!(work.tries(), 0, "{what}");
        assert!(work.is_there(), "{what}");
        assert!(work.noted().is_empty(), "{what}");
    }
}

#[test]
fn what_would_be_lost_stops_the_removal() {
    nothing_goes_after(&[
        ("a file that is not committed", |work| {
            write(&work.checkout.join("notes.txt"), "mine");
        }),
        ("an ignored file that no build made", |work| {
            write(&work.checkout.join("vendor/film.mp4"), "mine");
        }),
        ("a commit on no branch", |work| {
            work.leave_commits(1);
        }),
        ("a document without a copy", |work| {
            let fact = json!({"kind": "Artifact", "id": "page", "title": "Page", "revision": 1,
                "source": {"path": "gone.html", "media": "text/html"}});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("a document whose declaration cannot be read", |work| {
            let fact = json!({"kind": "Artifact", "id": "page", "title": "Page", "revision": 1,
                "source": "page.html"});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("another Task in its checkout", |work| {
            work.scene
                .fleet(&["apply", "-f", &work.a_neighbour_as_a_file()]);
        }),
        ("a file in its own folder beside the checkout", |work| {
            let folder = work.scene.client.scratch_workspace("docs");
            write(&folder.join("report.md"), "mine");
        }),
    ]);
}

#[test]
fn a_worker_whose_checkout_another_task_uses_says_so() {
    let work = Work::all_saved();
    work.scene
        .fleet(&["apply", "-f", &work.a_neighbour_as_a_file()]);
    let told = work.told();
    assert!(told.contains("another Task uses its checkout"), "{told}");
}

#[test]
fn what_still_waits_stops_the_removal() {
    nothing_goes_after(&[
        ("an open question", |work| {
            let fact = json!({"kind": "Question", "id": "gate-1", "text": "Which one?"});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("a change that cannot be read", |work| {
            let fact = json!({"kind": "ChangeRequest", "id": "c", "url": CHANGE});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("a worker that got stuck", |work| {
            work.change(|task| task["status"]["result"]["outcome"] = json!("stuck"));
        }),
        ("a child at work", |work| {
            let uid = work.docs().metadata.uid;
            let child = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
                "metadata": {"name": "child", "labels": {"gateway.fleet.dev/parent": "docs",
                    "gateway.fleet.dev/parent-uid": uid}},
                "spec": {"harness": "claude", "brief": "Go.", "workspace": [], "dispatch": false}});
            work.scene.client.apply(&child).expect("a child");
        }),
        ("a child that finished", |work| {
            work.scene
                .fleet(&["apply", "-f", &work.a_child_as_a_file()]);
            let mut result = Value::Null;
            work.change(|task| result = task["status"]["result"].clone());
            work.change_of("child", |task| task["status"]["result"] = result);
        }),
        ("a comment that waits for its answer", |work| {
            work.change(|task| task["status"]["threads"] = json!({"t-1": {"artifact": "page", "revision": 1, "state": "open",
                "messages": []}}));
        }),
        ("a problem it found that nobody opened", |work| {
            let fact = json!({"kind": "Finding", "id": "f-1", "title": "The link is dead"});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("a message that waits", |work| {
            work.scene.client.send("docs", &[], "More.").expect("sent");
        }),
    ]);
}

#[test]
fn an_open_change_stops_the_removal_and_a_merged_one_does_not() {
    for (state, stays) in [("open", true), ("merged", false)] {
        let work = Work::all_saved();
        let fact = json!({"kind": "ChangeRequest", "id": "c", "url": CHANGE});
        work.change(|task| task["status"]["declared"] = json!([fact]));
        let change = json!([{"spec": {"url": CHANGE},
            "status": {"state": {"value": state}, "head": {"id": work.head()}}}]);
        let cases = format!("*'list changerequest'*) echo '{change}'; exit 0;;");
        let (cleaner, due) = work.week_later(&cases);
        cleaner.pass(due).expect("a pass");
        assert_eq!(work.is_there(), stays, "{state}");
    }
}

#[test]
fn a_message_right_before_the_delete_keeps_the_worker_and_takes_the_note_back() {
    let work = Work::all_saved();
    let (cleaner, due) =
        work.week_later("*'delete task'*) FLEET send docs 'One more thing.' >/dev/null;;");
    let refused = cleaner.pass(due).expect_err("Fleet refuses");
    assert!(refused.to_string().contains("changed since"), "{refused}");
    assert_eq!(work.tries(), 1);
    assert!(work.is_there());
    assert!(work.noted().is_empty(), "no note of a worker that stays");
}

#[test]
fn a_delete_that_fails_is_read_again_and_never_taken_for_done_or_undone() {
    let work = Work::all_saved();
    let (cleaner, due) = work.week_later("*'delete task'*) echo 'disk full' >&2; exit 1;;");
    cleaner.pass(due).expect_err("it failed");
    assert!(work.is_there());
    assert!(work.noted().is_empty());
    cleaner.pass(due + MINUTE).expect("a pass");
    assert_eq!(work.tries(), 1, "not every minute");
    cleaner
        .pass(due + 60 * MINUTE)
        .expect_err("it failed again");
    assert_eq!(work.tries(), 2);

    let work = Work::all_saved();
    let uid = work.docs().metadata.uid;
    let marked = "*'delete task'*) shift 2; FLEET \"$@\"; echo 'broken pipe' >&2; exit 1;;";
    let (cleaner, due) = work.week_later(marked);
    cleaner.pass(due).expect_err("it says it failed");
    assert_eq!(work.noted(), [uid], "Fleet had marked it");
    assert!(!work.is_there());
}

#[test]
fn a_note_of_a_removal_that_a_crash_cut_short_is_taken_back() {
    let work = Work::all_saved();
    let uid = work.docs().metadata.uid;
    let board = json!({"apiVersion": "fleet/v1alpha1", "kind": "Board",
        "metadata": {"name": "vega-cleaned"}, "spec": {"retention": {"maxAgeSeconds": 3600}}});
    work.scene.client.apply(&board).expect("a Board");
    let note = json!({"task": "docs", "what": "removed", "uid": uid});
    let key = format!("removed/{uid}/1");
    work.scene
        .client
        .publish("vega-cleaned", &key, "docs", &note)
        .expect("a note");
    assert_eq!(work.noted(), std::slice::from_ref(&uid));
    let (cleaner, due) = work.week_later("");
    assert!(work.noted().is_empty());
    cleaner.pass(due).expect("a pass");
    assert!(!work.is_there());
    assert_eq!(work.noted(), [uid], "a later removal counts again");
}

#[test]
fn a_folder_that_a_person_gave_is_never_deleted() {
    let work = Work::all_saved();
    let mine = work.scene.dir.path().join("mine");
    write(&mine.join("notes.txt"), "mine");
    work.change(|task| {
        task["spec"]["workspace"] = json!([format!("file://{}", mine.display())]);
        task["status"]["workspace"] = json!({"key": "key", "host": "local", "dirs": [mine]});
    });
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    assert!(!work.is_there());
    assert!(mine.join("notes.txt").exists());
    assert!(work.has(".git"), "nor what lies beside it");
}

#[test]
fn a_worker_that_never_had_a_folder_goes_too() {
    let work = Work::all_saved();
    work.change(|task| {
        task["spec"]["workspace"] = json!([]);
        let status = task["status"].as_object_mut().expect("a status");
        status.remove("workspace");
    });
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    assert!(!work.is_there());
}

#[test]
fn what_changes_during_the_last_look_stops_the_removal() {
    type Happens = fn(&Work) -> String;
    let cases: [(&str, Happens); 5] = [
        ("the Task itself", |_| {
            "FLEET label task docs seen=yes".to_owned()
        }),
        ("a new child", |work| {
            format!("FLEET apply -f '{}'", work.a_child_as_a_file())
        }),
        ("a Task in its checkout", |work| {
            format!("FLEET apply -f '{}'", work.a_neighbour_as_a_file())
        }),
        ("cleaning is turned off", |work| {
            format!("echo off > '{}'", work.home().join("cleaning").display())
        }),
        ("the clock starts again", |work| {
            format!("rm '{}'", work.home().join("removes-since").display())
        }),
    ];
    for (what, happens) in cases {
        let work = Work::all_saved();
        let happens = work.at_the_second_look(&happens(&work));
        let (cleaner, due) = work.week_later(&happens);
        cleaner.pass(due).expect("a pass");
        let looks = fs::read_to_string(work.scene.dir.path().join("looks"));
        assert_eq!(looks.expect("looks").lines().count(), 2, "{what}");
        assert_eq!(work.tries(), 0, "{what}");
        assert!(work.is_there(), "{what}");
        assert!(work.noted().is_empty(), "{what}");
    }
}

#[test]
fn a_file_written_after_the_first_look_stops_the_removal() {
    let work = Work::all_saved();
    let file = work.checkout.join("notes.txt");
    let (cleaner, due) = work.week_later(&format!(
        "*'event publish'*removed/*) echo mine > '{}';;",
        file.display()
    ));
    cleaner.pass(due).expect("a pass");
    assert!(file.exists(), "it was written in between");
    assert_eq!(work.tries(), 0);
    assert!(work.is_there());
    assert!(work.noted().is_empty());
}

#[test]
fn a_program_of_a_person_in_the_checkout_stops_the_removal() {
    let work = Work::all_saved();
    fs::remove_dir_all(work.checkout.join("target")).expect("no build is left");
    let (cleaner, due) = work.week_later("");
    let mut shell = Command::new("sleep");
    let shell = shell.arg("300").current_dir(&work.checkout);
    let mut shell = shell.env_remove("FLEET_TASK_UID").spawn().expect("a shell");
    let passed = cleaner.pass(due);
    let said = cleaner.report();
    shell.kill().expect("it ends");
    shell.wait().expect("it ended");
    passed.expect("a pass");
    assert_eq!(work.tries(), 0);
    assert!(
        said.expect("a report")
            .contains("a program uses its checkout: sleep (")
    );
    cleaner.pass(due + 60 * MINUTE).expect("a pass");
    assert!(!work.is_there());
}

#[test]
fn settings_that_fleet_has_not_read_yet_stop_the_removal() {
    type Change = fn(&Path);
    let cases: [(&str, Change); 3] = [
        ("written again", |config| {
            let text = fs::read(config).expect("the config");
            fs::write(config, text).expect("written");
        }),
        ("an older file put back", |config| {
            let older = config.with_extension("older");
            fs::rename(older, config).expect("moved");
        }),
        ("a link to an older file", |config| {
            fs::remove_file(config).expect("removed");
            let older = config.with_extension("older");
            std::os::unix::fs::symlink(older, config).expect("a link");
        }),
    ];
    for (what, change) in cases {
        let work = Work::all_saved();
        let config = work.scene.client.config();
        fs::copy(config, config.with_extension("older")).expect("an older file");
        let (cleaner, due) = work.week_later("");
        let said = cleaner.report().expect("a report");
        assert!(!said.contains("VEGA removes no worker"), "{what}: {said}");
        change(config);
        cleaner.pass(due).expect("a pass");
        assert_eq!(work.tries(), 0, "{what}");
        let said = cleaner.report().expect("a report");
        assert!(
            said.contains("Fleet's settings changed after it started"),
            "{what}: {said}"
        );
    }
}

#[test]
fn an_older_file_put_behind_the_link_to_the_settings_stops_the_removal() {
    let work = Work::all_saved();
    let config = work.scene.client.config();
    let (real, older) = (
        config.with_extension("real"),
        config.with_extension("older"),
    );
    fs::copy(config, &older).expect("an older file");
    fs::rename(config, &real).expect("moved");
    std::os::unix::fs::symlink(&real, config).expect("a link");
    let (cleaner, due) = work.week_later("");
    let said = cleaner.report().expect("a report");
    assert!(!said.contains("VEGA removes no worker"), "{said}");
    fs::rename(older, real).expect("moved");
    cleaner.pass(due).expect("a pass");
    assert_eq!(work.tries(), 0);
}

#[test]
fn a_problem_that_a_helper_found_does_not_keep_it_for_ever() {
    let work = Work::all_saved();
    let uid = work.docs().metadata.uid;
    let lead = work.a_task_as_a_file("lead", json!({"/spec/workspace": []}));
    work.scene.fleet(&["apply", "-f", &lead]);
    let fact = json!({"kind": "Finding", "id": "f-1", "title": "The link is dead"});
    let vega = work.docs().metadata.labels["gateway.fleet.dev/parent-uid"].clone();
    let result = json!({"generation": 1, "outcome": "shipped", "summary": "Done."});
    work.change_of("lead", |task| {
        task["metadata"]["labels"] =
            json!({"gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": vega});
        task["status"]["result"] = result;
    });
    let tasks = work.scene.client.tasks().expect("Tasks");
    let lead = tasks
        .iter()
        .find(|task| task.name() == "lead")
        .expect("lead");
    let lead = lead.metadata.uid.clone();
    work.change(|task| {
        task["status"]["declared"] = json!([fact]);
        task["metadata"]["labels"] =
            json!({"gateway.fleet.dev/parent": "lead", "gateway.fleet.dev/parent-uid": lead});
    });
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    assert!(!work.is_there());
    assert_eq!(work.noted(), [uid]);
}

#[test]
fn the_archive_of_the_manager_counts_too() {
    let work = Work::all_saved();
    let other = work.scene.dir.path().join("other.toml");
    write(&other, "version = 1\n[archive]\nenabled = false\n");
    let holder = format!("fleet-up-{}@here", std::process::id());
    let version = json!({"version": "9.1.0", "manager": {"held": true, "version": "9.1.0",
        "holder": holder, "config": other}});
    let cleaner = work.remover(&format!("*'version --json'*) echo '{version}'; exit 0;;"));
    vega::home::start_removals(&work.home(), work.after(0)).expect("a clock");
    cleaner.pass(work.after(90 * DAY)).expect("a pass");
    assert_eq!(work.tries(), 0);
    let said = cleaner.report().expect("a report");
    assert!(said.contains("Fleet's archive is off"), "{said}");
}

#[test]
fn a_pace_that_cannot_be_read_removes_nothing() {
    for kept in ["", "of", "off"] {
        let work = Work::all_saved();
        let (cleaner, due) = work.week_later("");
        let pace = work.home().join("cleaning");
        write(&pace, kept);
        let mode = if kept == "off" { 0o000 } else { 0o600 };
        fs::set_permissions(&pace, fs::Permissions::from_mode(mode)).expect("a mode");
        cleaner.pass(due).expect("a pass");
        assert_eq!(work.tries(), 0, "{kept:?}");
    }
}

#[test]
fn off_during_the_first_pass_leaves_no_old_clock() {
    let work = Work::all_saved();
    let pace = work.home().join("cleaning");
    let cases = format!(
        "*'delete --help'*) [ -e '{0}' ] || echo off > '{0}';;",
        pace.display()
    );
    let cleaner = work.remover(&cases);
    let start = work.after(0);
    cleaner.pass(start).expect("a pass");
    cleaner.pass(start + MINUTE).expect("a pass");
    let home = vega::home::Home::open(&work.home()).expect("a home");
    home.keep_pace(Pace::On).expect("kept");
    cleaner.pass(start + 30 * DAY * MINUTE).expect("a pass");
    assert_eq!(work.tries(), 0);
    assert!(work.is_there());
}

#[test]
fn a_worker_that_failed_goes_only_after_a_later_one_took_over() {
    for (request, later, goes) in [
        ("docs", true, true),
        ("other", true, false),
        ("docs", false, false),
    ] {
        let work = Work::all_saved();
        let mut labels = Value::Null;
        work.change(|task| labels = task["metadata"]["labels"].clone());
        labels["vega.fleet.dev/request"] = json!(request);
        let file = work.a_task_as_a_file("next", json!({"/metadata/labels": labels}));
        work.scene.fleet(&["apply", "-f", &file]);
        let tasks = work.scene.client.tasks().expect("Tasks");
        let next = tasks
            .iter()
            .find(|task| task.name() == "next")
            .expect("next");
        let created = next.metadata.creation_timestamp;
        let ended = if later { created - 1 } else { created + 1 };
        work.change(|task| {
            task["metadata"]["labels"]["vega.fleet.dev/request"] = json!("docs");
            task["status"]["result"]["outcome"] = json!("failed");
            let conditions = task["status"]["conditions"]
                .as_array_mut()
                .expect("conditions");
            for one in conditions
                .iter_mut()
                .filter(|one| one["type"] == "Concluded")
            {
                one["lastTransitionTime"] = json!(ended);
            }
        });
        let (cleaner, due) = work.week_later("");
        cleaner.pass(due).expect("a pass");
        assert_eq!(!work.is_there(), goes, "{request} {later}");
    }
}

#[test]
fn a_worker_that_fleet_already_deletes_is_left_to_fleet() {
    let work = Work::all_saved();
    let (cleaner, due) = work.week_later("");
    work.scene
        .client
        .delete_now("docs")
        .expect("a person deletes it");
    cleaner.pass(due).expect("a pass");
    assert_eq!(work.tries(), 0);
}

#[test]
fn a_worker_whose_news_was_opened_goes() {
    let work = Work::all_saved();
    let generation = work.docs().status.result.expect("a result").generation;
    work.change(|task| {
        let fact = json!({"kind": "Finding", "id": "f-1", "title": "The link is dead"});
        task["status"]["declared"] = json!([fact]);
        task["metadata"]["labels"]["vega.fleet.dev/opened"] = json!(format!("{generation}.a1b2c3"));
    });
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    assert!(!work.is_there());
}

#[test]
fn a_document_whose_declaration_cannot_be_read_stops_the_removal() {
    let work = Work::all_saved();
    let fact = json!({"kind": "Artifact", "id": "page", "title": "Page", "revision": 1,
        "summary": "odd"});
    work.change(|task| task["status"]["declared"] = json!([fact]));
    let odd = r#"*'list task --json'*) FLEET list task --json | sed 's/"summary": *"odd"/"summary":{}/'; exit 0;;"#;
    let (cleaner, due) = work.week_later(odd);
    cleaner.pass(due).expect("a pass");
    assert_eq!(work.tries(), 0);
}

impl Work {
    fn with_notes() -> Self {
        let work = Self::all_saved();
        write(&work.checkout.join("notes.txt"), "mine");
        work
    }

    fn asked(&self) -> (Cleaner, u64) {
        let (cleaner, due) = self.week_later("");
        cleaner.pass(due).expect("a pass");
        assert_eq!(lines(&cleaner), ["notes.txt is not committed"]);
        (cleaner, due)
    }
}

fn lines(cleaner: &Cleaner) -> Vec<String> {
    let asks = cleaner.asks().into_iter();
    asks.flat_map(|ask| ask.lines)
        .map(|(_, line)| line)
        .collect()
}

#[test]
fn a_worker_with_unsaved_work_is_asked_about_after_seven_days_and_stays() {
    let work = Work::with_notes();
    write(&work.checkout.join("vendor/film.mp4"), "mine");
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due - 1).expect("a pass");
    assert_eq!(cleaner.asks(), [], "not yet");
    cleaner.pass(due).expect("a pass");
    let asks = cleaner.asks();
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].task, "docs");
    let mut all = lines(&cleaner);
    all.sort();
    assert_eq!(
        all,
        ["notes.txt is not committed", "vendor is ignored by git"]
    );
    assert_eq!(work.tries(), 0);
    assert!(work.noted().is_empty());
}

#[test]
fn commits_that_are_saved_nowhere_are_asked_about() {
    let work = Work::all_saved();
    for _ in 0..2 {
        let more = ["commit", "-q", "--allow-empty", "-m", "More"];
        git(&work.checkout, &more);
    }
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    assert_eq!(lines(&cleaner), ["2 commits are on no remote"]);
}

#[test]
fn nobody_is_asked_about_a_worker_that_something_waits_on() {
    let cases: [(&str, Change); 7] = [
        ("a repository inside", |work| {
            let inside = work.checkout.join("library");
            write(&inside.join("code.rs"), "mine");
            git(&inside, &["init", "-q"]);
        }),
        ("commits on no branch", |work| {
            work.leave_commits(1);
        }),
        ("a file beside its checkout", |work| {
            write(&work.checkout.with_file_name("notes.md"), "mine");
        }),
        ("an open question", |work| {
            let fact = json!({"kind": "Question", "id": "gate-1", "text": "Which one?"});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("another Task in its checkout", |work| {
            work.scene
                .fleet(&["apply", "-f", &work.a_neighbour_as_a_file()]);
        }),
        ("a problem nobody opened", |work| {
            let fact = json!({"kind": "Finding", "id": "f-1", "title": "The link is dead"});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("a checkout that cannot be read", |work| {
            fs::remove_file(work.source().join("HEAD")).expect("removed");
        }),
    ];
    for (what, change) in cases {
        let work = Work::with_notes();
        let (cleaner, due) = work.week_later("");
        change(&work);
        cleaner.pass(due).expect("a pass");
        assert_eq!(cleaner.asks(), [], "{what}");
        assert!(work.is_there(), "{what}");
    }
}

#[test]
fn nobody_is_asked_about_work_that_fleet_would_not_keep() {
    let cases: [(&str, Change); 5] = [
        ("an ignored file added with -f", |work| {
            write(&work.source().join("info/exclude"), "*.env\n");
            write(&work.checkout.join("my.env"), "mine");
            git(&work.checkout, &["add", "-f", "my.env"]);
        }),
        ("an ignored file that git add -N names", |work| {
            write(&work.source().join("info/exclude"), "*.env\n");
            write(&work.checkout.join("my.env"), "mine");
            git(&work.checkout, &["add", "-f", "-N", "my.env"]);
        }),
        ("a staged file deleted from the disk", |work| {
            git(&work.checkout, &["add", "notes.txt"]);
            fs::remove_file(work.checkout.join("notes.txt")).expect("removed");
        }),
        ("a staged version under a later one", |work| {
            git(&work.checkout, &["add", "notes.txt"]);
            write(&work.checkout.join("notes.txt"), "mine, and more");
        }),
        ("a repository in an ignored folder", |work| {
            write(&work.source().join("info/exclude"), "vendor/\n");
            let inside = work.checkout.join("vendor/deep/library");
            write(&inside.join("code.rs"), "mine");
            git(&inside, &["init", "-q"]);
        }),
    ];
    for (what, change) in cases {
        let work = Work::with_notes();
        let (cleaner, due) = work.week_later("");
        change(&work);
        cleaner.pass(due).expect("a pass");
        assert_eq!(cleaner.asks(), [], "{what}");
        assert!(work.is_there(), "{what}");
    }
}

fn commit_all(at: &Path, what: &str) {
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", what]);
}

#[test]
fn work_under_a_name_of_its_checkout_alone_holds_the_worker() {
    let cases: [(&str, Change); 3] = [
        ("commits under a name that goes with its checkout", |work| {
            let start = work.head();
            work_and_commit(work);
            git(
                &work.checkout,
                &["update-ref", "refs/worktree/keep", "HEAD"],
            );
            git(&work.checkout, &["reset", "-q", "--hard", &start]);
        }),
        ("commits on no remote: 1", |work| {
            git(&work.checkout, &["symbolic-ref", "HEAD", "refs/other/mine"]);
            work_and_commit(work);
        }),
        ("a merge, rebase or the like that is not finished", |work| {
            fs::create_dir(work.source().join("NOTES_MERGE_WORKTREE")).expect("made");
        }),
    ];
    for (what, change) in cases {
        let work = Work::all_saved();
        let (cleaner, due) = work.week_later("");
        change(&work);
        let told = work.told();
        assert!(told.contains(what), "{what}: {told}");
        cleaner.pass(due).expect("a pass");
        assert_eq!(cleaner.asks(), [], "{what}");
        assert!(work.is_there(), "{what}");
    }
}

fn work_and_commit(work: &Work) {
    write(&work.checkout.join("more.txt"), "mine");
    commit_all(&work.checkout, "More");
}

#[test]
fn work_that_git_status_does_not_name_holds_the_worker() {
    let cases: [(&str, Change); 4] = [
        ("a repository inside its checkout", |work| {
            let inside = work.checkout.join("library");
            write(&inside.join("code.rs"), "ours");
            commit_all(&work.checkout, "Library");
            git(&work.checkout, &["push", "-q", "origin", "HEAD:work"]);
            git(&inside, &["init", "-q"]);
            commit_all(&inside, "Mine");
        }),
        ("a repository inside its checkout", |work| {
            git(&work.checkout, &["init", "-q", "--bare", "vendor/mine"]);
        }),
        ("what git keeps of a submodule", |work| {
            let other = work.scene.dir.path().join("other");
            write(&other.join("code.rs"), "ours");
            git(&other, &["init", "-q"]);
            commit_all(&other, "Start");
            let other = other.to_str().expect("a path");
            let allowed = ["-c", "protocol.file.allow=always"];
            let add = ["submodule", "add", "-q", other, "part"];
            git(&work.checkout, &[&allowed[..], &add].concat());
            git(&work.checkout, &["commit", "-q", "-m", "Part"]);
            git(&work.checkout, &["push", "-q", "origin", "HEAD:work"]);
            write(&work.checkout.join("part/more.rs"), "mine");
            commit_all(&work.checkout.join("part"), "Mine");
            git(&work.checkout, &["rm", "-q", "-f", "part"]);
        }),
        ("a merge, rebase or the like that is not finished", |work| {
            let start = work.head();
            write(&work.checkout.join("theirs.txt"), "theirs");
            commit_all(&work.checkout, "Theirs");
            let theirs = work.head();
            git(&work.checkout, &["reset", "-q", "--hard", &start]);
            write(&work.checkout.join("Cargo.toml"), "[workspace]\n# mine\n");
            let merge = ["merge", "-q", "--autostash", "--no-commit", "--no-ff"];
            git(&work.checkout, &[&merge[..], &[&theirs]].concat());
        }),
    ];
    for (what, change) in cases {
        let work = Work::with_notes();
        let (cleaner, due) = work.week_later("");
        change(&work);
        let told = work.told();
        assert!(told.contains(what), "{what}: {told}");
        cleaner.pass(due).expect("a pass");
        assert_eq!(cleaner.asks(), [], "{what}");
        assert!(work.is_there(), "{what}");
    }
}

#[test]
fn a_file_that_is_only_staged_is_asked_about() {
    let work = Work::with_notes();
    git(&work.checkout, &["add", "notes.txt"]);
    let (cleaner, _) = work.asked();
    assert_eq!(cleaner.asks()[0].lines[0].0, Loss::NotCommitted);
}

#[test]
fn a_program_in_the_checkout_stops_what_you_remove() {
    let work = Work::with_notes();
    let (cleaner, due) = work.asked();
    let shown = cleaner.asks();
    let mut program = Command::new("sleep")
        .arg("600")
        .current_dir(&work.checkout)
        .env_remove("FLEET_TASK_UID")
        .spawn()
        .expect("a program of a person");
    let answered = cleaner.answer(&Order::Remove(shown), due + 1);
    let tries = work.tries();
    program.kill().expect("ended");
    program.wait().expect("ended");
    answered.expect("an answer");
    assert_eq!(tries, 0);
    assert_eq!(cleaner.asks(), [], "not while it runs");
}

#[test]
fn a_detached_checkout_with_unsaved_commits_is_not_asked_about() {
    let work = Work::all_saved();
    git(&work.checkout, &["checkout", "-q", "--detach"]);
    let more = ["commit", "-q", "--allow-empty", "-m", "More"];
    git(&work.checkout, &more);
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    assert_eq!(cleaner.asks(), [], "no branch keeps the commit");
    assert!(work.is_there());
}

#[test]
fn what_you_keep_is_asked_about_again_only_when_it_changes() {
    let work = Work::with_notes();
    let (cleaner, due) = work.asked();
    cleaner
        .answer(&Order::Keep(cleaner.asks()), due)
        .expect("kept");
    assert_eq!(cleaner.asks(), []);
    let hour = 60 * MINUTE;
    cleaner.pass(due + 2 * hour).expect("a pass");
    assert_eq!(cleaner.asks(), [], "nothing changed");
    let after_a_restart = work.remover("");
    after_a_restart.pass(due + 4 * hour).expect("a pass");
    assert_eq!(after_a_restart.asks(), [], "VEGA started again");
    write(&work.checkout.join("notes.txt"), "mine, and more");
    after_a_restart.pass(due + 6 * hour).expect("a pass");
    assert_eq!(lines(&after_a_restart), ["notes.txt is not committed"]);
    assert_eq!(work.tries(), 0);
    assert!(work.is_there());
}

#[test]
fn what_you_remove_goes_with_what_you_were_shown() {
    let work = Work::with_notes();
    let uid = work.docs().metadata.uid;
    let (cleaner, due) = work.asked();
    cleaner
        .answer(&Order::Remove(cleaner.asks()), due + 1)
        .expect("removed");
    assert_eq!(work.tries(), 1);
    assert!(!work.is_there());
    assert_eq!(work.noted(), [uid]);
    assert_eq!(cleaner.asks(), []);
}

#[test]
fn what_changed_after_you_were_asked_stops_the_removal() {
    let cases: [(&str, Change); 8] = [
        ("its agent was heard again", |work| {
            let now = work.after(7 * DAY);
            work.change(|task| task["status"]["activity"]["at"] = json!(now));
        }),
        ("another file", |work| {
            write(&work.checkout.join("more.txt"), "new");
        }),
        ("the same file, changed", |work| {
            write(&work.checkout.join("notes.txt"), "mine, and more");
        }),
        ("the same file, as long as before", |work| {
            write(&work.checkout.join("notes.txt"), "ours");
        }),
        ("a commit", |work| {
            let more = ["commit", "-q", "--allow-empty", "-m", "More"];
            git(&work.checkout, &more);
        }),
        ("an open question", |work| {
            let fact = json!({"kind": "Question", "id": "gate-1", "text": "Which one?"});
            work.change(|task| task["status"]["declared"] = json!([fact]));
        }),
        ("a message", |work| {
            work.scene.client.send("docs", &[], "More.").expect("sent");
        }),
        ("clean up turned off", |work| {
            let home = vega::home::Home::open(&work.home()).expect("a home");
            home.keep_pace(Pace::Off).expect("kept");
        }),
    ];
    for (what, change) in cases {
        let work = Work::with_notes();
        let (cleaner, due) = work.asked();
        let shown = cleaner.asks();
        change(&work);
        cleaner
            .answer(&Order::Remove(shown), due + 1)
            .expect("an answer");
        assert_eq!(work.tries(), 0, "{what}");
        assert!(work.is_there(), "{what}");
        assert!(work.noted().is_empty(), "{what}");
    }
}

#[test]
fn a_change_deep_in_an_ignored_folder_stops_the_removal_too() {
    let work = Work::all_saved();
    write(&work.checkout.join("vendor/films/one.mp4"), "one");
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    let shown = cleaner.asks();
    assert_eq!(shown.len(), 1);
    write(&work.checkout.join("vendor/films/one.mp4"), "two");
    cleaner
        .answer(&Order::Remove(shown.clone()), due + 1)
        .expect("an answer");
    assert_eq!(work.tries(), 0);
    cleaner.pass(due + 1).expect("a pass");
    let again = cleaner.asks();
    assert_eq!(again.len(), 1, "it asks again at once");
    assert_ne!(again[0].print, shown[0].print);
}

#[test]
fn a_worker_that_wakes_up_is_no_longer_asked_about() {
    let work = Work::with_notes();
    let (cleaner, due) = work.asked();
    work.change(|task| task["status"]["sessionState"] = json!("Running"));
    cleaner.pass(due + 1).expect("a pass");
    assert_eq!(cleaner.asks(), []);
}

#[test]
fn a_worker_that_was_heard_again_is_not_asked_about_until_its_days_are_over() {
    let work = Work::with_notes();
    let (cleaner, due) = work.asked();
    work.change(|task| task["status"]["activity"]["at"] = json!(due));
    cleaner.pass(due + 1).expect("a pass");
    assert_eq!(cleaner.asks(), []);
}

#[test]
fn clean_up_that_is_off_asks_nothing() {
    let work = Work::with_notes();
    let (cleaner, due) = work.asked();
    let home = vega::home::Home::open(&work.home()).expect("a home");
    home.keep_pace(Pace::Off).expect("kept");
    cleaner.pass(due + 1).expect("a pass");
    assert_eq!(cleaner.asks(), []);
}

#[test]
fn a_long_list_names_a_hundred_and_counts_the_rest() {
    let work = Work::all_saved();
    for nth in 0..103 {
        write(&work.checkout.join(format!("n{nth:03}.txt")), "mine");
    }
    let (cleaner, due) = work.week_later("");
    cleaner.pass(due).expect("a pass");
    let lines = lines(&cleaner);
    assert_eq!(lines.len(), 101);
    assert_eq!(lines[99], "n099.txt is not committed");
    assert_eq!(lines[100], "3 more files are not committed");
}
