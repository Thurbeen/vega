# Installing VEGA

| You want | Do this |
| --- | --- |
| VEGA in its own window, on Linux or in WSL | paste [the line](agent.md#install-and-update) |
| VEGA in its own window, on Windows | open [`VEGA.exe`](agent.md#on-windows-with-wsl) |
| VEGA on an Android phone | [the app](android.md), for a VEGA that runs on your computer |
| VEGA in your coding agent's own screen | [the installer of a checkout](#in-your-coding-agents-own-screen) |
| VEGA's own program on Windows without WSL | [the same installer](#on-windows-without-wsl) |

VEGA's own program is a 0.x pre-release for Linux and Windows. macOS is not supported
yet: the installer stops there when asked for `--harness vega`.

## In your coding agent's own screen

You need [Fleet v3](https://github.com/Thurbeen/thurbox/tree/main/docs/fleet) (with thurbox, or the fleet-only install), `jq` and a coding agent on
PATH that you have logged in to:

```sh
git clone https://github.com/Thurbeen/vega
cd vega
./install.sh
```

On Windows, in PowerShell 7: `./install.ps1`. Then talk to VEGA from a terminal:

```sh
thurbox                       # VEGA is the session vega
fleet send vega "MESSAGE"     # or queue a message for it
```

Both also work for a VEGA in its own window.

## On Windows without WSL

For [VEGA's own program](agent.md), put `vega` on PATH and run `vega setup` once. It
needs Node 22 or newer, and asks before it installs the adapter Claude is driven through.
Then, in the checkout:

```powershell
./install.ps1 -Harness vega
```

To change between VEGA's own program and a coding agent's own screen, uninstall, then
install again.

## What the installer does

`./install.sh` (`./install.ps1` in PowerShell 7 on Windows) installs VEGA
into a Fleet v3 store as the Task `vega`, or under the name `--name NAME`
(`-Name NAME`) gives.

The installer:

1. checks that `fleet` is Fleet v3 and that `jq` is on PATH;
2. runs `fleet init` when there is no Fleet config yet; an existing one is kept;
3. picks the agent: `--harness NAME`, else the first one `fleet doctor` finds
   on PATH; `--workers NAME` names another for the workers. With
   `--harness vega` it also adds the harness profile of
   [VEGA's own program](agent.md) beside the config, and records the coding
   agent the workers run;
4. adds `[forge.hosts]` for `github.com` and `gitlab.com` when the config has
   none and `gh` or `glab` is on PATH, so workers can declare their changes;
5. picks [what makes the plans](#what-makes-the-plans) of the workers;
6. applies the Task, which works in this checkout's `workspace/`. With a profile
   that runs `vega` it also sets `keepAlive`, so Fleet does not pause VEGA for
   idleness.

It installs into `--config PATH`, else `FLEET_CONFIG`, else Fleet's per-user
config. Run it again at any time: it changes only what is missing.

Fleet must be running: thurbox starts `fleet up`, and so does `vega start` for
VEGA's own program; otherwise, with the fleet-only install, run `fleet up` yourself. With a coding agent's own screen, Claude Code asks once whether to trust the `workspace/` folder: answer it in VEGA's
session, since Fleet never does; VEGA starts once you do.

For a VEGA from the pasted line, see [Remove VEGA](agent.md#remove-vega).
Update a checkout with `git pull`: VEGA reads its instructions from this checkout.
Uninstall with `./install.sh --uninstall` (`./install.ps1 -Uninstall`), with
the same `--name` it was installed under. It deletes the Task; its workers
and this checkout stay. Fleet removes the Task once its session is at rest,
so finish or exit VEGA's agent in thurbox; until then the installer says what
Fleet waits for. To change the agent, the workers' harness or the checkout,
uninstall, then install again.

## What makes the plans

```text
the workers have thurstack's skills ──▶ thurstack
they do not                         ──▶ none: the agent plans as it does,
                                        and the installer proposes a skill
                                        whose name says plan or spec
```

The installer says its choice in one line, and never sets a proposal by itself.
Name another with `--plans`, at any run:

| `--plans` | The plan is made by |
| --- | --- |
| `thurstack` | [thurstack](https://github.com/Thurbeen/thurstack)'s playbooks |
| `skill:NAME` | a skill or command of your agent |
| `files:GLOB` | the worker, as a file like the ones in your repository, such as `files:specs/*.md` |
| `plan-mode` | [Claude Code's plan mode](agent.md#claude-codes-plan-mode), or a worker that plans as in it |
| `none` | the worker, as it usually does |

Whatever makes it, a plain Markdown plan is one card in VEGA's window. Except
with thurstack, the worker then waits for your answer. A small change gets no plan.
`vega set plans.with` changes the choice later, also for one repository.

To add thurstack, run this, tell your agent `Set up thurstack.`, then run
`./install.sh --plans thurstack`:

```sh
npx skills add Thurbeen/thurstack --global --skill '*' --agent universal claude-code --yes
```

## A second VEGA

`--name` installs another VEGA beside the first, on the same store:

```sh
./install.sh --harness vega --name vega-next
```

Each VEGA follows only the workers it started: they carry its name in their
`gateway.fleet.dev/parent` label, and the guidance reads that name from
`FLEET_TASK`, which Fleet gives every session. The installer labels each
VEGA `vega.fleet.dev/by` with its own name, so no VEGA lists another as a
worker; run it again once on a VEGA installed before that label existed. Talk to it with
`fleet send vega-next "MESSAGE"`.

## Several Claude accounts

Claude Code keeps an account, and its skills, in the folder `CLAUDE_CONFIG_DIR`
names. A Fleet harness profile can set it, and VEGA hands it on to the adapter
and to Claude's own screen.

1. Copy `crates/vega/harness/vega.toml` to `harnesses/vega-second.toml` beside
   the Fleet config. Change `name`, and add `env` under the `[launch]` it has:

   ```toml
   name = "vega-second"

   [launch]
   env = { CLAUDE_CONFIG_DIR = "/home/you/.claude-second" }
   args = ["serve"]
   ```

2. Have a profile for the workers, here `claude-second`, that runs `claude` with
   the same folder. The installer and VEGA look for thurstack's skills in that
   folder, so put them there when these workers run thurstack.
3. Set up and install a second VEGA. When setup offers to create its Task, answer
   no: the installer creates it with your profile.

   ```sh
   CLAUDE_CONFIG_DIR=~/.claude-second vega --task vega-next setup
   ./install.sh --harness vega-second --workers claude-second --name vega-next
   ```
4. Open its [window](agent.md#the-window): `./window/target/release/vega-window --task vega-next`.

Without `--name` it replaces nothing: uninstall the VEGA you have first. Once you
have profiles of your own, always give both `--harness` and `--workers`: the
installer may pick one of them, and cannot tell that a renamed profile runs VEGA.

## Checking a download of VEGA's program

Each [release](https://github.com/Thurbeen/vega/releases) of VEGA's own
program has a checksum file named like its archives. Download it beside the
archive and check:

```sh
v=v0.2.0
curl -fsSLO "https://github.com/Thurbeen/vega/releases/download/$v/vega-$v-sha256sums.txt"
sha256sum -c --ignore-missing "vega-$v-sha256sums.txt"
```

It prints `vega-v0.2.0-<target>.tar.gz: OK` (or `.zip`) for the archive you
have. In PowerShell, compare `(Get-FileHash vega-v0.2.0-x86_64-pc-windows-msvc.zip).Hash`
with that archive's line in the file. v0.1.0 names the file
`vega-0.1.0-sha256sums.txt`, without the `v`.
