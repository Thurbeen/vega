# VEGA's own program

`vega` is VEGA as a program of its own, in place of a coding agent's screen.
It is written in Rust, like Fleet and thurbox, and reuses thurbox's
`term-stream` crate to show a session. It drives the coding agent you have
installed and signed in to; it holds no credentials.

What it does:

- a conversation with one agent: the installed `claude` over the
  [Agent Client Protocol](https://agentclientprotocol.com) (`--agent claude`,
  what the first run proposes and what the Task runs), `codex exec` (`--agent codex`, experimental) or a scripted stand-in
  with no model (`--agent stand-in`);
- the workers of its Task and what needs you, read from Fleet;
- a plan viewer (`alt+n`): a worker's Question points at the part of its plan
  it concerns; you move, pick, comment, ask back and send all together;
- a browser page for the same plan (`b`), served on 127.0.0.1 only and linked
  live with the terminal;
- a first run (`vega setup`) that checks Fleet, its store, an agent, its
  adapter, its sign-in and forge access, fixes a gap only after a yes, and resumes where it
  stopped. Enter at every step ends in a working VEGA.

A tool permission is granted only by a key you type, after a pause. A paste
never approves. `y` allows it once and `n` or `esc` denies it. When the agent
also offers a lasting yes, the card says what it covers and `a` picks it; the
agent keeps that rule, not VEGA. When the model asks you a question with choices (Claude's
`AskUserQuestion`), VEGA shows the question itself, never a permission card:
numbered options with their descriptions, `★ recommended` on the one the model
suggests and `›` on the current one. `↑↓` moves; a digit picks, or ticks when
several apply, as `space` does; `enter` answers and `esc` declines. The last
option, "Something else", takes an answer you type; `esc` there goes back to
the options. Keys typed before the question was seen do not count, and `enter`
or `esc` on a question waits for a pause, so a paste that arrives as keys
never answers. The answer goes back to the model and stays in the
conversation. What a worker or Fleet writes is shown and handed to the model
as quoted data.

Tool calls fold into one line that names the tools, such as
`▸ 3 tool calls · Bash, Read`.

Answers are drawn as Markdown: headings, lists, code blocks with their
indentation, and tables. A table too wide for the window becomes one block of
"column: value" lines for each row.

The conversation belongs to Claude and VEGA keeps no copy: when VEGA starts
again, Claude hands back every earlier message and tool call.

## Claude's own screen

```text
VEGA ──alt+r──► claude --resume, in the same pane, on the same conversation
  ▲                                   │
  └────────── you leave claude ───────┘   VEGA reads the conversation again
```

`alt+r` opens Claude's own screen for what VEGA does not do, such as its slash
commands. Leave it as usual (`/exit`, or `ctrl+c` twice) and VEGA is back, with
what you typed there. During a turn, a second `alt+r` stops the turn first.
Messages from Fleet wait and are read once you are back.

Claude's own screen runs with your own Claude settings, tools and permission
mode, on a scratch store too. VEGA's cards do not apply there.

## Claude and its adapter

```text
vega ──ACP, JSON lines──► claude-agent-acp ──► your claude, with your sign-in
```

VEGA speaks version 1 of the Agent Client Protocol to
[`claude-agent-acp`](https://github.com/agentclientprotocol/claude-agent-acp),
which runs the `claude` already on your PATH. It needs Node 22 or newer and
claude 2.1.327 or newer. `vega setup` checks all three and, after a yes, runs
`npm install` for the adapter version VEGA was tested with, into the `adapter`
folder of VEGA's home. An adapter there wins over one on PATH.

A missing or older adapter is one line in the conversation when VEGA starts:
run `vega setup`, then start VEGA again. VEGA never signs you in or out and
reads no credential: when the agent says it is not signed in, VEGA repeats it
and you sign in with `claude auth login`.

## One VEGA

VEGA is a Fleet Task, `vega` unless it was installed under another name, and
only that session receives worker messages. The program reads the name once:
`FLEET_TASK`, which Fleet gives the session, else `--task NAME`, else
`VEGA_TASK`, else `vega`. The board, `vega open`, `vega where`, `vega seed`,
the first run and the parent label on new Tasks all use it. A Task other than
`vega` keeps its home in `vega/tasks/NAME` under the config folder, unless
`VEGA_HOME` is set, so two VEGAs never share an inbox.
It knows which window it is from `FLEET_TASK`:

| Started | What it is |
| --- | --- |
| by Fleet, as the Task | the real VEGA |
| by you, on a scratch store with the fake runtime | a stand-in for the Task, one window per home |
| by you, anywhere else, or as a second window | a reading window: no agent starts, and it says so; `ctrl+o` opens the real one in this terminal |

`vega open` opens the real VEGA from any terminal: it asks Fleet for the
session's terminal stream and shows it. `alt+q` or `ctrl+]` leaves, and VEGA keeps
running. `vega where` prints which case applies, in one sentence.

## Run it as the Task

Put `vega` on PATH, from a [release](https://github.com/Thurbeen/vega/releases)
or with `cargo build --release -p vega`, run `vega setup` once for the
[adapter](#claude-and-its-adapter), then:

```sh
./install.sh --harness vega
```

The installer adds the harness profile `harnesses/vega.toml` beside the Fleet
config and applies the Task with that harness. Fleet then starts `vega`,
delivers worker messages to its inbox, and after a crash starts it again on
the same conversation. Workers still run a coding agent: `claude` when it is
installed, else the first one Fleet finds. The installer records it on the
Task as `VEGA_WORKER_HARNESS`; `--workers NAME` names another. For
several Claude accounts, see [install.md](install.md#several-claude-accounts).

VEGA gives its agent one message from Fleet per turn, oldest first. When a
turn fails, VEGA tries the same message again after 10 s, then after 20 s; a
turn you type that works tries it sooner, and a new message from Fleet waits
its turn. The third failed turn of a message sets it aside: it leaves the
queue, the conversation shows it as set aside unread, and the next message
goes after 10 s.

The way back to a coding agent's own screen:

```sh
./install.sh --uninstall
./install.sh --harness claude
```

Nothing is migrated in either direction: Tasks, labels and instructions live
in Fleet and in `workspace/`.

## Try it safely

Set `VEGA_HOME` and `FLEET_CONFIG` to scratch paths to try it without touching
anything of yours. Without them it uses the per-user `vega` folder and Fleet's
per-user config, and there, outside the Fleet Task, it only reads: it starts
no agent, sends no answer and never writes Fleet's config. The agent of a
scratch store gets three tools: `Bash`, `Read` and the one that asks you a
question.

```sh
export VEGA_HOME=/tmp/vega-try/home
export FLEET_CONFIG=/tmp/vega-try/fleet/fleet.toml
vega
```

The first run offers to create the scratch store (Fleet's fake runtime: no
agent starts) and its Task (`vega` by default) in it, asks a few choices, then runs a
guided first Task. Press `alt+n` when `first-light` asks. `vega seed` adds
three invented workers, one with a plan and three questions. Remove
everything with `rm -rf /tmp/vega-try`.

## Options

VEGA has no theme. It draws with the terminal's own foreground and
background, its named colours, and bold, dim, reverse and underline, and it
paints no background. The page follows the system's light or dark setting.

| Option or variable | Effect |
| --- | --- |
| `--agent NAME` | `claude`, `codex` or `stand-in` |
| `--task NAME`, `VEGA_TASK` | the Fleet Task this VEGA is, outside Fleet (default `vega`) |
| `--model NAME`, `VEGA_MODEL` | the model the agent is asked for |
| `--quiet`, `VEGA_QUIET=1` | no start screen, no sound |
| `--still`, `VEGA_REDUCED_MOTION=1`, `NO_MOTION=1` | no motion |
| `NO_COLOR=1` | no colours; state stays readable from the glyphs and words |
| `VEGA_NO_IMAGES=1` | no pictures in a plan |
| `VEGA_NO_BROWSER=1` | `b` starts the page and prints its address without opening a browser |
| `vega logo`, `vega logo sizes`, `vega logo svg [animated]` | the mark, in the terminal or as SVG |
| `vega setup` | the first run again |
| `vega version` | the version |
| `vega post ADDRESS TEXT` | hands one message to a running VEGA; Fleet calls it, you do not |

## Mouse

The mouse is on by default, and every click has a key.

| With the mouse | It does |
| --- | --- |
| wheel | scrolls the conversation, moves through a plan, moves through the choices of the first run |
| click on a worker that needs you | opens its plan |
| click on an answer, a question (`Q1`), a part of the plan | picks it, shows it, moves the cursor there |
| click on a key named on the screen (`s send`, `esc back`, `y allow once`, `alt+h help`) | presses that key, with the same pause before an approval or a send |
| click where you type | places the cursor |
| pointer over something a click chooses | underlines it |

To select and copy text, hold Shift and drag: the terminal then selects as
usual. Or press `alt+m`, which turns the mouse off and gives the terminal
its own selection back; `alt+m` again turns it on. The choice is kept as
`"mouse": false` in `profile.json` in VEGA's home; a second window on the
same home keeps it as it is. On the main screen and in a plan, alt+h shows this
on the screen, and so does `?` in a plan or in the list of needs; where you
type, `?` is only a question mark.

A click, the wheel, alt+h and `alt+m` cancel an approval or a send that waits,
as any key does. A card that comes while the help is open counts as seen only
once the help is closed.

Leaving, a crash and `alt+q` in `vega open` all give the terminal its normal
mouse back. A window opened with `vega open` asks its terminal for the mouse
only while the VEGA it shows does.

## Keys

VEGA runs in a session pane of thurbox, which takes its global chords, and the
pane's own page keys, before VEGA sees them. VEGA uses keys thurbox leaves to
the pane. They need a terminal that sends Alt as Escape, as Windows Terminal
does (on macOS Terminal.app, turn on "Use Option as Meta key"). For a new line,
`\` then enter works everywhere: Windows Terminal takes `alt+enter` for full
screen, and some terminals send `shift+enter` as plain enter.

| Key | Does | Moved because thurbox takes the old key for |
| --- | --- | --- |
| `alt+n` | opens the plan of the worker that needs you | the command palette |
| `alt+m` | turns the mouse off and on | the shell pane |
| `alt+h` | shows the help | its help |
| `alt+PageUp`, `alt+PageDown` | scroll the conversation | its own scrollback |
| `alt+r` | opens Claude's own screen on this conversation | new |
| `alt+q` | leaves `vega open`; `ctrl+]` does too, but not inside thurbox, which sends it as plain text | the performance HUD |
| `shift+enter`, `alt+enter`, `\` then enter | new line | the next session |
| `ctrl+o` | opens the real VEGA from a reading window | kept |
| `ctrl+a`, `ctrl+e`, `ctrl+u`, `ctrl+w` | edit the line | kept |
| `ctrl+←`, `ctrl+→`, `alt+b`, `alt+f`, `alt+d`, `alt+backspace`, `ctrl+delete` | move and delete by word | new |
| `↑`, `↓` | the messages you sent, from the first or last line | new |
| `esc` | stops the running turn | new |
| `ctrl+c` | clears the text you typed, else leaves | kept |

`ctrl+backspace` deletes a word too, in a terminal that reports it as a key of its
own: others send the code of a key thurbox takes.

Thurbox lists `ctrl+o` and `ctrl+e` as global too, but marks them `passthrough`:
while a live session has the focus, it hands them over. `ctrl+c` is its copy
chord only when `copy_on_select` is off and text is selected.

Thurbox's chords are rebindable (its help screen, or `bindings` in its
`ui.json`), and a pane you install can add some. List the ones in force:

```sh
thurbox-cli ui actions --json | jq -r '.actions[]
  | . as $action | .chords[]
  | "\(.)\t\($action.name)\t\($action.scope)"' | sort -u
```

A key of the table above collides when that list shows it with scope `global`,
or on a `terminal.` action (the session pane's own), except the three just named.
So does a chord with ctrl or alt on `sessions.next` or `sessions.previous`:
thurbox prints one scope per action, `plugin` for these two, but takes those
chords everywhere. Other `plugin` chords count only in their own pane.

The test `crates/vega/tests/keys.rs` fails when VEGA answers, shows or
documents a key in `crates/vega/tests/thurbox_keys.txt`: what thurbox 3.45.11
takes from a session, so neither its `passthrough` chords nor `ctrl+c`. Update
that file when thurbox changes.

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
FLEET_BIN=/path/to/fleet cargo nextest run --workspace
cargo deny check
```

`scripts/fleet-task-proof.sh` proves the program as the Task end to end, on a
scratch store, a scratch `runtime-mux` socket and a scratch home that it
removes at the end: a worker's message reaches VEGA through its inbox, two
plain terminals show the one session, leaving them keeps it running, and
after `kill -9` Fleet brings it back with the same conversation. It needs
`fleet`, `runtime-mux`, `tmux` and `jq` on Linux, and `cargo` unless
`VEGA_BIN` names a built `vega`. `VEGA_PROOF_AGENT=claude` runs it with the
real agent, and `VEGA_ADAPTER` names an `adapter` folder `vega setup` filled.

## Limits

- macOS is not supported yet: releases are for Linux and Windows, and the
  installers refuse `vega` as the harness there. Its checks run apart, by hand
  or weekly, in `.github/workflows/macos.yml`.
- A process killed with `kill -9` cannot give the mouse back: `reset` does.
- Codex is experimental: its turns run in a read-only sandbox and it cannot
  ask for a permission. After a restart VEGA does not show its earlier messages,
  though codex still knows them, and `alt+r` is for Claude only.
- The notes VEGA writes itself, such as "You allowed Bash once", are not in
  Claude's record: they are gone after a restart or a trip with `alt+r`.
- A home from version 0.1.2 or older may still hold `transcript.json`, the last
  80 lines of a conversation. VEGA no longer reads it; delete it if you wish.
- Claude keeps the conversation: when it deletes an old one, VEGA starts a new one
  and says so.
- The first Task's worker is a stand-in that uses the real Fleet commands.
- When `vega post` fails, Fleet types the message into the session instead;
  it then arrives as typed text.
