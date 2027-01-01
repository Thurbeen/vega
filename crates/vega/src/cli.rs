use std::collections::BTreeSet;
use std::io::IsTerminal;
use std::path::Path;
use std::sync::Arc;

use crate::clean::{Cleaner, Pace, Pacing};
use crate::core::Programs;
use crate::desk::{self, Config};
use crate::fleet::{Client, Role};
use crate::home::Home;
use crate::pages::Store;
use crate::repository::Repository;
use crate::setup::{Mode, Setup};
use crate::supplies::Supplies;
use crate::text::count;
use crate::{
    address, demo, first, inbox, look, pack, paths, plan_mode, plans_with, trust, version, web,
};

const HOME_PROGRAMS_ADDED: &str = "VEGA_ADDED_HOME_PROGRAMS";
const FIND_HOME_PROGRAMS: &str = "Your shell does not look in ~/.local/bin, where these programs are. Run this, and add it at the end of your shell's profile: export PATH=\"$HOME/.local/bin:$PATH\"";
const USAGE: &str = "Commands: start, serve, setup, remove, set, plan-mode, dispatch, trust, where, look, clean, page pack, pages prune, post, seed, version";

#[derive(Debug, Default)]
struct Asked {
    agent: String,
    model: String,
    ask_model: String,
    resume: String,
    task: Option<String>,
    yes: bool,
    json: bool,
    create_only: bool,
    for_window: bool,
    repository: Option<String>,
    ports: address::Ports,
    only: Option<BTreeSet<String>>,
    pace: Option<Pace>,
    end: Option<BTreeSet<u32>>,
    words: Vec<String>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked {
        model: env("VEGA_MODEL").unwrap_or_default(),
        ask_model: env("VEGA_ASK_MODEL")
            .filter(|model| !model.is_empty())
            .unwrap_or_else(|| desk::ASK_MODEL.to_owned()),
        task: env("VEGA_TASK").filter(|task| !task.is_empty()),
        ..Asked::default()
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if asked.words.first().is_some_and(|word| word == "post") {
            asked.words.push(arg.clone());
            continue;
        }
        let Some(flag) = arg.strip_prefix('-').filter(|flag| !flag.is_empty()) else {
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
            "ask-model" => asked.ask_model = value()?,
            "resume" => asked.resume = value()?,
            "task" => asked.task = Some(value()?),
            "repository" => asked.repository = Some(value()?),
            "port" => asked.ports.window = Some(port(name, &value()?)?),
            "pages" => asked.ports.pages_at = Some(value()?),
            "pages-port" => asked.ports.pages = Some(port(name, &value()?)?),
            "pace" => {
                let pace = Pace::named(&value()?);
                asked.pace = Some(pace.ok_or("--pace takes on, slower or off")?);
            }
            "end" => {
                let pids = value()?;
                let pids = pids.split(',').map(str::parse).collect::<Result<_, _>>();
                asked.end = Some(pids.map_err(|_| "--end takes the numbers of programs")?);
            }
            "yes" => asked.yes = true,
            "json" => asked.json = true,
            "create-only" => asked.create_only = true,
            "only" => asked.only = Some(value()?.split(',').map(str::to_owned).collect()),
            "for-window" => asked.for_window = true,
            "quiet" | "still" => return Err(went(arg)),
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    Ok(asked)
}

fn port(flag: &str, given: &str) -> Result<u16, String> {
    let port = given.parse().ok().filter(|port| *port > 0);
    port.ok_or_else(|| format!("--{flag} takes a number from 1 to 65535"))
}

fn went(gone: &str) -> String {
    format!(
        "`vega {gone}` went with VEGA's terminal screen: `vega serve` runs VEGA. A harness profile that still names it, harnesses/vega.toml beside the Fleet config, is replaced by the one in crates/vega/harness/vega.toml. {USAGE}"
    )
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
    run_with(args, &Supplies::released())
}

pub fn run_with(args: &[String], supplies: &Supplies) -> Result<String, String> {
    let asked = parse(args)?;
    let task = || paths::task_name(in_task(), asked.task.clone());
    let command = asked.words.first().map(String::as_str);
    match command {
        Some("version") => Ok(format!("vega {}", version())),
        Some("serve") => serve(task()?, asked),
        Some("start") => start(&task()?, asked.for_window, args, supplies),
        Some("setup") => set_up(&task()?, &asked, args, supplies),
        Some("remove") if args.iter().any(|arg| !["remove", "--yes"].contains(&arg.as_str())) => Err(
            "remove takes only --yes: it removes this VEGA's folder, with every Task that runs from it. To take out one Task and keep the folder, run `./install.sh --uninstall --name NAME` there. Nothing was removed.".to_owned(),
        ),
        Some("remove") => remove(asked.yes, args),
        Some("set") if asked.words.get(1).is_some_and(|word| word == "address") => {
            let home = home(&task()?)?;
            address::set(&home.dir, &asked.words[2..], &asked.ports)
        }
        Some("set") => plans_with::set(
            &client()?,
            &task()?,
            &asked.words[1..],
            asked.repository.as_deref(),
        ),
        Some("plan-mode") => plan_in_plan_mode(&asked.words[1..]),
        Some("dispatch") => match &asked.words[1..] {
            [file] => trust::dispatch(&client()?, file, asked.create_only),
            _ => Err("dispatch takes the file of one manifest, or -".to_owned()),
        },
        Some("trust") => match &asked.words[1..] {
            [] => trust::schedules(&client()?, &task()?),
            _ => Err("trust takes nothing: it looks at the scheduled jobs".to_owned()),
        },
        Some("where") => Ok(client()?.where_am_i(&task()?, in_task().as_deref()).1),
        Some("seed") => seed(&task()?, asked.words.get(1).map(String::as_str)),
        Some("post") => post(&asked.words[1..]),
        Some("page") => match &asked.words[1..] {
            [pack, folder] if pack == "pack" => {
                pack::pack(Path::new(folder)).map_err(|why| why.to_string())
            }
            _ => Err("page takes `pack FOLDER`".to_owned()),
        },
        Some("look") => match &asked.words[1..] {
            [worker] => look::look(&client()?, worker),
            _ => Err("look takes the name of a Task".to_owned()),
        },
        Some("repository") => match &asked.words[1..] {
            [folder] => serve_repository(Path::new(folder)),
            _ => Err("repository takes one folder".to_owned()),
        },
        Some("clean") => clean_up(&task()?, &asked),
        Some("pages") if asked.words[1..] == ["prune"] => prune(&client()?, &task()?),
        Some("pages") => Err("pages takes `prune`".to_owned()),
        Some(gone @ ("run" | "open" | "logo")) => Err(went(gone)),
        Some(other) => Err(format!("unknown command: {other}. {USAGE}")),
        None => Err(USAGE.to_owned()),
    }
}

pub fn failure(args: &[String]) -> u8 {
    match parse(args) {
        Ok(asked) if asked.words.len() == 3 && asked.words[0] == "post" => 1,
        _ => 2,
    }
}

fn plan_in_plan_mode(words: &[String]) -> Result<String, String> {
    match words {
        [hook] if ["hold", "heard"].contains(&hook.as_str()) => match in_task() {
            None => Ok(String::new()),
            Some(task) if hook == "hold" => plan_mode::hold(&client()?, &task),
            Some(task) => plan_mode::heard(client()?, task),
        },
        [way, harness] if ["on", "off"].contains(&way.as_str()) => {
            plan_mode::turn(&client()?, way, harness)
        }
        _ => Err("plan-mode takes `on HARNESS` or `off HARNESS`".to_owned()),
    }
}

fn serve_repository(folder: &Path) -> Result<String, String> {
    let repository = Repository::open(folder).ok_or("this folder is no git repository")?;
    repository
        .serve(std::io::stdin().lock(), std::io::stdout().lock())
        .map_err(|why| why.to_string())?;
    Ok(String::new())
}

fn post(words: &[String]) -> Result<String, String> {
    let [address, text] = words else {
        return Err("post needs an address and a text".to_owned());
    };
    inbox::post(address, text).map_err(|why| why.to_string())?;
    Ok(String::new())
}

fn prune(client: &Client, task: &str) -> Result<String, String> {
    let unknown = |why: crate::fleet::Error| {
        format!("nothing was removed, since Fleet did not say which Tasks it knows: {why}")
    };
    let live = client.tasks().map_err(unknown)?;
    let mut known: BTreeSet<String> = client.archived().map_err(unknown)?.into_iter().collect();
    known.extend(live.into_iter().map(|task| task.metadata.uid));
    let removed = Store::new(home(task)?.pages())
        .prune(&known)
        .map_err(|why| why.to_string())?;
    let tasks = count(removed, "Task", "Tasks");
    Ok(format!(
        "Removed the pages of {tasks} that Fleet no longer knows."
    ))
}

fn clean_up(task: &str, asked: &Asked) -> Result<String, String> {
    let home = home(task)?;
    if let Some(pace) = asked.pace {
        home.keep_pace(pace).map_err(|why| why.to_string())?;
        return Ok(format!("Clean up is {} now.", pace.name()));
    }
    let cleaner = Cleaner::new(
        Arc::new(client()?),
        task,
        Pacing::KeptIn(home.dir.clone()),
        Store::new(home.pages()),
    );
    match (&asked.words[1..], &asked.end) {
        ([worker], Some(pids)) => cleaner.end_programs(worker, pids),
        (_, Some(_)) => Err("--end takes the name of one worker too".to_owned()),
        ([], None) => cleaner.report().map_err(|why| why.to_string()),
        ([worker], None) => cleaner.clean_now(worker),
        _ => Err("clean takes the name of one worker, or nothing".to_owned()),
    }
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

fn home(task: &str) -> Result<Home, String> {
    let dir = paths::vega_home(&env, cfg!(windows), task).unwrap_or_default();
    let dir = std::path::absolute(&dir).unwrap_or(dir);
    Home::open(&dir).map_err(|why| why.to_string())
}

fn serve(task: String, asked: Asked) -> Result<String, String> {
    let fleet = client()?;
    let (role, place) = fleet.where_am_i(&task, in_task().as_deref());
    if role == Role::Reader {
        return Err(place);
    }
    let mut home = home(&task)?;
    let programs = programs(&home);
    if !home.lock() {
        return Err(format!(
            "VEGA already runs on this home: {}",
            home.dir.display()
        ));
    }
    let cwd = std::env::current_dir()
        .map_err(|why| format!("VEGA could not read the folder it runs in: {why}"))?;
    desk::serve(Config {
        home,
        agent: asked.agent,
        model: asked.model,
        ask_model: asked.ask_model,
        fleet: Arc::new(fleet),
        parent: task,
        role,
        resume: asked.resume,
        cwd,
        programs,
    })
}

fn start(
    task: &str,
    for_window: bool,
    args: &[String],
    supplies: &Supplies,
) -> Result<String, String> {
    with_home_programs(args)?;
    let home = home(task)?;
    let programs = programs(&home);
    first::run(
        client()?,
        task,
        home,
        programs,
        for_window,
        supplies.wake_wait,
    )
}

fn programs(home: &Home) -> Programs {
    Programs {
        on_path: true,
        adapters: home.adapters(),
        ..Programs::default()
    }
}

fn has_home_programs() -> bool {
    std::env::home_dir().is_some_and(|home| {
        ["vega", "fleet", "claude", "node", "jq", "gh"]
            .iter()
            .any(|name| home.join(".local/bin").join(name).is_file())
    })
}

#[cfg(target_os = "linux")]
fn with_home_programs(args: &[String]) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let Some(bin) = std::env::home_dir().map(|home| home.join(".local/bin")) else {
        return Ok(());
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<_> = std::env::split_paths(&path).collect();
    if dirs.contains(&bin) {
        return Ok(());
    }
    let path =
        std::env::join_paths(std::iter::once(bin).chain(dirs)).map_err(|why| why.to_string())?;
    let program = std::env::current_exe().map_err(|why| why.to_string())?;
    let why = std::process::Command::new(program)
        .args(args)
        .env("PATH", path)
        .env(HOME_PROGRAMS_ADDED, "yes")
        .exec();
    Err(why.to_string())
}

#[cfg(not(target_os = "linux"))]
fn with_home_programs(_args: &[String]) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "linux")]
fn remove(yes: bool, args: &[String]) -> Result<String, String> {
    if in_task().is_some() {
        return Err(
            "a session of Fleet cannot remove VEGA: run `vega remove` in a terminal of yours"
                .to_owned(),
        );
    }
    with_home_programs(args)?;
    let program = std::env::current_exe().and_then(|program| program.canonicalize());
    let removal = crate::remove::Removal {
        client: &client()?,
        program: program.map_err(|why| why.to_string())?,
        link: std::env::home_dir()
            .unwrap_or_default()
            .join(".local/bin/vega"),
        settings_of: &|task| {
            let usual = |name: &str| env(name).filter(|_| name != "VEGA_HOME");
            paths::vega_home(&usual, false, task)
        },
        chosen_settings: env("VEGA_HOME").filter(|chosen| !chosen.is_empty()),
    };
    let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
    let asks = stdin.is_terminal() && stdout.is_terminal();
    removal.run(yes, asks, &mut stdin.lock(), &mut stdout.lock())
}

#[cfg(not(target_os = "linux"))]
fn remove(_yes: bool, _args: &[String]) -> Result<String, String> {
    Err("`vega remove` works on Linux. Here, `./install.ps1 -Uninstall` or `./install.sh --uninstall` takes the Task out; then delete VEGA's folder.".to_owned())
}

fn set_up(
    task: &str,
    asked: &Asked,
    args: &[String],
    supplies: &Supplies,
) -> Result<String, String> {
    with_home_programs(args)?;
    let named = paths::fleet_config(&env, cfg!(windows))
        .ok_or_else(|| crate::fleet::Error::NoConfig.to_string())?;
    let (client, home) = (client()?, home(task)?);
    let setup = Setup {
        client: &client,
        parent: task,
        guessed: named.guessed,
        programs: programs(&home),
        supplies,
        json: asked.json,
        only: asked.only.clone(),
        lock: home.dir.join("setup.lock"),
    };
    let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
    let mode = if asked.yes {
        Mode::Yes
    } else if !asked.json && stdin.is_terminal() && stdout.is_terminal() {
        Mode::Ask
    } else {
        Mode::List
    };
    let how_to_open = || {
        let open = paths::start_command(task, client.config());
        if web::vega_that_answers(&home.dir.join(desk::ADDRESS_FILE)).is_some() {
            format!("VEGA runs. To open it, run `{open}` for an address to open in a browser.")
        } else {
            format!(
                "VEGA itself does not run yet. To start and open it, run `{open}`: it prints an address to open in a browser."
            )
        }
    };
    let ended = setup.run(mode, &mut stdin.lock(), &mut stdout.lock());
    if asked.json {
        return ended;
    }
    let in_reach = env(HOME_PROGRAMS_ADDED).is_none() || !has_home_programs();
    let with_reach = |said: String| {
        if in_reach {
            said
        } else {
            format!("{said}\n{FIND_HOME_PROGRAMS}")
        }
    };
    ended
        .map(|said| with_reach(format!("{said}\n{}", how_to_open())))
        .map_err(with_reach)
}
