use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

mod support;
use support::{Scene, fleet_bin};

const ONE: &str = "https://forge.example/acme/one.git";
const TWO: &str = "https://forge.example/acme/two.git";

struct Said {
    went_well: bool,
    text: String,
}

fn home(scene: &Scene) -> PathBuf {
    let home = scene.home("person");
    fs::create_dir_all(&home).expect("a made-up home");
    home.canonicalize().expect("its real path")
}

fn vega(scene: &Scene, args: &[&str]) -> Said {
    let out = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(args)
        .env("HOME", home(scene))
        .env("USERPROFILE", home(scene))
        .env("RUNTIME_MUX_DATA_DIR", scene.dir.path().join("mux"))
        .env("RUNTIME_MUX_CONFIG", scene.dir.path().join("mux.toml"))
        .env("CLAUDE_CONFIG_DIR", scene.home("not-of-the-worker"))
        .env("VEGA_HOME", scene.home("vega"))
        .env("FLEET_CONFIG", scene.client.config())
        .env("FLEET_BIN", fleet_bin())
        .env("FLEET_TASK", "vega")
        .env_remove("VEGA_TASK")
        .output()
        .expect("the vega binary runs");
    let text = [out.stdout, out.stderr].concat();
    Said {
        went_well: out.status.success(),
        text: String::from_utf8_lossy(&text).into_owned(),
    }
}

fn source(scene: &Scene, remote: &str) -> PathBuf {
    let digest: String = Sha256::digest(remote.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let sources = scene.dir.path().join("mux").join("workspaces/.sources");
    sources.join(format!("{digest}.git"))
}

fn claude_trusts(folder: &Path, trusted: &[PathBuf]) {
    let projects: serde_json::Map<String, Value> = trusted
        .iter()
        .map(|path| {
            let path = path.to_string_lossy().replace('\\', "/");
            (path, json!({"hasTrustDialogAccepted": true}))
        })
        .collect();
    fs::create_dir_all(folder).expect("the agent's folder");
    let file = folder.join(".claude.json");
    fs::write(file, json!({"projects": projects}).to_string()).expect("the agent's settings");
}

fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let path = path.trim_start_matches("//?/").to_owned();
    format!("file:///{}", path.trim_start_matches('/'))
}

fn git(remote: &str) -> String {
    format!("git+{remote}")
}

fn task(harness: &str, workspace: &[String]) -> Value {
    json!({"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": {"name": "worker"},
        "spec": {"harness": harness, "brief": "Invented work.", "workspace": workspace, "dispatch": true}})
}

fn dispatch(scene: &Scene, resource: &Value) -> Said {
    let file = scene.dir.path().join("manifest.json");
    fs::write(&file, resource.to_string()).expect("the manifest");
    let file = file.to_string_lossy().into_owned();
    vega(scene, &["dispatch", &file, "--create-only"])
}

fn exists(scene: &Scene, kind: &str, name: &str) -> bool {
    let listed: Value =
        serde_json::from_str(&scene.fleet(&["list", kind, "--json"])).expect("a list");
    let mut all = listed.as_array().expect("resources").iter();
    all.any(|one| one["metadata"]["name"] == name)
}

fn profile(scene: &Scene, name: &str, text: &str) {
    let config = scene.client.config().parent().expect("a folder");
    let folder = config.join("harnesses");
    fs::create_dir_all(&folder).expect("the harnesses");
    fs::write(folder.join(format!("{name}.toml")), text).expect("a profile");
}

#[test]
fn a_worker_starts_when_its_agent_trusts_every_folder() {
    let scene = support::scene();
    claude_trusts(&home(&scene), &[source(&scene, ONE), source(&scene, TWO)]);
    let both = [format!("{}#main", git(ONE)), git(TWO)];
    let said = dispatch(&scene, &task("claude", &both));
    assert!(said.went_well, "{}", said.text);
    assert!(exists(&scene, "task", "worker"));
}

#[test]
fn a_worker_never_starts_in_a_folder_that_its_agent_does_not_trust() {
    let scene = support::scene();
    let said = dispatch(&scene, &task("claude", &[git(ONE)]));
    assert!(!said.went_well);
    for part in ["Claude Code", "claude", ONE, "run its code without asking"] {
        assert!(said.text.contains(part), "{part}: {}", said.text);
    }
    assert!(!exists(&scene, "task", "worker"));
}

#[test]
fn one_repository_of_two_that_is_not_trusted_holds_the_start_and_is_named() {
    let scene = support::scene();
    claude_trusts(&home(&scene), &[source(&scene, ONE)]);
    let said = dispatch(&scene, &task("claude", &[git(ONE), git(TWO)]));
    assert!(!said.went_well);
    assert!(
        said.text.contains(TWO) && !said.text.contains(ONE),
        "{}",
        said.text
    );
    assert!(!exists(&scene, "task", "worker"));
}

#[test]
fn trust_in_a_folder_above_a_repository_does_not_count_and_above_a_plain_folder_does() {
    let scene = support::scene();
    let above = home(&scene).join("work");
    let (plain, repository) = (above.join("notes"), above.join("app"));
    fs::create_dir_all(&plain).expect("a plain folder");
    fs::create_dir_all(repository.join(".git")).expect("a repository");
    claude_trusts(&home(&scene), &[above]);
    let said = dispatch(&scene, &task("claude", &[file_url(&repository)]));
    assert!(!said.went_well, "{}", said.text);
    let said = dispatch(&scene, &task("claude", &[file_url(&plain)]));
    assert!(said.went_well, "{}", said.text);
}

#[test]
fn the_home_folder_is_never_trusted_for_good() {
    let scene = support::scene();
    let home = home(&scene);
    claude_trusts(&home, std::slice::from_ref(&home));
    let said = dispatch(&scene, &task("claude", &[file_url(&home)]));
    assert!(!said.went_well, "{}", said.text);
}

#[test]
fn each_account_has_its_own_trust() {
    let scene = support::scene();
    let account = scene.home("second-account");
    let shown = account.to_string_lossy().replace('\\', "/");
    profile(
        &scene,
        "claude-second",
        &format!(
            "name = \"claude-second\"\nprogram = \"sh\"\nauthority = \"full\"\n[launch]\nenv = {{ CLAUDE_CONFIG_DIR = \"{shown}\" }}\n[trust]\nmode = \"dialog\"\n[screen]\nrules = \"claude\"\n"
        ),
    );
    claude_trusts(&home(&scene), &[source(&scene, ONE)]);
    let said = dispatch(&scene, &task("claude-second", &[git(ONE)]));
    assert!(!said.went_well, "{}", said.text);
    claude_trusts(&account, &[source(&scene, ONE)]);
    let said = dispatch(&scene, &task("claude-second", &[git(ONE)]));
    assert!(said.went_well, "{}", said.text);
}

#[test]
fn an_agent_that_gets_trust_for_its_run_starts_anywhere() {
    for harness in ["codex", "pi", "opencode", "qwen"] {
        let scene = support::scene();
        let said = dispatch(&scene, &task(harness, &[git(ONE)]));
        assert!(said.went_well, "{harness}: {}", said.text);
    }
}

#[test]
fn copilot_and_kimi_ask_in_every_new_worktree() {
    for harness in ["copilot", "kimi"] {
        let scene = support::scene();
        let said = dispatch(&scene, &task(harness, &[git(ONE)]));
        assert!(!said.went_well, "{harness}: {}", said.text);
    }
}

#[test]
fn copilot_goes_by_its_first_folder_or_one_above_it() {
    let scene = support::scene();
    let workspaces = scene.dir.path().join("mux").join("workspaces");
    let folder = home(&scene).join(".copilot");
    fs::create_dir_all(&folder).expect("copilot's folder");
    let settings = json!({"trustedFolders": [workspaces]});
    let text = format!("// Copilot writes this line\n{settings}");
    fs::write(folder.join("config.json"), text).expect("copilot's settings");
    let said = dispatch(&scene, &task("copilot", &[git(ONE), git(TWO)]));
    assert!(said.went_well, "{}", said.text);
}

#[test]
fn a_held_task_is_kept_and_says_what_it_needs() {
    let scene = support::scene();
    let mut held = task("claude", &[git(ONE)]);
    held["spec"]["dispatch"] = json!(false);
    let said = dispatch(&scene, &held);
    assert!(said.went_well && said.text.contains(ONE), "{}", said.text);
    assert!(exists(&scene, "task", "worker"));
}

#[test]
fn a_scheduled_job_is_checked_when_it_is_made_and_when_vega_looks() {
    let scene = support::scene();
    let job = json!({"apiVersion": "fleet/v1alpha1", "kind": "CronTask", "metadata": {"name": "nightly"},
        "spec": {"schedule": "0 3 * * *", "template": {"spec": task("claude", &[git(ONE)])["spec"]}}});
    let said = dispatch(&scene, &job);
    assert!(
        !said.went_well && said.text.contains("nightly"),
        "{}",
        said.text
    );
    assert!(!exists(&scene, "crontask", "nightly"));

    claude_trusts(&home(&scene), &[source(&scene, ONE)]);
    let said = dispatch(&scene, &job);
    assert!(said.went_well, "{}", said.text);
    let looked = vega(&scene, &["trust"]);
    assert!(
        looked.went_well && !looked.text.contains("nightly"),
        "{}",
        looked.text
    );

    claude_trusts(&home(&scene), &[]);
    let looked = vega(&scene, &["trust"]);
    assert!(
        looked.text.contains("nightly") && looked.text.contains(ONE),
        "{}",
        looked.text
    );
}

#[test]
fn every_node_of_a_workflow_is_checked() {
    let scene = support::scene();
    claude_trusts(&scene.home("account"), &[source(&scene, ONE)]);
    let mut shared = task("claude", &[git(ONE)])["spec"].clone();
    shared["env"] = json!({"CLAUDE_CONFIG_DIR": scene.home("account")});
    let rollout = json!({"apiVersion": "fleet/v1alpha1", "kind": "Workflow", "metadata": {"name": "rollout"},
        "spec": {"template": {"spec": shared},
            "nodes": [{"id": "docs", "spec": {"brief": "Zero."}},
                {"id": "api", "spec": {"brief": "One.", "env": {"MODE": "careful"}}},
                {"id": "client", "spec": {"brief": "Two.", "workspace": [git(TWO)]}}]}});
    let said = dispatch(&scene, &rollout);
    assert!(!said.went_well, "{}", said.text);
    assert!(
        said.text.contains("rollout-api") && !said.text.contains("rollout-docs"),
        "a step that sets variables of its own loses those of the template: {}",
        said.text
    );
    assert!(
        said.text.contains("client") && said.text.contains(TWO),
        "{}",
        said.text
    );
}

#[test]
fn another_computer_is_said_to_be_unknown_and_settings_that_cannot_be_read_hold_the_start() {
    let scene = support::scene();
    fs::write(home(&scene).join(".claude.json"), "{ half").expect("broken settings");
    let said = dispatch(&scene, &task("claude", &[git(ONE)]));
    assert!(
        !said.went_well && said.text.contains(".claude.json"),
        "{}",
        said.text
    );
    let mut elsewhere = task("claude", &[git(ONE)]);
    elsewhere["spec"]["host"] = json!("mux/far-away");
    let said = dispatch(&scene, &elsewhere);
    assert!(said.text.contains("far-away"), "{}", said.text);
    assert!(said.went_well && exists(&scene, "task", "worker"));
}

#[test]
fn a_shared_default_names_the_agent() {
    let scene = support::scene();
    let shared = json!({"apiVersion": "fleet/v1alpha1", "kind": "TaskConfig", "metadata": {"name": "reviewer"}, "spec": {"harness": "claude"}});
    scene.client.apply(&shared).expect("the shared defaults");
    let mut worker = task("claude", &[git(ONE)]);
    worker["spec"]["configRef"] = json!({"name": "reviewer"});
    worker["spec"]
        .as_object_mut()
        .expect("a spec")
        .remove("harness");
    let said = dispatch(&scene, &worker);
    assert!(!said.went_well && said.text.contains(ONE), "{}", said.text);
}

fn git_in(folder: &Path, args: &[&str]) {
    fs::create_dir_all(folder).expect("a folder");
    let ran = Command::new("git")
        .args(["-c", "user.name=A", "-c", "user.email=a@b.example"])
        .args(args)
        .current_dir(folder)
        .output()
        .expect("git runs");
    assert!(ran.status.success(), "{ran:?}");
}

#[test]
fn a_folder_of_a_repository_is_named_by_what_the_trust_covers() {
    let scene = support::scene();
    let repository = home(&scene).join("repo");
    git_in(&repository, &["init", "-q"]);
    git_in(&repository, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git_in(&repository, &["worktree", "add", "-q", "../linked"]);
    let linked = home(&scene).join("linked");
    let covers = |folder: &Path| {
        let said = dispatch(&scene, &task("claude", &[file_url(folder)]));
        said.text.lines().nth(1).unwrap_or_default().to_owned()
    };
    fs::create_dir_all(repository.join("sub")).expect("a subfolder");
    for folder in [repository.join("sub"), linked.clone()] {
        let named = covers(&folder);
        assert!(named.ends_with("/repo"), "{named}");
    }

    let forged = home(&scene).join("forged");
    fs::create_dir_all(&forged).expect("a folder");
    fs::copy(linked.join(".git"), forged.join(".git")).expect("a made-up link");
    let named = covers(&forged);
    assert!(named.ends_with("/forged"), "{named}");

    let own = forged.join("made-up");
    fs::create_dir_all(&own).expect("a made-up git folder");
    fs::write(forged.join(".git"), "gitdir: made-up\n").expect("its link");
    fs::write(
        own.join("gitdir"),
        forged.join(".git").to_string_lossy().as_bytes(),
    )
    .expect("its way back");
    fs::write(
        own.join("commondir"),
        repository.join(".git").to_string_lossy().as_bytes(),
    )
    .expect("a claim");
    let named = covers(&forged);
    assert!(named.ends_with("/forged"), "{named}");
}

#[test]
fn a_second_folder_needs_a_yes_of_its_own() {
    let scene = support::scene();
    let parent = home(&scene).join("work");
    let (one, two) = (parent.join("one"), parent.join("two"));
    for folder in [&one, &two] {
        fs::create_dir_all(folder).expect("a folder");
    }
    claude_trusts(&home(&scene), &[parent]);
    let said = dispatch(&scene, &task("claude", &[file_url(&one), file_url(&two)]));
    let named = said.text.lines().nth(1).unwrap_or_default();
    assert!(
        !said.went_well && named.ends_with("/two") && !named.contains("/one"),
        "{named}"
    );
}

#[cfg(unix)]
#[test]
fn a_linked_workspace_folder_is_named_by_its_real_path() {
    let scene = support::scene();
    let disk = scene.dir.path().join("disk");
    fs::create_dir_all(&disk).expect("a folder");
    std::os::unix::fs::symlink(&disk, scene.dir.path().join("mux")).expect("a link");
    let said = dispatch(&scene, &task("claude", &[git(ONE)]));
    assert!(
        said.text.contains("disk/workspaces/.sources"),
        "{}",
        said.text
    );
}

#[test]
fn a_bare_repository_is_trusted_by_the_copy_that_fleet_makes_of_it() {
    let scene = support::scene();
    let bare = home(&scene).join("app.git");
    git_in(&bare, &["init", "-q", "--bare"]);
    let url = format!("git+{}", file_url(&bare));
    claude_trusts(&home(&scene), std::slice::from_ref(&bare));
    assert!(!dispatch(&scene, &task("claude", std::slice::from_ref(&url))).went_well);
    let path = bare.to_string_lossy();
    let path = path.trim_start_matches(r"\\?\");
    claude_trusts(&home(&scene), &[source(&scene, path)]);
    let said = dispatch(&scene, &task("claude", &[url]));
    assert!(said.went_well, "{}", said.text);
}

#[test]
fn a_folder_with_settings_of_its_own_needs_a_yes_of_its_own() {
    let scene = support::scene();
    let parent = home(&scene).join("work");
    let child = parent.join("child");
    fs::create_dir_all(child.join(".claude")).expect("a folder");
    claude_trusts(&home(&scene), &[parent]);
    assert!(dispatch(&scene, &task("claude", &[file_url(&child)])).went_well);
    fs::write(child.join(".claude/settings.json"), "{}").expect("settings of its own");
    assert!(!dispatch(&scene, &task("claude", &[file_url(&child)])).went_well);
}

#[test]
fn an_account_that_an_env_provider_names_is_read_or_said_to_be_unknown() {
    let scene = support::scene();
    claude_trusts(&scene.home("account"), &[source(&scene, ONE)]);
    let provider = |spec: Value| {
        let made = json!({"apiVersion": "fleet/v1alpha1", "kind": "EnvProvider", "metadata": {"name": "account"}, "spec": spec});
        scene.client.apply(&made).expect("a provider");
    };
    provider(json!({"data": {"CLAUDE_CONFIG_DIR": scene.home("account")}}));
    let shared = json!({"apiVersion": "fleet/v1alpha1", "kind": "TaskConfig", "metadata": {"name": "account"},
        "spec": {"harness": "claude", "envFrom": [{"name": "account"}]}});
    scene.client.apply(&shared).expect("the shared defaults");
    let mut worker = task("claude", &[git(ONE)]);
    worker["spec"]["configRef"] = json!({"name": "account"});
    worker["spec"]["dispatch"] = json!(false);
    assert_eq!(dispatch(&scene, &worker).text.trim(), "Given to Fleet.");
    let file = scene.dir.path().join("env.json");
    fs::write(&file, "{}").expect("variables");
    provider(json!({"sources": [{"type": "file", "path": file}]}));
    worker["metadata"]["name"] = json!("other");
    let said = dispatch(&scene, &worker);
    assert!(
        said.went_well && said.text.contains("EnvProvider"),
        "{}",
        said.text
    );
}

#[test]
fn only_a_task_a_schedule_or_a_workflow_is_taken() {
    let scene = support::scene();
    let other = json!({"apiVersion": "fleet/v1alpha1", "kind": "TaskConfig", "metadata": {"name": "default"}, "spec": {"harness": "claude"}});
    assert!(!dispatch(&scene, &other).went_well);
    assert!(!exists(&scene, "taskconfig", "default"));
}
