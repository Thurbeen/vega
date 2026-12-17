use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::sync::Arc;

use crate::fleet::Client;
use crate::home::Home;
use crate::logo::{self, Depth};
use crate::tui::{self, Config, GUARD, PACE, PARENT};
use crate::{demo, paths, version};

const LATER: [&str; 3] = ["open", "post", "logo"];

#[derive(Debug, Default)]
struct Asked {
    agent: String,
    model: String,
    quiet: bool,
    still: bool,
    resume: String,
    words: Vec<String>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn set(name: &str) -> bool {
    env(name).is_some_and(|value| !value.is_empty())
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked {
        model: env("VEGA_MODEL").unwrap_or_default(),
        quiet: set("VEGA_QUIET"),
        still: set("VEGA_REDUCED_MOTION") || set("NO_MOTION"),
        ..Asked::default()
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let Some(flag) = arg.strip_prefix('-') else {
            asked.words.push(arg.clone());
            continue;
        };
        let flag = flag.strip_prefix('-').unwrap_or(flag);
        let (name, given) = match flag.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (flag, None),
        };
        let mut value = || {
            given
                .clone()
                .or_else(|| args.next().cloned())
                .ok_or_else(|| format!("--{name} needs a value"))
        };
        match name {
            "agent" => asked.agent = value()?,
            "model" => asked.model = value()?,
            "resume" => asked.resume = value()?,
            "quiet" => asked.quiet = true,
            "still" => asked.still = true,
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    Ok(asked)
}

fn client() -> Result<Client, String> {
    let config = paths::fleet_config(&env, cfg!(windows))
        .ok_or_else(|| crate::fleet::Error::NoConfig.to_string())?;
    let bin = std::env::var_os("FLEET_BIN");
    Client::new(&config.path, bin).map_err(|why| why.to_string())
}

fn in_task() -> Option<String> {
    env("FLEET_TASK").filter(|task| !task.is_empty())
}

pub fn run(args: &[String]) -> Result<String, String> {
    let asked = parse(args)?;
    let command = asked.words.first().map(String::as_str);
    match command {
        Some("version") => Ok(format!("vega {}", version())),
        None | Some("run" | "setup") => screen(asked),
        Some("where") => Ok(client()?.where_am_i(PARENT, in_task().as_deref()).1),
        Some("seed") => seed(asked.words.get(1).map(String::as_str)),
        Some(later) if LATER.contains(&later) => Err(format!(
            "`vega {later}` comes in a later part of this build"
        )),
        Some(other) => Err(format!("unknown command: {other}")),
    }
}

fn seed(kind: Option<&str>) -> Result<String, String> {
    let client = client()?;
    demo::seed(&client, PARENT).map_err(|why| why.to_string())?;
    if kind == Some("trouble") {
        demo::trouble(&client).map_err(|why| why.to_string())?;
    }
    Ok(format!(
        "Seeded invented Tasks into {}",
        client.config().display()
    ))
}

fn screen(asked: Asked) -> Result<String, String> {
    let resume = match asked.words.first().map(String::as_str) {
        Some("run") => asked.resume,
        _ => String::new(),
    };
    let named = paths::fleet_config(&env, cfg!(windows))
        .ok_or_else(|| crate::fleet::Error::NoConfig.to_string())?;
    let bin = std::env::var_os("FLEET_BIN");
    let fleet = Arc::new(Client::new(&named.path, bin).map_err(|why| why.to_string())?);
    let dir = paths::vega_home(&env, cfg!(windows)).unwrap_or_default();
    let mut home = Home::open(&dir).map_err(|why| why.to_string())?;
    let again = asked.words.first().map(String::as_str) == Some("setup");
    let in_task = in_task();
    if in_task.as_deref() == Some(PARENT) && !home.state.setup_done {
        home.state.setup_done = true;
        home.state.first_task = true;
        if home.profile.agent.is_empty() {
            home.profile.agent = "claude".to_owned();
        }
        home.save().map_err(|why| why.to_string())?;
    }
    if again {
        home.state.setup_done = false;
        home.state.setup_step = 0;
    }
    let terminal = std::io::stdout().is_terminal();
    let depth = logo::depth(|name| env(name).unwrap_or_default(), terminal);
    let cwd = std::env::current_dir()
        .map_err(|why| format!("VEGA could not read the folder it runs in: {why}"))?;
    let config = Config {
        home,
        fleet,
        agent: asked.agent,
        model: asked.model,
        parent: PARENT.to_owned(),
        quiet: asked.quiet,
        still: asked.still || !terminal,
        colour: depth != Depth::Plain,
        guard: GUARD,
        in_task,
        resume,
        cwd,
        programs: BTreeMap::new(),
        on_path: true,
        guessed: named.guessed,
        pace: PACE,
        pictures: depth != Depth::Plain && !set("VEGA_NO_IMAGES"),
        browser: !set("VEGA_NO_BROWSER"),
    };
    tui::run(config).map_err(|why| format!("the screen could not be drawn: {why}"))
}
