use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const ENDS_AT_ONCE: Duration = Duration::from_millis(600);
#[cfg(not(target_os = "macos"))]
const TERMINALS: [(&str, &[&str]); 10] = [
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
    ("ghostty", &["-e"]),
    ("xterm", &["-e"]),
];
const NO_TERMINAL: &str = "no terminal was found";
const SHOW_AND_RUN: &str = r#"PATH="$HOME/.local/bin:$PATH"; export PATH; printf '$ %s\n' "$1"; eval "$1"; printf '\nYou can close this window.\n'; read -r _"#;

fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|program| program.is_file())
}

#[cfg(not(target_os = "macos"))]
fn terminal_that_runs(command: &str) -> Result<Command, String> {
    let found = TERMINALS
        .into_iter()
        .find_map(|(name, before)| Some((find(name)?, before)));
    let (program, before) = found.ok_or(NO_TERMINAL)?;
    let mut terminal = Command::new(program);
    terminal
        .args(before)
        .args(["sh", "-c", SHOW_AND_RUN, "sh", command]);
    Ok(terminal)
}

#[cfg(target_os = "macos")]
fn terminal_that_runs(command: &str) -> Result<Command, String> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let mut terminal = Command::new(find("open").ok_or(NO_TERMINAL)?);
    let quoted = command.replace('\'', "'\\''");
    let script = tempfile::Builder::new()
        .prefix("vega-")
        .suffix(".command")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempfile()
        .and_then(|mut script| {
            write!(
                script,
                "#!/bin/sh\nrm -f \"$0\"\nset -- '{quoted}'\n{SHOW_AND_RUN}\n"
            )?;
            Ok(script.into_temp_path().keep()?)
        })
        .map_err(|why| why.to_string())?;
    terminal.args(["-a", "Terminal"]).arg(script);
    Ok(terminal)
}

pub fn run_in_one(command: &str) -> Result<(), String> {
    open(command).map_err(|why| {
        format!("{why}. Please copy the command into a terminal of yours: {command}")
    })
}

fn open(command: &str) -> Result<(), String> {
    let mut child = terminal_that_runs(command)?
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|why| why.to_string())?;
    let deadline = Instant::now() + ENDS_AT_ONCE;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(ended)) if !ended.success()) {
            return Err("the terminal did not open".to_owned());
        }
        thread::sleep(ENDS_AT_ONCE / 20);
    }
    thread::spawn(move || child.wait());
    Ok(())
}
