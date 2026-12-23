mod support;

use std::fs;
use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::json;
use support::{
    Desk, asking, bare_desk, board_of, in_scratch, key, letter, plan_folder, show, write_file,
};
use vega::fleet::Role;
use vega::tui::{LEAVE_NAME, Model, Msg};

const THURBOX_KEYS: &str = include_str!("thurbox_keys.txt");
const BEFORE: &str = "ab";
const AFTER: &str = "cd";
const TEXT: &str = "abcd";

fn chord(name: &str) -> Msg {
    let mut modifiers = KeyModifiers::NONE;
    let mut rest = name;
    loop {
        if let Some(after) = rest.strip_prefix("ctrl+") {
            modifiers |= KeyModifiers::CONTROL;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("alt+") {
            modifiers |= KeyModifiers::ALT;
            rest = after;
        } else {
            break;
        }
    }
    let function = rest.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
    let code = match (rest, function) {
        ("pageup", _) => KeyCode::PageUp,
        ("pagedown", _) => KeyCode::PageDown,
        (_, Some(n)) => KeyCode::F(n),
        _ => KeyCode::Char(rest.chars().next().expect("a key")),
    };
    Msg::Key(KeyEvent::new(code, modifiers))
}

fn thurbox_keys() -> Vec<&'static str> {
    THURBOX_KEYS.lines().filter(|l| !l.is_empty()).collect()
}

fn asked_model(desk: &Desk) -> Model {
    write_file(
        &plan_folder(desk, "builder").join("plan.md"),
        b"# Plan\n\n## Cache\n\nKeep results for a day.\n",
    );
    let question =
        json!({"kind": "Question", "id": "gate-1", "text": "1. Cache: A memory, B disk."});
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(board_of(vec![asking("builder", Some("plan.md"), question)]));
    model
}

#[test]
fn a_key_thurbox_takes_does_nothing_in_vega() {
    let desk = bare_desk();
    for name in thurbox_keys() {
        let mut model = asked_model(&desk);
        for c in TEXT.chars() {
            model.update(letter(c));
        }
        for _ in AFTER.chars() {
            model.update(key(KeyCode::Left));
        }
        let (mouse, log) = (model.mouse(), model.log().len());
        let effects = model.update(chord(name));
        assert!(effects.is_empty(), "{name} made VEGA do {effects:?}");
        model.update(letter('X'));
        let view = show(&mut model, 120, 34);
        assert!(
            model.mouse() == mouse && model.log().len() == log,
            "{name} changed the mouse or said something"
        );
        assert!(!view.contains("Select and copy"), "{name} opened the help");
        assert!(
            view.contains(&format!("{BEFORE}X{AFTER}")),
            "{name} changed the text or moved the cursor:\n{view}"
        );
    }
}

#[test]
fn a_key_thurbox_takes_does_nothing_in_a_plan() {
    let desk = bare_desk();
    for name in thurbox_keys() {
        let mut model = asked_model(&desk);
        desk.open_plan(&mut model);
        let before = show(&mut model, 120, 34);
        let effects = model.update(chord(name));
        assert!(effects.is_empty(), "{name} made the plan do {effects:?}");
        assert_eq!(show(&mut model, 120, 34), before, "{name} changed the plan");
    }
}

fn long_conversation(desk: &Desk) -> Model {
    let mut model = desk.model(|_| {});
    in_scratch(&mut model);
    model.update(Msg::Role(Role::Reader, String::new()));
    for n in 0..40 {
        for c in format!("line {n}").chars() {
            model.update(letter(c));
        }
        model.update(key(KeyCode::Enter));
    }
    model
}

#[test]
fn a_key_thurbox_takes_does_not_scroll_and_the_alt_page_keys_do() {
    let desk = bare_desk();
    let mut model = long_conversation(&desk);
    let latest = show(&mut model, 120, 34);
    for name in thurbox_keys() {
        model.update(chord(name));
        assert_eq!(
            show(&mut model, 120, 34),
            latest,
            "{name} changed the screen"
        );
    }
    model.update(chord("alt+pageup"));
    let above = show(&mut model, 120, 34);
    assert!(above.contains("alt+PageDown"), "no way back down:\n{above}");
    model.update(chord("alt+pageup"));
    model.update(chord("pagedown"));
    assert!(
        show(&mut model, 120, 34).contains("more below"),
        "pagedown scrolled"
    );
    model.update(chord("alt+pagedown"));
    model.update(chord("alt+pagedown"));
    assert_eq!(show(&mut model, 120, 34), latest);
}

#[test]
fn the_keys_thurbox_hands_to_the_session_still_work() {
    let desk = bare_desk();
    let mut model = asked_model(&desk);
    for c in TEXT.chars() {
        model.update(letter(c));
    }
    model.update(key(KeyCode::Home));
    model.update(chord("ctrl+e"));
    model.update(letter('X'));
    let view = show(&mut model, 120, 34);
    assert!(view.contains(&format!("{TEXT}X")), "ctrl+e:\n{view}");
}

fn named_keys(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| word.trim_matches(|c: char| "`.,;:·()“”\"".contains(c)))
        .map(str::to_lowercase)
        .chain(tmux_names(text))
        .collect()
}

fn tmux_names(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter_map(|word| {
            let (held, letter) = word.split_once('-')?;
            let mut letters = letter.chars();
            let (letter, None) = (letters.next()?, letters.next()) else {
                return None;
            };
            match held {
                "C" => Some(format!("ctrl+{}", letter.to_ascii_lowercase())),
                "M" => Some(format!("alt+{}", letter.to_ascii_lowercase())),
                _ => None,
            }
        })
        .collect()
}

fn files_under(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files_under(&path, found);
        } else {
            found.push(path);
        }
    }
}

fn assert_free(what: &str, text: &str) {
    let taken = thurbox_keys();
    for name in named_keys(text) {
        assert!(
            !taken.contains(&name.as_str()),
            "{what} names {name}, which thurbox takes"
        );
    }
}

#[test]
fn nothing_vega_shows_or_documents_names_a_key_thurbox_takes() {
    let desk = bare_desk();
    let mut model = asked_model(&desk);
    assert_free("the footer", &show(&mut model, 170, 46));
    desk.open_plan(&mut model);
    assert_free("the plan", &show(&mut model, 170, 46));
    model.update(key(KeyCode::Esc));
    model.update(Msg::Role(Role::Reader, String::new()));
    assert_free("the reading footer", &show(&mut model, 170, 46));
    model.update(key(KeyCode::Tab));
    model.update(letter('?'));
    assert_free("the help", &show(&mut model, 170, 46));
    assert_free("the way back from the real VEGA", LEAVE_NAME);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<_> = ["README.md", "docs/agent.md", "install.sh", "install.ps1"]
        .iter()
        .map(|file| root.join(file))
        .collect();
    files_under(&root.join("scripts"), &mut files);
    for file in files {
        let text = fs::read_to_string(&file).expect("a text file");
        assert_free(&file.display().to_string(), &text);
    }
}
