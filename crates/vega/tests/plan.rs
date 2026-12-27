use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::json;
use vega::plan::{self, Block, Choice, Kind, QItem, Refused, Review, State};

const DOC: &str = "# Title\n\nIntro line\ncontinues here.\n\n## Queue\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n```flow\nAPI -> Queue -> Worker\n```\n\n- one\n- two\n\n![chart](img/c.png)\n\n```\ncode\n```\n";

fn choice(key: &str, label: &str) -> Choice {
    Choice {
        key: key.to_owned(),
        label: label.to_owned(),
        changes: String::new(),
    }
}

fn item(id: &str, title: &str, anchor: &str, options: &[(&str, &str)]) -> QItem {
    QItem {
        id: id.to_owned(),
        title: title.to_owned(),
        anchor: anchor.to_owned(),
        options: options.iter().map(|(k, l)| choice(k, l)).collect(),
        ..QItem::default()
    }
}

fn items() -> Vec<QItem> {
    vec![
        item(
            "queue",
            "Queue backend",
            "## Queue",
            &[("A", "One table"), ("B", "A stream log")],
        ),
        item("ttl", "Lifetime", "continues here", &[("A", "1 day")]),
    ]
}

fn state() -> State {
    State {
        task: "w".to_owned(),
        artifact: "plan".to_owned(),
        revision: 2,
        question: "gate-approval-g1".to_owned(),
        blocks: plan::parse(DOC),
        items: items(),
        ..State::default()
    }
}

fn review(draft: Option<&Path>) -> Review {
    Review::new(state(), draft)
}

fn kinds(blocks: &[Block]) -> String {
    let names: Vec<&str> = blocks.iter().map(|b| b.kind.name()).collect();
    names.join(" ")
}

#[test]
fn parse_keeps_every_kind_of_block() {
    let blocks = plan::parse(DOC);
    assert_eq!(
        kinds(&blocks),
        "heading para heading table flow item item image code"
    );
    assert_eq!(blocks[0].level, 1);
    assert_eq!(blocks[1].text, "Intro line continues here.");
    assert_eq!(blocks[2].level, 2);
    assert_eq!(blocks[3].rows, [["A", "B"], ["1", "2"]]);
    assert_eq!(blocks[3].text, "A | B\n1 | 2");
    assert_eq!(blocks[4].nodes, ["API", "Queue", "Worker"]);
    assert_eq!(blocks[7].text, "chart");
    assert_eq!(blocks[7].src, "img/c.png");
    assert_eq!(blocks[8].text, "code");
}

#[test]
fn a_plan_written_on_windows_parses_the_same() {
    assert_eq!(plan::parse(&DOC.replace('\n', "\r\n")), plan::parse(DOC));
}

#[test]
fn hostile_markdown_stays_text_and_never_breaks_the_parser() {
    let odd = [
        "```",
        "```flow",
        "```flow\n->->\n",
        "#",
        "#######",
        "|",
        "||||",
        "| --- |",
        "![",
        "![]()",
        "![a](",
        "- ",
        "* ",
        "\r\n\r",
        "é|ü\n|é|\n|ü",
        "\u{202e}# reversed",
        "- \u{1f600}\n* \u{1f600}",
        "\0\u{1b}[2J",
    ];
    for markdown in odd {
        let blocks = plan::parse(markdown);
        let raw = serde_json::to_string(&blocks).expect("blocks are plain data");
        let back: Vec<Block> = serde_json::from_str(&raw).expect("blocks read back");
        assert_eq!(back, blocks, "{markdown:?}");
    }
    assert_eq!(plan::parse(&"#".repeat(4000))[0].level, 4000);
    assert_eq!(plan::parse(&"| a ".repeat(4000))[0].rows[0].len(), 4000);

    let blocks = plan::parse(
        "<script>alert(1)</script>\n# <img src=x onerror=alert(1)>\n![x](javascript:alert(1))\n![a](b c)\n![a](b))\n| --- |\n```\n# not a heading\n| not | a table",
    );
    assert_eq!(kinds(&blocks), "para heading para table code");
    assert_eq!(blocks[0].text, "<script>alert(1)</script>");
    assert_eq!(blocks[1].text, "<img src=x onerror=alert(1)>");
    assert_eq!(
        blocks[2].text,
        "![x](javascript:alert(1)) ![a](b c) ![a](b))"
    );
    assert!(blocks[3].rows.is_empty() && blocks[3].text.is_empty());
    assert_eq!(blocks[4].text, "# not a heading\n| not | a table");
    assert!(blocks.iter().all(|b| b.src.is_empty()));

    let image = plan::parse("words\n![x](javascript:alert)\nmore");
    assert_eq!(kinds(&image), "para image para");
    assert_eq!(image[1].src, "javascript:alert");
}

#[test]
fn a_question_points_at_the_part_of_the_plan_it_concerns() {
    let r = review(None);
    let s = r.state();
    assert_eq!(s.items[0].block, Some(2), "the heading");
    assert_eq!(s.items[1].block, Some(1), "the paragraph");
}

#[test]
fn an_anchor_prefers_a_heading_and_an_unknown_one_points_nowhere() {
    let blocks = plan::parse("Queue is mentioned first\n\n# Queue\n");
    assert_eq!(plan::find(&blocks, "### queue  "), Some(1));
    assert_eq!(plan::find(&blocks, "mentioned"), Some(0));
    assert_eq!(plan::find(&blocks, "absent"), None);
    assert_eq!(plan::find(&blocks, " # "), None);
    let lost = Review::new(
        State {
            blocks,
            items: vec![item("i", "T", "absent", &[("A", "a")])],
            ..State::default()
        },
        None,
    );
    assert_eq!(lost.state().items[0].block, None);
}

#[test]
fn a_plain_text_question_still_gives_options() {
    let got = plan::items_from_text(
        "Pick:\n1. Queue backend: A One table, B A stream log. Recommend A: nothing new to operate.\n2. Rollout: A staged, B all at once.",
    );
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].id, "1");
    assert_eq!(got[0].title, "Queue backend");
    assert_eq!(
        got[0].options,
        [choice("A", "One table"), choice("B", "A stream log")]
    );
    assert_eq!(got[0].recommend, "A");
    assert_eq!(got[0].reason, "nothing new to operate");
    assert_eq!(got[0].block, None);
    assert_eq!(
        got[1].options,
        [choice("A", "staged"), choice("B", "all at once")]
    );
    assert_eq!(got[1].recommend, "");
}

#[test]
fn odd_plain_text_questions_are_read_like_the_reference_does() {
    let got = plan::items_from_text(
        "  2) Rollout: A staged; B all at once\n3. Storage: Recommended B: cheaper.\nx. no number\n4.no space\n5 no mark\n6. Mode: BETA B fast, Cx no, D\n7. Bare title\n8. Depth: A shallow. We recommend a\tfor now",
    );
    let ids: Vec<&str> = got.iter().map(|it| it.id.as_str()).collect();
    assert_eq!(ids, ["2", "3", "6", "7", "8"]);
    assert_eq!(
        got[0].options,
        [choice("A", "staged"), choice("B", "all at once")]
    );
    assert_eq!(
        (got[1].title.as_str(), got[1].options.len()),
        ("Storage", 0)
    );
    assert_eq!(
        (got[1].recommend.as_str(), got[1].reason.as_str()),
        ("B", "cheaper")
    );
    assert_eq!(got[2].options, [choice("B", "fast")]);
    assert_eq!(
        (got[3].title.as_str(), got[3].options.len()),
        ("Bare title", 0)
    );
    assert_eq!(got[4].options, [choice("A", "shallow")]);
    assert_eq!(
        (got[4].recommend.as_str(), got[4].reason.as_str()),
        ("a", "for now")
    );
    assert_eq!(
        plan::items_from_text("We recommend Alpha\n1. T: recommend AB").len(),
        1
    );
    assert_eq!(plan::items_from_text("1. T: recommend AB")[0].recommend, "");
}

#[cfg(unix)]
#[test]
fn a_draft_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("a temporary directory");
    let draft = dir.path().join("drafts").join("w.json");
    review(Some(&draft)).pick("queue", "A").expect("offered");
    let mode = |path: &Path| {
        fs::metadata(path)
            .expect("the path exists")
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(&draft), 0o600);
    assert_eq!(mode(&dir.path().join("drafts")), 0o700);
}

#[test]
fn hostile_question_items_are_cleaned_before_they_are_shown() {
    let mut hostile = vec![QItem {
        id: "a\u{1b}[2J".to_owned(),
        title: "t\u{7}\nwo".to_owned(),
        options: vec![choice("A\u{0}", "x\u{202e}y\u{7}")],
        ..QItem::default()
    }];
    plan::clean_items(&mut hostile);
    assert_eq!(hostile[0].id, "a[2J");
    assert_eq!(hostile[0].title, "t wo");
    assert_eq!(hostile[0].options, [choice("A", "xy")]);
}

fn shown(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    let owned = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
    pairs.iter().map(owned).collect()
}

#[test]
fn nothing_leaves_before_every_decision_has_an_answer_and_then_each_has_one_line() {
    let mut r = review(None);
    assert_eq!(r.pick("queue", "Z"), Err(Refused::NotOffered));
    assert_eq!(r.pick("nope", "A"), Err(Refused::NoSuchDecision));
    assert_eq!(r.pick("queue", ""), Err(Refused::NotOffered));
    assert!(r.answers().is_empty());
    r.pick("queue", "A").expect("offered");
    r.pick("queue", "B").expect("a pick can change");
    let half = shown(&[("queue", "B")]);
    assert_eq!(r.send(&half), Err(Refused::StillOpen));
    r.answer_in_own_words("ttl", " two\ndays, please ")
        .expect("words");
    assert_eq!(r.send(&half), Err(Refused::NotAsShown));
    let all = shown(&[("queue", "B"), ("ttl", "two days, please")]);
    let sent = r.send(&all).expect("every decision has an answer");
    assert_eq!(sent.question, "gate-approval-g1");
    assert_eq!(sent.text, "queue: B\nttl: two days, please");
}

#[test]
fn answers_on_their_way_do_not_change_until_fleet_says_what_became_of_them() {
    let mut r = review(None);
    r.pick("queue", "A").expect("offered");
    r.pick("ttl", "A").expect("offered");
    let all = shown(&[("queue", "A"), ("ttl", "A")]);
    r.send(&all).expect("sent");
    assert_eq!(r.pick("queue", "B"), Err(Refused::Sending));
    assert_eq!(r.answer_in_own_words("ttl", "x"), Err(Refused::Sending));
    assert_eq!(r.send(&all), Err(Refused::Sending), "sent twice");
    r.not_sent();
    r.pick("queue", "B").expect("open again after a failure");
}

#[test]
fn a_question_with_no_decisions_is_answered_in_plain_words() {
    let whole = QItem {
        id: plan::WHOLE_QUESTION.to_owned(),
        title: "What now?".to_owned(),
        ..QItem::default()
    };
    let state = State {
        question: "q".to_owned(),
        items: vec![whole],
        ..State::default()
    };
    let mut r = Review::new(state, None);
    r.answer_in_own_words(plan::WHOLE_QUESTION, "stop here")
        .expect("words");
    let sent = r
        .send(&shown(&[(plan::WHOLE_QUESTION, "stop here")]))
        .expect("sent");
    assert_eq!(sent.text, "stop here");
}

#[test]
fn a_draft_survives_a_restart_and_goes_once_the_answers_are_sent() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let draft = dir.path().join("drafts").join("w.json");
    let mut r = review(Some(&draft));
    r.pick("queue", "A").expect("offered");
    r.answer_in_own_words("ttl", "forever").expect("words");
    let again = review(Some(&draft));
    assert_eq!(
        again.answers(),
        shown(&[("queue", "A"), ("ttl", "forever")])
    );
    again.sent();
    assert!(!draft.exists() && review(Some(&draft)).answers().is_empty());
}

#[test]
fn a_draft_of_another_revision_or_a_torn_one_is_ignored() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let draft = dir.path().join("w.json");
    let read = |saved: &str| {
        fs::write(&draft, saved).expect("the draft is written");
        review(Some(&draft)).answers()
    };
    let saved = |question: &str, revision: u64, key: &str| {
        json!({"question": question, "revision": revision, "picks": {"queue": key}}).to_string()
    };
    assert_eq!(
        read(&saved("gate-approval-g1", 2, "A")),
        shown(&[("queue", "A")])
    );
    assert!(read(&saved("gate-approval-g1", 1, "A")).is_empty());
    assert!(read(&saved("another", 2, "A")).is_empty());
    assert!(read(&saved("gate-approval-g1", 2, "Z")).is_empty());
    assert!(read("{\"question\": \"gate-approval-g1\", \"revi").is_empty());
}

#[test]
fn two_decisions_never_share_an_id() {
    let items = ["same", "same", ""].map(|id| item(id, "T", "", &[("A", "a")]));
    let r = Review::new(
        State {
            items: items.to_vec(),
            ..State::default()
        },
        None,
    );
    let ids: Vec<&str> = r.state().items.iter().map(|it| it.id.as_str()).collect();
    assert_eq!(ids, ["same", "same-2", "3"]);
}

#[test]
fn a_plan_reaches_the_window_as_plain_data() {
    let r = review(None);
    let shown = serde_json::to_value(r.state()).expect("the plan is data");
    assert_eq!(
        shown["blocks"][0],
        json!({"kind": "heading", "level": 1, "text": "Title"})
    );
    assert_eq!(
        shown["blocks"][4]["nodes"],
        json!(["API", "Queue", "Worker"])
    );
    assert_eq!(
        shown["items"][1],
        json!({"id": "ttl", "title": "Lifetime", "anchor": "continues here",
            "options": [{"key": "A", "label": "1 day"}], "block": 1})
    );
    assert_eq!(Kind::default(), Kind::Para);
}

#[test]
fn words_of_an_answer_carry_no_hidden_characters() {
    let mut r = review(None);
    r.answer_in_own_words("ttl", "kept\u{1b}[2J  here\u{202e}")
        .expect("words");
    assert_eq!(r.answers(), shown(&[("ttl", "kept[2J here")]));
}
