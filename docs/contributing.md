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

## Releases

`.github/workflows/cd.yml` builds `vega` for Linux and Windows, packs
each binary with the licence, the installers and the workspace, and publishes them with
checksums. It also builds `VEGA.exe` and `VEGA.apk`. The Android key is in the secrets of the
environment `android-release`, which only `main` may use and only the job that signs reads;
`scripts/ci/sign-apk.sh` refuses a key other than the one in `android/certificate.sha256`.
Without that key no release is published. Keep a copy of it outside GitHub, which never shows
a secret again: when it is lost, everyone has to uninstall the app before a newer one installs. A 0.x version is marked as a pre-release. The first release is
started by hand with a version; later ones follow the commit types. While the
version is 0.x, a breaking change gives the next minor (0.1.0 to 0.2.0), never
1.0.0: release 1.0.0 by hand with that version.
