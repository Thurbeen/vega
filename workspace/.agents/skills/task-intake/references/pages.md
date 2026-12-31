# Something to show the user

A plan, a design, a comparison, a decision page or a report is a local file of
the worker, which VEGA draws in its window. It goes on a hosted page only when
the user asks for one. When the user enters or changes things in the page itself,
it is an interface: see [interfaces.md](interfaces.md).

Where `skills/artifact/SKILL.md` is in the same folder as thurstack's skill, the
brief says:

```text
Show the user each plan, design, comparison, decision page or report with the artifact skill, never on a hosted page. Ask its choices in a Question with a decisions block, and name that Question in the Artifact's questions.
```

The skill's links open on this machine only. When the user has set another address
for them, pass it on as `THURSTACK_ARTIFACT_HOST` in the `env` of each new Task.
Never set or choose one yourself, and keep it out of public content.

Elsewhere it says:

```text
Show the user each plan, design, comparison, decision page or report as a file of your workspace: Markdown, or one HTML page with everything inside it. Put it on no hosted page and in no commit. Record it on your own Task, as `fleet help declare` says:
{"kind":"Artifact","id":"page","title":"THE TITLE","revision":1,"source":{"path":"THE/FILE/YOU/WROTE.html","media":"text/html"},"questions":["q-1"]}
Its choices are the Question that `questions` names, declared right after it, with a decisions block. Without a choice, leave `questions` out.
```
