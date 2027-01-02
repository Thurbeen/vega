use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

mod support;
use support::{Scene, fleet_bin, plan_folder};

const PLAN: &str = "# CSV export\n\nOne table, one button.\n";

fn scene() -> Scene {
    let scene = support::scene();
    let worker = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": {"name": "exporter", "labels": {"vega.fleet.dev/request": "Export orders"}},
        "spec": {"harness": "claude", "brief": "Invented work.", "workspace": [], "dispatch": true}});
    scene.client.apply(&worker).expect("the worker");
    scene.client.reconcile().expect("the store reconciles");
    scene
}

struct Said {
    code: Option<i32>,
    out: String,
    err: String,
}

fn vega(scene: &Scene, task: &str, args: &[&str], stdin: &Value) -> Said {
    vega_with(fleet_bin(), scene, task, args, stdin)
}

fn vega_with(
    fleet: impl AsRef<std::ffi::OsStr>,
    scene: &Scene,
    task: &str,
    args: &[&str],
    stdin: &Value,
) -> Said {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(args)
        .env("VEGA_HOME", scene.home("vega"))
        .env("FLEET_CONFIG", scene.client.config())
        .env("FLEET_BIN", fleet)
        .env("FLEET_TASK", task)
        .env("CLAUDE_PROJECT_DIR", plan_folder(scene, "exporter"))
        .env_remove("VEGA_TASK")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the vega binary runs");
    let mut hook_input = child.stdin.take().expect("its input");
    let _closed_by_a_command_that_reads_none = hook_input.write_all(stdin.to_string().as_bytes());
    drop(hook_input);
    let out = child.wait_with_output().expect("it ends");
    Said {
        code: out.status.code(),
        out: String::from_utf8_lossy(&out.stdout).into_owned(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn exits_plan_mode(scene: &Scene, plan: &str) -> Value {
    let input = json!({"hook_event_name": "PreToolUse", "tool_name": "ExitPlanMode",
        "tool_input": {"plan": plan, "planFilePath": "/elsewhere/plan.md"}});
    let said = vega(scene, "exporter", &["plan-mode", "hold"], &input);
    assert_eq!(said.code, Some(0), "{}", said.err);
    let answer: Value = serde_json::from_str(&said.out).expect("a hook's answer");
    answer["hookSpecificOutput"].clone()
}

fn hears(scene: &Scene, prompt: &str) {
    let said = vega(
        scene,
        "exporter",
        &["plan-mode", "heard"],
        &json!({"prompt": prompt}),
    );
    assert_eq!(
        (said.code, said.out.as_str()),
        (Some(0), ""),
        "{}",
        said.err
    );
}

fn exporter(scene: &Scene) -> Value {
    serde_json::from_str(&scene.fleet(&["get", "task", "exporter"])).expect("a Task")
}

fn declared(scene: &Scene, kind: &str) -> Vec<Value> {
    let task = exporter(scene);
    let all = task["status"]["declared"].as_array().expect("declared");
    all.iter()
        .filter(|one| {
            one["kind"] == kind && one["id"].as_str().is_some_and(|id| id.starts_with("plan"))
        })
        .cloned()
        .collect()
}

fn answers(scene: &Scene, question: &str, words: &str) {
    scene.fleet(&["send", "exporter", "--answers", question, words]);
}

#[test]
fn a_plan_of_plan_mode_is_held_as_a_plan_with_one_question() {
    let scene = scene();
    let held = exits_plan_mode(&scene, PLAN);
    assert_eq!(held["permissionDecision"], "deny");
    let why = held["permissionDecisionReason"].as_str().expect("why");
    assert!(why.contains("End your turn"), "{why}");
    let plan = &declared(&scene, "Artifact")[0];
    assert_eq!(
        (&plan["type"], &plan["title"]),
        (&json!("plan"), &json!("CSV export"))
    );
    assert_eq!(plan["questions"], json!(["plan-r1"]));
    let file = plan["source"]["path"].as_str().expect("a file");
    let folder = plan_folder(&scene, "exporter");
    let kept = fs::read_to_string(folder.join(file)).expect("the plan");
    assert_eq!(kept, PLAN);
    let ignored = folder.join(file).with_file_name(".gitignore");
    assert_eq!(fs::read_to_string(ignored).expect("a rule for git"), "*\n");
    assert_eq!(declared(&scene, "Question").len(), 1);

    let again = exits_plan_mode(&scene, PLAN);
    assert_eq!(again["permissionDecision"], "deny");
    assert_eq!(declared(&scene, "Artifact").len(), 1);
    assert_eq!(declared(&scene, "Question").len(), 1);
}

#[test]
fn an_approved_plan_goes_on_and_only_as_it_was_approved() {
    let scene = scene();
    exits_plan_mode(&scene, PLAN);
    hears(&scene, "Approve");
    assert_eq!(exits_plan_mode(&scene, PLAN)["permissionDecision"], "deny");
    answers(&scene, "plan-r1", "Approve");
    hears(&scene, "Approve");
    let allowed = exits_plan_mode(&scene, PLAN);
    assert_eq!(allowed["permissionDecision"], "allow");
    assert_eq!(allowed["updatedInput"]["plan"], PLAN);
    assert_eq!(
        allowed["updatedInput"]["planFilePath"],
        "/elsewhere/plan.md"
    );

    let changed = exits_plan_mode(&scene, "# CSV export\n\nTwo tables.\n");
    assert_eq!(changed["permissionDecision"], "deny");
    assert_eq!(
        declared(&scene, "Artifact")[1]["questions"],
        json!(["plan-r2"])
    );
}

#[test]
fn a_plan_to_revise_comes_back_as_its_next_revision() {
    let scene = scene();
    exits_plan_mode(&scene, PLAN);
    answers(&scene, "plan-r1", "Do not Approve yet: keep the old table");
    hears(&scene, "Do not Approve yet: keep the old table");
    exits_plan_mode(&scene, "# CSV export\n\nKeep the old table.\n");
    let plans = declared(&scene, "Artifact");
    assert_eq!(plans[1]["revision"], 2);
    assert_eq!(plans[1]["questions"], json!(["plan-r2"]));
    answers(&scene, "plan-r2", "Approve");
    hears(&scene, "Approve");
    let allowed = exits_plan_mode(&scene, "# CSV export\n\nKeep the old table.\n");
    assert_eq!(allowed["permissionDecision"], "allow");
}

#[test]
fn an_answer_in_other_words_than_approve_brings_the_same_plan_back() {
    let scene = scene();
    exits_plan_mode(&scene, PLAN);
    answers(&scene, "plan-r1", "looks good");
    hears(&scene, "looks good");
    assert_eq!(exits_plan_mode(&scene, PLAN)["permissionDecision"], "deny");
    let plans = declared(&scene, "Artifact");
    assert_eq!(plans[1]["questions"], json!(["plan-r2"]));
    answers(&scene, "plan-r2", "Approve");
    hears(&scene, "Approve");
    assert_eq!(exits_plan_mode(&scene, PLAN)["permissionDecision"], "allow");
}

#[test]
fn an_approve_that_answers_something_else_approves_no_plan() {
    let scene = scene();
    exits_plan_mode(&scene, PLAN);
    answers(&scene, "plan-r1", "No: use two tables\nApprove");
    hears(&scene, "No: use two tables\nApprove");
    let other = json!({"kind": "Question", "id": "lib", "text": "Add a library?"});
    scene
        .client
        .declare("exporter", &other)
        .expect("a Question");
    answers(&scene, "lib", "Approve");
    hears(&scene, "Approve");
    assert_eq!(exits_plan_mode(&scene, PLAN)["permissionDecision"], "deny");
    assert!(declared(&scene, "Decision").is_empty());
}

#[test]
fn an_approval_is_kept_as_a_decision_however_it_is_typed() {
    let scene = scene();
    exits_plan_mode(&scene, PLAN);
    answers(&scene, "plan-r1", "approve.");
    hears(&scene, "approve.");
    assert_eq!(declared(&scene, "Decision")[0]["id"], "plan-r1-approved");
    assert_eq!(exits_plan_mode(&scene, PLAN)["permissionDecision"], "allow");
}

#[cfg(unix)]
fn runs_as_fleet(scene: &Scene, name: &str, script: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let file = scene.home(name);
    fs::write(&file, format!("#!/bin/sh\n{script}\n")).expect("a Fleet of ours");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("it runs");
    file
}

#[cfg(unix)]
fn fleet_that_refuses(scene: &Scene, kind: &str) -> std::path::PathBuf {
    let real = fleet_bin();
    let real = std::path::Path::new(&real).display();
    let script = format!(
        "case \"$*\" in *declare*'\"kind\":\"{kind}\"'*) echo busy >&2; exit 1;; esac\nexec '{real}' \"$@\""
    );
    runs_as_fleet(scene, &format!("no-{kind}"), &script)
}

#[cfg(unix)]
fn hold_while_fleet_refuses(scene: &Scene, kind: &str, plan: &str) {
    let fleet = fleet_that_refuses(scene, kind);
    let input = json!({"tool_input": {"plan": plan}});
    let said = vega_with(&fleet, scene, "exporter", &["plan-mode", "hold"], &input);
    assert_eq!(said.code, Some(2), "{}", said.out);
}

#[cfg(unix)]
#[test]
fn a_plan_fleet_did_not_take_is_not_the_one_that_was_approved() {
    let scene = scene();
    exits_plan_mode(&scene, PLAN);
    answers(&scene, "plan-r1", "Approve");
    hears(&scene, "Approve");
    let changed = "# CSV export\n\nTwo tables.\n";
    hold_while_fleet_refuses(&scene, "Artifact", changed);
    assert_eq!(
        exits_plan_mode(&scene, changed)["permissionDecision"],
        "deny"
    );
}

#[cfg(unix)]
#[test]
fn a_plan_whose_question_fleet_did_not_take_is_asked_again() {
    let scene = scene();
    hold_while_fleet_refuses(&scene, "Question", PLAN);
    assert!(declared(&scene, "Question").is_empty());
    assert_eq!(exits_plan_mode(&scene, PLAN)["permissionDecision"], "deny");
    assert_eq!(declared(&scene, "Question")[0]["id"], "plan-r1");
    assert_eq!(declared(&scene, "Artifact").len(), 1);
}

#[test]
fn a_plan_whose_question_was_closed_is_asked_again_as_its_next_revision() {
    let scene = scene();
    exits_plan_mode(&scene, PLAN);
    let close = json!({"kind": "QuestionClosed", "id": "close-1", "question": "plan-r1", "reason": "Moot."});
    scene.client.declare("exporter", &close).expect("the close");
    exits_plan_mode(&scene, PLAN);
    assert_eq!(declared(&scene, "Question")[1]["id"], "plan-r2");
}

#[cfg(unix)]
#[test]
fn a_link_in_the_repository_takes_no_plan_out_of_it() {
    let scene = scene();
    let away = scene.home("away");
    fs::create_dir_all(&away).expect("a folder outside");
    let link = plan_folder(&scene, "exporter").join(".vega-plans");
    std::os::unix::fs::symlink(&away, link).expect("a link");
    let input = json!({"tool_input": {"plan": PLAN}});
    let said = vega(&scene, "exporter", &["plan-mode", "hold"], &input);
    assert_eq!(said.code, Some(2), "{}", said.out);
    assert_eq!(fs::read_dir(&away).expect("the folder").count(), 0);
}

#[test]
fn a_plan_without_a_title_has_the_name_of_the_request() {
    let scene = scene();
    exits_plan_mode(&scene, "## Context\n\nOne table.\n");
    assert_eq!(declared(&scene, "Artifact")[0]["title"], "Export orders");
}

#[test]
fn an_answer_approves_only_the_plan_its_question_came_with() {
    let scene = scene();
    let changed = "# CSV export\n\nTwo tables.\n";
    exits_plan_mode(&scene, PLAN);
    exits_plan_mode(&scene, changed);
    assert_eq!(
        declared(&scene, "Artifact")[1]["questions"],
        json!(["plan-r2"])
    );
    let tasks = scene.client.tasks().expect("Tasks");
    let task = tasks.iter().find(|task| task.name() == "exporter");
    let open = task.expect("the worker").open_questions();
    let open: Vec<_> = open.iter().map(|question| question.id.as_str()).collect();
    assert_eq!(open, ["plan-r2"]);

    answers(&scene, "plan-r1", "Approve");
    hears(&scene, "Approve");
    assert_eq!(
        exits_plan_mode(&scene, changed)["permissionDecision"],
        "deny"
    );
    answers(&scene, "plan-r2", "Approve");
    hears(&scene, "Approve");
    assert_eq!(
        exits_plan_mode(&scene, changed)["permissionDecision"],
        "allow"
    );
}

#[cfg(unix)]
#[test]
fn a_slow_fleet_does_not_keep_the_prompt_waiting() {
    let scene = scene();
    let slow = runs_as_fleet(&scene, "slow", "sleep 9");
    let started = std::time::Instant::now();
    let prompt = json!({"prompt": "Approve"});
    let said = vega_with(&slow, &scene, "exporter", &["plan-mode", "heard"], &prompt);
    assert_ne!(said.code, None);
    assert!(started.elapsed().as_secs() < 8, "{:?}", started.elapsed());
}

#[test]
fn outside_a_task_the_hooks_say_nothing() {
    let scene = scene();
    for hook in ["hold", "heard"] {
        let said = vega(
            &scene,
            "",
            &["plan-mode", hook],
            &json!({"tool_input": {"plan": PLAN}}),
        );
        assert_eq!(
            (said.code, said.out.as_str()),
            (Some(0), ""),
            "{}",
            said.err
        );
    }
}

#[test]
fn a_plan_that_cannot_be_handed_over_never_goes_on() {
    let scene = scene();
    let said = vega(
        &scene,
        "nobody",
        &["plan-mode", "hold"],
        &json!({"tool_input": {"plan": PLAN}}),
    );
    assert_eq!(said.code, Some(2), "{}", said.out);
    assert!(!said.err.is_empty());
}

fn harnesses(scene: &Scene) -> std::path::PathBuf {
    scene
        .client
        .config()
        .parent()
        .expect("a folder")
        .join("harnesses")
}

fn known(scene: &Scene) -> Value {
    serde_json::from_str::<Value>(&scene.fleet(&["version", "--json"])).expect("a version")
        ["harnesses"].clone()
}

fn settings(profile: &toml::Table) -> Value {
    let args = profile["launch"]["args"].as_array().expect("args");
    let at = args
        .iter()
        .rposition(|arg| arg.as_str() == Some("--settings"))
        .expect("settings");
    serde_json::from_str(args[at + 1].as_str().expect("text")).expect("JSON")
}

#[test]
fn turning_it_on_adds_one_profile_and_off_takes_it_out() {
    let scene = scene();
    let on = vega(&scene, "vega", &["plan-mode", "on", "claude"], &Value::Null);
    assert_eq!(on.code, Some(0), "{}", on.err);
    let file = harnesses(&scene).join("claude-plans.toml");
    assert!(on.out.contains("claude-plans"), "{}", on.out);
    assert!(
        known(&scene)
            .as_array()
            .expect("names")
            .contains(&json!("claude-plans"))
    );
    let profile: toml::Table = fs::read_to_string(&file)
        .expect("the profile")
        .parse()
        .expect("TOML");
    let hooks = &settings(&profile)["hooks"];
    assert_eq!(
        hooks["PreToolUse"][0]["hooks"][0]["command"],
        "fleet signal working 2>/dev/null || true"
    );
    assert_eq!(hooks["PreToolUse"][1]["matcher"], "ExitPlanMode");
    let this = env!("CARGO_BIN_EXE_vega").replace('\\', "/");
    let command = |event: &str, at: usize| hooks[event][at]["hooks"][0]["command"].clone();
    assert_eq!(
        command("PreToolUse", 1),
        format!("'{this}' plan-mode hold || exit 2")
    );
    assert_eq!(
        command("UserPromptSubmit", 0),
        format!("'{this}' plan-mode heard || true; fleet signal prompt 2>/dev/null || true")
    );

    let off = vega(
        &scene,
        "vega",
        &["plan-mode", "off", "claude"],
        &Value::Null,
    );
    assert_eq!(off.code, Some(0), "{}", off.err);
    assert!(!file.exists());
    let off = vega(
        &scene,
        "vega",
        &["plan-mode", "off", "claude"],
        &Value::Null,
    );
    assert_eq!(off.code, Some(0), "{}", off.err);
}

#[cfg(unix)]
#[test]
fn a_prompt_goes_through_whatever_the_listening_hook_meets() {
    let scene = scene();
    vega(&scene, "vega", &["plan-mode", "on", "claude"], &Value::Null);
    let file = harnesses(&scene).join("claude-plans.toml");
    let profile: toml::Table = fs::read_to_string(&file)
        .expect("the profile")
        .parse()
        .expect("TOML");
    let command = settings(&profile)["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"].clone();
    let ran = Command::new("sh")
        .args(["-c", command.as_str().expect("a command")])
        .env("FLEET_CONFIG", "/nowhere/fleet.toml")
        .env("FLEET_TASK", "exporter")
        .stdin(Stdio::null())
        .output()
        .expect("sh runs");
    assert_eq!(ran.status.code(), Some(0));
    assert!(ran.stdout.is_empty());
}

#[test]
fn a_profile_of_yours_is_the_base_and_stays_as_it_is() {
    let scene = scene();
    fs::create_dir_all(harnesses(&scene)).expect("the folder");
    let yours = harnesses(&scene).join("mine.toml");
    let text = "name = \"second\"\nprogram = \"sh\"\nauthority = \"full\"\n[launch]\nargs = [\"claude\", \"--settings\", '{}', \"--settings\", '{\"model\":\"x\",\"hooks\":{\"UserPromptSubmit\":[{\"hooks\":[{\"type\":\"http\",\"url\":\"http://127.0.0.1:1/\"},{\"type\":\"command\",\"command\":\"fleet signal prompt\"}]}]}}']\nenv = { CLAUDE_CONFIG_DIR = \"/second\" }\n[payload]\nprompt = [\"prompt\"]\n";
    fs::write(&yours, text).expect("your profile");
    for backup in ["mine.toml.bak", "a.bak", "z.old"] {
        fs::write(
            harnesses(&scene).join(backup),
            text.replace("/second", "/old"),
        )
        .expect("a backup");
    }
    let on = vega(&scene, "vega", &["plan-mode", "on", "second"], &Value::Null);
    assert_eq!(on.code, Some(0), "{}", on.err);
    let made = fs::read_to_string(harnesses(&scene).join("second-plans.toml")).expect("a profile");
    let made: toml::Table = made.parse().expect("TOML");
    assert_eq!(
        made["launch"]["env"]["CLAUDE_CONFIG_DIR"].as_str(),
        Some("/second")
    );
    assert_eq!(made["screen"]["rules"].as_str(), Some("claude"));
    assert_eq!(settings(&made)["model"], "x");
    let hooks = settings(&made)["hooks"]["UserPromptSubmit"][0]["hooks"].clone();
    assert_eq!(
        hooks[0],
        json!({"type": "http", "url": "http://127.0.0.1:1/"})
    );
    let heard = hooks[1]["command"].as_str().expect("a command");
    assert!(heard.ends_with("|| true; fleet signal prompt"), "{heard}");
    assert_eq!(fs::read_to_string(&yours).expect("yours"), text);
}

#[test]
fn a_file_vega_did_not_write_and_another_agent_are_refused() {
    let scene = scene();
    fs::create_dir_all(harnesses(&scene)).expect("the folder");
    let file = harnesses(&scene).join("claude-plans.toml");
    let text = "name = \"claude-plans\"\nprogram = \"claude\"\n";
    fs::write(&file, text).expect("a file");
    for way in ["on", "off"] {
        let said = vega(&scene, "vega", &["plan-mode", way, "claude"], &Value::Null);
        assert_ne!(said.code, Some(0), "{}", said.out);
        assert_eq!(fs::read_to_string(&file).expect("the file"), text);
    }
    let said = vega(&scene, "vega", &["plan-mode", "on", "codex"], &Value::Null);
    assert_ne!(said.code, Some(0), "{}", said.out);
    assert!(said.err.contains("Claude Code"), "{}", said.err);
}

#[cfg(unix)]
#[test]
fn turning_it_on_again_while_fleet_is_away_keeps_the_harness() {
    let scene = scene();
    let on = ["plan-mode", "on", "claude"];
    vega(&scene, "vega", &on, &Value::Null);
    let file = harnesses(&scene).join("claude-plans.toml");
    let before = fs::read_to_string(&file).expect("the profile");
    let said = vega_with("/nowhere/fleet", &scene, "vega", &on, &Value::Null);
    assert_ne!(said.code, Some(0), "{}", said.out);
    assert_eq!(fs::read_to_string(&file).expect("the profile"), before);
}

#[cfg(unix)]
#[test]
fn a_plan_stays_held_when_vega_is_no_longer_there() {
    let scene = scene();
    vega(&scene, "vega", &["plan-mode", "on", "claude"], &Value::Null);
    let file = harnesses(&scene).join("claude-plans.toml");
    let profile: toml::Table = fs::read_to_string(&file)
        .expect("the profile")
        .parse()
        .expect("TOML");
    let command = settings(&profile)["hooks"]["PreToolUse"][1]["hooks"][0]["command"].clone();
    let gone = command
        .as_str()
        .expect("a command")
        .replace(env!("CARGO_BIN_EXE_vega"), "/nowhere/vega");
    let ran = Command::new("sh")
        .args(["-c", &gone])
        .stdin(Stdio::null())
        .output();
    assert_eq!(ran.expect("sh runs").status.code(), Some(2));
}

#[test]
fn taking_it_out_names_the_tasks_that_still_use_it() {
    let scene = scene();
    vega(&scene, "vega", &["plan-mode", "on", "claude"], &Value::Null);
    let user = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": {"name": "planner"},
        "spec": {"harness": "claude-plans", "brief": "Invented work.", "workspace": []}});
    scene.client.apply(&user).expect("a Task");
    let off = vega(
        &scene,
        "vega",
        &["plan-mode", "off", "claude"],
        &Value::Null,
    );
    assert_eq!(off.code, Some(0), "{}", off.err);
    assert!(off.out.contains("planner"), "{}", off.out);
}

#[test]
fn a_profile_that_keeps_its_prompts_from_fleet_is_refused() {
    let scene = scene();
    fs::create_dir_all(harnesses(&scene)).expect("the folder");
    let told = r#"'{"hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"fleet signal prompt"}]}]}}'"#;
    for (authority, settings, prompt) in [
        ("full", "'{}'", "[\"prompt\"]"),
        ("full", told, "[]"),
        ("none", told, "[\"prompt\"]"),
    ] {
        let text = format!(
            "name = \"quiet\"\nprogram = \"claude\"\nauthority = \"{authority}\"\n[launch]\nargs = [\"--settings\", {settings}]\n[payload]\nprompt = {prompt}\n"
        );
        fs::write(harnesses(&scene).join("quiet.toml"), &text).expect("a profile");
        let said = vega(&scene, "vega", &["plan-mode", "on", "quiet"], &Value::Null);
        assert_ne!(said.code, Some(0), "{text}{}", said.out);
        assert!(said.err.contains("fleet signal prompt"), "{}", said.err);
    }
}

fn still_open(facts: &Value) -> Vec<String> {
    let task = json!({"metadata": {"name": "exporter"}, "status": {"declared": facts}});
    let task: vega::fleet::Task = serde_json::from_value(task).expect("a Task");
    let open = task.open_questions().into_iter();
    open.map(|question| question.id.clone()).collect()
}

#[test]
fn a_question_gives_way_only_to_the_next_revision_of_its_own_plan() {
    let plan = |id: &str, revision: u64, questions: &[&str]| json!({"kind": "Artifact", "id": id, "revision": revision, "questions": questions});
    let ask = |id: &str| json!({"kind": "Question", "id": id, "text": "Ready?"});
    let (first, second) = (ask("plan-r1"), ask("plan-r2"));
    let r1 = plan("plan", 1, &["plan-r1"]);
    let r2 = plan("plan", 2, &["plan-r2"]);

    assert_eq!(still_open(&json!([r1, first, r2])), ["plan-r1"]);
    assert_eq!(still_open(&json!([r1, first, r2, second])), ["plan-r2"]);
    let both = ["plan-r1", "plan-r2"];
    let asks_both = plan("plan", 2, &both);
    assert_eq!(still_open(&json!([r1, first, asks_both, second])), both);
    let never_listed = plan("plan", 1, &[]);
    assert_eq!(still_open(&json!([never_listed, first, r2, second])), both);
    let named_alike = plan("plan", 1, &["plan-risk"]);
    let risk = ask("plan-risk");
    assert_eq!(
        still_open(&json!([named_alike, risk, r2, second])),
        ["plan-risk", "plan-r2"]
    );
    let elsewhere = plan("risks", 1, &["plan-r1"]);
    assert_eq!(still_open(&json!([r1, first, elsewhere, r2, second])), both);
}
