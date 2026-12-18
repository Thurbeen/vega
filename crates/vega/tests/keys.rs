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
const TEXT: &str = "abc";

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
    let code = match rest.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        Some(n) => KeyCode::F(n),
        None => KeyCode::Char(rest.chars().next().expect("a key")),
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
        model.update(key(KeyCode::Home));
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
            view.contains(&format!("X{TEXT}")),
            "{name} moved the cursor:\n{view}"
        );
    }
}

fn named_keys(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| word.trim_matches(|c: char| "`.,;:·()“”\"".contains(c)))
        .filter(|word| {
            let lower = word.to_lowercase();
            lower.starts_with("ctrl+")
                || lower.starts_with("alt+")
                || (lower.starts_with('f')
                    && lower.len() > 1
                    && lower[1..].chars().all(|c| c.is_ascii_digit()))
        })
        .map(str::to_lowercase)
        .collect()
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
    model.update(Msg::Role(Role::Reader, String::new()));
    assert_free("the reading footer", &show(&mut model, 170, 46));
    model.update(key(KeyCode::Tab));
    model.update(letter('?'));
    assert_free("the help", &show(&mut model, 170, 46));
    assert_free("the way back from the real VEGA", LEAVE_NAME);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in ["README.md", "docs/agent.md"] {
        let text = fs::read_to_string(root.join(file)).expect("the doc");
        assert_free(file, &text);
    }
}
