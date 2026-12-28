mod support;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use support::{
    ADAPTER, PATIENCE, Scene, fleet_bin, page, plan_folder, scene, soon, stand_in_named,
    write_settled,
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

    fn hold(&self, route: &str) -> Option<BufReader<TcpStream>> {
        self.hold_with(route, "")
    }

    fn hold_with(&self, route: &str, header: &str) -> Option<BufReader<TcpStream>> {
        let url = self.url();
        let (host, base) = url.strip_prefix("http://")?.split_once('/')?;
        let mut stream = TcpStream::connect(host).ok()?;
        stream.set_read_timeout(Some(PATIENCE)).ok()?;
        write!(
            stream,
            "GET /{base}{route} HTTP/1.1\r\nHost: {host}\r\n{header}\r\n"
        )
        .ok()?;
        let mut held = BufReader::new(stream);
        let mut status = String::new();
        held.read_line(&mut status).ok()?;
        status.contains(" 200 ").then_some(held)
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
                {"id": "queue", "question": "Queue", "anchor": "Queue", "options": [
                    {"key": "A", "label": "Table"}, {"key": "B", "label": "Streams"}]},
                {"id": "name", "question": "Queue", "options": []}]}),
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
fn the_window_learns_the_commands_the_agent_offers() {
    let scene = scene();
    let vega = start(&scene, |_| {});
    let state = vega.until("the commands", |state| state["commands"][1].is_object());
    assert_eq!(state["commands"][0]["name"], "status-digest");
}

#[test]
fn a_decision_block_of_a_plan_is_answered_by_its_id() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let block = r#"{"id": "large-exports", "question": "Above 50,000 rows?", "options": [{"key": "A", "label": "Refuse"}, {"key": "B", "label": "A job"}]}"#;
    let plan = format!("# Export\n\n```decision\n{block}\n```\n");
    fs::write(plan_folder(&scene, "exporter").join("plan.md"), plan).expect("the plan");
    for declared in [
        json!({"kind": "Artifact", "id": "plan", "title": "Export", "revision": 2,
            "source": {"path": "plan.md", "media": "text/markdown"}, "questions": ["gate-2"]}),
        json!({"kind": "Question", "id": "gate-2", "text": "The plan holds one decision."}),
    ] {
        scene
            .client
            .declare("exporter", &declared)
            .expect("declared");
    }
    let vega = start(&scene, |_| {});
    let asked = |plan: &Value| plan["question"] == "gate-2";
    let state = vega.until("the plan", |state| {
        state["plans"]
            .as_array()
            .is_some_and(|plans| plans.iter().any(asked))
    });
    let plans = state["plans"].as_array().expect("plans");
    let plan = plans.iter().find(|plan| asked(plan)).expect("the plan");
    assert_eq!(plan["items"][0]["id"], "large-exports");
    let (key, version) = (&plan["key"], &plan["version"]);
    vega.does(
        json!({"op": "pick", "plan": key, "version": version, "item": "large-exports", "key": "B"}),
    );
    vega.does(
        json!({"op": "send", "plan": key, "version": version, "answers": {"large-exports": "B"}}),
    );
    let told = scene.fleet(&["get", "task", "exporter"]);
    assert!(told.contains("large-exports: B"), "{told}");
}

#[test]
fn an_answer_to_an_older_text_of_a_question_is_neither_kept_nor_taken() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let ask = |text: &str| {
        let question = json!({"kind": "Question", "id": "gate-table", "text": text});
        let declared = scene.client.declare("exporter", &question);
        declared.expect("declared");
    };
    ask("1. Old table: A keep it, B drop it\n2. Name: A orders, B sales");
    let vega = start(&scene, |_| {});
    let find = |state: &Value| {
        let plans = state["plans"].as_array()?;
        let asked = plans.iter().find(|plan| plan["question"] == "gate-table")?;
        Some(asked.clone())
    };
    let state = vega.until("the question", |state| find(state).is_some());
    let before = find(&state).expect("the question");
    let pick = |plan: &Value| json!({"op": "pick", "plan": plan["key"], "version": plan["version"], "item": "1", "key": "A"});
    vega.does(pick(&before));
    ask("1. Old table: A drop it, B keep it\n2. Name: A orders, B sales");
    let state = vega.until("the new text", |state| {
        find(state).is_some_and(|plan| plan["version"] != before["version"])
    });
    let now = find(&state).expect("the question");
    assert_eq!(now["items"][0]["options"][0]["label"], "drop it");
    assert_eq!(now["picks"], json!({}));
    let (status, why) = vega.act(pick(&before));
    assert_eq!(status, 409, "{why}");
    vega.does(pick(&now));
}

#[test]
fn a_plan_being_read_stays_until_its_next_revision_is_whole() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let vega = start(&scene, |_| {});
    let revision = |state: &Value| state["plans"][0]["revision"].as_u64();
    let first = revision(&vega.until("the plan", |state| revision(state).is_some()));
    let next = first.expect("a revision") + 1;
    let folder = plan_folder(&scene, "exporter");
    fs::write(folder.join("plan.md"), "# Export, again\n").expect("the plan");
    let question = vega.state()["plans"][0]["question"].clone();
    let artifact = json!({"kind": "Artifact", "id": "plan", "title": "Export", "revision": next,
        "source": {"path": "plan.md", "media": "text/markdown"}, "questions": [question]});
    scene
        .client
        .declare("exporter", &artifact)
        .expect("declared");
    let state = vega.until("the plan being changed", |state| {
        state["plans"][0]["changing"] == true
    });
    let (key, version) = (&state["plans"][0]["key"], &state["plans"][0]["version"]);
    let pick = json!({"op": "pick", "plan": key, "version": version, "item": "queue", "key": "A"});
    let (status, why) = vega.act(pick);
    assert_eq!(status, 409, "{why}");
    vega.until("the next revision", |state| {
        let seen = revision(state);
        assert!(seen.is_some(), "the plan left the window");
        seen == Some(next)
    });
}

#[test]
fn the_answers_of_a_plan_reach_fleet_by_id_in_one_answer() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let vega = start(&scene, |_| {});
    let state = vega.until("the plan", |state| state["plans"][0]["task"] == "exporter");
    let key = state["plans"][0]["key"].clone();
    let version = state["plans"][0]["version"].clone();
    let (status, plan) = vega
        .ask("GET", &format!("plan/{}", key.as_str().expect("a key")), "")
        .expect("vega answers");
    assert_eq!(status, 200);
    assert!(plan.contains("Jobs wait in a table."), "{plan}");

    vega.does(json!({"op": "pick", "plan": key, "version": version, "item": "queue", "key": "B"}));
    let (status, why) =
        vega.act(json!({"op": "send", "plan": key, "version": version, "answers": {"queue": "B"}}));
    assert_eq!(status, 409, "one decision is still open: {why}");
    vega.does(json!({"op": "own", "plan": key, "version": version, "item": "name", "text": "call it\noutbox, please"}));
    let (status, why) = vega.act(
        json!({"op": "send", "plan": key, "version": version, "answers": {"queue": "A", "name": "call it outbox, please"}}),
    );
    assert_eq!(status, 409, "what was shown is not what is kept: {why}");
    vega.does(
        json!({"op": "send", "plan": key, "version": version, "answers": {"queue": "B", "name": "call it outbox, please"}}),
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

#[test]
fn the_window_page_is_whole_and_takes_code_only_from_vega() {
    let scene = scene();
    let vega = start(&scene, |_| {});
    let url = vega.url();
    let get = |route: &str| page(&url, "GET", route, "").expect("an answer");
    let index = get("");
    let policy = index
        .head
        .lines()
        .find_map(|line| line.strip_prefix("Content-Security-Policy: "))
        .expect("a policy");
    assert!(policy.starts_with("default-src 'none'; script-src 'self'; style-src 'self'"));
    let pictures = policy.split("img-src ").nth(1).expect("pictures");
    assert!(pictures.starts_with("http://127.0.0.1:"), "{policy}");
    assert!(!url.starts_with(pictures.split(';').next().expect("an origin")));
    assert!(
        policy.contains("frame-src http://*.localhost:*;"),
        "{policy}"
    );
    for asset in ["style.css", "app.js"] {
        assert!(index.body.contains(asset), "{asset}");
        assert_eq!(get(asset).status, 200, "{asset}");
    }
}

#[test]
fn a_page_of_a_worker_has_an_address_for_as_long_as_the_window_shows_it() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let page = plan_folder(&scene, "exporter").join("mock.html");
    write_settled(&page, "<h1>Mock-up</h1>");
    let declared = json!({"kind": "Artifact", "id": "mock", "title": "Mock-up", "revision": 1,
        "source": {"path": "mock.html"}});
    let told = scene.client.declare("exporter", &declared);
    told.expect("the page is declared");
    let vega = start(&scene, |_| {});
    let mut held = soon("the page", || vega.hold("page/exporter/mock/1"));
    let mut line = String::new();
    while !line.starts_with("data: ") {
        line.clear();
        assert!(held.read_line(&mut line).expect("a line") > 0, "no address");
    }
    let told: Value = serde_json::from_str(line.trim_start_matches("data: ")).expect("JSON");
    let address = told["url"].as_str().expect("an address");
    let host = address.trim_start_matches("http://").trim_end_matches('/');
    let port = host.rsplit(':').next().expect("a port").to_owned();
    let listens = || TcpStream::connect(format!("127.0.0.1:{port}")).is_ok();
    assert!(host.contains(".localhost:"), "{address}");
    assert!(listens());
    let mut browser = TcpStream::connect(format!("127.0.0.1:{port}")).expect("it is served");
    write!(browser, "GET /held HTTP/1.1\r\nHost: {host}\r\n\r\n").expect("asked");
    let mut first = [0; 12];
    browser.read_exact(&mut first).expect("an answer");
    assert_eq!(&first, b"HTTP/1.1 200");
    drop(held);
    thread::sleep(Duration::from_secs(1));
    assert!(listens(), "a browser still reads it");
    drop(browser);
    soon("the port closed", || (!listens()).then_some(()));
    for wrong in ["page/exporter/plan/1", "page/exporter/mock/2", "page/mock"] {
        assert_eq!(vega.ask("GET", wrong, "").expect("an answer").0, 404);
    }
}

fn told(held: &mut BufReader<TcpStream>) -> Value {
    let mut line = String::new();
    while !line.starts_with("data: ") {
        line.clear();
        assert!(held.read_line(&mut line).expect("a line") > 0, "no address");
    }
    serde_json::from_str(line.trim_start_matches("data: ")).expect("JSON")
}

#[test]
fn stop_ends_what_a_browser_shows_and_a_reconnection_allows_nothing() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let folder = plan_folder(&scene, "exporter").join("map");
    fs::create_dir_all(&folder).expect("a folder");
    write_settled(&folder.join("index.html"), "<p>map</p>");
    write_settled(
        &folder.join("vega.json"),
        r#"{"reach": ["api.example.com"]}"#,
    );
    let declared = json!({"kind": "Artifact", "id": "map", "title": "Map", "revision": 1,
        "source": {"path": "map"}});
    scene
        .client
        .declare("exporter", &declared)
        .expect("declared");
    let vega = start(&scene, |_| {});
    let mut allowed = soon("the page", || vega.hold("page-for-task/exporter/map/1"));
    let opened = told(&mut allowed);
    assert_eq!(opened["reaches"], json!(["api.example.com"]));
    let host = opened["url"].as_str().expect("an address");
    let host = host
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_owned();
    let port = host.rsplit(':').next().expect("a port").to_owned();
    let mut browser = TcpStream::connect(format!("127.0.0.1:{port}")).expect("it is served");
    write!(browser, "GET /held HTTP/1.1\r\nHost: {host}\r\n\r\n").expect("asked");
    thread::sleep(Duration::from_secs(1));

    let mut stopped = vega.hold("page-never/exporter/map/1").expect("an answer");
    assert_eq!(told(&mut stopped)["asks"], json!(["api.example.com"]));
    soon("the allowed address closed", || {
        TcpStream::connect(format!("127.0.0.1:{port}"))
            .is_err()
            .then_some(())
    });
    let again = "page-for-task/exporter/map/1";
    let mut again = vega
        .hold_with(again, "Last-Event-ID: 1\r\n")
        .expect("an answer");
    assert_eq!(told(&mut again)["reaches"], json!([]));
}

#[test]
fn a_document_without_a_question_is_read_from_its_copy() {
    let scene = scene();
    asks_about_its_plan(&scene);
    let vega = start(&scene, |_| {});
    vega.until("the copy", |state| {
        !state["artifacts"][0]["copies"][0].is_null()
    });
    let (status, body) = vega
        .ask("GET", "document/exporter/plan", "")
        .expect("an answer");
    assert_eq!(status, 200);
    assert!(body.contains("Jobs wait in a table."), "{body}");
    for wrong in ["document/exporter/other", "document/../plan"] {
        assert_eq!(vega.ask("GET", wrong, "").expect("an answer").0, 404);
    }
}
