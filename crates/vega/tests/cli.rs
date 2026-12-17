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
fn open_repeats_why_fleet_cannot_open_vega_and_starts_nothing() {
    let (code, out, err) = vega(&["open"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(
        err.starts_with("vega: the fleet program could not be started"),
        "{err}"
    );
}

#[test]
fn logo_shows_the_one_mark_still_when_no_terminal_reads_it() {
    let (code, out, err) = vega(&["logo"]);
    assert_eq!(code, Some(0), "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(&lines[..3], ["", "  FORGE  ", ""], "{out}");
    let large = vega::logo::render(
        vega::logo::Size::Large,
        vega::logo::STILL_FRAME,
        vega::logo::State::Calm,
        vega::logo::Depth::Plain,
    );
    assert_eq!(lines.len(), 3 + large.len() + 1, "{out}");
    for (shown, line) in lines[3..].iter().zip(&large) {
        assert_eq!(*shown, format!("  {line}"));
    }
    assert!(!out.contains('\u{1b}'), "{out:?}");

    let (_, sizes, _) = vega(&["logo", "forge", "sizes"]);
    assert!(
        sizes.starts_with(&out) && sizes.contains("◆ V E G A"),
        "{sizes}"
    );

    let (code, svg, _) = vega(&["logo", "svg"]);
    assert_eq!(code, Some(0));
    assert_eq!(
        svg.trim_end_matches('\n'),
        vega::logo::svg(&vega::logo::REFERENCE, false)
    );
    let (_, moving, _) = vega(&["logo", "svg", "forge", "animated"]);
    assert_eq!(
        moving.trim_end_matches('\n'),
        vega::logo::svg(&vega::logo::REFERENCE, true)
    );

    let (code, out, err) = vega(&["logo", "signal"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.contains("VEGA has one mark"), "{err}");
}
