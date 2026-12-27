# VEGA

<p align="center"><img src="brand/vega-logo-animated.svg" alt="VEGA logo" width="382" height="140"></p>

VEGA is a Mission Control for [Fleet](https://github.com/Thurbeen/thurbox/tree/main/docs/fleet).
You say what you need. VEGA dispatches each piece of work to a worker Task,
follows it, brings you the worker's questions and reports the result. It
never does the work itself.

[![VEGA's first run: a first Task is dispatched, asks a question in its plan, and delivers](https://github.com/Thurbeen/vega/releases/download/v0.1.0/vega-demo.gif)](https://github.com/Thurbeen/vega/releases/download/v0.1.0/vega-demo.mp4)

The same recording [as a video](https://github.com/Thurbeen/vega/releases/download/v0.1.0/vega-demo.mp4).

## Try it

This is what the recording shows. It needs
[Fleet v3](https://github.com/Thurbeen/thurbox/tree/main/docs/fleet) and a
signed-in `claude`, and it touches nothing of yours: the store and the home
are scratch folders.

On Linux or WSL (x86_64):

```sh
curl -fsSLO https://github.com/Thurbeen/vega/releases/download/v0.1.0/vega-v0.1.0-x86_64-unknown-linux-musl.tar.gz
tar -xzf vega-v0.1.0-x86_64-unknown-linux-musl.tar.gz
cd vega-v0.1.0-x86_64-unknown-linux-musl
export VEGA_HOME=/tmp/vega-try/home
export FLEET_CONFIG=/tmp/vega-try/fleet/fleet.toml
./vega
```

The [releases](https://github.com/Thurbeen/vega/releases) also hold Linux
arm64 and a Windows zip with `vega.exe`; set the same two variables to
folders of your choice.

Press Enter at every step. VEGA checks what it needs, keeps the default
choices and runs one harmless first Task: press `alt+n` when it asks, `1` to
pick, `s` then Enter to send. `ctrl+c` leaves, and `./vega` brings the
conversation back. Remove it all with `rm -rf /tmp/vega-try`.

## Install

You need Fleet v3 (with thurbox, or the fleet-only install), `jq`, a coding
agent on PATH that you have logged in to, and
[thurstack](https://github.com/Thurbeen/thurstack), which every worker runs:

```sh
npx skills add Thurbeen/thurstack --global --skill '*' --agent universal claude-code --yes
```

Then tell your agent `Set up thurstack.` and install VEGA:

```sh
git clone https://github.com/Thurbeen/vega
cd vega
./install.sh
```

On Windows, in PowerShell 7: `./install.ps1`. That runs VEGA in your coding
agent's own screen. To run it in VEGA's own screen, the one in the recording,
put the downloaded `vega` on PATH, run `vega setup` once (it needs Node 22 or
newer, and asks before it installs the adapter Claude is driven through) and
install with:

```sh
./install.sh --harness vega
```

VEGA's own program is a 0.x pre-release for Linux and Windows. macOS is not
supported in 0.1.0: the installer stops there when asked for `--harness vega`
([#49](https://github.com/Thurbeen/vega/issues/49)). To change between the two, or to
remove VEGA: `./install.sh --uninstall`, then install again. Update with
`git pull`. [docs/install.md](docs/install.md) has every step and option.

## First use

Fleet must be running: thurbox starts it, or run `fleet up`. Then talk to
VEGA:

```sh
thurbox                       # VEGA is the session vega
vega open                     # VEGA's own program; alt+q or ctrl+] leaves it running
fleet send vega "MESSAGE"     # or queue a message for it
```

Ask for what you need in plain words. VEGA answers with one line per Task:
dispatched, done, or needs you. VEGA calls you Slayer and may borrow a little
of Doom's vocabulary; names, commands and evidence stay exact.

## How it works

```text
you ──request──▶ VEGA ──fleet apply (parent labels)──▶ Fleet ──▶ worker Task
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
| [docs/agent.md](docs/agent.md) | VEGA's own program: what it does, options, limits. It is written in Rust, like Fleet and thurbox, and reuses thurbox's `term-stream` |
| [docs/how-it-works.md](docs/how-it-works.md) | Dispatch, Artifacts, labels, workspaces, and every file here |
| [docs/contributing.md](docs/contributing.md) | Tests, the demo recording, releases |

Keep personal additions in `workspace/CUSTOM.md` or
`workspace/private/INSTRUCTIONS.md`; git ignores both. Never commit
credentials, Fleet stores or personal config here.

## License

MIT, copyright 2026 Thurbeen.
