mod support;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde_json::{Value, json};
use support::{ADAPTER, PATIENCE};
use vega::core::{self, Agent, Event, Options, Verdict};

fn scripted(dir: &Path, env: &[(&str, &str)]) -> Options {
    let mut options = Options {
        dir: dir.to_owned(),
        model: "haiku".to_owned(),
        mode: "default".to_owned(),
        system: "be brief".to_owned(),
        tools: vec!["Bash".to_owned()],
        resume: "s-1".to_owned(),
        ..Options::default()
    };
    support::scripted_claude(&mut options.programs.named);
    options.env = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    options
}

struct Talk {
    agent: Box<dyn Agent>,
    events: Receiver<Event>,
    out: PathBuf,
    _dir: tempfile::TempDir,
}

fn talk(env: &[(&str, &str)], change: impl FnOnce(&mut Options)) -> Talk {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("heard.jsonl");
    let mut options = scripted(dir.path(), env);
    let kept = out.to_string_lossy().into_owned();
    options.env.push(("VEGA_TEST_OUT".to_owned(), kept));
    change(&mut options);
    let (agent, events) = core::start("claude", options).expect("the agent starts");
    Talk {
        agent,
        events,
        out,
        _dir: dir,
    }
}

impl Talk {
    fn next(&self) -> Event {
        loop {
            let event = self.events.recv_timeout(PATIENCE).expect("an event");
            if !matches!(event, Event::Commands(_)) {
                return event;
            }
        }
    }

    fn until(&self, last: impl Fn(&Event) -> bool) -> Vec<Event> {
        let mut seen = Vec::new();
        while !seen.last().is_some_and(&last) {
            seen.push(self.next());
        }
        seen
    }

    fn end(self) -> Vec<Value> {
        drop(self.agent);
        assert_eq!(
            self.events.recv_timeout(PATIENCE),
            Err(RecvTimeoutError::Disconnected),
            "an agent VEGA closed itself was told as one that stopped"
        );
        fs::read_to_string(&self.out)
            .expect("the scripted agent kept what it heard")
            .lines()
            .map(|line| serde_json::from_str(line).expect("one JSON object per line"))
            .collect()
    }
}

fn asked(event: &Event) -> bool {
    matches!(event, Event::Permission { .. })
}

fn done(event: &Event) -> bool {
    matches!(event, Event::Done { .. })
}

fn sent<'a>(heard: &'a [Value], method: &str) -> &'a Value {
    let found = heard.iter().find(|message| message["method"] == method);
    &found.unwrap_or_else(|| panic!("no {method} in {heard:?}"))["params"]
}

fn asked_id(seen: &[Event]) -> String {
    match seen.last() {
        Some(Event::Permission { id, .. }) => id.clone(),
        _ => panic!("{seen:?}"),
    }
}

fn decided(verdict: Verdict, env: &[(&str, &str)]) -> (Vec<Value>, Vec<Event>) {
    let mut talk = talk(env, |_| {});
    assert_eq!(talk.agent.name(), "claude");
    talk.agent.send("hi").expect("the message is sent");
    let mut seen = talk.until(asked);
    let id = asked_id(&seen);
    talk.agent
        .decide(&id, verdict)
        .expect("the decision is sent");
    assert!(
        talk.agent.decide(&id, verdict).is_err(),
        "one request was answered twice"
    );
    seen.extend(talk.until(done));
    (talk.end(), seen)
}

fn outcome(heard: &[Value]) -> &Value {
    let answer = heard.iter().find(|message| message["id"] == 0);
    &answer.expect("the request was answered")["result"]["outcome"]
}

#[test]
fn a_claude_turn_streams_text_tools_and_a_permission_request() {
    let (heard, seen) = decided(Verdict::Once, &[]);
    let id = asked_id(&seen[..5]);
    assert_eq!(
        seen,
        [
            Event::Past(Vec::new()),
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
                id,
                tool: "Bash".to_owned(),
                detail: "touch x".to_owned(),
                always: None,
            },
            Event::Text("done".to_owned()),
            Event::Done {
                session: "s-1".to_owned()
            },
        ]
    );
    let hello = sent(&heard, "initialize");
    assert_eq!(hello["protocolVersion"], 1);
    assert_eq!(
        hello["clientCapabilities"],
        json!({"elicitation": {"form": {}},
            "fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false})
    );
    let load = sent(&heard, "session/load");
    assert_eq!(load["sessionId"], "s-1");
    assert_eq!(
        load["_meta"],
        json!({"systemPrompt": {"append": "be brief"},
            "claudeCode": {"options": {"model": "haiku", "tools": ["Bash"], "strictMcpConfig": true}}})
    );
    assert_eq!(sent(&heard, "session/set_mode")["modeId"], "default");
    assert_eq!(
        sent(&heard, "session/prompt")["prompt"],
        json!([{"type": "text", "text": "hi"}])
    );
    assert_eq!(
        outcome(&heard),
        &json!({"outcome": "selected", "optionId": "yes-1"})
    );
}

#[test]
fn a_picture_goes_to_claude_as_a_picture_before_the_words() {
    let mut talk = talk(&[], |_| {});
    talk.agent
        .show("/9j/4AAQ", "What fails here?")
        .expect("it is sent");
    let id = asked_id(&talk.until(asked));
    talk.agent.decide(&id, Verdict::Once).expect("decided");
    talk.until(done);
    assert_eq!(
        sent(&talk.end(), "session/prompt")["prompt"],
        json!([
            {"type": "image", "mimeType": "image/jpeg", "data": "/9j/4AAQ"},
            {"type": "text", "text": "What fails here?"}
        ])
    );
}

#[test]
fn a_denial_and_a_lasting_yes_pick_the_agents_own_options() {
    let (heard, _) = decided(Verdict::Deny, &[]);
    assert_eq!(outcome(&heard)["optionId"], "no-1");

    let (heard, seen) = decided(Verdict::Always, &[("VEGA_TEST_ALWAYS", "1")]);
    assert_eq!(outcome(&heard)["optionId"], "yes-2");
    assert!(
        seen.iter().any(|event| matches!(event,
            Event::Permission { always: Some(label), .. } if label.contains("touch commands"))),
        "{seen:?}"
    );

    let mut talk = talk(&[], |_| {});
    talk.agent.send("hi").expect("sent");
    let id = asked_id(&talk.until(asked));
    assert!(
        talk.agent.decide(&id, Verdict::Always).is_err(),
        "a lasting yes the agent never offered was sent"
    );
    talk.agent
        .decide(&id, Verdict::Deny)
        .expect("the request is still open");
}

#[test]
fn two_agents_that_number_their_requests_alike_never_share_an_id() {
    let id = || {
        let mut talk = talk(&[], |_| {});
        talk.agent.send("hi").expect("sent");
        asked_id(&talk.until(asked))
    };
    assert_ne!(id(), id(), "an answer to one could reach the other");
}

#[test]
fn a_session_claude_no_longer_has_gives_way_to_a_new_one() {
    let talk = talk(&[], |options| options.resume = "gone".to_owned());
    assert!(matches!(talk.next(), Event::Lost { session, .. } if session == "gone"));
    assert!(matches!(talk.next(), Event::Ready { session, .. } if session == "s-1"));
    let heard = talk.end();
    assert_eq!(sent(&heard, "session/load")["sessionId"], "gone");
    assert!(sent(&heard, "session/new").get("sessionId").is_none());
}

#[test]
fn a_session_claude_cannot_read_gives_way_too_and_is_named_with_the_reason() {
    let talk = talk(&[], |options| options.resume = "damaged".to_owned());
    match talk.next() {
        Event::Lost { session, why } => {
            assert_eq!(
                (session.as_str(), why.as_str()),
                ("damaged", "Internal error")
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(talk.next(), Event::Ready { .. }));
}

#[test]
fn a_claude_that_died_under_its_adapter_ends_the_agent_not_the_turn() {
    let mut talk = talk(&[("VEGA_TEST_GONE", "1")], |_| {});
    talk.agent.send("hi").expect("sent");
    let seen = talk.until(|event| matches!(event, Event::Closed { .. } | Event::Failed { .. }));
    assert!(
        matches!(seen.last(), Some(Event::Closed { why }) if why.contains("claude ended")),
        "{seen:?}"
    );
}

#[test]
fn what_claude_says_between_turns_is_told_message_by_message() {
    let mut talk = talk(&[("VEGA_TEST_UNASKED", "1")], |_| {});
    talk.agent.send("build").expect("sent");
    let last = Event::Text("and passed".to_owned());
    let seen = talk.until(|event| *event == last);
    let from = seen.iter().position(done).expect("the turn ended");
    assert_eq!(
        seen[from + 1..],
        [
            Event::Apart,
            Event::Text("the build ".to_owned()),
            Event::Text("ended".to_owned()),
            Event::Apart,
            last,
        ]
    );
}

#[test]
fn a_request_claude_withdraws_is_taken_back() {
    let mut talk = talk(&[("VEGA_TEST_WITHDRAWS", "1")], |_| {});
    talk.agent.send("hi").expect("sent");
    let seen = talk.until(done);
    let at = seen.iter().position(asked).expect("a request");
    let id = asked_id(&seen[..=at]);
    assert!(talk.agent.decide(&id, Verdict::Once).is_err());
    assert!(seen.contains(&Event::Withdrawn { id }), "{seen:?}");
}

#[test]
fn an_interrupt_answers_what_is_open_and_the_next_turn_works() {
    let mut talk = talk(&[], |_| {});
    talk.agent.send("hi").expect("the message is sent");
    talk.until(asked);
    talk.agent.interrupt().expect("the interrupt is sent");
    talk.until(done);
    talk.agent.send("again").expect("the next message is sent");
    let id = asked_id(&talk.until(asked));
    talk.agent
        .decide(&id, Verdict::Deny)
        .expect("the next request is open");
    talk.until(done);
    let heard = talk.end();
    assert_eq!(outcome(&heard), &json!({"outcome": "cancelled"}));
    assert_eq!(sent(&heard, "session/cancel")["sessionId"], "s-1");
}

#[test]
fn an_interrupt_before_the_session_is_open_drops_the_waiting_message() {
    let mut talk = talk(&[("VEGA_TEST_SLOW_START", "1")], |_| {});
    talk.agent.send("never mind").expect("the message waits");
    talk.agent.interrupt().expect("the message is dropped");
    assert!(done(&talk.next()));
    assert_eq!(talk.next(), Event::Past(Vec::new()));
    assert!(matches!(talk.next(), Event::Ready { .. }));
    let heard = talk.end();
    assert!(
        heard.iter().all(|sent| sent["method"] != "session/prompt"),
        "{heard:?}"
    );
}

#[test]
fn a_refused_sign_in_keeps_the_words_of_claude_code_but_no_secret() {
    let rule = "CLAUDE_CODE_OAUTH_TOKEN provides a token for a different organization than required by this machine's managed settings (0e6c2f1a-93b4-4c1d-8a57-2f60d1c9ab34). Remove the environment variable.";
    let setting = "This machine's settings require another sign-in (forceLoginMethod or forceLoginGatewayUrl).";
    let token = "The gateway refused sk-test-MARKED0MARKED1MARKED2MARKED3MARKED4MARKED5.";
    let address = "https://ann:MARKED@gateway.example.com refused.";
    let withheld = "Claude Code gave a reason that may hold a key, so VEGA does not show it. Run `claude` in a terminal to read it.";
    for (said, shown) in [
        (rule, rule),
        (setting, setting),
        (token, withheld),
        (address, withheld),
    ] {
        let refused = talk(
            &[("VEGA_TEST_SIGNED_OUT", "1"), ("VEGA_TEST_REFUSAL", said)],
            |options| options.resume.clear(),
        );
        match refused.next() {
            Event::SignedOut { why } => assert_eq!(why, shown),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn an_agent_that_cannot_start_says_why_in_plain_words() {
    let broken = talk(&[("VEGA_TEST_DIES", "1")], |_| {});
    match broken.next() {
        Event::Closed { why } => assert!(why.contains("the adapter broke"), "{why}"),
        other => panic!("{other:?}"),
    }

    let signed_out = talk(&[("VEGA_TEST_SIGNED_OUT", "1")], |options| {
        options.resume.clear();
    });
    match signed_out.next() {
        Event::SignedOut { why } => assert_eq!(why, "", "the card says it"),
        other => panic!("{other:?}"),
    }
    let heard = signed_out.end();
    assert_eq!(heard.len(), 2, "VEGA went on without a sign-in: {heard:?}");

    let dir = tempfile::tempdir().expect("a temporary directory");
    for name in ["old-claude-agent-acp", "renamed-claude-agent-acp"] {
        let old = support::stand_in_named(dir.path(), name);
        let too_old = talk(&[], |options| {
            options.programs.named.insert(ADAPTER.to_owned(), old);
        });
        match too_old.next() {
            Event::Unready { why } => assert!(
                why.contains("0.90.0, is older than 0.120.1") && why.contains("vega setup"),
                "{why}"
            ),
            other => panic!("{name}: {other:?}"),
        }
    }

    let mut missing = scripted(dir.path(), &[]);
    missing.programs.named.remove(ADAPTER);
    match core::start("claude", missing) {
        Err(core::Error::Unready(why)) => assert!(
            why.contains("claude-agent-acp, is not installed") && why.contains("vega setup"),
            "{why}"
        ),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        core::start("gemini", Options::default()),
        Err(core::Error::Unknown(_))
    ));
}

#[test]
fn vega_never_asks_the_agent_to_sign_in_or_out() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/core");
    for entry in fs::read_dir(sources).expect("the sources") {
        let path = entry.expect("a source").path();
        let text = fs::read_to_string(&path).expect("the source is read");
        for method in ["\"authenticate", "\"logout", "\"auth/", "authMethods"] {
            assert!(!text.contains(method), "{method} is in {}", path.display());
        }
    }
}

#[test]
fn a_program_that_never_tells_its_version_is_given_up() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let hangs = support::stand_in_named(dir.path(), "hanging-node");
    let mut asked = std::process::Command::new(hangs);
    let since = std::time::Instant::now();
    assert_eq!(
        core::Version::within(&mut asked, Duration::from_secs(1)),
        None
    );
    assert!(since.elapsed().as_secs() < 30, "it held VEGA up");
}

#[cfg(unix)]
#[test]
fn a_version_is_read_though_a_child_keeps_the_pipe_open() {
    let mut asked = std::process::Command::new("sh");
    asked.args(["-c", "echo v22.1.0; sleep 20 & exit 0"]);
    let since = std::time::Instant::now();
    assert_eq!(
        core::Version::within(&mut asked, Duration::from_secs(5)),
        Some(core::Version(22, 1, 0))
    );
    assert!(since.elapsed().as_secs() < 10, "it waited for the child");
}

#[test]
fn a_tool_call_is_told_by_its_main_field_first() {
    assert_eq!(
        core::tool_detail(&json!({"file_path": "a.md", "limit": 5, "all": true})),
        "a.md\nall: true\nlimit: 5"
    );
    assert_eq!(
        core::tool_detail(&json!({"zeta": [1], "alpha": "b"})),
        "alpha: \"b\"\nzeta: [1]"
    );
    assert_eq!(core::tool_detail(&json!(7)), "");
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
    assert!(agent.decide("x", Verdict::Once).is_err());
}

#[test]
fn codex_takes_one_turn_at_a_time_and_closing_ends_it() {
    let mut options = Options::default();
    options.programs.named.insert(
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

const ORANGE: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x40\x00\x00\x00\x40\x08\x02\x00\x00\x00\x25\x0b\xe6\x89\x00\x00\x00\x4c\x49\x44\x41\x54\x78\xda\xed\xcf\x41\x09\x00\x00\x08\x04\xb0\x8b\x6e\x73\x2f\x82\x6f\x61\xb0\x02\xcb\x4e\x5e\x8b\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\x80\xc0\xa5\xf9\x81\xf1\x5a\x67\x86\xdd\x7f\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

#[test]
#[ignore = "asks the real Claude, on your login: VEGA_ADAPTER=... cargo nextest run --run-ignored only"]
fn the_real_claude_opens_the_files_of_a_message_without_a_question() {
    let adapter = std::env::var_os("VEGA_ADAPTER").expect("VEGA_ADAPTER names an adapter folder");
    let (work, home) = (tempfile::tempdir(), tempfile::tempdir());
    let (work, home) = (work.expect("a folder"), home.expect("another"));
    let kept = vega::files::Files::open(home.path().join("files")).expect("files");
    let sent: Vec<_> = [("a.png", ORANGE), ("b.txt", b"the word is HELIOTROPE\n")]
        .iter()
        .map(|(name, bytes)| {
            let mut arriving = kept.receive(name).expect("a file");
            arriving.write_all(bytes).expect("its bytes");
            kept.send(&arriving.arrived().expect("it is whole"))
                .expect("it is sent")
        })
        .collect();
    let mut options = Options {
        dir: work.path().to_owned(),
        model: "haiku".to_owned(),
        mode: "default".to_owned(),
        may_read: vec![kept.dir().to_owned()],
        ..Options::default()
    };
    options.programs.on_path = true;
    options.programs.adapters = adapter.into();
    let (mut agent, events) = core::start("claude", options).expect("claude starts");
    let asked =
        "Which one colour fills the picture, and which word is in the text? Answer in one line.";
    agent
        .send(&vega::files::said_with(asked, &sent))
        .expect("it is sent");
    let mut said = String::new();
    loop {
        match events.recv_timeout(PATIENCE).expect("an event") {
            Event::Text(text) => said.push_str(&text),
            Event::Done { .. } => break,
            Event::Permission { .. } | Event::Failed { .. } | Event::Closed { .. } => {
                panic!("claude did not just read them: {said}")
            }
            _ => {}
        }
    }
    assert!(said.to_lowercase().contains("orange"), "{said}");
    assert!(said.contains("HELIOTROPE"), "{said}");
}

#[cfg(unix)]
#[test]
fn codex_is_given_the_pictures_of_a_message() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("a folder");
    let (codex, heard) = (dir.path().join("codex"), dir.path().join("heard"));
    let script = format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", heard.display());
    std::fs::write(&codex, script).expect("a codex");
    let runs = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&codex, runs).expect("it runs");
    let mut options = Options::default();
    options.programs.named.insert("codex".to_owned(), codex);
    let (mut agent, events) = core::start("codex", options).expect("codex starts");
    let picture = PathBuf::from("/files/a b.png");
    let split = PathBuf::from("/a,b/c.png");
    agent.send_with("look", &[picture, split]).expect("a turn");
    let ended = |event| matches!(event, Event::Failed { .. });
    while !ended(events.recv_timeout(PATIENCE).expect("an event")) {}
    let heard = std::fs::read_to_string(heard).expect("what it was given");
    assert!(
        heard.ends_with("--image=/files/a b.png\n--\nlook\n"),
        "{heard}"
    );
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
            detail: "touch notes.txt".to_owned(),
            always: None,
        }
    );
    agent.decide("p1", Verdict::Deny).expect("decided");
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
fn agents_that_share_a_record_keep_their_lines_whole() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("heard.jsonl");
    let told = "{\"method\":\"unknown\"}\n".repeat(400);
    let agents: Vec<_> = (0..4)
        .map(|_| {
            let mut agent = Command::new(support::test_agent())
                .env("CLAUDE_CODE_EXECUTABLE", "claude")
                .env("VEGA_TEST_OUT", &out)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .expect("an agent");
            let mut stdin = agent.stdin.take().expect("its input");
            stdin.write_all(told.as_bytes()).expect("it is told");
            agent
        })
        .collect();
    for mut agent in agents {
        assert!(agent.wait().expect("it ends").success());
    }
    let heard = fs::read_to_string(out).expect("what was heard");
    let whole = |line: &&str| serde_json::from_str::<Value>(line).is_ok();
    assert_eq!(heard.lines().filter(whole).count(), 1600);
}
