#![cfg(target_os = "linux")]

mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use sha2::{Digest, Sha256};

const SYSTEM: [&str; 34] = [
    "sh",
    "bash",
    "env",
    "curl",
    "sha256sum",
    "git",
    "tmux",
    "jq",
    "cat",
    "grep",
    "sed",
    "mkdir",
    "cp",
    "mv",
    "rm",
    "ln",
    "chmod",
    "uname",
    "mktemp",
    "dirname",
    "basename",
    "tr",
    "cut",
    "head",
    "touch",
    "ls",
    "id",
    "awk",
    "readlink",
    "cmp",
    "test",
    "printf",
    "sort",
    "tail",
];

const THURSTACK: &str = r#"#!/bin/sh
set -eu
echo "$*" >>"$HOME/thurstack-ran"
bin=$HOME/.local/bin
mkdir -p "$bin"
for skill in thurstack fleet-worker; do
	for folder in .agents .claude; do
		mkdir -p "$HOME/$folder/skills/$skill"
		echo "$skill" >"$HOME/$folder/skills/$skill/SKILL.md"
	done
done
ln -sfn "$TEST_FLEET" "$bin/fleet"
cat >"$bin/node" <<'NODE'
#!/bin/sh
case $1 in *.js) echo 0.120.1 ;; *) echo v24.24.0 ;; esac
NODE
cat >"$bin/npm" <<'NPM'
#!/bin/sh
echo "$*" >>"$HOME/npm-ran"
folder=node_modules/@agentclientprotocol/claude-agent-acp/dist
[ "$1" = ci ] && [ -f package-lock.json ] && mkdir -p "$folder" && echo "" >"$folder/index.js"
NPM
chmod +x "$bin/node" "$bin/npm"
echo "installed  everything"
"#;

const CLAUDE: &str = r#"#!/bin/bash
echo ran >>"$HOME/claude-ran"
if [ -f "$HOME/claude-is-down" ]; then
	echo "downloads.claude.ai did not answer" >&2
	exit 1
fi
mkdir -p "$HOME/.local/bin"
cat >"$HOME/.local/bin/claude" <<'AGENT'
#!/bin/sh
case $* in
--version) echo "2.1.358 (Claude Code)" ;;
"auth status") [ -f "$HOME/signed-in" ] ;;
esac
AGENT
chmod +x "$HOME/.local/bin/claude"
"#;

struct Machine {
    dir: tempfile::TempDir,
    sha256: String,
}

struct Ran {
    code: Option<i32>,
    events: Vec<Value>,
    said: String,
}

fn real(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("a PATH");
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
        .unwrap_or_else(|| panic!("this test needs {name}"))
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).expect("the file is written");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("it can run");
}

impl Machine {
    fn without(missing: &[&str]) -> Self {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).expect("the folder");
        fs::create_dir_all(dir.path().join("home")).expect("the home");
        for name in SYSTEM.iter().filter(|name| !missing.contains(name)) {
            symlink(real(name), bin.join(name)).expect("the program is linked");
        }
        write(&bin.join("apt-get"), "#!/bin/sh\nexit 1\n");
        symlink(env!("CARGO_BIN_EXE_vega"), bin.join("vega")).expect("vega is linked");
        write(&dir.path().join("thurstack.sh"), THURSTACK);
        write(&dir.path().join("claude.sh"), CLAUDE);
        let sha256 = Sha256::digest(THURSTACK)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self { dir, sha256 }
    }

    fn new() -> Self {
        Self::without(&[])
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn url(&self, file: &str) -> String {
        format!("file://{}", self.dir.path().join(file).display())
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", self.dir.path().join("bin"))
            .env("TEST_FLEET", support::fleet_bin())
            .env("TEST_THURSTACK_URL", self.url("thurstack.sh"))
            .env("TEST_THURSTACK_SHA256", &self.sha256)
            .env("TEST_CLAUDE_URL", self.url("claude.sh"))
            .env(
                "TEST_INSTALLER",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../install.sh"),
            )
            .current_dir(self.home());
        command
    }

    fn setup(&self, flags: &[&str]) -> Ran {
        let out = self
            .command(env!("CARGO_BIN_EXE_vega-test-setup"))
            .arg("setup")
            .args(flags)
            .output()
            .expect("setup runs");
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let events = said
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        Ran {
            code: out.status.code(),
            events,
            said: said + &String::from_utf8_lossy(&out.stderr),
        }
    }

    fn times(&self, file: &str) -> usize {
        fs::read_to_string(self.home().join(file)).map_or(0, |ran| ran.lines().count())
    }

    fn vega_task(&self) -> Option<Value> {
        let fleet = support::fleet_bin();
        let out = self
            .command(&fleet.to_string_lossy())
            .args(["get", "task", "vega"])
            .output()
            .expect("fleet runs");
        serde_json::from_slice(&out.stdout).ok()
    }
}

impl Ran {
    fn of(&self, event: &str) -> Vec<&str> {
        self.events
            .iter()
            .filter(|said| said["event"] == event)
            .filter_map(|said| said["part"].as_str())
            .collect()
    }

    fn part(&self, name: &str) -> &Value {
        let last = self.events.last().expect("setup ends with the parts");
        assert_eq!(last["event"], "parts", "{}", self.said);
        last["parts"]
            .as_array()
            .and_then(|parts| parts.iter().find(|part| part["part"] == name))
            .unwrap_or_else(|| panic!("no part {name}: {}", self.said))
    }
}

#[test]
fn one_yes_brings_a_bare_machine_to_a_vega_that_only_misses_the_sign_in() {
    let machine = Machine::new();
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.of("failed"), Vec::<&str>::new(), "{}", ran.said);
    assert_eq!(ran.of("doing"), ran.of("done"), "{}", ran.said);
    for part in [
        "system", "agent", "fleet", "tools", "store", "adapter", "vega",
    ] {
        assert_eq!(ran.part(part)["state"], "ok", "{part}: {}", ran.said);
    }
    assert_eq!(ran.part("sign-in")["state"], "missing");
    assert_eq!(ran.part("sign-in")["by"], "you");
    assert_eq!(ran.code, Some(2), "{}", ran.said);

    let task = machine.vega_task().expect("the Task vega is there");
    assert_eq!(task["spec"]["harness"], "vega");
    assert_eq!(task["spec"]["keepAlive"], true);
    assert_eq!(task["spec"]["env"]["VEGA_WORKER_HARNESS"], "claude");

    fs::write(machine.home().join("signed-in"), "").expect("the sign-in");
    let again = machine.setup(&["--yes", "--json"]);
    assert_eq!(again.code, Some(0), "{}", again.said);
    assert_eq!(again.of("doing"), Vec::<&str>::new());
    assert_eq!(machine.times("thurstack-ran"), 1);
    assert_eq!(machine.times("claude-ran"), 1);
    assert_eq!(machine.times("npm-ran"), 1);
}

#[test]
fn after_a_failure_it_goes_on_where_it_stopped() {
    let machine = Machine::new();
    assert_eq!(machine.setup(&["--yes", "--json"]).code, Some(2));
    fs::remove_file(machine.home().join(".local/bin/claude")).expect("claude is gone");
    fs::write(machine.home().join("claude-is-down"), "").expect("no answer");

    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.of("failed"), ["agent"], "{}", ran.said);
    let why = &ran
        .events
        .iter()
        .find(|e| e["event"] == "failed")
        .expect("a failure")["why"];
    assert_eq!(why, "downloads.claude.ai did not answer");

    fs::remove_file(machine.home().join("claude-is-down")).expect("it answers");
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.of("done"), ["agent"], "{}", ran.said);
    assert_eq!(
        machine.times("thurstack-ran"),
        1,
        "it repeated what was done"
    );
}

#[test]
fn a_script_that_is_not_the_one_vega_was_released_with_never_runs() {
    let machine = Machine::new();
    let path = machine.dir.path().join("thurstack.sh");
    write(&path, &format!("{THURSTACK}\ntouch \"$HOME/tampered\"\n"));
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.of("failed"), ["fleet"], "{}", ran.said);
    assert!(ran.said.contains("is not the file"), "{}", ran.said);
    assert_eq!(machine.times("thurstack-ran"), 0);
    assert!(machine.vega_task().is_none());
}

#[test]
fn a_missing_system_package_shows_its_exact_command_and_nothing_runs() {
    let machine = Machine::without(&["git", "tmux"]);
    let ran = machine.setup(&["--yes", "--json"]);
    let system = ran.part("system");
    assert_eq!(system["state"], "missing", "{}", ran.said);
    assert_eq!(system["by"], "you");
    assert_eq!(system["command"], "sudo apt-get install -y git tmux");
    assert_eq!(ran.of("doing"), Vec::<&str>::new(), "{}", ran.said);
    assert_eq!(machine.times("thurstack-ran"), 0);
}

#[test]
fn the_list_alone_changes_nothing() {
    let machine = Machine::new();
    let ran = machine.setup(&["--json"]);
    assert_eq!(ran.events.len(), 1, "{}", ran.said);
    assert_eq!(ran.part("agent")["by"], "vega");
    assert_eq!(ran.part("agent")["state"], "missing");
    assert_eq!(ran.part("system")["state"], "ok");
    assert_eq!(ran.part("forge")["needed"], false);
    assert!(!machine.home().join(".local").exists());
}

#[test]
fn a_thurstack_that_is_there_keeps_its_version() {
    let machine = Machine::new();
    let checkout = machine.home().join(".local/share/thurstack/checkout/.git");
    fs::create_dir_all(checkout).expect("a checkout");
    machine.setup(&["--yes", "--json"]);
    let ran = fs::read_to_string(machine.home().join("thurstack-ran")).expect("it ran");
    assert_eq!(ran, "--yes --no-vega\n");
}
