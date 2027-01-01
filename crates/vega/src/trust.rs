use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use toml::Table;

use crate::fleet::{AskedTrust, BY_LABEL, Board, Client, Task, is_this_computer};
use crate::text::clean;

const WHAT_TRUST_ALLOWS: &str =
    "Trust lets the agent read the settings of that folder and run its code without asking.";
const NEXT_STEP: &str = "First look for a folder that the agent trusts and that serves the work as well. If there is none, ask the user once. Never answer for the user.";
const DEFAULT_CONFIG: &str = "default";
const NEEDS_LABEL: &str = "vega.fleet.dev/needs";
const NEEDS_TRUST: &str = "trust";
const AFTER_LABEL: &str = "vega.fleet.dev/after";
const OWN_SETTINGS: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];
const TRUSTED: &str = "hasTrustDialogAccepted";
const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_PACE: Duration = Duration::from_millis(50);
const SOURCE_DIGEST_BYTES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untrusted {
    pub folder: String,
    pub agent: &'static str,
    pub harness: String,
    pub record: String,
    lasting: Option<Record>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Record {
    settings: PathBuf,
    key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Trusted,
    Untrusted(Vec<Untrusted>),
    Unseen(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Agent {
    Claude,
    Copilot,
    Kimi,
    Qwen,
    NeverAsks,
}

impl Agent {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "claude" | "claude-code" => Self::Claude,
            "copilot" => Self::Copilot,
            "kimi" => Self::Kimi,
            "qwen" => Self::Qwen,
            "codex" | "pi" | "opencode" | "kilo" | "omp" => Self::NeverAsks,
            _ => return None,
        })
    }

    fn account_variable(self) -> &'static str {
        match self {
            Self::Claude => "CLAUDE_CONFIG_DIR",
            Self::Copilot => "COPILOT_HOME",
            Self::Kimi => "KIMI_CODE_HOME",
            Self::Qwen => "QWEN_HOME",
            Self::NeverAsks => "",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Copilot => "Copilot",
            Self::Kimi => "Kimi Code",
            Self::Qwen => "Qwen Code",
            Self::NeverAsks => "the agent",
        }
    }
}

struct Worker {
    name: String,
    spec: Value,
}

impl Worker {
    fn starts(&self) -> bool {
        self.spec["dispatch"] == true
    }
}

struct Place {
    url: String,
    start: PathBuf,
    repository: Option<PathBuf>,
}

impl Place {
    fn key(&self) -> &Path {
        self.repository.as_ref().unwrap_or(&self.start)
    }

    fn folders_that_speak_for_it(&self, is_first: bool) -> Vec<&Path> {
        let has_own_settings = || OWN_SETTINGS.iter().any(|own| self.start.join(own).exists());
        match &self.repository {
            Some(repository) => vec![repository, &self.start],
            None if is_first && !has_own_settings() => self.start.ancestors().collect(),
            None => vec![&self.start],
        }
    }
}

struct Launch {
    agent: Agent,
    harness: String,
    env: BTreeMap<String, String>,
    hides_its_account: bool,
}

#[derive(Debug)]
pub struct Checker<'a> {
    client: &'a Client,
    home: PathBuf,
    workspaces: PathBuf,
    shared: RefCell<BTreeMap<String, Option<Value>>>,
}

fn real(path: &Path) -> PathBuf {
    let resolved = path.ancestors().find_map(|above| {
        let rest = path.strip_prefix(above).ok()?;
        let above = above.canonicalize().ok()?;
        Some(above.components().chain(rest.components()).collect())
    });
    resolved.unwrap_or_else(|| path.to_owned())
}

fn slashed(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        text.trim_start_matches("//?/").to_owned()
    } else {
        path.to_string_lossy().into_owned()
    }
}

fn is_same(one: &Path, other: &Path) -> bool {
    let plain = |path: &Path| {
        let text = real(path).to_string_lossy().replace('\\', "/");
        let text = text.trim_start_matches("//?/").trim_end_matches('/');
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text.to_owned()
        }
    };
    plain(one) == plain(other)
}

fn read(file: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(why) if why.kind() == ErrorKind::NotFound => Ok(None),
        Err(why) => Err(format!("{}: {why}", file.display())),
    }
}

fn read_json(file: &Path) -> Result<Value, String> {
    let Some(text) = read(file)? else {
        return Ok(Value::Null);
    };
    let is_data = |line: &&str| !line.trim_start().starts_with("//");
    let text: Vec<&str> = text.lines().filter(is_data).collect();
    serde_json::from_str(&text.join("\n")).map_err(|why| format!("{}: {why}", file.display()))
}

fn read_toml(file: &Path) -> Result<Table, String> {
    let text = read(file)?.unwrap_or_default();
    text.parse()
        .map_err(|why| format!("{}: {why}", file.display()))
}

fn decoded(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let hex = after.get(..2).and_then(|hex| std::str::from_utf8(hex).ok());
        match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) if *first == b'%' => {
                bytes.push(byte);
                rest = &after[2..];
            }
            _ => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn windows_path(path: &str) -> String {
    let has_drive = path.starts_with('/') && path.as_bytes().get(2) == Some(&b':');
    let path = if has_drive { &path[1..] } else { path };
    path.replace('/', "\\")
}

fn local_path(path: &str) -> PathBuf {
    let path = decoded(path);
    PathBuf::from(if cfg!(windows) {
        windows_path(&path)
    } else {
        path
    })
}

fn repository_of(folder: &Path) -> Option<PathBuf> {
    let root = folder.ancestors().find(|dir| dir.join(".git").exists())?;
    let git = root.join(".git");
    if git.is_dir() {
        return Some(root.to_owned());
    }
    let link = fs::read_to_string(&git).ok()?;
    let own = root.join(link.strip_prefix("gitdir:")?.trim());
    let Ok(common) = fs::read_to_string(own.join("commondir")) else {
        return Some(root.to_owned());
    };
    let common = real(&own.join(common.trim()));
    let is_its_own = fs::read_to_string(own.join("gitdir"))
        .is_ok_and(|back| is_same(&own.join(back.trim()), &git));
    if !is_its_own || !real(&own).starts_with(common.join("worktrees")) {
        return Some(root.to_owned());
    }
    Some(if common.ends_with(".git") {
        common.parent()?.to_owned()
    } else {
        common
    })
}

fn is_bare(folder: &Path) -> bool {
    !folder.ends_with(".git")
        && !folder.join(".git").exists()
        && folder.join("HEAD").is_file()
        && folder.join("objects").is_dir()
}

fn with_keys_of(base: &Value, over: &Value) -> Value {
    let mut all = base.as_object().cloned().unwrap_or_default();
    for (key, value) in over.as_object().into_iter().flatten() {
        all.insert(key.clone(), value.clone());
    }
    Value::Object(all)
}

fn merged(shared: &Value, own: &Value) -> Value {
    let mut all = with_keys_of(shared, own);
    all["env"] = with_keys_of(&shared["env"], &own["env"]);
    all
}

fn workers_of(resource: &Value) -> Result<Vec<Worker>, String> {
    let items = resource.as_array().or_else(|| resource["items"].as_array());
    if let Some(items) = items {
        let workers = items
            .iter()
            .map(workers_of)
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(workers.into_iter().flatten().collect());
    }
    let name = resource["metadata"]["name"].as_str().unwrap_or_default();
    let spec = &resource["spec"];
    let shared = &spec["template"]["spec"];
    let worker = |name: &str, spec: Value| Worker {
        name: clean(name),
        spec,
    };
    Ok(match resource["kind"].as_str() {
        Some("Task") => vec![worker(name, spec.clone())],
        Some("CronTask") => {
            let mut job = shared.clone();
            if spec["suspend"] == true {
                job["dispatch"] = json!(false);
            }
            vec![worker(name, job)]
        }
        Some("Workflow") => {
            let nodes = spec["nodes"].as_array().into_iter().flatten();
            let node = |node: &Value| {
                let id = node["id"].as_str().unwrap_or_default();
                worker(&format!("{name}-{id}"), with_keys_of(shared, &node["spec"]))
            };
            nodes.map(node).collect()
        }
        _ => return Err("VEGA takes only a Task, a CronTask or a Workflow here".to_owned()),
    })
}

fn is_yes(value: &str) -> bool {
    ["1", "true", "yes", "on"].contains(&value.to_lowercase().as_str())
}

fn strings(env: Option<&Map<String, Value>>) -> impl Iterator<Item = (String, String)> {
    let all = env.into_iter().flatten();
    all.filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
}

fn is_among(places: &[PathBuf], folders: &[&Path]) -> bool {
    let mut folders = folders.iter();
    folders.any(|folder| places.iter().any(|place| is_same(place, folder)))
}

impl<'a> Checker<'a> {
    pub fn new(client: &'a Client) -> Result<Self, String> {
        let home = std::env::home_dir().ok_or("this computer names no home folder")?;
        let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        let folder =
            |name: &str, usual: &str| set(name).map_or_else(|| home.join(usual), PathBuf::from);
        let settings = set("RUNTIME_MUX_CONFIG").map_or_else(
            || folder("XDG_CONFIG_HOME", ".config").join("runtime-mux/config.toml"),
            PathBuf::from,
        );
        let chosen = read_toml(&settings)?;
        let chosen = chosen.get("workspace").and_then(|own| own.get("root"));
        let data = set("RUNTIME_MUX_DATA_DIR").map_or_else(
            || folder("XDG_DATA_HOME", ".local/share").join("runtime-mux"),
            PathBuf::from,
        );
        let workspaces = chosen
            .and_then(toml::Value::as_str)
            .map_or_else(|| data.join("workspaces"), PathBuf::from);
        Ok(Self {
            client,
            home,
            workspaces: real(&workspaces),
            shared: RefCell::default(),
        })
    }

    fn place(&self, url: &str) -> Result<Place, String> {
        let unknown = || format!("VEGA cannot tell which folder {} is", clean(url));
        let (scheme, rest) = url.split_once("://").ok_or_else(unknown)?;
        let path = rest.split(['#', '?']).next().unwrap_or_default();
        let source = |remote: &str| {
            let digest: String = Sha256::digest(remote.as_bytes())
                .iter()
                .take(SOURCE_DIGEST_BYTES)
                .map(|byte| format!("{byte:02x}"))
                .collect();
            self.workspaces.join(".sources").join(digest + ".git")
        };
        let (start, repository) = match scheme {
            "file" => {
                let folder = real(&local_path(path));
                let repository = repository_of(&folder);
                (folder, repository)
            }
            "git+file" if is_bare(&local_path(path)) => {
                let remote = local_path(path);
                (
                    self.a_new_worktree(),
                    Some(source(&remote.to_string_lossy())),
                )
            }
            "git+file" => {
                let checkout = real(&local_path(path));
                let repository = repository_of(&checkout).unwrap_or(checkout);
                (self.a_new_worktree(), Some(repository))
            }
            _ => {
                let transport = scheme.strip_prefix("git+").ok_or_else(unknown)?;
                let source = source(&format!("{transport}://{path}"));
                (self.a_new_worktree(), Some(source))
            }
        };
        let url = url.split(['#', '?']).next().unwrap_or(url);
        let url = url.strip_prefix("git+").unwrap_or(url);
        let mut place = Place {
            url: clean(url),
            start,
            repository,
        };
        if scheme == "file" || scheme == "git+file" {
            let is_copied = place.key().starts_with(self.workspaces.join(".sources"));
            let shown = if is_copied {
                local_path(path)
            } else {
                place.key().to_owned()
            };
            place.url = clean(&slashed(&shown));
        }
        Ok(place)
    }

    fn a_new_worktree(&self) -> PathBuf {
        self.workspaces.join("a-new-task").join("worktree")
    }

    fn shared(&self, kind: &str, name: &str) -> Result<Option<Value>, String> {
        let key = format!("{kind}/{name}");
        if let Some(known) = self.shared.borrow().get(&key) {
            return Ok(known.clone());
        }
        let found = self
            .client
            .shared(kind, name)
            .map_err(|why| why.to_string())?;
        self.shared.borrow_mut().insert(key, found.clone());
        Ok(found)
    }

    fn with_shared_defaults(&self, spec: &Value) -> Result<Value, String> {
        let named = spec["configRef"]["name"].as_str();
        let shared = match self.shared("taskconfig", named.unwrap_or(DEFAULT_CONFIG))? {
            Some(shared) => shared["spec"].clone(),
            None if named.is_none() => Value::Null,
            None => {
                return Err(format!(
                    "Fleet has no TaskConfig {}",
                    named.unwrap_or_default()
                ));
            }
        };
        Ok(merged(&shared, spec))
    }

    fn launch(&self, spec: &Value) -> Result<Launch, String> {
        let harness = spec["harness"].as_str().unwrap_or_default();
        if harness.is_empty() {
            return Err("it names no harness".to_owned());
        }
        let profile = self.client.harness_profile(harness).unwrap_or_default();
        let text = |table: &str, key: &str| {
            let value = profile.get(table).and_then(|table| table.get(key));
            value.and_then(toml::Value::as_str).map(str::to_owned)
        };
        let program = profile.get("program").and_then(toml::Value::as_str);
        let program = program.and_then(|program| Path::new(program).file_stem()?.to_str());
        let names = [text("screen", "rules"), program.map(str::to_owned)];
        let mut names = names.iter().flatten().map(String::as_str).chain([harness]);
        let agent = match text("trust", "mode").as_deref() {
            Some("launch-override") => Agent::NeverAsks,
            _ => names.find_map(Agent::named).ok_or_else(|| {
                format!("VEGA does not know how the agent of the harness {harness} keeps trust")
            })?,
        };
        let given = profile.get("launch").and_then(|launch| launch.get("env"));
        let given = given.and_then(toml::Value::as_table).into_iter().flatten();
        let mut env: BTreeMap<String, String> = given
            .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
            .collect();
        let mut hides_its_account = false;
        for provider in spec["envFrom"].as_array().into_iter().flatten() {
            let name = provider["name"].as_str().unwrap_or_default();
            let provider = self.shared("envprovider", name)?.unwrap_or_default();
            let sources = provider["spec"]["sources"].as_array();
            hides_its_account |= sources.is_some_and(|sources| !sources.is_empty());
            env.extend(strings(provider["spec"]["data"].as_object()));
        }
        let own = spec["env"].as_object();
        hides_its_account &= own.is_none_or(|own| !own.contains_key(agent.account_variable()));
        env.extend(strings(own));
        Ok(Launch {
            agent,
            harness: harness.to_owned(),
            env,
            hides_its_account,
        })
    }

    fn folder_of(&self, launch: &Launch, variable: &str, usual: &str) -> PathBuf {
        let chosen = launch.env.get(variable).filter(|value| !value.is_empty());
        chosen.map_or_else(|| self.home.join(usual), PathBuf::from)
    }

    fn not_trusted<'p>(
        &self,
        launch: &Launch,
        places: &'p [Place],
    ) -> Result<Vec<&'p Place>, String> {
        match launch.agent {
            Agent::NeverAsks => Ok(Vec::new()),
            Agent::Claude => self.not_trusted_by_claude(launch, places),
            Agent::Copilot => self.not_trusted_by_copilot(launch, places),
            Agent::Kimi => self.not_trusted_by_kimi(launch, places),
            Agent::Qwen => self.not_trusted_by_qwen(launch, places),
        }
    }

    fn not_trusted_by_claude<'p>(
        &self,
        launch: &Launch,
        places: &'p [Place],
    ) -> Result<Vec<&'p Place>, String> {
        let settings = read_json(
            &self
                .folder_of(launch, "CLAUDE_CONFIG_DIR", "")
                .join(".claude.json"),
        )?;
        let projects = settings["projects"].as_object().into_iter().flatten();
        let trusted: Vec<PathBuf> = projects
            .filter(|(_, project)| project[TRUSTED] == true)
            .map(|(path, _)| PathBuf::from(path))
            .filter(|path| !is_same(path, &self.home))
            .collect();
        let is_open = |(at, place): &(usize, &Place)| {
            !is_among(&trusted, &place.folders_that_speak_for_it(*at == 0))
        };
        let open = places.iter().enumerate().filter(is_open);
        Ok(open.map(|(_, place)| place).collect())
    }

    fn not_trusted_by_copilot<'p>(
        &self,
        launch: &Launch,
        places: &'p [Place],
    ) -> Result<Vec<&'p Place>, String> {
        let allows_all = launch.env.get("COPILOT_ALLOW_ALL");
        if allows_all.is_some_and(|value| value == "true") {
            return Ok(Vec::new());
        }
        let folder = self.folder_of(launch, "COPILOT_HOME", ".copilot");
        let mut trusted = Vec::new();
        for file in ["config.json", "settings.json"] {
            let settings = read_json(&folder.join(file))?;
            let listed = settings["trustedFolders"].as_array().into_iter().flatten();
            trusted.extend(listed.filter_map(Value::as_str).map(PathBuf::from));
        }
        let is_open = |place: &&Place| {
            let above: Vec<&Path> = place.start.ancestors().collect();
            !is_among(&trusted, &above)
        };
        Ok(places.iter().take(1).filter(is_open).collect())
    }

    fn not_trusted_by_kimi<'p>(
        &self,
        launch: &Launch,
        places: &'p [Place],
    ) -> Result<Vec<&'p Place>, String> {
        let trusts_all = launch.env.get("KIMI_CODE_TRUST_WORKSPACE");
        if trusts_all.is_some_and(|value| is_yes(value)) {
            return Ok(Vec::new());
        }
        let folder = self.folder_of(launch, "KIMI_CODE_HOME", ".kimi-code");
        let mut trusted = Vec::new();
        for record in fs::read_dir(folder.join("workspace-trust"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let record = read_json(&record.path())?;
            trusted.extend(record["root"].as_str().map(PathBuf::from));
        }
        let has_one = places
            .iter()
            .any(|place| is_among(&trusted, &[&place.start]));
        Ok(places.iter().take(usize::from(!has_one)).collect())
    }

    fn not_trusted_by_qwen<'p>(
        &self,
        launch: &Launch,
        places: &'p [Place],
    ) -> Result<Vec<&'p Place>, String> {
        let folder = self.folder_of(launch, "QWEN_HOME", ".qwen");
        let settings = read_json(&folder.join("settings.json"))?;
        if settings["security"]["folderTrust"]["enabled"] != true {
            return Ok(Vec::new());
        }
        let listed = read_json(&folder.join("trustedFolders.json"))?;
        let trusted: Vec<PathBuf> = listed
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(path, level)| match level.as_str()? {
                "TRUST_FOLDER" => Some(PathBuf::from(path)),
                "TRUST_PARENT" => Path::new(path).parent().map(Path::to_owned),
                _ => None,
            })
            .collect();
        let is_open = |place: &&Place| {
            let above: Vec<&Path> = place.start.ancestors().collect();
            !is_among(&trusted, &above)
        };
        Ok(places.iter().take(1).filter(is_open).collect())
    }

    fn lasting(&self, launch: &Launch, place: &Place) -> Option<Record> {
        let folder = place.key();
        if launch.agent != Agent::Claude || is_same(folder, &self.home) {
            return None;
        }
        Some(Record {
            settings: self
                .folder_of(launch, "CLAUDE_CONFIG_DIR", "")
                .join(".claude.json"),
            key: slashed(folder),
        })
    }

    fn record(&self, launch: &Launch, place: &Place) -> String {
        let key = slashed(place.key());
        match launch.agent {
            Agent::Claude => {
                let file = self
                    .folder_of(launch, "CLAUDE_CONFIG_DIR", "")
                    .join(".claude.json");
                format!(
                    "projects[\"{key}\"].hasTrustDialogAccepted in {}",
                    file.display()
                )
            }
            Agent::Copilot => {
                let file = self
                    .folder_of(launch, "COPILOT_HOME", ".copilot")
                    .join("config.json");
                let above = place
                    .start
                    .ancestors()
                    .nth(2)
                    .filter(|_| place.start.starts_with(&self.workspaces));
                let folder = above.unwrap_or(&place.start).display();
                format!("trustedFolders with {folder} in {}", file.display())
            }
            Agent::Kimi => {
                "KIMI_CODE_TRUST_WORKSPACE, since it asks in every new folder".to_owned()
            }
            Agent::Qwen => "trustedFolders.json in its settings folder".to_owned(),
            Agent::NeverAsks => String::new(),
        }
    }

    fn look(&self, spec: &Value) -> Result<Verdict, String> {
        let spec = self.with_shared_defaults(spec)?;
        let host = spec["host"].as_str().unwrap_or_default();
        if !host.is_empty() && !is_this_computer(host) {
            return Ok(Verdict::Unseen(format!("it runs on {}", clean(host))));
        }
        let launch = self.launch(&spec)?;
        if launch.agent == Agent::NeverAsks {
            return Ok(Verdict::Trusted);
        }
        if launch.hides_its_account {
            return Ok(Verdict::Unseen(
                "an EnvProvider names its account".to_owned(),
            ));
        }
        let urls = spec["workspace"].as_array().into_iter().flatten();
        let places = urls
            .filter_map(Value::as_str)
            .map(|url| self.place(url))
            .collect::<Result<Vec<_>, _>>()?;
        let open = self.not_trusted(&launch, &places)?;
        if open.is_empty() {
            return Ok(Verdict::Trusted);
        }
        let untrusted = |place: &Place| Untrusted {
            folder: place.url.clone(),
            agent: launch.agent.title(),
            harness: launch.harness.clone(),
            record: self.record(&launch, place),
            lasting: self.lasting(&launch, place),
        };
        Ok(Verdict::Untrusted(
            open.into_iter().map(untrusted).collect(),
        ))
    }

    fn has_settings_newer_than(&self, task: &Task) -> Result<bool, String> {
        let launched = &task.status.execution;
        let named = task.spec.config_ref["name"]
            .as_str()
            .unwrap_or(DEFAULT_CONFIG);
        let mut sources = launched["sources"].as_array().into_iter().flatten();
        let was_used = sources.any(|one| one["kind"] == "TaskConfig" && one["name"] == named);
        if !was_used && self.shared("taskconfig", named)?.is_some() {
            return Ok(true);
        }
        let harness = launched["harness"].as_str().unwrap_or(&task.spec.harness);
        Ok(self.client.harness_changed_at(harness) > task.metadata.creation_timestamp)
    }

    fn is_sure_of_the_account(&self, task: &Task) -> Result<bool, String> {
        let launched = &task.status.execution;
        let was_launched =
            task.status.session.is_some() || task.status.has_session() || launched.is_object();
        if was_launched && self.has_settings_newer_than(task)? {
            return Ok(false);
        }
        for source in launched["sources"].as_array().into_iter().flatten() {
            let text = |key: &str| source[key].as_str().unwrap_or_default();
            let now = self.shared(&text("kind").to_lowercase(), text("name"))?;
            let now = now.unwrap_or_default();
            let is_changed = |key: &&str| now["metadata"][*key] != source[*key];
            if ["uid", "generation"].iter().any(is_changed) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn of_task(&self, task: &Task) -> Result<Verdict, String> {
        let launched = &task.status.execution;
        let mut spec = json!({"workspace": task.spec.workspace, "env": task.spec.env,
            "configRef": task.spec.config_ref});
        let harness = launched["harness"].as_str().unwrap_or(&task.spec.harness);
        let host = task.place().or(launched["host"].as_str());
        for (key, value) in [("harness", Some(harness)), ("host", host)] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                spec[key] = json!(value);
            }
        }
        let mut verdict = self.look(&spec)?;
        if let Verdict::Untrusted(folders) = &mut verdict
            && !self.is_sure_of_the_account(task)?
        {
            for one in folders {
                one.lasting = None;
            }
        }
        Ok(verdict)
    }

    fn findings(&self, workers: &[Worker]) -> Findings {
        let mut findings = Findings::default();
        for worker in workers {
            let name = &worker.name;
            let (is_blocking, line) = match self.look(&worker.spec) {
                Ok(Verdict::Trusted) => continue,
                Ok(Verdict::Unseen(why)) => (
                    false,
                    format!(
                        "{name}: VEGA cannot see whether its agent trusts its folders: {why}. Tell the user that it may wait for trust."
                    ),
                ),
                Ok(Verdict::Untrusted(folders)) => (true, untrusted_line(name, &folders)),
                Err(why) => (true, format!("{name}: trust could not be checked: {why}")),
            };
            findings.blocks |= is_blocking && worker.starts();
            findings.lines.push(line);
        }
        findings
    }
}

fn short_name(folder: &str) -> String {
    let parts: Vec<&str> = folder
        .trim_end_matches('/')
        .rsplit(['/', '\\', ':'])
        .collect();
    let (last, owner) = (parts.first().copied().unwrap_or_default(), parts.get(1));
    let last = last.strip_suffix(".git").unwrap_or(last);
    match owner.filter(|_| folder.contains("://")) {
        Some(owner) => format!("{owner}/{last}"),
        None => last.to_owned(),
    }
}

fn is_held_for_trust(task: &Task) -> bool {
    let needs = task.metadata.labels.get(NEEDS_LABEL);
    !task.spec.dispatch && needs.is_some_and(|needs| needs == NEEDS_TRUST)
}

fn may_wait_for_trust(task: &Task) -> bool {
    let status = &task.status;
    task.outcome().is_none()
        && (is_held_for_trust(task)
            || status.reports_a_trust_question()
            || status.shows_a_dialog_before_any_work())
}

fn who_asks(folders: &[Untrusted]) -> String {
    let Some(first) = folders.first() else {
        return String::new();
    };
    if Agent::named(&first.harness).is_some() {
        first.agent.to_owned()
    } else {
        format!("{} ({})", first.agent, clean(&first.harness))
    }
}

fn grant_of(folders: &[Untrusted]) -> Option<String> {
    let lines = folders.iter().map(|one| {
        let record = one.lasting.as_ref()?;
        Some(format!("{}\n{}", record.settings.display(), record.key))
    });
    Some(lines.collect::<Option<Vec<_>>>()?.join("\n"))
}

fn asked_by(task: &Task, verdict: Option<&Verdict>) -> Option<AskedTrust> {
    if !may_wait_for_trust(task) {
        return None;
    }
    let plain = AskedTrust {
        agent: "Its agent".to_owned(),
        name: task.repository(),
        ..AskedTrust::default()
    };
    match verdict {
        Some(Verdict::Untrusted(folders)) => {
            let names: Vec<String> = folders.iter().map(|one| short_name(&one.folder)).collect();
            let account = folders.first().and_then(|one| one.lasting.as_ref());
            Some(AskedTrust {
                agent: who_asks(folders),
                name: names.join(" and "),
                folders: folders.iter().map(|one| one.folder.clone()).collect(),
                settings: account
                    .map(|one| clean(&slashed(&one.settings)))
                    .unwrap_or_default(),
                grant: grant_of(folders),
                is_given: false,
            })
        }
        Some(Verdict::Trusted) if is_held_for_trust(task) => {
            let is_next = !task.metadata.labels.contains_key(AFTER_LABEL);
            is_next.then_some(AskedTrust {
                is_given: true,
                ..plain
            })
        }
        _ => {
            let is_sure = is_held_for_trust(task) || task.status.reports_a_trust_question();
            is_sure.then_some(plain)
        }
    }
}

struct Lock(PathBuf);

impl Lock {
    fn on(file: &Path) -> Result<Self, String> {
        let mut name = file.as_os_str().to_owned();
        name.push(".lock");
        let lock = PathBuf::from(name);
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match fs::create_dir(&lock) {
                Ok(()) => return Ok(Self(lock)),
                Err(why) if why.kind() != ErrorKind::AlreadyExists => {
                    return Err(format!("{}: {why}", lock.display()));
                }
                Err(_) if Instant::now() >= deadline => {
                    return Err(format!(
                        "the agent writes its settings now: try again. If it goes on, no agent runs and {} is left over, remove it",
                        lock.display()
                    ));
                }
                Err(_) => thread::sleep(LOCK_PACE),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

fn keep(record: &Record) -> Result<(), String> {
    let file = real(&record.settings);
    let failed = |why: std::io::Error| format!("{}: {why}", file.display());
    let folder = file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder).map_err(failed)?;
    let _lock = Lock::on(&file)?;
    let mut settings = match read(&file)? {
        Some(text) => {
            serde_json::from_str(&text).map_err(|why| format!("{}: {why}", file.display()))?
        }
        None => json!({}),
    };
    let project = settings
        .as_object_mut()
        .map(|all| all.entry("projects").or_insert(json!({})))
        .and_then(Value::as_object_mut)
        .map(|projects| projects.entry(record.key.clone()).or_insert(json!({})))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("{} has another shape than VEGA knows", file.display()))?;
    project.insert(TRUSTED.to_owned(), json!(true));
    let mut fresh = tempfile::NamedTempFile::new_in(folder).map_err(failed)?;
    serde_json::to_writer_pretty(&mut fresh, &settings).map_err(|why| why.to_string())?;
    fresh.as_file().sync_all().map_err(failed)?;
    fresh.persist(&file).map_err(|why| failed(why.error))?;
    Ok(())
}

fn task_named(client: &Client, name: &str) -> Result<Task, String> {
    let tasks = client.tasks().map_err(|why| why.to_string())?;
    let found = tasks.into_iter().find(|task| task.name() == name);
    found.ok_or_else(|| "Fleet no longer has this worker".to_owned())
}

pub fn give(client: &Client, name: &str, shown: &AskedTrust) -> Result<(), String> {
    let task = task_named(client, name)?;
    let checker = Checker::new(client)?;
    let verdict = checker.of_task(&task)?;
    if asked_by(&task, Some(&verdict)).as_ref() != Some(shown) {
        return Err("this worker no longer asks for that: look again".to_owned());
    }
    if let Verdict::Untrusted(folders) = verdict {
        for one in &folders {
            let record = one.lasting.as_ref();
            keep(record.ok_or("this agent keeps no lasting yes: answer in its session")?)?;
        }
        if checker.of_task(&task)? != Verdict::Trusted {
            return Err("the agent's settings did not keep it: try again".to_owned());
        }
    }
    let task = task_named(client, name)?;
    let goes_on = if !may_wait_for_trust(&task) {
        Ok(())
    } else if is_held_for_trust(&task) {
        client.release(name, NEEDS_LABEL, AFTER_LABEL)
    } else {
        client.restart(name)
    };
    goes_on.map_err(|why| why.to_string())
}

pub fn find_who_asks(client: &Client, tasks: &[Task], parent: &str, board: &mut Board) {
    let checker = Checker::new(client).ok();
    for task in tasks {
        let is_in_the_crew = board.crew().any(|one| one.name() == task.name());
        let by = task.metadata.labels.get(BY_LABEL);
        let is_a_run_of_ours = by.is_some_and(|by| by == parent) && task.name() != parent;
        if !is_in_the_crew && !is_a_run_of_ours {
            continue;
        }
        if !may_wait_for_trust(task) {
            continue;
        }
        let verdict = checker.as_ref().and_then(|one| one.of_task(task).ok());
        let Some(asked) = asked_by(task, verdict.as_ref()) else {
            continue;
        };
        board.asks_for_trust.insert(task.name().to_owned(), asked);
        if !is_in_the_crew {
            board.workers.push(task.clone());
        }
    }
}

#[derive(Default)]
struct Findings {
    blocks: bool,
    lines: Vec<String>,
}

fn untrusted_line(name: &str, folders: &[Untrusted]) -> String {
    let named: Vec<&str> = folders.iter().map(|one| one.folder.as_str()).collect();
    let whose = folders.first().map_or_else(String::new, |one| {
        format!("{} (harness {})", one.agent, one.harness)
    });
    let records: Vec<String> = folders
        .iter()
        .map(|one| format!("\n  A lasting yes is {}.", one.record))
        .collect();
    format!(
        "{name}: {whose} does not trust {}{}",
        named.join(" and "),
        records.concat()
    )
}

pub fn dispatch(client: &Client, file: &str, create_only: bool) -> Result<String, String> {
    let text = if file == "-" {
        std::io::read_to_string(std::io::stdin())
    } else {
        fs::read_to_string(file)
    };
    let text = text.map_err(|why| format!("{file}: {why}"))?;
    let resource: Value = serde_json::from_str(&text).map_err(|why| format!("{file}: {why}"))?;
    let findings = Checker::new(client)?.findings(&workers_of(&resource)?);
    let said = findings.lines.join("\n");
    if findings.blocks {
        return Err(format!(
            "Nothing was started, and nothing was given to Fleet.\n{said}\n{WHAT_TRUST_ALLOWS} {NEXT_STEP}"
        ));
    }
    client
        .apply_as(&resource, create_only)
        .map_err(|why| why.to_string())?;
    Ok(if said.is_empty() {
        "Given to Fleet.".to_owned()
    } else {
        format!("Given to Fleet.\n{said}\n{WHAT_TRUST_ALLOWS}")
    })
}

pub fn schedules(client: &Client, vega: &str) -> Result<String, String> {
    let jobs = client.cron_tasks().map_err(|why| why.to_string())?;
    let is_ours = |job: &&Value| {
        let by = &job["spec"]["template"]["metadata"]["labels"][BY_LABEL];
        by.as_str().is_none_or(|by| by == vega)
    };
    let ours: Vec<Value> = jobs.iter().filter(is_ours).cloned().collect();
    let findings = Checker::new(client)?.findings(&workers_of(&json!(ours))?);
    Ok(if findings.lines.is_empty() {
        "Every scheduled job runs in folders that its agent trusts.".to_owned()
    } else {
        format!(
            "{}\n{WHAT_TRUST_ALLOWS} {NEXT_STEP}",
            findings.lines.join("\n")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_windows_is_written_as_fleet_writes_it() {
        assert_eq!(windows_path("/C:/work/app.git"), r"C:\work\app.git");
        assert_eq!(windows_path("//server/share/app"), r"\\server\share\app");
    }
}
