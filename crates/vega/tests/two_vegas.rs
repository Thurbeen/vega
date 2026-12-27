mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;
use vega::fleet::{Board, Client};

fn vega_in(config: &Path, home: &Path, env: &[(&str, &str)], args: &[&str]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vega"));
    command
        .args(args)
        .env("VEGA_HOME", home)
        .env("FLEET_CONFIG", config)
        .env("FLEET_BIN", support::fleet_bin())
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_TASK")
        .stdin(std::process::Stdio::null());
    for (name, value) in env {
        command.env(name, value);
    }
    let out = command.output().expect("the vega binary runs");
    let text = String::from_utf8_lossy(if out.status.success() {
        &out.stdout
    } else {
        &out.stderr
    })
    .into_owned();
    (out.status.success(), text)
}

fn mission_control(name: &str) -> serde_json::Value {
    json!({"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": {"name": name},
        "spec": {"harness": "claude", "brief": "You are VEGA (scratch store of a test).", "workspace": [], "dispatch": true}})
}

fn children(client: &Client, parent: &str) -> Vec<String> {
    let tasks = client.tasks().expect("the store lists its Tasks");
    let mut names: Vec<String> = Board::build(&tasks, parent)
        .workers
        .iter()
        .map(|task| task.name().to_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn two_vegas_on_one_store_each_see_only_their_own_children() {
    let scene = support::scene_on(vega::checks::SCRATCH_STORE, Some(support::fleet_bin()));
    let config = scene.client.config().to_owned();
    let home = scene.home("home");
    for name in ["vega-a", "vega-b"] {
        scene
            .client
            .apply(&mission_control(name))
            .expect("a Mission Control Task is applied");
    }
    scene.client.reconcile().expect("the store reconciles");

    let (seeded, said) = vega_in(&config, &home, &[], &["--task", "vega-b", "seed"]);
    assert!(seeded, "{said}");

    let b_children = children(&scene.client, "vega-b");
    assert_eq!(
        b_children,
        ["docs-refresh", "export-pipeline", "fix-login-redirect"]
            .map(str::to_owned)
            .to_vec()
    );
    assert!(children(&scene.client, "vega-a").is_empty());
    assert!(children(&scene.client, "vega").is_empty());

    let (_, a_here) = vega_in(&config, &home, &[("FLEET_TASK", "vega-a")], &["where"]);
    assert_eq!(
        a_here.trim_end(),
        "This is the Fleet Task vega-a: worker messages arrive here."
    );
    let (_, b_here) = vega_in(&config, &home, &[("VEGA_TASK", "vega-b")], &["where"]);
    assert!(b_here.contains("stands in for the Task vega-b"), "{b_here}");
    let (_, chosen) = vega_in(
        &config,
        &home,
        &[("FLEET_TASK", "vega-a"), ("VEGA_TASK", "vega-b")],
        &["--task", "vega-b", "where"],
    );
    assert!(chosen.contains("Fleet Task vega-a"), "{chosen}");
    let (_, plain) = vega_in(&config, &home, &[], &["where"]);
    assert!(plain.contains("no Task vega yet"), "{plain}");
}

#[test]
fn a_task_name_fleet_would_refuse_is_refused_before_anything_runs() {
    let scene = support::bare_scene();
    let config = scene.client.config().to_owned();
    for bad in ["../vega", "Vega", "-vega", "vega_b", ""] {
        let (ran, said) = vega_in(&config, &scene.home("home"), &[], &["--task", bad, "where"]);
        assert!(!ran, "{bad}: {said}");
        assert!(said.contains("not a Fleet Task name"), "{bad}: {said}");
    }
    let (ran, said) = vega_in(
        &config,
        &scene.home("home"),
        &[("VEGA_TASK", "Vega")],
        &["version"],
    );
    assert!(ran, "{said}");
}

#[test]
fn each_task_name_has_its_own_home_and_vega_keeps_the_one_it_had() {
    let env = |name: &str| (name == "HOME").then(|| "/home/someone".to_owned());
    let home = |task: &str| vega::paths::vega_home(&env, false, task);
    assert_eq!(
        home("vega"),
        Some(PathBuf::from("/home/someone/.config/vega"))
    );
    assert_eq!(
        home("vega-next"),
        Some(PathBuf::from("/home/someone/.config/vega/tasks/vega-next"))
    );
    let chosen = |name: &str| match name {
        "VEGA_HOME" => Some("/elsewhere".to_owned()),
        _ => env(name),
    };
    assert_eq!(
        vega::paths::vega_home(&chosen, false, "vega-next"),
        Some(PathBuf::from("/elsewhere"))
    );
}
