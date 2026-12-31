# Something to show the user

A plan, a design, a doc, a comparison, a decision page or a report is a local
file of the worker, which VEGA draws in its window. When the user enters or
changes things in the page itself, it is an interface: see
[interfaces.md](interfaces.md).

- When [plans.md](plans.md) adds lines of its own for the plan, or plan mode
  makes it, those lines alone cover the plan: take `plan` out of the lines below.
- Only when the user asks for a hosted page, the brief says so in place of the
  words against it.

Where `skills/artifact/SKILL.md` is in the same folder as thurstack's skill, the
brief says:

```text
Show the user each plan, design, doc, comparison, decision page or report with the artifact skill, never on a hosted page. Ask its choices in a Question with a decisions block, and name that Question in the Artifact's questions.
```

The skill's links open on this machine only. When the user has set another address
for them, in your own environment or in words, pass it on as
`THURSTACK_ARTIFACT_HOST` in the `env` of each new Task on this machine. Never set
or choose one yourself, and keep it out of public content.

Elsewhere it says:

```text
Show the user each plan, design, doc, comparison, decision page or report as a file of your workspace: Markdown (text/markdown), or one HTML page with everything inside it. Put it on no hosted page, and in no commit unless the work asks for the file. Record it on your own Task, as `fleet help declare` says, each with an `id` of its own:
{"kind":"Artifact","id":"page","title":"THE TITLE","revision":1,"source":{"path":"THE/FILE/YOU/WROTE.html","media":"text/html"},"questions":["page-r1"]}
Its choices are the Question that `questions` names, declared right after it, with a decisions block and an id not used before. Without a choice, leave `questions` out. After a change to the file, declare it again with the next `revision`.
```
