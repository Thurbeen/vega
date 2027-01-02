#![allow(dead_code)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::json;
use vega::checks::SCRATCH_STORE;
use vega::core::Programs;
use vega::fleet::{Client, Task};

pub const PATIENCE: Duration = Duration::from_secs(90);
pub const PACE: Duration = Duration::from_millis(20);
pub const REAL_STORE: &str = "version = 1\n[data]\ndir = \"data\"\n";

pub fn fleet_bin() -> OsString {
    std::env::var_os("FLEET_BIN")
        .expect("Set FLEET_BIN to a Fleet v3 binary; integration is required")
}

pub fn test_agent() -> PathBuf {
    env!("CARGO_BIN_EXE_vega-test-agent").into()
}

pub const TERMINAL: &str = if cfg!(target_os = "macos") {
    "open"
} else {
    "x-terminal-emulator"
};
pub const ADAPTER: &str = "claude-agent-acp";

pub fn stand_in_named(dir: &std::path::Path, name: &str) -> PathBuf {
    let copy = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if !copy.exists() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(test_agent(), &copy).expect("the stand-in is linked");
        #[cfg(not(unix))]
        fs::copy(test_agent(), &copy).expect("the stand-in is copied");
    }
    copy
}

pub fn scripted_claude(programs: &mut BTreeMap<String, PathBuf>) {
    for name in ["claude", ADAPTER] {
        programs.insert(name.to_owned(), test_agent());
    }
}

pub struct Scene {
    pub dir: tempfile::TempDir,
    pub client: Arc<Client>,
}

pub fn scene_on(config: &str, bin: Option<OsString>) -> Scene {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("fleet").join("fleet.toml");
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
    fs::write(&path, config).expect("the config is written");
    let client = Arc::new(Client::new(&path, bin).expect("a client"));
    Scene { dir, client }
}

pub fn bare_scene() -> Scene {
    scene_on(SCRATCH_STORE, Some("no-such-fleet-program".into()))
}

pub fn scene() -> Scene {
    let scene = scene_on(SCRATCH_STORE, Some(fleet_bin()));
    scene
        .client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": {"name": "vega"},
            "spec": {"harness": "claude", "brief": "You are VEGA (scratch store of a test).", "workspace": [], "dispatch": true}}))
        .expect("the Task vega is applied");
    scene.client.reconcile().expect("the store reconciles");
    scene
}

impl Scene {
    pub fn home(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn fleet(&self, args: &[&str]) -> String {
        let out = std::process::Command::new(fleet_bin())
            .arg("--config")
            .arg(self.client.config())
            .args(args)
            .output()
            .expect("fleet runs");
        assert!(out.status.success(), "fleet {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

pub fn programs() -> Programs {
    let mut programs = Programs::default();
    scripted_claude(&mut programs.named);
    programs
}

pub fn soon<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < deadline, "never saw {what}");
        thread::sleep(PACE);
    }
}

pub fn worker(name: &str, more: serde_json::Value) -> Task {
    let mut task = json!({"metadata": {"name": name, "uid": format!("u-{name}"),
            "labels": {"gateway.fleet.dev/parent": "vega"}},
        "spec": {"dispatch": true}, "status": {"sessionState": "Busy"}});
    for (field, value) in more.as_object().into_iter().flatten() {
        task["status"][field] = value.clone();
    }
    serde_json::from_value(task).expect("a Task")
}

pub struct Reply {
    pub status: u16,
    pub head: String,
    pub body: String,
}

pub fn page(url: &str, method: &str, route: &str, body: &str) -> Option<Reply> {
    let rest = url.strip_prefix("http://")?;
    let (host, base) = rest.split_once('/')?;
    let mut stream = TcpStream::connect(host).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    let request = format!(
        "{method} /{base}{route} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut all = Vec::new();
    stream.read_to_end(&mut all).ok()?;
    let all = String::from_utf8_lossy(&all).into_owned();
    let (head, body) = all.split_once("\r\n\r\n")?;
    Some(Reply {
        status: head.split(' ').nth(1)?.parse().ok()?,
        head: head.to_owned(),
        body: body.to_owned(),
    })
}

pub fn write_settled(file: &Path, text: &str) {
    fs::write(file, text).expect("a file of the worker");
    let before = SystemTime::now() - Duration::from_secs(60);
    let file = File::options().write(true).open(file).expect("the file");
    file.set_modified(before).expect("the file is older");
}

pub fn plan_folder(scene: &Scene, task: &str) -> PathBuf {
    let folder = scene.client.scratch_workspace(task);
    fs::create_dir_all(&folder).expect("the Task's folder");
    folder
}
