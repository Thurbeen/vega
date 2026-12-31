#![cfg(unix)]

mod support;

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use serde_json::{Value, json};
use support::{ADAPTER, Scene, fleet_bin, scene, soon, stand_in_named};
use vega::clean::{Cleaner, Pace, cleaned};
use vega::fleet::Client;
use vega::pages::Store;

const MINUTE: u64 = 60_000;

fn get(scene: &Scene, task: &str) -> Value {
    serde_json::from_str(&scene.fleet(&["get", "task", task])).expect("the Task is JSON")
}

fn hire(scene: &Scene, name: &str, parent: &str) {
    let uid = get(scene, parent)["metadata"]["uid"].clone();
    let task = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
        "metadata": {"name": name, "labels": {"gateway.fleet.dev/parent": parent,
            "gateway.fleet.dev/parent-uid": uid}},
        "spec": {"harness": "claude", "brief": "Do it.", "workspace": [], "dispatch": true}});
    scene.client.apply(&task).expect("a worker is applied");
    scene.client.reconcile().expect("the store reconciles");
}

fn signal(scene: &Scene, state: &str) {
    let folder = scene.client.config().parent().expect("a folder");
    let raw = std::fs::read(folder.join("fake-host").join("state.json")).expect("the fake host");
    let host: Value = serde_json::from_slice(&raw).expect("JSON");
    for session in host["sessions"].as_object().expect("sessions").values() {
        let file = session["env"]["FLEET_SIGNAL_FILE"].as_str();
        let file = file.expect("a signal file").into();
        let env = [("FLEET_SIGNAL_FILE".to_owned(), file)];
        scene
            .client
            .signal(state, "{}", &env)
            .expect("a signal is sent");
    }
    scene.client.reconcile().expect("the store reconciles");
}

fn finished(name: &str) -> Scene {
    let scene = scene();
    hire(&scene, name, "vega");
    finish(&scene, name);
    scene
}

fn finish(scene: &Scene, name: &str) {
    signal(scene, "idle");
    conclude(scene, name);
}

fn conclude(scene: &Scene, name: &str) {
    scene
        .client
        .result(name, "shipped", "Done.")
        .expect("a result");
    scene.client.reconcile().expect("the store reconciles");
}

fn is_awake(scene: &Scene, task: &str) -> bool {
    match get(scene, task)["status"]["sessionState"].as_str() {
        Some("Running" | "Idle") => true,
        Some("Paused") => false,
        other => panic!("{task} is {other:?}"),
    }
}

fn at(scene: &Scene, task: &str, minutes: u64) -> u64 {
    let status = get(scene, task)["status"].clone();
    let conditions = status["conditions"].as_array().expect("conditions").clone();
    let concluded = conditions.iter().find(|one| one["type"] == "Concluded");
    let concluded = concluded.and_then(|one| one["lastTransitionTime"].as_u64());
    let spoke = status["activity"]["at"].as_u64();
    concluded.max(spoke).expect("a time") + minutes * MINUTE
}

fn cleaner(client: &Arc<Client>, pace: Pace) -> Cleaner {
    let pages = Store::new(client.config().with_file_name("pages"));
    Cleaner::new(Arc::clone(client), "vega", pace, pages)
}

fn pass(scene: &Scene, pace: Pace, now: u64) {
    let client = fleet_with_a_safe_pause(scene);
    cleaner(&client, pace).pass(now).expect("a pass");
    scene.client.reconcile().expect("the store reconciles");
}

#[test]
fn a_finished_session_ends_after_ten_minutes_and_not_before() {
    let scene = finished("docs");
    pass(&scene, Pace::On, at(&scene, "docs", 9));
    assert!(is_awake(&scene, "docs"));
    pass(&scene, Pace::On, at(&scene, "docs", 10));
    assert!(!is_awake(&scene, "docs"));
    pass(&scene, Pace::On, at(&scene, "docs", 10));
    pass(&scene, Pace::On, at(&scene, "docs", 11));
    let told = cleaned(&scene.client).expect("the list");
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].task, "docs");
    assert_eq!(told[0].what, "ended its session");
}

#[test]
fn slower_waits_a_day_and_off_does_nothing() {
    let scene = finished("docs");
    pass(&scene, Pace::Off, at(&scene, "docs", 60 * 24 * 90));
    pass(&scene, Pace::Slower, at(&scene, "docs", 60 * 24 - 1));
    assert!(is_awake(&scene, "docs"));
    pass(&scene, Pace::Slower, at(&scene, "docs", 60 * 24));
    assert!(!is_awake(&scene, "docs"));
}

#[test]
fn a_session_that_is_needed_goes_on() {
    let scene = finished("busy");
    for name in ["asks", "kept", "told", "amended", "open"] {
        hire(&scene, name, "vega");
        if name != "open" {
            finish(&scene, name);
        }
    }
    let question = json!({"kind": "Question", "id": "gate-1", "text": "Which one?"});
    scene.client.declare("asks", &question).expect("a Question");
    scene.fleet(&["keep-alive", "kept"]);
    scene
        .client
        .send("told", &[], "One more thing.")
        .expect("sent");
    scene
        .client
        .amend("amended", "Also the tests.")
        .expect("amended");
    let later = at(&scene, "asks", 60 * 24);
    pass(&scene, Pace::On, later);
    assert!(!is_awake(&scene, "busy"), "this one is not needed");
    let working = ["asks", "kept", "told", "amended", "open"];
    for name in working {
        assert!(is_awake(&scene, name), "{name}");
    }
}

#[test]
fn an_agent_that_works_after_its_result_is_left_to_work() {
    let scene = scene();
    hire(&scene, "docs", "vega");
    conclude(&scene, "docs");
    pass(&scene, Pace::On, at(&scene, "docs", 60 * 24));
    assert!(is_awake(&scene, "docs"));
}

#[test]
fn a_sleeping_session_that_someone_opens_gets_its_ten_minutes_again() {
    let scene = finished("docs");
    let now = at(&scene, "docs", 10);
    pass(&scene, Pace::On, now);
    assert!(!is_awake(&scene, "docs"));
    let mut look = Command::new(fleet_bin())
        .arg("--config")
        .arg(scene.client.config())
        .args(["attach", "docs", "--wake", "--json"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("fleet attach starts");
    soon("the session is awake", || {
        scene.client.reconcile().expect("the store reconciles");
        is_awake(&scene, "docs").then_some(())
    });
    let _ = look.wait();
    pass(&scene, Pace::On, now);
    pass(&scene, Pace::On, now);
    assert!(is_awake(&scene, "docs"));
    pass(&scene, Pace::On, now + 10 * MINUTE);
    assert!(!is_awake(&scene, "docs"));
}

#[test]
fn only_the_workers_of_this_vega_are_cleaned_and_their_own_workers() {
    let scene = finished("docs");
    hire(&scene, "helper", "docs");
    hire(&scene, "other", "vega");
    finish(&scene, "helper");
    let uid = get(&scene, "vega")["metadata"]["uid"].clone();
    let foreign = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
        "metadata": {"name": "mine", "labels": {}},
        "spec": {"harness": "claude", "brief": "Mine.", "workspace": [], "dispatch": true}});
    assert!(uid.is_string());
    scene.client.apply(&foreign).expect("applied");
    scene.client.reconcile().expect("the store reconciles");
    finish(&scene, "mine");
    finish(&scene, "vega");
    pass(&scene, Pace::On, at(&scene, "mine", 60 * 24));
    assert!(!is_awake(&scene, "helper"));
    assert!(is_awake(&scene, "mine"));
    assert!(is_awake(&scene, "vega"));
}

fn fleet_script(scene: &Scene, name: &str, on_pause: &str) -> Arc<Client> {
    use std::os::unix::fs::PermissionsExt;
    let script = scene.dir.path().join(name);
    let real = fleet_bin();
    let real = real.to_string_lossy();
    let config = scene.client.config().display().to_string();
    let text = format!(
        "#!/bin/sh\nfleet() {{ '{real}' --config '{config}' \"$@\"; }}\ncase \" $* \" in {on_pause}\nesac\nexec '{real}' \"$@\"\n"
    );
    std::fs::write(&script, text).expect("a script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("runnable");
    Arc::new(Client::new(Path::new(&config), Some(script.into())).expect("a client"))
}

fn fleet_with_a_safe_pause(scene: &Scene) -> Arc<Client> {
    let help = "*' pause --help '*) echo '--if-idle'; exit 0;;";
    let pause = "*' pause --if-idle '*) for task; do :; done; fleet pause \"$task\"; exit;;";
    let version = json!({"version": "9.1.0", "manager": {"held": true, "version": "9.1.0"}});
    let version = format!("*' version --json '*) echo '{version}'; exit 0;;");
    fleet_script(
        scene,
        "safe-fleet.sh",
        &format!("{help}\n{pause}\n{version}"),
    )
}

const HELP_OF_AN_OLD_FLEET: &str = "*' pause --help '*) echo 'Usage: fleet pause'; exit 0;;";

fn a_message_arrives_as_it_is_paused(scene: &Scene, then: &str) -> std::process::Output {
    let help = HELP_OF_AN_OLD_FLEET;
    let pause = "*' pause '*) fleet send docs 'One more thing.' >/dev/null; fleet pause docs";
    let script = fleet_script(scene, "fleet.sh", &format!("{help}\n{pause}; {then};;"));
    Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(["clean", "docs"])
        .env("FLEET_CONFIG", script.config())
        .env("FLEET_BIN", scene.dir.path().join("fleet.sh"))
        .env("VEGA_HOME", scene.home("home"))
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .output()
        .expect("vega runs")
}

#[test]
fn vega_ends_no_session_by_itself_while_an_older_manager_still_runs() {
    let scene = finished("docs");
    let later = at(&scene, "docs", 60 * 24);
    let version = |held: bool, manager: &str| {
        let version = json!({"version": "9.1.0", "manager": {"held": held, "version": manager}});
        let help = "*' pause --help '*) echo '--if-idle'; exit 0;;";
        let pause = "*' pause --if-idle '*) fleet pause docs; exit;;";
        let answers = format!("*' version --json '*) echo '{version}'; exit 0;;\n{help}\n{pause}");
        let fleet = fleet_script(&scene, &format!("fleet-{held}-{manager}.sh"), &answers);
        cleaner(&fleet, Pace::On).pass(later).expect("a pass");
        scene.client.reconcile().expect("the store reconciles");
    };
    version(true, "9.0.0");
    assert!(is_awake(&scene, "docs"));
    version(false, "9.1.0");
    assert!(is_awake(&scene, "docs"), "an older one can still start");
    version(true, "9.1.0");
    assert!(!is_awake(&scene, "docs"));
}

#[test]
fn vega_ends_no_session_by_itself_while_fleet_can_cut_off_a_message() {
    let scene = finished("docs");
    let later = at(&scene, "docs", 60 * 24);
    let sends = "*' pause '*) fleet send docs 'One more thing.'; fleet pause docs; exit;;";
    let client = fleet_script(
        &scene,
        "fleet.sh",
        &format!("{HELP_OF_AN_OLD_FLEET}\n{sends}"),
    );
    cleaner(&client, Pace::On).pass(later).expect("a pass");
    scene.client.reconcile().expect("the store reconciles");
    assert!(is_awake(&scene, "docs"));
    assert!(get(&scene, "docs")["status"]["pauseRequestedAt"].is_null());
}

fn cleaning_label(scene: &Scene) -> String {
    let labels = get(scene, "docs")["metadata"]["labels"].clone();
    let label = labels["vega.fleet.dev/cleaning"].as_str();
    label.unwrap_or_default().to_owned()
}

fn change_in_the_store(scene: &Scene, change: impl FnOnce(&mut Value)) {
    fn find(folder: &Path) -> Option<std::path::PathBuf> {
        let entries = std::fs::read_dir(folder).ok()?.flatten();
        let mut paths = entries.map(|entry| entry.path());
        paths.find_map(|path| match path.is_dir() {
            true => find(&path),
            false => {
                let raw = std::fs::read(&path).ok()?;
                let object: Value = serde_json::from_slice(&raw).ok()?;
                let is_it = object["kind"] == "Task" && object["metadata"]["name"] == "docs";
                is_it.then_some(path)
            }
        })
    }
    let folder = scene.client.config().parent().expect("a folder");
    let path = find(folder).expect("the Task is in the store");
    let raw = std::fs::read(&path).expect("the Task");
    let mut task = serde_json::from_slice(&raw).expect("JSON");
    change(&mut task);
    std::fs::write(&path, task.to_string()).expect("written");
}

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    u64::try_from(since.expect("a clock").as_millis()).expect("fits")
}

#[test]
fn an_ending_is_not_over_while_its_pause_is_asked_for_or_carried_out() {
    let scene = finished("docs");
    let look = || {
        cleaner(&scene.client, Pace::On)
            .pass(at(&scene, "docs", 10))
            .expect("a pass");
        cleaning_label(&scene)
    };
    let label = |since: u64| {
        let ending = format!("vega.fleet.dev/cleaning=ending-session-{since}");
        scene.fleet(&["label", "task", "docs", &ending]);
        ending.split('=').next_back().expect("a value").to_owned()
    };
    let ending = label(now());
    assert_eq!(look(), ending, "the pause is not asked for yet");
    let asked = now();
    change_in_the_store(&scene, |task| {
        let uid = task["metadata"]["uid"].as_str().expect("a uid").to_owned();
        task["status"]["pauseRequestedAt"] = json!(asked);
        task["status"]["pauseRequestAnswered"] = json!(asked);
        task["status"]["pauses"] = json!(1);
        task["status"]["intents"][format!("task/docs/{uid}/pause/1")] =
            json!({"action": "pause", "at": asked, "generation": 1});
    });
    assert_eq!(look(), ending, "the pause is carried out");
    change_in_the_store(&scene, |task| {
        task["status"]["intents"] = json!({});
    });
    assert_eq!(look(), "settled", "the pause was refused");
    label(now() - 6 * MINUTE);
    assert_eq!(look(), "settled", "the pause was never asked for");
}

#[test]
fn a_pause_that_a_later_wake_has_overtaken_does_not_keep_a_session_for_good() {
    let scene = finished("docs");
    let asked = now();
    change_in_the_store(&scene, |task| {
        task["status"]["pauseRequestedAt"] = json!(asked);
        task["status"]["wakeRequestedAt"] = json!(asked + 1);
    });
    pass(&scene, Pace::On, at(&scene, "docs", 60 * 24));
    assert!(!is_awake(&scene, "docs"));
}

#[test]
fn a_worker_that_was_cut_off_is_told_to_go_on_also_when_its_session_was_not_seen_to_sleep() {
    let scene = finished("docs");
    let ending = format!("vega.fleet.dev/cleaning=ending-session-{}", now());
    scene.fleet(&["label", "task", "docs", &ending]);
    change_in_the_store(&scene, |task| {
        let status = &mut task["status"];
        status["agentState"] = json!("working");
        status["sessionState"] = json!("Running");
        let paused = json!({"type": "Paused", "status": "True", "reason": "Requested",
            "message": "", "observedGeneration": 1, "lastTransitionTime": now()});
        let conditions = status["conditions"].as_array_mut().expect("conditions");
        conditions.push(paused);
    });
    let looked = cleaner(&scene.client, Pace::On).pass(at(&scene, "docs", 1));
    looked.expect("a pass");
    let inbox = get(&scene, "docs")["status"]["inbox"].to_string();
    assert!(inbox.contains("Go on with the last message"), "{inbox}");
}

#[test]
fn a_message_that_a_clean_by_hand_cuts_off_is_done() {
    let scene = finished("docs");
    let now = at(&scene, "docs", 10);
    let out = a_message_arrives_as_it_is_paused(&scene, "exit 0");
    let told = String::from_utf8_lossy(&out.stdout);
    assert!(
        told.contains("VEGA tells it to go on") || told.contains("a message waits"),
        "{out:?}"
    );
    scene.client.reconcile().expect("the store reconciles");
    assert!(!is_awake(&scene, "docs"), "Fleet cut it off");
    pass(&scene, Pace::On, now);
    assert!(is_awake(&scene, "docs"));
    pass(&scene, Pace::On, now);
    assert!(is_awake(&scene, "docs"));
    assert!(cleaned(&scene.client).expect("the list").is_empty());
}

#[test]
fn a_vega_that_is_killed_while_it_ends_a_session_finishes_at_its_next_start() {
    let scene = finished("docs");
    let out = a_message_arrives_as_it_is_paused(&scene, "kill -9 $PPID; exit");
    assert_eq!(out.status.code(), None, "it was killed: {out:?}");
    scene.client.reconcile().expect("the store reconciles");
    assert!(!is_awake(&scene, "docs"), "Fleet cut it off");
    let bin = scene.dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a folder for programs");
    for name in ["claude", ADAPTER] {
        stand_in_named(&bin, name);
    }
    let mut vega = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(["--agent", "claude", "serve"])
        .env("PATH", &bin)
        .env("FLEET_BIN", fleet_bin())
        .env("FLEET_CONFIG", scene.client.config())
        .env("VEGA_HOME", scene.home("home"))
        .env("VEGA_TEST_OUT", scene.dir.path().join("heard.jsonl"))
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .env_remove("FLEET_SIGNAL_FILE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .expect("vega serve starts");
    soon("the worker is told to go on", || {
        scene.client.reconcile().expect("the store reconciles");
        is_awake(&scene, "docs").then_some(())
    });
    let _ = vega.kill();
    let _ = vega.wait();
    assert!(cleaned(&scene.client).expect("the list").is_empty());
}

#[cfg(target_os = "linux")]
mod leftovers {
    use std::os::unix::process::CommandExt;
    use std::process::Child;
    use std::thread;
    use std::time::Duration;

    use super::*;

    struct Left(Child);

    impl Drop for Left {
        fn drop(&mut self) {
            let group = format!("-{}", self.0.id());
            let _ = Command::new("kill").args(["-9", "--", &group]).status();
            let _ = self.0.wait();
        }
    }

    impl Left {
        fn of(uid: &str, script: &str) -> Self {
            let mut command = Command::new("sh");
            command.args(["-c", script]).env("FLEET_TASK_UID", uid);
            command.stdin(Stdio::null()).process_group(0);
            Self(command.spawn().expect("a program starts"))
        }

        fn has_ended(&mut self) -> bool {
            self.0.try_wait().expect("its state").is_some()
        }
    }

    fn uid(scene: &Scene, task: &str) -> String {
        let uid = get(scene, task)["metadata"]["uid"].clone();
        uid.as_str().expect("a uid").to_owned()
    }

    fn asleep_with<T>(start: impl FnOnce(&str) -> T) -> (Scene, T) {
        let scene = finished("docs");
        let left = start(&uid(&scene, "docs"));
        thread::sleep(Duration::from_millis(1100));
        pass(&scene, Pace::On, at(&scene, "docs", 10));
        assert!(!is_awake(&scene, "docs"));
        (scene, left)
    }

    fn end(scene: &Scene, left: &Left) -> std::process::Output {
        vega(scene, &["clean", "docs", "--end", &left.0.id().to_string()])
    }

    fn told(scene: &Scene) -> String {
        let out = vega(scene, &["clean"]);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    #[test]
    fn what_a_session_left_running_is_named_and_ends_only_when_a_person_names_it() {
        let stubborn = "trap '' TERM; while :; do sleep 1; done";
        let (scene, (mut left, mut stubborn, mut foreign)) = asleep_with(|docs| {
            (
                Left::of(docs, "exec sleep 300"),
                Left::of(docs, stubborn),
                Left::of("u-of-nobody", "exec sleep 300"),
            )
        });
        pass(&scene, Pace::On, at(&scene, "docs", 60 * 24 * 90));
        assert!(
            !left.has_ended() && !stubborn.has_ended(),
            "VEGA only tells"
        );
        let listed = told(&scene);
        assert!(
            listed.contains(&format!("sleep ({})", left.0.id())),
            "{listed}"
        );
        assert!(!listed.contains(&foreign.0.id().to_string()), "{listed}");
        assert!(end(&scene, &left).status.success());
        assert!(left.has_ended() && !stubborn.has_ended());
        assert!(end(&scene, &stubborn).status.success());
        assert!(stubborn.has_ended());
        assert!(!end(&scene, &foreign).status.success() && !foreign.has_ended());
        assert!(told(&scene).contains(&format!("docs left sleep ({}) running", left.0.id())));
    }

    #[test]
    fn a_program_that_can_serve_an_interface_in_use_is_named_as_such() {
        let (scene, mut left) = asleep_with(|docs| Left::of(docs, "exec sleep 300"));
        let may_serve = "can serve an interface you may still use";
        let listed = told(&scene);
        assert!(!listed.contains(may_serve), "{listed}");
        let running = format!("still running: sleep ({})", left.0.id());
        assert!(listed.contains(&running), "{listed}");
        let live = json!({"kind": "Artifact", "id": "review", "title": "Review", "revision": 1,
            "renders": [{"renderer": "live", "url": "http://127.0.0.1:18744/"}]});
        scene.client.declare("docs", &live).expect("an interface");
        let listed = told(&scene);
        assert!(listed.contains(may_serve), "{listed}");
        let ended = end(&scene, &left);
        assert!(ended.status.success() && left.has_ended(), "{ended:?}");
        let said = String::from_utf8_lossy(&ended.stdout).into_owned();
        assert!(said.contains("Ask its worker"), "{said}");
    }

    #[test]
    fn a_program_that_carries_another_task_stays_and_so_does_a_newer_one() {
        let (scene, mut server) =
            asleep_with(|docs| Left::of(docs, "FLEET_TASK_UID=u-of-another sleep 300 & wait"));
        thread::sleep(Duration::from_millis(1100));
        let mut newer = Left::of(&uid(&scene, "docs"), "exec sleep 300");
        for left in [&mut server, &mut newer] {
            assert!(!end(&scene, left).status.success());
            assert!(!left.has_ended());
            let listed = told(&scene);
            let held = listed.split("still running: ").nth(1);
            let named = held.is_some_and(|held| held.contains(&format!("({})", left.0.id())));
            assert!(named, "{listed}");
        }
    }

    #[test]
    fn a_program_of_a_worker_whose_session_is_open_holds_it_too() {
        let scene = finished("docs");
        let left = Left::of(&uid(&scene, "docs"), "exec sleep 300");
        let running = format!("sleep ({})", left.0.id());
        let listed = told(&scene);
        assert!(is_awake(&scene, "docs"));
        assert!(
            listed.contains("Not safe to remove") && listed.contains(&running),
            "{listed}"
        );
    }

    #[test]
    fn a_program_whose_name_linux_cut_in_the_middle_of_a_letter_is_seen() {
        let scene = finished("docs");
        let server = scene.dir.path().join("aaaaaaaaaaaaaaé");
        std::fs::copy("/bin/sh", &server).expect("a copy");
        let serve = format!("exec '{}' -c 'while :; do sleep 1; done'", server.display());
        let left = Left::of(&uid(&scene, "docs"), &serve);
        soon("its own name", || {
            let name = std::fs::read(format!("/proc/{}/comm", left.0.id())).ok()?;
            name.starts_with(b"aaaaaaaaaaaaaa").then_some(())
        });
        let listed = told(&scene);
        assert!(listed.contains(&format!("({})", left.0.id())), "{listed}");
    }

    #[test]
    fn nothing_ends_once_the_worker_has_new_work() {
        let (scene, mut left) = asleep_with(|docs| Left::of(docs, "exec sleep 300"));
        scene.client.send("docs", &[], "More.").expect("sent");
        assert!(!end(&scene, &left).status.success());
        scene.client.reconcile().expect("the store reconciles");
        assert!(is_awake(&scene, "docs"));
        assert!(!end(&scene, &left).status.success());
        assert!(!left.has_ended());
    }

    #[test]
    fn the_manager_of_fleet_and_what_it_runs_stay_also_when_it_is_not_known() {
        let (scene, mut manager) = asleep_with(|docs| Left::of(docs, "sleep 300 & wait"));
        let children = format!("/proc/{0}/task/{0}/children", manager.0.id());
        let child = std::fs::read_to_string(children).expect("its children");
        let holder = format!("fleet-up-{}@here", manager.0.id());
        let version = json!({"manager": {"holder": holder, "held": true}});
        let knows = format!("*' version --json '*) echo '{version}'; exit 0;;");
        let fails = "*' version --json '*) exit 1;;";
        for (name, answer) in [("knows.sh", knows.as_str()), ("fails.sh", fails)] {
            let fleet = fleet_script(&scene, name, answer);
            for pid in [manager.0.id(), child.trim().parse().expect("a child")] {
                let ended = cleaner(&fleet, Pace::On).end_programs("docs", &[pid].into());
                assert!(ended.is_err(), "{name}: {ended:?}");
            }
        }
        assert!(!manager.has_ended());
    }

    #[test]
    fn vega_does_not_offer_to_end_the_shell_it_runs_in() {
        let folder = tempfile::tempdir().expect("a folder");
        let go = folder.path().join("go");
        let wait = format!(
            "while [ ! -e '{0}' ]; do sleep 0.1; done; sh '{0}'; sleep 300",
            go.display()
        );
        let (scene, shell) = asleep_with(|docs| Left::of(docs, &wait));
        let out = folder.path().join("out");
        let ask = format!(
            "FLEET_TASK='' VEGA_TASK='' FLEET_CONFIG='{}' FLEET_BIN='{}' VEGA_HOME='{}' '{}' clean > 'OUT.part' 2>&1; mv 'OUT.part' 'OUT'",
            scene.client.config().display(),
            fleet_bin().to_string_lossy(),
            scene.home("home").display(),
            env!("CARGO_BIN_EXE_vega"),
        );
        let ask = ask.replace("OUT", &out.display().to_string());
        std::fs::write(folder.path().join("part"), &ask).expect("a script");
        std::fs::rename(folder.path().join("part"), &go).expect("it starts");
        let listed = soon("vega clean answers", || std::fs::read_to_string(&out).ok());
        assert!(listed.contains("docs: its session has ended"), "{listed}");
        assert!(!listed.contains("--end PID"), "{listed}");
        assert!(listed.contains(&format!("({})", shell.0.id())), "{listed}");
    }
}

fn vega(scene: &Scene, args: &[&str]) -> std::process::Output {
    fleet_script(scene, "old-fleet.sh", HELP_OF_AN_OLD_FLEET);
    Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(args)
        .env("FLEET_CONFIG", scene.client.config())
        .env("FLEET_BIN", scene.dir.path().join("old-fleet.sh"))
        .env("VEGA_HOME", scene.home("home"))
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .output()
        .expect("vega runs")
}

#[test]
fn clean_still_lists_when_fleet_dropped_the_oldest_events() {
    let scene = finished("docs");
    let board = json!({"apiVersion": "fleet/v1alpha1", "kind": "Board",
        "metadata": {"name": "vega-cleaned"}, "spec": {"retention": {"maxCount": 1}}});
    scene.client.apply(&board).expect("a Board");
    for key in ["1", "2", "3"] {
        let data = json!({"task": key, "what": "ended its session"});
        let published = scene.client.publish("vega-cleaned", key, key, &data);
        published.expect("an event");
    }
    let oldest = scene.client.oldest_event("vega-cleaned").expect("a Board");
    assert!(oldest > Some(1), "Fleet dropped some: {oldest:?}");
    let listed = cleaned(&scene.client).expect("the list");
    assert_eq!(listed.last().expect("the newest").task, "3");
}

#[test]
fn clean_says_what_comes_next_and_why_something_stays() {
    let scene = finished("docs");
    hire(&scene, "asks", "vega");
    finish(&scene, "asks");
    let question = json!({"kind": "Question", "id": "gate-1", "text": "Which one?"});
    scene.client.declare("asks", &question).expect("a Question");
    let told_by = |args: &[&str]| {
        let out = vega(&scene, args);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let told = told_by(&["clean"]);
    assert!(
        told.contains("docs: its session stays, since this Fleet"),
        "{told}"
    );
    assert!(
        told.contains("asks: stays, it has an open question"),
        "{told}"
    );
    assert!(told_by(&["clean", "--pace", "off"]).contains("off"));
    assert!(told_by(&["clean"]).contains("Clean up is off"));
    assert!(told_by(&["clean", "docs"]).contains("docs: its session is ending"));
    scene.client.reconcile().expect("the store reconciles");
    assert!(!is_awake(&scene, "docs"));
    told_by(&["clean", "docs"]);
    assert!(told_by(&["clean"]).contains("docs ended its session"));
}
