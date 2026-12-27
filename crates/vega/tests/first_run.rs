mod support;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use support::{
    ADAPTER, Desk, PACE, PATIENCE, REAL_STORE, allowed, ctrl, deliberate, desk, desk_on, draw,
    draw_at, empty_desk, enter, flat, fleet_bin, harmless, in_scratch, key, letter, on_the_wire,
    own_colours_only, show, show_at, stand_in_named, test_agent, write,
};
use vega::core::Programs;
use vega::first_light;
use vega::fleet::Role;
use vega::home::Home;
use vega::tui::{Config, Effect, GUARD, Gap, Model, Msg, SCRATCH_STORE, Who};

fn tools(config: &mut Config) {
    for name in ["claude", "codex", "gh"] {
        config.programs.insert(name.to_owned(), test_agent());
    }
    for name in ["node", "npm", ADAPTER] {
        let program = stand_in_named(&config.cwd, name);
        config.programs.insert(name.to_owned(), program);
    }
}

fn tools_without_the_adapter(config: &mut Config) {
    tools(config);
    config.programs.remove(ADAPTER);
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

    let effects = deliberate(&mut model, letter('y'));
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

    assert!(deliberate(&mut model, letter('s')).is_empty());
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("– Your VEGA") && view.contains("Ready. enter continues."),
        "{view}"
    );
    assert!(deliberate(&mut model, enter()).is_empty());
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("1 of 5") && view.contains("What should VEGA call you?"),
        "{view}"
    );
    assert!(view.contains("❯ Slayer"), "{view}");
    model.update(Msg::Paste("Ad".to_owned()));
    write(&mut model, "a");
    assert!(deliberate(&mut model, enter()).is_empty());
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
    deliberate(&mut back, letter('n'));
    deliberate(&mut back, enter());
    let view = show(&mut back, 120, 34);
    assert!(
        view.contains("2 of 5") && view.contains("▸ Plain"),
        "the first run resumes where it stopped:\n{view}"
    );
}

#[test]
fn pressing_enter_at_every_step_ends_in_a_working_vega() {
    let desk = empty_desk(Some(fleet_bin()));
    let mut model = desk.newcomer(|config| {
        tools_without_the_adapter(config);
        config.guard = GUARD;
    });
    let mut clock = Instant::now();
    let mut later = move || {
        clock += 2 * GUARD;
        clock
    };
    let mut screens = vec![draw(&mut model, 120, 34)];
    let mut last = Vec::new();
    for _ in 0..40 {
        if model.home().state.setup_done {
            break;
        }
        screens.push(draw_at(&mut model, 60, 20, later()));
        screens.push(draw_at(&mut model, 120, 34, later()));
        let mut effects = model.update_at(enter(), later());
        effects.extend(model.update_at(Msg::Tick, later()));
        last = settle(&desk, &mut model, effects);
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
        "first-light asks about its plan “First light”: alt+n opens it.",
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
            .any(|e| e.who == Who::Vega && e.text.contains("hello")),
        "the agent chosen by default did not answer: {:?}",
        model.log()
    );
    show_at(&mut model, later());
    let effects = model.update_at(letter('n'), later());
    desk.perform(effects);

    desk.open_plan(&mut model);
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("First light") && view.contains("Tone of the greeting"),
        "{view}"
    );
    model.update_at(letter('1'), later());
    model.update_at(letter('s'), later());
    show_at(&mut model, later());
    let armed = model.update_at(enter(), later());
    assert!(armed.is_empty(), "Enter sent before the pause: {armed:?}");
    let effects: Vec<Effect> = model
        .update_at(Msg::Tick, later())
        .into_iter()
        .filter(|effect| !matches!(effect, Effect::LoadBoard))
        .collect();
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
    let did = deliberate(&mut model, letter('y'));
    assert!(did.is_empty(), "a yes wrote Fleet's own config: {did:?}");
    assert!(
        show(&mut model, 120, 34).contains("VEGA does not run that for you. Press s to go on.")
    );
    let did = deliberate(&mut model, enter());
    assert!(did.is_empty(), "{did:?}");
    assert_eq!(gap(&model), Some(Gap::Store));
    assert!(show(&mut model, 120, 34).contains("– Fleet store"));
    assert!(!store.exists());

    desk.runner.perform(Effect::Fix {
        gap: Gap::Store,
        guessed: true,
        harness: "claude".to_owned(),
        programs: Programs::default(),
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
        programs: Programs::default(),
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
    let did = deliberate(&mut model, letter('y'));
    assert!(did.is_empty(), "{did:?}");

    desk.runner.perform(Effect::Fix {
        gap: Gap::Vega,
        guessed: false,
        harness: "claude".to_owned(),
        programs: Programs::default(),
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
        let effects = deliberate(&mut model, enter());
        if !model.home().state.setup_done && model.found().is_some() {
            let view = show(&mut model, 120, 34);
            assert!(!view.contains("enter run it"), "{view}");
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
fn the_adapter_is_checked_and_installed_only_after_a_yes() {
    let desk = desk_on(SCRATCH_STORE, Some(fleet_bin()));
    let named = |name: &str| stand_in_named(desk.dir.path(), name);
    let look = |changes: &[(&str, &str)]| {
        let mut model = desk.newcomer(|config| {
            tools_without_the_adapter(config);
            for (program, stand_in) in changes {
                config
                    .programs
                    .insert((*program).to_owned(), named(stand_in));
            }
        });
        begin(&desk, &mut model);
        let found = check(&model, Gap::Adapter);
        (model, found)
    };
    for (changes, detail, command) in [
        (
            [("node", "old-node")],
            "runs on Node 22 or newer. 18.20.8 is installed.",
            "Node's own installer",
        ),
        (
            [("claude", "old-claude")],
            "VEGA needs claude 2.1.327 or newer. 2.1.100 is installed.",
            "claude update (run it yourself",
        ),
    ] {
        let (_, found) = look(&changes);
        assert!(!found.ok && !found.can_fix, "{found:?}");
        assert!(found.detail.contains(detail), "{found:?}");
        assert!(found.command.starts_with(command), "{found:?}");
    }
    let (_, found) = look(&[("claude-agent-acp", "old-claude-agent-acp")]);
    assert!(!found.ok && found.can_fix, "{found:?}");
    assert!(found.detail.contains("0.90.0 is installed"), "{found:?}");

    let (mut model, found) = look(&[]);
    assert!(!found.ok && found.can_fix, "{found:?}");
    assert_eq!(gap(&model), Some(Gap::Adapter));
    let view = show(&mut model, 120, 34);
    for want in [
        "● Its adapter",
        "VEGA talks to Claude through claude-agent-acp. It is not installed.",
        "fix: npm install @agentclientprotocol/claude-agent-acp@0.120.1 into VEGA's own folder",
    ] {
        assert!(view.contains(want), "no {want:?} in:\n{view}");
    }
    let installed = desk.home("home").join("adapter");
    assert!(!installed.exists(), "installed before a yes");
    let effects = deliberate(&mut model, letter('y'));
    settle(&desk, &mut model, effects);
    let found = check(&model, Gap::Adapter);
    assert!(
        found.ok && found.detail == "claude-agent-acp 0.120.1",
        "{found:?}"
    );
    let asked = fs::read_to_string(
        installed.join("node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js"),
    )
    .expect("npm was asked to install");
    for flag in ["--omit=optional", "--ignore-scripts", "acp@0.120.1"] {
        assert!(asked.contains(flag), "no {flag} in {asked}");
    }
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
    let did = deliberate(&mut model, letter('y'));
    assert!(did.is_empty(), "VEGA ran a sign-in: {did:?}");
    let view = show(&mut model, 120, 34);
    assert!(
        view.contains("codex is not signed in.") && view.contains("enter skip"),
        "{view}"
    );
    let effects = deliberate(&mut model, letter('r'));
    assert!(
        matches!(effects[..], [Effect::RunChecks { .. }]),
        "{effects:?}"
    );
    desk.answer(&mut model, effects);
    deliberate(&mut model, enter());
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
    let mut closing = String::new();
    for _ in 0..40 {
        if model.home().state.setup_done {
            break;
        }
        closing = show(&mut model, 120, 50);
        let effects = deliberate(&mut model, enter());
        last = settle(&alone, &mut model, effects);
    }
    assert_eq!(model.home().profile.agent, "stand-in");
    assert!(
        matches!(last[..], [Effect::LoadBoard, Effect::FindRole, ..]),
        "{last:?}"
    );
    let install = if cfg!(windows) {
        "install.ps1))) -FleetOnly"
    } else {
        "https://raw.githubusercontent.com/Thurbeen/thurbox/main/scripts/install.sh | sh -s -- --fleet-only"
    };
    let said: Vec<&str> = model.log().iter().map(|e| e.text.as_str()).collect();
    let said = said.join("\n");
    for want in [
        "Setup is done, but VEGA still lacks what is listed below.",
        "Still missing: Fleet. Fleet runs your workers, each in its own session. It is not installed. To fix it, run:",
        install,
        "Still missing: An agent.",
        "Still missing: Forge access.",
        "gh auth login (run it yourself in another terminal)",
    ] {
        assert!(
            said.contains(want),
            "the transcript lacks {want:?}:\n{said}"
        );
    }
    assert!(
        closing.contains("A first success")
            && closing.contains("Still missing: Fleet.")
            && closing.contains("--fleet-only") == cfg!(not(windows)),
        "the closing screen does not say what is missing:\n{closing}"
    );

    let guessed = empty_desk(Some(fleet_bin()));
    let mut model = guessed.newcomer(|config| {
        tools(config);
        config.guessed = true;
    });
    begin(&guessed, &mut model);
    let mut last = Vec::new();
    for _ in 0..40 {
        if model.home().state.setup_done {
            break;
        }
        let effects = deliberate(&mut model, enter());
        last = settle(&guessed, &mut model, effects);
    }
    assert!(model.home().state.setup_done, "{last:?}");
    let said: Vec<&str> = model.log().iter().map(|e| e.text.as_str()).collect();
    let said = said.join("\n");
    assert!(
        said.contains("Still missing: Fleet store.")
            && said.contains("To fix it, run: fleet init (run it yourself: this is Fleet's own config, VEGA does not write it)"),
        "a store VEGA must not write was skipped without a word:\n{said}"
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
        effects = deliberate(&mut model, enter());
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

#[test]
fn pasted_lines_never_fix_skip_or_accept_a_step() {
    const HOUR: Duration = Duration::from_secs(3600);
    let ms = Duration::from_millis;
    let desk = empty_desk(Some(fleet_bin()));
    let store = desk.client.config().to_owned();
    let mut model = desk.newcomer(|config| {
        tools(config);
        config.guard = GUARD;
    });
    begin(&desk, &mut model);
    assert_eq!(gap(&model), Some(Gap::Store));
    let mut clock = Instant::now();
    let mut after = move |wait: Duration| {
        clock += wait;
        clock
    };
    let before = show_at(&mut model, after(HOUR));
    assert!(before.contains("y or enter fix it now"), "{before}");

    let mut did = Vec::new();
    after(HOUR);
    let pasted = [
        enter(),
        letter('y'),
        enter(),
        letter('j'),
        letter('s'),
        enter(),
        letter('n'),
        letter('r'),
        enter(),
    ];
    for typed in pasted {
        did.extend(model.update_at(typed, after(ms(1))));
    }
    for wait in [GUARD, HOUR] {
        did.extend(model.update_at(Msg::Tick, after(wait)));
    }
    assert!(did.is_empty(), "pasted lines acted: {did:?}");
    assert!(!store.exists(), "pasted lines wrote the store");
    let view = show_at(&mut model, after(ms(1)));
    assert!(
        view.contains("● Fleet store")
            && view.contains("y or enter fix it now")
            && view.contains("Not taken: wait a moment, then press the key once."),
        "pasted lines moved the first run:\n{view}"
    );

    did.extend(model.update_at(letter('y'), after(HOUR)));
    let view = show_at(&mut model, after(ms(1)));
    assert!(view.contains("taking that… any key cancels"), "{view}");
    did.extend(model.update_at(Msg::Tick, after(GUARD - ms(2))));
    assert!(did.is_empty() && !store.exists(), "{did:?}");
    let fix = model.update_at(Msg::Tick, after(ms(1)));
    assert!(
        matches!(
            fix[..],
            [Effect::Fix {
                gap: Gap::Store,
                ..
            }]
        ),
        "a y alone, after a pause, fixes: {fix:?}"
    );
    let rest = settle(&desk, &mut model, fix);
    assert!(rest.is_empty() && store.exists(), "{rest:?}");
    assert_eq!(gap(&model), Some(Gap::Vega));

    did.extend(model.update_at(enter(), after(HOUR)));
    did.extend(model.update_at(Msg::Tick, after(HOUR)));
    assert!(
        did.is_empty(),
        "Enter acted on a step not yet drawn: {did:?}"
    );
    let mut alone = |model: &mut Model, typed: Msg| {
        show_at(model, after(HOUR));
        let mut effects = model.update_at(typed, after(HOUR));
        effects.extend(model.update_at(Msg::Tick, after(GUARD)));
        (effects, show_at(model, after(HOUR)))
    };
    let (effects, view) = alone(&mut model, letter('s'));
    assert!(
        effects.is_empty() && view.contains("Ready. enter continues."),
        "{view}"
    );
    let (effects, view) = alone(&mut model, enter());
    assert!(effects.is_empty() && view.contains("1 of 5"), "{view}");

    let mut at = Instant::now() + 100 * HOUR;
    for c in "Ada".chars() {
        at += ms(1);
        did.extend(model.update_at(letter(c), at));
    }
    did.extend(model.update_at(enter(), at + ms(1)));
    did.extend(model.update_at(Msg::Tick, at + HOUR));
    let view = show_at(&mut model, at + HOUR);
    assert!(
        did.is_empty() && view.contains("1 of 5") && view.contains("❯ Ada"),
        "a name is typed as usual, and the Enter that ends a paste does not accept it:\n{view}"
    );
    did.extend(model.update_at(enter(), at + 2 * HOUR));
    did.extend(model.update_at(Msg::Tick, at + 3 * HOUR));
    let view = show_at(&mut model, at + 3 * HOUR);
    assert!(did.is_empty() && view.contains("2 of 5"), "{view}");
    assert_eq!(model.home().profile.name, "Ada");

    did.extend(model.update_at(letter('j'), at + 4 * HOUR));
    did.extend(model.update_at(enter(), at + 4 * HOUR + ms(1)));
    did.extend(model.update_at(Msg::Tick, at + 5 * HOUR));
    let view = show_at(&mut model, at + 5 * HOUR);
    assert!(
        did.is_empty() && view.contains("2 of 5") && view.contains("▸ Doom's lexicon"),
        "a pasted j and newline chose a voice:\n{view}"
    );
    assert_eq!(model.home().profile.voice, "plain");
}

#[test]
fn a_first_task_left_half_way_is_picked_up_again() {
    let desk = desk();
    first_light::run(&desk.client, "vega", PACE, 0).expect("the first Task starts");
    let first = |desk: &Desk| {
        let tasks = desk.client.tasks().expect("the Tasks");
        tasks
            .into_iter()
            .find(|task| task.name() == first_light::NAME)
            .expect("the first Task")
    };
    assert_eq!(first(&desk).state(), "asks");

    let mut model = desk.model(|_| {});
    let before = desk.refresh(&mut model);
    assert!(
        !before.iter().any(|e| matches!(e, Effect::FirstTask { .. })),
        "a window that does not know its place played the worker: {before:?}"
    );
    in_scratch(&mut model);
    let effects = desk.refresh(&mut model);
    assert!(
        matches!(effects[..], [Effect::FirstTask { again: true, .. }]),
        "{effects:?}"
    );
    let twice = desk.refresh(&mut model);
    assert!(twice.is_empty(), "the worker is played twice: {twice:?}");
    model.update(Msg::FirstTask(Err(
        "the folder cannot be written".to_owned()
    )));
    let after = desk.refresh(&mut model);
    assert!(
        after.is_empty(),
        "a stand-in that failed is started again and again: {after:?}"
    );

    desk.client
        .send(
            first_light::NAME,
            &[&format!("--answers={}", first_light::QUESTION)],
            "1. Tone of the greeting: A Plain",
        )
        .expect("the answer is sent");
    desk.perform(effects);
    let done = desk
        .inbox
        .recv_timeout(PATIENCE)
        .expect("the stand-in ends");
    assert!(matches!(done, Msg::FirstTask(Ok(()))), "{done:?}");
    assert_eq!(first(&desk).state(), "shipped");
    assert_eq!(first(&desk).status.declared.len(), 2);
    first_light::run(&desk.client, "vega", PACE, 0).expect("a delivered first Task is left alone");
}
