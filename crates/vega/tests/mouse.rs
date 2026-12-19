mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::style::Modifier;
use serde_json::json;
use support::{
    Desk, bare_desk, board_of, ctrl, deliberate, desk, draw, draw_at, flat, in_scratch, key,
    letter, rows, show, worker, write,
};
use vega::core::{self, Agent, Event};
use vega::demo;
use vega::tui::{Effect, GUARD, Model, Msg, osc52};

const W: u16 = 120;
const H: u16 = 34;

#[derive(Debug, Clone, Default)]
struct Recorder {
    decided: Arc<Mutex<Vec<bool>>>,
}

impl Recorder {
    fn decided(&self) -> Vec<bool> {
        self.decided.lock().expect("the record").clone()
    }
}

impl Agent for Recorder {
    fn name(&self) -> &'static str {
        "recorder"
    }

    fn send(&mut self, _text: &str) -> core::Result<()> {
        Ok(())
    }

    fn decide(&mut self, _id: &str, allow: bool) -> core::Result<()> {
        self.decided.lock().expect("the record").push(allow);
        Ok(())
    }

    fn close(&mut self) {}
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Msg {
    Msg::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

fn click(at: (u16, u16)) -> Msg {
    mouse(MouseEventKind::Down(MouseButton::Left), at.0, at.1)
}

fn wheel(up: bool) -> Msg {
    let kind = if up {
        MouseEventKind::ScrollUp
    } else {
        MouseEventKind::ScrollDown
    };
    mouse(kind, 10, 10)
}

fn find(buffer: &Buffer, text: &str) -> (u16, u16) {
    for (y, row) in rows(buffer).iter().enumerate() {
        if let Some(at) = row.find(text) {
            let x = row[..at].chars().count();
            return (
                u16::try_from(x).expect("a column"),
                u16::try_from(y).expect("a row"),
            );
        }
    }
    panic!(
        "{text:?} is not on the screen:\n{}",
        rows(buffer).join("\n")
    );
}

fn part(text: &str) -> String {
    text.chars().take(14).collect()
}

fn seeded() -> (Desk, Model) {
    let desk = desk();
    demo::seed(&desk.client, "vega").expect("the store is seeded");
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    let effects = desk.refresh(&mut model);
    desk.perform(effects);
    (desk, model)
}

fn talkative(desk: &Desk) -> Model {
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    for n in 0..60 {
        model.update(Msg::Trouble(format!("line number {n}")));
    }
    model
}

#[test]
fn the_wheel_scrolls_the_conversation_and_new_text_does_not_move_what_is_read() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    let bottom = show(&mut model, W, H);
    assert!(bottom.contains("line number 59"), "{bottom}");
    for _ in 0..4 {
        model.update(wheel(true));
    }
    let up = rows(&draw(&mut model, W, H));
    assert!(
        !up.join(" ").contains("line number 59") && up.join(" ").contains("line number 5"),
        "the wheel did not scroll up:\n{}",
        up.join("\n")
    );
    assert!(
        up.join(" ").contains("more below"),
        "nothing says there is more below:\n{}",
        up.join("\n")
    );
    model.update(Msg::Trouble("something new arrives".to_owned()));
    let after = rows(&draw(&mut model, W, H));
    assert_eq!(
        up[2..20],
        after[2..20],
        "what was being read moved when new text arrived"
    );
    for _ in 0..400 {
        model.update(wheel(true));
    }
    let top = show(&mut model, W, H);
    assert!(top.contains("line number 0"), "{top}");
    for _ in 0..3 {
        model.update(wheel(false));
    }
    assert!(
        !show(&mut model, W, H).contains("line number 0"),
        "scrolling past the top is kept and has to be scrolled back"
    );
    let drawn = draw(&mut model, W, H);
    model.update(click(find(&drawn, "more below")));
    let back = show(&mut model, W, H);
    assert!(back.contains("something new arrives"), "{back}");
}

#[test]
fn what_vega_said_stays_where_it_is_when_its_turn_ends() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(Msg::AgentStarted(Box::new(Recorder::default())));
    write(&mut model, "how is the field");
    deliberate(&mut model, key(crossterm::event::KeyCode::Enter));
    model.update(Msg::Agent(Event::Text("Three workers are out.".to_owned())));
    let thinking = rows(&draw(&mut model, W, H));
    assert!(thinking.join(" ").contains("VEGA is thinking"));
    let said = thinking
        .iter()
        .position(|row| row.contains("Three workers are out."))
        .expect("the answer");
    model.update(Msg::Agent(Event::Done {
        session: String::new(),
    }));
    let done = rows(&draw(&mut model, W, H));
    assert!(!done.join(" ").contains("VEGA is thinking"));
    assert!(
        done[said].contains("Three workers are out."),
        "the answer moved when the turn ended:\n{}",
        done.join("\n")
    );
}

#[test]
fn a_click_places_the_cursor_in_what_is_typed() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    write(&mut model, "helo there");
    let drawn = draw(&mut model, W, H);
    let (x, y) = find(&drawn, "helo there");
    model.update(click((x + 3, y)));
    model.update(letter('l'));
    let view = show(&mut model, W, H);
    assert!(view.contains("hello there"), "{view}");
}

#[test]
fn a_click_on_a_need_opens_its_plan_and_clicks_answer_it() {
    let (desk, mut model) = seeded();
    let drawn = draw(&mut model, W, H);
    let need = model.board().needs[0].task.clone();
    let effects = model.update(click(find(&drawn, &need)));
    assert!(
        matches!(effects[..], [Effect::OpenPlan(_)]),
        "a click on a need did {effects:?}"
    );
    desk.work(&mut model, effects, |model| model.review().is_some());
    let before = model.review().expect("the viewer");
    let drawn = draw(&mut model, W, H);
    let item = &before.items[before.current];
    let second = format!("2 {}", item.options[1].key);
    model.update(click(find(&drawn, &second)));
    let picked = model.review().expect("the viewer");
    assert_eq!(
        picked.picks.get(&item.id),
        Some(&item.options[1].key),
        "a click on an option did not pick it"
    );
    if before.items.len() > 1 {
        let drawn = draw(&mut model, W, H);
        model.update(click(find(&drawn, "Q2")));
        assert_eq!(model.review().expect("the viewer").current, 1);
    }
    let drawn = draw(&mut model, W, H);
    let pane = rows(&drawn)[2..12].join("\n");
    let heading = before
        .blocks
        .iter()
        .enumerate()
        .position(|(at, block)| {
            at != before.cursor && block.text.len() > 12 && pane.contains(&part(&block.text))
        })
        .expect("another part of the plan on the screen");
    let at = find(&drawn, &part(&before.blocks[heading].text));
    model.update(click(at));
    assert_eq!(
        model.review().expect("the viewer").cursor,
        heading,
        "a click on a part of the plan did not move the cursor there"
    );
    model.update(wheel(false));
    assert_eq!(model.review().expect("the viewer").cursor, heading + 1);
    for (index, item) in before.items.iter().enumerate() {
        let drawn = draw(&mut model, W, H);
        let chip = [format!("Q{} ○", index + 1), format!("Q{} ●", index + 1)]
            .into_iter()
            .find(|chip| flat(&drawn).contains(chip.as_str()))
            .expect("the question is listed");
        model.update(click(find(&drawn, &chip)));
        if let Some(first) = item.options.first() {
            let drawn = draw(&mut model, W, H);
            model.update(click(find(&drawn, &format!(" 1 {}", first.key))));
        }
    }
    let drawn = draw(&mut model, W, H);
    model.update(click(find(&drawn, "s send")));
    let card = draw(&mut model, W, H);
    assert!(flat(&card).contains("send all"), "{}", flat(&card));
    assert!(
        rows(&card).len() > 20 && !rows(&card)[20].contains('│'),
        "the card is taller than what it says"
    );
    model.update(click(find(&card, "esc keep editing")));
    assert!(
        !show(&mut model, W, H).contains("send all"),
        "a click on esc did not go back to the plan"
    );
    model.update(letter('s'));
    let card = draw(&mut model, W, H);
    let sent = deliberate(&mut model, click(find(&card, "enter send")));
    assert!(
        matches!(&sent[..], [Effect::Send { .. }]),
        "a click on enter send did {sent:?}"
    );
}

#[test]
fn a_click_closes_the_plan() {
    let (desk, mut model) = seeded();
    let effects = model.update(ctrl('p'));
    desk.work(&mut model, effects, |model| model.review().is_some());
    let drawn = draw(&mut model, W, H);
    model.update(click(find(&drawn, "esc back")));
    assert!(
        model.review().is_none(),
        "a click on esc back did not close"
    );
}

#[test]
fn a_click_allows_a_tool_only_as_a_deliberate_key_would() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.guard = GUARD);
    in_scratch(&mut model);
    let agent = Recorder::default();
    model.update(Msg::AgentStarted(Box::new(agent.clone())));
    model.update(Msg::Agent(Event::Permission {
        id: "one".to_owned(),
        tool: "Bash".to_owned(),
        detail: "ls".to_owned(),
    }));
    let start = Instant::now();
    let drawn = draw_at(&mut model, W, H, start);
    let allow = find(&drawn, "y allow once");
    model.update(Msg::At(start, Box::new(click(allow))));
    model.update(Msg::At(start + GUARD * 3, Box::new(Msg::Tick)));
    assert!(
        agent.decided().is_empty(),
        "a click in the same instant the card appeared allowed the tool"
    );
    let later = start + GUARD * 4;
    draw_at(&mut model, W, H, later);
    model.update(Msg::At(later + GUARD * 2, Box::new(click(allow))));
    assert!(agent.decided().is_empty(), "allowed before the wait ended");
    model.update(Msg::At(later + GUARD * 4, Box::new(Msg::Tick)));
    assert_eq!(agent.decided(), [true]);
}

#[test]
fn the_mouse_can_be_switched_off_and_the_help_says_how_to_select_text() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    let started = model.init();
    assert!(
        started.iter().any(|e| matches!(e, Effect::Mouse(true))),
        "the mouse is not asked for at the start: {started:?}"
    );
    let view = show(&mut model, W, H);
    assert!(view.contains("F1 help"), "{view}");
    let drawn = draw(&mut model, W, H);
    model.update(click(find(&drawn, "F1 help")));
    assert!(
        show(&mut model, W, H).contains("Shift"),
        "a click on F1 help did not open it"
    );
    model.update(key(crossterm::event::KeyCode::Esc));
    model.update(key(crossterm::event::KeyCode::F(1)));
    let help = show(&mut model, W, H);
    for want in ["Shift", "drag", "ctrl+t", "wheel", "click"] {
        assert!(help.contains(want), "the help lacks {want:?}:\n{help}");
    }
    for (wide, tall) in [(60, 20), (80, 24), (170, 46)] {
        let small = show(&mut model, wide, tall);
        for want in ["Shift", "ctrl+t", "closes this", "esc back"] {
            assert!(
                small.contains(want),
                "at {wide}x{tall} the help lacks {want:?}:\n{small}"
            );
        }
    }
    model.update(key(crossterm::event::KeyCode::Esc));
    assert!(!show(&mut model, W, H).contains("Shift"));
    write(&mut model, "why");
    model.update(letter('?'));
    assert!(
        show(&mut model, W, H).contains("why?"),
        "a question mark could not be typed"
    );
    for _ in 0..4 {
        model.update(key(crossterm::event::KeyCode::Backspace));
    }
    let off = model.update(ctrl('t'));
    assert!(
        matches!(off[..], [Effect::Mouse(false)]),
        "ctrl+t did {off:?}"
    );
    assert!(!model.home().profile.mouse, "the choice is not kept");
    let before = show(&mut model, W, H);
    assert!(before.contains("Mouse off"), "{before}");
    model.update(wheel(true));
    model.update(wheel(true));
    assert_eq!(
        before,
        show(&mut model, W, H),
        "the wheel still acts with the mouse off"
    );
    drop(model);
    let mut again = desk.model(|_| {});
    assert!(
        !again
            .init()
            .iter()
            .any(|e| matches!(e, Effect::Mouse(true))),
        "the mouse came back after a restart"
    );
    let on = again.update(ctrl('t'));
    assert!(matches!(on[..], [Effect::Mouse(true)]), "{on:?}");
}

#[test]
fn what_the_pointer_is_over_is_underlined_and_nothing_else_changes() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(board_of(vec![worker(
        "alpha",
        json!({"declared": [{"kind": "Question", "id": "q1", "text": "Which?"}]}),
    )]));
    let plain = draw(&mut model, W, H);
    assert!(
        plain
            .content()
            .iter()
            .all(|cell| !cell.modifier.contains(Modifier::UNDERLINED)),
        "something is underlined with no pointer over it"
    );
    let at = find(&plain, "alpha");
    model.update(mouse(MouseEventKind::Moved, at.0, at.1));
    assert!(model.dirty(), "moving onto a need does not redraw");
    let over = draw(&mut model, W, H);
    assert_eq!(flat(&plain), flat(&over), "hovering changed the text");
    let lined = |x: u16, y: u16| {
        over.cell((x, y))
            .expect("a cell")
            .modifier
            .contains(Modifier::UNDERLINED)
    };
    assert!(
        lined(at.0, at.1),
        "the need under the pointer is not marked"
    );
    assert!(!lined(at.0, at.1 - 3), "the conversation is underlined");
    let taller = draw(&mut model, W, 40);
    let there = find(&taller, "alpha");
    model.update(mouse(MouseEventKind::Moved, there.0, there.1));
    assert!(
        support::attributes(&support::on_the_wire(&mut model))
            .iter()
            .any(|code| code == "4"),
        "the underline never reaches the terminal"
    );
    assert!(!model.dirty(), "drawing left the screen to draw again");
    model.update(mouse(MouseEventKind::Moved, there.0 + 1, there.1));
    assert!(!model.dirty(), "moving inside the same target redraws");
}

#[test]
fn a_click_chooses_in_the_first_run_and_a_second_click_keeps_it() {
    let desk = bare_desk();
    let mut model = desk.newcomer(|config| {
        config.home.state.setup_step = 1;
        config.guard = Duration::ZERO;
    });
    model.update(key(crossterm::event::KeyCode::Enter));
    let found = vega::tui::Found {
        checks: Vec::new(),
        agents: vec!["claude".to_owned()],
        scratch: true,
    };
    model.update(Msg::Checks(found));
    let drawn = draw(&mut model, W, H);
    model.update(click(find(&drawn, "Ready.")));
    model.update(Msg::Tick);
    let drawn = draw(&mut model, W, H);
    let view = flat(&drawn);
    assert!(view.contains("How should VEGA speak?"), "{view}");
    let doom = find(&drawn, "Doom's lexicon");
    model.update(click(doom));
    model.update(Msg::Tick);
    assert!(
        show(&mut model, W, H).contains("How should VEGA speak?"),
        "one click on a choice already went on"
    );
    draw(&mut model, W, H);
    model.update(click(doom));
    model.update(Msg::Tick);
    assert_eq!(model.home().profile.voice, "doom");
    assert!(show(&mut model, W, H).contains("Which agent thinks for VEGA?"));
}

fn asking_with(desk: &Desk, detail: &str, guard: Duration) -> (Model, Recorder) {
    let mut model = desk.model(|config| config.guard = guard);
    in_scratch(&mut model);
    for n in 0..60 {
        model.update(Msg::Trouble(format!("line number {n}")));
    }
    let agent = Recorder::default();
    model.update(Msg::AgentStarted(Box::new(agent.clone())));
    model.update(Msg::Agent(Event::Permission {
        id: "one".to_owned(),
        tool: "Bash".to_owned(),
        detail: detail.to_owned(),
    }));
    (model, agent)
}

fn asking(desk: &Desk, detail: &str) -> (Model, Recorder) {
    asking_with(desk, detail, Duration::ZERO)
}

fn guarded(desk: &Desk, detail: &str) -> (Model, Recorder) {
    asking_with(desk, detail, GUARD)
}

fn at(model: &mut Model, when: Instant, msg: Msg) -> Vec<Effect> {
    model.update(Msg::At(when, Box::new(msg)))
}

fn allowed_then(model: &mut Model, start: Instant, then: impl FnOnce(&mut Model, Instant)) {
    draw_at(model, W, H, start);
    let pressed = start + GUARD * 4;
    at(model, pressed, letter('y'));
    then(model, pressed + Duration::from_millis(1));
    at(model, pressed + GUARD * 8, Msg::Tick);
}

#[test]
fn the_help_and_the_mouse_switch_cancel_an_allow_that_waits() {
    let openers: [(&str, Msg); 2] = [
        ("F1", key(crossterm::event::KeyCode::F(1))),
        ("ctrl+t", ctrl('t')),
    ];
    for (name, opener) in openers {
        let desk = bare_desk();
        let (mut model, agent) = guarded(&desk, "ls");
        allowed_then(&mut model, Instant::now(), |model, now| {
            at(model, now, opener);
        });
        assert!(
            agent.decided().is_empty(),
            "{name} after y let the tool through"
        );
    }
}

#[test]
fn a_card_that_arrives_under_the_help_is_not_seen_until_the_help_closes() {
    let closers: [(&str, Msg); 2] = [
        ("esc", key(crossterm::event::KeyCode::Esc)),
        ("a click", click((0, 0))),
    ];
    for (name, closer) in closers {
        let desk = bare_desk();
        let (mut model, agent) = guarded(&desk, "ls");
        let start = Instant::now();
        at(&mut model, start, key(crossterm::event::KeyCode::F(1)));
        for step in 0..4 {
            draw_at(&mut model, W, H, start + GUARD * step);
        }
        let closed = start + GUARD * 4;
        at(&mut model, closed, closer);
        at(&mut model, closed + GUARD * 2, letter('y'));
        at(&mut model, closed + GUARD * 8, Msg::Tick);
        assert!(
            agent.decided().is_empty(),
            "y right after {name} closed the help allowed a card never seen"
        );
    }
}

fn answer_all(model: &mut Model) {
    let items = model.review().expect("the viewer").items.len();
    for _ in 0..items {
        model.update(letter('1'));
        model.update(key(crossterm::event::KeyCode::Tab));
    }
}

#[test]
fn the_help_cancels_a_send_that_waits() {
    let desk = desk();
    demo::seed(&desk.client, "vega").expect("the store is seeded");
    let mut model = desk.model(|config| config.guard = GUARD);
    in_scratch(&mut model);
    let effects = desk.refresh(&mut model);
    desk.perform(effects);
    let start = Instant::now();
    let effects = at(&mut model, start, ctrl('p'));
    desk.work(&mut model, effects, |model| model.review().is_some());
    draw_at(&mut model, W, H, start + GUARD * 4);
    answer_all(&mut model);
    at(&mut model, start + GUARD * 8, letter('s'));
    let card = flat(&draw_at(&mut model, W, H, start + GUARD * 8));
    assert!(card.contains("send all"), "{card}");
    let pressed = start + GUARD * 12;
    at(&mut model, pressed, key(crossterm::event::KeyCode::Enter));
    at(
        &mut model,
        pressed + Duration::from_millis(1),
        key(crossterm::event::KeyCode::F(1)),
    );
    let sent = at(&mut model, pressed + GUARD * 8, Msg::Tick);
    assert!(
        !sent.iter().any(|e| matches!(e, Effect::Send { .. })),
        "F1 after enter let the send through: {sent:?}"
    );
}

#[test]
fn the_wheel_and_a_click_on_more_below_cancel_an_allow_that_waits() {
    let desk = bare_desk();
    let (mut model, agent) = guarded(&desk, "ls");
    allowed_then(&mut model, Instant::now(), |model, now| {
        at(model, now, wheel(true));
    });
    assert!(
        agent.decided().is_empty(),
        "the wheel after y let the tool through"
    );

    let desk = bare_desk();
    let (mut model, agent) = guarded(&desk, "ls");
    let start = Instant::now();
    at(&mut model, start, wheel(true));
    let drawn = draw_at(&mut model, W, H, start);
    let below = find(&drawn, "more below");
    allowed_then(&mut model, start + GUARD * 4, |model, now| {
        at(model, now, click(below));
    });
    assert!(
        agent.decided().is_empty(),
        "a click on more below after y let the tool through"
    );
}

#[test]
fn a_stray_click_cancels_an_allow_that_waits() {
    let desk = bare_desk();
    let (mut model, agent) = guarded(&desk, "ls");
    allowed_then(&mut model, Instant::now(), |model, now| {
        at(model, now, click((0, 0)));
    });
    assert!(
        agent.decided().is_empty(),
        "a stray click after y let the tool through"
    );
}

fn long_talk(model: &mut Model) {
    for n in 0..40 {
        let text = format!("entry {n:02} {}", "word ".repeat(30));
        model.update(Msg::Trouble(text));
    }
}

fn entries(view: &[String]) -> Vec<String> {
    view.iter()
        .filter_map(|row| {
            let at = row.find("entry ")?;
            Some(row[at..at + 8].to_owned())
        })
        .collect()
}

#[test]
fn what_is_read_stays_on_the_screen_when_the_window_changes_width() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    long_talk(&mut model);
    draw(&mut model, W, H);
    for _ in 0..10 {
        model.update(wheel(true));
    }
    let wide = entries(&rows(&draw(&mut model, W, H)));
    let read = wide.last().expect("an entry on the screen").clone();
    for (w, h) in [(60, H), (W, H), (90, 20)] {
        let narrow = entries(&rows(&draw(&mut model, w, h)));
        assert!(
            narrow.contains(&read),
            "at {w} columns {read} left the screen: {narrow:?}"
        );
    }
}

#[test]
fn the_first_wheel_up_while_text_streams_moves_three_lines() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(Msg::AgentStarted(Box::new(Recorder::default())));
    long_talk(&mut model);
    write(&mut model, "go on");
    deliberate(&mut model, key(crossterm::event::KeyCode::Enter));
    let mut seen = Vec::new();
    for n in 0..30 {
        model.update(Msg::Agent(Event::Text(format!("streamed {n:02}\n\n"))));
        seen = rows(&draw(&mut model, W, H));
    }
    model.update(Msg::Agent(Event::Text("streamed late\n\n".to_owned())));
    model.update(wheel(true));
    let up = rows(&draw(&mut model, W, H));
    let last_seen = seen
        .iter()
        .rev()
        .find(|row| row.contains("streamed "))
        .expect("streamed text")
        .clone();
    let was = seen.iter().position(|row| *row == last_seen).expect("seen");
    let now = up.iter().position(|row| *row == last_seen);
    assert_eq!(
        now,
        Some(was + 3),
        "one wheel step did not move the read text by three lines:\n{}\n---\n{}",
        seen.join("\n"),
        up.join("\n")
    );
}

#[test]
fn a_card_too_long_to_show_can_still_be_denied_by_a_click() {
    let desk = bare_desk();
    let detail = (0..80)
        .map(|n| format!("step {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut model, agent) = asking(&desk, &detail);
    let drawn = draw(&mut model, W, H);
    assert!(flat(&drawn).contains("Too long"), "{}", flat(&drawn));
    deliberate(&mut model, click(find(&drawn, "n or esc deny")));
    assert_eq!(agent.decided(), [false], "a click on n deny did nothing");
}

#[test]
fn a_send_too_long_to_show_can_still_be_left_by_a_click() {
    let (desk, mut model) = seeded();
    let effects = model.update(ctrl('p'));
    desk.work(&mut model, effects, |model| model.review().is_some());
    answer_all(&mut model);
    draw(&mut model, W, 12);
    model.update(letter('s'));
    let card = draw(&mut model, W, 12);
    assert!(flat(&card).contains("Too long"), "{}", flat(&card));
    model.update(click(find(&card, "esc keep editing")));
    assert!(
        !show(&mut model, W, 12).contains("send all"),
        "a click on esc keep editing did not go back to the plan"
    );
}

#[test]
fn with_the_mouse_off_a_click_and_the_pointer_do_nothing() {
    let (_desk, mut model) = seeded();
    model.update(ctrl('t'));
    let drawn = draw(&mut model, W, H);
    let need = model.board().needs[0].task.clone();
    let at = find(&drawn, &need);
    model.update(mouse(MouseEventKind::Moved, at.0, at.1));
    let over = draw(&mut model, W, H);
    assert!(
        over.content()
            .iter()
            .all(|cell| !cell.modifier.contains(Modifier::UNDERLINED)),
        "the pointer underlines with the mouse off"
    );
    let effects = model.update(click(at));
    assert!(
        effects.is_empty(),
        "a click acted with the mouse off: {effects:?}"
    );
    assert!(model.review().is_none());
}

#[test]
fn very_small_windows_take_the_mouse_without_breaking() {
    for (w, h) in [(1, 1), (10, 5)] {
        let (desk, mut model) = seeded();
        model.update(Msg::Agent(Event::Permission {
            id: "one".to_owned(),
            tool: "Bash".to_owned(),
            detail: "ls".to_owned(),
        }));
        let poke = |model: &mut Model| {
            for msg in [
                mouse(MouseEventKind::Moved, 0, 0),
                click((0, 0)),
                click((w - 1, h - 1)),
                click((w + 5, h + 5)),
                wheel(true),
                wheel(false),
            ] {
                draw(model, w, h);
                model.update(msg);
            }
        };
        poke(&mut model);
        model.update(key(crossterm::event::KeyCode::F(1)));
        poke(&mut model);
        model.update(key(crossterm::event::KeyCode::Esc));
        model.update(key(crossterm::event::KeyCode::Esc));
        let effects = model.update(ctrl('p'));
        desk.work(&mut model, effects, |model| model.review().is_some());
        poke(&mut model);
    }
}

#[test]
fn a_question_mark_can_start_a_message() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    write(&mut model, "?why");
    let view = show(&mut model, W, H);
    assert!(view.contains("?why"), "{view}");
    assert!(!view.contains("Select and copy"), "the help opened: {view}");
}

#[test]
fn one_window_saving_its_profile_keeps_the_mouse_choice_of_another() {
    let desk = bare_desk();
    let mut first = desk.model(|_| {});
    let mut second = desk.model(|_| {});
    first.update(ctrl('t'));
    assert!(!first.home().profile.mouse);
    second.update(ctrl('c'));
    drop((first, second));
    let again = desk.model(|_| {});
    assert!(
        !again.home().profile.mouse,
        "the other window wrote its own mouse choice over the one just made"
    );
}

#[test]
fn at_the_top_a_wider_window_shows_no_empty_rows_above_the_first_line() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    long_talk(&mut model);
    draw(&mut model, 60, H);
    for _ in 0..400 {
        model.update(wheel(true));
    }
    draw(&mut model, 60, H);
    let wide = rows(&draw(&mut model, W, H));
    assert!(
        !wide[2].trim().is_empty(),
        "empty rows above the first line at the top:\n{}",
        wide.join("\n")
    );
}

#[test]
fn with_nothing_said_a_width_change_keeps_the_hint_on_the_screen() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    draw(&mut model, 12, 9);
    for _ in 0..10 {
        model.update(wheel(true));
    }
    draw(&mut model, 12, 9);
    let view = show(&mut model, 14, 9);
    assert!(view.contains("Nothing"), "the hint left the screen: {view}");
}

#[test]
fn a_right_or_middle_click_cancels_an_allow_that_waits() {
    for button in [MouseButton::Right, MouseButton::Middle] {
        let desk = bare_desk();
        let (mut model, agent) = guarded(&desk, "ls");
        allowed_then(&mut model, Instant::now(), |model, now| {
            at(model, now, mouse(MouseEventKind::Down(button), 0, 0));
        });
        assert!(
            agent.decided().is_empty(),
            "a {button:?} click after y let the tool through"
        );
    }
}

#[test]
fn a_paste_while_the_help_is_open_types_nothing_unseen() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(key(crossterm::event::KeyCode::F(1)));
    model.update(Msg::Paste("hidden words".to_owned()));
    let view = show(&mut model, W, H);
    assert!(!view.contains("hidden words"), "{view}");
    assert!(
        !view.contains("Select and copy"),
        "the paste left the help open"
    );
}

#[test]
fn at_the_top_a_taller_window_shows_no_empty_rows_above_the_first_line() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    long_talk(&mut model);
    draw(&mut model, W, 20);
    for _ in 0..400 {
        model.update(wheel(true));
    }
    draw(&mut model, W, 20);
    let tall = rows(&draw(&mut model, W, 60));
    assert!(
        !tall[2].trim().is_empty(),
        "empty rows above the first line at the top:\n{}",
        tall.join("\n")
    );
}

#[test]
fn any_button_closes_the_help() {
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        let desk = bare_desk();
        let mut model = desk.model(|_| {});
        in_scratch(&mut model);
        model.update(key(crossterm::event::KeyCode::F(1)));
        model.update(mouse(MouseEventKind::Down(button), 5, 5));
        assert!(
            !show(&mut model, W, H).contains("Select and copy"),
            "a {button:?} click left the help open"
        );
    }
}

#[test]
fn a_click_on_a_need_drawn_before_a_card_came_does_not_leave_the_card() {
    let (_desk, mut model) = seeded();
    let drawn = draw(&mut model, W, H);
    let need = find(&drawn, &model.board().needs[0].task.clone());
    model.update(Msg::AgentStarted(Box::new(Recorder::default())));
    model.update(Msg::Agent(Event::Permission {
        id: "one".to_owned(),
        tool: "Bash".to_owned(),
        detail: "ls".to_owned(),
    }));
    let effects = model.update(click(need));
    assert!(
        effects.is_empty() && model.review().is_none(),
        "a click from before the card opened a plan: {effects:?}"
    );
}

fn drag(from: (u16, u16), to: (u16, u16)) -> [Msg; 3] {
    [
        mouse(MouseEventKind::Down(MouseButton::Left), from.0, from.1),
        mouse(MouseEventKind::Drag(MouseButton::Left), to.0, to.1),
        mouse(MouseEventKind::Up(MouseButton::Left), to.0, to.1),
    ]
}

fn reversed(buffer: &Buffer, y: u16) -> Vec<u16> {
    (0..buffer.area.width)
        .filter(|&x| {
            buffer
                .cell((x, y))
                .is_some_and(|cell| cell.modifier.contains(Modifier::REVERSED))
        })
        .collect()
}

fn copied(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Copy(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_drag_highlights_the_cells_between_press_and_pointer_and_the_release_copies_them() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    let drawn = draw(&mut model, W, H);
    let from = find(&drawn, "line number 57");
    let last = find(&drawn, "line number 59");
    let to = (last.0 + 13, last.1);
    let [down, moved, up] = drag(from, to);
    assert!(copied(&model.update(down)).is_empty());
    assert!(copied(&model.update(moved)).is_empty());
    assert!(model.dirty(), "the drag did not ask for a new frame");
    let lit = draw(&mut model, W, H);
    assert_eq!(
        reversed(&lit, from.1),
        (from.0..W).collect::<Vec<_>>(),
        "the first row is not lit from the press to its end"
    );
    for y in from.1 + 1..to.1 {
        assert_eq!(reversed(&lit, y), (0..W).collect::<Vec<_>>(), "row {y}");
    }
    assert_eq!(
        reversed(&lit, to.1),
        (0..=to.0).collect::<Vec<_>>(),
        "the last row is not lit up to the pointer"
    );
    assert!(
        reversed(&lit, from.1 - 1).is_empty() && reversed(&lit, to.1 + 1).is_empty(),
        "cells outside the selection are lit"
    );
    let effects = model.update(up);
    assert_eq!(
        copied(&effects),
        vec!["line number 57\n\n  ✖ line number 58\n\n  ✖ line number 59".to_owned()],
        "{effects:?}"
    );
    let after = draw(&mut model, W, H);
    assert!(
        reversed(&after, from.1).is_empty(),
        "the highlight stayed after the copy"
    );
    assert!(
        flat(&after).contains("Copied 54 characters"),
        "nothing says it was copied:\n{}",
        rows(&after).join("\n")
    );
    model.update(letter('a'));
    assert!(
        !show(&mut model, W, H).contains("Copied"),
        "the note stays after a key"
    );
}

#[test]
fn a_drag_upwards_copies_the_same_cells_in_reading_order() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    let drawn = draw(&mut model, W, H);
    let first = find(&drawn, "line number 58");
    let last = find(&drawn, "line number 59");
    let [down, moved, up] = drag((last.0 + 13, last.1), first);
    model.update(down);
    model.update(moved);
    assert_eq!(
        copied(&model.update(up)),
        vec!["line number 58\n\n  ✖ line number 59".to_owned()]
    );
}

#[test]
fn a_click_without_a_drag_still_chooses_and_copies_nothing() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    let drawn = draw(&mut model, W, H);
    let at = find(&drawn, "F1 help");
    let [down, _, up] = drag(at, at);
    assert!(copied(&model.update(down)).is_empty());
    assert!(copied(&model.update(up)).is_empty());
    assert!(
        show(&mut model, W, H).contains("Select and copy"),
        "a click on F1 help did not open it"
    );
}

#[test]
fn the_help_says_a_drag_selects_and_copies() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    model.update(key(crossterm::event::KeyCode::F(1)));
    let help = show(&mut model, W, H);
    for want in ["Drag", "copies it", "Shift", "ctrl+t"] {
        assert!(help.contains(want), "the help lacks {want:?}:\n{help}");
    }
}

#[test]
fn the_copy_reaches_the_terminal_as_osc_52() {
    assert_eq!(osc52("line ✖\n"), "\x1b]52;c;bGluZSDinJYK\x07");
}

#[test]
fn a_drag_that_closes_the_help_or_leaves_the_screen_copies_nothing() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    model.update(key(crossterm::event::KeyCode::F(1)));
    draw(&mut model, W, H);
    for msg in drag((2, 4), (30, 8)) {
        assert!(copied(&model.update(msg)).is_empty(), "the help was copied");
    }
    let drawn = draw(&mut model, W, H);
    let from = find(&drawn, "line number 58");
    let [down, moved, up] = drag(from, (from.0 + 5, from.1 + 2));
    model.update(down);
    model.update(moved);
    model.update(key(crossterm::event::KeyCode::F(1)));
    let help = draw(&mut model, W, H);
    assert!(
        (from.1..=from.1 + 2).all(|y| reversed(&help, y).is_empty()),
        "the highlight shows over the help"
    );
    model.update(key(crossterm::event::KeyCode::Esc));
    assert!(
        copied(&model.update(up)).is_empty(),
        "a drag that outlived its screen copied the help"
    );
}

#[test]
fn turning_the_mouse_off_or_resizing_mid_drag_drops_the_highlight() {
    let desk = bare_desk();
    let mut model = talkative(&desk);
    let drawn = draw(&mut model, W, H);
    let from = find(&drawn, "line number 58");
    let [down, moved, _] = drag(from, (from.0 + 5, from.1 + 2));
    model.update(down);
    model.update(moved);
    model.update(ctrl('t'));
    let off = draw(&mut model, W, H);
    assert!(reversed(&off, from.1).is_empty(), "the highlight stuck");
    model.update(ctrl('t'));
    let [down, moved, up] = drag(from, (from.0 + 5, from.1 + 2));
    model.update(down);
    model.update(moved);
    model.update(Msg::Resize(W, H));
    assert!(
        copied(&model.update(up)).is_empty(),
        "a resized drag copied"
    );
}
