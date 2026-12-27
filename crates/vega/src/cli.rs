use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::sync::Arc;
use std::thread;

use crate::fleet::Client;
use crate::home::Home;
use crate::logo::{self, Depth, Size, State};
use crate::tui::{self, Config, GUARD, PACE, TICK};
use crate::{demo, inbox, paths, version};

const STATE_FRAMES: u32 = 26;

#[derive(Debug, Default)]
struct Asked {
    agent: String,
    model: String,
    quiet: bool,
    still: bool,
    resume: String,
    task: Option<String>,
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
        task: env("VEGA_TASK").filter(|task| !task.is_empty()),
        ..Asked::default()
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if asked.words.first().is_some_and(|word| word == "post") {
            asked.words.push(arg.clone());
            continue;
        }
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
            "task" => asked.task = Some(value()?),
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
    let task = || paths::task_name(in_task(), asked.task.clone());
    let command = asked.words.first().map(String::as_str);
    match command {
        Some("version") => Ok(format!("vega {}", version())),
        None | Some("run" | "setup") => screen(task()?, asked),
        Some("where") => Ok(client()?.where_am_i(&task()?, in_task().as_deref()).1),
        Some("seed") => seed(&task()?, asked.words.get(1).map(String::as_str)),
        Some("post") => post(&asked.words[1..]),
        Some("logo") => show_logo(&asked.words[1..], asked.still),
        Some("open") => open(&task()?),
        Some(other) => Err(format!("unknown command: {other}")),
    }
}

pub fn failure(args: &[String]) -> u8 {
    match parse(args) {
        Ok(asked) if asked.words.len() == 3 && asked.words[0] == "post" => 1,
        _ => 2,
    }
}

fn post(words: &[String]) -> Result<String, String> {
    let [address, text] = words else {
        return Err("post needs an address and a text".to_owned());
    };
    inbox::post(address, text).map_err(|why| why.to_string())?;
    Ok(String::new())
}

fn open(task: &str) -> Result<String, String> {
    let argv = client()?.attach(task).map_err(|why| why.to_string())?;
    if !std::io::stdin().is_terminal() {
        return Err("this needs a terminal".to_owned());
    }
    tui::open(&argv).map_err(|why| why.to_string())??;
    Ok("VEGA keeps running. `vega open` comes back to it.".to_owned())
}

fn mark(frame: u32, state: State, label: &str, sizes: bool, depth: Depth) -> Vec<String> {
    let mut lines = vec![String::new(), format!("  FORGE  {label}"), String::new()];
    let indented = |size| {
        logo::render(size, frame, state, depth)
            .into_iter()
            .map(|line| format!("  {line}"))
    };
    lines.extend(indented(Size::Large));
    lines.push(String::new());
    if sizes {
        lines.extend(indented(Size::Compact));
        lines.push(String::new());
        lines.push(format!("  {}", logo::line(frame, state, depth)));
        lines.push(String::new());
    }
    lines
}

fn show_logo(words: &[String], still: bool) -> Result<String, String> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let sizes = match words[..] {
        ["svg"] | ["svg", "forge"] => return Ok(logo::svg(&logo::REFERENCE, false)),
        ["svg", "animated"] | ["svg", "forge", "animated"] => {
            return Ok(logo::svg(&logo::REFERENCE, true));
        }
        [] | ["forge"] => false,
        ["sizes"] | ["forge", "sizes"] => true,
        _ => {
            return Err(
                "logo takes `sizes`, or `svg` and then `animated`: VEGA has one mark".to_owned(),
            );
        }
    };
    let terminal = std::io::stdout().is_terminal();
    let depth = logo::depth(|name| env(name).unwrap_or_default(), terminal);
    if still || !terminal {
        return Ok(mark(logo::STILL_FRAME, State::Calm, "", sizes, depth).join("\n"));
    }
    let mut out = std::io::stdout();
    let mut frame = 0;
    let shown = |out: &mut std::io::Stdout, text: &str| {
        out.write_all(text.as_bytes())
            .and_then(|()| out.flush())
            .map_err(|why| why.to_string())
    };
    shown(&mut out, "\x1b[?25l\x1b[2J")?;
    let acts = std::iter::once((State::Calm, "waking", logo::START_FRAMES))
        .chain(State::ALL.map(|state| (state, state.name(), STATE_FRAMES)));
    let mut played = Ok(());
    'acts: for (state, label, frames) in acts {
        for _ in 0..frames {
            let lines = mark(frame, state, label, sizes, depth);
            played = shown(&mut out, &format!("\x1b[H{}\x1b[J", lines.join("\x1b[K\n")));
            if played.is_err() {
                break 'acts;
            }
            frame += 1;
            thread::sleep(TICK);
        }
    }
    let _ = shown(&mut out, "\x1b[?25h");
    played.map(|()| String::new())
}

fn seed(task: &str, kind: Option<&str>) -> Result<String, String> {
    let client = client()?;
    demo::seed(&client, task).map_err(|why| why.to_string())?;
    if kind == Some("trouble") {
        demo::trouble(&client).map_err(|why| why.to_string())?;
    }
    Ok(format!(
        "Seeded invented Tasks into {}",
        client.config().display()
    ))
}

fn screen(task: String, asked: Asked) -> Result<String, String> {
    let resume = match asked.words.first().map(String::as_str) {
        Some("run") => asked.resume,
        _ => String::new(),
    };
    let named = paths::fleet_config(&env, cfg!(windows))
        .ok_or_else(|| crate::fleet::Error::NoConfig.to_string())?;
    let bin = std::env::var_os("FLEET_BIN");
    let fleet = Arc::new(Client::new(&named.path, bin).map_err(|why| why.to_string())?);
    let dir = paths::vega_home(&env, cfg!(windows), &task).unwrap_or_default();
    let dir = std::path::absolute(&dir).unwrap_or(dir);
    let mut home = Home::open(&dir).map_err(|why| why.to_string())?;
    let again = asked.words.first().map(String::as_str) == Some("setup");
    let in_task = in_task();
    if in_task.as_deref() == Some(task.as_str()) && !home.state.setup_done {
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
        parent: task,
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
