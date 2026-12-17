use std::process::Command;

fn vega(args: &[&str]) -> (Option<i32>, String, String) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(args)
        .env("VEGA_HOME", dir.path().join("home"))
        .env("FLEET_CONFIG", dir.path().join("fleet.toml"))
        .env("FLEET_BIN", dir.path().join("no-such-fleet"))
        .env_remove("FLEET_TASK")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the vega binary runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn it_says_its_version() {
    let (code, out, _) = vega(&["version"]);
    assert_eq!(code, Some(0));
    assert_eq!(out.trim_end(), format!("vega {}", vega::version()));
}

#[test]
fn an_unknown_command_is_refused_on_stderr() {
    let (code, out, err) = vega(&["launch"]);
    assert_eq!(code, Some(2));
    assert!(out.is_empty());
    assert!(err.contains("unknown command: launch"), "{err}");
}

#[test]
fn where_says_in_one_sentence_what_this_window_is() {
    let (code, out, err) = vega(&["where"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(
        out.starts_with("Fleet did not answer, so VEGA cannot be opened:"),
        "{out}"
    );
    assert_eq!(out.trim_end().lines().count(), 1);
}

#[test]
fn seed_and_unknown_options_and_later_parts_are_refused_plainly() {
    let (code, out, err) = vega(&["seed"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.contains("fake runtime"), "{err}");
    let (code, _, err) = vega(&["--look", "rail"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("unknown option: --look"), "{err}");
    let (code, _, err) = vega(&["--agent"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("--agent needs a value"), "{err}");
    let (code, _, err) = vega(&["open"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("later part"), "{err}");
}
