use std::path::{Path, PathBuf};

pub const DEFAULT_TASK: &str = "vega";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub path: PathBuf,
    pub guessed: bool,
}

pub fn config_dir(env: &dyn Fn(&str) -> Option<String>, windows: bool) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if windows {
        return set("APPDATA");
    }
    set("XDG_CONFIG_HOME").or_else(|| set("HOME").map(|home| home.join(".config")))
}

pub fn fleet_config(env: &dyn Fn(&str) -> Option<String>, windows: bool) -> Option<Named> {
    let native = config_dir(env, windows).map(|dir| dir.join("fleet").join("config.toml"));
    match env("FLEET_CONFIG").filter(|v| !v.is_empty()) {
        Some(named) => {
            let path = PathBuf::from(named);
            let guessed = native.as_deref().is_some_and(|n| same(n, &path));
            Some(Named { path, guessed })
        }
        None => native.map(|path| Named {
            path,
            guessed: true,
        }),
    }
}

pub fn vega_home(
    env: &dyn Fn(&str) -> Option<String>,
    windows: bool,
    task: &str,
) -> Option<PathBuf> {
    env("VEGA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let home = config_dir(env, windows)?.join(DEFAULT_TASK);
            Some(if task == DEFAULT_TASK {
                home
            } else {
                home.join("tasks").join(task)
            })
        })
}

pub fn task_name(fleet_task: Option<String>, chosen: Option<String>) -> Result<String, String> {
    let name = fleet_task
        .filter(|name| !name.is_empty())
        .or(chosen)
        .unwrap_or_else(|| DEFAULT_TASK.to_owned());
    if is_task_name(&name) {
        Ok(name)
    } else {
        Err(format!(
            "{name:?} is not a Fleet Task name: use 1-253 lowercase letters, digits, '-' or '.', starting and ending with a letter or digit"
        ))
    }
}

pub fn start_command(task: &str, config: &Path) -> String {
    let start = if task == DEFAULT_TASK {
        "vega start".to_owned()
    } else {
        format!("vega start --task {task}")
    };
    on_store(&start, config)
}

pub fn on_store(command: &str, config: &Path) -> String {
    let env = |name: &str| std::env::var(name).ok();
    let native = config_dir(&env, cfg!(windows)).map(|dir| dir.join("fleet").join("config.toml"));
    if native.is_some_and(|native| same(&native, config)) {
        return command.to_owned();
    }
    let config = config.display().to_string();
    if cfg!(windows) {
        format!(
            "$env:FLEET_CONFIG='{}'; {command}",
            config.replace('\'', "''")
        )
    } else {
        format!("FLEET_CONFIG='{}' {command}", config.replace('\'', "'\\''"))
    }
}

pub fn unit_folder(unit: &str) -> Option<PathBuf> {
    let units = config_dir(&|name| std::env::var(name).ok(), false)?.join("systemd/user");
    (!unit.contains('/')).then(|| units.join(format!("{unit}.service.d")))
}

pub fn own_program() -> std::io::Result<PathBuf> {
    let program = std::env::current_exe()?;
    if cfg!(target_os = "macos") {
        program.canonicalize()
    } else {
        Ok(program)
    }
}

pub fn launchd_agent_file(agent: &str) -> Option<PathBuf> {
    let agents = std::env::home_dir()?.join("Library/LaunchAgents");
    (!agent.contains('/')).then(|| agents.join(format!("{agent}.plist")))
}

fn is_task_name(name: &str) -> bool {
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    name.len() <= 253
        && edge(name.chars().next())
        && edge(name.chars().last())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}

fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.components().collect::<PathBuf>();
    plain(a) == plain(b)
}
