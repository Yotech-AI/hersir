<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/brand/logo-horizontal-on-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="design/brand/logo-horizontal-on-light.svg">
    <img alt="Hersir" src="design/brand/logo-horizontal-on-light.svg" width="320">
  </picture>
</p>

<div align="center">

**Your coding agents need a chief, not a babysitter.**

Talk to one Chief instead of juggling a dozen agent chats. Tell it what you need, for any client or codebase: it turns that into cards on your board, starts the agents, answers their questions and puts only tested work in your review.
Free and open source, on Claude Code, Codex CLI or Gemini CLI. Made for freelancers and software companies with several clients and projects.

[Website](https://hersir.dev) · [Install](#install) · [Docs](#documentation) · [Releases](https://github.com/Yotech-AI/hersir/releases) · [Licence](LICENSE)

</div>

## What it is

Hersir is an Agentic Development Application (ADA). You write the cards; agents build them side by side, each card in
its own git worktree and branch; a QA agent tests each card before Hersir opens its pull request; and you review and
merge. Everything runs on your own computer, with your own git repositories, logins and coding CLIs.

Hersir was called GizAi until version 0.14.
From 0.17.0 its programs and command are `hersir` too. An install from before 0.17.0 keeps its folders when it updates,
and `gizai` still starts it.

## Made for work with several clients

- **Clients, projects and cards in one app.** Clients with their contacts, projects with their own repository and docs,
  and every card on one board.
- **Memory kept apart per client.** Agents keep notes as they work, and a note about one client or project never
  reaches a run for another.
- **Several accounts per CLI.** Add a second Claude Code or Codex CLI account, see the usage limits of each, and move
  an agent or a chat to another account.

## The team

A new install starts with five agents. Each runs on the CLI you pick, with its own model, instructions and tools:

- **Chief:** you chat with it (its chat runs on Claude Code). It turns requests into cards, starts agents and
  answers their questions before they reach you.
- **Backend and Frontend Agents** build the cards in To do.
- **QA Agent** tests the cards and adds missing tests. When it passes a card, Hersir opens the pull request.
- **DevOps Agent** releases what you merged, when you ask.

Add a **Design Agent** for a Design column, or agents with roles and instructions of your own, like an **R&D Agent**
that researches a feature before it's built.

## Features

- **The board decides who works.** Each column holds the agents that work its cards, so cards move from builder to tester to you by themselves. [Read more](docs/features/board.md)
- **A Chief you talk to.** Ask the Chief in chat to plan work, make cards or start agents, and Approve with one click (or Approve all) the steps that wait for your OK. Or type `hersir` in any terminal, also in tmux, Zellij or Herdr: the Chief in one pane, with the board, cards, runs and the Inbox beside it, live with the window ([Hersir in the terminal](docs/features/terminal-app.md)). [Read more](docs/features/chief.md)
- **Bring your own CLI.** Each agent runs on the coding CLI you pick, like Claude Code, Codex CLI or Gemini CLI, on your own machine with your own logins and accounts. [Read more](docs/features/cli.md)
- **Tested before you see it.** A QA agent tests a card before it reaches your Review, and Hersir opens its pull request on GitHub or Bitbucket. [Read more](docs/features/testing.md)
- **The Editor and Terminal, built in.** Open a project or a card's worktree, see its git status and edit it, with your own shell in a panel under the code or on its own page. [Read more](docs/features/editor-and-terminal.md)
- **Memory.** The Chief, the agents and you keep notes for later, and each run gets the notes for its card. [Read more](docs/features/memory.md)
- **Tools per agent.** Give each agent only the commands, folders, MCP servers, web access and hidden browser it needs. [Read more](docs/features/tools.md)
- **The Inbox.** Questions, approvals, commands to run and cards to review wait for you in one list. [Read more](docs/features/inbox.md)

## Install

On Linux and macOS:

```sh
curl -fsSL https://hersir.dev/install.sh | sh
```

On Windows 11, in PowerShell:

```powershell
irm https://hersir.dev/install.ps1 | iex
```

It checks the latest release's signature against Hersir's own release keys, then installs its ready-made build for your system in about a minute, for you alone, without sudo or administrator rights. Where there is no ready-made build (an Intel Mac, Linux on arm64), it builds Hersir from the release's source instead. Run it again to update. Every system needs git, ssh-keygen (OpenSSH's client), and Claude Code or Codex, logged in.

- **Linux:** also WebKitGTK 4.1, and for the tray icon `libayatana-appindicator` on Arch and Omarchy or `libayatana-appindicator3-1` on Debian and Ubuntu. The check names the packages.
- **macOS** on Apple silicon: git comes with Apple's Command Line Tools, from `xcode-select --install`, or Homebrew.
- **Windows 11:** also Git for Windows and WebView2, which comes with Windows 11.

To build from source (with `--from-source`, `-FromSource` on Windows, or from a clone), you also need Rust, Node.js 20 or newer, and on macOS the Command Line Tools, on Windows the Microsoft C++ Build Tools.

Or build from a clone:

```sh
git clone --branch production https://github.com/Yotech-AI/hersir.git
cd hersir
./install.sh
```

On Windows, in PowerShell:

```powershell
git clone --branch production https://github.com/Yotech-AI/hersir.git
cd hersir
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1
```

The details are in [docs/install.md](docs/install.md): what each system needs, updates, your data, and what to do when macOS or Windows warns.

## Getting started

1. Install Claude Code or Codex and log in to it. The Chief's chat needs Claude Code.
2. For projects on GitHub, install gh and log in (`gh auth login`, or Settings → GitHub): Hersir opens the pull requests with it.
3. Open Hersir: the workflow and five agents are ready. Talk to the Chief on the Chat page.
4. Add a project with its git repository, and put a card in To do.
5. The Backend or Frontend Agent builds it, the QA Agent tests it, and it lands in your Review.

## When Hersir crashed

Hersir keeps a log of each start: everything it prints, a line every minute while it runs, and a panic with its backtrace. When Hersir ended without quitting (it crashed, or was killed), its next start notices and names the log of the start that ended.

The logs are in the `logs` folder of your data, one file per start, named after its start time in UTC, such as `hersir-2026-11-13T14-50-26Z.log`:

- **Linux:** `~/.local/share/hersir/logs` (`$XDG_DATA_HOME/hersir/logs` when that is set)
- **macOS:** `~/Library/Application Support/Hersir/logs`
- **Windows:** `%APPDATA%\Hersir\logs`

An install from before 0.17.0 that keeps its data in the gizai folder has them in `gizai/logs` there, and `HERSIR_DATA_DIR` moves them along with your data. Started from a terminal, Hersir prints where its log is.

Please send us the file of the start that crashed, and say roughly when it happened: its first line says which Hersir started when, on which system, and its last lines show what happened just before the end. The 20 newest files stay. Hersir leaves passwords, keys and tokens out of the lines it writes, and names a project's setup command there without showing it (its text, which can hold a key, stays on the card), but a log names your folders and cards, so look it over first if you like.

## Documentation

- [Install](docs/install.md): what each system needs, when macOS or Windows warns, updates, your data and no telemetry.
- [Settings](docs/settings.md): what each tab holds, how Hersir looks, the tray, and the screenshot settings.
- Features: [Board](docs/features/board.md) · [Chief](docs/features/chief.md) · [CLIs](docs/features/cli.md) · [Testing](docs/features/testing.md) · [Editor and Terminal](docs/features/editor-and-terminal.md) · [Memory](docs/features/memory.md) · [Tools](docs/features/tools.md) · [Inbox](docs/features/inbox.md) · [Screenshots](docs/features/screenshots.md) · [Claude Desktop](docs/features/claude-desktop.md) · [Terminal app](docs/features/terminal-app.md)
- [Memory in depth](docs/memory.md): folders, properties, links, search, and how runs get notes.
- [Agent tools in depth](docs/agent-tools.md): MCP servers, signing in, the web, the browser and the safety rules.
- [Linux, macOS and Windows](docs/PLATFORMS.md): what differs on each system.
- [Releasing](docs/RELEASING.md): how a release is made, and how Hersir updates itself.
- [Paid features](docs/PAID-FEATURES.md): the plan for paid hosted services; the app stays free.
- [Hersir on your other computers](docs/remote.md): the connection to Hersir Cloud's relay, pairing, the encrypted session, what a device may do on its host (the allowlist), the host's events, files between a host and a device (up to 100 MB, kept 24 hours in `remote-uploads`), the host's directory, and two Hersirs on one computer for testing.

## Development

```sh
source scripts/env.sh
cargo test --workspace && npm test
scripts/ui-test.sh        # UI tests in a headless compositor, never on your desktop
scripts/tour-capture.sh --out <folder>   # the stills of each feature, in dark and light (default .devdata/tour/capture)
scripts/perf.sh [scenario …]             # the benchmark: medians in .devdata/perf/<commit>.json; --compare a.json b.json
node scripts/bundle-size.mjs             # after npm run build: each file's bytes and gzip bytes, the start files apart
npm run mcp-host                         # after npm run build: Claude Desktop's board view in a stand-in host (GA-343), at 127.0.0.1:1431
npm run test:web                         # the PWA end to end in Chromium and WebKit, against a local Hersir (docs/remote.md)
```

A performance card runs `scripts/perf.sh` on `main` and on its branch, on the same machine with nothing else running, and puts `scripts/perf.sh --compare` of the two in its pull request (`docs/research/performance.md` §7 says what each scenario measures). For the database alone: `cargo run --release -p gizai-core --example bench_queries -- <data dir>` on `prep_perf`'s data.

The capture makes the stills of each feature: Hersir with made-up data in a headless compositor, scene by scene, in dark and light, with a `scenes.json` of what each step clicked. The website's repository makes hersir.dev's pictures from them.

On every pull request and every push to `main`, CI (`.github/workflows/ci.yml`) builds Hersir and runs `cargo test --workspace` and `npm test` on Linux, macOS (Apple silicon) and Windows, and checks the install scripts there. It also checks that Hersir's engine needs no window (see [Repository layout](#repository-layout)). A pull request that changes an install script also installs Hersir with the one line on Ubuntu, Fedora, Arch Linux, openSUSE Tumbleweed, macOS and Windows (`.github/workflows/install.yml`). A pull request into `main` that changes nothing but Hersir's version, a release's first step, skips both, and its checks pass within a minute or two: the release's pull request into `production` runs them in full (`docs/RELEASING.md`). Once each release is signed, and every week, hersir.dev's own lines install it on Ubuntu, macOS and Windows (`.github/workflows/one-line.yml`).

[CLAUDE.md](CLAUDE.md) has the rules for working in this repository, [docs/HANDOFF-2026-10-07.md](docs/HANDOFF-2026-10-07.md) explains how it is built, and [docs/RELEASING.md](docs/RELEASING.md) how a release is made.

### Repository layout

- `crates/`: Hersir without its window, in Rust.
  - `hersir-engine`: the engine, all that Hersir does without a window: opening its data folder, starting and quitting, the agents' runs, the Chief's chat, Remote, the socket that `hersir-tui` and `hersir-mcp` use, notifications, backups and updates.
  - `gizai-core`: the database and the board's rules.
  - `gizai-agents`: the coding CLIs, git and worktrees, terminals, and what differs per system.
  - `gizai-docs`: a project's docs index.
  - `gizai-mcp`: the MCP protocol, and the program `hersir-mcp`.
  - `gizai-cloud-client`: Hersir Cloud's client.
  - `hersir-tui`: Hersir in the terminal.
- `src-tauri/`: the app around the engine, built with Tauri: the window, the tray, the menu, and the commands the UI calls.
- `src/`: the UI, in React and TypeScript. It calls the app only through `src/api.ts`.
- `scripts/`: the one-line installers, the headless UI tests, the benchmark, and what a release needs. `packaging/` has the AUR, Homebrew and Scoop packages.
- `docs/`, `design/` (the design tokens and the logo), `e2e/` (the PWA's tests in real browsers) and `third_party/` (a crate Hersir needs one changed line in).

The engine has to run on a computer without a window, so it never uses Tauri, GTK or WebKit, also not through another crate. What it needs from the app, like showing a notification, goes through its `App` trait. `node scripts/engine-deps.mjs` checks its crates for Linux, macOS and Windows, and CI runs it on every pull request, with the engine's tests (`cargo test -p hersir-engine`) on a Linux without GTK and WebKitGTK.

## Licence

Hersir is open source under the [Apache License 2.0](LICENSE); see also [NOTICE](NOTICE). You may use, change and share it, also commercially, if you include the licence and the NOTICE and mark the files you changed. The licence gives no rights to the Hersir name and logo. Releases published before the switch to Apache-2.0 stay under the MIT licence.

The whole app is free, with the agents, the Chief's chat, the Editor and the terminals; the plan for paid features is hosted services only, like an encrypted backup and sync ([docs/PAID-FEATURES.md](docs/PAID-FEATURES.md)).

Hersir is an independent open-source project by YoTech, not affiliated with or endorsed by Anthropic, OpenAI or Google. It runs Claude Code, Codex CLI and Gemini CLI with your own accounts, and never sells AI usage. Claude Code is a trademark of Anthropic, Codex of OpenAI, and Gemini of Google LLC.
