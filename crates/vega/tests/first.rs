#![cfg(unix)]

#[path = "support/machine.rs"]
mod machine;
mod support;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use machine::{Machine, real, write};
use serde_json::{Value, json};
use support::{Reply, TERMINAL, fleet_bin, page, soon};

struct First<'a> {
    machine: &'a Machine,
    child: Child,
}

impl Drop for First<'_> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn a_running_vega() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            let _ = BufReader::new(&stream).read_line(&mut line);
            let _ = write!(
                &stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 4\r\n\r\nVEGA"
            );
        }
    });
    format!("http://{address}/s/next/")
}

const FLEET_THAT_WAKES: &str = r#"#!/bin/bash
serves() {
	PATH=$1 "$(command -v sleep)" 60 >/dev/null 2>&1 &
	echo $! >"$HOME/manager"
}
case " $* " in
*" service start "*)
	[ -f "$HOME/no-service" ] && exit 3
	if [ -f "$HOME/ended" ]; then
		rm "$HOME/ended"
		serves "$PATH"
		exit 0
	fi
	echo service >>"$HOME/woke"
	exit 0
	;;
*" service install --name fleet-up "*)
	plist=$HOME/Library/LaunchAgents/fleet-up.plist
	/usr/bin/plutil -replace EnvironmentVariables.PATH -string "$PATH" "$plist"
	exit 0
	;;
*" service stop "*)
	kill "$(cat "$HOME/manager")"
	touch "$HOME/ended"
	exit 0
	;;
*" service restart "*)
	path=$(sed -n 's/^Environment="PATH=\(.*\)"$/\1/p' "$HOME/.config/systemd/user/fleet-up.service.d/"*.conf | tail -n 1)
	(sleep 1; serves "$path") >/dev/null 2>&1 &
	exit 0
	;;
*" up "*)
	echo up >>"$HOME/woke"
	exit 0
	;;
*" version --json "*)
	if [ -f "$HOME/manager" ]; then
		echo "{\"manager\":{\"held\":$([ -f "$HOME/ended" ] && echo false || echo true),\"holder\":\"fleet-up-$(cat "$HOME/manager")@boot\",\"supervisor\":$(cat "$HOME/supervisor")}}"
		exit 0
	fi
	[ -f "$HOME/woke" ] && echo '{"manager":{"held":true}}' && exit 0
	;;
*" list task --json "*)
	[ -f "$HOME/given-up" ] && "$REAL" "$@" | jq --arg c "$(cat "$HOME/given-up")" '(.items? // .) | map(.status += {phase: "Spawned", conversation: $c, sessionState: "Lost", conditions: [{type: "NeedsAttention", status: "True", reason: "CannotResume", message: "3 revives"}]})' && exit 0
	;;
*" delete task vega "*)
	rm -f "$HOME/given-up"
	"$REAL" "$@"
	exec "$REAL" reconcile --max-passes 8
	;;
*" attach vega --wake "*)
	[ -f "$HOME/no-wake" ] || [ -f "$HOME/given-up" ] && exit 3
	echo attach >>"$HOME/woke"
	echo "$NEXT" >"$HOME/.config/vega/window-url"
	exit 0
	;;
esac
exec "$REAL" "$@"
"#;

fn fleet_that_wakes(machine: &Machine, next: &str) {
    let real = fleet_bin();
    let known = format!("REAL={}\nNEXT={next}\nserves()", real.to_string_lossy());
    write(
        &machine.dir.path().join("fleet.sh"),
        &FLEET_THAT_WAKES.replacen("serves()", &known, 1),
    );
}

impl<'a> First<'a> {
    fn on(machine: &'a Machine) -> Self {
        let fleet = machine.dir.path().join("fleet.sh");
        let said = |name: &str| {
            fs::File::create(machine.home().join(name)).expect("a file for what it says")
        };
        let mut command = machine.command(env!("CARGO_BIN_EXE_vega-test-setup"));
        if fleet.exists() {
            command.env("TEST_FLEET", fleet);
        }
        let child = command
            .arg("start")
            .stdin(Stdio::null())
            .stdout(said("out"))
            .stderr(said("err"))
            .spawn()
            .expect("vega start runs");
        Self { machine, child }
    }

    fn of_a_window(machine: &'a Machine) -> Self {
        let child = machine
            .command(env!("CARGO_BIN_EXE_vega-test-setup"))
            .args(["start", "--for-window"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("vega start runs");
        Self { machine, child }
    }

    fn url(&self) -> String {
        soon("the first screen's address", || {
            let file = self.machine.home().join(".config/vega/window-url");
            let url = fs::read_to_string(file).ok()?.trim().to_owned();
            (!url.is_empty()).then_some(url)
        })
    }

    fn until(&self, step: &str) -> Value {
        let url = self.url();
        soon(step, || {
            let state: Value = serde_json::from_str(&page(&url, "GET", "state", "")?.body).ok()?;
            (state["setup"]["step"] == step).then(|| state["setup"].clone())
        })
    }

    fn state(&self) -> Value {
        let state = page(&self.url(), "GET", "state", "").expect("the first screen answers");
        serde_json::from_str::<Value>(&state.body).expect("its state")["setup"].clone()
    }

    fn act(&self, op: &str) -> u16 {
        page(&self.url(), "POST", "act", &json!({"op": op}).to_string())
            .expect("the first screen answers")
            .status
    }
}

#[test]
fn one_press_sets_everything_up_and_the_conversation_opens_after_the_sign_in() {
    let machine = Machine::new();
    let next = a_running_vega();
    fleet_that_wakes(&machine, &next);
    let mut first = First::on(&machine);

    let asks = first.until("ask");
    let missing: Vec<&str> = asks["parts"]
        .as_array()
        .expect("the parts")
        .iter()
        .filter(|part| part["state"] == "missing" && part["by"] == "vega")
        .filter_map(|part| part["part"].as_str())
        .collect();
    let all = [
        "agent", "fleet", "tools", "store", "adapter", "forge", "vega",
    ];
    assert_eq!(missing, all, "one yes names all it covers: {asks}");
    assert_eq!(machine.times("claude-ran"), 0, "nothing starts unasked");

    assert_eq!(first.act("install"), 204);
    let waits = first.until("person");
    assert_eq!(waits["part"]["part"], "sign-in", "{waits}");
    assert_eq!(machine.times("woke"), 0, "VEGA waits for the sign-in");

    write(&machine.home().join("signed-in"), "");
    let opened = first.until("open");
    assert_eq!(opened["plans"], "Plans: thurstack.");
    assert_eq!(opened["next"], next);
    let ended = soon("its end", || {
        first.child.try_wait().expect("it is followed")
    });
    assert!(ended.success(), "{ended}");
    let address = fs::read_to_string(machine.home().join(".config/vega/window-url"));
    assert_eq!(address.expect("VEGA's address stays").trim(), next);
}

#[test]
fn the_first_screen_ends_with_its_window() {
    let machine = Machine::new();
    let mut first = First::of_a_window(&machine);
    first.until("ask");
    drop(first.child.stdin.take());
    soon("its end", || {
        first.child.try_wait().expect("it is followed")
    });
    assert!(!machine.home().join(".config/vega/window-url").exists());
}

#[test]
fn two_setups_never_install_at_the_same_time() {
    let machine = Machine::new();
    let slow = "#!/bin/bash\nmkdir \"$HOME/at-work\" || touch \"$HOME/collided\"\nsleep 1\nrm -r \"$HOME/at-work\"\necho ran >>\"$HOME/claude-ran\"\nexit 1\n";
    write(&machine.dir.path().join("claude.sh"), slow);
    thread::scope(|both| {
        for _ in 0..2 {
            both.spawn(|| machine.setup(&["--yes", "--json"]));
        }
    });
    assert_eq!(machine.times("claude-ran"), 2);
    assert!(!machine.home().join("collided").exists());
}

#[test]
fn a_vega_that_is_there_is_woken_without_a_question() {
    let machine = Machine::new();
    let next = a_running_vega();
    vega_that_is_set_up(&machine, &next);
    let first = First::on(&machine);
    assert_eq!(first.until("open")["next"], next);
    let woke = fs::read_to_string(machine.home().join("woke")).expect("Fleet was asked");
    assert!(woke.starts_with("service\nattach\n"), "{woke}");
    soon("how to open it again", || {
        let said = fs::read_to_string(machine.home().join("err")).ok()?;
        (said.contains("VEGA runs") && said.contains("`vega start`")).then_some(())
    });
}

struct Manager(Child);

impl Drop for Manager {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn a_service_that_searches(machine: &Machine, dirs: &[&Path]) -> Manager {
    let folder = machine
        .home()
        .join(".config/systemd/user/fleet-up.service.d");
    fs::create_dir_all(&folder).expect("the service's folder");
    let path = std::env::join_paths(dirs).expect("a PATH");
    let path = path.to_string_lossy();
    let theirs = format!("[Service]\nEnvironment=\"PATH={path}\"\n");
    fs::write(folder.join("theirs.conf"), theirs).expect("the drop-in");
    let supervisor = if cfg!(target_os = "macos") {
        launchd_agent_that_searches(machine, &path);
        json!({"kind": "launchd", "unit": "fleet-up"})
    } else {
        json!({"kind": "systemd", "unit": "fleet-up.service"})
    };
    fs::write(machine.home().join("supervisor"), supervisor.to_string()).expect("who runs it");
    let sleeps = Command::new(real("sleep"))
        .arg("60")
        .env_clear()
        .env("PATH", path.as_ref())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("a manager");
    fs::write(machine.home().join("manager"), sleeps.id().to_string()).expect("its pid");
    Manager(sleeps)
}

fn launchd_agent(machine: &Machine) -> PathBuf {
    machine.home().join("Library/LaunchAgents/fleet-up.plist")
}

fn launchd_agent_that_searches(machine: &Machine, path: &str) {
    let agent = launchd_agent(machine);
    fs::create_dir_all(agent.parent().expect("a folder")).expect("the folder");
    let held = json!({"Label": "fleet-up", "EnvironmentVariables": {"PATH": path}});
    fs::write(&agent, held.to_string()).expect("the agent");
    let made = Command::new("/usr/bin/plutil")
        .args(["-convert", "xml1"])
        .arg(&agent)
        .status();
    assert!(made.expect("plutil runs").success());
}

fn without_vega(machine: &Machine) -> PathBuf {
    let dir = machine.dir.path().join("system");
    fs::create_dir_all(&dir).expect("the folder");
    for name in ["bash", "sleep", "cat", "jq"] {
        symlink(real(name), dir.join(name)).expect("a program");
    }
    dir
}

#[cfg(target_os = "macos")]
#[test]
fn a_launchd_agent_that_misses_the_home_programs_searches_them_after_the_yes() {
    let machine = Machine::new();
    let next = a_running_vega();
    vega_that_is_set_up(&machine, &next);
    write(&machine.home().join("signed-in"), "");
    let kept = machine.dir.path().join("50% <kept> & here");
    let _manager = a_service_that_searches(&machine, &[&without_vega(&machine), &kept]);

    let first = First::on(&machine);
    let asks = first.until("ask");
    assert_eq!(offered(&asks), ["service"], "{asks}");
    assert!(asks.to_string().contains("vega and claude"), "{asks}");
    first.act("install");
    assert_eq!(first.until("open")["next"], next);
    let said = Command::new("/usr/bin/plutil")
        .args(["-extract", "EnvironmentVariables.PATH", "raw", "-o", "-"])
        .arg(launchd_agent(&machine))
        .output()
        .expect("plutil runs");
    let searched = String::from_utf8_lossy(&said.stdout).into_owned();
    let home = machine.home().join(".local/bin").display().to_string();
    let theirs_first = searched
        .find(&kept.display().to_string())
        .zip(searched.find(&home));
    assert!(
        theirs_first.is_some_and(|(kept, home)| kept < home),
        "{searched}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_service_that_misses_the_home_programs_searches_them_after_the_yes() {
    let machine = Machine::new();
    let next = a_running_vega();
    vega_that_is_set_up(&machine, &next);
    write(&machine.home().join("signed-in"), "");
    write(
        &machine.dir.path().join("bin/systemctl"),
        "#!/bin/sh\nexit 0\n",
    );
    let system = without_vega(&machine);
    let kept = machine.dir.path().join("50% \"kept\"");
    let _manager = a_service_that_searches(&machine, &[&system, &kept]);
    let units = machine.home().join(".config/systemd/user");
    let theirs = "[Service]\nExecStart=fleet up\nEnvironment=\"MINE=kept\"\n";
    fs::write(units.join("fleet-up.service"), theirs).expect("a unit written by hand");

    let first = First::on(&machine);
    let asks = first.until("ask");
    assert_eq!(offered(&asks), ["service"], "{asks}");
    assert!(asks.to_string().contains("vega and claude"), "{asks}");
    assert_eq!(machine.times("woke"), 0, "nothing starts that cannot run");
    first.act("install");
    assert_eq!(first.until("open")["next"], next);
    let unit = fs::read_to_string(units.join("fleet-up.service")).expect("their unit");
    assert_eq!(unit, theirs);
    let added = fs::read_to_string(units.join("fleet-up.service.d/zz-vega-path.conf"));
    let added = added.expect("the new drop-in");
    let home = machine.home().join(".local/bin").display().to_string();
    let theirs_first = added.find("50%%").zip(added.find(&home));
    assert!(
        theirs_first.is_some_and(|(kept, home)| kept < home),
        "{added}"
    );
    assert!(added.contains("50%% \\\"kept\\\""), "{added}");
}

#[test]
fn the_service_is_judged_by_what_vegas_own_session_searches() {
    let machine = Machine::new();
    vega_that_is_set_up(&machine, &a_running_vega());
    let _manager = a_service_that_searches(&machine, &[&without_vega(&machine)]);
    let profile = machine.home().join(".config/fleet/harnesses/vega.toml");
    let ours = fs::read_to_string(&profile).expect("VEGA's profile");
    let missed = || {
        let ran = machine.setup(&["--json"]);
        let parts = ran.events[0]["parts"].as_array().expect("the parts");
        let service = parts.iter().find(|part| part["part"] == "service");
        service.map(|part| part["detail"].to_string())
    };
    let both = missed().expect("the service");
    assert!(both.contains("vega and claude"), "{both}");

    let placed = ours.replace("program = \"vega\"", "program = \"/opt/vega\"");
    fs::write(&profile, placed).expect("a program by its place");
    let one = missed().expect("VEGA still needs claude");
    assert!(!one.contains("vega and"), "{one}");

    let own = format!("{ours}\n[launch.env]\nPATH = \"/opt\"\n");
    fs::write(&profile, own).expect("a PATH of its own");
    assert_eq!(missed(), None, "their PATH is theirs to mend");

    fs::write(&profile, ours).expect("the first profile");
    write(&machine.home().join("ended"), "");
    assert_eq!(missed(), None, "a manager that ended says nothing");
}

#[test]
fn a_vega_with_a_conversation_that_fleet_gave_up_on_is_never_removed_for_you() {
    let machine = Machine::new();
    vega_that_is_set_up(&machine, &a_running_vega());
    write(&machine.home().join("signed-in"), "");
    fs::write(machine.home().join("given-up"), "s-1").expect("its conversation");
    let first = First::on(&machine);
    let failed = first.until("failed");
    let why = failed["why"].as_str().expect("why");
    assert!(why.contains("VEGA removes nothing of it"), "{why}");
    assert!(why.contains("fleet delete task vega"), "{why}");
}

#[test]
fn a_new_vega_that_fleet_gave_up_on_is_named_with_what_to_press() {
    let machine = Machine::new();
    vega_that_is_set_up(&machine, &a_running_vega());
    write(&machine.home().join("signed-in"), "");
    write(&machine.home().join("given-up"), "");
    a_terminal(&machine);
    let first = First::on(&machine);
    let waits = first.until("person");
    assert_eq!(waits["part"]["part"], "vega", "{waits}");
    assert_eq!(waits["part"]["run"], "fleet delete task vega");
    assert_eq!(terminal(&first).status, 204);
    assert_eq!(offered(&first.until("ask")), ["vega"]);
}

#[test]
fn setup_says_that_vega_runs_only_once_it_answers() {
    let machine = Machine::new();
    write(&machine.home().join("signed-in"), "");
    let ran = machine.setup(&["--yes", "--task", "vega-next"]);
    assert_eq!(ran.code, Some(0), "{}", ran.said);
    assert!(ran.said.contains("does not run yet"), "{}", ran.said);
    let open = "`vega start --task vega-next`";
    assert!(ran.said.contains(open), "{}", ran.said);
    let address = machine
        .home()
        .join(".config/vega/tasks/vega-next/window-url");
    fs::write(address, a_running_vega()).expect("its address");
    let ran = machine.setup(&["--yes", "--task", "vega-next"]);
    assert!(ran.said.contains("VEGA runs"), "{}", ran.said);
    assert!(!ran.said.contains("does not run yet"), "{}", ran.said);
    assert!(ran.said.contains(open), "{}", ran.said);
}

#[test]
fn a_failure_is_named_and_trying_again_goes_on_where_it_stopped() {
    let machine = Machine::new();
    write(&machine.home().join("claude-is-down"), "");
    let first = First::on(&machine);
    first.until("ask");
    first.act("install");
    let failed = first.until("failed");
    assert_eq!(failed["part"]["part"], "agent", "{failed}");
    assert_eq!(failed["why"], "downloads.claude.ai did not answer");
    fs::remove_file(machine.home().join("claude-is-down")).expect("it is back");
    assert_eq!(first.act("install"), 204, "it can be pressed at once");
    assert_eq!(first.until("person")["part"]["part"], "sign-in");
}

#[test]
fn a_missing_system_package_is_shown_as_its_command_and_setup_goes_on_after_it() {
    let machine = Machine::without(&["tmux"]);
    let first = First::on(&machine);
    first.until("ask");
    first.act("install");
    let waits = first.until("person");
    assert_eq!(waits["part"]["part"], "system");
    let command = waits["part"]["command"].as_str().expect("a command");
    assert!(command.starts_with("sudo apt-get"), "{command}");
    assert_eq!(machine.times("claude-ran"), 0, "nothing starts before it");
    write(&machine.dir.path().join("bin/tmux"), "#!/bin/sh\nexit 0\n");
    soon("the rest of the setup", || {
        (first.until("person")["part"]["part"] == "sign-in").then_some(())
    });
}

fn vega_that_is_set_up(machine: &Machine, next: &str) {
    machine.setup(&["--yes", "--json"]);
    fleet_that_wakes(machine, next);
    let fleet = machine.home().join(".local/bin/fleet");
    fs::remove_file(&fleet).expect("the linked Fleet");
    symlink(machine.dir.path().join("fleet.sh"), &fleet).expect("the Fleet");
}

fn offered(setup: &Value) -> Vec<&str> {
    let parts = setup["parts"].as_array().expect("the parts");
    let by_vega = parts
        .iter()
        .filter(|part| part["state"] == "missing" && part["by"] == "vega");
    by_vega.filter_map(|part| part["part"].as_str()).collect()
}

#[test]
fn trying_again_after_a_vega_that_did_not_wake_asks_before_it_installs() {
    let machine = Machine::new();
    vega_that_is_set_up(&machine, &a_running_vega());
    write(&machine.home().join("no-wake"), "");
    fs::remove_file(machine.home().join(".local/bin/claude")).expect("claude is gone");
    let first = First::on(&machine);
    first.until("failed");
    assert_eq!(first.act("install"), 204);
    let asks = first.until("ask");
    assert_eq!(offered(&asks), ["agent"]);
    assert_eq!(machine.times("claude-ran"), 1, "nothing came back unasked");
}

#[test]
fn a_claude_without_node_is_offered_its_adapter_in_the_same_list() {
    let machine = Machine::new();
    fs::create_dir_all(machine.home().join(".local/bin")).expect("the folder");
    let installed = machine
        .command("bash")
        .arg(machine.dir.path().join("claude.sh"))
        .status()
        .expect("claude is installed");
    assert!(installed.success());
    let first = First::on(&machine);
    let asks = first.until("ask");
    let all = ["fleet", "tools", "store", "adapter", "forge", "vega"];
    assert_eq!(offered(&asks), all, "{asks}");
}

#[test]
fn a_yes_covers_only_the_parts_that_were_shown() {
    let machine = Machine::new();
    let ran = machine.setup(&["--yes", "--json", "--only", "agent"]);
    assert_eq!(ran.of("doing"), ["agent"], "{}", ran.said);
}

#[test]
fn a_second_window_takes_the_first_screen_over_when_the_first_one_closes() {
    let machine = Machine::new();
    let mut one = First::of_a_window(&machine);
    one.until("ask");
    let before = one.url();
    let mut two = First::of_a_window(&machine);
    thread::sleep(Duration::from_millis(600));
    assert_eq!(two.child.try_wait().expect("it is followed"), None);
    assert_eq!(two.url(), before, "one first screen at a time");
    drop(one.child.stdin.take());
    soon("the first one's end", || {
        one.child.try_wait().expect("followed")
    });
    two.until("ask");
    assert_ne!(two.url(), before);
}

#[test]
fn a_second_window_that_closes_while_it_waits_leaves_nothing_behind() {
    let machine = Machine::new();
    let one = First::of_a_window(&machine);
    one.until("ask");
    let mut two = First::of_a_window(&machine);
    thread::sleep(Duration::from_millis(600));
    drop(two.child.stdin.take());
    soon("its end", || two.child.try_wait().expect("followed"));
    assert_eq!(one.state()["step"], "ask");
}

#[test]
fn a_first_screen_waits_for_the_one_that_is_starting_and_says_so() {
    let machine = Machine::new();
    let home = machine.home().join(".config/vega");
    fs::create_dir_all(&home).expect("the folder");
    let turn = fs::File::create(home.join("first.lock")).expect("the lock");
    turn.lock().expect("another first screen is starting");
    let first = First::on(&machine);
    soon("why it waits", || {
        let said = fs::read_to_string(machine.home().join("err")).ok()?;
        said.contains("another vega start").then_some(())
    });
    thread::sleep(Duration::from_secs(1));
    assert!(!home.join("window-url").exists(), "one at a time");
    turn.unlock().expect("its end");
    first.until("ask");
}

#[test]
fn a_part_that_becomes_vegas_after_the_yes_is_asked_for() {
    let machine = Machine::new();
    let fleet = machine.home().join(".local/bin/fleet");
    fs::create_dir_all(machine.home().join(".local/bin")).expect("the folder");
    write(&fleet, "#!/bin/sh\necho fleet 3.44.2\n");
    let first = First::on(&machine);
    assert_eq!(offered(&first.until("ask")), ["agent", "tools", "adapter"]);
    first.act("install");
    assert_eq!(first.until("person")["part"]["part"], "fleet");
    fs::remove_file(&fleet).expect("the old Fleet");
    symlink(fleet_bin(), &fleet).expect("the new Fleet");
    let asks = first.until("ask");
    let offers = offered(&asks);
    assert!(
        offers.contains(&"store") && offers.contains(&"vega"),
        "{asks}"
    );
    assert!(!machine.home().join(".config/fleet/config.toml").exists());
}

#[test]
fn fleet_is_kept_running_where_no_service_does() {
    let machine = Machine::new();
    let next = a_running_vega();
    vega_that_is_set_up(&machine, &next);
    write(&machine.home().join("no-service"), "");
    let first = First::on(&machine);
    assert_eq!(first.until("open")["next"], next);
    let woke = fs::read_to_string(machine.home().join("woke")).expect("Fleet was asked");
    assert!(woke.contains("up\n"), "{woke}");
}

#[test]
fn a_window_closed_during_an_install_lets_that_part_end_and_starts_no_other() {
    let machine = Machine::new();
    let slow =
        "#!/bin/bash\necho began >>\"$HOME/began\"\nsleep 1\necho ran >>\"$HOME/claude-ran\"\n";
    write(&machine.dir.path().join("claude.sh"), slow);
    let mut first = First::of_a_window(&machine);
    first.until("ask");
    first.act("install");
    soon("the install", || {
        (machine.times("began") == 1).then_some(())
    });
    drop(first.child.stdin.take());
    soon("its end", || {
        first.child.try_wait().expect("it is followed")
    });
    soon("the end of that part", || {
        (machine.times("claude-ran") == 1).then_some(())
    });
    thread::sleep(Duration::from_secs(1));
    assert_eq!(machine.times("thurstack-ran"), 0);
}

fn texts_under(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).expect("the folder").flatten() {
        let path = entry.path();
        if path.is_symlink() {
            continue;
        }
        if path.is_dir() {
            found.extend(texts_under(&path));
        } else {
            let raw = fs::read(&path).expect("the file");
            found.push((path, String::from_utf8_lossy(&raw).into_owned()));
        }
    }
    found
}

#[test]
fn the_button_starts_claudes_own_sign_in_and_nothing_it_prints_is_kept() {
    let machine = Machine::new();
    let next = a_running_vega();
    fleet_that_wakes(&machine, &next);
    let first = First::on(&machine);
    first.until("ask");
    assert_eq!(
        first.act("signin"),
        409,
        "there is nothing to sign in to yet"
    );
    first.act("install");
    assert_eq!(first.until("person")["signing"], "no");
    assert_eq!(first.act("signin"), 204);
    soon("Claude's own sign-in", || {
        (machine.times("login-ran") == 1).then_some(())
    });
    let waits = page(&first.url(), "GET", "state", "").expect("it answers");
    assert!(
        waits.body.contains("\"signing\":\"browser\""),
        "{}",
        waits.body
    );
    assert!(!waits.body.contains("MARKED"), "{}", waits.body);
    write(&machine.home().join("browser-is-done"), "");
    let opened = first.until("open");
    assert!(!opened.to_string().contains("MARKED"));
    let ran = fs::read_to_string(machine.home().join("login-ran")).expect("it ran");
    assert_eq!(ran, "auth login\n");
    for (path, text) in texts_under(machine.dir.path()) {
        let is_the_stand_in = path.ends_with(".local/bin/claude") || path.ends_with("claude.sh");
        assert!(is_the_stand_in || !text.contains("MARKED"), "{path:?}");
    }
}

#[test]
fn pressing_again_starts_one_new_sign_in_and_the_end_leaves_none_behind() {
    let machine = Machine::new();
    let mut first = First::of_a_window(&machine);
    first.until("ask");
    first.act("install");
    first.until("person");
    for times in 1..=2 {
        assert_eq!(first.act("signin"), 204);
        soon("a sign-in", || {
            (machine.times("login-ran") == times).then_some(())
        });
    }
    let at_work = || {
        let home = machine
            .home()
            .join(".local/bin/claude")
            .display()
            .to_string();
        let listed = Command::new("ps")
            .args(["-Awwo", "args="])
            .output()
            .expect("the processes");
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter(|line| line.contains(&home) && line.contains("login"))
            .count()
    };
    soon("one sign-in alone", || (at_work() == 1).then_some(()));
    drop(first.child.stdin.take());
    soon("its end", || {
        first.child.try_wait().expect("it is followed")
    });
    assert_eq!(at_work(), 0);
}

const RUNS_IT: &str = if cfg!(target_os = "macos") {
    "#!/bin/sh\n[ \"$1 $2\" = '-a Terminal' ] || exit 1\necho | \"$3\" >\"$HOME/terminal-said\" 2>&1\n"
} else {
    "#!/bin/sh\nshift\necho | \"$@\" >\"$HOME/terminal-said\" 2>&1\n"
};

fn a_terminal(machine: &Machine) {
    write(&machine.dir.path().join("bin").join(TERMINAL), RUNS_IT);
}

fn terminal(first: &First) -> Reply {
    page(&first.url(), "POST", "act", r#"{"op":"terminal"}"#).expect("an answer")
}

#[test]
fn a_command_for_the_person_runs_in_their_terminal_after_it_is_shown() {
    let machine = Machine::without(&["tmux"]);
    a_terminal(&machine);
    let tmux = real("tmux").display().to_string();
    let bin = machine.dir.path().join("bin/tmux").display().to_string();
    write(
        &machine.dir.path().join("bin/sudo"),
        &format!("#!/bin/sh\necho \"$*\" >>\"$HOME/sudo-ran\"\nln -sfn {tmux} {bin}\n"),
    );
    let first = First::on(&machine);
    first.until("ask");
    assert_eq!(first.act("terminal"), 409, "nothing is the person's yet");
    first.act("install");
    let waits = first.until("person");
    let command = waits["part"]["run"].as_str().expect("a command").to_owned();
    assert_eq!(machine.times("sudo-ran"), 0, "only the person starts it");
    assert_eq!(terminal(&first).status, 204);
    let said = fs::read_to_string(machine.home().join("terminal-said")).expect("it ran");
    assert!(said.starts_with(&format!("$ {command}\n")), "{said}");
    let ran = fs::read_to_string(machine.home().join("sudo-ran")).expect("sudo ran");
    assert!(
        command.contains(ran.lines().next().expect("a line")),
        "{ran}"
    );
    let next = soon("the sign-in", || {
        let state = first.state();
        (state["part"]["part"] == "sign-in").then_some(state)
    });
    assert_eq!(next["signing"], "no", "the sign-in has not begun");
}

#[test]
fn the_sign_in_runs_in_a_terminal_when_it_shows_a_code() {
    let machine = Machine::new();
    a_terminal(&machine);
    let next = a_running_vega();
    fleet_that_wakes(&machine, &next);
    let first = First::on(&machine);
    first.until("ask");
    first.act("install");
    first.until("person");
    write(&machine.home().join("browser-is-done"), "");
    assert_eq!(terminal(&first).status, 204);
    assert_eq!(first.until("open")["next"], next);
    assert_eq!(machine.times("login-ran"), 1);
}

#[test]
fn without_a_terminal_the_person_copies_the_command_and_the_browser_goes_on() {
    let machine = Machine::new();
    let first = First::on(&machine);
    first.until("ask");
    first.act("install");
    first.until("person");
    assert_eq!(first.act("signin"), 204);
    let reply = terminal(&first);
    assert_eq!(reply.status, 409);
    assert!(reply.body.contains("copy"), "{}", reply.body);
    write(
        &machine.dir.path().join("bin").join(TERMINAL),
        "#!/bin/sh\nexit 1\n",
    );
    let reply = terminal(&first);
    assert_eq!(reply.status, 409, "a terminal that fails is none");
    assert_eq!(first.state()["signing"], "browser");
}

#[test]
fn words_that_are_no_command_never_run_in_a_terminal() {
    let machine = Machine::without(&["tmux"]);
    a_terminal(&machine);
    fs::remove_file(machine.dir.path().join("bin/apt-get")).expect("no package manager");
    let first = First::on(&machine);
    first.until("ask");
    first.act("install");
    let waits = first.until("person");
    assert_eq!(waits["part"]["run"], "");
    assert_eq!(terminal(&first).status, 409);
    assert!(!machine.home().join("terminal-said").exists());
}
