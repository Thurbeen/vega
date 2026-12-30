use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use toml::Table;

use crate::fleet::{Client, Decl, Task};
use crate::home::make_private;
use crate::markdown::{self, Block};
use crate::plan::APPROVE;
use crate::text::clean;

const PLAN: &str = "plan";
const FOLDER: &str = ".vega-plans";
const HEARD_WAIT: Duration = Duration::from_secs(4);
const DIGEST_BYTES: usize = 16;
const CLAUDE: &str = include_str!("plan_mode/claude.toml");
const MARK: &str = "# Made by `vega plan-mode on`. `vega plan-mode off` removes it.\n";
const WAIT: &str = "The person reads the plan now. End your turn: the answer is your next message. Change the plan first when it asks for a change, then call ExitPlanMode again. Only the answer `Approve` lets a plan go on: write any other choice into the plan, and leave no `decision` block in it.";

fn input() -> Result<Value, String> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|why| why.to_string())?;
    serde_json::from_str(&text).map_err(|why| format!("the hook's input is no JSON: {why}"))
}

fn worker(client: &Client, name: &str) -> Result<Task, String> {
    let tasks = client.tasks().map_err(|why| why.to_string())?;
    tasks
        .into_iter()
        .find(|task| task.name() == name)
        .ok_or_else(|| format!("Fleet knows no Task {name}"))
}

fn latest(task: &Task) -> Option<Decl> {
    let plans = task.artifacts();
    plans.into_iter().find(|plan| plan.id == PLAN).cloned()
}

fn approval(question: &str) -> String {
    format!("{question}-approved")
}

fn is_answered(task: &Task, question: &str) -> bool {
    task.status.answered.contains_key(question)
}

fn says_approve(text: &str) -> bool {
    text.trim()
        .trim_end_matches(['.', '!'])
        .eq_ignore_ascii_case(APPROVE)
}

fn has_an_approving_answer(task: &Task, question: &str) -> bool {
    let key = task
        .status
        .answered
        .get(question)
        .and_then(|answer| answer["key"].as_str());
    let mut inbox = task.status.inbox.iter();
    inbox.any(|letter| Some(letter.key.as_str()) == key && says_approve(&letter.text))
}

fn file_of(plan: &str) -> String {
    let sum = Sha256::digest(plan.as_bytes());
    let digest: String = sum
        .iter()
        .take(DIGEST_BYTES)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{FOLDER}/plan-{digest}.md")
}

fn keep(plan: &str, root: &Path) -> Result<String, String> {
    let kept = file_of(plan);
    let failed = |why: std::io::Error| format!("{kept}: {why}");
    let folder = root.join(FOLDER);
    if let Err(why) = fs::create_dir(&folder)
        && why.kind() != ErrorKind::AlreadyExists
    {
        return Err(failed(why));
    }
    for (name, text) in [(".gitignore", "*\n"), (kept.as_str(), plan)] {
        let file = if name == kept { root } else { &folder }.join(name);
        let is_link = |path: &Path| fs::symlink_metadata(path).is_ok_and(|kind| kind.is_symlink());
        if is_link(&folder) || is_link(&file) {
            return Err(format!("{} is a link: remove it first", file.display()));
        }
        fs::write(&file, text).map_err(failed)?;
    }
    Ok(kept)
}

fn folder(client: &Client, task: &Task) -> Result<PathBuf, String> {
    if !task.has_workspace() {
        let folder = client.scratch_workspace(task.name());
        return match make_private(&folder) {
            Ok(()) => Ok(folder),
            Err(why) => Err(format!("{}: {why}", folder.display())),
        };
    }
    std::env::var_os("CLAUDE_PROJECT_DIR").map_or_else(
        || std::env::current_dir().map_err(|why| why.to_string()),
        |folder| Ok(PathBuf::from(folder)),
    )
}

fn title(plan: &str, task: &Task) -> String {
    let blocks = markdown::parse(plan).blocks;
    let heading = blocks.iter().find_map(|block| match block {
        Block::Heading { level: 1, spans } => Some(clean(&markdown::plain(spans))),
        _ => None,
    });
    heading.unwrap_or_else(|| task.request())
}

fn denied(why: &str) -> Value {
    json!({"hookSpecificOutput": {"hookEventName": "PreToolUse",
        "permissionDecision": "deny", "permissionDecisionReason": why}})
}

fn declare(client: &Client, task: &Task, fact: &Value) -> Result<(), String> {
    client
        .declare(task.name(), fact)
        .map_err(|why| why.to_string())
}

fn is_of(held: &Decl, plan: &str) -> bool {
    let source = held.source.as_ref();
    source.is_some_and(|source| source.path == file_of(plan))
}

fn hand_over(client: &Client, task: &Task, plan: &str) -> Result<(), String> {
    let before = latest(task);
    let waiting = before
        .as_ref()
        .filter(|held| is_of(held, plan) && !is_answered(task, &held.question()));
    let question = if let Some(waiting) = waiting {
        waiting.question()
    } else {
        let revision = before.map_or(1, |before| before.revision + 1);
        let question = format!("{PLAN}-r{revision}");
        let kept = keep(plan, &folder(client, task)?)?;
        let artifact = json!({"kind": "Artifact", "id": PLAN, "type": PLAN, "title": title(plan, task),
            "revision": revision, "source": {"path": kept, "media": "text/markdown"}, "questions": [question]});
        declare(client, task, &artifact)?;
        question
    };
    if task.declares("Question", &question) {
        return Ok(());
    }
    let asked = json!({"kind": "Question", "id": question, "text": "The plan is ready."});
    declare(client, task, &asked)
}

fn approved(client: &Client, task: &Task) -> Result<Option<Decl>, String> {
    let Some(held) = latest(task) else {
        return Ok(None);
    };
    let question = held.question();
    if task.declares("Decision", &approval(&question)) {
        return Ok(Some(held));
    }
    if !has_an_approving_answer(task, &question) {
        return Ok(None);
    }
    let decision = json!({"kind": "Decision", "id": approval(&question),
        "text": "The plan goes on as it is.", "reason": "The person approved it."});
    declare(client, task, &decision)?;
    Ok(Some(held))
}

pub fn hold(client: &Client, task: &str) -> Result<String, String> {
    let input = input()?;
    let asked = &input["tool_input"];
    let plan = asked["plan"]
        .as_str()
        .filter(|plan| !plan.trim().is_empty())
        .ok_or("the plan is empty: write it first")?;
    let task = worker(client, task)?;
    if approved(client, &task)?.is_some_and(|held| is_of(&held, plan)) {
        let allowed = json!({"hookSpecificOutput": {"hookEventName": "PreToolUse",
            "permissionDecision": "allow", "updatedInput": asked}});
        return Ok(allowed.to_string());
    }
    hand_over(client, &task, plan)?;
    Ok(denied(WAIT).to_string())
}

pub fn heard(client: Client, task: String) -> Result<String, String> {
    let (done, noted) = mpsc::channel();
    thread::spawn(move || {
        let read = worker(&client, &task).and_then(|task| approved(&client, &task));
        let _nobody_waits = done.send(read.map(|_| String::new()));
    });
    noted
        .recv_timeout(HEARD_WAIT)
        .unwrap_or_else(|_| Err("Fleet is slow: the plan is checked when it comes back".to_owned()))
}

fn harnesses(client: &Client) -> PathBuf {
    let config = client.config();
    config.parent().unwrap_or(Path::new(".")).join("harnesses")
}

fn base(client: &Client, name: &str) -> Result<Table, String> {
    let files = fs::read_dir(harnesses(client)).into_iter().flatten();
    let yours = files
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|file| fs::read_to_string(file.path()).ok()?.parse::<Table>().ok())
        .find(|profile| profile.get("name").and_then(toml::Value::as_str) == Some(name));
    match (yours, name) {
        (Some(yours), _) => Ok(yours),
        (None, "claude" | "claude-code") => CLAUDE.parse().map_err(|_| unfit(name)),
        (None, _) => Err(unfit(name)),
    }
}

fn unfit(name: &str) -> String {
    format!(
        "plan mode is Claude Code's, and the harness {name} is no profile of it whose `--settings` run `fleet signal prompt`, with an authority and a [payload] prompt"
    )
}

fn hook(settings: &mut Value, event: &str, mut hook: Value, command: &str) -> Option<()> {
    hook["hooks"] = json!([{"type": "command", "command": command}]);
    let hooks = settings
        .as_object_mut()?
        .entry("hooks")
        .or_insert(json!({}));
    let of_event = hooks.as_object_mut()?.entry(event).or_insert(json!([]));
    of_event.as_array_mut()?.push(hook);
    Some(())
}

fn before_fleet_hears(settings: &mut Value, command: &str) -> Option<()> {
    let of_event = settings.pointer_mut("/hooks/UserPromptSubmit")?;
    let hooks = of_event.as_array_mut()?.iter_mut();
    let told = hooks
        .filter_map(|hook| hook.get_mut("hooks")?.as_array_mut())
        .flatten()
        .filter_map(|hook| hook.get_mut("command"))
        .find(|told| {
            told.as_str()
                .is_some_and(|told| told.contains("fleet signal prompt"))
        })?;
    *told = format!("{command}; {}", told.as_str()?).into();
    Some(())
}

fn this_vega() -> Result<String, String> {
    let program = std::env::current_exe().map_err(|why| why.to_string())?;
    Ok(in_a_hook(&program))
}

fn in_a_hook(program: &Path) -> String {
    let path = program.display().to_string().replace('\\', "/");
    format!("'{}'", path.replace('\'', "'\\''"))
}

pub fn harnesses_that_run(client: &Client, program: &Path) -> Vec<String> {
    let runs = |text: &str| {
        let hook = in_a_hook(program);
        let in_json = hook.replace('\\', "\\\\");
        let in_toml = in_json.replace('\\', "\\\\");
        [hook, in_json, in_toml]
            .iter()
            .any(|hook| text.contains(hook))
    };
    let files = fs::read_dir(harnesses(client)).into_iter().flatten();
    let mut on: Vec<String> = files
        .flatten()
        .filter(|file| {
            fs::read_to_string(file.path()).is_ok_and(|text| text.starts_with(MARK) && runs(&text))
        })
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            Some(name.strip_suffix("-plans.toml")?.to_owned())
        })
        .collect();
    on.sort();
    on
}

fn tells_fleet_of_prompts(profile: &Table) -> bool {
    let prompt = profile
        .get("payload")
        .and_then(|payload| payload.get("prompt")?.as_array());
    let authority = profile.get("authority").and_then(toml::Value::as_str);
    prompt.is_some_and(|path| !path.is_empty())
        && authority.is_some_and(|authority| ["full", "partial"].contains(&authority))
}

fn with_hooks(mut profile: Table, name: &str, vega: &str) -> Option<Table> {
    if !tells_fleet_of_prompts(&profile) {
        return None;
    }
    let args = profile.get_mut("launch")?.get_mut("args")?.as_array_mut()?;
    let at = args
        .iter()
        .rposition(|arg| arg.as_str() == Some("--settings"))?;
    let given = args.get_mut(at + 1)?;
    let mut settings: Value = serde_json::from_str(given.as_str()?).ok()?;
    hook(
        &mut settings,
        "PreToolUse",
        json!({"matcher": "ExitPlanMode"}),
        &format!("{vega} plan-mode hold || exit 2"),
    )?;
    before_fleet_hears(&mut settings, &format!("{vega} plan-mode heard || true"))?;
    *given = settings.to_string().into();
    profile.insert("name".to_owned(), name.into());
    profile.remove("aliases");
    if !profile.contains_key("screen") {
        let rules = Table::from_iter([("rules".to_owned(), "claude".into())]);
        profile.insert("screen".to_owned(), rules.into());
    }
    Some(profile)
}

fn ours(file: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(file) {
        Ok(text) if text.starts_with(MARK) => Ok(Some(text)),
        Ok(_) => Err(format!(
            "{} is not VEGA's: move it away first",
            file.display()
        )),
        Err(why) if why.kind() == ErrorKind::NotFound => Ok(None),
        Err(why) => Err(format!("{}: {why}", file.display())),
    }
}

fn users(client: &Client, name: &str) -> String {
    let tasks = client.tasks().unwrap_or_default();
    let users: Vec<_> = tasks
        .iter()
        .filter(|task| task.spec.harness == name && task.status.result.is_none())
        .map(Task::name)
        .collect();
    if users.is_empty() {
        return String::new();
    }
    format!(" These Tasks still ask for it: {}.", users.join(", "))
}

pub fn turn(client: &Client, way: &str, harness: &str) -> Result<String, String> {
    let name = format!("{harness}-plans");
    let file = harnesses(client).join(format!("{name}.toml"));
    let before = ours(&file)?;
    let failed = |why: std::io::Error| format!("{}: {why}", file.display());
    if way == "off" {
        if before.is_some() {
            fs::remove_file(&file).map_err(failed)?;
        }
        return Ok(format!(
            "The harness {name} is gone.{}",
            users(client, &name)
        ));
    }
    let made =
        with_hooks(base(client, harness)?, &name, &this_vega()?).ok_or_else(|| unfit(harness))?;
    fs::create_dir_all(harnesses(client)).map_err(failed)?;
    fs::write(&file, format!("{MARK}{made}")).map_err(failed)?;
    let refused = match client.harnesses() {
        Ok(known) if known.contains(&name) => None,
        Ok(_) => Some(format!("Fleet does not take the harness {name}")),
        Err(why) => Some(why.to_string()),
    };
    if let Some(why) = refused {
        match before {
            Some(before) => fs::write(&file, before),
            None => fs::remove_file(&file),
        }
        .map_err(failed)?;
        return Err(why);
    }
    Ok(format!(
        "Added the harness {name}, in {}. Your Claude settings stay as they are. `vega plan-mode off {harness}` removes it.",
        file.display()
    ))
}
