use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};

use vega::desk::ADDRESS_FILE;
use vega::paths;

const WORD_OF_VEGA: &str = "vega-window: ";
const NOT_READY: &str = "VEGA runs in WSL, the Linux inside Windows. Install it in PowerShell:\n\nwsl --install\n\nRestart if Windows asks, choose a name and a password in Ubuntu, then open VEGA again.";
const STOPPED: &str = "VEGA stopped without a reason. Open it again.";
const GET: &str = include_str!("../../get.sh");
const INSIDE: &str = r#"{
	tell() {
		printf '\nvega-window: %s\n' "$1"
	}
	command -v wslpath >/dev/null || {
		tell "VEGA cannot run in the Linux that WSL opens. Choose Ubuntu in PowerShell: wsl --set-default Ubuntu"
		exit 1
	}
	if [ -n "${VEGA_HOME:-}" ]; then
		name=VEGA_HOME place=$VEGA_HOME
	else
		name=XDG_CONFIG_HOME place=${XDG_CONFIG_HOME:-$HOME/.config}
	fi
	mkdir -p "$place" && seen=$(wslpath -w "$place") || {
		tell "VEGA cannot use the folder $place in WSL."
		exit 1
	}
	tell "$name=$seen"
	vega=$HOME/.local/bin/vega
	if [ -x "$vega" ]; then
		"$vega" start --for-window --task TASK || exit 1
	else
		get=$(cat <<'END_OF_GET'
GET_SH
END_OF_GET
		)
		VEGA_FOR_WINDOW=1 sh -c "$get" sh --task TASK || exit 1
	fi
	exec cat >/dev/null
}
"#;

pub struct Vega {
    pub address: PathBuf,
    program: Child,
    _open_as_long_as_this_window: ChildStdin,
}

#[cfg(windows)]
fn without_a_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn without_a_console(_command: &mut Command) {}

fn script(task: &str) -> String {
    INSIDE
        .replace("TASK", task)
        .replace("GET_SH", &GET.replace("\r\n", "\n"))
}

fn address(word: &str, task: &str) -> Result<PathBuf, String> {
    let named = |(name, place): (&str, &str)| {
        let env = |asked: &str| (asked == name).then(|| place.to_owned());
        paths::vega_home(&env, false, task)
    };
    match word.split_once('=').and_then(named) {
        Some(home) => Ok(home.join(ADDRESS_FILE)),
        None => Err(word.to_owned()),
    }
}

fn not_ready(said: &str) -> String {
    match said.lines().map(str::trim).find(|line| !line.is_empty()) {
        Some(first) => format!("{NOT_READY}\n\nWSL says: {first}"),
        None => NOT_READY.to_owned(),
    }
}

impl Vega {
    pub fn start(wsl: &OsStr, task: &str) -> Result<Self, String> {
        let mut command = Command::new(wsl);
        command
            .args(["-e", "sh", "-l"])
            .env("WSL_UTF8", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        without_a_console(&mut command);
        let mut program = command.spawn().map_err(|_| not_ready(""))?;
        let mut stdin = program.stdin.take().ok_or("no way into WSL")?;
        let _ = stdin.write_all(script(task).as_bytes());
        let mut said = String::new();
        let mut lines = BufReader::new(program.stdout.take().ok_or("no word from WSL")?);
        let mut line = Vec::new();
        while lines
            .read_until(b'\n', &mut line)
            .is_ok_and(|read| read > 0)
        {
            let words = String::from_utf8_lossy(&line);
            if let Some(word) = words.trim_end().strip_prefix(WORD_OF_VEGA) {
                let address = address(word, task)?;
                std::thread::spawn(move || std::io::copy(&mut lines, &mut std::io::sink()));
                return Ok(Self {
                    address,
                    program,
                    _open_as_long_as_this_window: stdin,
                });
            }
            said.push_str(&words);
            line.clear();
        }
        drop(stdin);
        let _ = program.wait();
        Err(not_ready(&said))
    }

    pub fn wait(mut self) -> Result<(), String> {
        let mut why = String::new();
        if let Some(mut words) = self.program.stderr.take() {
            let _ = words.read_to_string(&mut why);
        }
        match self.program.wait() {
            Ok(ended) if ended.success() => Ok(()),
            _ if why.trim().is_empty() => Err(STOPPED.to_owned()),
            _ => Err(why.trim().to_owned()),
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use super::*;

    const STAND_IN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/wsl-that-says");

    fn wsl(folder: &Path, script: &str) -> PathBuf {
        let program = folder.join("wsl");
        fs::write(folder.join("says"), script).expect("what it does");
        symlink(STAND_IN, &program).expect("a stand-in");
        program
    }

    fn refused(program: &Path) -> String {
        match Vega::start(program.as_os_str(), "vega") {
            Ok(vega) => panic!("it started: {}", vega.address.display()),
            Err(why) => why,
        }
    }

    #[test]
    fn a_windows_without_wsl_or_ubuntu_says_what_to_run() {
        let folder = tempfile::tempdir().expect("a folder");
        let why = refused(&folder.path().join("nothing"));
        assert!(why.contains("wsl --install"), "{why}");
        let none = wsl(
            folder.path(),
            "echo 'There is no installed distribution.'; echo 'Use --list'; exit 1",
        );
        let why = refused(&none);
        assert!(why.contains("wsl --install"), "{why}");
        assert!(
            why.ends_with("There is no installed distribution."),
            "{why}"
        );
    }

    #[test]
    fn what_stops_vega_inside_wsl_is_passed_on() {
        let folder = tempfile::tempdir().expect("a folder");
        let script = format!(
            "echo '{WORD_OF_VEGA}XDG_CONFIG_HOME=/there'; echo 'curl is missing' >&2; exit 1"
        );
        let program = wsl(folder.path(), &script);
        let vega = Vega::start(program.as_os_str(), "vega").expect("it starts");
        assert_eq!(vega.address, Path::new("/there/vega/window-url"));
        assert_eq!(vega.wait().expect_err("it stopped"), "curl is missing");
    }

    #[test]
    fn an_end_without_a_word_is_still_said() {
        let folder = tempfile::tempdir().expect("a folder");
        let program = wsl(
            folder.path(),
            &format!("echo '{WORD_OF_VEGA}XDG_CONFIG_HOME=/there'; exit 1"),
        );
        let vega = Vega::start(program.as_os_str(), "vega").expect("it starts");
        assert_eq!(vega.wait().expect_err("it stopped"), STOPPED);
    }

    #[test]
    fn a_linux_that_is_not_for_people_is_not_a_missing_wsl() {
        let folder = tempfile::tempdir().expect("a folder");
        let program = wsl(folder.path(), "PATH=/nowhere; exec /bin/sh");
        let why = refused(&program);
        assert!(why.contains("wsl --set-default Ubuntu"), "{why}");
        assert!(!why.contains("WSL says"), "{why}");
    }
}
