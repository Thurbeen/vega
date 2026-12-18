# Installing VEGA

`./install.sh` (`./install.ps1` in PowerShell 7 on Windows) installs VEGA
into a Fleet v3 store as the Task `vega`.

The installer:

1. checks that `fleet` is Fleet v3, that `jq` is on PATH and that the
   thurstack skills are in `~/.agents/skills` (and in `~/.claude/skills` for
   Claude Code);
2. runs `fleet init` when there is no Fleet config yet; an existing one is kept;
3. picks the agent: `--harness NAME`, else the first one `fleet doctor` finds
   on PATH. With `--harness vega` it also adds the harness profile of
   [VEGA's own program](agent.md) beside the config, and records the coding
   agent the workers run;
4. adds `[forge.hosts]` for `github.com` and `gitlab.com` when the config has
   none and `gh` or `glab` is on PATH, so workers can declare their changes;
5. applies the Task `vega`, which works in this checkout's `workspace/`.

It installs into `--config PATH`, else `FLEET_CONFIG`, else Fleet's per-user
config. Run it again at any time: it changes only what is missing.

Fleet must be running: thurbox starts `fleet up`; with the fleet-only install, run
`fleet up` yourself. With a coding agent's own screen, Claude Code asks once whether to trust the `workspace/` folder: answer it in VEGA's
session, since Fleet never does; VEGA starts once you do.

Update with `git pull`: VEGA reads its instructions from this checkout.
Uninstall with `./install.sh --uninstall` (`./install.ps1 -Uninstall`). It
deletes the Task `vega`; its workers and this checkout stay. Fleet removes
the Task once its session is at rest, so finish or exit VEGA's agent in
thurbox; until then the installer says what Fleet waits for. To change the
agent or the checkout, uninstall, then install again.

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
