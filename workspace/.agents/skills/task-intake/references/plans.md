# Plans

Whatever makes the plan, except thurstack, the worker then waits for the user's
answer: a small change gets no plan.

Read what makes plans for the repository:

```sh
fleet get task "$FLEET_TASK" | jq -r '(.metadata.labels // {}) as $l | [$l["vega.fleet.dev/plans-with.OWNER/NAME"], $l["vega.fleet.dev/plans-with"]] | map(select(. != null and . != "")) | first // "unset"'
```

| Value | The brief says, before the request |
| --- | --- |
| `thurstack` | nothing more, since its playbooks plan, where the worker has its skills; else as `none` |
| `unset` | the same as `thurstack` |
| `skill:NAME` | `Make the plan with your skill or command NAME, in the file it names.` |
| `files:GLOB` | `Write the plan as a new file that matches GLOB, in the form of the ones there.` |
| `plan-mode` | `Plan as you do in plan mode, without entering it: change nothing before the answer.` |
| `none` | `Plan as you usually do.` |

Unless thurstack plans, the brief goes on with these lines:

```text
When the plan is ready, record these two facts on your own Task, with its title and the path of the file you wrote, as `fleet help declare` says, then end your turn:
{"kind":"Artifact","id":"plan","type":"plan","title":"THE TITLE","revision":1,"source":{"path":"THE/FILE/YOU/WROTE.md","media":"text/markdown"},"questions":["plan-r1"]}
{"kind":"Question","id":"plan-r1","text":"The plan is ready."}
The answer `Approve`, or words that clearly approve, means go on. Any other answer says what to change: declare the file again as the next revision, with a new Question.
```

When the brief opens with the thurstack preamble, add this line too:

```text
This plan takes the place of the plan of your playbook, and the user wants its Question asked.
```

When the user approves a plan in a message to you, send exactly `Approve` as the
answer.

When the setting is `none` or `unset`, thurstack is not there and the repository
keeps its specs in a folder such as `specs/`, or the worker's agent has a skill or
command whose name says plan or spec, propose `files:specs/*.md` or `skill:NAME`
once, in one line after `Under way.`, and set nothing before a yes.

The user changes the setting with `vega set plans.with VALUE`, for one repository
with `--repository OWNER/NAME`; `default` clears it. Where there is no `vega`
program, set the label yourself when they ask:
`fleet label task "$FLEET_TASK" "vega.fleet.dev/plans-with=VALUE"`.
