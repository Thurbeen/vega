#![allow(dead_code)]

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::support::fleet_bin;

const SYSTEM: [&str; 35] = [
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
    "sleep",
];

pub const THURSTACK: &str = r#"#!/bin/sh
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
"auth login")
	echo "$*" >>"$HOME/login-ran"
	echo "Paste this code: MARKED-FAKE-CODE"
	echo "https://claude.example/?code=MARKED-FAKE-CODE" >&2
	while [ -d "$HOME" ] && [ ! -f "$HOME/browser-is-done" ]; do sleep 0.1; done
	touch "$HOME/signed-in"
	;;
esac
AGENT
chmod +x "$HOME/.local/bin/claude"
"#;

pub struct Machine {
    pub dir: tempfile::TempDir,
    sha256: String,
}

pub struct Ran {
    pub code: Option<i32>,
    pub events: Vec<Value>,
    pub said: String,
}

pub fn real(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("a PATH");
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
        .unwrap_or_else(|| panic!("this test needs {name}"))
}

pub fn write(path: &Path, text: &str) {
    fs::write(path, text).expect("the file is written");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("it can run");
}

fn events(said: &str) -> Vec<Value> {
    said.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

impl Machine {
    pub fn without(missing: &[&str]) -> Self {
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

    pub fn new() -> Self {
        Self::without(&[])
    }

    pub fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    pub fn url(&self, file: &str) -> String {
        format!("file://{}", self.dir.path().join(file).display())
    }

    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", self.dir.path().join("bin"))
            .env("TEST_FLEET", fleet_bin())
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

    pub fn setup(&self, flags: &[&str]) -> Ran {
        let out = self
            .command(env!("CARGO_BIN_EXE_vega-test-setup"))
            .arg("setup")
            .args(flags)
            .output()
            .expect("setup runs");
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        Ran {
            code: out.status.code(),
            events: events(&said),
            said: said + &String::from_utf8_lossy(&out.stderr),
        }
    }

    pub fn setup_that_once_doing(&self, flags: &[&str], meanwhile: impl FnOnce()) -> Ran {
        let mut setup = self
            .command(env!("CARGO_BIN_EXE_vega-test-setup"))
            .arg("setup")
            .args(flags)
            .stdout(Stdio::piped())
            .spawn()
            .expect("setup starts");
        let mut out = BufReader::new(setup.stdout.take().expect("its words"));
        let mut said = String::new();
        while !said.contains(r#""event":"doing""#) {
            let read = out.read_line(&mut said).expect("a line");
            assert_ne!(read, 0, "setup did nothing: {said}");
        }
        meanwhile();
        out.read_to_string(&mut said).expect("the rest");
        Ran {
            code: setup.wait().expect("setup ends").code(),
            events: events(&said),
            said,
        }
    }

    pub fn times(&self, file: &str) -> usize {
        fs::read_to_string(self.home().join(file)).map_or(0, |ran| ran.lines().count())
    }

    pub fn vega_task(&self) -> Option<Value> {
        let fleet = fleet_bin();
        let out = self
            .command(&fleet.to_string_lossy())
            .args(["get", "task", "vega"])
            .output()
            .expect("fleet runs");
        serde_json::from_slice(&out.stdout).ok()
    }
}

impl Ran {
    pub fn of(&self, event: &str) -> Vec<&str> {
        self.events
            .iter()
            .filter(|said| said["event"] == event)
            .filter_map(|said| said["part"].as_str())
            .collect()
    }

    pub fn part(&self, name: &str) -> &Value {
        let last = self.events.last().expect("setup ends with the parts");
        assert_eq!(last["event"], "parts", "{}", self.said);
        last["parts"]
            .as_array()
            .and_then(|parts| parts.iter().find(|part| part["part"] == name))
            .unwrap_or_else(|| panic!("no part {name}: {}", self.said))
    }
}
