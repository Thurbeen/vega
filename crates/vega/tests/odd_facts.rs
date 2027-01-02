use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use serde_json::{Value, json};

mod support;
use support::{ADAPTER, Scene, fleet_bin, page, plan_folder, soon, stand_in_named, write_settled};

const PLAN: &str = "# Export\n\nJobs wait in a table.\n";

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

fn vega(scene: &Scene) -> Command {
    let bin = scene.dir.path().join("bin");
    fs::create_dir_all(&bin).expect("a folder for programs");
    for name in ["claude", ADAPTER] {
        stand_in_named(&bin, name);
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_vega"));
    command
        .env("PATH", &bin)
        .env("FLEET_BIN", fleet_bin())
        .env("FLEET_CONFIG", scene.client.config())
        .env("VEGA_HOME", scene.home("home"))
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .env_remove("FLEET_SIGNAL_FILE")
        .stdin(Stdio::null());
    command
}

fn serves(scene: &Scene) -> Vega {
    let child = vega(scene)
        .args(["--agent", "claude", "serve"])
        .stdout(Stdio::null())
        .spawn()
        .expect("vega serve starts");
    Vega {
        child,
        home: scene.home("home"),
    }
}

impl Vega {
    fn state(&self) -> Option<Value> {
        let url = fs::read_to_string(self.home.join("window-url")).ok()?;
        let reply = page(url.trim(), "GET", "state", "")?;
        serde_json::from_str(&reply.body).ok()
    }

    fn until(&self, what: &str, seen: impl Fn(&Value) -> bool) -> Value {
        soon(what, || self.state().filter(|state| seen(state)))
    }
}

fn scene_with(workers: &[&str]) -> Scene {
    let scene = support::scene();
    let tasks = scene.client.tasks().expect("tasks");
    let uid = &tasks[0].metadata.uid;
    for name in workers {
        scene
            .client
            .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
                "metadata": {"name": name, "labels": {"gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": uid}},
                "spec": {"harness": "claude", "brief": "Invented.", "workspace": [], "dispatch": true}}))
            .expect("a worker");
    }
    scene.client.reconcile().expect("the store reconciles");
    scene
}

fn declares(scene: &Scene, task: &str, fact: Value) {
    scene.client.declare(task, &fact).expect("Fleet takes it");
}

fn plan_of(state: &Value, question: &str) -> Option<Value> {
    let plans = state["plans"].as_array()?;
    plans
        .iter()
        .find(|plan| plan["question"] == question)
        .cloned()
}

fn notices(state: &Value) -> Vec<&str> {
    let shown = state["answers"].as_array().into_iter().flatten();
    shown.filter_map(|one| one["text"].as_str()).collect()
}

#[test]
fn a_fact_vega_cannot_read_costs_only_that_fact() {
    let scene = scene_with(&["exporter", "importer"]);
    let odd = [
        json!({"kind": "Artifact", "id": "path", "title": "t", "revision": 1, "source": "plan.md"}),
        json!({"kind": "Artifact", "id": "list", "title": "t", "revision": 1, "questions": "gate"}),
        json!({"kind": "Question", "id": "number", "text": 5}),
        json!({"kind": "Finding", "id": "level", "text": "Slow.", "severity": 3}),
    ];
    for fact in odd {
        declares(&scene, "importer", fact);
    }
    declares(
        &scene,
        "importer",
        json!({"kind": "Artifact", "id": "blank", "title": "Import", "revision": 1, "summary": null}),
    );
    for task in ["exporter", "importer"] {
        let question = format!("ask-{task}");
        declares(
            &scene,
            task,
            json!({"kind": "Question", "id": question, "text": "Which region?"}),
        );
    }

    let vega = serves(&scene);
    let state = vega.until("the questions of both workers", |state| {
        ["ask-exporter", "ask-importer"]
            .iter()
            .all(|question| plan_of(state, question).is_some())
    });
    assert_eq!(state["fleetError"], "");
    assert_eq!(state["workers"].as_array().map(Vec::len), Some(2));
    assert_eq!(state["artifacts"][0]["id"], "blank");
    assert_eq!(
        notices(&state),
        [
            "VEGA could not read all of these facts of importer: Artifact path, Artifact list, Question number, Finding level. Everything else of it is shown."
        ]
    );

    declares(
        &scene,
        "importer",
        json!({"kind": "Ruling", "id": "later", "text": ["a"]}),
    );
    let state = vega.until("the second notice", |state| notices(state).len() == 2);
    assert_eq!(
        notices(&state)[1],
        "VEGA could not read all of a fact of importer: Ruling later. Everything else of it is shown."
    );
}

fn setup_list(scene: &Scene) -> Output {
    let listed = vega(scene).arg("setup").output();
    listed.expect("vega setup runs")
}

#[test]
fn the_setup_list_reads_a_store_with_an_odd_fact() {
    let scene = scene_with(&["importer"]);
    let before = setup_list(&scene);
    declares(
        &scene,
        "importer",
        json!({"kind": "Artifact", "id": "path", "title": "t", "revision": 1, "source": "plan.md"}),
    );
    let after = setup_list(&scene);
    let said = |out: &Output| String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(said(&before).contains("holds 2 Tasks"), "{before:?}");
    assert_eq!(said(&after), said(&before));
}

fn hands_over_in_plan_mode(scene: &Scene, folder: &Path) {
    let input = json!({"hook_event_name": "PreToolUse", "tool_name": "ExitPlanMode",
        "tool_input": {"plan": PLAN}});
    let given = scene.dir.path().join("hook.json");
    fs::write(&given, input.to_string()).expect("the hook's input");
    let held = vega(scene)
        .args(["plan-mode", "hold"])
        .env("FLEET_TASK", "exporter")
        .env("CLAUDE_PROJECT_DIR", folder)
        .stdin(fs::File::open(&given).expect("the hook's input"))
        .output()
        .expect("the hook runs");
    assert!(held.status.success(), "{held:?}");
}

#[test]
fn a_plan_of_plan_mode_without_a_workspace_is_read_and_approved_on_its_card() {
    let scene = scene_with(&["exporter"]);
    let elsewhere = scene.dir.path().join("where-the-session-starts");
    fs::create_dir(&elsewhere).expect("a folder");
    hands_over_in_plan_mode(&scene, &elsewhere);

    let vega = serves(&scene);
    let state = vega.until("the plan, read", |state| {
        plan_of(state, "plan-r1").is_some_and(|plan| plan["approves"] == true)
    });
    assert!(!state["artifacts"][0]["copies"][0].is_null(), "{state}");
    let left: Vec<_> = fs::read_dir(&elsewhere).expect("the folder").collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_plan_vega_cannot_find_says_so_on_its_card() {
    let scene = scene_with(&["exporter"]);
    declares(
        &scene,
        "exporter",
        json!({"kind": "Artifact", "id": "plan", "type": "plan", "title": "Export", "revision": 1,
            "source": {"path": "plan.md"}, "questions": ["gate-1"]}),
    );
    declares(
        &scene,
        "exporter",
        json!({"kind": "Question", "id": "gate-1", "text": "The plan is ready."}),
    );
    let vega = serves(&scene);
    let state = vega.until("the plan", |state| plan_of(state, "gate-1").is_some());
    let plan = plan_of(&state, "gate-1").expect("the plan");
    assert_eq!(
        plan["intro"],
        "VEGA cannot show “Export”: its Task has no workspace, so VEGA does not know where its file is."
    );
    assert_eq!(
        (&plan["approves"], &plan["artifact"]),
        (&json!(false), &json!("")),
        "it is a question to answer on the card, not a plan to open"
    );

    write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
    let state = vega.until("the plan, read", |state| {
        plan_of(state, "gate-1").is_some_and(|plan| plan["approves"] == true)
    });
    assert_eq!(plan_of(&state, "gate-1").expect("the plan")["intro"], "");
}

fn shows_a_plan(scene: &Scene, revision: u64, source: Value, questions: Value) {
    let plan = json!({"kind": "Artifact", "id": "plan", "type": "plan", "title": "Export",
        "revision": revision, "source": source, "questions": questions});
    declares(scene, "exporter", plan);
}

fn asks(scene: &Scene, question: &str) {
    let asked = json!({"kind": "Question", "id": question, "text": "The plan is ready."});
    declares(scene, "exporter", asked);
}

const UNREAD: &str =
    "VEGA cannot show “Export”: its worker declared it in a form VEGA cannot read.";

#[test]
fn a_reason_or_a_question_on_another_fact_changes_nothing() {
    let scene = scene_with(&["exporter"]);
    write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
    let plan = json!({"kind": "Artifact", "id": "plan", "type": "plan", "title": "Export", "revision": 1,
        "source": {"path": "plan.md"}, "questions": ["gate"], "reason": ["a", "b"]});
    declares(&scene, "exporter", plan);
    let ruling =
        json!({"kind": "Ruling", "id": "r", "text": "Two tables.", "question": {"id": "gate"}});
    declares(&scene, "exporter", ruling);
    asks(&scene, "gate");
    let vega = serves(&scene);
    let state = vega.until("the plan", |state| plan_of(state, "gate").is_some());
    let plan = plan_of(&state, "gate").expect("the plan");
    assert_eq!(plan["approves"], true, "{plan}");
    assert!(notices(&state).is_empty(), "{:?}", notices(&state));
}

#[test]
fn a_plan_whose_next_revision_vega_cannot_read_is_no_longer_approved() {
    for (source, questions) in [
        (json!("plan.md"), json!(["gate"])),
        (json!({"path": "plan.md"}), json!("gate")),
    ] {
        let scene = scene_with(&["exporter"]);
        write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
        shows_a_plan(&scene, 1, json!({"path": "plan.md"}), json!(["gate"]));
        asks(&scene, "gate");
        let vega = serves(&scene);
        vega.until("the plan, read", |state| {
            plan_of(state, "gate").is_some_and(|plan| plan["approves"] == true)
        });
        shows_a_plan(&scene, 2, source, questions);
        let state = vega.until("the next revision", |state| {
            plan_of(state, "gate").is_some_and(|plan| plan["revision"] == 2)
        });
        let plan = plan_of(&state, "gate").expect("the plan");
        assert_eq!(
            (&plan["approves"], &plan["intro"]),
            (&json!(false), &json!(UNREAD))
        );
    }
}

#[test]
fn an_unread_revision_with_a_question_of_its_own_takes_the_place_of_the_earlier_one() {
    let scene = scene_with(&["exporter"]);
    write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
    shows_a_plan(&scene, 1, json!({"path": "plan.md"}), json!(["plan-r1"]));
    asks(&scene, "plan-r1");
    shows_a_plan(&scene, 2, json!("plan.md"), json!(["plan-r2"]));
    asks(&scene, "plan-r2");
    let vega = serves(&scene);
    let state = vega.until("the plan", |state| plan_of(state, "plan-r2").is_some());
    assert!(plan_of(&state, "plan-r1").is_none(), "{state}");
    let plan = plan_of(&state, "plan-r2").expect("the plan");
    assert_eq!(
        (&plan["approves"], &plan["intro"]),
        (&json!(false), &json!(UNREAD))
    );
}

#[test]
fn what_was_picked_stays_when_the_file_of_the_plan_turns_up() {
    let scene = scene_with(&["exporter"]);
    shows_a_plan(&scene, 1, json!({"path": "plan.md"}), json!(["gate"]));
    declares(
        &scene,
        "exporter",
        json!({"kind": "Question", "id": "gate", "text": "One decision.", "items": [
            {"id": "queue", "question": "Queue?", "options": [{"key": "A", "label": "Table"}, {"key": "B", "label": "Stream"}]}]}),
    );
    let vega = serves(&scene);
    let state = vega.until("the plan", |state| plan_of(state, "gate").is_some());
    let plan = plan_of(&state, "gate").expect("the plan");
    let pick = json!({"op": "pick", "plan": plan["key"], "version": plan["version"], "item": "queue", "key": "B"});
    let url = fs::read_to_string(vega.home.join("window-url")).expect("the address");
    let picked = page(url.trim(), "POST", "act", &pick.to_string()).expect("vega answers");
    assert_eq!(picked.status, 204, "{}", picked.body);

    write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
    let state = vega.until("the plan, read", |state| {
        plan_of(state, "gate").is_some_and(|plan| plan["artifact"] == "plan")
    });
    let picks = &plan_of(&state, "gate").expect("the plan")["picks"];
    assert_eq!(picks, &json!({"queue": "B"}));
}

#[test]
fn a_question_vega_cannot_read_whole_says_so_and_offers_no_approve() {
    let scene = scene_with(&["exporter"]);
    write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
    shows_a_plan(
        &scene,
        1,
        json!({"path": "plan.md", "media": null}),
        json!(["gate", "count", "sound"]),
    );
    let options = json!([{"key": "A", "label": "Yes"}, {"key": "B", "label": "No"}]);
    let decision =
        |id: Value| json!([{"id": id, "question": "Drop the old table?", "options": options}]);
    declares(
        &scene,
        "exporter",
        json!({"kind": "Question", "id": "gate", "text": "The plan is ready.", "items": decision(json!(1))}),
    );
    declares(
        &scene,
        "exporter",
        json!({"kind": "Question", "id": "count", "text": 5, "items": decision(json!("table"))}),
    );
    let vega = serves(&scene);
    let state = vega.until("both questions", |state| {
        plan_of(state, "gate").is_some() && plan_of(state, "count").is_some()
    });
    let said =
        "VEGA could not read all of this question: its worker may ask more than you see here.";
    for question in ["gate", "count"] {
        let plan = plan_of(&state, question).expect("the question");
        assert_eq!(
            (&plan["approves"], &plan["intro"], &plan["artifact"]),
            (&json!(false), &json!(said), &json!("")),
            "{question}"
        );
    }
    let count = plan_of(&state, "count").expect("the question");
    assert_eq!(count["items"][0]["question"], "Drop the old table?");
    assert_eq!(state["artifacts"][0]["missing"], Value::Null, "{state}");
}

#[test]
fn a_question_without_readable_words_takes_the_place_of_the_approve_it_follows() {
    let scene = scene_with(&["exporter"]);
    write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
    shows_a_plan(&scene, 1, json!({"path": "plan.md"}), json!(["gate"]));
    asks(&scene, "gate");
    for fact in [
        json!({"kind": "Question", "id": "gate", "text": ["Also drop the old table?"]}),
        json!({"kind": "Question", "id": 7, "text": "Which region?"}),
        json!({"kind": "Question", "id": "last", "text": "Which format?"}),
    ] {
        declares(&scene, "exporter", fact);
    }
    let vega = serves(&scene);
    let state = vega.until("the last question", |state| {
        plan_of(state, "last").is_some()
    });
    let plan = plan_of(&state, "gate").expect("the question");
    assert_eq!(
        (&plan["approves"], &plan["items"][0]["question"]),
        (&json!(false), &json!("A question VEGA could not read"))
    );
    assert!(plan_of(&state, "").is_none(), "no answer can name it");
}

#[test]
fn an_unread_revision_between_two_others_brings_no_older_approve_back() {
    let scene = scene_with(&["exporter"]);
    write_settled(&plan_folder(&scene, "exporter").join("plan.md"), PLAN);
    let source = json!({"path": "plan.md"});
    shows_a_plan(&scene, 1, source.clone(), json!(["gate"]));
    asks(&scene, "gate");
    shows_a_plan(&scene, 2, source.clone(), json!("gate"));
    shows_a_plan(&scene, 3, source, json!(["gate-3"]));
    asks(&scene, "gate-3");
    let vega = serves(&scene);
    let state = vega.until("the last plan, read", |state| {
        plan_of(state, "gate-3").is_some_and(|plan| plan["approves"] == true)
    });
    let older = plan_of(&state, "gate").expect("the older question");
    assert_eq!(
        (&older["approves"], &older["intro"]),
        (&json!(false), &json!(UNREAD))
    );
}

#[test]
fn a_question_without_an_id_is_named_since_no_answer_can_reach_it() {
    let scene = scene_with(&["exporter"]);
    declares(
        &scene,
        "exporter",
        json!({"kind": "Question", "text": "Which format?"}),
    );
    asks(&scene, "gate");
    let vega = serves(&scene);
    let state = vega.until("the other question", |state| {
        plan_of(state, "gate").is_some()
    });
    assert_eq!(
        notices(&state),
        [
            "VEGA could not read all of a fact of exporter: Question without an id. Everything else of it is shown."
        ]
    );
}
