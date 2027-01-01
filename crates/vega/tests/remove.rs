#![cfg(target_os = "linux")]

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::{PACE, Scene, fleet_bin, scene_on, soon};
use vega::checks::SCRATCH_STORE;

struct Installed {
    scene: Scene,
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
    fs::write(path, text).expect("the file is written");
}

fn sum(path: &Path) -> String {
    let found = Sha256::digest(fs::read(path).expect("a file"));
    found.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn installed() -> Installed {
    let installed = Installed {
        scene: scene_on(SCRATCH_STORE, Some(fleet_bin())),
    };
    let folder = installed.folder();
    write(&folder.join("vega.toml"), "");
    write(&folder.join("install.sh"), "");
    write(&folder.join("workspace/AGENTS.md"), "the release's rules");
    fs::copy(env!("CARGO_BIN_EXE_vega"), folder.join("vega")).expect("the program");
    let shipped = ["vega", "vega.toml", "install.sh", "workspace/AGENTS.md"];
    let sums = shipped.map(|file| format!("{}  ./{file}\n", sum(&folder.join(file))));
    write(&folder.join("release.sums"), &sums.concat());
    let link = installed.home().join(".local/bin/vega");
    fs::create_dir_all(link.parent().expect("a folder")).expect("the folder");
    symlink(folder.join("vega"), link).expect("the link");
    write(&installed.settings().join("from-fleet.json"), "[]");
    write(
        &installed.settings().join("tasks/vega-next/kept"),
        "another VEGA",
    );
    write(&installed.profile(), include_str!("../harness/vega.toml"));
    installed.apply("vega", &folder.join("workspace"), &json!({}));
    let tasks = installed.scene.client.tasks().expect("the Tasks");
    let uid = &tasks[0].metadata.uid;
    installed.apply(
        "build-it",
        &installed.home(),
        &json!({"gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": uid}),
    );
    installed.let_fleet_work().expect("it reconciles");
    installed
}

impl Installed {
    fn home(&self) -> PathBuf {
        let home = self.scene.home("ada's home");
        fs::create_dir_all(&home).expect("a home");
        home.canonicalize().expect("a real path")
    }

    fn folder(&self) -> PathBuf {
        self.home().join(".local/share/vega")
    }

    fn settings(&self) -> PathBuf {
        self.home().join(".config/vega")
    }

    fn profile(&self) -> PathBuf {
        let config = self.scene.client.config();
        config.with_file_name("harnesses").join("vega.toml")
    }

    fn apply(&self, name: &str, workspace: &Path, labels: &Value) {
        let place = format!("file://{}", workspace.display()).replace(' ', "%20");
        self.scene
            .client
            .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
                "metadata": {"name": name, "labels": labels},
                "spec": {"harness": "claude", "brief": "A test.", "workspace": [place], "dispatch": true}}))
            .expect("the Task is applied");
    }

    fn let_fleet_work(&self) -> vega::fleet::Result<()> {
        self.scene.client.reconcile()?;
        let host = self.scene.client.config().with_file_name("fake-host");
        let state = host.join("state.json");
        let held = fs::read_to_string(&state).expect("the sessions of the stand-in host");
        let resting = held.replace(r#""atRest": false"#, r#""atRest": true"#);
        fs::write(&state, resting).expect("their turns have ended");
        Ok(())
    }

    fn tasks(&self) -> Vec<String> {
        let tasks = self.scene.client.tasks().expect("the Tasks");
        tasks.iter().map(|task| task.name().to_owned()).collect()
    }

    fn command(&self, flags: &[&str]) -> Command {
        let mut command = Command::new(self.home().join(".local/bin/vega"));
        command
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", std::env::var_os("PATH").expect("a PATH"))
            .env("FLEET_BIN", fleet_bin())
            .env("FLEET_CONFIG", self.scene.client.config())
            .current_dir(self.home())
            .stdin(Stdio::null())
            .arg("remove")
            .args(flags);
        command
    }

    fn remove(&self, flags: &[&str]) -> (bool, String) {
        ran(&mut self.command(flags))
    }

    fn remove_while_fleet_runs(&self, flags: &[&str]) -> (bool, String) {
        let is_done = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                while !is_done.load(Ordering::Relaxed) {
                    let _ = self.let_fleet_work();
                    thread::sleep(PACE);
                }
            });
            let ran = self.remove(flags);
            is_done.store(true, Ordering::Relaxed);
            ran
        })
    }

    fn kept(&self) -> Option<PathBuf> {
        let beside = fs::read_dir(self.home().join(".local/share")).expect("the folder");
        beside
            .map(|entry| entry.expect("an entry").path())
            .find(|path| path.to_string_lossy().contains("vega.kept."))
    }

    fn is_whole(&self) -> bool {
        self.folder().join("vega").is_file()
            && self.settings().join("from-fleet.json").is_file()
            && self.profile().is_file()
            && self.home().join(".local/bin/vega").exists()
    }
}

fn ran(command: &mut Command) -> (bool, String) {
    let out = command.output().expect("vega runs");
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

#[test]
fn one_yes_takes_vega_away_and_leaves_the_rest() {
    let vega = installed();
    write(&vega.folder().join("workspace/CUSTOM.md"), "my rules");
    write(
        &vega.folder().join("workspace/private/INSTRUCTIONS.md"),
        "mine",
    );
    let of_vega = ["asks/w.json", "drafts/w.json", "kept-workers.json"];
    for file in of_vega {
        write(&vega.settings().join(file), "{}");
    }

    let (listed, said) = vega.remove(&[]);
    assert!(!listed, "a script must not take this for done: {said}");
    for named in [
        "the Task vega",
        "build-it",
        ".local/share/vega",
        ".config/vega",
        "questions",
    ] {
        assert!(said.contains(named), "{named}: {said}");
    }
    assert!(vega.is_whole(), "{said}");
    assert_eq!(vega.tasks(), ["build-it", "vega"]);

    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    assert_eq!(vega.tasks(), ["build-it"], "{said}");
    assert!(!vega.folder().exists());
    assert!(
        vega.home()
            .join(".local/bin/vega")
            .symlink_metadata()
            .is_err()
    );
    assert!(!vega.profile().exists());
    assert!(!vega.settings().join("from-fleet.json").exists());
    assert!(vega.settings().join("tasks/vega-next/kept").exists());
    assert!(vega.scene.client.config().exists());
    for file in of_vega {
        assert!(!vega.settings().join(file).exists(), "{file}: {said}");
    }
    let kept = vega.kept().expect("the person's own files");
    assert!(said.contains(&kept.display().to_string()), "{said}");
    let own =
        |file: &str| fs::read_to_string(kept.join("workspace").join(file)).expect("a kept file");
    assert_eq!(own("CUSTOM.md"), "my rules");
    assert_eq!(own("private/INSTRUCTIONS.md"), "mine");
    assert!(!kept.join("vega").exists(), "VEGA's own files are gone");
    assert!(!kept.join("workspace/AGENTS.md").exists());
    assert!(!kept.join(".being-removed").exists());
}

#[test]
fn the_session_is_ended_at_once_and_an_older_fleet_is_asked_without_that_option() {
    use std::os::unix::fs::PermissionsExt;
    let vega = installed();
    let (asked, fleet) = (vega.home().join("asked"), vega.home().join("fleet"));
    let refuses = "error: unexpected argument '\x1b[33m--now\x1b[0m' found";
    let real = fleet_bin();
    let old = format!(
        "#!/bin/sh\necho \"$*\" >>'{0}'\ncase \"$*\" in *' --now'*) printf '%s\\n' \"{refuses}\" >&2; exit 2 ;; esac\nexec '{1}' \"$@\"\n",
        asked.display().to_string().replace('\'', "'\\''"),
        Path::new(&real).display()
    );
    write(&fleet, &old);
    fs::set_permissions(&fleet, fs::Permissions::from_mode(0o700)).expect("it may run");
    let (_, said) = ran(vega.command(&["--yes"]).env("FLEET_BIN", &fleet));
    assert!(said.contains("fleet service start"), "{said}");
    let asked = fs::read_to_string(asked).expect("what Fleet was asked");
    let deletes: Vec<&str> = asked
        .lines()
        .filter(|line| line.contains("delete task"))
        .collect();
    assert_eq!(deletes.len(), 2, "{asked}");
    assert!(deletes[0].ends_with("delete task vega --now"), "{asked}");
    assert!(deletes[1].ends_with("delete task vega"), "{asked}");
}

#[test]
fn nothing_else_goes_while_fleet_still_holds_the_session() {
    let vega = installed();
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("fleet service start"), "{said}");
    assert!(vega.is_whole(), "{said}");

    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    assert!(!vega.folder().exists());
    assert!(!vega.settings().join("from-fleet.json").exists());
    assert!(vega.kept().is_none(), "there was nothing to keep");
}

#[test]
fn a_profile_that_another_task_runs_with_stays() {
    let vega = installed();
    let elsewhere = vega.home().join("elsewhere");
    fs::create_dir_all(&elsewhere).expect("a folder");
    vega.scene
        .client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": "vega-next"},
            "spec": {"harness": "vega", "brief": "Another VEGA.", "workspace": [format!("file://{}", elsewhere.display()).replace(' ', "%20")], "dispatch": false}}))
        .expect("another VEGA");
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    assert!(vega.profile().exists(), "{said}");
    assert_eq!(vega.tasks(), ["build-it", "vega-next"]);
}

#[test]
fn a_store_that_cannot_be_read_removes_nothing() {
    let vega = installed();
    let (removed, said) = ran(vega.command(&["--yes"]).env("FLEET_BIN", "no-such-fleet"));
    assert!(!removed, "{said}");
    assert!(said.contains("Nothing was removed"), "{said}");
    assert!(vega.is_whole());
}

#[test]
fn a_vega_that_was_never_set_up_goes_without_fleet() {
    let vega = installed();
    fs::remove_file(vega.scene.client.config()).expect("no config");
    let (removed, said) = ran(vega.command(&["--yes"]).env("FLEET_BIN", "no-such-fleet"));
    assert!(removed, "{said}");
    assert!(!vega.folder().exists());
}

#[test]
fn a_checkout_and_a_session_of_fleet_are_left_alone() {
    let vega = installed();
    let (removed, said) = ran(vega.command(&["--yes"]).env("FLEET_TASK", "build-it"));
    assert!(!removed, "{said}");
    assert!(said.contains("terminal of yours"), "{said}");
    fs::remove_file(vega.folder().join("release.sums")).expect("a checkout has none");
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("install.sh --uninstall"), "{said}");
    assert!(vega.is_whole());
}

#[test]
fn a_vega_open_outside_fleet_is_closed_first() {
    let vega = installed();
    vega.scene.fleet(&["delete", "task", "vega"]);
    soon("the Task to go", || {
        vega.let_fleet_work().ok()?;
        (!vega.tasks().contains(&"vega".to_owned())).then_some(())
    });
    let held = fs::File::create(vega.settings().join("open.lock")).expect("the lock");
    held.lock().expect("held");
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("ctrl+c"), "{said}");
    assert!(vega.is_whole());
}

#[test]
fn what_is_not_as_released_is_named_and_stays() {
    let vega = installed();
    let folder = vega.folder();
    write(&folder.join("workspace/AGENTS.md"), "my own rules");
    write(&folder.join(".git/refs/stash"), "my work");
    write(
        &folder.join("workspace/.agents/skills/mine/SKILL.md"),
        "my skill",
    );
    let elsewhere = vega.home().join("elsewhere");
    write(&elsewhere.join("precious"), "not VEGA's");
    symlink(&elsewhere, folder.join("tasks")).expect("a link");
    let (_, said) = vega.remove(&[]);
    for named in ["workspace/AGENTS.md", ".git", "workspace/.agents", "tasks"] {
        assert!(said.contains(named), "{named}: {said}");
    }
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    let kept = vega.kept().expect("what stays");
    let own = |file: &str| fs::read_to_string(kept.join(file)).expect("a kept file");
    assert_eq!(own("workspace/AGENTS.md"), "my own rules");
    assert_eq!(own(".git/refs/stash"), "my work");
    assert_eq!(own("workspace/.agents/skills/mine/SKILL.md"), "my skill");
    assert!(elsewhere.join("precious").exists());
}

#[test]
fn a_settings_folder_that_the_person_named_is_left_alone() {
    let vega = installed();
    let documents = vega.home().join("Documents");
    write(&documents.join("pages/thesis.txt"), "years of work");
    write(&documents.join("window-url"), "");
    let is_done = AtomicBool::new(false);
    let (removed, said) = thread::scope(|scope| {
        scope.spawn(|| {
            while !is_done.load(Ordering::Relaxed) {
                let _ = vega.let_fleet_work();
                thread::sleep(PACE);
            }
        });
        let ran = ran(vega.command(&["--yes"]).env("VEGA_HOME", &documents));
        is_done.store(true, Ordering::Relaxed);
        ran
    });
    assert!(removed, "{said}");
    assert!(said.contains("which VEGA_HOME names"), "{said}");
    assert!(documents.join("pages/thesis.txt").exists());
    assert!(vega.settings().join("from-fleet.json").exists());
}

#[test]
fn a_file_vega_did_not_write_stays_in_its_settings() {
    let vega = installed();
    write(&vega.settings().join("notes.txt"), "mine");
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    assert!(vega.settings().join("notes.txt").exists());
    assert!(
        vega.kept().is_none(),
        "nothing in the folder was the person's"
    );
    assert!(!vega.settings().join("from-fleet.json").exists());
}

#[test]
fn a_failure_halfway_names_the_place_and_the_next_run_finishes() {
    use std::os::unix::fs::PermissionsExt;
    let vega = installed();
    let workspace = vega.folder().join("workspace");
    let writable = |bits| fs::set_permissions(&workspace, fs::Permissions::from_mode(bits));
    writable(0o555).expect("read-only");
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    writable(0o755).expect("writable");
    assert!(!removed, "{said}");
    assert!(said.contains("workspace/AGENTS.md"), "{said}");
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(removed, "{said}");
    assert!(!vega.folder().exists());
    assert!(!vega.settings().join("from-fleet.json").exists());
    assert!(vega.kept().is_none(), "{said}");
}

#[test]
fn it_takes_no_other_words_since_it_removes_every_vega_of_the_folder() {
    let vega = installed();
    for more in [&["--task", "vega-two", "--yes"][..], &["vega-two", "--yes"]] {
        let (removed, said) = vega.remove(more);
        assert!(!removed, "{said}");
        assert!(said.contains("--name"), "{said}");
        assert!(vega.is_whole());
        assert_eq!(vega.tasks(), ["build-it", "vega"]);
    }
}

#[test]
fn the_settings_of_a_vega_in_another_store_stay() {
    let vega = installed();
    vega.scene.fleet(&["delete", "task", "vega"]);
    soon("the Task to go", || {
        vega.let_fleet_work().ok()?;
        (!vega.tasks().contains(&"vega".to_owned())).then_some(())
    });
    vega.apply("vega-three", &vega.folder().join("workspace"), &json!({}));
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    assert!(vega.settings().join("from-fleet.json").exists(), "{said}");
    assert_eq!(vega.tasks(), ["build-it"]);
}

#[test]
fn a_task_inside_the_folder_or_a_plan_mode_in_use_stops_it() {
    let vega = installed();
    let hooks = vega.profile().with_file_name("claude-plans.toml");
    let mut turn_on = Command::new(vega.home().join(".local/bin/vega"));
    turn_on
        .args(["plan-mode", "on", "claude"])
        .env("HOME", vega.home())
        .env("FLEET_BIN", fleet_bin())
        .env("FLEET_CONFIG", vega.scene.client.config())
        .env_remove("FLEET_TASK");
    let (is_on, said) = ran(&mut turn_on);
    assert!(is_on && hooks.is_file(), "{said}");
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("vega plan-mode off claude"), "{said}");
    assert!(vega.is_whole());
    fs::remove_file(hooks).expect("off");

    let linked = vega.home().join("linked");
    symlink(vega.folder(), &linked).expect("a link");
    fs::create_dir_all(vega.folder().join("workspace/dispatch")).expect("a folder");
    vega.apply("inside", &linked.join("workspace/dispatch"), &json!({}));
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("the Task inside"), "{said}");
    assert!(vega.is_whole());
}

#[test]
fn a_worker_in_the_workspace_of_vega_is_not_ended() {
    let vega = installed();
    let workspace = vega.folder().join("workspace");
    let tasks = vega.scene.client.tasks().expect("the Tasks");
    let is_vega = |task: &&vega::fleet::Task| task.name() == "vega";
    let uid = &tasks.iter().find(is_vega).expect("VEGA").metadata.uid;
    let of_vega = json!({"gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": uid});
    vega.apply("write-it", &workspace, &of_vega);
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("the Task write-it"), "{said}");
    assert!(said.contains("Nothing was removed"), "{said}");
    assert!(vega.is_whole());
    assert_eq!(vega.tasks(), ["build-it", "vega", "write-it"]);
}

#[test]
fn a_task_that_only_reads_the_workspace_of_vega_is_not_ended() {
    let vega = installed();
    let place = format!("file://{}", vega.folder().join("workspace").display());
    vega.scene
        .client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": "mine"},
            "spec": {"harness": "claude", "brief": "Mine.", "dispatch": false,
                "workspace": ["https://example.com/a/b.git", place.replace(' ', "%20")]}}))
        .expect("the Task is applied");
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("the Task mine"), "{said}");
    assert!(said.contains("Nothing was removed"), "{said}");
    assert_eq!(vega.tasks(), ["build-it", "mine", "vega"]);
}

#[test]
fn an_old_note_does_not_take_the_settings_of_a_vega_elsewhere() {
    let vega = installed();
    let waiting = vega.settings().join("tasks/vega-next/from-fleet.json");
    write(&waiting, "[]");
    write(&vega.folder().join(".being-removed"), "vega\nvega-next");
    let elsewhere = vega.home().join("elsewhere");
    fs::create_dir_all(&elsewhere).expect("a folder");
    vega.apply("vega-next", &elsewhere, &json!({}));
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    assert!(waiting.exists(), "{said}");
    assert!(!vega.settings().join("from-fleet.json").exists());
}

#[test]
fn two_runs_that_stopped_forget_no_settings() {
    let vega = installed();
    let ended = vega.settings().join("tasks/vega-three/from-fleet.json");
    write(&ended, "[]");
    write(&vega.folder().join(".being-removed"), "vega\nvega-three");
    let (removed, said) = vega.remove(&["--yes"]);
    assert!(!removed, "{said}");
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    assert!(removed, "{said}");
    assert!(!ended.exists(), "{said}");
}

#[test]
fn a_store_that_is_not_there_is_named_and_an_open_vega_stops_it() {
    let vega = installed();
    let elsewhere = vega.home().join("no-store/config.toml");
    let remove = |flags: &[&str]| ran(vega.command(flags).env("FLEET_CONFIG", &elsewhere));
    let lock = vega.settings().join("tasks/vega-next/open.lock");
    let held = fs::File::create(lock).expect("the lock");
    held.lock().expect("held");
    let (_, said) = remove(&[]);
    assert!(said.contains("no Fleet store at"), "{said}");
    assert!(said.contains("no-store/config.toml"), "{said}");
    let (removed, said) = remove(&["--yes"]);
    assert!(!removed, "{said}");
    assert!(said.contains("tasks/vega-next"), "{said}");
    assert!(vega.is_whole());
}

#[test]
fn a_file_changed_after_the_question_stays() {
    let vega = installed();
    let rules = vega.folder().join("workspace/AGENTS.md");
    let is_done = AtomicBool::new(false);
    let (removed, said) = thread::scope(|scope| {
        scope.spawn(|| {
            soon("the removal to begin", || {
                vega.folder().join(".being-removed").exists().then_some(())
            });
            write(&rules, "written at the last moment");
            while !is_done.load(Ordering::Relaxed) {
                let _ = vega.let_fleet_work();
                thread::sleep(PACE);
            }
        });
        let ran = vega.remove(&["--yes"]);
        is_done.store(true, Ordering::Relaxed);
        ran
    });
    assert!(removed, "{said}");
    let kept = vega.kept().expect("the changed file");
    assert!(said.contains(&kept.display().to_string()), "{said}");
    let rules = fs::read_to_string(kept.join("workspace/AGENTS.md"));
    assert_eq!(rules.expect("kept"), "written at the last moment");
}

#[test]
fn a_folder_that_cannot_get_its_new_name_can_be_finished() {
    use std::os::unix::fs::PermissionsExt;
    let vega = installed();
    write(&vega.folder().join("workspace/CUSTOM.md"), "my rules");
    let beside = vega.home().join(".local/share");
    let writable = |bits| fs::set_permissions(&beside, fs::Permissions::from_mode(bits));
    writable(0o555).expect("read-only");
    let (removed, said) = vega.remove_while_fleet_runs(&["--yes"]);
    writable(0o755).expect("writable");
    assert!(!removed, "{said}");
    let program = vega.folder().join("vega").display().to_string();
    let again = format!("'{}' remove", program.replace('\'', "'\\''"));
    assert!(said.contains(&again), "{said}");
    let mut again = Command::new(vega.folder().join("vega"));
    again
        .env("HOME", vega.home())
        .env("FLEET_BIN", fleet_bin())
        .env("FLEET_CONFIG", vega.scene.client.config())
        .env_remove("FLEET_TASK")
        .env_remove("VEGA_HOME")
        .args(["remove", "--yes"]);
    let (removed, said) = ran(&mut again);
    assert!(removed, "{said}");
    let kept = vega.kept().expect("the person's own file");
    assert!(kept.join("workspace/CUSTOM.md").exists());
    assert!(!kept.join("vega").exists());
}

#[test]
fn settings_that_stay_are_named() {
    let vega = installed();
    write(&vega.settings().join("workspace/draft.md"), "work");
    write(&vega.settings().join("notes.txt"), "mine");
    let (_, said) = vega.remove(&[]);
    assert!(said.contains("notes.txt, workspace"), "{said}");

    let dotfiles = vega.home().join("dotfiles");
    fs::rename(vega.settings(), &dotfiles).expect("moved");
    symlink(&dotfiles, vega.settings()).expect("a link");
    let (_, said) = vega.remove(&[]);
    assert!(said.contains(".config/vega, which is a link"), "{said}");
}
