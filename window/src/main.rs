#![cfg_attr(windows, windows_subsystem = "windows")]

mod wsl;

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use tauri::webview::NewWindowResponse;
use tauri::{Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use vega::desk::ADDRESS_FILE;
use vega::{paths, web};

const LOOK_AGAIN: Duration = Duration::from_millis(400);
const USAGE: &str = "usage: vega-window [--task NAME]";
#[cfg(windows)]
const OPENER: &str = "explorer";
#[cfg(target_os = "macos")]
const OPENER: &str = "open";
#[cfg(not(any(windows, target_os = "macos")))]
const OPENER: &str = "xdg-open";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn task_asked(args: &[String]) -> Result<Option<String>, String> {
    match args {
        [] => Ok(None),
        [flag, task] if flag == "--task" => Ok(Some(task.clone())),
        _ => Err(USAGE.to_owned()),
    }
}

fn is_page(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    url.scheme() == "http" && host.ends_with(".localhost") && !host.starts_with("tauri.")
}

fn stays_inside(url: &Url) -> bool {
    matches!(url.scheme(), "tauri" | "about" | "blob" | "data")
}

fn is_vega(url: &Url) -> bool {
    url.scheme() == "http" && url.host_str() == Some("127.0.0.1")
}

fn may_show(url: &Url) -> bool {
    let own = stays_inside(url) || url.host_str() == Some("tauri.localhost");
    own || is_vega(url) || is_page(url)
}

fn open_outside(url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        let _ = Command::new(OPENER).arg(url.as_str()).spawn();
    }
}

fn address(file: &Path) -> Option<Url> {
    let url = web::address_that_answers(file)?;
    Url::parse(&url).ok().filter(is_vega)
}

fn chosen_program() -> Option<OsString> {
    let beside = || {
        if cfg!(windows) {
            return None;
        }
        let vega = std::env::current_exe()
            .ok()?
            .with_file_name(format!("vega{}", std::env::consts::EXE_SUFFIX));
        vega.is_file().then(|| vega.into_os_string())
    };
    let in_home = || {
        let vega = std::env::home_dir()?.join(".local/bin/vega");
        (cfg!(target_os = "macos") && vega.is_file()).then(|| vega.into_os_string())
    };
    std::env::var_os("VEGA_BIN")
        .or_else(beside)
        .or_else(in_home)
}

fn wsl() -> Option<OsString> {
    let usual = || (cfg!(windows) && chosen_program().is_none()).then(|| "wsl.exe".into());
    std::env::var_os("VEGA_WSL").or_else(usual)
}

#[cfg(not(target_os = "macos"))]
fn vega_that_starts(program: &OsStr, task: &str) -> Command {
    let mut vega = Command::new(program);
    vega.args(["start", "--for-window", "--task", task]);
    vega
}

#[cfg(target_os = "macos")]
fn vega_that_starts(program: &OsStr, task: &str) -> Command {
    let quoted = program.to_string_lossy().replace('\'', r"'\''");
    let shell = env("SHELL").unwrap_or_else(|| "/bin/zsh".to_owned());
    let mut login_shell = Command::new(shell);
    login_shell.arg("-lc").arg(format!(
        "exec '{quoted}' start --for-window --task '{task}'"
    ));
    login_shell
}

fn start(task: &str) -> Result<(), String> {
    let program = chosen_program().unwrap_or_else(|| "vega".into());
    let mut vega = vega_that_starts(&program, task)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| {
            let program = program.to_string_lossy();
            format!("The program {program} could not be started: {why}")
        })?;
    let _open_as_long_as_this_window = vega.stdin.take();
    let mut why = String::new();
    if let Some(mut words) = vega.stderr.take() {
        let _ = words.read_to_string(&mut why);
    }
    match vega.wait() {
        Ok(ended) if ended.success() => Ok(()),
        _ => Err(why.trim().to_owned()),
    }
}

fn as_fragment(why: &str) -> String {
    why.replace('%', "%25").replace('\n', "%0A")
}

fn explain(window: &WebviewWindow, why: &str) {
    while let Ok(mut page) = window.url() {
        if page.scheme() != "about" {
            page.set_fragment(Some(&as_fragment(why)));
            let _ = window.navigate(page);
            return;
        }
        thread::sleep(LOOK_AGAIN);
    }
}

fn follow(window: &WebviewWindow, file: &Path, trouble: &Receiver<String>) {
    let mut shown = None;
    loop {
        let written = std::fs::read_to_string(file).ok();
        if written != shown
            && let Some(url) = address(file)
        {
            let _ = window.navigate(url);
            shown = written;
        }
        if let (None, Ok(why)) = (&shown, trouble.try_recv()) {
            explain(window, &why);
        }
        thread::sleep(LOOK_AGAIN);
    }
}

#[cfg(target_os = "linux")]
fn without_webrtc(window: &WebviewWindow) -> tauri::Result<()> {
    use webkit2gtk::{SettingsExt, WebViewExt};
    window.with_webview(|webview| {
        if let Some(settings) = WebViewExt::settings(&webview.inner()) {
            settings.set_enable_webrtc(false);
        }
    })
}

#[cfg(not(target_os = "linux"))]
fn without_webrtc(_window: &WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

fn open_vega(window: &WebviewWindow, task: &str, here: Option<PathBuf>) -> Result<(), String> {
    let (tell, trouble) = mpsc::channel();
    let show = |file: PathBuf| {
        let window = window.clone();
        thread::spawn(move || follow(&window, &file, &trouble));
    };
    let ended = if let Some(wsl) = wsl() {
        let vega = wsl::Vega::start(&wsl, task)?;
        show(vega.address.clone());
        vega.wait()
    } else {
        show(here.ok_or("VEGA's home is unknown: set VEGA_HOME")?);
        start(task)
    };
    if let Err(why) = ended {
        let _ = tell.send(why);
    }
    Ok(())
}

fn run(task: String, here: Option<PathBuf>) -> tauri::Result<()> {
    tauri::Builder::default()
        .setup(move |app| {
            let title = if task == paths::DEFAULT_TASK {
                "VEGA".to_owned()
            } else {
                format!("VEGA · {task}")
            };
            let window = WebviewWindowBuilder::new(app, "vega", WebviewUrl::default())
                .title(title)
                .inner_size(1180.0, 820.0)
                .min_inner_size(360.0, 480.0)
                .disable_drag_drop_handler()
                .on_navigation(may_show)
                .on_new_window(|url, _| {
                    open_outside(&url);
                    NewWindowResponse::Deny
                })
                .build()?;
            without_webrtc(&window)?;
            thread::spawn(move || {
                if let Err(why) = open_vega(&window, &task, here) {
                    explain(&window, &why);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let started = task_asked(&args)
        .and_then(|asked| paths::task_name(None, asked.or_else(|| env("VEGA_TASK"))))
        .and_then(|task| {
            let home = paths::vega_home(&env, cfg!(windows), &task);
            run(task, home.map(|home| home.join(ADDRESS_FILE))).map_err(|why| why.to_string())
        });
    match started {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("vega-window: {why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_keeps_its_lines_in_the_address() {
        let mut page = Url::parse("tauri://localhost/index.html").expect("an address");
        page.set_fragment(Some(&as_fragment("run:\nwsl --install 100%")));
        assert_eq!(page.fragment(), Some("run:%0Awsl%20--install%20100%25"));
    }
}
