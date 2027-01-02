#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(30);
const WEBRTC: &str = if cfg!(target_os = "macos") {
    "/s/token/webrtc-function"
} else {
    "/s/token/webrtc-undefined"
};
const TIME_TO_ESCAPE: Duration = Duration::from_secs(2);
const PAGE: &str = r#"<!DOCTYPE html><title>stand-in</title><script>
new Image().src = "webrtc-" + typeof window.RTCPeerConnection;
setTimeout(() => { location.href = "http://localhost:PORT/outside"; }, 200);
</script>"#;

struct Served {
    url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

fn serve(status: &'static str) -> Served {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let Some(path) = line.split(' ').nth(1) else {
                continue;
            };
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
                header.clear();
            }
            kept.lock().expect("the record").push(path.to_owned());
            let body = PAGE.replace("PORT", &port.to_string());
            let _ = write!(
                &stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Served {
        url: format!("http://127.0.0.1:{port}/s/token/"),
        asked,
    }
}

impl Served {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("the record").clone()
    }

    fn until(&self, path: &str) {
        let start = Instant::now();
        while !self.asked().iter().any(|asked| asked == path) {
            assert!(start.elapsed() < PATIENCE, "{path}: {:?}", self.asked());
            thread::sleep(Duration::from_millis(50));
        }
    }
}

struct Window(Child);

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn open(home: &Path) -> Window {
    let child = Command::new(env!("CARGO_BIN_EXE_vega-window"))
        .env("VEGA_HOME", home)
        .env("VEGA_BIN", home.join("no-vega"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("GDK_BACKEND", "x11")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("VEGA_TASK")
        .stdin(Stdio::null())
        .spawn()
        .expect("the window starts");
    Window(child)
}

#[test]
fn the_window_follows_vega_and_leaves_it_for_nothing_else() {
    let home = tempfile::tempdir().expect("a home");
    let address = home.path().join("window-url");
    let mut window = open(home.path());
    let first = serve("200 OK");
    fs::write(&address, format!("{}\n", first.url)).expect("the address");
    first.until(WEBRTC);
    thread::sleep(TIME_TO_ESCAPE);
    assert!(!first.asked().contains(&"/outside".to_owned()));

    let second = serve("200 OK");
    fs::write(&address, &second.url).expect("VEGA started again");
    second.until("/s/token/");
    let ended = window.0.try_wait().expect("the window is followed");
    assert!(ended.is_none(), "{ended:?}");
}

#[test]
fn another_program_on_the_old_address_is_not_vega_and_vega_is_started() {
    let home = tempfile::tempdir().expect("a home");
    let stranger = serve("404 Not Found");
    fs::write(home.path().join("window-url"), &stranger.url).expect("the old address");
    let woken = home.path().join("woken");
    let ended = home.path().join("ended");
    let vega = home.path().join("no-vega");
    let script = format!(
        "#!/bin/sh\necho \"$@\" > {}\ncat\ntouch {}\n",
        woken.display(),
        ended.display()
    );
    fs::write(&vega, script).expect("a stand-in for vega");
    fs::set_permissions(&vega, fs::Permissions::from_mode(0o700)).expect("it may run");
    let window = open(home.path());
    let start = Instant::now();
    while !fs::read_to_string(&woken).is_ok_and(|asked| asked.ends_with('\n')) {
        assert!(start.elapsed() < PATIENCE, "vega was not started");
        thread::sleep(Duration::from_millis(50));
    }
    let asked = fs::read_to_string(&woken).expect("how vega was started");
    assert_eq!(asked, "start --for-window --task vega\n");
    thread::sleep(TIME_TO_ESCAPE);
    let shown = |path: &String| path.contains("webrtc");
    assert!(
        !stranger.asked().iter().any(shown),
        "{:?}",
        stranger.asked()
    );
    assert!(!ended.exists(), "it runs as long as its window");
    drop(window);
    let start = Instant::now();
    while !ended.exists() {
        assert!(start.elapsed() < PATIENCE, "it outlived its window");
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_window_from_the_dock_finds_vega_and_the_path_of_the_login_shell() {
    let home = tempfile::tempdir().expect("a home");
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin).expect("the folder");
    let vega = bin.join("vega");
    fs::write(
        &vega,
        "#!/bin/sh\necho \"$PATH $@\" >\"$HOME/woken\"\ncat\n",
    )
    .expect("a stand-in");
    fs::set_permissions(&vega, fs::Permissions::from_mode(0o700)).expect("it may run");
    fs::write(
        home.path().join(".zprofile"),
        "export PATH=\"$PATH:/from/the/profile\"\n",
    )
    .expect("a profile");
    let child = Command::new(env!("CARGO_BIN_EXE_vega-window"))
        .args(["--task", "vega-next"])
        .env_clear()
        .env("HOME", home.path())
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .stdin(Stdio::null())
        .spawn()
        .expect("the window starts");
    let _window = Window(child);
    let woken = home.path().join("woken");
    let start = Instant::now();
    while !fs::read_to_string(&woken).is_ok_and(|asked| asked.ends_with('\n')) {
        assert!(start.elapsed() < PATIENCE, "vega was not started");
        thread::sleep(Duration::from_millis(50));
    }
    let asked = fs::read_to_string(&woken).expect("how vega was started");
    assert!(
        asked.ends_with(":/from/the/profile start --for-window --task vega-next\n"),
        "{asked}"
    );
}

#[test]
fn a_wrong_call_says_how_to_call_it() {
    let run = Command::new(env!("CARGO_BIN_EXE_vega-window"))
        .arg("--what")
        .output()
        .expect("it runs");
    assert_eq!(run.status.code(), Some(2));
    let why = String::from_utf8_lossy(&run.stderr);
    assert!(why.contains("usage: vega-window"), "{why}");
}

#[cfg(target_os = "linux")]
mod through_wsl {
    use std::os::unix::fs::symlink;

    use super::*;

    const WSL: &str = r#"#!/bin/sh
[ "$1" = -e ] || exit 9
shift
exec env BASHOPTS=xpg_echo "$@"
"#;
    const AS_WINDOWS_NAMES_IT: &str = r"wsl.localhost\Ubuntu";
    const WSLPATH: &str = r#"#!/bin/sh
[ "$1" = -w ] && printf '%s\n' "$HOME/wsl.localhost\\Ubuntu${2#"$HOME"}"
"#;
    const VEGA: &str = r#"#!/bin/sh
[ "$1" = start ] || exit 1
echo "$@" >>"$HOME/ran"
home=${VEGA_HOME:-$HOME/.config/vega/tasks/vega-next}
mkdir -p "$home"
cp "$HOME/address" "$home/window-url"
"#;
    const RELEASE: &str = r#"set -e
name=vega-v9.9.9-$(uname -m)-unknown-linux-musl
files=releases/download/v9.9.9
mkdir -p "$files" "$name/workspace"
cp vega "$name/vega"
tar -czf "$files/$name.tar.gz" "$name"
(cd "$files" && sha256sum "$name.tar.gz" >vega-v9.9.9-sha256sums.txt)
echo '<link href="https://example.test/releases/tag/v9.9.9"/>' >releases.atom
"#;

    fn program(file: &Path, script: &str) {
        fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        fs::write(file, script).expect("a program");
        fs::set_permissions(file, fs::Permissions::from_mode(0o700)).expect("it may run");
    }

    fn open_through_wsl(home: &Path) -> Window {
        let child = Command::new(env!("CARGO_BIN_EXE_vega-window"))
            .args(["--task", "vega-next"])
            .env("VEGA_WSL", home.join("wsl"))
            .env("HOME", home)
            .env("GDK_BACKEND", "x11")
            .env_remove("VEGA_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .spawn()
            .expect("the window starts");
        Window(child)
    }

    fn linux_with(home: &Path, profile: &[u8]) {
        program(&home.join("wsl"), WSL);
        program(&home.join("tools/wslpath"), WSLPATH);
        symlink(home, home.join(AS_WINDOWS_NAMES_IT)).expect("the home as Windows sees it");
        let mut lines = b"PATH=$HOME/tools:$PATH\n".to_vec();
        lines.extend(profile);
        fs::write(home.join(".profile"), lines).expect("a profile");
    }

    #[test]
    fn a_window_outside_wsl_installs_vega_there_once_and_shows_it() {
        let folder = tempfile::tempdir().expect("a folder");
        let home = folder.path().join("ada");
        let at = |name: &str| home.join(name);
        program(&folder.path().join("vega"), VEGA);
        let released = Command::new("sh")
            .args(["-c", RELEASE])
            .current_dir(folder.path())
            .status()
            .expect("a release");
        assert!(released.success());
        let releases = folder.path().join("releases");
        let profile = format!("export VEGA_RELEASES='file://{}'\n", releases.display());
        linux_with(&home, profile.as_bytes());
        let served = serve("200 OK");
        fs::write(at("address"), &served.url).expect("the address");
        let window = open_through_wsl(&home);
        served.until(WEBRTC);
        assert!(at(".local/share/vega-next/workspace").is_dir());
        drop(window);

        fs::remove_dir_all(&releases).expect("no second download");
        let address_of_the_ended_vega = at(".config/vega/tasks/vega-next/window-url");
        fs::remove_file(address_of_the_ended_vega).expect("it was written");
        let again = serve("200 OK");
        fs::write(at("address"), &again.url).expect("VEGA started again");
        let _window = open_through_wsl(&home);
        again.until(WEBRTC);
        let ran = fs::read_to_string(at("ran")).expect("how vega was started");
        let line = "start --for-window --task vega-next\n";
        assert_eq!(ran, line.repeat(2));
    }

    #[test]
    fn whatever_the_login_profile_does_the_window_finds_vega() {
        let profiles: [&[u8]; 4] = [
            b"printf 'no line end'\n",
            b"printf '\\033]0;a title\\007'\n",
            b"printf 'caf\\351\\n'\n",
            b"export VEGA_HOME=$HOME/elsewhere\n",
        ];
        for profile in profiles {
            let home = tempfile::tempdir().expect("a home");
            linux_with(home.path(), profile);
            program(&home.path().join(".local/bin/vega"), VEGA);
            let served = serve("200 OK");
            fs::write(home.path().join("address"), &served.url).expect("the address");
            let _window = open_through_wsl(home.path());
            served.until(WEBRTC);
        }
    }
}
