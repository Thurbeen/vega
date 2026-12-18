use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::json;
use vega::core::{self, Event, Options};

const PATIENCE: Duration = Duration::from_secs(20);

fn scripted(dir: &std::path::Path, env: &[(&str, &str)]) -> Options {
    let mut options = Options {
        dir: dir.to_owned(),
        model: "haiku".to_owned(),
        resume: "s-0".to_owned(),
        ..Options::default()
    };
    options.programs.insert(
        "claude".to_owned(),
        PathBuf::from(env!("CARGO_BIN_EXE_vega-test-agent")),
    );
    options.env = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    options
}

fn turn(allow: bool) -> (String, Vec<Event>) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("answer.json");
    let (mut agent, events) = core::start(
        "claude",
        scripted(dir.path(), &[("VEGA_TEST_OUT", &out.to_string_lossy())]),
    )
    .expect("the agent starts");
    assert_eq!(agent.name(), "claude");
    agent.send("hi").expect("the message is sent");
    let mut seen = Vec::new();
    loop {
        let event = events
            .recv_timeout(PATIENCE)
            .unwrap_or_else(|_| panic!("no result; saw {seen:?}"));
        if let Event::Permission { id, .. } = &event {
            agent.decide(id, allow).expect("the decision is sent");
            assert!(
                agent.decide(id, allow).is_err(),
                "one request was answered twice"
            );
        }
        let done = matches!(event, Event::Done { .. });
        seen.push(event);
        if done {
            break;
        }
    }
    assert_eq!(
        events.recv_timeout(PATIENCE),
        Ok(Event::Closed { why: String::new() })
    );
    (
        fs::read_to_string(out).expect("the scripted agent kept the answer"),
        seen,
    )
}

#[test]
fn a_claude_turn_streams_text_tools_and_a_permission_request() {
    let (answer, seen) = turn(true);
    assert_eq!(
        seen,
        [
            Event::Ready {
                session: "s-1".to_owned(),
                model: "m".to_owned(),
                mode: "default".to_owned()
            },
            Event::Text("hello ".to_owned()),
            Event::Tool {
                tool: "Bash".to_owned(),
                detail: "touch x".to_owned()
            },
            Event::Permission {
                id: "r-1".to_owned(),
                tool: "Bash".to_owned(),
                detail: "touch x".to_owned()
            },
            Event::Text("done".to_owned()),
            Event::Done {
                session: "s-1".to_owned()
            },
        ]
    );
    for part in [
        r#""behavior":"allow""#,
        r#""request_id":"r-1""#,
        r#""updatedInput":{"command":"touch x"}"#,
    ] {
        assert!(answer.contains(part), "{part} is missing from {answer}");
    }
    let flags = answer
        .lines()
        .nth(1)
        .expect("the flags the agent was started with");
    assert!(
        flags.starts_with("-p --input-format stream-json --output-format stream-json"),
        "{flags}"
    );
    assert!(
        flags.ends_with("--permission-prompt-tool stdio --resume s-0 --model haiku"),
        "{flags}"
    );
}

#[test]
fn a_denial_reaches_the_agent_as_a_denial() {
    let (answer, _) = turn(false);
    assert!(
        answer.contains(r#""behavior":"deny""#) && !answer.contains("allow"),
        "{answer}"
    );
}

#[test]
fn an_agent_that_dies_says_why() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut agent, events) =
        core::start("claude", scripted(dir.path(), &[("VEGA_TEST_DIES", "1")]))
            .expect("the agent starts");
    match events.recv_timeout(PATIENCE) {
        Ok(Event::Closed { why }) => assert!(why.contains("not signed in"), "{why}"),
        other => panic!("{other:?}"),
    }
    agent.close();
    let mut missing = scripted(dir.path(), &[]);
    missing
        .programs
        .insert("claude".to_owned(), PathBuf::from("no-such-agent-program"));
    assert!(core::start("claude", missing).is_err());
    assert!(matches!(
        core::start("gemini", Options::default()),
        Err(core::Error::Unknown(_))
    ));
}

#[test]
fn lines_of_claude_map_to_events_and_unknown_ones_are_ignored() {
    let asked = Mutex::new(HashMap::new());
    let parse = |line: &str| core::parse_claude(line.as_bytes(), &asked);
    assert_eq!(parse("not json"), []);
    assert_eq!(parse(r#"{"type":"system","subtype":"status"}"#), []);
    assert_eq!(
        parse(r#"{"type":"result","is_error":true,"result":"overloaded","session_id":"s"}"#),
        [Event::Failed {
            text: "overloaded".to_owned(),
            session: "s".to_owned()
        }]
    );
    let two = parse(
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"x"},{"type":"tool_use","name":"Read","input":{"file_path":"a.md","limit":5,"all":true}},{"type":"tool_use","name":"Odd","input":7}]}}"#,
    );
    assert_eq!(
        two,
        [
            Event::Tool {
                tool: "Read".to_owned(),
                detail: "a.md\nall: true\nlimit: 5".to_owned()
            },
            Event::Tool {
                tool: "Odd".to_owned(),
                detail: String::new()
            },
        ]
    );
    assert_eq!(
        core::tool_detail(&json!({"zeta": [1], "alpha": "b"})),
        "alpha: \"b\"\nzeta: [1]"
    );
}

#[test]
fn codex_events_map_to_the_same_interface() {
    let thread = Mutex::new(String::new());
    let seen: Vec<Event> = [
        r#"{"type":"thread.started","thread_id":"t-9"}"#,
        r#"{"type":"item.completed","item":{"type":"agent_message","text":"pong"}}"#,
        r#"{"type":"item.completed","item":{"type":"command_execution","command":"ls"}}"#,
        r#"{"type":"turn.failed","error":{"message":"model not supported"}}"#,
        r#"{"type":"turn.completed"}"#,
    ]
    .iter()
    .flat_map(|line| core::parse_codex(line.as_bytes(), &thread))
    .collect();
    assert_eq!(
        seen,
        [
            Event::Ready {
                session: "t-9".to_owned(),
                model: "codex default".to_owned(),
                mode: "sandbox read-only".to_owned()
            },
            Event::Text("pong".to_owned()),
            Event::Tool {
                tool: "shell".to_owned(),
                detail: "ls".to_owned()
            },
            Event::Failed {
                text: "model not supported".to_owned(),
                session: "t-9".to_owned()
            },
            Event::Done {
                session: "t-9".to_owned()
            },
        ]
    );
    let (mut agent, _events) =
        core::start("codex", Options::default()).expect("codex starts lazily");
    assert!(agent.decide("x", true).is_err());
}

#[test]
fn codex_takes_one_turn_at_a_time_and_closing_ends_it() {
    let mut options = Options::default();
    options.programs.insert(
        "codex".to_owned(),
        PathBuf::from(env!("CARGO_BIN_EXE_vega-test-agent")),
    );
    let (mut agent, events) = core::start("codex", options).expect("codex starts");
    assert!(matches!(
        events.recv_timeout(PATIENCE),
        Ok(Event::Ready { .. })
    ));
    agent.send("first").expect("the first turn starts");
    assert!(
        agent.send("second").is_err(),
        "a second turn started over a running one"
    );
    agent.close();
    match events.recv_timeout(PATIENCE) {
        Ok(Event::Failed { text, .. }) => assert!(text.contains("without finishing"), "{text}"),
        other => panic!("{other:?}"),
    }
    agent
        .send("third")
        .expect("a turn starts again after the first ended");
    agent.close();
}

#[test]
fn the_stand_in_holds_a_conversation_and_asks_before_it_acts() {
    let (mut agent, events) = core::start(
        "stand-in",
        Options {
            resume: "kept".to_owned(),
            ..Options::default()
        },
    )
    .expect("the stand-in starts");
    let next = || events.recv_timeout(PATIENCE).expect("an event");
    assert_eq!(
        next(),
        Event::Ready {
            session: "kept".to_owned(),
            model: "stand-in (no model)".to_owned(),
            mode: "default".to_owned()
        }
    );
    agent.send("please run the thing").expect("sent");
    assert_eq!(
        next(),
        Event::Tool {
            tool: "Bash".to_owned(),
            detail: "touch notes.txt".to_owned()
        }
    );
    assert_eq!(
        next(),
        Event::Permission {
            id: "p1".to_owned(),
            tool: "Bash".to_owned(),
            detail: "touch notes.txt".to_owned()
        }
    );
    agent.decide("p1", false).expect("decided");
    let mut said = String::new();
    loop {
        match next() {
            Event::Text(word) => said.push_str(&word),
            Event::Done { session } => {
                assert_eq!(session, "kept");
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(said, "Understood: denied, nothing ran. ");
}

#[test]
fn an_interrupt_reaches_claude_as_an_interrupt_request() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("answer.json");
    let (mut agent, events) = core::start(
        "claude",
        scripted(dir.path(), &[("VEGA_TEST_OUT", &out.to_string_lossy())]),
    )
    .expect("the agent starts");
    agent.send("hi").expect("the message is sent");
    loop {
        match events.recv_timeout(PATIENCE) {
            Ok(Event::Permission { .. }) => break,
            Ok(_) => {}
            Err(_) => panic!("no permission request"),
        }
    }
    agent.interrupt().expect("the interrupt is sent");
    while !matches!(
        events.recv_timeout(PATIENCE),
        Ok(Event::Done { .. }) | Err(_)
    ) {}
    let answer = fs::read_to_string(out).expect("the scripted agent kept the answer");
    let first: serde_json::Value =
        serde_json::from_str(answer.lines().next().unwrap_or_default()).expect("json");
    assert_eq!(first["type"], "control_request", "{answer}");
    assert_eq!(first["request"]["subtype"], "interrupt", "{answer}");
}
