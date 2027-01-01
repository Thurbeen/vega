# How VEGA works

```text
you ──request──▶ VEGA ──vega dispatch (trust, parent labels)──▶ Fleet ──▶ worker Task
 ▲                ▲                                       │       (own worktree)
 └──reply─────────┴─ Questions, Artifacts, results ◀──────┘
```

- **Dispatch-only.** Every deliverable, however small, runs in a worker Task
  with its own workspace. VEGA routes, steers, checks recorded evidence and
  reports. Its rules are in [workspace/AGENTS.md](../workspace/AGENTS.md).
- **Never waits.** Workers carry `gateway.fleet.dev/parent` labels, so Fleet
  relays their Questions, Comments, Drafts, Artifacts and results into VEGA's
  inbox.
- **Artifacts are reviewed through VEGA.** A worker declares a plan, design,
  doc or report as an Artifact, in revisions; VEGA shows each revision with
  the URL of its views and never edits it. What you say about it, or next to
  its pasted link, goes back with `fleet send --about` as a thread on the
  worker's Task, with `--anchor` for text you quote. The digest lists each
  thread and who it waits on until the worker settles it.
- **Fleet is the memory.** Order, limits and pending decisions are
  `vega.fleet.dev/*` labels on the Tasks; held work has `dispatch` false. A
  cleared or restarted VEGA rebuilds its state from the
  [status digest](../workspace/.agents/skills/status-digest/SKILL.md).
- **Workspaces are URLs.** A worker names a repository by its local checkout,
  `git+file:///…`, when the private instructions map one, else by
  `git+https://…`; the runtime cuts a worktree on the branch
  `<task name>.<task uid>` from the URL's `#ref` or the remote's freshly fetched
  default branch. Deleting the Task keeps the branch and
  commits uncommitted work to `refs/fleet/preserved/…`. See
  [task-intake](../workspace/.agents/skills/task-intake/SKILL.md).
- **Workers run thurstack where it is installed.** Each brief then opens with
  `Use the thurstack skill.` and names a playbook and its first stage, one
  skill, or nothing for the router to pick. thurstack's fleet-worker and
  publish skills carry the rest: draft changes declared to Fleet, marked
  posts, Questions, merges and results. VEGA writes only the request, the
  user's limits and the thurstack settings, such as `merge.flow: ask`, with
  per-repository settings from the git-ignored `workspace/private/thurstack.yaml`.
  Without thurstack, the brief carries those few rules itself.
- **Plans come from what you use.** `vega set plans.with` names it once: thurstack,
  a skill of yours, spec files, or nothing. A plain Markdown file is enough.
- **Schedules and graphs.** Recurring work is a CronTask; its runs are not
  VEGA's children, so VEGA subscribes itself to their results on the Board
  `fleet`. Several known steps with a fixed order are one Workflow, whose
  nodes report back like any worker.
- **Its voice.** VEGA calls you Slayer and may borrow a little of Doom's vocabulary;
  names, commands and evidence stay exact.

## Files

| Path | What it is |
| --- | --- |
| `get.sh` | The one line that installs a release of VEGA's own program on Linux, or updates it |
| `install.sh`, `install.ps1` | Install or uninstall VEGA |
| `tasks/vega.json` | The Task the installer applies, once it sets the agent, workspace and config |
| `workspace/AGENTS.md` | VEGA's rules |
| `crates/vega` | VEGA's own program, in Rust like Fleet and thurbox; `./install.sh --harness vega` runs it as the Task, see [agent.md](agent.md) |
| `android` | The Android app that opens a running VEGA, see [android.md](android.md) |
| `workspace/prompts/mission-control.md` | Start-up, each turn, replies and re-hydration |
| `workspace/.agents/skills/task-intake/SKILL.md` | Create and dispatch a worker Task |
| `workspace/.agents/skills/task-status/SKILL.md` | One Task's state, steering, result checks, Artifacts and feedback threads |
| `workspace/.agents/skills/status-digest/SKILL.md` | One line per Task with its Artifacts and open threads, and the labels that hold order and limits |
| `workspace/.agents/skills/recurring-dispatch/SKILL.md` | Run a brief on a schedule as a CronTask |
| `workspace/.agents/skills/workflow-dispatch/SKILL.md` | Dispatch ordered steps as one Workflow |
| `workspace/.agents/skills/fleet-events/SKILL.md` | Hear about Tasks Fleet does not relay, through Board subscriptions |

The skills are standard `SKILL.md` packages; `npx skills add . --list` lists
them. Installing the skills alone creates no Task.

Keep personal additions in `workspace/CUSTOM.md` or
`workspace/private/INSTRUCTIONS.md`; git ignores both. Never commit
credentials, Fleet stores or personal config here.

