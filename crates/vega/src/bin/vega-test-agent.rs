use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let say = |line: &str| -> io::Result<()> {
        let mut out = io::stdout().lock();
        writeln!(out, "{line}")?;
        out.flush()
    };
    if std::env::args().nth(2).as_deref() == Some("status") {
        let out = std::env::current_exe()?
            .file_stem()
            .is_some_and(|name| name.to_string_lossy().starts_with("signed-out"));
        std::process::exit(i32::from(out));
    }
    if std::env::args().nth(1).as_deref() == Some("exec") {
        std::thread::sleep(std::time::Duration::from_secs(30));
        return Ok(());
    }
    if std::env::var_os("VEGA_TEST_DIES").is_some() {
        eprintln!("not signed in: run the agent's own login");
        std::process::exit(3);
    }
    let _first = lines.next().transpose()?;
    say(
        r#"{"type":"system","subtype":"init","session_id":"s-1","model":"m","permissionMode":"default"}"#,
    )?;
    say(
        r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"hello "}}}"#,
    )?;
    if std::env::var_os("VEGA_TEST_ASKS").is_some() {
        let ask = r#"{"questions":[{"question":"Which format should the export write?","header":"Format","multiSelect":false,"options":[{"label":"JSON (Recommended)","description":"One file, easy to diff"},{"label":"CSV","description":"Opens in a spreadsheet"},{"label":"Parquet","description":"Compact, for large tables"}]}]}"#;
        say(&format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","name":"AskUserQuestion","input":{ask}}}]}}}}"#
        ))?;
        say(&format!(
            r#"{{"type":"control_request","request_id":"r-1","request":{{"subtype":"can_use_tool","tool_name":"AskUserQuestion","input":{ask}}}}}"#
        ))?;
    } else {
        say(
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"touch x"}}]}}"#,
        )?;
        say(
            r#"{"type":"control_request","request_id":"r-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"touch x"}}}"#,
        )?;
    }
    let answer = lines.next().transpose()?.unwrap_or_default();
    if let Some(out) = std::env::var_os("VEGA_TEST_OUT") {
        std::fs::write(
            out,
            format!(
                "{answer}\n{}\n",
                std::env::args().skip(1).collect::<Vec<_>>().join(" ")
            ),
        )?;
    }
    say(
        r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"done"}}}"#,
    )?;
    say(r#"{"type":"future_message_kind","anything":1}"#)?;
    say(r#"{"type":"result","subtype":"success","is_error":false,"session_id":"s-1"}"#)
}
