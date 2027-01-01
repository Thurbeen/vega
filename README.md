# VEGA

<p align="center"><picture>
<source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">
<source media="(prefers-reduced-motion: reduce)" srcset="brand/logo-light.svg">
<source media="(prefers-color-scheme: dark)" srcset="brand/logo-animated-dark.svg">
<img src="brand/logo-animated-light.svg" alt="VEGA logo" width="264" height="96">
</picture></p>

**Several AI agents work on your code. You talk only to VEGA.**

Write what you need in plain words, in a page in your browser or a window. VEGA gives each
piece of work to its own coding agent, such as Claude Code, and follows it to the end.

- **You see only what needs you**: a question, a plan to approve, a change to merge.
- **Your agents work side by side**, each in its own copy of your repository.
- **Finished work is in one place**: open the page, picture or pull request an agent made.

**Start on Linux:** paste this in a terminal, then open the address it prints in your
browser. On Windows, [download one file](#windows). First see [what you need](#what-you-need).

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
  Anthropic's coding agent. VEGA runs the one on your computer and never reads your login.

The agents use up the limits of that account, or its credit, and several at once use them
faster. VEGA is a pre-release (0.x), so it can still change.

## Install

### Linux

Paste the line above. The page lists what is missing, Claude Code included. Press "Set up"
and VEGA installs it in your home folder. You do two things yourself: install system
packages, and sign in to Claude Code.

Paste the same line again to update. `vega remove` takes VEGA away, after it shows you
the list. You can read [what the line does](docs/agent.md#install-and-update) first.

### Windows

1. If you do not have WSL yet, run `wsl --install` in PowerShell.
2. Download `VEGA.exe` from the [newest release](https://github.com/Thurbeen/vega/releases)
   and open it.
3. The file is not signed, so Windows warns you the first time: choose "More info", then
   "Run anyway".

VEGA then sets itself up inside WSL, as on Linux. To update it, paste the Linux line in a
WSL terminal. The details are in [On Windows, with WSL](docs/agent.md#on-windows-with-wsl).

### Android

`VEGA.apk`, in the same release, opens the VEGA that runs on your computer. You first give
VEGA an address that your phone can reach. **Keep that address on a private network**: there
is no login, and whoever reaches it can steer your agents. [Set up the app](docs/android.md).

### Other ways

To run VEGA inside a coding agent you already use, or on Windows without WSL, see
[docs/install.md](docs/install.md).

## First use

Name your repository and say what you need:

> In github.com/acme/shop, let shops export their orders as CSV. And fix the login loop
> on phones.

VEGA starts the agents, each on a branch of its own. When one needs a decision, you get a
card with the choices. When the work is done, it waits above the message field. VEGA tells
its agents to ask before they merge, unless you say otherwise. An agent that runs Claude
Code follows your own Claude Code permission settings.

## How it works

```text
             you
 what you  │     ▲  only what
 need      ▼     │  needs you
            VEGA
 one piece │     ▲  questions,
 each      ▼     │  results
           agents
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
| [How it works](docs/how-it-works.md) | For the curious: how Fleet relays Questions and Artifacts, how a comment goes back (`fleet send --about`), every file here |
| [The film in words](docs/demo.md) | Each scene, and how it is recorded |
| [Contributing](docs/contributing.md) | Tests and releases |

## License

[MIT](LICENSE), copyright 2026 Thurbeen.
