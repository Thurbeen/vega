# Contributing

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


The program in `crates/vega` has its own checks, in [agent.md](agent.md).

## The demo

`scripts/demo/record.sh` records the demo from the real program on a scratch
store: the default first run, the first Task, its question in the plan
viewer, a conversation, then VEGA closed and opened again. It needs `tmux`,
`vhs` with `ttyd`, `ffmpeg`, `fleet`, `claude` and `gh` signed in, and `vega`
(`VEGA_BIN`, or `cargo` to build it). The conversation is a real
one, so look at every frame it writes before you publish. The files go on a
GitHub release, never into git:

```sh
scripts/demo/record.sh demo-out
gh release upload TAG demo-out/vega-demo.mp4 demo-out/vega-demo.gif
```

## Releases

`.github/workflows/cd.yml` builds `vega` for Linux and Windows, packs
each binary with the licence and the harness profile, and publishes them with
checksums. A 0.x version is marked as a pre-release. The first release is
started by hand with a version; later ones follow the commit types. While the
version is 0.x, a breaking change gives the next minor (0.1.0 to 0.2.0), never
1.0.0: release 1.0.0 by hand with that version.
