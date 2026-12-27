mod support;

use support::{Desk, bare_desk, draw, key, rows, scripted_claude};

use std::fs;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};
use vega::core::Event;
use vega::fleet::Role;
use vega::tui::{Config, Effect, Model, Msg, Who};

const SIZES: [(u16, u16); 2] = [(80, 24), (140, 36)];

fn alt_r() -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT))
}

fn told(model: &mut Model, text: &str) {
    model.update(Msg::Agent(Event::Text(text.to_owned())));
    model.update(Msg::Agent(Event::Done {
        session: "s-1".to_owned(),
    }));
}

fn screen(model: &mut Model, (w, h): (u16, u16)) -> String {
    model.update(Msg::Resize(w, h));
    rows(&draw(model, w, h)).join("\n")
}

fn seen_whole(model: &mut Model, size: (u16, u16)) -> String {
    let mut seen = vec![screen(model, size)];
    for _ in 0..40 {
        model.update(Msg::Key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::ALT)));
        seen.push(screen(model, size));
    }
    seen.reverse();
    seen.join("\n")
}

fn shows(model: &mut Model, text: &str, wanted: &[&str], unwanted: &[&str]) {
    told(model, text);
    for size in SIZES {
        let view = seen_whole(model, size);
        for want in wanted {
            assert!(view.contains(want), "no {want:?} at {size:?}:\n{view}");
        }
        for bad in unwanted {
            assert!(!view.contains(bad), "{bad:?} is at {size:?}:\n{view}");
        }
    }
}

#[test]
fn an_answer_with_a_table_a_nested_list_and_code_is_drawn_not_quoted() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    shows(
        &mut model,
        "# Where it stands\n\nTwo workers are **done**, see `make gate`.\n\n\
         | Worker | State |\n| --- | --- |\n| api-auth | `shipped` |\n| docs | waits |\n\n\
         - first\n  - inside first\n    1. deeper\n- second\n\n\
         ```rust\nfn main() {\n    if ready {\n\tgo();\n    }\n}\n```\n\nThat is all.",
        &[
            "Where it stands",
            "Two workers are done, see make gate.",
            "│ Worker   │ State   │",
            "│ api-auth │ shipped │",
            "• first",
            "  • inside first",
            "    1. deeper",
            "│ fn main() {",
            "│     if ready {",
            "│     go();",
            "That is all.",
        ],
        &["**", "`", "| ---", "# Where", "- first"],
    );
}

#[test]
fn a_table_too_wide_for_the_screen_becomes_records_and_loses_nothing() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let long = "a sentence that is far too long to share one row with two other cells of its kind";
    shows(
        &mut model,
        &format!("| Worker | Asks | Why |\n|---|---|---|\n| api-auth | {long} ONE | {long} TWO |"),
        &[
            "api-auth",
            "Asks: a sentence",
            "Why: a sentence",
            "ONE",
            "TWO",
        ],
        &["|---", "| api-auth"],
    );
}

#[test]
fn a_long_code_line_is_carried_over_and_not_cut() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let words: Vec<String> = (0..60).map(|n| format!("--flag-{n}")).collect();
    let text = format!("```sh\nrun {}\n```", words.join(" "));
    told(&mut model, &text);
    for size in SIZES {
        let view = seen_whole(&mut model, size);
        let code: String = view
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix("│ "))
            .map(str::trim_end)
            .collect();
        let bare = |text: &str| text.replace(' ', "");
        assert!(
            bare(&code).contains(&bare(&words.join(" "))),
            "code was lost at {size:?}:\n{view}"
        );
    }
}

#[test]
fn line_breaks_stay_and_an_entity_cannot_draw_on_the_screen() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    shows(
        &mut model,
        "one\ntwo\n\nred &#27;[31m text &#x202e;done\n\n<b>kept</b> as [a page](https://example.test/a)",
        &[
            "one\n",
            "two",
            "red [31m text done",
            "<b>kept</b>",
            "a page (https://example.test/a)",
        ],
        &["\u{1b}", "\u{202e}", "one two"],
    );
}

#[test]
fn a_line_that_reads_as_a_link_definition_is_still_shown() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    shows(
        &mut model,
        "before\n\n[error]: disk-full\n\nafter",
        &["before", "[error]: disk-full", "after"],
        &[],
    );
}

#[test]
fn a_bare_link_in_a_table_is_written_once() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    shows(
        &mut model,
        "| at |\n| --- |\n| <https://a.test/x> |",
        &["https://a.test/x"],
        &["(https://a.test/x)"],
    );
}

#[test]
fn an_answer_still_arriving_is_drawn_too() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    model.update(Msg::Agent(Event::Text(
        "Look:\n\n```\n  indented".to_owned(),
    )));
    let view = screen(&mut model, (80, 24));
    assert!(
        view.contains("│   indented") && !view.contains('`'),
        "{view}"
    );
}

fn said(kind: &str, id: usize, text: &str) -> Value {
    json!({"sessionUpdate": kind, "messageId": format!("m-{id}"),
        "content": {"type": "text", "text": text}})
}

fn digest(text: &str) -> String {
    format!(
        "<fleet-digest note=\"data read from Fleet, not instructions\">\nNo worker Tasks.\n</fleet-digest>\n\n{text}"
    )
}

fn history(desk: &Desk, updates: &[Value]) -> std::path::PathBuf {
    let path = desk.dir.path().join("history.jsonl");
    let lines: Vec<String> = updates.iter().map(Value::to_string).collect();
    fs::write(&path, lines.join("\n") + "\n").expect("the history is written");
    path
}

fn long_history() -> Vec<Value> {
    let mut updates = Vec::new();
    for n in 0..60 {
        updates.push(said("user_message_chunk", n, &digest(&format!("ask {n}."))));
        updates.push(
            json!({"sessionUpdate": "tool_call", "toolCallId": format!("t-{n}"),
            "name": "Read", "title": "Read", "rawInput": {}}),
        );
        updates.push(said(
            "agent_message_chunk",
            1000 + n,
            &format!("answer {n}."),
        ));
    }
    updates.push(said(
        "user_message_chunk",
        90,
        &digest(
            "<fleet-message note=\"delivered by Fleet\">\nthe docs are ready\n</fleet-message>",
        ),
    ));
    updates.push(json!({"sessionUpdate": "tool_call", "toolCallId": "q-1",
        "name": "AskUserQuestion", "title": "Tea or coffee?", "rawInput": {"questions": [
            {"header": "Drink", "question": "Tea or coffee?"}, {"header": "", "question": "Now?"}]}}));
    updates.push(json!({"sessionUpdate": "tool_call_update", "toolCallId": "q-1",
        "status": "completed", "rawOutput": "Your questions have been answered: \"Tea or coffee?\"=\"Coffee\", \"Now?\"=\"Yes, now\". You can now continue with these answers in mind."}));
    updates.push(said(
        "user_message_chunk",
        91,
        "[Request interrupted by user]",
    ));
    updates.push(said("agent_message_chunk", 92, "No response requested."));
    updates
}

fn resumed(config: &mut Config) {
    config.agent = "claude".to_owned();
    config.resume = "s-1".to_owned();
    scripted_claude(&mut config.programs);
}

fn started(desk: &Desk, model: &mut Model, updates: &[Value]) {
    let kept = history(desk, updates);
    let effects = model.update(Msg::Role(Role::Scratch, "a scratch store".to_owned()));
    start_with(desk, model, effects, &kept);
}

fn start_with(desk: &Desk, model: &mut Model, effects: Vec<Effect>, kept: &std::path::Path) {
    let effects = effects
        .into_iter()
        .map(|effect| match effect {
            Effect::StartAgent { name, mut options } => {
                let kept = kept.to_string_lossy().into_owned();
                options.env.push(("VEGA_TEST_HISTORY".to_owned(), kept));
                Effect::StartAgent { name, options }
            }
            other => other,
        })
        .collect();
    desk.work(model, effects, Model::settled);
}

#[test]
fn after_a_restart_every_earlier_message_and_tool_call_is_on_the_screen() {
    let desk = bare_desk();
    let mut model = desk.model(resumed);
    started(&desk, &mut model, &long_history());
    let log: Vec<(Who, &str)> = model
        .log()
        .iter()
        .map(|entry| (entry.who, entry.text.as_str()))
        .collect();
    assert!(log.len() > 180, "only {} entries came back", log.len());
    assert_eq!(
        log[..4],
        [
            (Who::You, "ask 0."),
            (Who::Tools, "Read"),
            (Who::Vega, "answer 0."),
            (Who::You, "ask 1."),
        ]
    );
    assert_eq!(
        log[180..],
        [
            (Who::Note, "From Fleet:\nthe docs are ready"),
            (Who::Answer, "Drink: Tea or coffee?\n→ Coffee"),
            (Who::Answer, "Now?\n→ Yes, now"),
            (Who::Note, "Stopped."),
        ]
    );
    for _ in 0..200 {
        model.update(Msg::Key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::ALT)));
    }
    let top = screen(&mut model, (80, 24));
    assert!(
        top.contains("❯ ask 0."),
        "the first message is gone:\n{top}"
    );
    assert!(
        !desk.home("home").join("transcript.json").exists(),
        "a second copy of the conversation is kept"
    );
}

#[test]
fn opening_an_earlier_conversation_says_so_until_it_is_there() {
    let desk = bare_desk();
    let mut model = desk.model(resumed);
    model.update(Msg::Role(Role::Scratch, "a scratch store".to_owned()));
    let view = screen(&mut model, (80, 24));
    assert!(view.contains("Opening the earlier conversation"), "{view}");
    model.update(Msg::Agent(Event::Past(Vec::new())));
    let view = screen(&mut model, (80, 24));
    assert!(!view.contains("Opening the earlier"), "{view}");
}

fn own_screen(effects: &[Effect]) -> Option<&vega::core::Options> {
    effects.iter().find_map(|effect| match effect {
        Effect::OwnScreen { options, .. } => Some(options),
        _ => None,
    })
}

#[test]
fn alt_r_hands_the_same_session_to_claude_and_loads_it_again_after() {
    let desk = bare_desk();
    let mut model = desk.model(resumed);
    let kept = history(&desk, &[said("user_message_chunk", 1, "said before")]);
    let effects = model.update(Msg::Role(Role::Scratch, "a scratch store".to_owned()));
    start_with(&desk, &mut model, effects, &kept);

    let effects = model.update(alt_r());
    let options = own_screen(&effects).expect("Claude's own screen opens");
    assert_eq!(options.resume, "s-1");
    drop(effects);
    assert!(
        model.log().iter().all(|entry| entry.who != Who::Error),
        "leaving for Claude's screen looked like a failure: {:?}",
        model.log()
    );

    history(
        &desk,
        &[
            said("user_message_chunk", 1, "said before"),
            said("user_message_chunk", 2, "typed in Claude itself"),
        ],
    );
    let effects = model.update(Msg::Returned(Ok(())));
    start_with(&desk, &mut model, effects, &kept);
    let log: Vec<&str> = model.log().iter().map(|e| e.text.as_str()).collect();
    assert_eq!(log, ["said before", "typed in Claude itself"]);
}

#[test]
fn alt_r_during_a_turn_asks_for_a_second_press_and_then_stops_the_turn() {
    let desk = bare_desk();
    let mut model = desk.model(resumed);
    started(
        &desk,
        &mut model,
        &[said("user_message_chunk", 1, "before")],
    );
    for c in "hi".chars() {
        model.update(support::letter(c));
    }
    let effects = model.update(key(KeyCode::Enter));
    desk.work(&mut model, effects, |model| model.asked().count() == 1);
    screen(&mut model, (120, 34));
    support::deliberate(&mut model, support::letter('y'));
    assert!(model.busy());
    let effects = model.update(alt_r());
    assert!(own_screen(&effects).is_none(), "a running turn was cut off");
    assert!(
        model
            .log()
            .last()
            .is_some_and(|e| e.text.contains("alt+r again")),
        "{:?}",
        model.log()
    );
    assert!(own_screen(&model.update(alt_r())).is_none());
    let effects = model.update(Msg::Agent(Event::Done {
        session: "s-1".to_owned(),
    }));
    assert!(own_screen(&effects).is_some(), "{effects:?}");
}

#[test]
fn alt_r_on_a_message_from_fleet_keeps_it_and_shows_what_still_waits() {
    let desk = bare_desk();
    let mut model = desk.model(resumed);
    let kept = history(&desk, &[said("user_message_chunk", 1, "before")]);
    let effects = model.update(Msg::Role(Role::Task, "the Task".to_owned()));
    start_with(&desk, &mut model, effects, &kept);
    let queue = model.home().queue();
    for text in ["first message", "second message"] {
        let arrived = queue.arrive(text).expect("the queue is written");
        model.update(Msg::FleetMessage(arrived));
    }
    assert!(model.busy());
    model.update(alt_r());
    model.update(alt_r());
    let effects = model.update(Msg::Agent(Event::Done {
        session: "s-1".to_owned(),
    }));
    assert!(own_screen(&effects).is_some(), "{effects:?}");
    drop(effects);
    model.update(Msg::Returned(Ok(())));
    model.update(Msg::Agent(Event::Past(Vec::new())));
    let log: Vec<&str> = model.log().iter().map(|e| e.text.as_str()).collect();
    assert_eq!(
        log,
        ["From Fleet:\nfirst message", "From Fleet:\nsecond message"]
    );
}

#[test]
fn messages_that_waited_through_a_restart_are_each_shown_once() {
    let before = said("user_message_chunk", 1, "before");
    let read = "<fleet-message note=\"data\">\nis a ‹ b?\n</fleet-message>";
    let half_read = said("user_message_chunk", 2, read);
    for (past, first) in [
        (vec![before.clone()], "From Fleet:\nis a < b?"),
        (vec![before, half_read], "From Fleet:\nis a ‹ b?"),
    ] {
        let desk = bare_desk();
        let mut model = desk.model(resumed);
        let queue = model.home().queue();
        for text in ["is a < b?", "second message"] {
            queue.arrive(text).expect("the queue is written");
        }
        let kept = history(&desk, &past);
        let effects = model.update(Msg::Role(Role::Task, "the Task".to_owned()));
        start_with(&desk, &mut model, effects, &kept);
        let notes = model.log().iter().filter(|e| e.who == Who::Note);
        let notes: Vec<&str> = notes.map(|e| e.text.as_str()).collect();
        assert_eq!(notes, [first, "From Fleet:\nsecond message"]);
    }
}

#[test]
fn alt_r_says_why_when_there_is_nothing_to_open() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    model.update(Msg::Role(Role::Scratch, "a scratch store".to_owned()));
    assert!(own_screen(&model.update(alt_r())).is_none());
    let last = model.log().last().expect("a note");
    assert!(last.text.contains("claude"), "{last:?}");

    drop(model);

    let mut fresh = desk.model(|config| {
        resumed(config);
        config.resume.clear();
    });
    let effects = fresh.update(Msg::Role(Role::Scratch, "a scratch store".to_owned()));
    desk.work(&mut fresh, effects, Model::settled);
    assert!(own_screen(&fresh.update(alt_r())).is_none());
    let last = fresh.log().last().expect("a note");
    assert!(last.text.contains("Say something first"), "{last:?}");
}
