# VEGA

<p align="center"><picture>
<source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">
<source media="(prefers-reduced-motion: reduce)" srcset="brand/logo-light.svg">
<source media="(prefers-color-scheme: dark)" srcset="brand/logo-animated-dark.svg">
<img src="brand/logo-animated-light.svg" alt="VEGA logo" width="264" height="96">
</picture></p>

**Several AI agents work on your code. You talk only to VEGA.**

Write what you need in plain words. VEGA gives each piece of work to its own coding agent,
such as Claude Code, and follows it to the end.

- **You see only what needs you**: a question, a plan to approve, a change to merge.
- **Your agents work side by side**, each in its own copy of your repository.
- **Results come to one place**: a pull request, a report, a page to try.

**Start on Linux:** paste this in a terminal, then open the address it prints in your
browser. On Windows, [download one file](#windows).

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
- An account that can use [Claude Code](https://code.claude.com/docs/en/overview).
  Your agents use up its limits or credit. VEGA never reads your login.

VEGA is a pre-release (0.x), so it can still change.

## Install

### Linux

Paste [the line above](docs/agent.md#install-and-update). The page that opens lists the
missing tools, and "Set up" installs them in your home folder. System packages and the
sign-in to Claude Code are left to you. For pull requests on GitHub, also run
`gh auth login` once.

The same line updates VEGA. `vega remove` takes it away.

### Windows

1. Without WSL, first run `wsl --install` in PowerShell.
2. Download `VEGA.exe` from the [newest release](https://github.com/Thurbeen/vega/releases)
   and open it. It is not signed, so Windows warns you: choose "More info", then "Run
   anyway".

It sets VEGA up [inside WSL](docs/agent.md#on-windows-with-wsl), as on Linux. To update,
paste the Linux line in a WSL terminal.

### Android

`VEGA.apk`, in the same release, opens the VEGA on your computer. [Set it up](docs/android.md)
on a private network only: there is no login, and whoever reaches VEGA can steer your agents.

## First use

Name your repository and say what you need:

> In github.com/acme/shop, let shops export their orders as CSV. And fix the login loop
> on phones.

When an agent needs a decision, you get a card with the choices. VEGA tells its agents not
to merge without your yes. An agent on Claude Code
otherwise follows your own permission settings there.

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

VEGA only hands out the work, so it stays free to talk to you.
[Fleet](https://github.com/Thurbeen/thurbox/tree/main/docs/fleet), which "Set up" installs,
runs the agents and remembers the work across restarts.

## Docs

- [Install](docs/install.md): also inside a coding agent you already use, or without WSL
- [VEGA's program](docs/agent.md): the window, [a safe try-out](docs/agent.md#try-it-safely), settings, limits
- [How it works](docs/how-it-works.md): how Fleet relays Questions and Artifacts, and how
  your comments reach an agent (`fleet send --about`)
- [Contributing](docs/contributing.md)

## License

[MIT](LICENSE), copyright 2026 Thurbeen.
