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
fn seed_and_unknown_options_are_refused_plainly() {
    let (code, out, err) = vega(&["seed"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.contains("fake runtime"), "{err}");
    let (code, _, err) = vega(&["--look", "rail"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("unknown option: --look"), "{err}");
    let (code, _, err) = vega(&["--agent"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("--agent needs a value"), "{err}");
}

#[test]
fn vega_alone_says_its_commands_and_the_old_ones_say_where_they_went() {
    let (code, out, err) = vega(&[]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(
        err.contains("Commands: start, serve, setup, remove, set,"),
        "{err}"
    );
    let gone: [&[&str]; 5] = [
        &["run"],
        &["open"],
        &["logo"],
        &["--quiet", "run"],
        &["--still", "logo"],
    ];
    for gone in gone {
        let (code, _, err) = vega(gone);
        assert_eq!(code, Some(2));
        assert!(err.contains("went with VEGA's terminal screen"), "{err}");
        assert!(err.contains("vega.toml"), "{err}");
    }
}

#[test]
fn setup_lists_what_is_missing_and_changes_nothing_when_nobody_can_answer() {
    let (code, out, err) = vega(&["setup"]);
    assert_eq!(code, Some(2), "{out}");
    assert!(out.contains("missing  "), "{out}");
    assert!(!out.contains("Do it now?"), "{out}");
    assert!(!err.is_empty());
}

#[test]
fn serve_without_fleet_says_so_and_leaves_no_address() {
    let (code, _, err) = vega(&["serve"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("Fleet did not answer"), "{err}");
}
