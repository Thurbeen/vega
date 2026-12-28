#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

use tauri::webview::NewWindowResponse;
use tauri::{Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use vega::desk::ADDRESS_FILE;
use vega::paths;

const LOOK_AGAIN: Duration = Duration::from_millis(400);
const ANSWERS_WITHIN: Duration = Duration::from_millis(500);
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
    let written = std::fs::read_to_string(file).ok()?;
    let url = Url::parse(written.trim()).ok().filter(is_vega)?;
    serves(&url).then_some(url)
}

fn serves(url: &Url) -> bool {
    let answer = || -> Option<[u8; 12]> {
        let port = url.port()?;
        let at = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = TcpStream::connect_timeout(&at, ANSWERS_WITHIN).ok()?;
        stream.set_read_timeout(Some(ANSWERS_WITHIN)).ok()?;
        let path = url.path();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .ok()?;
        let mut status = [0; 12];
        stream.read_exact(&mut status).ok()?;
        Some(status)
    };
    answer().is_some_and(|status| &status == b"HTTP/1.1 200")
}

fn wake(task: &str) -> Result<(), String> {
    let program = std::env::var_os("FLEET_BIN").unwrap_or_else(|| "fleet".into());
    let asked = Command::new(program)
        .args(["attach", task, "--wake", "--json"])
        .stdin(Stdio::null())
        .output();
    match asked {
        Ok(answer) if answer.status.success() => Ok(()),
        Ok(answer) => {
            let why = String::from_utf8_lossy(&answer.stderr);
            Err(format!(
                "Fleet could not wake the Task {task}: {}",
                why.trim()
            ))
        }
        Err(why) => Err(format!(
            "Fleet could not be asked for the Task {task}: {why}"
        )),
    }
}

fn explain(window: &WebviewWindow, why: &str) {
    if let Ok(mut page) = window.url()
        && !is_vega(&page)
    {
        page.set_fragment(Some(&why.replace('%', "%25")));
        let _ = window.navigate(page);
    }
}

fn follow(window: &WebviewWindow, file: &Path) {
    let mut shown = None;
    loop {
        let written = std::fs::read_to_string(file).ok();
        if written != shown
            && let Some(url) = address(file)
        {
            let _ = window.navigate(url);
            shown = written;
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

fn run(task: String, file: PathBuf) -> tauri::Result<()> {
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
                .on_navigation(may_show)
                .on_new_window(|url, _| {
                    open_outside(&url);
                    NewWindowResponse::Deny
                })
                .build()?;
            without_webrtc(&window)?;
            if address(&file).is_none() {
                let window = window.clone();
                thread::spawn(move || {
                    if let Err(why) = wake(&task) {
                        explain(&window, &why);
                    }
                });
            }
            thread::spawn(move || follow(&window, &file));
            Ok(())
        })
        .run(tauri::generate_context!())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let started = task_asked(&args)
        .and_then(|asked| paths::task_name(None, asked.or_else(|| env("VEGA_TASK"))))
        .and_then(|task| {
            let home = paths::vega_home(&env, cfg!(windows), &task)
                .ok_or("VEGA's home is unknown: set VEGA_HOME")?;
            run(task, home.join(ADDRESS_FILE)).map_err(|why| why.to_string())
        });
    match started {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("vega-window: {why}");
            ExitCode::from(2)
        }
    }
}
