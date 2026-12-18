mod support;

use std::fs;
use std::path::Path;
use std::sync::mpsc::Receiver;

use support::{PATIENCE, bare_desk, deliberate, enter, letter, show, test_agent, write};
use vega::core::{self, Event, Options};
use vega::tui::{Model, Msg, Who};

const FORMAT: &str = "Which format should the export write?";

fn claude_that_asks(dir: &Path, out: &Path) -> (Box<dyn core::Agent>, Receiver<Event>) {
    let mut options = Options {
        dir: dir.to_owned(),
        ..Options::default()
    };
    options.programs.insert("claude".to_owned(), test_agent());
    options.env = vec![
        ("VEGA_TEST_ASKS".to_owned(), "1".to_owned()),
        ("VEGA_TEST_OUT".to_owned(), out.to_string_lossy().into_owned()),
    ];
    core::start("claude", options).expect("the agent starts")
}

fn until(model: &mut Model, events: &Receiver<Event>, done: impl Fn(&Model, &Event) -> bool) {
    loop {
        let event = events
            .recv_timeout(PATIENCE)
            .unwrap_or_else(|_| panic!("nothing more arrived; the log is {:?}", model.log()));
        let stop = done(model, &event);
        model.update(Msg::Agent(event));
        if stop {
            return;
        }
    }
}

fn asked_model(dir: &Path, out: &Path) -> (Model, Receiver<Event>, tempfile::TempDir) {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let (agent, events) = claude_that_asks(dir, out);
    model.update(Msg::AgentStarted(agent));
    write(&mut model, "plan the export");
    model.update(enter());
    while model.asked().count() == 0 {
        let event = events
            .recv_timeout(PATIENCE)
            .unwrap_or_else(|_| panic!("nothing was asked; the log is {:?}", model.log()));
        model.update(Msg::Agent(event));
    }
    (model, events, desk.dir)
}

#[test]
fn the_agent_asking_the_user_shows_its_question_not_a_permission_card() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("answer.json");
    let (mut model, events, _desk) = asked_model(dir.path(), &out);
    let view = show(&mut model, 120, 34);
    for unwanted in ["asks to use", "allow once", "questions: [", "\"label\""] {
        assert!(!view.contains(unwanted), "{unwanted:?} is on screen:\n{view}");
    }
    for want in [
        "VEGA asks you",
        &format!("Format: {FORMAT}"),
        "› 1. JSON  ★ recommended",
        "One file, easy to diff",
        "2. CSV",
        "3. Parquet",
        "↑↓ move",
        "enter answer “JSON”",
        "esc decline",
    ] {
        assert!(view.contains(want), "{want:?} is missing:\n{view}");
    }
    deliberate(&mut model, letter('2'));
    let view = show(&mut model, 120, 34);
    assert!(view.contains("› 2. CSV"), "{view}");
    assert!(view.contains("enter answer “CSV”"), "{view}");
    deliberate(&mut model, enter());
    assert_eq!(model.asked().count(), 0);
    until(&mut model, &events, |_, event| matches!(event, Event::Done { .. }));
    let answer = fs::read_to_string(&out).expect("the scripted agent kept the answer");
    assert!(
        answer.contains(&format!(r#""answers":{{"{FORMAT}":"CSV"}}"#)),
        "{answer}"
    );
    assert!(answer.contains(r#""behavior":"allow""#), "{answer}");
    let answered = model
        .log()
        .iter()
        .find(|entry| entry.who == Who::You && entry.text.contains("CSV"))
        .unwrap_or_else(|| panic!("no record of the answer in {:?}", model.log()));
    assert_eq!(answered.text, format!("Format: {FORMAT}\n→ CSV"));
    let view = show(&mut model, 120, 34);
    assert!(!view.contains("AskUserQuestion"), "{view}");
}

#[test]
fn esc_declines_the_question_and_says_so() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("answer.json");
    let (mut model, events, _desk) = asked_model(dir.path(), &out);
    deliberate(&mut model, support::key(crossterm::event::KeyCode::Esc));
    assert_eq!(model.asked().count(), 0);
    until(&mut model, &events, |_, event| matches!(event, Event::Done { .. }));
    let answer = fs::read_to_string(&out).expect("the scripted agent kept the answer");
    assert!(answer.contains(r#""behavior":"deny""#), "{answer}");
    assert!(answer.contains("declined to answer"), "{answer}");
    assert!(
        model
            .log()
            .iter()
            .any(|entry| entry.text == format!("You declined to answer: {FORMAT}")),
        "{:?}",
        model.log()
    );
}
