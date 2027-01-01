# VEGA

<p align="center"><picture>
<source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">
<source media="(prefers-reduced-motion: reduce)" srcset="brand/logo-light.svg">
<source media="(prefers-color-scheme: dark)" srcset="brand/logo-animated-dark.svg">
<img src="brand/logo-animated-light.svg" alt="VEGA logo" width="264" height="96">
</picture></p>

**Hand your coding work to several AI agents, and talk to only one.**

You write what you need in plain words. VEGA gives each piece of work to an agent of
its own, follows it, and comes back when it needs you.

- **You see only what needs you**: a question, a plan to approve, a go to merge.
- **Your agents work side by side**, each in its own copy of your code.
- **Finished work waits for you** in one place, to open and look at.

**Start on Linux:** paste this in a terminal and open the address it prints.
[On Windows](#windows), download one file.

```sh
curl -fsSL https://raw.githubusercontent.com/Thurbeen/vega/main/get.sh | sh
```

<p align="center"><a href="https://github.com/Thurbeen/vega/releases/download/media/vega-tour.mp4"><picture>
<source media="(prefers-reduced-motion: reduce)" srcset="https://github.com/Thurbeen/vega/releases/download/media/vega-tour-poster.png">
<img src="https://github.com/Thurbeen/vega/releases/download/media/vega-tour.gif" alt="VEGA's window: four workers come out of the star of VEGA, one asks for two decisions on its plan, and one button sends the answers" width="800">
</picture></a></p>

<p align="center"><a href="https://github.com/Thurbeen/vega/releases/download/media/vega-tour.mp4">Watch the film</a>: 50 seconds, no sound, with a made-up request. Or <a href="docs/demo.md">read it</a>.</p>

## What you need

- Linux (64-bit x86 or ARM), or Windows with
  [WSL](https://learn.microsoft.com/windows/wsl/install). macOS is not supported yet.
- An account that can use [Claude Code](https://code.claude.com/docs/en/overview),
  Anthropic's coding agent. VEGA works through it and never reads your login.

VEGA is a pre-release (0.x): expect changes. What your agents use counts on
your own account.

## Install

### Linux

Paste the line above. VEGA shows what is missing, Claude Code included, and installs it
in your home folder after one press. Two things stay with you: system packages, and
signing in to Claude Code.

Paste the same line again to update. `vega remove` takes VEGA away, after it shows you
the list. [What the line does](docs/agent.md#install-and-update)

### Windows

1. If you do not have WSL yet, run `wsl --install` in PowerShell.
2. Download `VEGA.exe` from the [newest release](https://github.com/Thurbeen/vega/releases)
   and open it.
3. The file is not signed, so Windows warns you the first time: choose "More info", then
   "Run anyway".

VEGA then sets itself up inside WSL, as on Linux. To update it, paste the Linux line in a
WSL terminal. [More on Windows](docs/agent.md#on-windows-with-wsl)

### Android

`VEGA.apk`, in the same release, opens the VEGA that runs on your computer. You first give
VEGA an address that your phone can reach. It has no login, so keep that address on a
private network. [Set up the app](docs/android.md)

### Other ways

[docs/install.md](docs/install.md) covers VEGA in your coding agent's own screen (needs
Fleet v3), Windows without WSL, and a second VEGA.

## First use

Write what you need, as you would to a colleague:

> Let shops export their orders as CSV. And fix the login loop on phones.

VEGA starts the agents. When one needs a decision, you get a card with the choices. When
the work is done, it waits above the message field.

## How it works

```text
you ── what you need ──▶ VEGA ──▶ agents
 ▲                       │  ▲       │
 └─ only what needs you ─┘  └───────┘
             questions, plans, results
```

VEGA never does the work itself, so it stays free to talk to you. Underneath,
[Fleet](https://github.com/Thurbeen/thurbox/tree/main/docs/fleet) runs the agents and
remembers the work, so VEGA picks up where it was after a restart.

## Docs

| Page | What it covers |
| --- | --- |
| [Install](docs/install.md) | Every way to install, every option, several accounts |
| [VEGA's program](docs/agent.md) | The window, [a safe try-out](docs/agent.md#try-it-safely), settings, updates, removal, limits |
| [Android](docs/android.md) | The app, and how it reaches your computer |
| [How it works](docs/how-it-works.md) | How Fleet relays Questions, Artifacts and results, how your comment goes back (`fleet send --about`), and every file here |
| [The film in words](docs/demo.md) | Each scene, and how it is recorded |
| [Contributing](docs/contributing.md) | Tests and releases |

## License

[MIT](LICENSE), copyright 2026 Thurbeen.
