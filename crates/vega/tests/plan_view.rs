mod support;

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use ratatui::buffer::Buffer;
use ratatui::style::Color;
use serde_json::json;
use support::{
    Desk, PACE, PATIENCE, allowed, alt, asking, bare_desk, board_of, deliberate, desk, draw,
    draw_at, enter, flat, harmless, in_scratch, key, letter, on_the_wire, own_colours_only, page,
    plan_folder, rows, show, show_at, write, write_file,
};
use vega::fleet::Role;
use vega::tui::{Effect, GUARD, Model, Msg, Who};
use vega::{demo, first_light};

fn seeded(change: impl FnOnce(&mut vega::tui::Config)) -> (Desk, Model) {
    let desk = desk();
    demo::seed(&desk.client, "vega").expect("the store is seeded");
    let mut model = desk.model(change);
    in_scratch(&mut model);
    let effects = desk.refresh(&mut model);
    desk.perform(effects);
    (desk, model)
}

fn state(model: &Model) -> vega::plan::State {
    model.review().expect("the viewer is open")
}

fn pictured(buffer: &Buffer) -> usize {
    buffer
        .content()
        .iter()
        .filter(|cell| matches!((cell.fg, cell.bg), (Color::Rgb(..), Color::Rgb(..))))
        .inspect(|cell| assert_eq!(cell.symbol(), "▀", "{cell:?}"))
        .count()
}

fn to_the_picture(model: &mut Model) {
    let s = state(model);
    let at = s
        .blocks
        .iter()
        .position(|block| block.src == "wait-times.png")
        .expect("the plan has a picture");
    for _ in s.cursor..at {
        model.update(letter('j'));
    }
    assert_eq!(state(model).cursor, at);
}

fn pictures_arrive(desk: &Desk, model: &mut Model, w: u16, h: u16) -> Buffer {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let drawn = draw(model, w, h);
        if pictured(&drawn) > 0 {
            return drawn;
        }
        let effects = model.update(Msg::Focus(true));
        assert!(
            effects
                .iter()
                .all(|e| matches!(e, Effect::ReadPicture { .. })),
            "{effects:?}"
        );
        desk.perform(effects);
        let left = deadline.saturating_duration_since(Instant::now());
        let read = desk.inbox.recv_timeout(left).expect("the picture");
        assert!(matches!(read, Msg::Picture { .. }), "{read:?}");
        model.update(read);
    }
}

#[test]
fn a_worker_asks_inside_its_plan_and_the_answer_goes_back_through_fleet() {
    let desk = desk();
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    let client = Arc::clone(&desk.client);
    let worker = std::thread::spawn(move || first_light::run(&client, "vega", PACE, 400));
    let deadline = Instant::now() + PATIENCE;
    while model.board().needs.is_empty() {
        assert!(
            !worker.is_finished(),
            "the worker stopped before asking: {:?}",
            worker.join()
        );
        assert!(Instant::now() < deadline, "the worker never asked");
        std::thread::sleep(Duration::from_millis(50));
        desk.refresh(&mut model);
    }
    let need = &model.board().needs[0];
    assert_eq!(
        (need.task.as_str(), need.artifact.as_str()),
        ("first-light", "plan")
    );
    desk.open_plan(&mut model);
    let view = show(&mut model, 120, 34);
    for want in [
        "first-light asks you about “First light” r1",
        "Q1",
        "Tone of the greeting",
        "the file says: Welcome.",
        "┌",
        "Choice",
        "★ recommended: it is exact",
        "1 A Plain ★",
    ] {
        assert!(view.contains(want), "the plan view lacks {want:?}:\n{view}");
    }
    let s = state(&model);
    assert_eq!(
        s.blocks[s.cursor].text, "The greeting",
        "the cursor is not on the part the question concerns"
    );
    let pointed = rows(&draw(&mut model, 120, 34))
        .into_iter()
        .find(|row| row.contains("The greeting"))
        .expect("the heading");
    assert!(pointed.starts_with("Q1  ▌ The greeting"), "{pointed:?}");

    model.update(letter('2'));
    model.update(letter('c'));
    model.update(Msg::Paste("Use my\nname".to_owned()));
    assert_eq!(state(&model).comments.len(), 0, "a paste sent the comment");
    let typing = show(&mut model, 120, 34);
    assert!(typing.contains("✎ Use my name"), "{typing}");
    model.update(enter());
    let s = state(&model);
    assert_eq!(s.picks.get("tone").map(String::as_str), Some("B"));
    assert_eq!(
        (s.comments[0].quote.as_str(), s.comments[0].text.as_str()),
        ("The greeting", "Use my name")
    );

    let draft = fs::read_dir(desk.home("home").join("drafts"))
        .expect("the drafts")
        .count();
    assert_eq!(draft, 1, "the draft is kept on disk");
    let effects = model.update(key(KeyCode::Esc));
    assert!(
        effects.is_empty() && model.review().is_none(),
        "{effects:?}"
    );
    assert!(show(&mut model, 120, 34).contains("enter send"));
    desk.open_plan(&mut model);
    let s = state(&model);
    assert_eq!(
        (s.picks.get("tone").map(String::as_str), s.comments.len()),
        (Some("B"), 1),
        "the draft was lost on leaving the viewer"
    );

    let asked = show(&mut model, 120, 34);
    for want in [
        "first-light asks you about “First light” r1",
        "★ recommended: it is exact",
    ] {
        assert!(asked.contains(want), "no {want:?} in:\n{asked}");
    }
    model.update(letter('s'));
    let confirm = show(&mut model, 120, 34);
    for want in [
        "send all",
        "This goes to first-light through Fleet, in this order:",
        "fleet send first-light --about=plan@1 --anchor=The greeting",
        "thread: Use my name",
        "fleet send first-light --answers=gate-approval-g1",
        "answer: 1. Tone of the greeting: B Doom's lexicon",
        "enter send esc keep editing A key or a click.",
    ] {
        assert!(confirm.contains(want), "no {want:?} in:\n{confirm}");
    }
    for pasted in ["\n", "\r", "enter", "y\n"] {
        let did = model.update(Msg::Paste(pasted.to_owned()));
        assert!(did.is_empty(), "a pasted Enter sent the answers: {did:?}");
    }
    assert!(show(&mut model, 120, 34).contains("send all"));
    let answered = |desk: &Desk| {
        let tasks = desk.client.tasks().expect("the Tasks");
        let task = tasks
            .into_iter()
            .find(|task| task.name() == "first-light")
            .expect("the worker");
        task.status
    };
    assert!(answered(&desk).answered.is_empty());

    let effects = deliberate(&mut model, enter());
    assert!(
        matches!(&effects[..], [Effect::Send { task, sends }] if task == "first-light" && sends.len() == 2),
        "{effects:?}"
    );
    assert!(model.sending());
    let waiting = show(&mut model, 120, 34);
    assert!(waiting.contains("· sending through Fleet"), "{waiting}");
    assert!(
        model.update(enter()).is_empty(),
        "a second Enter sent twice"
    );
    desk.work(&mut model, effects, |model| !model.sending());
    let sent = show(&mut model, 120, 34);
    assert!(
        sent.contains("✔ Sent to first-light through Fleet.")
            && sent.contains("Any key or a click returns to the conversation."),
        "{sent}"
    );
    assert_eq!(
        fs::read_dir(desk.home("home").join("drafts"))
            .expect("the drafts")
            .count(),
        0,
        "a sent draft is forgotten"
    );
    model.update(letter(' '));
    assert!(model.review().is_none());
    assert!(
        model
            .log()
            .iter()
            .any(|e| e.who == Who::Answer
                && e.text
                    == "You answered first-light on “First light”:\n1. Tone of the greeting: B Doom's lexicon\nWith 1 comment on the plan."),
        "{:?}",
        model.log()
    );
    worker
        .join()
        .expect("the worker thread")
        .expect("the worker delivers");
    let status = answered(&desk);
    assert!(status.answered.contains_key("gate-approval-g1"));
    assert_eq!(status.threads.len(), 1, "{:?}", status.threads);
    let result = status.result.expect("the result");
    assert_eq!(result.outcome, "shipped");
    let greeting = desk
        .client
        .scratch_workspace("first-light")
        .join("greeting.txt");
    let words = fs::read_to_string(greeting).expect("the greeting");
    assert_eq!(words, "Welcome.\n");
    assert!(
        result
            .summary
            .ends_with("the plain greeting whatever was picked: Welcome.")
            && !result.summary.contains("the tone you picked"),
        "B was picked, and the result claims the file follows the pick: {}",
        result.summary
    );
}

#[test]
fn a_reading_window_sends_nothing() {
    let (desk, mut model) = seeded(|_| {});
    model.update(Msg::Role(Role::Reader, "a reading window".to_owned()));
    desk.open_plan(&mut model);
    for _ in 0..3 {
        model.update(letter('1'));
        model.update(key(KeyCode::Tab));
    }
    assert_eq!(state(&model).picks.len(), 3);
    model.update(letter('s'));
    assert!(show(&mut model, 120, 34).contains("--answers=gate-approval-g1"));
    let effects = deliberate(&mut model, enter());
    assert!(effects.is_empty(), "a reading window sent: {effects:?}");
    assert!(!model.sending());
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains(
            "Fleet refused after 0 sent: this window only reads: answer in the real VEGA (ctrl+o)"
        ),
        "{view}"
    );
    let s = state(&model);
    assert!(!s.sent && s.picks.len() == 3, "the picks are kept: {s:?}");
    let tasks = desk.client.tasks().expect("the Tasks");
    assert!(
        tasks.iter().all(|task| task.status.answered.is_empty()),
        "Fleet recorded an answer from a reading window"
    );
}

#[test]
fn the_plan_shows_its_diagram_its_table_and_its_picture() {
    let (desk, mut model) = seeded(|config| config.pictures = true);
    desk.open_plan(&mut model);
    let wide = rows(&draw(&mut model, 120, 40));
    let flow = wide
        .iter()
        .position(|row| row.contains("│ API │ ──▶ │ Queue │ ──▶ │ Export worker │"))
        .unwrap_or_else(|| panic!("no diagram in:\n{}", wide.join("\n")));
    assert!(wide[flow - 1].contains("╭─────╮     ╭───────╮"), "{wide:?}");
    assert!(wide[flow + 1].contains("╰─────╯     ╰───────╯"), "{wide:?}");
    let text = wide.join("\n");
    for want in [
        "EXPORT PIPELINE",
        "━━━━━━━━━━━━━━━",
        "┌────────────────┬──────────────────────┬─────────────────┬──────────────────────────┐",
        "│ Option         │ Runs on              │ Adds to operate │ Loses jobs on restart    │",
        "├────────────────┼",
        "│ Redis Streams  │ a new Redis          │ one service     │ only without persistence │",
        "Q1  ▌ Queue",
        "Q1 ○   Q2 ○   Q3 ○",
        "1 A Postgres table ★",
        "one migration; jobs survive a restart; no new service",
    ] {
        assert!(text.contains(want), "no {want:?} in:\n{text}");
    }
    for (w, h) in [(140, 40), (100, 30), (72, 20), (60, 24)] {
        let view = show(&mut model, w, h);
        assert!(
            view.contains("Q1") && view.contains("Queue backend"),
            "at {w}x{h} the question is lost:\n{view}"
        );
    }
    desk.perform(model.update(key(KeyCode::Up)));
    desk.perform(model.update(key(KeyCode::Up)));
    let narrow = rows(&draw(&mut model, 60, 30)).join("\n");
    assert!(
        narrow.contains("▢ API") && narrow.contains("↓") && narrow.contains("▢ Email link"),
        "a narrow window stacks the diagram:\n{narrow}"
    );

    to_the_picture(&mut model);
    let drawn = pictures_arrive(&desk, &mut model, 120, 40);
    let cells = pictured(&drawn);
    assert_eq!(cells, 56 * 11, "the picture is 56 half-block columns wide");
    let view = flat(&drawn);
    assert!(
        view.contains("▣ Export wait time before and after, invented numbers (b: in the browser)"),
        "{view}"
    );
    let colours: std::collections::BTreeSet<String> = drawn
        .content()
        .iter()
        .filter(|cell| cell.symbol() == "▀")
        .map(|cell| format!("{:?}", cell.fg))
        .collect();
    assert!(colours.len() >= 3, "the chart's bars are lost: {colours:?}");
    let wire = on_the_wire(&mut model);
    assert!(
        wire.contains("38;2;28;32;39") && wire.contains("48;2;"),
        "the picture is not on the wire"
    );
    let rest: Vec<String> = wire
        .split("\u{1b}[")
        .filter(|part| !part.contains('▀'))
        .map(|part| format!("\u{1b}[{part}"))
        .collect();
    own_colours_only(&rest.join(""));

    let (desk, mut plain) = seeded(|_| {});
    desk.open_plan(&mut plain);
    to_the_picture(&mut plain);
    let drawn = draw(&mut plain, 120, 40);
    let asked = plain.update(Msg::Focus(true));
    assert!(asked.is_empty(), "a picture was read: {asked:?}");
    assert_eq!(pictured(&drawn), 0);
    assert!(flat(&drawn).contains("▣ Export wait time"));
}

#[test]
fn the_viewer_uses_only_the_terminals_own_colours() {
    let (desk, mut model) = seeded(|config| (config.quiet, config.still) = (false, false));
    model.update(letter(' '));
    desk.open_plan(&mut model);
    let mut screens = Vec::new();
    let mut wires = Vec::new();
    let mut look = |model: &mut Model| {
        model.update(Msg::Tick);
        for (w, h) in [(120, 40), (72, 20), (44, 14), (30, 8)] {
            screens.push(draw(model, w, h));
        }
        wires.push(on_the_wire(model));
    };
    look(&mut model);
    for step in [
        letter('j'),
        letter('v'),
        letter('j'),
        letter('c'),
        letter('x'),
        enter(),
        letter('1'),
        key(KeyCode::Tab),
        letter('a'),
        letter('y'),
        enter(),
        key(KeyCode::Tab),
        letter('2'),
        letter('s'),
    ] {
        model.update(step);
        look(&mut model);
    }
    let effects = deliberate(&mut model, enter());
    assert!(matches!(effects[..], [Effect::Send { .. }]), "{effects:?}");
    look(&mut model);
    desk.work(&mut model, effects, |model| !model.sending());
    look(&mut model);
    for screen in &screens {
        assert!(allowed(screen) > 0);
        harmless(screen);
    }
    for wire in &wires {
        own_colours_only(wire);
    }
    let seen = screens.iter().map(flat).collect::<Vec<_>>().join("\n");
    for want in [
        "✎ 1",
        "↩ you asked: y",
        "Q1 ● A",
        "Q2 ↩",
        "The answer itself waits",
        "· sending through Fleet",
        "✔ Sent to export-pipeline through Fleet.",
    ] {
        assert!(seen.contains(want), "the scan never saw {want:?}");
    }
}

#[test]
fn the_page_is_linked_live_and_can_only_ask_the_terminal_to_confirm() {
    let (desk, mut model) = seeded(|_| {});
    desk.open_plan(&mut model);
    let effects = model.update(letter('b'));
    assert!(
        matches!(effects[..], [Effect::StartPage { .. }]),
        "{effects:?}"
    );
    let effects = desk.answer(&mut model, effects);
    assert!(effects.is_empty(), "a browser was opened: {effects:?}");
    let url = model.page_url().expect("the page");
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");
    let view = show(&mut model, 160, 34);
    assert!(
        view.contains(&format!("Page open on this machine only: {url}")),
        "{view}"
    );
    assert_eq!(
        fs::read_to_string(desk.home("home").join("page-url")).expect("the address"),
        format!("{url}\n")
    );
    let ok = |reply: Option<support::Reply>| reply.expect("the page answers").status;
    assert_eq!(ok(page(&url, "GET", "", "")), 200);

    assert_eq!(ok(page(&url, "POST", "act", r#"{"op":"send"}"#)), 204);
    model.update(Msg::Tick);
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("Nothing to send yet: pick, comment or ask back first."),
        "{view}"
    );

    model.update(letter('1'));
    model.update(letter('s'));
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("2 still open: answer each question, or ask back on it, then send."),
        "{view}"
    );
    model.update(letter('1'));

    for item in ["queue", "link", "rollout"] {
        let pick = format!(r#"{{"op":"pick","item":"{item}","key":"B"}}"#);
        assert_eq!(ok(page(&url, "POST", "act", &pick)), 204);
    }
    model.update(letter('j'));
    model.update(Msg::Tick);
    let s = state(&model);
    assert_eq!(
        s.picks.get("queue").map(String::as_str),
        Some("B"),
        "a pick on the page did not reach the terminal"
    );
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("Q1 ● B") && view.contains("● linked with the browser page"),
        "{view}"
    );
    let on_page = page(&url, "GET", "state", "").expect("the state");
    let theirs: vega::plan::State = serde_json::from_str(&on_page.body).expect("a state");
    assert_eq!(
        theirs.cursor, s.cursor,
        "moving in the terminal did not reach the page"
    );

    assert_eq!(ok(page(&url, "POST", "act", r#"{"op":"send"}"#)), 204);
    let effects = model.update(Msg::Tick);
    assert!(effects.is_empty(), "the page sent by itself: {effects:?}");
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("send all") && view.contains("A key or a click."),
        "the page's request did not open the confirmation:\n{view}"
    );
    assert_eq!(ok(page(&url, "POST", "act", r#"{"op":"send"}"#)), 204);
    assert_eq!(ok(page(&url, "POST", "act", r#"{"op":"confirm"}"#)), 400);
    let effects = model.update(Msg::Tick);
    effects
        .iter()
        .for_each(|e| assert!(!matches!(e, Effect::Send { .. })));
    assert!(!model.sending() && !state(&model).sent);
    let tasks = desk.client.tasks().expect("the Tasks");
    assert!(tasks.iter().all(|task| task.status.answered.is_empty()));

    model.update(key(KeyCode::Esc));
    let effects = model.update(key(KeyCode::Esc));
    assert!(
        matches!(effects[..], [Effect::ClosePage(_)]),
        "leaving the viewer closes its page: {effects:?}"
    );
    desk.perform(effects);
    assert!(
        !desk.home("home").join("page-url").exists(),
        "the address of a closed page was left behind"
    );
    let deadline = Instant::now() + PATIENCE;
    while page(&url, "GET", "", "").is_some() {
        assert!(Instant::now() < deadline, "the page outlived its viewer");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_send_fleet_refuses_keeps_the_answers() {
    let desk = bare_desk();
    write_file(
        &plan_folder(&desk, "builder").join("plan.md"),
        b"# Plan\n\n## Cache\n\nKeep results for a day.\n",
    );
    let question = json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk. Recommend B: it survives."});
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(board_of(vec![asking("builder", Some("plan.md"), question)]));
    desk.open_plan(&mut model);
    let view = show(&mut model, 120, 34);
    for want in [
        "builder asks you about “An invented plan” r3",
        "Cache",
        "1 A memory",
        "2 B disk ★",
        "★ recommended: it survives",
    ] {
        assert!(view.contains(want), "no {want:?} in:\n{view}");
    }
    model.update(letter('2'));
    model.update(letter('s'));
    let effects = deliberate(&mut model, enter());
    assert!(matches!(effects[..], [Effect::Send { .. }]), "{effects:?}");
    desk.work(&mut model, effects, |model| !model.sending());
    let view = show(&mut model, 160, 34);
    assert!(
        view.contains("Fleet refused after 0 sent: the fleet program could not be started"),
        "{view}"
    );
    let s = state(&model);
    assert!(!s.sent, "a refused answer was marked sent");
    assert_eq!(s.picks.get("1").map(String::as_str), Some("B"));
    model.update(letter('1'));
    assert_eq!(
        state(&model).picks.get("1").map(String::as_str),
        Some("A"),
        "after a refusal the answers can still change"
    );
    assert_eq!(
        fs::read_dir(desk.home("home").join("drafts"))
            .expect("the drafts")
            .count(),
        1
    );
}

#[test]
fn a_hostile_worker_cannot_leave_its_lane_or_draw_on_the_viewer() {
    let (desk, mut model) = seeded(|_| {});
    let hostile = json!({"kind": "Question", "id": "gate-hostile", "text": "pick",
        "items": [{"id": "i\u{1b}[2J", "title": "T\u{1b}[2J", "recommend": "A\u{1b}[2J",
            "options": [{"key": "A\u{1b}[2J", "label": "Redis\u{1b}[2J\u{1b}[H"}]}]});
    desk.client
        .declare("docs-refresh", &hostile)
        .expect("Fleet records the Question");
    let effects = desk.refresh(&mut model);
    desk.perform(effects);
    let index = model
        .board()
        .needs
        .iter()
        .position(|need| need.id == "gate-hostile")
        .expect("the hostile Question shows as a need");
    model.update(key(KeyCode::Tab));
    for _ in 0..index {
        model.update(key(KeyCode::Down));
    }
    desk.open_plan(&mut model);
    assert_eq!(state(&model).task, "docs-refresh");
    model.update(letter('1'));
    model.update(letter('c'));
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("This question has no plan to comment on") && !view.contains("✎"),
        "a comment was offered on a question that has no plan:\n{view}"
    );
    model.update(letter('a'));
    model.update(letter('s'));
    for (w, h) in [(120, 34), (72, 20)] {
        let drawn = draw(&mut model, w, h);
        harmless(&drawn);
        let view = flat(&drawn);
        assert!(
            view.contains("send all") && view.contains("Redis[2J[H"),
            "the confirmation is missing:\n{view}"
        );
    }
}

#[test]
fn a_hostile_plan_stays_inside_its_workspace_and_its_cells() {
    let desk = bare_desk();
    let folder = plan_folder(&desk, "intruder");
    let secret = desk.dir.path().join("fleet").join("secret.png");
    write_file(&secret, &demo::chart());
    write_file(&folder.join("chart.png"), &demo::chart());
    write_file(&folder.join("notes.png"), b"not a picture at all");
    image::RgbImage::from_pixel(1, 4000, image::Rgb([200, 10, 10]))
        .save(folder.join("tall.png"))
        .expect("a tall picture");
    image::RgbImage::from_pixel(5000, 2, image::Rgb([200, 10, 10]))
        .save(folder.join("huge.png"))
        .expect("a picture wider than VEGA reads");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&secret, folder.join("link.png")).expect("a link");
    let long = "x".repeat(900);
    let plan = format!(
        "# Loud\u{1b}[2J\u{1b}[H plan\u{202e}\n\n\
         Body\u{9b}31m with \u{1b}]0;title\u{7} and a\ttab\u{200b}.\n\n\
         ```flow\nA\u{1b}[2J -> {long} -> C\n```\n\n\
         | Name\u{1b}[H | {long} |\n| --- | --- |\n| a | b\u{1b}[2J |\n\n\
         ```\ncode\u{1b}[2J {long}\n```\n\n\
         - item\u{1b}[2J\n\n\
         ![inside](chart.png)\n\n\
         ![outside](../secret.png)\n\n\
         ![rooted](/etc/hostname)\n\n\
         ![linked](link.png)\n\n\
         ![broken](notes.png)\n\n\
         ![tall](tall.png)\n\n\
         ![huge](huge.png)\n\n\
         ![dots](..)\n"
    );
    write_file(&folder.join("plan.md"), plan.as_bytes());
    let question = json!({"kind": "Question", "id": "gate\u{1b}[2J-1", "text": "ignored",
        "items": [{"id": "q", "title": format!("Title\u{1b}[2J {long}"), "anchor": "Loud",
            "recommend": "A", "reason": "because\u{1b}[H\u{202e}",
            "options": [{"key": "A", "label": format!("Label\u{1b}[2J {long}"), "changes": "changes\u{1b}[2J"}]}]});
    let mut model = desk.model(|config| config.pictures = true);
    model.update(board_of(vec![asking(
        "intruder\u{1b}[2J",
        Some("plan.md"),
        question.clone(),
    )]));
    let effects = model.update(alt('n'));
    assert!(matches!(effects[..], [Effect::OpenPlan(_)]), "{effects:?}");
    desk.work(&mut model, effects, |model| model.review().is_some());
    assert_eq!(
        state(&model).artifact,
        "",
        "a Task named with control characters found another Task's folder"
    );
    let refused = |model: &mut Model, what: &str| {
        model.update(letter('1'));
        model.update(letter('s'));
        let view = show(model, 160, 40);
        let want = format!(
            "Nothing was sent: {what} starts with - or holds hidden characters, so VEGA will not pass it to Fleet."
        );
        assert!(
            view.contains(&want) && !view.contains("send all"),
            "an answer was offered to be sent under a name that is not the one shown:\n{view}"
        );
        model.update(key(KeyCode::Esc));
    };
    refused(&mut model, "the Task's name");

    let mut named = question.clone();
    for (task, id, what) in [
        ("-intruder", "gate-1", "the Task's name"),
        ("intruder", "gate\u{1b}[2J-1", "the question's id"),
        ("intruder", "--gate", "the question's id"),
    ] {
        named["id"] = json!(id);
        model.update(board_of(vec![asking(task, None, named.clone())]));
        desk.open_plan(&mut model);
        refused(&mut model, what);
    }
    named["id"] = json!("gate-1");
    let mut odd_plan = asking("intruder", Some("plan.md"), named);
    odd_plan.status.declared[1].id = "plan\u{9b}31m".to_owned();
    model.update(board_of(vec![odd_plan]));
    desk.open_plan(&mut model);
    refused(&mut model, "the plan's id");

    let question = json!({"kind": "Question", "id": "gate-1", "text": "ignored",
        "items": question["items"].clone()});
    model.update(board_of(vec![asking(
        "intruder",
        Some("plan.md"),
        question,
    )]));
    desk.open_plan(&mut model);
    let s = state(&model);
    assert_eq!(s.artifact, "plan");
    assert_eq!(s.blocks[0].text, "Loud[2J[H plan");
    let mut pictures = 0;
    for _ in 0..s.blocks.len() + 2 {
        for (w, h) in [(120, 40), (60, 20), (20, 8)] {
            draw(&mut model, w, h);
            for effect in model.update(Msg::Focus(true)) {
                let Effect::ReadPicture { path, .. } = &effect else {
                    panic!("drawing a plan asked for {effect:?}");
                };
                assert_eq!(
                    path.parent(),
                    Some(fs::canonicalize(&folder).expect("the folder").as_path()),
                    "a picture outside the plan's folder was asked for"
                );
                desk.runner.perform(effect);
                let read = desk.inbox.recv_timeout(PATIENCE).expect("the picture");
                if let Msg::Picture { path, rows, .. } = &read {
                    let name = path.file_name().expect("a name").to_string_lossy();
                    let lines = rows.as_ref().map(Vec::len);
                    match name.as_ref() {
                        "chart.png" => assert!(lines.is_some(), "the plan's own picture"),
                        "tall.png" => assert!(
                            lines.is_some_and(|lines| lines <= 56),
                            "a tall picture floods the screen: {lines:?}"
                        ),
                        _ => assert_eq!(lines, None, "{name} was read"),
                    }
                    pictures += 1;
                }
                model.update(read);
            }
            let drawn = draw(&mut model, w, h);
            harmless(&drawn);
            for cell in drawn.content() {
                let fixed = matches!(cell.fg, Color::Rgb(..)) || cell.bg != Color::Reset;
                assert!(!fixed || cell.symbol() == "▀", "{cell:?}");
            }
        }
        model.update(letter('j'));
    }
    assert!(pictures >= 6, "only {pictures} pictures were asked for");
    let view = show(&mut model, 120, 40);
    assert!(view.contains("▣ dots"), "{view}");

    model.update(letter('1'));
    model.update(letter('c'));
    write(&mut model, "note");
    model.update(enter());
    model.update(letter('s'));
    let roomy = show(&mut model, 120, 40);
    assert!(roomy.contains("enter send"), "{roomy}");
    let drawn = draw(&mut model, 120, 20);
    harmless(&drawn);
    let confirm = flat(&drawn);
    assert!(
        confirm.contains("more lines")
            && confirm.contains("Too long to show whole here, so it cannot be sent.")
            && !confirm.contains("enter send"),
        "{confirm}"
    );
    let mut effects = model.update(enter());
    effects.extend(model.update(Msg::Tick));
    assert!(
        effects.is_empty() && !model.sending(),
        "answers that could not be shown whole were sent: {effects:?}"
    );

    let far = json!({"kind": "Question", "id": "gate-2", "text": "1. Pick: A one, B two."});
    for path in ["../../fleet.toml", "../intruder/plan.md", "/etc/hostname"] {
        model.update(key(KeyCode::Esc));
        model.update(key(KeyCode::Esc));
        model.update(board_of(vec![asking("reader", Some(path), far.clone())]));
        desk.open_plan(&mut model);
        let s = state(&model);
        assert!(
            s.artifact.is_empty() && s.source.is_empty() && s.title == "Question from reader",
            "{path} was read from outside the workspace: {s:?}"
        );
        assert_eq!(s.blocks.len(), 1, "{:?}", s.blocks);
    }
}

const HOUR: Duration = Duration::from_secs(3600);

fn one_question(desk: &Desk, change: impl FnOnce(&mut vega::tui::Config)) -> Model {
    write_file(
        &plan_folder(desk, "builder").join("plan.md"),
        b"# Plan\n\n## Cache\n\nKeep results for a day.\n",
    );
    let question = json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk. Recommend B: it survives."});
    let mut model = desk.model(change);
    model.update(board_of(vec![asking("builder", Some("plan.md"), question)]));
    desk.open_plan(&mut model);
    model
}

#[test]
fn a_pasted_answer_never_sends() {
    let desk = bare_desk();
    let mut model = one_question(&desk, |config| config.guard = GUARD);
    in_scratch(&mut model);
    let mut clock = Instant::now();
    let mut after = move |wait: Duration| {
        clock += wait;
        clock
    };
    let ms = Duration::from_millis;
    draw_at(&mut model, 120, 34, after(ms(1000)));

    let mut did = Vec::new();
    after(ms(1000));
    for c in "1. yes".chars() {
        did.extend(model.update_at(letter(c), after(ms(1))));
    }
    did.extend(model.update_at(enter(), after(ms(1))));
    for wait in [GUARD, HOUR] {
        did.extend(model.update_at(Msg::Tick, after(wait)));
        let view = show_at(&mut model, after(ms(1)));
        assert!(
            !view.contains("send all"),
            "a pasted s opened the confirmation:\n{view}"
        );
    }
    did.extend(model.update_at(letter('v'), after(HOUR)));
    did.extend(model.update_at(letter('s'), after(GUARD - ms(1))));
    let view = show_at(&mut model, after(ms(1)));
    assert!(
        view.contains("Not opened: press s on its own, after a pause."),
        "{view}"
    );
    did.extend(model.update_at(letter('v'), after(HOUR)));
    assert!(did.is_empty(), "pasted text sent an answer: {did:?}");
    assert!(!model.sending() && !state(&model).sent);
    assert_eq!(state(&model).picks.get("1").map(String::as_str), Some("A"));

    did.extend(model.update_at(letter('s'), after(HOUR)));
    did.extend(model.update_at(enter(), after(HOUR)));
    did.extend(model.update_at(Msg::Tick, after(HOUR)));
    assert!(
        did.is_empty(),
        "Enter sent before the card was drawn: {did:?}"
    );
    let view = show_at(&mut model, after(HOUR));
    assert!(
        view.contains("send all") && view.contains("enter send"),
        "{view}"
    );
    did.extend(model.update_at(enter(), after(GUARD - ms(1))));
    did.extend(model.update_at(Msg::Tick, after(HOUR)));
    assert!(did.is_empty(), "Enter sent before a pause: {did:?}");
    let view = show_at(&mut model, after(ms(1)));
    assert!(
        view.contains("Wait a moment, then press enter once."),
        "{view}"
    );

    did.extend(model.update_at(enter(), after(HOUR)));
    let view = show_at(&mut model, after(ms(1)));
    assert!(
        view.contains("sending… any key cancels") && !model.sending(),
        "{view}"
    );
    did.extend(model.update_at(letter('x'), after(ms(100))));
    did.extend(model.update_at(Msg::Tick, after(HOUR)));
    did.extend(model.update_at(enter(), after(HOUR)));
    did.extend(model.update_at(Msg::Paste("y".to_owned()), after(ms(50))));
    did.extend(model.update_at(Msg::Tick, after(HOUR)));
    did.extend(model.update_at(enter(), after(HOUR)));
    did.extend(model.update_at(Msg::Resize(120, 34), after(ms(50))));
    did.extend(model.update_at(Msg::Tick, after(HOUR)));
    assert!(did.is_empty(), "a cancelled Enter sent: {did:?}");
    assert!(!model.sending() && !state(&model).sent);

    show_at(&mut model, after(ms(1)));
    did.extend(model.update_at(enter(), after(HOUR)));
    did.extend(model.update_at(Msg::Tick, after(GUARD - ms(1))));
    assert!(did.is_empty(), "the send did not wait: {did:?}");
    let sent = model.update_at(Msg::Tick, after(ms(1)));
    assert!(
        matches!(&sent[..], [Effect::Send { task, sends }] if task == "builder" && sends.len() == 1),
        "Enter alone, after a pause, sends: {sent:?}"
    );
    assert!(model.sending());
}

#[test]
fn what_is_sent_is_what_the_confirmation_showed() {
    let desk = bare_desk();
    let mut model = one_question(&desk, |_| {});
    in_scratch(&mut model);
    let effects = model.update(letter('b'));
    let [Effect::StartPage { review, .. }] = &effects[..] else {
        panic!("b starts the page: {effects:?}");
    };
    let page = review.clone();
    model.update(letter('2'));

    model.update(letter('s'));
    assert!(show(&mut model, 120, 34).contains("answer: 1. Cache: B disk"));
    page.pick("1", "A");
    model.update(Msg::Tick);
    assert_eq!(state(&model).picks.get("1").map(String::as_str), Some("B"));
    model.update(key(KeyCode::Esc));
    assert_eq!(
        state(&model).picks.get("1").map(String::as_str),
        Some("A"),
        "a pick made on the page during the confirmation was lost"
    );

    model.update(letter('2'));
    model.update(letter('s'));
    let shown = show(&mut model, 120, 34);
    assert!(shown.contains("answer: 1. Cache: B disk"), "{shown}");
    page.pick("1", "A");
    page.comment(0, 0, "", "said on the page");
    model.update(Msg::Tick);
    let again = show(&mut model, 120, 34);
    assert!(
        again.contains("answer: 1. Cache: B disk") && !again.contains("said on the page"),
        "the confirmation changed under the reader:\n{again}"
    );
    let effects = deliberate(&mut model, enter());
    let [Effect::Send { sends, .. }] = &effects[..] else {
        panic!("Enter sends: {effects:?}");
    };
    let texts: Vec<&str> = sends.iter().map(|send| send.text.as_str()).collect();
    assert_eq!(
        texts,
        ["1. Cache: B disk"],
        "what was sent is not what the confirmation showed"
    );
    desk.work(&mut model, effects, |model| !model.sending());
    let s = state(&model);
    assert!(!s.sent);
    assert_eq!(
        (
            s.picks.get("1").map(String::as_str),
            s.comments
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
        ),
        (Some("A"), vec!["said on the page"]),
        "a change made on the page during the confirmation was lost"
    );
}

#[test]
fn a_window_that_does_not_know_its_place_sends_nothing() {
    let desk = bare_desk();
    let mut model = one_question(&desk, |_| {});
    assert_eq!(model.role(), None);
    model.update(letter('2'));
    model.update(letter('s'));
    let effects = deliberate(&mut model, enter());
    assert!(
        effects.is_empty(),
        "a window with no role sent: {effects:?}"
    );
    let view = show(&mut model, 160, 34);
    assert!(
        view.contains(
            "Fleet refused after 0 sent: this window does not know its place in Fleet yet"
        ) && !model.sending(),
        "{view}"
    );
    in_scratch(&mut model);
    model.update(letter('s'));
    let effects = deliberate(&mut model, enter());
    assert!(matches!(effects[..], [Effect::Send { .. }]), "{effects:?}");
}

#[test]
fn a_plan_full_of_pictures_is_read_a_few_at_a_time_and_only_so_many() {
    let desk = bare_desk();
    let folder = plan_folder(&desk, "painter");
    let mut plan = String::from("# Gallery\n\n");
    for n in 0..40 {
        plan.push_str(&format!("![picture {n}](p{n}.png)\n\n"));
    }
    write_file(&folder.join("plan.md"), plan.as_bytes());
    write_file(&folder.join("p0.png"), &demo::chart());
    image::RgbImage::from_pixel(2100, 2100, image::Rgb([9, 9, 9]))
        .save(folder.join("p1.png"))
        .expect("a picture larger than VEGA decodes");
    let question = json!({"kind": "Question", "id": "gate-1", "text": "1. Go: A yes, B no."});
    let mut model = desk.model(|config| config.pictures = true);
    model.update(board_of(vec![asking("painter", Some("plan.md"), question)]));
    desk.open_plan(&mut model);

    draw(&mut model, 120, 40);
    let first = model.update(Msg::Focus(true));
    assert!(
        (1..=4).contains(&first.len()),
        "one draw asked for {} pictures at once",
        first.len()
    );
    let mut storm = Vec::new();
    for w in 20..120 {
        draw(&mut model, w, 40);
        storm.extend(model.update(Msg::Focus(true)));
    }
    assert!(
        storm.is_empty(),
        "a resize storm queued {} reads",
        storm.len()
    );

    let mut asked = std::collections::BTreeSet::new();
    let mut read = std::collections::BTreeMap::new();
    let mut effects = first;
    for _ in 0..40 {
        for effect in effects {
            let Effect::ReadPicture { path, cols } = &effect else {
                panic!("drawing a plan asked for {effect:?}");
            };
            assert_eq!(*cols, 56);
            assert!(asked.insert(path.clone()), "{path:?} was read twice");
            desk.runner.perform(effect);
            let answer = desk.inbox.recv_timeout(PATIENCE).expect("the picture");
            if let Msg::Picture { path, rows, .. } = &answer {
                let name = path.file_name().expect("a name").to_string_lossy();
                read.insert(name.into_owned(), rows.is_some());
            }
            model.update(answer);
        }
        draw(&mut model, 120, 40);
        effects = model.update(Msg::Focus(true));
        assert!(effects.len() <= 4, "{} reads at once", effects.len());
    }
    assert_eq!(asked.len(), 16, "the pictures of one plan are capped");
    assert_eq!(
        (read.get("p0.png"), read.get("p1.png"), read.get("p2.png")),
        (Some(&true), Some(&false), Some(&false)),
        "a picture too large to decode cheaply was decoded: {read:?}"
    );
    for _ in 0..42 {
        model.update(letter('j'));
    }
    let view = show(&mut model, 120, 40);
    assert!(
        view.contains("▣ picture 39 (too many pictures to draw here; b: in the browser)"),
        "{view}"
    );
    let early = rows(&draw(&mut model, 120, 200)).join("\n");
    assert!(
        early.contains("▣ picture 15  (b: in the browser)")
            && early.contains("▣ picture 16  (too many pictures"),
        "{early}"
    );

    let missing = folder.join("absent.png");
    for _ in 0..300 {
        desk.runner.perform(Effect::ReadPicture {
            path: missing.clone(),
            cols: 10,
        });
    }
    for n in 0..300 {
        let answer = desk.inbox.recv_timeout(PATIENCE);
        assert!(
            matches!(answer, Ok(Msg::Picture { rows: None, .. })),
            "read {n} of a flood was never answered: {answer:?}"
        );
    }
}

fn page_of(model: &mut Model) -> vega::plan::Review {
    let effects = model.update(letter('b'));
    let [Effect::StartPage { review, .. }] = &effects[..] else {
        panic!("b starts the page: {effects:?}");
    };
    review.clone()
}

#[test]
fn hidden_characters_written_on_the_page_are_never_sent() {
    let desk = bare_desk();
    let mut model = one_question(&desk, |_| {});
    in_scratch(&mut model);
    let page = page_of(&mut model);
    page.comment(
        0,
        0,
        "",
        "fine\u{202e}  so\tfar\u{1b}[2J\u{200b}\n\n  second   line ",
    );
    page.ask_back("1", " why\u{202e}  not\u{7}");
    model.update(Msg::Tick);
    model.update(letter('s'));
    let shown = show(&mut model, 120, 34);
    let effects = deliberate(&mut model, enter());
    let [Effect::Send { sends, .. }] = &effects[..] else {
        panic!("Enter sends: {effects:?}\n{shown}");
    };
    let texts: Vec<&str> = sends.iter().map(|send| send.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "fine so far[2J\n\nsecond line",
            "Before deciding on \"Cache\": why not"
        ]
    );
    for line in texts.iter().flat_map(|text| text.lines()) {
        assert!(
            shown.contains(line),
            "{line:?} was sent but not shown:\n{shown}"
        );
    }
}

#[test]
fn a_part_that_starts_with_a_dash_can_be_commented_and_a_comment_can_be_removed() {
    let desk = bare_desk();
    write_file(
        &plan_folder(&desk, "builder").join("plan.md"),
        b"# Plan\n\n## Cache\n\n--force is required here.\n\nSecond part.\n",
    );
    let question = json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk. Recommend B: it survives."});
    let mut model = desk.model(|_| {});
    model.update(board_of(vec![asking("builder", Some("plan.md"), question)]));
    desk.open_plan(&mut model);
    in_scratch(&mut model);
    let page = page_of(&mut model);
    let dashed = state(&model)
        .blocks
        .iter()
        .position(|block| block.text.starts_with("--force"))
        .expect("the dashed part");
    while state(&model).cursor < dashed {
        model.update(letter('j'));
    }
    model.update(letter('c'));
    write(&mut model, "needed?");
    model.update(enter());
    page.comment(
        dashed + 1,
        dashed + 1,
        "Second\n\tpart\u{202e}.",
        "from the page",
    );
    model.update(letter('j'));
    model.update(letter('c'));
    write(&mut model, "a mistake");
    model.update(key(KeyCode::Esc));
    model.update(letter('c'));
    model.update(enter());
    model.update(letter('c'));
    write(&mut model, "to remove");
    model.update(enter());
    assert_eq!(
        state(&model).comments.len(),
        3,
        "{:?}",
        state(&model).comments
    );
    model.update(letter('k'));
    model.update(letter('x'));
    assert_eq!(
        state(&model)
            .comments
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["from the page", "to remove"],
        "x removes the comments on the highlighted part only"
    );
    model.update(letter('j'));
    model.update(letter('x'));
    assert!(state(&model).comments.is_empty());
    model.update(letter('x'));
    assert!(show(&mut model, 120, 34).contains("Nothing to remove here"));
    model.update(letter('a'));
    write(&mut model, "why a cache?");
    model.update(enter());
    assert_eq!(state(&model).ask_backs.len(), 1);
    model.update(letter('x'));
    assert!(state(&model).ask_backs.is_empty());
    assert!(show(&mut model, 120, 34).contains("Removed what you asked back"));

    model.update(letter('k'));
    model.update(letter('c'));
    write(&mut model, "needed?");
    model.update(enter());
    page.comment(
        dashed + 1,
        dashed + 1,
        "Second\n\tpart\u{202e}.",
        "from the page",
    );
    model.update(letter('2'));
    model.update(letter('s'));
    let shown = show(&mut model, 120, 34);
    assert!(!shown.contains("Nothing was sent"), "{shown}");
    let effects = deliberate(&mut model, enter());
    let [Effect::Send { sends, .. }] = &effects[..] else {
        panic!("Enter sends: {effects:?}\n{shown}");
    };
    let anchors: Vec<&str> = sends
        .iter()
        .filter_map(|send| send.args.get(1).map(String::as_str))
        .collect();
    assert_eq!(
        anchors,
        [
            "--anchor=--force is required here.",
            "--anchor=Second part."
        ]
    );
}

#[test]
fn a_plan_that_arrives_late_does_not_replace_a_confirmation() {
    let desk = bare_desk();
    let mut model = one_question(&desk, |_| {});
    in_scratch(&mut model);
    model.update(letter('2'));
    model.update(letter('s'));
    assert!(show(&mut model, 120, 34).contains("answer: 1. Cache: B disk"));
    let late = vega::tui::Opened {
        review: vega::plan::Review::new(vega::plan::State::default(), None),
        image_dir: None,
        odd: None,
    };
    model.update(Msg::Plan(Box::new(late)));
    assert!(
        show(&mut model, 120, 34).contains("answer: 1. Cache: B disk"),
        "the confirmation was replaced"
    );
}

#[test]
fn a_table_too_wide_for_the_window_reads_as_one_record_per_row() {
    let (desk, mut model) = seeded(|_| {});
    desk.open_plan(&mut model);
    let narrow = rows(&draw(&mut model, 60, 60)).join("\n");
    for want in [
        "Postgres table",
        "Runs on: the database we have",
        "Loses jobs on restart: only without persistence",
    ] {
        assert!(narrow.contains(want), "no {want:?} in:\n{narrow}");
    }
    assert!(!narrow.contains("Postgres …"), "a cell is cut:\n{narrow}");
    let wide = rows(&draw(&mut model, 120, 60)).join("\n");
    assert!(
        wide.contains("│ Postgres table │ the database we have │"),
        "a table that fits stays a table:\n{wide}"
    );
}

#[test]
fn a_header_only_table_too_wide_for_the_window_still_shows_its_names() {
    let desk = bare_desk();
    write_file(
        &plan_folder(&desk, "builder").join("plan.md"),
        b"# Plan\n\n## Cache\n\n| A very long column name | Another very long column name |\n| --- | --- |\n",
    );
    let question = json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk. Recommend B: it survives."});
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(board_of(vec![asking("builder", Some("plan.md"), question)]));
    desk.open_plan(&mut model);
    let narrow = rows(&draw(&mut model, 44, 30)).join("\n");
    for want in ["A very long column name", "Another very long column"] {
        assert!(narrow.contains(want), "no {want:?} in:\n{narrow}");
    }
}

fn builder_asks(model: &mut Model, desk: &Desk, task: &str) {
    write_file(
        &plan_folder(desk, task).join("plan.md"),
        b"# Plan\n\n## Cache\n\nKeep results for a day.\n",
    );
    let question = json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk. Recommend B: it survives."});
    in_scratch(model);
    model.update(board_of(vec![asking(task, Some("plan.md"), question)]));
    desk.open_plan(model);
}

#[test]
fn the_record_of_an_answer_never_splits_a_reply_vega_is_writing() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    builder_asks(&mut model, &desk, "builder");
    model.update(letter('2'));
    model.update(letter('s'));
    let effects = deliberate(&mut model, enter());
    assert!(matches!(effects[..], [Effect::Send { .. }]), "{effects:?}");
    model.update(Msg::Agent(vega::core::Event::Text("Half of a ".to_owned())));
    model.update(Msg::Sent {
        count: 1,
        error: None,
    });
    model.update(Msg::Agent(vega::core::Event::Text("reply.".to_owned())));
    let said: Vec<(Who, &str)> = model
        .log()
        .iter()
        .rev()
        .take(2)
        .map(|e| (e.who, e.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (Who::Arriving, "Half of a reply."),
            (
                Who::Answer,
                "You answered builder on “An invented plan”:\n1. Cache: B disk"
            ),
        ]
    );
}

#[test]
fn what_went_through_before_fleet_refused_is_recorded() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    builder_asks(&mut model, &desk, "builder");
    model.update(letter('c'));
    write(&mut model, "first");
    model.update(enter());
    model.update(key(KeyCode::Down));
    model.update(letter('c'));
    write(&mut model, "second");
    model.update(enter());
    model.update(letter('2'));
    model.update(letter('s'));
    let effects = deliberate(&mut model, enter());
    assert!(matches!(effects[..], [Effect::Send { .. }]), "{effects:?}");
    model.update(Msg::Sent {
        count: 1,
        error: Some("no".to_owned()),
    });
    let last = model.log().last().expect("a record");
    assert_eq!(
        (last.who, last.text.as_str()),
        (Who::Answer, "You sent builder 1 comment on the plan.")
    );
}

#[test]
fn a_narrow_header_keeps_the_revision_and_cuts_a_long_worker_name() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    builder_asks(
        &mut model,
        &desk,
        "a-worker-with-a-really-long-name-for-its-task",
    );
    for w in [44, 80] {
        let top = support::rows(&support::draw(&mut model, w, 30))[0].clone();
        assert!(
            top.contains("” r3") || top.ends_with(" r3"),
            "at {w}: {top}"
        );
        assert!(top.contains("asks you"), "at {w}: {top}");
        assert!(top.contains('…'), "at {w}: {top}");
    }
}

#[test]
fn a_very_narrow_header_still_names_the_worker() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    builder_asks(&mut model, &desk, "builder");
    let top = support::rows(&support::draw(&mut model, 30, 30))[0].clone();
    assert!(top.contains("bu"), "{top}");
    assert!(top.contains("asks you"), "{top}");
}

#[test]
fn a_question_without_a_plan_names_no_plan_and_no_revision() {
    let desk = bare_desk();
    let mut model = desk.model(|_| {});
    let question = json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk. Recommend B: it survives."});
    in_scratch(&mut model);
    model.update(board_of(vec![asking("builder", None, question)]));
    desk.open_plan(&mut model);
    let top = support::rows(&support::draw(&mut model, 80, 30))[0].clone();
    assert!(top.trim_end().ends_with("builder asks you"), "{top}");
    model.update(letter('2'));
    model.update(letter('s'));
    let effects = deliberate(&mut model, enter());
    assert!(matches!(effects[..], [Effect::Send { .. }]), "{effects:?}");
    model.update(Msg::Sent {
        count: 1,
        error: None,
    });
    let last = model.log().last().expect("a record");
    assert_eq!(last.text, "You answered builder:\n1. Cache: B disk");
}
