mod support;

use std::time::{Duration, Instant};

use serde_json::json;
use support::{
    alt, asking, bare_desk, board_of, draw, draw_at, flat, letter, plan_folder, show, show_at,
    write_file,
};
use vega::core::Event;
use vega::tui::{Effect, GUARD, Msg};

const HOUR: Duration = Duration::from_secs(3600);

fn asks(id: &str, detail: &str) -> Msg {
    Msg::Agent(Event::Permission {
        id: id.to_owned(),
        tool: "Bash".to_owned(),
        detail: detail.to_owned(),
        always: None,
    })
}

#[test]
fn a_resize_makes_the_approval_card_count_as_not_yet_drawn() {
    let desk = bare_desk();
    let mut model = desk.model(|config| config.guard = GUARD);
    let shown = Instant::now() + HOUR;
    model.update_at(asks("p1", "rm -rf build"), shown);
    draw_at(&mut model, 120, 34, shown);
    model.update_at(Msg::Resize(100, 30), shown + HOUR);
    model.update_at(letter('y'), shown + 2 * HOUR);
    model.update_at(Msg::Tick, shown + 3 * HOUR);
    assert_eq!(
        model.asked().count(),
        1,
        "a y read after a resize, before the card was drawn again, answered"
    );
    let view = flat(&draw_at(&mut model, 100, 30, shown + 4 * HOUR));
    assert!(view.contains("rm -rf build"), "{view}");

    model.update_at(letter('y'), shown + 5 * HOUR);
    let view = flat(&draw_at(&mut model, 100, 30, shown + 5 * HOUR));
    assert!(view.contains("Allowing Bash… any key cancels"), "{view}");
    model.update_at(Msg::Resize(120, 34), shown + 5 * HOUR + GUARD / 2);
    model.update_at(Msg::Tick, shown + 6 * HOUR);
    assert_eq!(
        model.asked().count(),
        1,
        "an allow went through although the card changed size under it"
    );
    let view = show_at(&mut model, shown + 6 * HOUR);
    assert!(!view.contains("any key cancels"), "{view}");

    model.update_at(letter('y'), shown + 7 * HOUR);
    model.update_at(Msg::Tick, shown + 8 * HOUR);
    assert_eq!(model.asked().count(), 0, "a y alone still answers");
}

#[test]
fn the_plan_does_not_cover_a_tool_that_waits_for_an_answer() {
    let desk = bare_desk();
    write_file(
        &plan_folder(&desk, "builder").join("plan.md"),
        b"# Plan\n\n## Cache\n\nKeep results for a day.\n",
    );
    let question =
        json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk."});
    let mut model = desk.model(|_| {});
    model.update(board_of(vec![asking("builder", Some("plan.md"), question)]));
    let effects = model.update(alt('n'));
    assert!(matches!(effects[..], [Effect::OpenPlan(_)]), "{effects:?}");
    model.update(asks("p1", "rm -rf build"));
    draw(&mut model, 120, 34);
    model.update(letter('y'));
    let effects = desk.answer(&mut model, effects);
    assert!(effects.is_empty(), "{effects:?}");
    assert!(
        model.review().is_none(),
        "the plan took the screen while a tool waited for an answer"
    );
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("rm -rf build")
            && view.contains(
                "VEGA waits for your answer to the card below: answer it, then open the plan again."
            ),
        "{view}"
    );
    assert_eq!(model.asked().count(), 1);
}

#[test]
fn the_first_run_does_not_cover_a_tool_that_waits_for_an_answer() {
    let desk = bare_desk();
    let mut model = desk.newcomer(|_| {});
    model.update(asks("p1", "rm -rf build"));
    let effects = model.update(letter(' '));
    assert!(
        effects.is_empty() && model.found().is_none(),
        "the first run began over an open request: {effects:?}"
    );
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("rm -rf build")
            && view
                .contains("VEGA waits for your answer to the card below. Setup starts after that."),
        "{view}"
    );
    let effects = model.update(letter('n'));
    assert_eq!(model.asked().count(), 0);
    assert!(
        matches!(effects[..], [Effect::RunChecks { .. }]),
        "once the request is answered the first run begins: {effects:?}"
    );
}
