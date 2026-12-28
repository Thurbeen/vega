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
	folders=.agents
	if [ -x "$bin/claude" ]; then folders=".agents .claude"; fi
	for folder in $folders; do
		mkdir -p "$HOME/$folder/skills/$skill"
		echo "$skill" >"$HOME/$folder/skills/$skill/SKILL.md"
	done
done
command -v fleet >/dev/null || ln -sfn "$TEST_FLEET" "$bin/fleet"
if [ -f "$HOME/gh-is-down" ]; then
	echo "failed     gh: could not look up its latest release"
	echo "setup: some steps failed" >&2
	exit 1
fi
printf '#!/bin/sh\nexit 1\n' >"$bin/gh"
chmod +x "$bin/gh"
if [ -f "$HOME/.config/fleet/config.toml" ]; then
	echo "failed     Fleet config left as it was; answer yes, or run setup again with --edit-config"
	trap 'echo "setup: some steps failed; fix them and run setup again" >&2; exit 1' EXIT
fi
if [ -f "$HOME/no-libatomic" ]; then
	fleet init >/dev/null
	echo "failed     : run 'sudo apt-get install -y -qq libatomic1', or run setup again with --sudo"
	trap 'echo "setup: some steps failed; fix them and run setup again" >&2; exit 1' EXIT
fi
case $(command -v node >/dev/null && node --version) in v24*) exit 0 ;; esac
if [ -f "$HOME/node-is-broken" ]; then
	printf '#!/bin/sh\nexit 127\n' >"$bin/node"
	chmod +x "$bin/node"
	exit 0
fi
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
    assert_eq!(
        system["command"],
        "sudo apt-get update && sudo apt-get install -y git tmux"
    );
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

fn tools_of_a_person(machine: &Machine, tools: &[(&str, &str)]) {
    let bin = machine.home().join(".local/bin");
    fs::create_dir_all(&bin).expect("the folder");
    for (name, body) in tools {
        write(&bin.join(name), &format!("#!/bin/sh\n{body}\n"));
    }
}

#[test]
fn a_person_with_codex_alone_gets_the_claude_code_that_vega_talks_through() {
    let machine = Machine::new();
    tools_of_a_person(&machine, &[("codex", "exit 0")]);
    let answers = machine.home().join(".config/thurstack");
    fs::create_dir_all(&answers).expect("the folder");
    fs::write(
        answers.join("setup.toml"),
        "agents = [\"codex\"]\nforges = [\"github\"]\nservice = true\n",
    )
    .expect("the answers");
    let listed = machine.setup(&["--json"]);
    let agent = listed.part("agent")["detail"].to_string();
    assert!(agent.contains("codex is here"), "{agent}");
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.of("failed"), Vec::<&str>::new(), "{}", ran.said);
    assert_eq!(ran.part("vega")["state"], "ok", "{}", ran.said);
    let flags = fs::read_to_string(machine.home().join("thurstack-ran")).expect("it ran");
    assert!(flags.contains("--agents codex,claude-code"), "{flags}");
    assert!(!flags.contains("--no-service"), "{flags}");
}

#[test]
fn node_without_npm_asks_for_npm_and_does_not_run_in_circles() {
    let machine = Machine::new();
    tools_of_a_person(&machine, &[("node", "echo v24.24.0")]);
    let ran = machine.setup(&["--yes", "--json"]);
    let system = ran.part("system");
    assert_eq!(system["by"], "you", "{}", ran.said);
    assert_eq!(
        system["command"],
        "sudo apt-get update && sudo apt-get install -y npm"
    );
    assert_eq!(ran.of("doing"), Vec::<&str>::new());
}

#[test]
fn a_fleet_that_is_too_old_is_the_persons_to_update() {
    let machine = Machine::new();
    tools_of_a_person(&machine, &[("fleet", "echo fleet 3.44.2")]);
    let ran = machine.setup(&["--yes", "--json"]);
    let fleet = ran.part("fleet");
    assert_eq!(fleet["state"], "missing", "{}", ran.said);
    assert_eq!(fleet["by"], "you");
    assert!(ran.said.contains("3.45.0"), "{}", ran.said);
    assert!(!ran.said.contains("run: VEGA's installer"), "{}", ran.said);
    assert_eq!(machine.times("thurstack-ran"), 0);
}

#[test]
fn a_fleet_from_a_later_major_version_is_not_vegas_to_replace() {
    let machine = Machine::new();
    tools_of_a_person(&machine, &[("fleet", "echo fleet 4.0.0")]);
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.part("fleet")["state"], "missing", "{}", ran.said);
    assert_eq!(ran.part("fleet")["by"], "you");
    assert_eq!(machine.times("thurstack-ran"), 0);
}

#[test]
fn a_shell_that_misses_the_home_programs_is_told_how_to_find_them() {
    let machine = Machine::new();
    fs::write(machine.home().join("signed-in"), "").expect("the sign-in");
    let ran = machine.setup(&["--yes"]);
    let line = "export PATH=\"$HOME/.local/bin:$PATH\"";
    assert!(ran.said.contains(line), "{}", ran.said);
    assert!(ran.said.contains("window-url"), "{}", ran.said);
    assert!(ran.said.contains("Fleet is not running"), "{}", ran.said);
}

#[test]
fn a_shell_is_told_nothing_about_a_home_folder_without_programs() {
    let machine = Machine::without(&["tmux"]);
    let ran = machine.setup(&["--yes"]);
    assert!(ran.said.contains("tmux"), "{}", ran.said);
    assert!(!ran.said.contains("export PATH="), "{}", ran.said);
}

#[test]
fn the_installer_a_person_runs_is_named_with_the_task_asked_for() {
    let machine = Machine::new();
    machine.setup(&["--yes", "--json"]);
    let out = machine
        .command(env!("CARGO_BIN_EXE_vega-test-setup"))
        .env("TEST_INSTALLER", "")
        .args(["setup", "--json", "--task", "vega-next"])
        .output()
        .expect("setup runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let asked = "./install.sh --harness vega --name vega-next";
    assert!(said.contains(asked), "{said}");
}

#[test]
fn a_fleet_that_is_there_gets_no_service_unasked() {
    let machine = Machine::new();
    let bin = machine.home().join(".local/bin");
    fs::create_dir_all(&bin).expect("the folder");
    symlink(support::fleet_bin(), bin.join("fleet")).expect("fleet is linked");
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.part("vega")["state"], "ok", "{}", ran.said);
    let flags = fs::read_to_string(machine.home().join("thurstack-ran")).expect("it ran");
    assert!(flags.contains("--no-service"), "{flags}");
}

#[test]
fn what_an_installer_could_not_do_is_said_even_when_vega_can_go_on() {
    let machine = Machine::new();
    tools_of_a_person(
        &machine,
        &[
            (
                "node",
                "case $1 in *.js) echo 0.120.1 ;; *) echo v24.24.0 ;; esac",
            ),
            (
                "npm",
                "mkdir -p node_modules/@agentclientprotocol/claude-agent-acp/dist; touch node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js",
            ),
        ],
    );
    fs::write(machine.home().join("gh-is-down"), "").expect("no answer");
    let ran = machine.setup(&["--yes", "--json"]);
    let done = ran
        .events
        .iter()
        .find(|said| said["event"] == "done" && said["part"] == "fleet")
        .unwrap_or_else(|| panic!("{}", ran.said));
    assert_eq!(done["but"], "gh: could not look up its latest release");
    assert_eq!(ran.part("vega")["state"], "ok", "{}", ran.said);
}

#[test]
fn a_stranger_named_install_sh_beside_the_program_never_runs() {
    let machine = Machine::new();
    let stranger = machine.dir.path().join("install.sh");
    write(&stranger, "#!/bin/sh\ntouch \"$HOME/stranger-ran\"\n");
    let out = machine
        .command(env!("CARGO_BIN_EXE_vega-test-setup"))
        .env("TEST_INSTALLER", &stranger)
        .args(["setup", "--yes"])
        .output()
        .expect("setup runs");
    assert!(!machine.home().join("stranger-ran").exists());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("release archive"), "{said}");
}

#[test]
fn a_failed_installer_is_quoted_whole() {
    let machine = Machine::new();
    fs::remove_file(machine.dir.path().join("bin/vega")).expect("no vega");
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.of("failed"), ["vega"], "{}", ran.said);
    let why = &ran
        .events
        .iter()
        .find(|e| e["event"] == "failed")
        .expect("a failure")["why"];
    assert!(
        why.as_str()
            .is_some_and(|why| why.contains("vega is not on PATH")),
        "{why}"
    );
}

#[test]
fn the_locked_adapter_is_the_one_vega_was_tested_with() {
    let adapter = vega::core::CLAUDE;
    let locked: Value = serde_json::from_str(adapter.locked).expect("the lock file");
    let package = format!("node_modules/{}", adapter.package);
    assert_eq!(
        locked["packages"][&package]["version"],
        adapter.tested.to_string()
    );
}

#[test]
fn a_library_the_chosen_node_does_not_need_is_not_asked_for() {
    let machine = Machine::new();
    fs::write(machine.home().join("no-libatomic"), "").expect("no library");
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.part("vega")["state"], "ok", "{}", ran.said);
    assert!(!ran.said.contains("libatomic"), "{}", ran.said);
}

#[test]
fn a_library_is_named_when_node_does_not_run() {
    let machine = Machine::new();
    fs::write(machine.home().join("no-libatomic"), "").expect("no library");
    fs::write(machine.home().join("node-is-broken"), "").expect("a broken node");
    let ran = machine.setup(&["--yes", "--json"]);
    assert_eq!(ran.part("tools")["state"], "missing", "{}", ran.said);
    assert!(ran.said.contains("libatomic1"), "{}", ran.said);
}

#[test]
fn an_older_node_first_on_the_path_is_the_persons_to_move() {
    let machine = Machine::new();
    let bin = machine.dir.path().join("bin");
    write(&bin.join("node"), "#!/bin/sh\necho v20.1.0\n");
    let path = format!(
        "{}:{}",
        bin.display(),
        machine.home().join(".local/bin").display()
    );
    let setup = || {
        let out = machine
            .command(env!("CARGO_BIN_EXE_vega-test-setup"))
            .env("PATH", &path)
            .args(["setup", "--yes"])
            .output()
            .expect("setup runs");
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
    };
    fs::write(machine.home().join("no-libatomic"), "").expect("no library");
    let said = setup();
    assert!(!said.contains("libatomic"), "{said}");
    assert!(said.contains("export PATH="), "{said}");
    assert!(!said.contains("it ran, and the part"), "{said}");
    setup();
    assert_eq!(machine.times("thurstack-ran"), 1);
}

#[test]
fn a_fleet_config_of_yours_is_left_alone_and_what_it_misses_stays_listed() {
    let machine = Machine::new();
    let fleet = support::fleet_bin();
    let made = machine
        .command(&fleet.to_string_lossy())
        .arg("init")
        .output()
        .expect("fleet runs");
    assert!(made.status.success());
    let config = machine.home().join(".config/fleet/config.toml");
    let before = fs::read_to_string(&config).expect("the config");
    let listed = machine.setup(&["--json"]);
    let told = listed.part("vega")["detail"].to_string();
    assert!(told.contains("[forge.hosts]"), "{told}");
    let command = |ran: &Ran| ran.part("plugin")["command"].to_string();
    for _ in 0..2 {
        let ran = machine.setup(&["--yes", "--json"]);
        let plugin = ran.part("plugin");
        assert_eq!(plugin["state"], "missing", "{}", ran.said);
        assert_eq!(plugin["needed"], false);
        let partly = ran.events.iter().find(|event| !event["but"].is_null());
        assert_eq!(partly, None, "{}", ran.said);
        assert_eq!(ran.part("vega")["state"], "ok", "{}", ran.said);
        assert!(command(&ran).contains("npx skills add"), "{plugin}");
    }
    let after = fs::read_to_string(&config).expect("the config");
    let added = after
        .strip_prefix(&before)
        .expect("what was there stays as it was");
    assert_eq!(
        added,
        "\n[forge.hosts]\n\"github.com\" = { kind = \"github\", cli = \"gh\" }\n"
    );
    for script in [
        ".agents/skills/setup/scripts/setup.sh",
        ".local/share/thurstack/checkout/skills/setup/scripts/setup.sh",
    ] {
        let script = machine.home().join(script);
        fs::create_dir_all(script.parent().expect("a folder")).expect("the folder");
        write(&script, "#!/bin/sh\n");
        let ran = machine.setup(&["--json"]);
        assert!(
            command(&ran).contains(&script.display().to_string()),
            "{}",
            command(&ran)
        );
    }
    let text = fs::read_to_string(&config).expect("the config");
    fs::write(
        &config,
        text + "\n[plugins.thurstack] # mine\nprogram = \"/bin/node\"\ncwd = \"/\"\n",
    )
    .expect("the entry");
    let ran = machine.setup(&["--json"]);
    assert_eq!(ran.part("plugin")["state"], "ok", "{}", ran.said);
}
