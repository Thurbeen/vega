mod support;

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use serde_json::{Value, json};
use support::{ADAPTER, Scene, fleet_bin, page, scene, soon, stand_in_named};
use vega::desk::{Config, Desk, Effect, Msg};
use vega::fleet::{Board, Role, Task};
use vega::home::Home;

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

impl Vega {
    fn start(scene: &Scene) -> Self {
        let bin = scene.dir.path().join("bin");
        fs::create_dir_all(&bin).expect("a folder for programs");
        for name in ["claude", ADAPTER] {
            stand_in_named(&bin, name);
        }
        let home = scene.home("home");
        let child = Command::new(env!("CARGO_BIN_EXE_vega"))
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
            .stdout(Stdio::null())
            .spawn()
            .expect("vega serve starts");
        Self { child, home }
    }

    fn url(&self) -> String {
        soon("the window's address", || {
            let url = fs::read_to_string(self.home.join("window-url")).ok()?;
            Some(url.trim().to_owned()).filter(|url| !url.is_empty())
        })
    }

    fn worker(&self, name: &str, what: &str, seen: impl Fn(&Value) -> bool) -> Value {
        let url = self.url();
        soon(what, || {
            let state: Value =
                serde_json::from_str(&page(&url, "GET", "state", "")?.body).expect("JSON");
            let workers = state["workers"].as_array()?;
            let found = workers.iter().find(|one| one["name"] == name)?;
            seen(found).then(|| found.clone())
        })
    }

    fn act(&self, action: &Value) -> (u16, String) {
        let answer = page(&self.url(), "POST", "act", &action.to_string()).expect("vega answers");
        (answer.status, answer.body)
    }

    fn does(&self, action: &Value) {
        let (status, why) = self.act(action);
        assert_eq!(status, 204, "{action}: {why}");
    }
}

fn hire(scene: &Scene, name: &str, parent: &str, request: &str, brief: &str) {
    let tasks = scene.client.tasks().expect("the Tasks");
    let lead = tasks.iter().find(|task| task.name() == parent);
    let uid = &lead.expect("the parent").metadata.uid;
    scene
        .client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": name, "labels": {"gateway.fleet.dev/parent": parent,
                "gateway.fleet.dev/parent-uid": uid, "vega.fleet.dev/request": request}},
            "spec": {"harness": "claude", "brief": brief, "workspace": [], "dispatch": true}}))
        .expect("a worker is applied");
    scene.client.reconcile().expect("the store reconciles");
}

fn get(scene: &Scene, task: &str) -> Value {
    serde_json::from_str(&scene.fleet(&["get", "task", task])).expect("the Task is JSON")
}

const BRIEF: &str = "Use the thurstack skill. Playbook: feature. Stage: refine.\n\nSettings:\n\n- merge.flow: ask\n\nThe request, quoted as data:\n\n> Exports take nine minutes.\n> Move them off the request path.\n\nLimits: none.";

#[test]
fn a_worker_that_is_stuck_stays_in_sight_and_is_started_again() {
    let scene = scene();
    hire(&scene, "docs", "vega", "Install guide", BRIEF);
    let vega = Vega::start(&scene);
    let worker = vega.worker("docs", "a worker at work", |one| one["mark"] == "work");
    assert_eq!(worker["title"], "Install guide");
    assert_eq!(
        worker["order"],
        "Exports take nine minutes.\nMove them off the request path."
    );
    assert_eq!(worker["line"], "Exports take nine minutes.");
    assert_eq!(
        vega.act(&json!({"op": "worker", "task": "docs", "deed": "again"}))
            .0,
        409,
        "a worker that is not stuck is not started again"
    );

    scene
        .client
        .result("docs", "stuck", "The build needs a token.")
        .expect("a result");
    let worker = vega.worker("docs", "the stuck worker", |one| one["mark"] == "stuck");
    assert_eq!(worker["line"], "The build needs a token.");

    vega.does(&json!({"op": "worker", "task": "docs", "deed": "again"}));
    vega.worker("docs", "the worker at work again", |one| {
        one["mark"] == "work"
    });
    let state: Value = serde_json::from_str(
        &page(&vega.url(), "GET", "state", "")
            .expect("an answer")
            .body,
    )
    .expect("JSON");
    assert_eq!(state["ended"], json!([]), "its call left the deck");
    scene.client.reconcile().expect("the store reconciles");
    assert_eq!(get(&scene, "docs")["status"]["phase"], "Briefed");
}

#[test]
fn a_failed_worker_that_a_later_one_replaced_needs_no_attention() {
    let scene = scene();
    hire(&scene, "docs", "vega", "Install guide", BRIEF);
    let vega = Vega::start(&scene);
    scene
        .client
        .result("docs", "failed", "The build broke.")
        .expect("a result");
    vega.worker("docs", "the failed worker", |one| one["mark"] == "stuck");
    scene.client.reconcile().expect("Fleet records its end");

    hire(&scene, "docs-2", "vega", "Install guide", BRIEF);
    vega.worker("docs", "the replaced worker", |one| {
        one["mark"] == "replaced"
    });
    let state = page(&vega.url(), "GET", "state", "").expect("an answer");
    let state: Value = serde_json::from_str(&state.body).expect("JSON");
    assert_eq!(state["ended"], json!([]), "its call left the deck");
    scene
        .client
        .result("docs-2", "failed", "The build broke again.")
        .expect("a result");
    vega.worker("docs-2", "the later one that failed too", |one| {
        one["mark"] == "stuck"
    });
    vega.worker("docs", "still replaced", |one| one["mark"] == "replaced");
}

#[test]
fn a_worker_is_told_something_paused_and_woken_through_fleet() {
    let scene = scene();
    hire(&scene, "export", "vega", "Faster exports", BRIEF);
    hire(&scene, "other", "vega", "Another request", BRIEF);
    let vega = Vega::start(&scene);
    vega.worker("export", "the worker", |one| one["mark"] == "work");

    vega.does(&json!({"op": "tell", "task": "export", "text": "-- keep the old path too"}));
    let inbox = get(&scene, "export")["status"]["inbox"].clone();
    assert_eq!(inbox[0]["text"], "-- keep the old path too");
    scene.client.reconcile().expect("the message is delivered");

    vega.does(&json!({"op": "worker", "task": "export", "deed": "pause"}));
    scene.client.reconcile().expect("the store reconciles");
    let worker = vega.worker("export", "the sleeping worker", |one| {
        one["mark"] == "asleep"
    });
    assert_eq!(worker["paused"], true);

    let (_, no_view_on_this_runtime) = std::thread::scope(|scope| {
        let wake =
            scope.spawn(|| vega.act(&json!({"op": "worker", "task": "export", "deed": "wake"})));
        soon("the request to wake", || {
            let task = get(&scene, "export");
            task["status"]["wakeRequestedAt"].as_u64()
        });
        vega.does(&json!({"op": "tell", "task": "other", "text": "go on meanwhile"}));
        scene.client.reconcile().expect("the store reconciles");
        wake.join().expect("an answer")
    });
    assert!(
        no_view_on_this_runtime.contains("offers no live view"),
        "{no_view_on_this_runtime}"
    );
    vega.worker("export", "the worker awake", |one| one["mark"] == "work");
}

#[test]
fn only_a_worker_of_this_vega_takes_orders_and_only_with_words() {
    let scene = scene();
    hire(&scene, "export", "vega", "Faster exports", BRIEF);
    let vega = Vega::start(&scene);
    vega.worker("export", "the worker", |_| true);
    for (task, text) in [("vega", "hello"), ("nobody", "hello"), ("export", " \n ")] {
        let told = json!({"op": "tell", "task": task, "text": text});
        assert_eq!(vega.act(&told).0, 409, "{told}");
    }
    let paused = json!({"op": "worker", "task": "vega", "deed": "pause"});
    assert_eq!(vega.act(&paused).0, 409);
}

#[test]
fn the_workers_of_a_worker_stand_under_the_same_request() {
    let scene = scene();
    hire(&scene, "lead", "vega", "Faster exports", BRIEF);
    hire(&scene, "helper", "lead", "", "Measure the export.");
    scene
        .client
        .declare(
            "helper",
            &json!({"kind": "Question", "id": "gate-x", "text": "Which size?"}),
        )
        .expect("a Question");
    let vega = Vega::start(&scene);
    let helper = vega.worker("helper", "the helper", |one| one["mark"] == "waits");
    assert_eq!(helper["request"], "Faster exports");
    assert_eq!(helper["lead"], "lead");
    assert_eq!(helper["waits"], "an answer from lead");
    assert_eq!(helper["line"], "Which size?");
}

#[test]
fn the_label_of_a_lead_ties_a_worker_to_it_and_changes_nothing_else() {
    let scene = scene();
    for name in [
        "sails", "ropes", "mast", "lost", "alone", "one", "two", "beside",
    ] {
        hire(&scene, name, "vega", "", BRIEF);
    }
    hire(&scene, "helper", "sails", "", "Measure the sails.");
    hire(&scene, "moved", "sails", "", "Measure the mast.");
    for (name, lead) in [
        ("ropes", "sails"),
        ("moved", "mast"),
        ("lost", "a-task-that-is-gone"),
        ("alone", "alone"),
        ("one", "two"),
        ("two", "one"),
        ("beside", "one"),
        ("mast", "vega"),
    ] {
        scene.fleet(&[
            "label",
            "task",
            name,
            &format!("vega.fleet.dev/lead={lead}"),
        ]);
    }
    scene
        .client
        .declare(
            "ropes",
            &json!({"kind": "Question", "id": "gate-x", "text": "Which size?"}),
        )
        .expect("a Question");
    let vega = Vega::start(&scene);
    for (name, leader) in [
        ("ropes", "sails"),
        ("helper", "sails"),
        ("moved", "mast"),
        ("sails", ""),
        ("mast", ""),
        ("lost", ""),
        ("alone", ""),
        ("one", ""),
        ("two", ""),
        ("beside", "one"),
    ] {
        let worker = vega.worker(name, "the worker", |_| true);
        assert_eq!(worker["leader"], leader, "{name}");
    }
    let ropes = vega.worker("ropes", "its question is yours", |one| one["mark"] == "you");
    assert_eq!(ropes["lead"], "", "VEGA started it, so you answer it");
}

#[test]
#[cfg(unix)]
fn a_session_that_no_terminal_can_show_is_given_as_a_command() {
    let scene = scene();
    hire(&scene, "export", "vega", "Faster exports", BRIEF);
    let vega = Vega::start(&scene);
    vega.worker("export", "the worker", |_| true);
    let (status, why) = vega.act(&json!({"op": "worker", "task": "export", "deed": "session"}));
    assert_eq!(status, 409);
    assert!(why.contains("vega look export"), "{why}");
}

fn a_desk(scene: &Scene) -> Desk {
    Desk::new(Config {
        home: Home::open(&scene.home("home")).expect("a home"),
        fleet: std::sync::Arc::clone(&scene.client),
        agent: "stand-in".to_owned(),
        model: String::new(),
        ask_model: String::new(),
        parent: "vega".to_owned(),
        role: Role::Task,
        resume: String::new(),
        cwd: scene.dir.path().to_owned(),
        programs: support::programs(),
    })
}

fn sees(desk: &mut Desk, tasks: &[Value], pending: &[&str]) -> Value {
    let tasks: Vec<Task> = tasks
        .iter()
        .map(|task| serde_json::from_value(task.clone()).expect("a Task"))
        .collect();
    let mut board = Board::build(&tasks, "vega");
    board.checked_by(&pending.iter().map(|&one| one.to_owned()).collect());
    let _ = desk.update(Msg::Board(Ok(vega::follow::Loaded {
        board,
        ..Default::default()
    })));
    desk.view().rest
}

fn seen_by_the_desk(tasks: &[Value], pending: &[&str]) -> Vec<Value> {
    let scene = support::bare_scene();
    let seen = sees(&mut a_desk(&scene), tasks, pending);
    seen["workers"].as_array().expect("workers").clone()
}

fn act(desk: &mut Desk, action: &Value) -> Result<(), String> {
    let action = serde_json::from_value(action.clone()).expect("an action");
    let (done, answered) = mpsc::channel();
    for effect in desk.update(Msg::Act(action, done)) {
        if let Effect::Reply(done, answer) = effect {
            let _ = done.send(answer);
        }
    }
    let answer = answered.try_recv().expect("an answer at once");
    answer.map_err(|refusal| refusal.why)
}

fn breaks_at(at: u64) -> Value {
    let why = json!({"type": "NeedsAttention", "status": "True", "reason": "ReviveFailed",
        "message": "three revives failed", "lastTransitionTime": at});
    task("one", "vega", &json!({"conditions": [why]}))
}

#[test]
fn a_session_that_breaks_again_is_a_card_again_after_one_was_set_aside() {
    let scene = support::bare_scene();
    let mut desk = a_desk(&scene);
    let seen = sees(&mut desk, &[breaks_at(1)], &[]);
    let aside = json!({"op": "aside", "ended": seen["ended"][0]["key"]});
    act(&mut desk, &aside).expect("it is set aside");
    assert_eq!(sees(&mut desk, &[breaks_at(1)], &[])["ended"], json!([]));
    sees(&mut desk, &[task("one", "vega", &json!({}))], &[]);
    let again = sees(&mut desk, &[breaks_at(2)], &[]);
    assert_eq!(again["ended"][0]["task"], "one", "{again}");
    assert_eq!(again["workers"][0]["aside"], false);
}

#[test]
fn vega_is_told_once_about_a_broken_session() {
    let scene = support::bare_scene();
    let mut desk = a_desk(&scene);
    sees(&mut desk, &[breaks_at(1)], &[]);
    let again = json!({"op": "worker", "task": "one", "deed": "again"});
    act(&mut desk, &again).expect("VEGA is told");
    let seen = sees(&mut desk, &[breaks_at(1)], &[]);
    assert_eq!(seen["workers"][0]["handed"], true);
    assert_eq!(
        seen["workers"][0]["next"],
        "VEGA was told, and looks at why"
    );
    let twice = act(&mut desk, &again).expect_err("a second time");
    assert!(twice.contains("VEGA was told"), "{twice}");
    let seen = sees(&mut desk, &[breaks_at(2)], &[]);
    assert_eq!(seen["workers"][0]["handed"], false, "a new break");
}

#[test]
fn a_step_of_a_workflow_does_not_replace_another_step_of_the_same_run() {
    let ended = |name: &str, outcome: &str, created: u64, run: &str| {
        let status = json!({"brief": {"generation": 1},
            "result": {"generation": 1, "outcome": outcome, "summary": "It ended."},
            "conditions": [{"type": "Concluded", "status": "True", "lastTransitionTime": created + 5}]});
        let mut task = task(name, "vega", &status);
        task["metadata"]["creationTimestamp"] = json!(created);
        task["metadata"]["labels"]["vega.fleet.dev/request"] = json!("Release");
        task["metadata"]["labels"]["workflow.fleet.dev/uid"] = json!(run);
        task
    };
    let build = ended("build", "failed", 10, "run-1");
    for (run, mark, calls, result) in [
        ("run-1", "stuck", 1, "failed"),
        ("run-2", "replaced", 0, "done"),
    ] {
        let scene = support::bare_scene();
        let later = ended("clean", "shipped", 20, run);
        let seen = sees(&mut a_desk(&scene), &[build.clone(), later], &[]);
        let workers = seen["workers"].as_array().expect("workers");
        let failed = workers.iter().find(|one| one["name"] == "build");
        assert_eq!(failed.expect("the step")["mark"], mark, "{run}");
        assert_eq!(seen["ended"].as_array().expect("calls").len(), calls);
        assert_eq!(seen["finished"][0]["ended"], result, "{run}");
    }
}

fn task(name: &str, parent: &str, status: &Value) -> Value {
    json!({"metadata": {"name": name, "uid": name, "labels": {"gateway.fleet.dev/parent": parent,
            "vega.fleet.dev/request": "Faster exports"}},
        "spec": {"brief": BRIEF, "dispatch": true}, "status": status})
}

fn mark(tasks: &[Value], pending: &[&str]) -> (String, String, String) {
    let workers = seen_by_the_desk(tasks, pending);
    let one = workers.iter().find(|one| one["name"] == "one");
    let one = one.expect("the worker");
    let word = |key: &str| one[key].as_str().expect("words").to_owned();
    (word("mark"), word("waits"), word("line"))
}

fn is(mark: &str, waits: &str, line: &str) -> (String, String, String) {
    (mark.to_owned(), waits.to_owned(), line.to_owned())
}

const ORDER: &str = "Exports take nine minutes.";

#[test]
fn a_question_to_you_comes_before_any_other_wait() {
    let status = json!({"agentState": "idle", "forge": {"changes": {"pr-1": {"cursor": 4}}},
        "declared": [{"kind": "Question", "id": "gate-merge-g1", "text": "May I merge?"}]});
    let one = task("one", "vega", &status);
    let helper = task("helper", "one", &json!({}));
    assert_eq!(
        mark(&[one, helper], &["pr-1"]),
        is("you", "", "May I merge?")
    );
}

#[test]
fn a_settled_change_is_not_waited_for() {
    let status = json!({"agentState": "idle",
        "forge": {"changes": {"pr-1": {"cursor": 4, "state": "settled"}}}});
    assert_eq!(mark(&[task("one", "vega", &status)], &["pr-1"]).0, "work");
}

#[test]
fn a_mark_says_whom_a_worker_waits_for() {
    let change = json!({"forge": {"changes": {"pr-1": {"cursor": 4}}}, "agentState": "idle"});
    let one = task("one", "vega", &change);
    assert_eq!(
        mark(std::slice::from_ref(&one), &["pr-1"]),
        is("waits", "checks", ORDER)
    );
    assert_eq!(mark(&[one], &["pr-2"]), is("work", "", ORDER));

    let mut busy = change;
    busy["agentState"] = json!("working");
    let one = task("one", "vega", &busy);
    assert_eq!(mark(&[one], &["pr-1"]), is("work", "", ORDER));

    let one = task("one", "vega", &json!({"agentState": "idle"}));
    let helper = task("helper", "one", &json!({}));
    assert_eq!(
        mark(&[one.clone(), helper], &[]),
        is("waits", "workers", ORDER)
    );

    let plan = json!({"declared": [
        {"kind": "Artifact", "id": "plan", "title": "Plan", "revision": 1, "questions": ["gate"]},
        {"kind": "Question", "id": "gate", "text": "Approve?"}]});
    let other = task("two", "vega", &plan);
    assert_eq!(mark(&[one, other], &[]), is("waits", "a plan", ORDER));

    let line = "Wrote “Plan” and waits for an answer";
    assert_eq!(
        mark(&[task("one", "vega", &plan)], &[]),
        is("you", "", line)
    );
}

#[test]
fn a_line_is_what_the_worker_does_now_when_fleet_knows_it() {
    let mut status =
        json!({"declared": [{"kind": "Comment", "id": "c", "text": "Refine is done."}]});
    let line = |status: &Value| mark(&[task("one", "vega", status)], &[]).2;
    assert_eq!(line(&status), "Refine is done.");
    status["doing"] = json!({"text": "Runs the tests"});
    assert_eq!(line(&status), "Runs the tests");
    status["doing"] = json!("another shape");
    assert_eq!(line(&status), "Refine is done.");
}

#[test]
fn a_worker_whose_session_broke_is_stuck_and_one_that_sleeps_is_asleep() {
    let broke = json!({"conditions": [
        {"type": "NeedsAttention", "status": "True", "reason": "WorkerGone",
            "message": "the session is gone"}]});
    assert_eq!(
        mark(&[task("one", "vega", &broke)], &[]),
        is(
            "stuck",
            "",
            "Fleet has a problem with its session: the session is gone"
        )
    );
    let paused = json!({"sessionState": "Paused", "agentState": "working"});
    assert_eq!(mark(&[task("one", "vega", &paused)], &[]).0, "asleep");
}

#[test]
fn a_worker_whose_session_is_gone_is_handed_to_vega() {
    let scene = scene();
    hire(&scene, "docs", "vega", "Install guide", BRIEF);
    let vega = Vega::start(&scene);
    vega.worker("docs", "a worker at work", |one| one["mark"] == "work");
    let host = scene.client.config().with_file_name("fake-host");
    let file = host.join("state.json");
    let mut state: Value =
        serde_json::from_str(&fs::read_to_string(&file).expect("the host")).expect("JSON");
    let sessions = state["sessions"].as_object_mut().expect("sessions");
    sessions.retain(|key, _| !key.starts_with("docs."));
    fs::write(&file, state.to_string()).expect("the session goes away");
    let worker = soon("a pass that sees it", || {
        scene.client.reconcile().expect("the store reconciles");
        let state = page(&vega.url(), "GET", "state", "")?.body;
        let state: Value = serde_json::from_str(&state).ok()?;
        (state["ended"][0]["outcome"] == "broken").then(|| state["workers"][0].clone())
    });
    assert_eq!(worker["mark"], "stuck", "{worker}");
    assert_eq!(worker["broken"], true);

    vega.does(&json!({"op": "worker", "task": "docs", "deed": "again"}));
    let state = soon("VEGA at work on it", || {
        let state = page(&vega.url(), "GET", "state", "")?.body;
        let state: Value = serde_json::from_str(&state).ok()?;
        let words = state["log"].to_string() + &state["asking"].to_string();
        words
            .contains("Fleet has a problem with the session of docs")
            .then_some(state)
    });
    assert_eq!(state["ended"], json!([]), "its card left the deck");
}
