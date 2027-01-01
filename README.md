# VEGA

<p align="center"><picture>
<source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">
<source media="(prefers-reduced-motion: reduce)" srcset="brand/logo-light.svg">
<source media="(prefers-color-scheme: dark)" srcset="brand/logo-animated-dark.svg">
<img src="brand/logo-animated-light.svg" alt="VEGA logo" width="264" height="96">
</picture></p>

VEGA is a Mission Control for [Fleet](https://github.com/Thurbeen/thurbox/tree/main/docs/fleet).
You say what you need. VEGA dispatches each piece of work to a worker Task,
follows it, brings you the worker's questions and reports the result. It
never does the work itself.

<p align="center"><a href="https://github.com/Thurbeen/vega/releases/download/media/vega-tour.mp4"><picture>
<source media="(prefers-reduced-motion: reduce)" srcset="https://github.com/Thurbeen/vega/releases/download/media/vega-tour-poster.png">
<img src="https://github.com/Thurbeen/vega/releases/download/media/vega-tour.gif" alt="VEGA's window: four workers come out of the star of VEGA, one asks for two decisions on its plan, and one button sends the answers" width="800">
</picture></a></p>

[The whole film](https://github.com/Thurbeen/vega/releases/download/media/vega-tour.mp4)
takes 50 seconds and has no sound; [docs/demo.md](docs/demo.md) tells it in words. The
request, the workers and what they say are made up.
[docs/agent.md](docs/agent.md#try-it-safely) has a try-out in scratch folders
that touches nothing of yours.

## Install

On Windows, download `VEGA.exe` from the
[newest release](https://github.com/Thurbeen/vega/releases) and open it. VEGA runs in WSL, and the window says so when WSL is missing. The file is
not signed, so Windows warns you the first time: "More info", then "Run anyway".

On an Android phone, `VEGA.apk` from the same release opens a VEGA that already runs on your
computer: [docs/android.md](docs/android.md).

On Linux, or in a WSL terminal, paste this and open the address it prints:

```sh
curl -fsSL https://raw.githubusercontent.com/Thurbeen/vega/main/get.sh | sh
```

VEGA then shows what is missing and installs it, in your home folder, after one
press. It stops for what only you can do: a system package and the sign-in of
Claude Code. **The same line updates VEGA**, between two turns: the conversation
and your own files stay, and VEGA's session starts again.
`vega remove` takes VEGA away again: it shows the list and asks once.
If a VEGA already runs in your coding agent's own screen, end the line with
`sh -s -- --task vega-next` to get this one beside it.
[docs/agent.md](docs/agent.md#install-and-update) says what the line does. It is a 0.x
pre-release.

### In your coding agent's own screen

You need Fleet v3 (with thurbox, or the fleet-only install), `jq` and a coding
agent on PATH that you have logged in to:

```sh
git clone https://github.com/Thurbeen/vega
cd vega
./install.sh
```

On Windows, in PowerShell 7: `./install.ps1`. That runs VEGA in your coding
agent's own screen.

VEGA works with the way you already plan. Workers use
[thurstack](https://github.com/Thurbeen/thurstack) where it is installed, and
`--plans` names a skill of yours or your spec files instead: see
[what makes the plans](docs/install.md#what-makes-the-plans).

For [VEGA's own program](docs/agent.md) on Windows without WSL, put `vega` on PATH,
run `vega setup` once (it needs Node 22 or newer, and asks before it installs the
adapter Claude is driven through) and install with `./install.ps1 -Harness vega`.

VEGA's own program is a 0.x pre-release for Linux and Windows. macOS is not
supported yet: the installer stops there when asked for `--harness vega`
([#49](https://github.com/Thurbeen/vega/issues/49)). To change between the two:
`./install.sh --uninstall`, then install again. In a checkout, `./install.sh --uninstall`
also takes VEGA out of Fleet. Update a checkout
with `git pull`. [docs/install.md](docs/install.md) has every step and option.

## First use

Open the window, or the address that `vega start` prints, and write what you need in
plain words. The window shows only what needs you: a question, a plan to decide, a go
to merge. Finished work waits on the shelf above the input.

From a terminal, or for a VEGA in your coding agent's own screen:

```sh
thurbox                       # VEGA is the session vega
fleet send vega "MESSAGE"     # or queue a message for it
```

Fleet must be running: thurbox, VEGA's window and `vega start` start it, or run
`fleet up`. VEGA calls you Slayer and may borrow a little
of Doom's vocabulary; names, commands and evidence stay exact.

## How it works

```text
you ──request──▶ VEGA ──vega dispatch (trust, parent labels)──▶ Fleet ──▶ worker Task
 ▲                ▲                                       │       (own worktree)
 └──reply─────────┴─ Questions, Artifacts, results ◀──────┘
```

- **Dispatch-only.** Every deliverable runs in a worker Task with its own
  workspace. VEGA's rules are in [workspace/AGENTS.md](workspace/AGENTS.md).
- **Never waits.** Workers carry `gateway.fleet.dev/parent` labels, so Fleet
  relays their Questions, Comments, Drafts, Artifacts and results into VEGA's
  inbox.
- **Fleet is the memory.** A cleared or restarted VEGA rebuilds its state
  from Fleet.
- **Artifacts are reviewed through VEGA.** What you say about a worker's
  plan goes back with `fleet send --about` as a thread on its Task.

More in [docs/how-it-works.md](docs/how-it-works.md).

## Docs

| Page | What it covers |
| --- | --- |
| [docs/install.md](docs/install.md) | The installer, step by step, and uninstalling |
| [docs/agent.md](docs/agent.md) | VEGA's own program: what it does, options, limits. It is written in Rust, like Fleet and thurbox |
| [docs/demo.md](docs/demo.md) | The film of VEGA in words, and how it is recorded again |
| [docs/how-it-works.md](docs/how-it-works.md) | Dispatch, Artifacts, labels, workspaces, and every file here |
| [docs/contributing.md](docs/contributing.md) | Tests, releases |

Keep personal additions in `workspace/CUSTOM.md` or
`workspace/private/INSTRUCTIONS.md`; git ignores both. Never commit
credentials, Fleet stores or personal config here.

## License

MIT, copyright 2026 Thurbeen.
