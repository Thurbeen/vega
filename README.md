# VEGA

VEGA is a Mission Control for [Fleet](https://github.com/Thurbeen/thurbox/tree/main/docs/fleet):
one Fleet Task whose agent only dispatches work to worker Tasks, follows them
and reports back. It is instructions, prompts and six agent skills; Fleet
runs it like any other Task.

## Install

You need Fleet v3 (with thurbox, or the fleet-only install), `jq`, a coding
agent on PATH that you have logged in to, and
[thurstack](https://github.com/Thurbeen/thurstack), which every worker runs:

```sh
npx skills add Thurbeen/thurstack --global --skill '*' --agent universal claude-code --yes
```

Then tell your agent `Set up thurstack.` Its setup skill can install VEGA too.
Or install VEGA yourself:

```sh
git clone https://github.com/Thurbeen/vega
cd vega
./install.sh
```

On Windows, in PowerShell 7: `./install.ps1`.

The installer:

1. checks that `fleet` is Fleet v3, that `jq` is on PATH and that the
   thurstack skills are in `~/.agents/skills` (and in `~/.claude/skills` for
   Claude Code);
2. runs `fleet init` when there is no Fleet config yet; an existing one is kept;
3. picks the agent: `--harness NAME`, else the first one `fleet doctor` finds
   on PATH;
4. adds `[forge.hosts]` for `github.com` and `gitlab.com` when the config has
   none and `gh` or `glab` is on PATH, so workers can declare their changes;
5. applies the Task `vega`, which works in this checkout's `workspace/`.

It installs into `--config PATH`, else `FLEET_CONFIG`, else Fleet's per-user
config. Run it again at any time: it changes only what is missing.

Talk to VEGA in thurbox, where it is the session `vega`, or queue a message
with `fleet send vega "MESSAGE"`. VEGA calls you Slayer and may borrow a
little of Doom's vocabulary; names, commands and evidence stay exact. Fleet
must be running: thurbox starts `fleet up`; with the fleet-only install, run
`fleet up` yourself. Claude Code
asks once whether to trust the `workspace/` folder: answer it in VEGA's
session, since Fleet never does; VEGA starts once you do.

Update with `git pull`: VEGA reads its instructions from this checkout.
Uninstall with `./install.sh --uninstall` (`./install.ps1 -Uninstall`). It
deletes the Task `vega`; its workers and this checkout stay. Fleet removes
the Task once its session is at rest, so finish or exit VEGA's agent in
thurbox; until then the installer says what Fleet waits for. To change the
agent or the checkout, uninstall, then install again.

## How it works

```text
you ──request──▶ VEGA ──fleet apply (parent labels)──▶ Fleet ──▶ worker Task
 ▲                ▲                                       │       (own worktree)
 └──reply─────────┴─ Questions, Artifacts, results ◀──────┘
```

- **Dispatch-only.** Every deliverable, however small, runs in a worker Task
  with its own workspace. VEGA routes, steers, checks recorded evidence and
  reports. Its rules are in [workspace/AGENTS.md](workspace/AGENTS.md).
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
  [status digest](workspace/.agents/skills/status-digest/SKILL.md).
- **Workspaces are URLs.** A worker names a repository by its local checkout,
  `git+file:///…`, when the private instructions map one, else by
  `git+https://…`; the runtime cuts a worktree on the branch
  `<task name>.<task uid>` from the URL's `#ref` or the remote's freshly fetched
  default branch. Deleting the Task keeps the branch and
  commits uncommitted work to `refs/fleet/preserved/…`. See
  [task-intake](workspace/.agents/skills/task-intake/SKILL.md).
- **Workers run thurstack.** Each brief opens with
  `Use the thurstack skill.` and names a playbook and its first stage, one
  skill, or nothing for the router to pick. thurstack's fleet-worker and
  publish skills carry the rest: draft changes declared to Fleet, marked
  posts, Questions, merges and results. VEGA writes only the request, the
  user's limits and the thurstack settings, such as `merge.flow: ask`, with
  per-repository settings from the git-ignored `workspace/private/thurstack.yaml`.
- **Schedules and graphs.** Recurring work is a CronTask; its runs are not
  VEGA's children, so VEGA subscribes itself to their results on the Board
  `fleet`. Several known steps with a fixed order are one Workflow, whose
  nodes report back like any worker.

## Files

| Path | What it is |
| --- | --- |
| `install.sh`, `install.ps1` | Install or uninstall VEGA |
| `tasks/vega.json` | The Task the installer applies, once it sets the agent, workspace and config |
| `workspace/AGENTS.md` | VEGA's rules |
| `crates/vega` | VEGA's own program, in Rust like Fleet and thurbox; `./install.sh --harness vega` runs it as the Task, see [docs/agent.md](docs/agent.md) |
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

## Tests

Contributors need Python 3.11 or newer, `uv`, `jq` and a Fleet v3 binary; the program in `crates/vega` also needs the Rust toolchain that `rust-toolchain.toml` pins:

```sh
FLEET_BIN=/path/to/fleet uv run --no-project python -m unittest discover -s tests -v
prek run --all-files
```

The tests install VEGA with both installers into a sandboxed HOME and a store
on Fleet's fake runtime, so no agent starts. The PowerShell tests run when
`pwsh` is on PATH. Then they run the commands the guidance ships: workers
report into VEGA's inbox, the digest rebuilds state, follow-ups amend, and
every example resource applies. They cannot prove a model obeys the prose.

## License

MIT, copyright 2026 Thurbeen.
