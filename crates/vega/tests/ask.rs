mod support;

use std::fs;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use support::{
    PATIENCE, bare_desk, deliberate, draw_at, enter, key, letter, show, show_at, test_agent, write,
};
use vega::core::{self, Ask, Choice, Event, Options};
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
        (
            "VEGA_TEST_OUT".to_owned(),
            out.to_string_lossy().into_owned(),
        ),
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
        assert!(
            !view.contains(unwanted),
            "{unwanted:?} is on screen:\n{view}"
        );
    }
    for want in [
        "VEGA asks you",
        &format!("Format: {FORMAT}"),
        "› 1. JSON ★ recommended",
        "One file, easy to diff",
        "2. CSV",
        "3. Parquet",
        "↑↓ move",
        "enter answer",
        "esc decline",
    ] {
        assert!(view.contains(want), "{want:?} is missing:\n{view}");
    }
    deliberate(&mut model, letter('2'));
    let view = show(&mut model, 120, 34);
    assert!(view.contains("› 2. CSV"), "{view}");

    deliberate(&mut model, enter());
    assert_eq!(model.asked().count(), 0);
    until(&mut model, &events, |_, event| {
        matches!(event, Event::Done { .. })
    });
    let answer = fs::read_to_string(&out).expect("the scripted agent kept the answer");
    assert!(
        answer.contains(&format!(r#""answers":{{"{FORMAT}":"CSV"}}"#)),
        "{answer}"
    );
    assert!(answer.contains(r#""behavior":"allow""#), "{answer}");
    let answered = model
        .log()
        .iter()
        .find(|entry| entry.who == Who::Answer && entry.text.contains("CSV"))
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
    deliberate(&mut model, key(KeyCode::Esc));
    assert_eq!(model.asked().count(), 0);
    until(&mut model, &events, |_, event| {
        matches!(event, Event::Done { .. })
    });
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

type Answers = Arc<Mutex<Vec<Option<Vec<(String, String)>>>>>;

#[derive(Debug, Default, Clone)]
struct Answered(Answers);

impl core::Agent for Answered {
    fn name(&self) -> &'static str {
        "answered"
    }

    fn send(&mut self, _: &str) -> core::Result<()> {
        Ok(())
    }

    fn decide(&mut self, _: &str, _: bool) -> core::Result<()> {
        Ok(())
    }

    fn answer(&mut self, _: &str, answers: Option<Vec<(String, String)>>) -> core::Result<()> {
        self.0.lock().expect("the record").push(answers);
        Ok(())
    }

    fn close(&mut self) {}
}

fn choices(labels: &[&str]) -> Vec<Choice> {
    labels
        .iter()
        .map(|label| Choice {
            label: (*label).to_owned(),
            description: String::new(),
        })
        .collect()
}

fn two_asks() -> Msg {
    Msg::Agent(Event::Question {
        id: "r-2".to_owned(),
        asks: vec![
            Ask {
                header: "Workers".to_owned(),
                question: "Which workers should get the new brief?".to_owned(),
                options: choices(&["export-pipeline", "docs-sweep", "flaky-tests"]),
                several: true,
            },
            Ask {
                header: "Start".to_owned(),
                question: "When should they start?".to_owned(),
                options: choices(&["Now", "After review"]),
                several: false,
            },
        ],
    })
}

#[test]
fn several_questions_are_asked_one_after_the_other_and_ticks_show_without_colour() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.colour = false);
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    model.update(two_asks());
    let view = show(&mut model, 120, 34);
    for want in [
        "VEGA asks you · Q1 of 2",
        "Workers: Which workers should get the new brief?",
        "Pick any that apply.",
        "› [ ] 1. export-pipeline",
        "[ ] 2. docs-sweep",
        "space or 1-4 tick",
        "enter answer (0 ticked)",
    ] {
        assert!(view.contains(want), "{want:?} is missing:\n{view}");
    }
    deliberate(&mut model, enter());
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("tick at least one with space first"),
        "{view}"
    );
    for msg in [
        letter('1'),
        key(KeyCode::Down),
        key(KeyCode::Down),
        letter(' '),
    ] {
        deliberate(&mut model, msg);
    }
    let view = show(&mut model, 120, 34);
    for want in [
        "[x] 1. export-pipeline",
        "› [x] 3. flaky-tests",
        "enter answer (2 ticked)",
    ] {
        assert!(view.contains(want), "{want:?} is missing:\n{view}");
    }
    deliberate(&mut model, enter());
    let view = show(&mut model, 120, 34);
    assert!(view.contains("Q2 of 2"), "{view}");
    assert!(view.contains("› 1. Now"), "{view}");
    deliberate(&mut model, key(KeyCode::Down));
    deliberate(&mut model, enter());
    assert_eq!(model.asked().count(), 0);
    assert_eq!(
        *answered.0.lock().expect("the record"),
        [Some(vec![
            (
                "Which workers should get the new brief?".to_owned(),
                "export-pipeline, flaky-tests".to_owned()
            ),
            (
                "When should they start?".to_owned(),
                "After review".to_owned()
            ),
        ])]
    );
    let last = model.log().last().expect("a record");
    assert_eq!(
        (last.who, last.text.as_str()),
        (
            Who::Answer,
            "Workers: Which workers should get the new brief?\n→ export-pipeline, flaky-tests\nStart: When should they start?\n→ After review"
        )
    );
}

#[test]
fn keys_typed_before_the_question_was_seen_do_not_answer_it() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.guard = Duration::from_millis(400));
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    for c in "plan it".chars() {
        model.update(letter(c));
    }
    let shown = Instant::now();
    let at = |ms: u64| shown + Duration::from_millis(ms);
    model.update_at(two_asks(), shown);
    draw_at(&mut model, 120, 34, shown);
    for (ms, msg) in [(100, letter('2')), (200, enter()), (300, key(KeyCode::Esc))] {
        model.update_at(msg, at(ms));
    }
    assert!(answered.0.lock().expect("the record").is_empty());
    let view = show_at(&mut model, at(310));
    assert!(view.contains("› [ ] 1. export-pipeline"), "{view}");
    assert!(
        view.contains("That key came too soon: wait, then press it again."),
        "{view}"
    );
    model.update_at(letter('2'), at(1000));
    model.update_at(enter(), at(1500));
    let view = show_at(&mut model, at(1510));
    assert!(view.contains("Q2 of 2"), "{view}");
}

#[test]
fn a_quick_second_enter_does_not_answer_the_next_question_before_it_is_seen() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.guard = Duration::from_millis(400));
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    let shown = Instant::now();
    let at = |ms: u64| shown + Duration::from_millis(ms);
    model.update_at(two_asks(), shown);
    draw_at(&mut model, 120, 34, shown);
    model.update_at(letter('2'), at(1000));
    model.update_at(enter(), at(1500));
    model.update_at(enter(), at(2500));
    assert!(answered.0.lock().expect("the record").is_empty());
    let view = show_at(&mut model, at(2510));
    assert!(view.contains("Q2 of 2"), "{view}");
    assert!(view.contains("That key came too soon"), "{view}");
    model.update_at(enter(), at(3500));
    assert_eq!(answered.0.lock().expect("the record").len(), 1);
}

#[test]
fn a_key_the_card_does_not_use_says_which_keys_it_takes() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    model.update(Msg::AgentStarted(Box::<Answered>::default()));
    model.update(two_asks());
    deliberate(&mut model, letter('y'));
    let view = show(&mut model, 120, 34);
    assert!(!view.contains("wait a moment"), "{view}");
    assert!(view.contains("press a number, space or enter"), "{view}");
}

#[test]
fn a_small_window_keeps_the_keys_and_says_what_is_hidden() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    model.update(Msg::AgentStarted(Box::<Answered>::default()));
    let long = "Which of these export formats should the pipeline write for every customer who asks for a large export of their data, today and later?";
    model.update(Msg::Agent(Event::Question {
        id: "r-3".to_owned(),
        asks: vec![Ask {
            header: "Format".to_owned(),
            question: long.to_owned(),
            options: choices(&["JSON (Recommended)", "CSV", "Parquet", "Avro"]),
            several: false,
        }],
    }));
    let card = support::draw(&mut model, 44, 14);
    let rows = support::rows(&card);
    let view = rows.join("\n");
    assert!(view.contains("esc decline"), "{view}");
    assert!(view.contains("enter answer"), "{view}");
    assert!(view.contains("more"), "{view}");
    assert!(rows.iter().any(|row| row.starts_with('╰')), "{view}");
    assert!(view.contains('…'), "{view}");
}

#[test]
fn a_question_with_no_options_is_declined_without_a_card() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    model.update(Msg::Agent(Event::Question {
        id: "r-4".to_owned(),
        asks: vec![Ask {
            header: String::new(),
            question: "Anything?".to_owned(),
            options: Vec::new(),
            several: false,
        }],
    }));
    show(&mut model, 120, 34);
    assert_eq!(model.asked().count(), 0);
    assert_eq!(*answered.0.lock().expect("the record"), [None]);
    let last = model.log().last().expect("a note");
    assert_eq!(
        (last.who, last.text.as_str()),
        (
            Who::Note,
            "VEGA asked a question with no options to pick, so it was declined: Anything?"
        )
    );
}

#[test]
fn a_narrow_card_keeps_the_queue_count_and_cuts_a_long_label_with_an_ellipsis() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    model.update(two_asks());
    model.update(Msg::Agent(Event::Permission {
        id: "p-1".to_owned(),
        tool: "Bash".to_owned(),
        detail: "touch x".to_owned(),
    }));
    let view = support::rows(&support::draw(&mut model, 44, 20)).join("\n");
    assert!(
        view.contains("VEGA asks you · Q1 of 2 · +1 waiting"),
        "{view}"
    );
    let long = "a label far too long to fit on one row of a narrow card in any terminal";
    model.update(Msg::Agent(Event::Question {
        id: "r-5".to_owned(),
        asks: vec![Ask {
            header: String::new(),
            question: "Pick one?".to_owned(),
            options: choices(&[long, "short (Recommended)"]),
            several: true,
        }],
    }));
    deliberate(&mut model, letter('1'));
    deliberate(&mut model, enter());
    deliberate(&mut model, key(KeyCode::Down));
    deliberate(&mut model, enter());
    deliberate(&mut model, letter('n'));
    let view = support::rows(&support::draw(&mut model, 44, 20)).join("\n");
    assert!(view.contains("1. a label far too long to fit …"), "{view}");
    deliberate(&mut model, letter('1'));
    deliberate(&mut model, letter('2'));
    deliberate(&mut model, enter());
    let last = model.log().last().expect("a record");
    assert_eq!(last.text, format!("Pick one?\n→ {long}, short"));
}

#[test]
fn something_else_takes_a_typed_answer_and_esc_goes_back_to_the_options() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("answer.json");
    let (mut model, events, _desk) = asked_model(dir.path(), &out);
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("4. Something else: type your own answer"),
        "{view}"
    );
    assert!(view.contains("1-4 choose"), "{view}");
    deliberate(&mut model, letter('4'));
    let view = show(&mut model, 120, 34);
    assert!(view.contains("› Your answer:"), "{view}");
    assert!(
        view.contains("type · enter answer · esc back to the options"),
        "{view}"
    );
    for c in "YAML 1.2".chars() {
        deliberate(&mut model, letter(c));
    }
    deliberate(&mut model, key(KeyCode::Backspace));
    deliberate(&mut model, key(KeyCode::Esc));
    assert_eq!(
        model.asked().count(),
        1,
        "esc while typing declined the question"
    );
    let view = show(&mut model, 120, 34);
    assert!(view.contains("› 4. Something else: “YAML 1.”"), "{view}");
    deliberate(&mut model, letter('4'));
    deliberate(&mut model, letter('1'));
    deliberate(&mut model, enter());
    until(&mut model, &events, |_, event| {
        matches!(event, Event::Done { .. })
    });
    let answer = fs::read_to_string(&out).expect("the scripted agent kept the answer");
    assert!(
        answer.contains(&format!(r#""answers":{{"{FORMAT}":"YAML 1.1"}}"#)),
        "{answer}"
    );
    let last = model
        .log()
        .iter()
        .rev()
        .find(|entry| entry.who == Who::Answer);
    assert_eq!(
        last.map(|entry| entry.text.as_str()),
        Some(format!("Format: {FORMAT}\n→ YAML 1.1").as_str())
    );
}

#[test]
fn text_typed_then_left_does_not_join_an_option_picked_after() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    model.update(Msg::Agent(Event::Question {
        id: "r-6".to_owned(),
        asks: vec![Ask {
            header: String::new(),
            question: "Pick one?".to_owned(),
            options: choices(&["JSON", "CSV"]),
            several: false,
        }],
    }));
    for msg in [
        letter('3'),
        letter('Y'),
        key(KeyCode::Esc),
        letter('2'),
        enter(),
    ] {
        deliberate(&mut model, msg);
    }
    assert_eq!(
        *answered.0.lock().expect("the record"),
        [Some(vec![("Pick one?".to_owned(), "CSV".to_owned())])]
    );
}

fn pick_one(model: &mut Model, several: bool) {
    model.update(Msg::Agent(Event::Question {
        id: "r-7".to_owned(),
        asks: vec![Ask {
            header: String::new(),
            question: "Pick?".to_owned(),
            options: choices(&["A", "B"]),
            several,
        }],
    }));
}

fn answered_model() -> (Model, Answered, tempfile::TempDir) {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    (model, answered, desk.dir)
}

fn sent(answered: &Answered) -> Vec<Option<Vec<(String, String)>>> {
    answered.0.lock().expect("the record").clone()
}

fn one(answer: &str) -> Vec<Option<Vec<(String, String)>>> {
    vec![Some(vec![("Pick?".to_owned(), answer.to_owned())])]
}

#[test]
fn arrows_while_typing_leave_one_cursor_on_the_typed_answer() {
    let (mut model, answered, _dir) = answered_model();
    pick_one(&mut model, false);
    for msg in [letter('3'), letter('h'), letter('i'), key(KeyCode::Up)] {
        deliberate(&mut model, msg);
    }
    let view = show(&mut model, 120, 34);
    assert_eq!(view.matches('›').count(), 1, "two cursors:\n{view}");
    deliberate(&mut model, enter());
    assert_eq!(sent(&answered), one("hi"));
}

#[test]
fn enter_on_something_else_answers_the_ticks_when_several_apply() {
    let (mut model, answered, _dir) = answered_model();
    pick_one(&mut model, true);
    for msg in [letter('1'), key(KeyCode::Down), key(KeyCode::Down), enter()] {
        deliberate(&mut model, msg);
    }
    assert_eq!(sent(&answered), one("A"));
}

#[test]
fn typed_text_counts_as_a_tick_and_a_paste_types_but_never_answers() {
    let (mut model, answered, _dir) = answered_model();
    pick_one(&mut model, true);
    deliberate(&mut model, Msg::Paste("2\n".to_owned()));
    for msg in [letter('1'), letter('3')] {
        deliberate(&mut model, msg);
    }
    deliberate(&mut model, Msg::Paste("x\u{202e}y\n".to_owned()));
    assert!(sent(&answered).is_empty(), "a paste answered");
    let view = show(&mut model, 120, 34);
    assert!(view.contains("Your answer: xy"), "{view}");
    deliberate(&mut model, key(KeyCode::Esc));
    let view = show(&mut model, 120, 34);
    assert!(view.contains("enter answer (2 ticked)"), "{view}");
    deliberate(&mut model, enter());
    assert_eq!(sent(&answered), one("A, xy"));
}

#[test]
fn kept_text_answers_with_one_enter_and_is_gone_on_the_next_question() {
    let (mut model, answered, _dir) = answered_model();
    model.update(two_asks());
    for msg in [
        letter('1'),
        letter('4'),
        letter('z'),
        key(KeyCode::Esc),
        enter(),
    ] {
        deliberate(&mut model, msg);
    }
    let view = show(&mut model, 120, 34);
    assert!(view.contains("Q2 of 2"), "{view}");
    assert!(
        view.contains("3. Something else: type your own answer"),
        "{view}"
    );
    for msg in [letter('3'), letter('w'), key(KeyCode::Esc), enter()] {
        deliberate(&mut model, msg);
    }
    assert_eq!(
        sent(&answered),
        [Some(vec![
            (
                "Which workers should get the new brief?".to_owned(),
                "export-pipeline, z".to_owned()
            ),
            ("When should they start?".to_owned(), "w".to_owned()),
        ])]
    );
}

#[test]
fn a_long_typed_answer_shows_its_end_and_a_key_it_does_not_take_says_how_to_type() {
    let (mut model, _answered, _dir) = answered_model();
    pick_one(&mut model, false);
    deliberate(&mut model, letter('3'));
    for c in "a much longer answer than the narrow card can hold".chars() {
        deliberate(&mut model, letter(c));
    }
    deliberate(&mut model, key(KeyCode::Tab));
    let view = support::rows(&support::draw(&mut model, 44, 14)).join("\n");
    assert!(view.contains("…"), "{view}");
    assert!(view.contains("card can hold▏"), "{view}");
    assert!(
        view.contains("type your answer · enter sends it") && view.contains("esc goes back"),
        "{view}"
    );
}

#[test]
fn a_burst_of_keys_into_the_answer_line_never_sends_it() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.guard = Duration::from_millis(400));
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    let shown = Instant::now();
    let at = |ms: u64| shown + Duration::from_millis(ms);
    pick_one(&mut model, false);
    draw_at(&mut model, 120, 34, shown);
    model.update_at(letter('3'), at(1000));
    for (ms, msg) in [
        (1010, letter('f')),
        (1020, letter('o')),
        (1030, enter()),
        (1040, letter('b')),
    ] {
        model.update_at(msg, at(ms));
    }
    assert!(sent(&answered).is_empty(), "a burst sent the answer");
    model.update_at(enter(), at(2000));
    assert_eq!(sent(&answered), one("fob"));
}

#[test]
fn altgr_characters_type_into_the_answer_line() {
    let (mut model, answered, _dir) = answered_model();
    pick_one(&mut model, false);
    deliberate(&mut model, letter('3'));
    let alt_gr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    deliberate(
        &mut model,
        Msg::Key(KeyEvent::new(KeyCode::Char('@'), alt_gr)),
    );
    deliberate(&mut model, enter());
    assert_eq!(sent(&answered), one("@"));
}

#[test]
fn a_kept_long_answer_is_cut_with_an_ellipsis() {
    let (mut model, _answered, _dir) = answered_model();
    pick_one(&mut model, true);
    deliberate(&mut model, letter('3'));
    for c in "a very long kept answer that will not fit".chars() {
        deliberate(&mut model, letter(c));
    }
    deliberate(&mut model, key(KeyCode::Esc));
    let view = support::rows(&support::draw(&mut model, 44, 20)).join("\n");
    assert!(view.contains("Something else: “a very"), "{view}");
    assert!(view.contains("…”"), "{view}");
}

#[test]
fn enter_with_ticks_answers_from_an_empty_typed_line() {
    let (mut model, answered, _dir) = answered_model();
    pick_one(&mut model, true);
    for msg in [letter('1'), letter('3'), enter()] {
        deliberate(&mut model, msg);
    }
    assert_eq!(sent(&answered), one("A"));
}

#[test]
fn a_digit_and_enter_in_one_burst_never_answer() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.guard = Duration::from_millis(400));
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    let shown = Instant::now();
    let at = |ms: u64| shown + Duration::from_millis(ms);
    pick_one(&mut model, false);
    draw_at(&mut model, 120, 34, shown);
    for (ms, msg) in [(1000, letter('1')), (1005, letter('.')), (1010, enter())] {
        model.update_at(msg, at(ms));
    }
    assert!(sent(&answered).is_empty(), "a burst answered");
    model.update_at(enter(), at(2000));
    assert_eq!(sent(&answered), one("A"));
}

#[test]
fn a_quick_second_esc_after_typing_does_not_decline() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.guard = Duration::from_millis(400));
    let answered = Answered::default();
    model.update(Msg::AgentStarted(Box::new(answered.clone())));
    let shown = Instant::now();
    let at = |ms: u64| shown + Duration::from_millis(ms);
    pick_one(&mut model, false);
    draw_at(&mut model, 120, 34, shown);
    for (ms, msg) in [
        (1000, letter('3')),
        (1010, letter('x')),
        (1500, key(KeyCode::Esc)),
        (1550, key(KeyCode::Esc)),
    ] {
        model.update_at(msg, at(ms));
    }
    assert!(sent(&answered).is_empty(), "a double esc declined");
    model.update_at(key(KeyCode::Esc), at(3000));
    assert_eq!(sent(&answered), [None]);
}

#[test]
fn a_permission_card_reads_like_a_question_and_the_conversation_says_what_ran() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let out = dir.path().join("answer.json");
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let mut options = Options {
        dir: dir.path().to_owned(),
        ..Options::default()
    };
    options.programs.insert("claude".to_owned(), test_agent());
    options.env = vec![(
        "VEGA_TEST_OUT".to_owned(),
        out.to_string_lossy().into_owned(),
    )];
    let (agent, events) = core::start("claude", options).expect("the agent starts");
    model.update(Msg::AgentStarted(agent));
    write(&mut model, "make a file");
    model.update(enter());
    while model.asked().count() == 0 {
        let event = events.recv_timeout(PATIENCE).expect("an event");
        model.update(Msg::Agent(event));
    }
    let view = show(&mut model, 120, 34);
    for want in [
        "VEGA asks you: allow Bash?",
        "touch x",
        "y allow once · n or esc deny",
        "Keys need a pause; pastes never approve.",
    ] {
        assert!(view.contains(want), "{want:?} is missing:\n{view}");
    }
    assert!(!view.contains("asks to use"), "{view}");
    deliberate(&mut model, letter('y'));
    until(&mut model, &events, |_, event| {
        matches!(event, Event::Done { .. })
    });
    assert!(
        model
            .log()
            .iter()
            .any(|entry| entry.text == "You allowed Bash once: touch x"),
        "{:?}",
        model.log()
    );
}
