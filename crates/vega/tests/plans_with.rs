use std::process::Command;

mod support;
use support::{Scene, fleet_bin, scene};

fn vega(scene: &Scene, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(args)
        .env("VEGA_HOME", scene.home("vega"))
        .env("FLEET_CONFIG", scene.client.config())
        .env("FLEET_BIN", fleet_bin())
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .output()
        .expect("the vega binary runs");
    let text = |raw: Vec<u8>| String::from_utf8_lossy(&raw).trim_end().to_owned();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn label(scene: &Scene, key: &str) -> Option<String> {
    let task: serde_json::Value =
        serde_json::from_str(&scene.fleet(&["get", "task", "vega"])).expect("a Task");
    task["metadata"]["labels"][key].as_str().map(str::to_owned)
}

#[test]
fn what_makes_plans_is_kept_on_vegas_own_task() {
    let scene = scene();
    for value in [
        "thurstack",
        "plan-mode",
        "skill:write-spec",
        "files:specs/*.md",
        "none",
    ] {
        let (code, out, err) = vega(&scene, &["set", "plans.with", value]);
        assert_eq!(code, Some(0), "{err}");
        assert!(out.contains(value), "{out}");
        assert_eq!(
            label(&scene, "vega.fleet.dev/plans-with").as_deref(),
            Some(value)
        );
    }
}

#[test]
fn a_repository_can_make_its_plans_another_way_and_go_back() {
    let scene = scene();
    let of_the_repository = "vega.fleet.dev/plans-with.acme/app";
    vega(&scene, &["set", "plans.with", "thurstack"]);
    let set = ["set", "plans.with", "plan-mode", "--repository", "acme/app"];
    let (code, out, err) = vega(&scene, &set);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("acme/app"), "{out}");
    assert_eq!(
        label(&scene, of_the_repository).as_deref(),
        Some("plan-mode")
    );
    assert_eq!(
        label(&scene, "vega.fleet.dev/plans-with").as_deref(),
        Some("thurstack")
    );
    let (code, back, err) = vega(
        &scene,
        &["set", "plans.with", "default", "--repository", "acme/app"],
    );
    assert_eq!(code, Some(0), "{err}");
    assert!(back.contains("the same as elsewhere"), "{back}");
    assert_eq!(label(&scene, of_the_repository).unwrap_or_default(), "");
}

#[test]
fn going_back_says_what_makes_the_plans_then() {
    let scene = scene();
    let (code, out, err) = vega(&scene, &["set", "plans.with", "default"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("thurstack"), "{out}");
}

#[test]
fn a_value_vega_does_not_know_changes_nothing() {
    let scene = scene();
    for wrong in [
        &["set", "plans.with", "lavish"][..],
        &["set", "plans.with", "skill:"],
        &["set", "plans.with", "skill:two words"],
        &["set", "plans.with", "files:/etc/*.md"],
        &["set", "plans.with", "files:../*.md"],
        &["set", "plans.with"],
        &["set", "plans.by", "none"],
        &["set", "plans.with", "none", "--repository", "app"],
    ] {
        let (code, out, err) = vega(&scene, wrong);
        assert_eq!(code, Some(2), "{wrong:?}: {out}");
        assert!(err.contains("plans.with"), "{err}");
    }
    assert_eq!(label(&scene, "vega.fleet.dev/plans-with"), None);
}

#[test]
fn a_value_that_a_shell_or_another_system_reads_another_way_is_refused() {
    let scene = scene();
    for value in [
        "skill:plan$(id)",
        "skill:it's",
        "skill:a/../b",
        "skill:a\u{1}b",
        "files:C:/specs/*.md",
        "files:..\\specs",
        "files:~/specs/*.md",
    ] {
        let (code, _, err) = vega(&scene, &["set", "plans.with", value]);
        assert_ne!(code, Some(0), "{value}");
        assert!(err.contains("plans.with takes"), "{err}");
    }
    let (code, _, err) = vega(&scene, &["set", "plans.with", "skill:tools:write-spec"]);
    assert_eq!(code, Some(0), "{err}");
}
