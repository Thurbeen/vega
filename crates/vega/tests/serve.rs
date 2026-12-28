mod support;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use serde_json::{Value, json};
use support::{
    ADAPTER, PATIENCE, Scene, fleet_bin, plan_folder, scene, soon, stand_in_named, write_settled,
};

const PLAN: &str = "# Export\n\n## Queue\n\nJobs wait in a table.\n";

struct Vega {
    child: Child,
    home: PathBuf,
}

impl Drop for Vega {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(scene: &Scene, change: impl FnOnce(&mut Command)) -> Vega {
    let bin = scene.dir.path().join("bin");
    fs::create_dir_all(&bin).expect("a folder for programs");
    for name in ["claude", ADAPTER] {
        stand_in_named(&bin, name);
    }
    let home = scene.home("home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_vega"));
    command
        .args(["--agent", "claude", "serve"])
        .env("PATH", &bin)
        .env("FLEET_BIN", fleet_bin())
        .env("FLEET_CONFIG", scene.client.config())
        .env("VEGA_HOME", &home)
        .env("VEGA_TEST_OUT", scene.dir.path().join("heard.jsonl"))
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .env_remove("FLEET_SIGNAL_FILE")
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    change(&mut command);
    let child = command.spawn().expect("vega serve starts");
    Vega { child, home }
}

impl Vega {
    fn url(&self) -> String {
        soon("the window's address", || {
            fs::read_to_string(self.home.join("window-url"))
                .ok()
                .map(|url| url.trim().to_owned())
                .filter(|url| !url.is_empty())
        })
    }

    fn ask(&self, method: &str, route: &str, body: &str) -> Option<(u16, String)> {
        let url = self.url();
        let (host, base) = url.strip_prefix("http://")?.split_once('/')?;
        let mut stream = TcpStream::connect(host).ok()?;
        stream.set_read_timeout(Some(PATIENCE)).ok()?;
        let request = format!(
            "{method} /{base}{route} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).ok()?;
        let mut all = String::new();
        stream.read_to_string(&mut all).ok()?;
        let (head, body) = all.split_once("\r\n\r\n")?;
        Some((head.split(' ').nth(1)?.parse().ok()?, body.to_owned()))
    }

    fn state(&self) -> Value {
        let (status, body) = self.ask("GET", "state", "").expect("vega answers");
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).expect("the state is JSON")
    }

    fn until(&self, what: &str, seen: impl Fn(&Value) -> bool) -> Value {
        soon(what, || Some(self.state()).filter(|state| seen(state)))
    }

    fn act(&self, action: Value) -> (u16, String) {
        self.ask("POST", "act", &action.to_string())
            .expect("vega answers")
    }

    fn does(&self, action: Value) {
        let (status, why) = self.act(action.clone());
        assert_eq!(status, 204, "{action}: {why}");
    }
}

fn says(state: &Value, who: &str, text: &str) -> bool {
    state["log"].as_array().is_some_and(|log| {
        log.iter().any(|entry| {
            entry["who"] == who && entry["text"].as_str().is_some_and(|t| t.contains(text))
        })
    })
}

fn asks_about_its_plan(scene: &Scene) {
    let tasks = scene.client.tasks().expect("tasks");
    let vega = tasks
        .iter()
        .find(|task| task.name() == "vega")
        .expect("vega");
    let uid = &vega.metadata.uid;
    scene.client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": "exporter", "labels": {"gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": uid}},
            "spec": {"harness": "claude", "brief": "Invented.", "workspace": [], "dispatch": true}}))
        .expect("a worker");
    scene.client.reconcile().expect("the store reconciles");
    write_settled(&plan_folder(scene, "exporter").join("plan.md"), PLAN);
    scene
        .client
        .declare(
            "exporter",
            &json!({"kind": "Artifact", "id": "plan", "title": "Export", "revision": 1,
                "source": {"path": "plan.md", "media": "text/markdown"}, "questions": ["gate-1"]}),
        )
        .expect("the plan is declared");
    scene
        .client
        .declare(
            "exporter",
            &json!({"kind": "Question", "id": "gate-1", "text": "see the plan", "items": [
                {"id": "queue", "title": "Queue", "anchor": "Queue", "options": [
                    {"key": "A", "label": "Table"}, {"key": "B", "label": "Streams"}]},
                {"id": "name", "title": "Queue", "options": []}]}),
        )
        .expect("the question is declared");
}

#[test]
fn a_conversation_runs_over_the_window_address_and_waits_its_turn() {
    let scene = scene();
    let vega = start(&scene, |_| {});
    vega.until("the agent", |state| state["agent"] == "ready");
    vega.does(json!({"op": "say", "text": "first"}));
    let asked = vega.until("a permission request", |state| {
        state["requests"]
            .as_array()
            .is_some_and(|all| !all.is_empty())
    });
    assert_eq!(asked["busy"], true);
    vega.does(json!({"op": "say", "text": "second"}));
    let queued = vega.until("the queued message", |state| {
        state["queued"][0]["text"] == "second"
    });
    assert!(!says(&queued, "you", "second"), "{queued}");

    let id = asked["requests"][0]["id"].clone();
    vega.does(json!({"op": "decide", "id": id, "verdict": "once"}));
    let after = vega.until("the second turn", |state| says(state, "you", "second"));
    assert!(says(&after, "vega", "done"), "{after}");
    assert!(after["queued"].as_array().is_some_and(Vec::is_empty));
}

#[test]
fn the_answers_of_a_plan_reach_fleet_by_id_in_one_answer() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let vega = start(&scene, |_| {});
    let state = vega.until("the plan", |state| state["plans"][0]["task"] == "exporter");
    let key = state["plans"][0]["key"].clone();
    let (status, plan) = vega
        .ask("GET", &format!("plan/{}", key.as_str().expect("a key")), "")
        .expect("vega answers");
    assert_eq!(status, 200);
    assert!(plan.contains("Jobs wait in a table."), "{plan}");

    vega.does(json!({"op": "pick", "plan": key, "item": "queue", "key": "B"}));
    let (status, why) = vega.act(json!({"op": "send", "plan": key, "answers": {"queue": "B"}}));
    assert_eq!(status, 409, "one decision is still open: {why}");
    vega.does(json!({"op": "own", "plan": key, "item": "name", "text": "call it\noutbox, please"}));
    let (status, why) = vega.act(
        json!({"op": "send", "plan": key, "answers": {"queue": "A", "name": "call it outbox, please"}}),
    );
    assert_eq!(status, 409, "what was shown is not what is kept: {why}");
    vega.does(
        json!({"op": "send", "plan": key, "answers": {"queue": "B", "name": "call it outbox, please"}}),
    );
    let worker = scene.fleet(&["get", "task", "exporter"]);
    assert!(
        worker.contains("queue: B\\nname: call it outbox, please"),
        "{worker}"
    );
    vega.until("no plan", |state| {
        state["plans"].as_array().is_some_and(Vec::is_empty)
    });
}

#[test]
fn a_second_serve_on_one_home_and_one_outside_its_task_are_refused() {
    let scene = scene();
    let torn = scene.home("home").join("pages").join(".taking-left");
    fs::create_dir_all(&torn).expect("a copy cut short");
    let first = start(&scene, |_| {});
    first.url();
    let mut second = start(&scene, |command| {
        command.stderr(Stdio::piped());
    });
    let ended = soon("the second one to end", || {
        second.child.try_wait().expect("a status")
    });
    assert!(!ended.success());
    let mut why = String::new();
    second
        .child
        .stderr
        .take()
        .expect("its words")
        .read_to_string(&mut why)
        .expect("text");
    assert!(why.contains("already runs on this home"), "{why}");
    assert!(!torn.exists(), "the first serve swept it");
}

#[test]
fn stopping_vega_takes_its_address_away() {
    let scene = scene();
    let mut vega = start(&scene, |_| {});
    vega.url();
    #[cfg(unix)]
    {
        let pid = rustix::process::Pid::from_child(&vega.child);
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).expect("a signal");
        let ended = soon("the end", || vega.child.try_wait().expect("a status"));
        assert!(ended.success(), "{ended:?}");
        assert!(!vega.home.join("window-url").exists());
    }
    #[cfg(not(unix))]
    let _ = vega.child.kill();
}

#[test]
fn an_answer_given_outside_the_window_closes_the_plan_in_it() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let vega = start(&scene, |_| {});
    vega.until("the plan", |state| state["plans"][0]["task"] == "exporter");
    scene.fleet(&["send", "exporter", "--answers=gate-1", "--", "queue: A"]);
    vega.until("no plan", |state| {
        state["plans"].as_array().is_some_and(Vec::is_empty)
    });
}

#[cfg(unix)]
#[test]
fn vega_asks_fleet_nothing_while_nothing_changes() {
    use std::os::unix::fs::PermissionsExt;
    let scene = scene();
    asks_about_its_plan(&scene);
    let (wrapper, calls) = (scene.home("counted-fleet"), scene.home("calls"));
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\nexec '{}' \"$@\"\n",
        calls.display(),
        std::path::Path::new(&fleet_bin()).display()
    );
    std::fs::write(&wrapper, script).expect("a wrapper around fleet");
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755))
        .expect("the wrapper runs");
    let vega = start(&scene, |command| {
        command.env("FLEET_BIN", &wrapper);
    });
    vega.until("the plan", |state| state["plans"][0]["task"] == "exporter");
    let asked = || std::fs::read_to_string(&calls).expect("the calls");
    let before = asked();
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(asked(), before);
}
