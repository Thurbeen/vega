#![cfg(target_os = "linux")]

#[path = "support/machine.rs"]
mod machine;
mod support;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::symlink;
use std::process::{Child, Stdio};
use std::thread;
use std::time::Duration;

use machine::{Machine, write};
use serde_json::{Value, json};
use support::{fleet_bin, page, soon};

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

fn fleet_that_wakes(machine: &Machine, next: &str) {
    let home = machine.home();
    let fleet = machine.dir.path().join("fleet.sh");
    write(
        &fleet,
        &format!(
            "#!/bin/sh\ncase \" $* \" in\n*\" service start \"*) [ -f {home}/no-service ] && exit 3; echo service >>{home}/woke; exit 0 ;;\n*\" up \"*) echo up >>{home}/woke; exit 0 ;;\n*\" version --json \"*) [ -f {home}/woke ] && echo '{{\"manager\":{{\"held\":true}}}}' && exit 0 ;;\n*\" attach vega --wake \"*) [ -f {home}/no-wake ] && exit 3; echo attach >>{home}/woke; echo {next} >{home}/.config/vega/window-url; exit 0 ;;\nesac\nexec {real} \"$@\"\n",
            home = home.display(),
            real = fleet_bin().to_string_lossy(),
        ),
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
    first.act("install");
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
