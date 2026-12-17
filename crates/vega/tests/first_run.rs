mod support;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use support::{
    Desk, PACE, PATIENCE, REAL_STORE, allowed, ctrl, desk_on, draw, empty_desk, enter, flat,
    fleet_bin, harmless, key, letter, on_the_wire, own_colours_only, show, test_agent, write,
};
use vega::first_light;
use vega::fleet::Role;
use vega::home::Home;
use vega::tui::{Config, Effect, Gap, Model, Msg, SCRATCH_STORE, Who};

fn tools(config: &mut Config) {
    for name in ["claude", "codex", "gh"] {
        config.programs.insert(name.to_owned(), test_agent());
    }
}

fn gap(model: &Model) -> Option<Gap> {
    let found = model.found().expect("the checks ran");
    found
        .checks
        .iter()
        .find(|check| !check.ok)
        .map(|check| check.gap)
}

fn check(model: &Model, gap: Gap) -> vega::tui::Check {
    let found = model.found().expect("the checks ran");
    found
        .checks
        .iter()
        .find(|check| check.gap == gap)
        .expect("the check")
        .clone()
}

fn begin(desk: &Desk, model: &mut Model) {
    let effects = model.update(letter(' '));
    assert!(
        matches!(effects[..], [Effect::RunChecks { .. }]),
        "any key begins the first run: {effects:?}"
    );
    let effects = desk.answer(model, effects);
    assert!(effects.is_empty(), "{effects:?}");
}

fn settle(desk: &Desk, model: &mut Model, mut effects: Vec<Effect>) -> Vec<Effect> {
    loop {
        let asked = effects
            .iter()
            .any(|e| matches!(e, Effect::RunChecks { .. } | Effect::Fix { .. }));
        if !asked {
            return effects;
        }
        effects = desk.answer(model, effects);
    }
}

fn signed_out(desk: &Desk) -> PathBuf {
    let name = format!("signed-out{}", std::env::consts::EXE_SUFFIX);
    let copy = desk.dir.path().join(name);
    fs::copy(test_agent(), &copy).expect("the stand-in agent is copied");
    copy
}

#[test]
fn the_first_run_finds_what_is_missing_and_fixes_only_after_a_yes() {
    let desk = empty_desk(Some(fleet_bin()));
    let store = desk.client.config().to_owned();
    let mut model = desk.newcomer(|config| {
        tools(config);
        config.agent = "stand-in".to_owned();
    });
    let start = show(&mut model, 120, 34);
    assert!(start.contains("Press any key to begin."), "{start}");
    let effects = model.update(letter(' '));
    assert!(
        matches!(effects[..], [Effect::RunChecks { guessed: false, .. }]),
        "{effects:?}"
    );
    for early in [letter('y'), enter(), Msg::Paste("y".to_owned())] {
        let did = model.update(early);
        assert!(did.is_empty(), "a key before the checks finished: {did:?}");
    }
    let looking = show(&mut model, 120, 34);
    assert!(
        looking.contains("What VEGA needs") && looking.contains("· looking"),
        "{looking}"
    );
    let effects = desk.answer(&mut model, effects);
    assert!(effects.is_empty(), "{effects:?}");

    assert_eq!(gap(&model), Some(Gap::Store));
    let view = show(&mut model, 120, 34);
    for want in [
        "✔ Fleet fleet 3.",
        "● Fleet store",
        "The store is where Fleet keeps every Task. …/fleet/fleet.toml does not exist yet.",
        "fix: write …/fleet/fleet.toml (scratch, fake runtime: no agent starts)",
        "y or enter fix it now",
        "Nothing changes without your yes.",
        "✔ An agent claude and codex on this machine",
        "✔ Its sign-in signed in; VEGA asked the agent's own status command and read no",
        "✔ Forge access gh is signed in",
    ] {
        assert!(view.contains(want), "no {want:?} in:\n{view}");
    }
    assert!(!store.exists(), "the store was created before a yes");
    for pasted in ["y", "y\n", "\n", "yes"] {
        let did = model.update(Msg::Paste(pasted.to_owned()));
        assert!(did.is_empty(), "a pasted {pasted:?} started a fix: {did:?}");
    }
    for other in [letter('x'), letter('Y'), ctrl('y'), key(KeyCode::Tab)] {
        let did = model.update(other);
        assert!(did.is_empty(), "{did:?}");
    }
    assert!(!store.exists(), "the store was created without a typed yes");

    let effects = model.update(letter('y'));
    assert!(
        matches!(
            effects[..],
            [Effect::Fix {
                gap: Gap::Store,
                guessed: false,
                ..
            }]
        ),
        "{effects:?}"
    );
    assert!(show(&mut model, 120, 34).contains("· working"));
    let effects = settle(&desk, &mut model, effects);
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(
        fs::read_to_string(&store).expect("the store"),
        SCRATCH_STORE
    );
    assert_eq!(
        gap(&model),
        Some(Gap::Vega),
        "after the store: {:?}",
        model.found()
    );
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("✔ Fleet store …/fleet/fleet.toml holds 0 Tasks")
            && view.contains("fix: fleet apply the Task vega in this store"),
        "{view}"
    );

    assert!(model.update(letter('s')).is_empty());
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("– Your VEGA") && view.contains("Ready. enter continues."),
        "{view}"
    );
    assert!(model.update(enter()).is_empty());
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("1 of 5") && view.contains("What should VEGA call you?"),
        "{view}"
    );
    assert!(view.contains("❯ Slayer"), "{view}");
    model.update(Msg::Paste("Ad".to_owned()));
    write(&mut model, "a");
    assert!(model.update(enter()).is_empty());
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("2 of 5") && view.contains("How should VEGA speak?"),
        "{view}"
    );
    let effects = model.update(ctrl('c'));
    assert!(matches!(effects[..], [Effect::Quit]), "{effects:?}");
    drop(model);

    let again = Home::open(&desk.home("home")).expect("the home");
    assert_eq!(
        (
            again.profile.name.as_str(),
            again.state.setup_step,
            again.state.setup_done
        ),
        ("Ada", 1, false),
        "a stopped setup must resume at its step"
    );
    drop(again);
    let mut back = desk.newcomer(tools);
    begin(&desk, &mut back);
    assert_eq!(gap(&back), Some(Gap::Vega));
    back.update(letter('n'));
    back.update(enter());
    let view = show(&mut back, 120, 34);
    assert!(
        view.contains("2 of 5") && view.contains("▸ Plain"),
        "the first run resumes where it stopped:\n{view}"
    );
}

#[test]
fn pressing_enter_at_every_step_ends_in_a_working_vega() {
    let desk = empty_desk(Some(fleet_bin()));
    let mut model = desk.newcomer(tools);
    let mut screens = vec![draw(&mut model, 120, 34)];
    let mut last = Vec::new();
    for _ in 0..40 {
        if model.home().state.setup_done {
            break;
        }
        let effects = model.update(enter());
        last = settle(&desk, &mut model, effects);
        screens.push(draw(&mut model, 120, 34));
        screens.push(draw(&mut model, 60, 20));
    }
    let home = model.home();
    assert!(home.state.setup_done, "Enter alone did not finish setup");
    assert_eq!(
        (
            home.profile.name.as_str(),
            home.profile.voice.as_str(),
            home.profile.agent.as_str(),
            home.profile.limits.as_str(),
            home.profile.sound
        ),
        ("Slayer", "plain", "claude", "draft", false)
    );
    for check in &model.found().expect("the checks").checks {
        assert!(check.ok, "Enter left a gap open: {check:?}");
    }
    assert!(
        matches!(
            last[..],
            [
                Effect::LoadBoard,
                Effect::FindRole,
                Effect::FirstTask { .. }
            ]
        ),
        "{last:?}"
    );
    for screen in &screens {
        assert!(allowed(screen) > 0);
        harmless(screen);
    }
    assert!(screens.len() > 16, "{} screens", screens.len());

    desk.work(&mut model, last, |model| model.role().is_some());
    let deadline = Instant::now() + PATIENCE;
    while model.board().needs.is_empty() {
        assert!(Instant::now() < deadline, "the first Task never asked");
        std::thread::sleep(Duration::from_millis(50));
        let effects = desk.refresh(&mut model);
        desk.perform(effects);
    }
    assert_eq!(model.role(), Some(Role::Scratch));
    let need = &model.board().needs[0];
    assert_eq!(
        (need.task.as_str(), need.artifact.as_str()),
        (first_light::NAME, "plan")
    );
    let view = show(&mut model, 120, 34);
    for want in [
        "Setup is done.",
        "Your first Task, first-light, is starting.",
        "first-light asks about its plan “First light”: ctrl+p opens it.",
        "? first-light asks on its plan",
        "scratch store",
        "Slayer",
    ] {
        assert!(view.contains(want), "no {want:?} in:\n{view}");
    }

    write(&mut model, "hi");
    let mut effects = model.update(enter());
    while !model.busy() {
        let arrived = desk.inbox.recv_timeout(PATIENCE).expect("the agent starts");
        desk.perform(model.update(arrived));
        effects = model.update(enter());
    }
    desk.work(&mut model, effects, |model| model.asked().count() == 1);
    assert!(
        model
            .log()
            .iter()
            .any(|e| e.who == Who::Arriving && e.text.contains("hello")),
        "the agent chosen by default did not answer: {:?}",
        model.log()
    );
    show(&mut model, 120, 34);
    let effects = model.update(letter('n'));
    desk.perform(effects);

    desk.open_plan(&mut model);
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("First light") && view.contains("Tone of the greeting"),
        "{view}"
    );
    model.update(letter('1'));
    model.update(letter('s'));
    let effects = model.update(enter());
    assert!(matches!(effects[..], [Effect::Send { .. }]), "{effects:?}");
    desk.work(&mut model, effects, |model| !model.sending());
    let deadline = Instant::now() + PATIENCE;
    loop {
        let effects = desk.refresh(&mut model);
        desk.perform(effects);
        let shipped = model
            .board()
            .workers
            .iter()
            .any(|task| task.name() == first_light::NAME && task.state() == "shipped");
        if shipped {
            break;
        }
        assert!(Instant::now() < deadline, "the first Task never delivered");
        std::thread::sleep(Duration::from_millis(50));
    }
    let greeting = desk
        .client
        .scratch_workspace(first_light::NAME)
        .join("greeting.txt");
    assert_eq!(
        fs::read_to_string(greeting).expect("the greeting"),
        "Welcome.\n"
    );
    model.update(ctrl('c'));
    let kept = Home::open(&desk.home("home")).expect("the home");
    assert!(kept.state.setup_done && kept.state.opened >= 1);
}

#[test]
fn vega_does_not_write_fleets_own_config() {
    let desk = empty_desk(Some(fleet_bin()));
    let store = desk.client.config().to_owned();
    let mut model = desk.newcomer(|config| {
        tools(config);
        config.guessed = true;
    });
    let effects = model.update(letter(' '));
    assert!(
        matches!(effects[..], [Effect::RunChecks { guessed: true, .. }]),
        "{effects:?}"
    );
    desk.answer(&mut model, effects);
    let asked = check(&model, Gap::Store);
    assert!(!asked.ok && !asked.can_fix, "{asked:?}");
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains(
            "fix: fleet init (run it yourself: this is Fleet's own config, VEGA does not write it)"
        ) && !view.contains("fix it now"),
        "{view}"
    );
    let did = model.update(letter('y'));
    assert!(did.is_empty(), "a yes wrote Fleet's own config: {did:?}");
    assert!(
        show(&mut model, 120, 34).contains("VEGA does not run that for you. Press s to go on.")
    );
    let did = model.update(enter());
    assert!(did.is_empty(), "{did:?}");
    assert_eq!(gap(&model), Some(Gap::Store));
    assert!(show(&mut model, 120, 34).contains("– Fleet store"));
    assert!(!store.exists());

    desk.runner.perform(Effect::Fix {
        gap: Gap::Store,
        guessed: true,
        harness: "claude".to_owned(),
    });
    let refused = desk.inbox.recv_timeout(PATIENCE).expect("an answer");
    assert!(
        matches!(&refused, Msg::Fixed(Err(why)) if why.contains("fleet init")),
        "a guessed store was written: {refused:?}"
    );
    assert!(!store.exists());

    let theirs = "version = 1\n[data]\ndir = \"theirs\"\n";
    fs::create_dir_all(store.parent().expect("a folder")).expect("the folder");
    fs::write(&store, theirs).expect("their config");
    desk.runner.perform(Effect::Fix {
        gap: Gap::Store,
        guessed: false,
        harness: "claude".to_owned(),
    });
    let refused = desk.inbox.recv_timeout(PATIENCE).expect("an answer");
    assert!(matches!(refused, Msg::Fixed(Err(_))), "{refused:?}");
    assert_eq!(fs::read_to_string(&store).expect("their config"), theirs);
}

#[test]
fn the_task_and_the_first_task_are_made_only_in_a_scratch_store() {
    let desk = desk_on(REAL_STORE, Some(fleet_bin()));
    let mut model = desk.newcomer(tools);
    begin(&desk, &mut model);
    let vega = check(&model, Gap::Vega);
    assert!(!vega.ok && !vega.can_fix, "{vega:?}");
    assert!(!model.found().expect("the checks").scratch);
    let did = model.update(letter('y'));
    assert!(did.is_empty(), "{did:?}");

    desk.runner.perform(Effect::Fix {
        gap: Gap::Vega,
        guessed: false,
        harness: "claude".to_owned(),
    });
    let refused = desk.inbox.recv_timeout(PATIENCE).expect("an answer");
    assert!(
        matches!(&refused, Msg::Fixed(Err(why)) if why.contains("scratch store")),
        "{refused:?}"
    );
    let refused = first_light::run(&desk.client, "vega", PACE, 1).expect_err("a real store");
    assert!(refused.to_string().contains("scratch store"), "{refused}");
    assert!(desk.client.tasks().expect("the Tasks").is_empty());

    let mut last = Vec::new();
    for _ in 0..40 {
        if model.home().state.setup_done {
            break;
        }
        let effects = model.update(enter());
        if !model.home().state.setup_done && model.found().is_some() {
            let view = show(&mut model, 120, 34);
            assert!(!view.contains("run it"), "{view}");
        }
        last = settle(&desk, &mut model, effects);
    }
    assert!(model.home().state.setup_done);
    assert!(
        matches!(last[..], [Effect::LoadBoard, Effect::FindRole]),
        "no first Task on a real store: {last:?}"
    );
    assert!(desk.client.tasks().expect("the Tasks").is_empty());
    assert_eq!(
        fs::read_to_string(desk.client.config()).expect("the store"),
        REAL_STORE
    );
}

#[test]
fn a_missing_sign_in_is_explained_and_stays_with_the_tools_own_command() {
    let desk = desk_on(SCRATCH_STORE, Some(fleet_bin()));
    let out = signed_out(&desk);
    let mut model = desk.newcomer(|config| {
        config.programs.insert("codex".to_owned(), out.clone());
        config.programs.insert("gh".to_owned(), out.clone());
    });
    begin(&desk, &mut model);
    let found = model.found().expect("the checks").clone();
    assert_eq!(found.agents, ["codex"]);
    let sign_in = check(&model, Gap::SignIn);
    assert!(!sign_in.ok && !sign_in.can_fix, "{sign_in:?}");
    assert_eq!(
        sign_in.command,
        "codex login (run it yourself in another terminal)"
    );
    assert!(sign_in.detail.contains("VEGA never sees the secret"));
    let forge = check(&model, Gap::Forge);
    assert!(!forge.ok && !forge.can_fix, "{forge:?}");
    assert_eq!(gap(&model), Some(Gap::SignIn));
    let did = model.update(letter('y'));
    assert!(did.is_empty(), "VEGA ran a sign-in: {did:?}");
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("codex is not signed in.") && view.contains("enter skip"),
        "{view}"
    );
    let effects = model.update(letter('r'));
    assert!(
        matches!(effects[..], [Effect::RunChecks { .. }]),
        "{effects:?}"
    );
    desk.answer(&mut model, effects);
    model.update(enter());
    assert_eq!(
        model
            .found()
            .and_then(|found| found.checks.iter().find(|c| !c.ok).map(|c| c.gap)),
        Some(Gap::SignIn)
    );
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("– Its sign-in") && view.contains("● Forge access"),
        "{view}"
    );

    let alone = desk_on(SCRATCH_STORE, Some("no-such-fleet-program".into()));
    let mut model = alone.newcomer(|_| {});
    begin(&alone, &mut model);
    let found = model.found().expect("the checks");
    assert!(found.agents.is_empty());
    assert!(
        found.checks.iter().all(|check| !check.ok && !check.can_fix),
        "nothing is installed, so nothing is ready or fixable: {found:?}"
    );
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("It is not installed.") && view.contains("VEGA installs nothing"),
        "{view}"
    );
    let mut last = Vec::new();
    for _ in 0..40 {
        if model.home().state.setup_done {
            break;
        }
        let effects = model.update(enter());
        last = settle(&alone, &mut model, effects);
    }
    assert_eq!(model.home().profile.agent, "stand-in");
    assert!(
        matches!(last[..], [Effect::LoadBoard, Effect::FindRole, ..]),
        "{last:?}"
    );
}

#[test]
fn the_first_run_uses_only_the_terminals_own_colours() {
    let desk = desk_on(SCRATCH_STORE, Some(fleet_bin()));
    let mut model = desk.newcomer(|config| {
        tools(config);
        (config.quiet, config.still) = (false, false);
    });
    let mut wires = vec![on_the_wire(&mut model)];
    let mut screens = Vec::new();
    let mut effects = model.update(letter(' '));
    for _ in 0..12 {
        model.update(Msg::Tick);
        for (w, h) in [(120, 34), (60, 16), (30, 8)] {
            screens.push(draw(&mut model, w, h));
        }
        wires.push(on_the_wire(&mut model));
        if model.home().state.setup_done {
            break;
        }
        effects = settle(&desk, &mut model, effects);
        assert!(effects.is_empty(), "{effects:?}");
        effects = model.update(enter());
    }
    assert!(model.home().state.setup_done);
    assert!(screens.len() > 20);
    for screen in &screens {
        assert!(allowed(screen) > 0);
    }
    for wire in &wires {
        own_colours_only(wire);
    }
    let seen = screens.iter().map(flat).collect::<Vec<_>>().join("\n");
    for want in [
        "What VEGA needs",
        "How should VEGA speak?",
        "Which agent thinks for VEGA?",
        "What may workers do without asking?",
        "A sound when a worker needs you?",
        "A first success",
    ] {
        assert!(seen.contains(want), "the scan never saw {want:?}");
    }
}
