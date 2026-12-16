# VEGA's own agent: prototype

![VEGA](logo.svg)

A design prototype of VEGA as its own program in place of a Claude Code session.
It is not installed by `install.sh` and changes nothing in today's VEGA. The
design it belongs to is linked from the pull request that added this folder.

What it does today:

- a first run that checks Fleet, the store, an agent, its sign-in and forge
  access, fixes a gap only after a typed `y`, and resumes where it stopped;
- a conversation with one agent: the installed `claude` over its headless
  stream (`--agent claude`), a scripted stand-in with no model
  (`--agent stand-in`), or `codex exec` (`--agent codex`, read-only sandbox);
- the workers of the Task `vega` and what needs you, read from Fleet;
- a plan viewer: a worker's Question points at the part of its plan it
  concerns; you move, select, pick, comment, ask back and send all together
  as `fleet send --answers` and `fleet send --about`;
- a browser page for the same plan (`b`), served on 127.0.0.1 only and linked
  live with the terminal;
- as the harness of a Fleet Task (`harness/vega.toml`): Fleet's messages arrive
  on VEGA's own socket, and Fleet revives it with its conversation.

## One VEGA

VEGA is the Fleet Task `vega`, and only that session receives worker messages.
The program knows which it is from `FLEET_TASK`:

| Started | What it is |
| --- | --- |
| by Fleet, as the Task | the real VEGA |
| by you, on a scratch store with the fake runtime | a stand-in for the Task, one window per home |
| by you, anywhere else, or as a second window | a reading window: no agent starts, and it says so; `ctrl+o` opens the real one in this terminal |

`vega open` opens the real VEGA from any terminal: it asks Fleet for the
session's terminal stream (`fleet attach vega --wake --json`) and shows it.
`ctrl+]` leaves, and VEGA keeps running. `vega where` prints which case
applies, in one sentence, and what to do when Fleet's service is stopped.

`scripts/fleet-task-proof.sh` proves the first row on a scratch store, a
scratch `runtime-mux` socket and a scratch home, all under `/tmp` and removed
at the end: a worker's message reaches VEGA through its inbox, two plain
terminals show the one session and what is typed in one appears in the other,
leaving them keeps it running, and after `kill -9` Fleet
brings it back with the same conversation. It needs `fleet`, `runtime-mux`,
`tmux` and `jq`.

## Try it safely

Set `VEGA_HOME` and `FLEET_CONFIG` to scratch paths to try it without
touching anything of yours. Without them it uses `~/.config/vega` and Fleet's
per-user config, and there, outside the Fleet Task, it only reads: it starts
no agent, sends no answer and never writes Fleet's config. You
need Go 1.27 or newer and a Fleet v3 binary on PATH.

```sh
cd agent
go build -o /tmp/vega-try/vega ./cmd/vega
export VEGA_HOME=/tmp/vega-try/home
export FLEET_CONFIG=/tmp/vega-try/fleet/fleet.toml
/tmp/vega-try/vega --agent stand-in
```

The first run offers to create the scratch store (Fleet's fake runtime: no
agent starts) and the Task `vega` in it, asks a few choices, then runs the
guided first Task. Press `ctrl+p` when `first-light` asks.

Add three more invented workers, one with a plan and three questions, and
come back as after a restart:

```sh
/tmp/vega-try/vega seed
/tmp/vega-try/vega --agent stand-in
```

A real conversation uses your installed, signed-in `claude`; it runs in
`$VEGA_HOME/workspace` with the tools Bash and Read in default permission
mode, so each command asks you first:

```sh
/tmp/vega-try/vega --agent claude --model haiku
```

Remove everything with `rm -rf /tmp/vega-try`.

VEGA has no theme. It draws with the terminal's own foreground and
background, its named colours, and bold, dim, reverse and underline, and it
paints no background, so it follows whatever theme the terminal or thurbox
has. The page follows the system's light or dark setting.

| Option or variable | Effect |
| --- | --- |
| `--quiet`, `VEGA_QUIET=1` | no start screen, no sound |
| `--still`, `VEGA_REDUCED_MOTION=1`, `NO_MOTION=1` | no motion |
| `NO_COLOR=1` | no colours, no images; state stays readable from the glyphs and words |
| `VEGA_NO_BROWSER=1` | `b` starts the page and prints its address without opening a browser |
| `--look quiet\|rail\|classic`, `ctrl+k` | the screen: one surface, a side column behind a thin rule when wide, or the first boxed version |
| `--logo forge\|signal\|plate`, `ctrl+l` | the mark |
| `VEGA_COLOURS=24\|256` | draw the mark in its own fixed colours; by default it uses the terminal's |
| `vega logo [NAME]` | play the marks; `vega logo svg NAME [animated]` prints one as SVG |
| `vega setup` | run the first run again |

## Tests

```sh
FLEET_BIN=/path/to/fleet go test ./...
```

The repository gate runs the same through `tests/test_agent_prototype.py`.

## Limits of the prototype

The model cannot dispatch, amend or answer workers; only the plan viewer
writes to Fleet. The first Task's worker is a stand-in that uses the real
Fleet commands. As a Fleet Task it hands each message Fleet delivers to the model as a
quoted block, one turn at a time; the proof runs with the scripted stand-in.
Codex approvals need `codex app-server`, which this prototype does not speak.
