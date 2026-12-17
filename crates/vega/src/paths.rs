use std::path::{Path, PathBuf};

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

pub fn vega_home(env: &dyn Fn(&str) -> Option<String>, windows: bool) -> Option<PathBuf> {
    env("VEGA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| config_dir(env, windows).map(|dir| dir.join("vega")))
}

fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.components().collect::<PathBuf>();
    plain(a) == plain(b)
}
