use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const ENDS_AT_ONCE: Duration = Duration::from_millis(600);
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
const SHOW_AND_RUN: &str = r#"PATH="$HOME/.local/bin:$PATH"; export PATH; printf '$ %s\n' "$1"; eval "$1"; printf '\nYou can close this window.\n'; read -r _"#;

fn find() -> Option<(PathBuf, &'static [&'static str])> {
    let path = std::env::var_os("PATH")?;
    TERMINALS.into_iter().find_map(|(name, before)| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|program| program.is_file())
            .map(|program| (program, before))
    })
}

pub fn run_in_one(command: &str) -> Result<(), String> {
    open(command).map_err(|why| {
        format!("{why}. Please copy the command into a terminal of yours: {command}")
    })
}

fn open(command: &str) -> Result<(), String> {
    let (program, before) = find().ok_or("no terminal was found")?;
    let mut child = Command::new(program)
        .args(before)
        .args(["sh", "-c", SHOW_AND_RUN, "sh", command])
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
