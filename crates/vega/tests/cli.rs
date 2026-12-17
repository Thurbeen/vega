use std::process::Command;

fn vega(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_vega"))
        .args(args)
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
