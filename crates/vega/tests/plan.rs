use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::json;
use vega::markdown::{self, Block, Span};
use vega::plan::{self, Choice, QItem, Refused, Review, State};

const DOC: &str = "# Title\n\nIntro line\ncontinues here.\n\n## Queue\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n```flow\nAPI -> Queue -> Worker\n```\n\n- one\n- two\n\n![chart](img/c.png)\n\n```\ncode\n```\n";

fn choice(key: &str, label: &str) -> Choice {
    Choice {
        key: key.to_owned(),
        label: label.to_owned(),
        then: String::new(),
    }
}

fn item(id: &str, title: &str, anchor: &str, options: &[(&str, &str)]) -> QItem {
    QItem {
        id: id.to_owned(),
        question: title.to_owned(),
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
        blocks: markdown::parse(DOC).blocks,
        items: items(),
        ..State::default()
    }
}

fn review(draft: Option<&Path>) -> Review {
    Review::new(state(), draft)
}

fn kinds(blocks: &[Block]) -> String {
    let shown = serde_json::to_value(blocks).expect("blocks are data");
    let names: Vec<&str> = shown
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["kind"].as_str())
        .collect();
    names.join(" ")
}

fn text(words: &str) -> Span {
    Span::Text {
        text: words.to_owned(),
    }
}

fn slots<'a>(blocks: &'a [Block]) -> Vec<(usize, &'a str)> {
    let slot = |(at, block): (usize, &'a Block)| match block {
        Block::Decision { id } => Some((at, id.as_str())),
        _ => None,
    };
    blocks.iter().enumerate().filter_map(slot).collect()
}

#[test]
fn parse_keeps_every_kind_of_block() {
    let blocks = markdown::parse(DOC).blocks;
    assert_eq!(
        kinds(&blocks),
        "heading para heading table flow list para code"
    );
    assert_eq!(blocks[1].plain(), "Intro line continues here.");
    assert_eq!(blocks[3].plain(), "A | B\n1 | 2");
    assert_eq!(blocks[5].plain(), "one\ntwo");
    let picture = Span::Image {
        alt: "chart".to_owned(),
        src: "img/c.png".to_owned(),
    };
    assert_eq!(
        blocks[6],
        Block::Para {
            spans: vec![picture]
        }
    );
    assert_eq!(markdown::pictures(DOC), ["img/c.png"]);
}

#[test]
fn words_keep_their_marks_and_lists_keep_their_depth() {
    let blocks =
        markdown::parse("**bold** `x` [a](https://a.test)\n\n3. one\n   - two\n\n     more\n")
            .blocks;
    assert_eq!(
        serde_json::to_value(&blocks).expect("data"),
        json!([
            {"kind": "para", "spans": [
                {"kind": "strong", "spans": [{"kind": "text", "text": "bold"}]},
                {"kind": "text", "text": " "}, {"kind": "code", "text": "x"},
                {"kind": "text", "text": " "},
                {"kind": "link", "href": "https://a.test", "spans": [{"kind": "text", "text": "a"}]}]},
            {"kind": "list", "start": 3, "items": [[
                {"kind": "para", "spans": [{"kind": "text", "text": "one"}]},
                {"kind": "list", "items": [[
                    {"kind": "para", "spans": [{"kind": "text", "text": "two"}]},
                    {"kind": "para", "spans": [{"kind": "text", "text": "more"}]}]]}]]}
        ])
    );
}

#[test]
fn a_plan_written_on_windows_parses_the_same() {
    assert_eq!(
        markdown::parse(&DOC.replace('\n', "\r\n")),
        markdown::parse(DOC)
    );
}

#[test]
fn hostile_markdown_stays_text_and_never_breaks_the_parser() {
    let deep = [
        "> ".repeat(20_000),
        "- ".repeat(20_000),
        "[".repeat(20_000),
        "*a ".repeat(20_000),
        "| a ".repeat(4_000),
        "https://".repeat(200_000),
        "https://a_b](".repeat(20_000),
        "https://a.test/_b_c ".repeat(50_000),
        "`https://a.test/_b_c` ".repeat(50_000),
    ];
    for markdown in deep {
        let blocks = markdown::parse(&markdown).blocks;
        serde_json::to_string(&blocks).expect("blocks are plain data");
    }
    let blocks = markdown::parse("<script>alert(1)</script>\n\nsee <img src=x onerror=alert(1)>");
    assert_eq!(blocks.blocks[0].plain().trim(), "<script>alert(1)</script>");
    assert_eq!(blocks.blocks[1].plain(), "see <img src=x onerror=alert(1)>");
}

#[test]
fn marks_inside_a_bare_address_stay_in_it() {
    for address in [
        "https://example.test/pkg/__init__.py",
        "http://example.test/*a*/~~b~~/_c_.md?d=*e*f",
        "HTTPS://example.test/_a_/b",
    ] {
        let said = format!("See {address} now, **and {address}**.");
        let spans = vec![
            text(&format!("See {address} now, ")),
            Span::Strong {
                spans: vec![text(&format!("and {address}"))],
            },
            text("."),
        ];
        assert_eq!(markdown::parse(&said).blocks, [Block::Para { spans }]);
    }
}

#[test]
fn a_mark_that_ends_strong_words_ends_the_address_in_them() {
    let strong = |words: &str| Span::Strong {
        spans: vec![text(words)],
    };
    let of = |said: &str| markdown::parse(said).blocks;
    let para = |spans| [Block::Para { spans }];
    assert_eq!(
        of("**https://a.test/x**—the change"),
        para(vec![strong("https://a.test/x"), text("—the change")])
    );
    assert_eq!(
        of("**https://a.test/_x_y**/**https://b.test**"),
        para(vec![
            strong("https://a.test/_x_y"),
            text("/"),
            strong("https://b.test")
        ])
    );
    let em = Span::Em {
        spans: vec![text("x https://a.test/a")],
    };
    assert_eq!(of("*x https://a.test/a*b"), para(vec![em, text("b")]));
}

#[test]
fn an_address_in_code_or_in_a_link_is_left_as_it_is() {
    let address = "https://example.test/_a_/b";
    let said = format!("`{address}` <{address}> [_x_]({address})\n\n```\n{address}\n```\n");
    let blocks = markdown::parse(&said).blocks;
    let link = |spans| Span::Link {
        href: address.to_owned(),
        spans,
    };
    let spans = vec![
        Span::Code {
            text: address.to_owned(),
        },
        text(" "),
        link(vec![text(address)]),
        text(" "),
        link(vec![Span::Em {
            spans: vec![text("x")],
        }]),
    ];
    assert_eq!(blocks[0], Block::Para { spans });
    assert_eq!(blocks[1].plain(), address);
}

#[test]
fn a_link_that_is_no_web_address_loses_its_address() {
    for href in [
        "javascript:alert(1)",
        "JavaScript:x",
        "data:text/html,x",
        "file:///etc",
        "vbscript:x",
    ] {
        let blocks = markdown::parse(&format!("[words](<{href}>)")).blocks;
        assert_eq!(
            blocks,
            [Block::Para {
                spans: vec![text("words")]
            }],
            "{href}"
        );
    }
    let kept = markdown::parse("[page](mock/index.html)").blocks;
    assert!(matches!(&kept[..], [Block::Para { spans }]
        if matches!(&spans[..], [Span::Link { href, .. }] if href == "mock/index.html")));
}

const DECIDED: &str = r#"# Export

Above the limit:

```decision
{ "id": "large-exports", "question": "What happens above 50,000 rows?",
  "options": [{ "key": "A", "label": "Refuse", "then": "Nothing to build." }, { "key": "B", "label": "A job" }],
  "recommend": "B", "reason": "few shops" }
```

After it.
"#;

#[test]
fn a_decision_block_is_a_decision_at_its_passage() {
    let read = markdown::parse_plan(DECIDED);
    assert_eq!(kinds(&read.blocks), "heading para decision para");
    let decision = &read.decisions[0];
    assert_eq!(decision.id, "large-exports");
    assert_eq!(decision.question, "What happens above 50,000 rows?");
    assert_eq!(decision.options[0].then, "Nothing to build.");
    assert_eq!(decision.recommend, "B");
}

#[test]
fn a_block_that_cannot_be_read_is_still_asked_and_answered_in_words() {
    let twice = format!("{DECIDED}\n{DECIDED}");
    let read = markdown::parse_plan(&twice);
    let ids: Vec<&str> = read.decisions.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["large-exports", "unreadable-2"]);
    assert_eq!(
        kinds(&read.blocks),
        "heading para decision para heading para decision para"
    );
    for bad in [
        "{ not json",
        r#"{"question": "no id"}"#,
        r#"{"id": "no-question"}"#,
        r#"{"id": "two words", "question": "Q?"}"#,
        r#"{"id": "q", "question": "Q?", "options": [{"key": "A", "label": "a"}, {"key": "A", "label": "b"}]}"#,
    ] {
        let read = markdown::parse_plan(&format!("```decision\n{bad}\n```\n"));
        assert_eq!(kinds(&read.blocks), "decision", "{bad}");
        assert_eq!(read.decisions[0].id, "unreadable-1");
        assert!(read.decisions[0].question.ends_with(bad), "{bad}");
        assert!(read.decisions[0].options.is_empty());
    }
}

#[test]
fn a_question_can_list_its_decisions() {
    let listed = "Two things:\n\n```decisions\n[{\"id\": \"a\", \"question\": \"A, or not?\", \"anchor\": \"passage\"}, {\"id\": \"b\", \"question\": \"B?\"}]\n```\n";
    let items = plan::decisions(listed).expect("a list");
    assert_eq!(items[0].question, "A, or not?");
    assert_eq!(items[0].anchor, "passage");
    assert_eq!(items.len(), 2);
    assert_eq!(plan::decisions("1. A: A x, B y"), None);
    assert_eq!(plan::decisions(&listed.replace("\"b\"", "\"a\"")), None);
}

#[test]
fn each_decision_stands_at_the_passage_it_quotes() {
    let r = review(None);
    let blocks = &r.state().blocks;
    assert_eq!(slots(blocks), [(2, "ttl"), (9, "queue")]);
    assert_eq!(blocks.len(), 10, "queue ends its section");
}

#[test]
fn a_decision_that_quotes_nothing_known_stands_at_the_end() {
    let items = [
        item("lost", "T", "absent", &[]),
        item("first", "T", "mentioned", &[]),
        item("second", "T", "mentioned", &[]),
    ];
    let blocks = markdown::parse("Queue is mentioned\n\n# Queue\n").blocks;
    let placed = plan::place(blocks, &items);
    assert_eq!(slots(&placed), [(1, "first"), (2, "second"), (4, "lost")]);
}

#[test]
fn a_block_of_a_decision_nobody_asks_is_not_drawn() {
    let blocks = markdown::parse_plan(DECIDED).blocks;
    let placed = plan::place(blocks, &[item("other", "T", "", &[])]);
    assert_eq!(slots(&placed), [(3, "other")]);
}

#[test]
fn a_plain_text_question_still_gives_options() {
    let got = plan::items_from_text(
        "Pick:\n1. Queue backend: A One table, B A stream log. Recommend A: nothing new to operate.\n2. Rollout: A staged, B all at once.",
    );
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].id, "1");
    assert_eq!(got[0].question, "Queue backend");
    assert_eq!(
        got[0].options,
        [choice("A", "One table"), choice("B", "A stream log")]
    );
    assert_eq!(got[0].recommend, "A");
    assert_eq!(got[0].reason, "nothing new to operate");
    assert_eq!(
        got[1].options,
        [choice("A", "staged"), choice("B", "all at once")]
    );
    assert_eq!(got[1].recommend, "");
}

fn offered(item: &QItem) -> String {
    let options = item.options.iter().map(|o| {
        let then = if o.then.is_empty() {
            String::new()
        } else {
            format!(" [{}]", o.then)
        };
        format!("{} {}{then}", o.key, o.label)
    });
    let options: Vec<String> = options.collect();
    format!("{} > {}", options.join(" | "), item.recommend)
}

#[test]
fn a_choice_in_prose_is_read_in_the_forms_people_write() {
    for (text, wanted) in [
        (
            "Merge 7?\nA: merge it. B: leave it open, and say why.\nRecommend A: CI is green.",
            "A merge it | B leave it open, and say why > A",
        ),
        (
            "Merge 7?\n\nA. Merge it (recommended).\nB. Hold. It waits for the next version.",
            "A Merge it | B Hold [It waits for the next version.] > A",
        ),
        (
            "Merge 7?\n- **A**: merge\n- **B**: hold\n\nI recommend option B.",
            "A merge | B hold > B",
        ),
        (
            "Merge 7?\n- **A:** merge\n- **B:** hold",
            "A merge | B hold > ",
        ),
        ("Merge 7? (A) merge or (B) hold", "A merge | B hold > "),
        (
            "Merge 7?\nA) merge\n   and tell the others\nB) hold\n   until Monday\nCI is green.",
            "A merge [and tell the others] | B hold [until Monday] > ",
        ),
        (
            "Merge 7?\nOption A - merge\nOption B - hold",
            "A merge | B hold > ",
        ),
        (
            "Merge 7? A merge, B hold. Recommendation: A",
            "A merge | B hold > A",
        ),
        (
            "Merge 7?\nA (recommended): merge\nB: hold",
            "A merge | B hold > A",
        ),
        (
            "Merge 7?\nRecommended: A. CI is green.\nA: merge\nB: hold",
            "A merge | B hold > A",
        ),
        (
            "Merge 7?\nA: merge\nB: hold\nI do not recommend B.",
            "A merge | B hold > ",
        ),
        (
            "Merge 7?\nA: merge\nB: hold\nRecommend A or B.",
            "A merge | B hold > ",
        ),
        (
            "Merge 7?\nA: merge (recommended)\nB: hold\nRecommend B.",
            "A merge (recommended) | B hold > ",
        ),
        (
            "Merge 7?\nA: merge\nB: hold\nI recommend a short wait.",
            "A merge | B hold > ",
        ),
    ] {
        let item = plan::choice_from_text(text).unwrap_or_else(|| panic!("no choice in {text:?}"));
        assert_eq!(offered(&item), wanted, "{text:?}");
        assert!(item.question.starts_with("Merge 7?"), "{:?}", item.question);
    }
}

#[test]
fn a_semicolon_in_an_address_cuts_no_option_and_no_reason() {
    let address = "https://example.test/log;v=2?a=1;b=2";
    let text = format!(
        "Which log?\nA: read {address} first; it is short\nB: skip it\nRecommend A: see {address} for why."
    );
    let item = plan::choice_from_text(&text).expect("a choice");
    assert_eq!(item.options[0].label, format!("read {address} first"));
    assert_eq!(item.options[0].then, "it is short");
    assert_eq!(item.reason, format!("see {address} for why"));
    let inline = format!("Which log? A: skip it, B: read {address} first. Both are kept.");
    let item = plan::choice_from_text(&inline).expect("a choice");
    assert_eq!(item.options[1].label, format!("read {address} first"));
    assert_eq!(item.question, "Which log?\n\nBoth are kept.");
}

#[test]
fn a_semicolon_without_a_space_still_ends_an_option_outside_an_address() {
    let advised = "Which log? A: keep it, B: drop it;A (recommended)";
    let item = plan::choice_from_text(advised).expect("a choice");
    assert_eq!(offered(&item), "A keep it | B drop it > ");
    let asks_later = "Two ways. A: keep it, B: drop it;or do you see a third?";
    assert_eq!(plan::choice_from_text(asks_later), None);
}

#[test]
fn a_recommendation_is_taken_only_where_the_worker_plainly_makes_it() {
    for line in [
        "Recommend C, since the release is frozen.",
        "I can\u{2019}t recommend B.",
        "I can't recommend B.",
        "I no longer recommend B, it breaks the login.",
        "Never recommended: B, says the vendor.",
        "If CI is red, I recommend B. CI is green today.",
        "The reviewer recommends B; I disagree and want A.",
        "My earlier note said \"recommend B\" but tests now pass.",
        "```\nbot: x\nrecommend B\n```",
        "The reviewer said: recommend B. I disagree.",
        "Reviewer: Recommend B\nMe: no, the release waits for this.",
        "Recommend A? No: production is frozen.",
    ] {
        let text = format!("Merge 7?\nA: merge\nB: hold\n{line}");
        let item = plan::choice_from_text(&text).expect("a choice");
        assert_eq!(offered(&item), "A merge | B hold > ", "{line:?}");
        assert!(item.question.contains(line), "{:?}", item.question);
    }
    let text = "Merge 7?\nA: merge (recommended)\nB: hold\nRecommend B: production is frozen.";
    let item = plan::choice_from_text(text).expect("a choice");
    assert_eq!(offered(&item), "A merge (recommended) | B hold > ");
    assert!(item.question.contains("Recommend B: production is frozen."));
    let text = "Merge 7?\nA: merge\nB: hold\nRecommend A. It is green. Warning: this deletes the old table.";
    let item = plan::choice_from_text(text).expect("a choice");
    assert_eq!(
        (item.recommend.as_str(), item.reason.as_str()),
        ("A", "It is green")
    );
    assert!(
        item.question
            .contains("Warning: this deletes the old table.")
    );
}

#[test]
fn a_report_in_a_list_is_no_decision_and_hides_none() {
    let report = "Tests are done:\n1. Browsers: A passed, B failed.\n2. Phones: nothing to report\n\nMerge 7?\nA: merge\nB: hold\nRecommend B.";
    assert!(plan::items_from_text(report).is_empty());
    let item = plan::choice_from_text(report).expect("the real choice");
    assert_eq!(offered(&item), "A merge | B hold > B");
    assert!(item.question.contains("1. Browsers: A passed, B failed."));
}

#[test]
fn options_under_a_numbered_question_may_stand_apart() {
    let spread = "1. Which queue?\n\nA: table\nB: stream\n\nRecommend A: simple.\n\n2. When?\n\nA: now\nB: later";
    let items = plan::items_from_text(spread);
    let shown: Vec<String> = items.iter().map(offered).collect();
    assert_eq!(shown, ["A table | B stream > A", "A now | B later > "]);
    let checked = "I checked:\n1. Is it green?\n2. Is it fast?\n\nA: merge\nB: hold";
    let items = plan::items_from_text(checked);
    assert!(items.iter().all(|item| item.options.is_empty()));
}

#[test]
fn a_second_list_names_its_decisions_apart() {
    let text = "Now:\n1. Merge? A yes, B no\n\nThen:\n1. Release? A yes, B no";
    let ids: Vec<String> = plan::items_from_text(text)
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(ids, ["1", "list-2-item-1"]);
}

#[test]
fn a_text_that_repeats_itself_is_read_at_once() {
    let started = std::time::Instant::now();
    for text in [
        "Recommend A. ".repeat(4000),
        "Recommend A.\n".repeat(4000),
        "1. Go?\n\n".repeat(4000),
    ] {
        plan::choice_from_text(&text);
        plan::items_from_text(&text);
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn what_is_not_plainly_a_choice_gives_no_options() {
    for text in [
        "What should it be called?",
        "Which plan, A or B?",
        "Vitamins: A, B, C?",
        "Is it done? A person looked at it, and B. Smith agreed.",
        "A person must look. B is the name of the branch.",
        "Which one?\nA: merge\nC: hold",
        "What should I call it? I tested two hosts: A was fast, B was slow.",
        "The plan is ready. I tested two hosts: A was fast, B was slow.",
        "I tested two hosts.\nA: 5 ms\nB: 9 ms\nWhat should I call the export?",
        "Which one?\nB: merge\nC: hold",
        "Which one?\nA: only this",
        "First?\nA: yes\nB: no\nSecond?\nA: red\nB: blue",
        "The log says:\n```\nA: one\nB: two\n```\nWhat now?",
        "```decisions\n[{\"id\": \"x\", \"question\": \"Go? A: yes. B: no.\",}]\n```",
        "",
    ] {
        assert_eq!(plan::choice_from_text(text), None, "{text:?}");
    }
}

#[test]
fn nothing_a_question_says_beside_its_choice_is_lost() {
    let item = plan::choice_from_text(
        "Merge 7? It makes links.\nA: merge it. B: hold. Both keep the branch.\nRecommend A: green.\nNot checked:\n1. Safari\n2. Firefox",
    )
    .expect("a choice");
    assert_eq!(
        item.question,
        "Merge 7? It makes links.\n\nBoth keep the branch.\n\nNot checked:\n1. Safari\n2. Firefox"
    );
    assert_eq!(item.reason, "green");
}

#[test]
fn numbered_lines_are_decisions_only_when_one_of_them_asks() {
    let read = |text: &str| -> Vec<String> {
        let items = plan::items_from_text(text);
        items
            .iter()
            .map(|item| format!("{}. {} > {}", item.id, item.question, offered(item)))
            .collect()
    };
    assert_eq!(
        read("Done:\n1. copied 40 tables\n2. deleted the old ones"),
        [] as [&str; 0]
    );
    assert_eq!(
        read("1. Which name?\n2. Which region?"),
        ["1. Which name? >  > ", "2. Which region? >  > "]
    );
    assert_eq!(
        read(
            "Done:\n1. copied\n2. checked\n\nDecide:\n1. Old table? A keep, B drop.\n2. The name of the new one"
        ),
        [
            "1. Old table? > A keep | B drop > ",
            "2. The name of the new one >  > "
        ]
    );
    assert_eq!(
        read(
            "1. Which queue?\n   A: a table\n   B: a stream\n   Recommend A.\n\n2. When?\nA. now\nB. later\nNot tested: Safari."
        ),
        [
            "1. Which queue? > A a table | B a stream > A",
            "2. When? > A now | B later > "
        ]
    );
    assert_eq!(
        read("Steps:\n1. I copy\n2. I check\nA: go\nB: stop"),
        [] as [&str; 0]
    );
    assert_eq!(
        read(
            "1. Storage: Recommended B: cheaper.\n2. Mode: BETA B fast, Cx no, D\n3. Depth: A shallow"
        ),
        [] as [&str; 0]
    );
}

#[test]
fn a_block_that_holds_one_decision_or_is_named_so_is_read_in_a_question_too() {
    let one = |id: &str| format!("{{\"id\": \"{id}\", \"question\": \"Go?\"}}");
    let ids = |text: &str| -> Option<Vec<String>> {
        let items = plan::decisions(text)?;
        Some(items.into_iter().map(|item| item.id).collect())
    };
    let (a, b) = (one("a"), one("b"));
    let several = format!("Two.\n```decision\n{a}\n```\nThen:\n```decision\n{b}\n```");
    assert_eq!(ids(&several), Some(vec!["a".to_owned(), "b".to_owned()]));
    let items = plan::decisions(&several).expect("decisions");
    assert_eq!(
        plan::around(&several, &items, plan::Source::List),
        "Two.\nThen:"
    );
    assert_eq!(
        ids(&format!("```decisions\n{a}\n```")),
        Some(vec!["a".to_owned()])
    );
    for repeated in ["decision", "decisions"] {
        let twice = format!("```decisions\n[{a}]\n```\n```{repeated}\n{a}\n```");
        let items = plan::decisions(&twice).expect("decisions");
        assert_eq!(ids(&twice), Some(vec!["a".to_owned()]));
        assert_eq!(plan::around(&twice, &items, plan::Source::List), "");
    }
}

#[test]
fn every_block_of_a_question_is_asked_or_stays_in_sight() {
    let good = "```decisions\n[{\"id\": \"x\", \"question\": \"Go?\"}]\n```";
    let more = "```decision\n{\"id\": \"y\", \"question\": \"Delete the backups?\"}\n```";
    let both = format!("{good}\n{more}");
    let ids: Vec<String> = plan::decisions(&both)
        .expect("decisions")
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(ids, ["x", "y"]);
    for unread in [
        "```decision\n{\"id\": \"y\",}\n```",
        "```decision\n{\"id\": \"x\", \"question\": \"Delete the backups?\"}\n```",
    ] {
        let text = format!("Two.\n{good}\n{unread}");
        let items = plan::decisions(&text).expect("decisions");
        assert_eq!(items.len(), 1);
        let said = plan::around(&text, &items, plan::Source::List);
        assert_eq!(said, format!("Two.\n{unread}"));
    }
}

#[test]
fn one_numbered_line_is_a_choice_when_it_is_all_the_question_says() {
    let items = plan::items_from_text("1. Go on: A yes, B no\n");
    let shown: Vec<String> = items.iter().map(offered).collect();
    assert_eq!(shown, ["A yes | B no > "]);
    assert!(plan::items_from_text("Done:\n1. Two hosts: A was fast, B was slow").is_empty());
    let open =
        "1. I compared two hosts: A was fast, B was slow. What should the new one be called?";
    let items = plan::items_from_text(open);
    assert_eq!(items[0].question, open.trim_start_matches("1. "));
    assert_eq!(offered(&items[0]), " > ");
}

#[test]
fn a_plain_item_makes_no_choice_of_the_report_beside_it() {
    let items = plan::items_from_text(
        "1. Merge it? A yes, B no.\n2. Tested: A passed, B failed.\n3. Wrote the report.",
    );
    let shown: Vec<String> = items.iter().map(offered).collect();
    assert_eq!(shown, ["A yes | B no > ", " > ", " > "]);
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
        question: "t\u{7}\nwo".to_owned(),
        options: vec![choice("A\u{0}", "x\u{202e}y\u{7}")],
        ..QItem::default()
    }];
    plan::clean_items(&mut hostile);
    assert_eq!(hostile[0].id, "a[2J");
    assert_eq!(hostile[0].question, "t wo");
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
        question: "What now?".to_owned(),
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
    let saved =
        |version: &str, key: &str| json!({"version": version, "picks": {"queue": key}}).to_string();
    let version = review(None).state().version.clone();
    assert_eq!(read(&saved(&version, "A")), shown(&[("queue", "A")]));
    assert!(read(&saved("another", "A")).is_empty());
    assert!(read(&saved(&version, "Z")).is_empty());
    assert!(read("{\"version\": \"").is_empty());
}

#[test]
fn a_question_whose_options_change_is_another_version() {
    let asked = |keep: &str, drop: &str| {
        let text = format!("1. Old table? A {keep}, B {drop}");
        let items = plan::items_from_text(&text);
        let state = State {
            items,
            ..State::default()
        };
        Review::new(state, None).state().version.clone()
    };
    assert_eq!(asked("keep it", "drop it"), asked("keep it", "drop it"));
    assert_ne!(asked("keep it", "drop it"), asked("drop it", "keep it"));
}

#[test]
fn what_a_question_says_around_its_decisions_is_kept() {
    use plan::Source;
    let list = "40 of 200 tables moved.\n\n```decisions\n[{\"id\": \"go-on\", \"question\": \"Go on?\"}]\n```\nIt can wait.";
    let items = plan::decisions(list).expect("a list");
    assert_eq!(
        plan::around(list, &items, Source::List),
        "40 of 200 tables moved.\n\nIt can wait."
    );
    let numbered = "It failed.\n1. Go on?: A yes, B no";
    let items = plan::items_from_text(numbered);
    assert_eq!(plan::around(numbered, &items, Source::Lines), "It failed.");
    let asked = [("go-on", "Go on?"), ("old-table", "Old table?")]
        .map(|(id, question)| item(id, question, "", &[]));
    let steps = "Done so far:\n1. copied 40 tables\n2. deleted the old ones";
    assert_eq!(plan::around(steps, &asked, Source::Elsewhere), steps);
    let told = "1. copied 40 tables\n2. dropped the backup, no way back (go-on)";
    assert_eq!(plan::around(told, &asked, Source::List), told);
    let short = [item("backup", "Backup", "", &[])];
    let warning = "2. dropped the backup, no way back (backup)";
    assert_eq!(plan::around(warning, &short, Source::List), warning);
    let warning = "2. Backup dropped, no way back (backup)";
    assert_eq!(plan::around(warning, &short, Source::List), warning);
    let repeated =
        "See plan.md.\n1. Go on (go-on): A yes\n2. Old table (old-table, delete): A keep";
    assert_eq!(
        plan::around(repeated, &asked, Source::Elsewhere),
        "See plan.md."
    );
    let broken = "```decisions\n[{\"id\": \"x\",}]\n```";
    assert_eq!(plan::around(broken, &asked, Source::Elsewhere), broken);
    assert_eq!(plan::around("What now?", &asked, Source::Whole), "");
}

#[test]
fn a_decision_block_outside_a_plan_that_asks_stays_code() {
    let read = markdown::parse(DECIDED);
    assert_eq!(kinds(&read.blocks), "heading para code para");
    assert!(read.decisions.is_empty());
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
        json!({"kind": "heading", "level": 1, "spans": [{"kind": "text", "text": "Title"}]})
    );
    assert_eq!(shown["blocks"][2], json!({"kind": "decision", "id": "ttl"}));
    assert_eq!(
        shown["items"][1],
        json!({"id": "ttl", "question": "Lifetime", "anchor": "continues here",
            "options": [{"key": "A", "label": "1 day"}]})
    );
}

#[test]
fn words_of_an_answer_carry_no_hidden_characters() {
    let mut r = review(None);
    r.answer_in_own_words("ttl", "kept\u{1b}[2J  here\u{202e}")
        .expect("words");
    assert_eq!(r.answers(), shown(&[("ttl", "kept[2J here")]));
}
