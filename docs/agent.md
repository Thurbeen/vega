# VEGA's own program

`vega` runs VEGA as a program of its own, in place of a coding agent's screen.
`vega serve` holds the conversation, reads Fleet and answers a window over
HTTP on this machine: [the desktop window](#the-window) or any browser. The
terminal screen of earlier releases is gone. It is written in Rust, like Fleet and thurbox. It drives the coding agent you have
installed and signed in to, and holds no credentials.

```text
Fleet ──brief (typed)──────────────▶┌────────────┐◀──ACP──▶ your claude
      ──messages (inbox)───────────▶│ vega serve │
      ──fleet watch (Tasks)────────▶└─────┬──────┘
                                          │ 127.0.0.1, a random port and path
              state, events, plan, act ◀──┴──▶ pages of your workers, a port each while open
```

What it does:

- one conversation with one agent: the installed `claude` over the
  [Agent Client Protocol](https://agentclientprotocol.com) (`--agent claude`,
  the default), `codex exec` (`--agent codex`, experimental) or a scripted
  stand-in with no model (`--agent stand-in`). What you write during a turn
  waits, in order;
- the workers of its Task, their open Questions and their Artifacts, read from
  Fleet with `fleet watch`;
- the answers to a Question: you pick one option or write your own words for
  each decision, and they go to Fleet together, one `id: answer` line each;
- the plans and pages your workers declare, served from a copy
  ([below](#plans-and-pages-of-workers)).

A tool permission is granted only by a request to the window's own address.
When the agent also offers a lasting yes, the agent keeps that rule, not VEGA.
What a worker or Fleet writes is handed to the window and to the model as
quoted data.

The conversation belongs to Claude and VEGA keeps no copy: when VEGA starts
again, Fleet names the conversation and Claude hands back every earlier
message and tool call.

## The window

`vega-window` is the desktop window, for Linux so far. Build it from a checkout:

```sh
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev   # Debian 13, Ubuntu 24.04
./window/build.sh            # names what is missing before it builds
./window/target/release/vega-window   # the Task vega; --task NAME for another
```

On Arch the packages are `gcc`, `pkgconf` and `webkit2gtk-4.1`. Rust comes from
[rustup](https://rustup.rs). A link to a site opens with `xdg-open`, from the
package `xdg-utils`.

It holds no logic and keeps nothing: it opens the page `vega serve` serves,
wakes the Task through Fleet when it is paused, and follows VEGA to its new
address after a restart.

```text
quiet      your conversation, the number of workers, one box to write in
a question the card sits above the box; you answer it there
a plan     it fills the window, each decision at its place in the text;
           the top line says what is left, and one button sends all answers
```

- The question that holds up the most workers comes first: the worker that
  asked, plus its own workers that have not ended. After that, the one that
  reached VEGA first; Fleet's declarations carry no time. While
  your pointer or your typing is on a card, it stays, and what arrives is a line
  below it.
  Fleet has no link that says one Task waits for another.
- Plans and decisions are read as [decisions.md](decisions.md) describes, so any
  worker, and any tool, can write them.
- The brief Fleet starts VEGA with goes to the agent and is not shown as a
  message of yours. After a lost session Fleet repeats it in a note of its own,
  which the window folds into one line.
- `/` lists the commands the agent offers. `/raw` opens
  [Claude's own screen](#claudes-own-screen). A reason after it, as in
  `/raw to paste a picture`, is kept in Fleet as a Comment on VEGA's Task.
- Text you have not sent is lost when VEGA restarts. Answers you gave to a plan
  and have not sent are kept in `drafts` in VEGA's home until Fleet has them, or
  until the question changes.

### In WSL

The build steps are tested on a clean Debian 13 and a clean Ubuntu 24.04, in
containers. The window itself is not tested in WSL yet. What it needs there:

- WSLg, the part of WSL 2 that shows Linux windows: `echo $DISPLAY` prints a value.
- Fleet, its runtime and your coding agent installed and signed in inside WSL,
  not in Windows. The window reads VEGA's address from its home there.
- For a link to open in the browser of Windows: `xdg-utils` on Debian 13,
  `xdg-utils` and `wslu` on Ubuntu 24.04.
- If the window stays blank, start it with `WEBKIT_DISABLE_DMABUF_RENDERER=1`:
  WebKitGTK then draws without sharing memory with the graphics card.

## The window's address

`vega serve` writes its address to `window-url` in VEGA's home, readable by you
alone, and removes it when it ends. The path holds a random token; without it
every address is a 404. A request must name this machine as its host, and an
action must also come from the same origin.

| Address | It gives |
| --- | --- |
| `GET state` | the conversation, the requests of the agent, the open Questions and the Artifacts |
| `GET events` | the same as server-sent events, on each change |
| `GET /` | the window's page, which takes scripts and styles only from here |
| `GET plan/KEY` | the whole plan of one open Question |
| `GET document/TASK/ARTIFACT` | the text of a declared Markdown file |
| `GET page/TASK/ARTIFACT/REVISION` | the address of a page, as a server-sent event; the page has it until this request ends. `page-once`, `page-for-task` and `page-never` in place of `page` answer what it asks to reach |
| `POST act` | one action, as JSON: `say`, `stop`, `start`, `raw`, `decide`, `answer`, `pick`, `own`, `send`, `aside` |

Closing a window stops nothing.

## Plans and pages of workers

A worker declares an Artifact whose `source.path` names a Markdown file, an
HTML file or a folder with an `index.html`, inside its workspace. VEGA copies
the current revision to `pages/` in its home and serves it, so the page stays as
it was declared when the worker changes or removes the file.

```text
pages/<task>.<uid>/<artifact>/r<revision>/
```

- The store holds only copies of what a declaration names. Delete it when you
  like: at its next start or the next change in Fleet, VEGA makes the copy of the
  current revision again while the worker's file is there. Older revisions do not
  come back.
- VEGA copies a file once nothing has written to it for two seconds. A file that
  is not there yet when it is declared is looked for again until the worker ends.
- `vega pages prune` removes the pages of Tasks that Fleet no longer knows,
  neither live nor archived.
- A Markdown file brings the pictures beside it. A folder brings its files,
  without hidden files and links: at most 5,000 files, 256 MB each, 1 GB in all. A file that
  did not change between two revisions is stored once.
- A page has an address of its own, `http://<random>.localhost:<port>/`, from
  the moment you open it until you close it. There it does what a page does in a
  browser: video and sound, 3D, WebAssembly, workers, storage, forms, its own
  files and routes. An address it does not have gives its `index.html` when it is
  opened, and a 404 when a script asks for it. What it stored goes with its
  address: the next opening starts empty.
- A file on its own opens too: video, sound, pictures and PDF in the viewer of
  the web view, a `.glb` model in a viewer that comes with VEGA (three.js).
- A page reaches only its own folder: not the network, not another page, not the
  window, not VEGA's address. It cannot open a window or a dialog (`alert`,
  `confirm`, `print`), or leave its frame.
  After a page was full screen the window ignores clicks and keys until you pause
  for a second, and the pointer says wait, so a page cannot leave full screen under
  your double-click. The window is in plain sight for that second; a click after it
  counts. A list that a page opens (`<select>`, or suggestions under a field) can
  lie over a button of the window: do not double-click in one.
- A page that needs a host asks for it in `vega.json`, beside its `index.html`:
  `{"reach": ["api.example.com"]}`, public names only, at most eight. Above the
  page the window shows one line, "This page asks to reach …", with `Once`,
  `For this Task` and `No`. `For this Task` holds for the later revisions and the
  other pages of that Task, for the hosts named then; it is kept beside the
  Task's pages. `Stop` under the page ends it, in your browser too: a page that
  had the permission is closed there. An allowed host gets what the
  page sends it, and may send it scripts.
- `Open in your browser` opens the same address, under the same rules, in the
  browser of this machine. It stays until you close both. Answers are given in the
  window alone.
- What the rules cannot stop depends on the browser. CSP does not cover WebRTC, or
  the look-up of a host name and the empty connection that may follow it. Chrome
  and Edge from version 152 stop them by the header `Connection-Allowlist`.
  `vega-window` on Linux turns WebRTC off; a look-up can still carry a few words
  out there. A browser that can stop neither, such as Firefox, shows a page only
  after you press a button that says so.
- Chromium shows no PDF inside a sandboxed page. A PDF opens in `vega-window` on
  Linux and not in Chrome. On Windows, where the web view is Chromium too, it most
  likely does not either; that is not measured.
- On Linux the web view has no WebGPU, and video needs the codecs of GStreamer:
  `gstreamer1.0-libav` and `gstreamer1.0-plugins-good` on Debian and Ubuntu.
- A worker on another host has no file here: VEGA says so and links the views
  the Artifact names.

### Libraries come with the page

A page that loads three.js, a font or a stylesheet from a CDN shows without it,
since the network is closed. Its worker packs it before it declares it:

```sh
vega page pack FOLDER
```

It fetches, with `curl` and over HTTPS only, what the page names in `src`,
stylesheet links, `url()`, `import` and an import map, and what those files name
in turn, into `FOLDER/packed/`. Then it writes the new addresses into the page.
A file with an `integrity` attribute must match it. When a file
that the page itself names does not come, the page stays as it was; the command
names what a library mentions and that did not come. An address that a script
puts together itself is not seen: the command names the hosts that scripts still
mention. Pack again after you name something new.

## Claude's own screen

The action `raw` gives the terminal of `vega serve` to
`claude --resume` on the same conversation, for what VEGA does not do. Leave it
as usual (`/exit`, or `ctrl+c` twice) and VEGA has the conversation back, with
what you typed there. Messages from Fleet wait and are read once you are back.
It opens only between turns.

Claude's own screen runs with your own Claude settings, tools and permission
mode, on a scratch store too.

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
`VEGA_TASK`, else `vega`. `vega where`, `vega seed` and `vega setup` use it too.
A Task other than `vega` keeps its home in `vega/tasks/NAME` under the config
folder, unless `VEGA_HOME` is set, so two VEGAs never share an inbox.

| `vega serve` started | What happens |
| --- | --- |
| by Fleet, as the Task | the real VEGA |
| by you, on a scratch store with the fake runtime | a stand-in for the Task |
| by you, anywhere else | it is refused, and says why |
| while another one runs on the same home | it is refused, and says so |

`vega where` prints which case applies, in one sentence.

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
the same conversation. The Task has `keepAlive`, so Fleet never pauses it for
idleness: a window can always reach it. Workers still run a coding agent: `claude` when it is
installed, else the first one Fleet finds. The installer records it on the
Task as `VEGA_WORKER_HARNESS`; `--workers NAME` names another. For
several Claude accounts, see [install.md](install.md#several-claude-accounts).

VEGA gives its agent one message from Fleet per turn, oldest first. When a
turn fails, VEGA tries the same message again after 10 s, then after 20 s; a
turn you type that works tries it sooner, and a new message from Fleet waits
its turn. The third failed turn of a message sets it aside: it leaves the
queue, the conversation shows it as set aside unread, and the next message
goes after 10 s.

Fleet always types a brief, and a command such as `/compact`, into the
terminal. `vega serve` reads its terminal for that: a line typed there is a
message like any other, and `ctrl+c` ends VEGA.

Coming from a release with the terminal screen, take the new
`crates/vega/harness/vega.toml` first, since the program is now started with
`vega serve`: uninstall, copy the file over the one beside your Fleet config,
and install again. Fleet holds your Tasks; nothing else needs moving.

The way back to a coding agent's own screen:

```sh
./install.sh --uninstall
./install.sh --harness claude
```

Nothing is migrated in either direction: Tasks, labels and instructions live
in Fleet and in `workspace/`.

## Try it safely

Set `VEGA_HOME` and `FLEET_CONFIG` to scratch paths to try it without touching
anything of yours. The agent of a scratch store gets three tools: `Bash`,
`Read` and the one that asks you a question.

```sh
export VEGA_HOME=/tmp/vega-try/home
export FLEET_CONFIG=/tmp/vega-try/fleet/fleet.toml
vega setup      # lists what is missing, and fixes a gap only after a yes
vega seed       # adds three invented workers, one with a plan
vega serve
```

`vega setup` offers to write the scratch store (Fleet's fake runtime: no agent
starts) and its Task. Remove everything with `rm -rf /tmp/vega-try`.

## Options

| Command, option or variable | Effect |
| --- | --- |
| `vega serve` | runs VEGA |
| `vega setup` | checks Fleet, its store, an agent, its adapter, its sign-in and forge access; it fixes a gap only after a yes, and nothing when no terminal can answer |
| `vega where` | what `vega serve` would be here |
| `vega pages prune` | removes the pages of Tasks Fleet no longer knows |
| `vega version` | the version |
| `vega post ADDRESS TEXT` | hands one message to a running VEGA; Fleet calls it, you do not |
| `--agent NAME` | `claude` (the default), `codex` or `stand-in` |
| `--task NAME`, `VEGA_TASK` | the Fleet Task this VEGA is, outside Fleet (default `vega`) |
| `--model NAME`, `VEGA_MODEL` | the model the agent is asked for |
| `--resume ID` | the conversation to take up again; Fleet passes it |

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
FLEET_BIN=/path/to/fleet cargo nextest run --workspace
cargo deny check
```

The window's page is TypeScript in `crates/vega/page`. Its bundle is committed,
so `cargo build` needs no Node; CI refuses a bundle that is not fresh. The
page's tests drive it in Chromium: `CHROME_BIN` names one that is not
`/usr/bin/chromium`. The desktop shell is a workspace of its own, tested on a
virtual screen, where `ffmpeg` makes the video and the sound they play:

```sh
(cd crates/vega/page && pnpm install && pnpm check && pnpm build && pnpm test)
(cd window && cargo clippy --all-targets -- -D warnings && xvfb-run -a cargo test)
```

`scripts/fleet-task-proof.sh` proves the program as the Task end to end, on a
scratch store, a scratch `runtime-mux` socket and a scratch home that it
removes at the end: a worker's message reaches VEGA through its inbox and its
window, closing a window leaves VEGA running, Fleet does not pause it, and after
`kill -9` Fleet brings it back with the same conversation. It needs `fleet`,
`runtime-mux`, `tmux`, `curl` and `jq` on Linux, and `cargo` unless
`VEGA_BIN` names a built `vega`. `VEGA_PROOF_AGENT=claude` runs it with the
real agent, and `VEGA_ADAPTER` names an `adapter` folder `vega setup` filled.

## Limits

- macOS is not supported yet: releases are for Linux and Windows, and the
  installers refuse `vega` as the harness there. Its checks run apart, by hand
  or weekly, in `.github/workflows/macos.yml`.
- Codex is experimental: its turns run in a read-only sandbox and it cannot
  ask for a permission. After a restart VEGA does not show its earlier messages,
  though codex still knows them, and `raw` is for Claude only.
- The notes VEGA writes itself, such as "You allowed Bash once", are not in
  Claude's record: they are gone after a restart or a visit to Claude's own screen.
- A home from an older release may still hold `transcript.json`, `state.json` and
  `profile.json`. VEGA no longer reads them; delete them if you wish.
- Claude keeps the conversation: when it deletes an old one, VEGA starts a new one
  and says so.
- When `vega post` fails, Fleet types the message into the session instead;
  it then arrives as typed text.
