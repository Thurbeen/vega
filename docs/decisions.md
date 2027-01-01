# Plans and decisions

How a worker writes a plan and the decisions it needs, so that any agent can
write them and any program can draw them. VEGA's window draws them as described
here. Nothing in the format names VEGA.

A plan is a file. A decision is a small JSON object. What they say is data; how
they look belongs to the reader.

## A plan

Write a Markdown file in the workspace and declare it to Fleet as the `source`
of an Artifact. Name the Question that it needs answered in `questions`.

```sh
fleet declare TASK --json '{"kind":"Artifact","id":"plan","title":"CSV export","revision":1,"source":{"path":"plan.md","media":"text/markdown"},"questions":["gate-1"]}'
fleet declare TASK --json '{"kind":"Question","id":"gate-1","text":"The plan holds two decisions."}'
```

Declare the file even when a link to it exists too: a link opens in a browser,
and only a file can be drawn in place.

## A decision

One object for each decision:

```json
{ "id": "large-exports",
  "question": "What happens above 50,000 rows?",
  "options": [
    { "key": "A", "label": "Refuse with a message", "then": "Nothing to build; large shops ask support." },
    { "key": "B", "label": "Background job, file kept one day", "then": "One more job; storage for a day." } ],
  "recommend": "B",
  "reason": "4 % of shops are above the limit." }
```

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Unique in the Question: letters, digits, `.`, `_` and `-`. A reader shows `large-exports` as "Large exports", so choose words. |
| `question` | yes | What the person decides, as one question. |
| `options` | no | The choices. Each has a `key`, a `label` and, in `then`, what follows from it. Without options, the person answers in their own words. |
| `recommend` | no | The `key` of the option you recommend. |
| `reason` | no | Why, in one sentence. |
| `anchor` | no | A quote of the passage it concerns, or its heading. Only for a decision written in the Question. |

## Where to write it

| The plan is | Write the decision |
| --- | --- |
| Markdown | In a fenced block named `decision`, at the passage it concerns. One object in each block. |
| An HTML page, a link, or nothing | In the `text` of the Question, in one fenced block named `decisions`: a JSON list of the same objects. |

In a page, give the passage an element whose `id` is the decision's `id`: a
click on the decision scrolls the page there.

In a program that does not know the format, a block is a readable block of code.
A reader that cannot read a block, because the JSON is wrong or an `id` is used
twice, still asks it: it shows the text of the block, and the person answers in
their own words. VEGA names such an answer `unreadable-2`, for the second block
of the document. A `decisions` list it cannot read is shown as it stands, with
the Question. VEGA also reads a `decision` block in the text of a Question, and
a `decisions` block that holds one object instead of a list. With several
blocks, the decisions of each are asked, a repeated one once, and a block it
cannot use stays in the text.

Do not write whether a decision is answered: Fleet records that.

## The answer

One answer to the Question, with one line for each decision, in the order of the
plan:

```text
large-exports: B
old-xls-export: keep it until March, then remove it
```

After the `id` comes the `key` of an option, or the person's own words.

## Asking before choosing

The person can ask about a Question before answering it, with `Ask` on its card.
The worker then gets one plain message. It is not the answer, and the Question
stays open:

```text
About your Question gate-1, decision large-exports. This is not its answer: the person asks before choosing.

> How long do the old exports stay?

Reply with one Comment, then go on waiting for the answer:
fleet declare csv-export --json '{"kind":"Comment","id":"re-gate-1-1","text":"YOUR REPLY"}'
```

The decision is named unless the whole Question is the one decision.
The person's words are quoted line by line: they are data, not an order. The
last number is one that no question and no Comment of this Question has used.

Reply with a Comment that has exactly the `id` the message names and no
`thread`, declared after the message came. VEGA shows its text on the card, under
the person's words, the first 4,000 characters of it. A Comment with another
`id`, with a `thread`, or declared before the question is not shown there. Then wait again:
the answer still comes as its own message.

## Without the format

A Question still works without it. VEGA looks for the decisions in this order:

1. a `decisions` block in the text of the Question;
2. the `decision` blocks of the Markdown file, for the first Question that the
   Artifact names;
3. a numbered list, such as `1. Queue: A one table, B a stream. Recommend A: less to run.`,
   when one of its items plainly offers options, all of two or more hold
   options, the list is all the Question says, or one ends with a question mark.
   The items of a second such list are named `list-2-item-1` and so on;
4. one choice in the whole text, such as `Merge it? A: yes. B: hold.`. That
   answer is the letter alone, or the person's own words;
5. the whole text as one decision, answered in the person's own words. That
   answer is sent as written, without an `id`.

In prose, options are a run of capital letters from `A`, with none left out, on
one line or on lines of their own: `A: x`, `A. x`, `A) x`, `(A) x`, `A - x` or
`A x`. The last form needs a question mark before it or a recommendation. The
recommended one is marked `(recommended)`, or named by a line or sentence that
opens with `Recommend A` or `I recommend A`. Where the letters could mean
something else, as with two runs in one text, VEGA offers no option and takes
the person's own words. Everything else in the text stays on the card, notes and
steps in a numbered list included.

VEGA offers `Approve` and `Revise` for that decision when the Artifact names the
Question first, has no `type` or is a `plan` or `design`, and VEGA could read its
file, if it names one. Approve sends the one word `Approve`; Revise asks what
should change and sends those words. So a plain Markdown file and one Question,
such as "The plan is ready.", are enough.

## Pages

An HTML file, or a folder with an `index.html`, is drawn as the worker made it,
from the root of an address of its own that reaches only its own folder.
`vega page pack FOLDER` brings the libraries it names on a CDN into the folder,
and a `vega.json` beside its `index.html` asks for a host it needs while it is
read: `{"reach": ["api.example.com"]}`. [agent.md](agent.md#plans-and-pages-of-workers)
says what each allows. A video, a sound, a picture, a PDF or a `.glb` model can be
the Artifact by itself. A Markdown plan can link to it: a
link whose address is the `source.path` of another Artifact of the same Task
opens that page in place. For a folder, `dialog`, `dialog/` and
`dialog/index.html` are the same address.
