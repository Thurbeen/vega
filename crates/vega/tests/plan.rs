use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::json;
use vega::plan::{self, AskBack, Block, Choice, Comment, Kind, QItem, Review, State};

const PATIENCE: Duration = Duration::from_secs(10);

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
    let s = review(None).snapshot();
    assert_eq!(s.items[0].block, Some(2), "the heading");
    assert_eq!(s.items[1].block, Some(1), "the paragraph");
    assert_eq!(s.cursor, 2, "the plan opens at the first question's part");
    assert_eq!(s.sel_from, None);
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
    assert_eq!(lost.snapshot().items[0].block, None);
    assert_eq!(lost.snapshot().cursor, 0);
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

#[test]
fn answers_comments_and_questions_back_go_together() {
    let r = review(None);
    assert!(r.pick("queue", "B"));
    r.comment(1, 1, "", "why so slow?");
    let sends = r.snapshot().sends();
    assert_eq!(
        sends.len(),
        1,
        "a half-answered Question sends only the comment"
    );
    assert_eq!(
        sends[0].args,
        ["--about=plan@2", "--anchor=Intro line continues here."]
    );
    assert_eq!(sends[0].text, "why so slow?");
    assert_eq!(r.snapshot().missing(), ["ttl"]);

    assert!(r.pick("ttl", "A"));
    let sends = r.snapshot().sends();
    assert_eq!(sends.len(), 2);
    assert_eq!(sends[1].args, ["--answers=gate-approval-g1"]);
    assert_eq!(
        sends[1].text,
        "1. Queue backend: B A stream log\n2. Lifetime: A 1 day"
    );

    r.ask_back("ttl", "who reads late?");
    let sends = r.snapshot().sends();
    assert!(
        sends.iter().all(|s| !s.args[0].starts_with("--answers")),
        "asking back must hold the answer: Fleet keeps the first answer"
    );
    assert_eq!(
        sends[1].args,
        ["--about=plan@2", "--anchor=Intro line continues here."]
    );
    assert_eq!(
        sends[1].text,
        "Before deciding on \"Lifetime\": who reads late?"
    );
}

#[test]
fn an_option_that_was_not_offered_is_refused() {
    let r = review(None);
    assert!(!r.pick("queue", "Z"));
    assert!(!r.pick("nope", "A"));
    assert!(!r.pick("queue", ""));
    assert!(r.snapshot().picks.is_empty());
}

#[test]
fn a_draft_survives_a_crash_and_a_sent_review_is_frozen() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let draft = dir.path().join("drafts").join("w.json");
    let r = review(Some(&draft));
    r.pick("queue", "A");
    r.comment(0, 1, "", "note");
    r.ask_back("ttl", "until when?");
    r.focus(1);
    let again = review(Some(&draft)).snapshot();
    assert_eq!(again.picks.get("queue").map(String::as_str), Some("A"));
    assert_eq!(again.comments.len(), 1);
    assert_eq!(again.ask_backs.len(), 1);
    assert_eq!((again.current, again.cursor), (1, 1));

    r.mark_sent();
    assert!(!r.pick("queue", "B"));
    r.comment(0, 0, "", "late");
    r.move_to(0);
    let s = r.snapshot();
    assert!(s.sent, "the review is sent");
    assert_eq!(s.picks.get("queue").map(String::as_str), Some("A"));
    assert_eq!((s.comments.len(), s.cursor), (1, 1));
    assert!(!draft.exists(), "the draft of a sent review was kept");
    assert!(review(Some(&draft)).snapshot().picks.is_empty());
}

#[cfg(unix)]
#[test]
fn a_draft_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("a temporary directory");
    let draft = dir.path().join("drafts").join("w.json");
    review(Some(&draft)).pick("queue", "A");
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
fn a_draft_for_another_question_or_revision_or_a_broken_one_is_ignored() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let draft = dir.path().join("w.json");
    let write = |saved: serde_json::Value| {
        fs::write(&draft, saved.to_string()).expect("the draft is written");
    };
    write(
        json!({"question": "gate-approval-g1", "revision": 1, "picks": {"queue": "A"}, "cursor": 4}),
    );
    assert!(review(Some(&draft)).snapshot().picks.is_empty());
    write(json!({"question": "another", "revision": 2, "picks": {"queue": "A"}}));
    assert!(review(Some(&draft)).snapshot().picks.is_empty());
    fs::write(&draft, "{\"question\": \"gate-approval-g1\", \"revi").expect("a torn draft");
    assert_eq!(review(Some(&draft)).snapshot().cursor, 2);

    write(
        json!({"question": "gate-approval-g1", "revision": 2, "picks": null, "comments": null, "askBacks": null,
            "selFrom": -1, "current": 99, "cursor": -7, "sent": true, "blocks": [{"kind": "para", "text": "forged"}]}),
    );
    let s = review(Some(&draft)).snapshot();
    assert_eq!(
        (s.current, s.cursor),
        (1, 2),
        "a position outside the plan is brought back"
    );
    assert!(!s.sent, "a draft cannot mark the review sent");
    assert_eq!(
        s.blocks,
        plan::parse(DOC),
        "a draft cannot replace the plan"
    );

    write(json!({"question": "gate-approval-g1", "revision": 2, "current": 1, "cursor": 99}));
    let s = review(Some(&draft)).snapshot();
    assert_eq!((s.current, s.cursor), (1, 8));
}

#[test]
fn both_screens_see_each_change() {
    let r = review(None);
    let changes = r.subscribe();
    r.select(Some(1), 3);
    r.pick("queue", "B");
    let mut last = State::default();
    for _ in 0..2 {
        last = changes.recv_timeout(PATIENCE).expect("a change arrives");
    }
    assert_eq!((last.sel_from, last.cursor), (Some(1), 3));
    assert_eq!(last.picks.get("queue").map(String::as_str), Some("B"));
    r.mark_sent();
    assert!(
        changes
            .recv_timeout(PATIENCE)
            .expect("the sending is seen")
            .sent
    );
}

#[test]
fn a_screen_that_stops_reading_does_not_block_the_other() {
    let r = review(None);
    let slow = r.subscribe();
    let gone = r.subscribe();
    drop(gone);
    for block in 0..40 {
        r.move_to(block % 9);
    }
    assert_eq!(r.snapshot().cursor, 39 % 9);
    let mut seen = 0;
    while slow.try_recv().is_ok() {
        seen += 1;
    }
    assert_eq!(
        seen, 8,
        "only the newest few changes wait for a slow screen"
    );
}

#[test]
fn moving_selecting_and_focusing_stay_inside_the_plan() {
    let r = review(None);
    r.move_to(99);
    assert_eq!(r.snapshot().cursor, 8);
    r.select(Some(99), 99);
    assert_eq!((r.snapshot().sel_from, r.snapshot().cursor), (Some(8), 8));
    r.select(None, 0);
    assert_eq!((r.snapshot().sel_from, r.snapshot().cursor), (None, 0));
    r.select(Some(4), 6);
    r.focus(-1);
    let s = r.snapshot();
    assert_eq!((s.current, s.cursor, s.sel_from), (1, 1, None));
    r.focus(2);
    assert_eq!((r.snapshot().current, r.snapshot().cursor), (0, 2));
    r.focus(i64::MIN);
    assert_eq!(r.snapshot().current, 0);

    let empty = Review::new(State::default(), None);
    empty.move_to(3);
    empty.select(Some(3), 3);
    empty.focus(3);
    empty.comment(2, 1, "", "on nothing");
    let s = empty.snapshot();
    assert_eq!((s.cursor, s.sel_from, s.current), (0, None, 0));
    assert_eq!((s.comments[0].from, s.comments[0].to), (0, 0));
    assert_eq!(s.comments[0].quote, "");
    assert!(s.sends().is_empty() && s.missing().is_empty());
}

#[test]
fn a_comment_quotes_the_parts_it_is_about() {
    let r = review(None);
    r.select(Some(1), 5);
    r.comment(5, 1, " ", "  across parts  ");
    r.comment(0, 0, "chosen words", "on a selection");
    r.comment(0, 0, "", "   ");
    r.ask_back("ttl", " \n ");
    let s = r.snapshot();
    assert_eq!(s.comments.len(), 2);
    assert!(s.ask_backs.is_empty());
    assert_eq!(s.sel_from, None);
    assert_eq!((s.comments[0].from, s.comments[0].to), (1, 5));
    assert_eq!(s.comments[0].quote, "Intro line continues here. … one");
    assert_eq!(s.comments[0].text, "across parts");
    assert_eq!(s.comments[1].quote, "chosen words");

    let long = plan::parse(&format!("{}\n\n  spaced \t out  ", "é".repeat(200)));
    let quoted = plan::quote(&long, 0, 0);
    assert_eq!(quoted.chars().count(), 161);
    assert!(quoted.ends_with('…'));
    assert_eq!(plan::quote(&long, 1, 0), "spaced out");
    assert_eq!(plan::quote(&long, 2, 3), "");
}

#[test]
fn a_held_review_does_not_change_until_the_delivery_is_known() {
    let r = review(None);
    r.comment(0, 0, "", "first");
    r.comment(1, 1, "", "second");
    r.ask_back("queue", "why a queue?");
    r.hold(true);
    assert!(!r.pick("queue", "A"));
    r.comment(2, 2, "", "while sending");
    r.move_to(5);
    let s = r.snapshot();
    assert_eq!((s.comments.len(), s.cursor), (2, 2));
    assert!(s.picks.is_empty());

    r.delivered(3);
    let s = r.snapshot();
    assert!(s.ask_backs.is_empty());
    let kept: Vec<&str> = s.comments.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        kept,
        ["while sending"],
        "a change made while held is neither sent nor lost"
    );
    assert_eq!(
        (s.cursor, s.picks.get("queue").map(String::as_str)),
        (5, Some("A"))
    );
    assert!(r.pick("queue", "B"), "the review is released");
    r.delivered(5);
    assert_eq!(
        r.snapshot().picks.len(),
        1,
        "a delivery never drops an answer"
    );
}

#[test]
fn sends_never_start_an_option_value_with_a_dash_or_name_a_missing_artifact() {
    let blocks = plan::parse("# Plan\n\n--flag starts this part\n");
    let items = vec![item("i", "T", "", &[("A", "a")])];
    let state = |artifact: &str| State {
        task: "w".to_owned(),
        artifact: artifact.to_owned(),
        revision: 3,
        question: "-q".to_owned(),
        blocks: blocks.clone(),
        items: items.clone(),
        ..State::default()
    };
    let r = Review::new(state("plan"), None);
    r.comment(1, 1, "", "why");
    r.ask_back("ghost", "ignored");
    r.ask_back("i", "really?");
    let sends = r.snapshot().sends();
    assert_eq!(sends.len(), 2);
    assert_eq!(
        sends[0].args,
        ["--about=plan@3", "--anchor=--flag starts this part"]
    );
    assert_eq!(sends[1].args, ["--about=plan@3"]);
    assert!(
        sends
            .iter()
            .flat_map(|s| &s.args)
            .all(|arg| arg.starts_with("--about=") || arg.starts_with("--anchor="))
    );
    r.delivered(1);
    let s = r.snapshot();
    assert_eq!((s.comments.len(), s.ask_backs.len()), (0, 1));

    let bare = Review::new(state(""), None);
    bare.comment(1, 1, "", "why");
    bare.pick("i", "A");
    let sends = bare.snapshot().sends();
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].args, ["--answers=-q"]);
    assert_eq!(sends[0].text, "1. T: A a");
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

#[test]
fn the_state_both_screens_share_is_plain_json_with_the_page_s_names() {
    let r = review(None);
    r.pick("queue", "A");
    r.ask_back("ttl", "until when?");
    let shown = serde_json::to_value(r.snapshot()).expect("the state is data");
    assert_eq!(shown["selFrom"], -1);
    assert_eq!(shown["cursor"], 2);
    assert_eq!(shown["revision"], 2);
    assert_eq!(shown["picks"], json!({"queue": "A"}));
    assert_eq!(
        shown["askBacks"],
        json!([{"item": "ttl", "text": "until when?"}])
    );
    assert_eq!(shown["comments"], json!([]));
    assert_eq!(shown["sent"], false);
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
    let unplaced = serde_json::to_value(item("i", "T", "", &[])).expect("an item is data");
    assert_eq!(unplaced["block"], -1);
    let read: QItem = serde_json::from_value(json!({"id": "i", "block": -1})).expect("an item");
    assert_eq!(read.block, None);
    let back: State = serde_json::from_value(shown).expect("the state reads back");
    assert_eq!(back, r.snapshot());
    assert_eq!(Kind::default(), Kind::Para);
}

#[test]
fn a_draft_cannot_bring_hidden_characters_or_a_pick_that_was_not_offered() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let draft = dir.path().join("w.json");
    let saved = json!({"question": "gate-approval-g1", "revision": 2,
        "picks": {"queue": "Z", "ttl": "A", "nothing": "A"},
        "comments": [
            {"from": 900, "to": 901, "quote": "a\n\tquote\u{202e}", "text": "kept\u{1b}[2J  here"},
            {"from": 0, "to": 0, "quote": "q", "text": "\u{200b}"}],
        "askBacks": [{"item": "queue", "text": "why\u{202e}  so"}, {"item": "nothing", "text": "x"}]});
    fs::write(&draft, saved.to_string()).expect("the draft is written");
    let s = review(Some(&draft)).snapshot();
    assert_eq!(
        s.picks.iter().collect::<Vec<_>>(),
        [(&"ttl".to_owned(), &"A".to_owned())]
    );
    let end = s.blocks.len() - 1;
    assert_eq!(
        s.comments,
        [Comment {
            from: end,
            to: end,
            quote: "a quote".to_owned(),
            text: "kept[2J here".to_owned()
        }]
    );
    assert_eq!(
        s.ask_backs,
        [AskBack {
            item: "queue".to_owned(),
            text: "why so".to_owned()
        }]
    );
}
