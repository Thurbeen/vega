mod support;

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use ratatui::buffer::Buffer;
use ratatui::style::Color;
use serde_json::json;
use support::{
    Desk, PACE, PATIENCE, allowed, asking, bare_desk, board_of, ctrl, desk, draw, enter, flat,
    harmless, key, letter, on_the_wire, own_colours_only, page, plan_folder, rows, show, write,
    write_file,
};
use vega::fleet::Role;
use vega::tui::{Effect, Model, Msg};
use vega::{demo, first_light};

fn seeded(change: impl FnOnce(&mut vega::tui::Config)) -> (Desk, Model) {
    let desk = desk();
    demo::seed(&desk.client, "vega").expect("the store is seeded");
    let mut model = desk.model(change);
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
        "First light r1 · first-light",
        "Q1",
        "Tone of the greeting",
        "the file says: Welcome.",
        "┌",
        "Choice",
        "★ it is exact",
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

    model.update(letter('s'));
    let confirm = show(&mut model, 120, 34);
    for want in [
        "send all",
        "This goes to first-light through Fleet, in this order:",
        "fleet send first-light --about=plan@1 --anchor=The greeting",
        "thread: Use my name",
        "fleet send first-light --answers=gate-approval-g1",
        "answer: 1. Tone of the greeting: B Doom's lexicon",
        "enter send esc keep editing Typed keys only.",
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

    let effects = model.update(enter());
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
            && sent.contains("Any key returns to the conversation."),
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
            .any(|e| e.text == "Sent to first-light through Fleet: 2 message(s)."),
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
    assert_eq!(status.result.map(|r| r.outcome).as_deref(), Some("shipped"));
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
    let effects = model.update(enter());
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
    let effects = model.update(enter());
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
        view.contains("send all") && view.contains("Typed keys only."),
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
    model.update(board_of(vec![asking("builder", Some("plan.md"), question)]));
    desk.open_plan(&mut model);
    let view = show(&mut model, 120, 34);
    for want in [
        "An invented plan r3 · builder",
        "Cache",
        "1 A memory",
        "2 B disk ★",
        "★ it survives",
    ] {
        assert!(view.contains(want), "no {want:?} in:\n{view}");
    }
    model.update(letter('2'));
    model.update(letter('s'));
    let effects = model.update(enter());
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
    let effects = model.update(ctrl('p'));
    assert!(matches!(effects[..], [Effect::OpenPlan(_)]), "{effects:?}");
    desk.work(&mut model, effects, |model| model.review().is_some());
    assert_eq!(
        state(&model).artifact,
        "",
        "a Task named with control characters found another Task's folder"
    );
    model.update(key(KeyCode::Esc));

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
    let effects = model.update(enter());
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
