# Install Hersir

Hersir was called GizAi until version 0.14.

Hersir installs for you alone, without sudo or administrator rights. It runs on Linux, on Macs with Apple silicon and on Windows 11.

The one line installs the latest release's ready-made build for your system, in about a minute, once it has checked the release's signature. Where there is no ready-made build, it builds Hersir from the release's source on your own computer, as a clone does. Updates from inside Hersir install the release's ready-made build too, once its signature checks ([Updates](#updates)). There are no installers and no browser downloads, on any system. The `production` branch holds the released version; `main` is development.

Hersir is early: its version is still 0.x. Every release is on [GitHub Releases](https://github.com/Yotech-AI/hersir/releases).

From 0.17.0 the programs, the command and the app id are Hersir's too: `hersir`, `hersir-mcp` and `dev.hersir.app`. An install from before 0.17.0 keeps its folders when it updates, from Hersir itself or with the one line, and gets the hersir names beside its `gizai` ones: `gizai` still starts Hersir.

## In one line

On Linux and macOS, in a terminal:

```sh
curl -fsSL https://hersir.dev/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://hersir.dev/install.ps1 | iex
```

It gets the source of the latest release into `~/.local/share/hersir-src` (on Windows `%LOCALAPPDATA%\hersir-src`), or updates it there; the `gizai-src` folder from before 0.17.0 becomes that folder. Then:

1. It checks the release's signature with ssh-keygen, against Hersir's release keys, which the line carries itself ([Signatures](#signatures)). Until it checks, nothing of the release runs.
2. It downloads the release's ready-made build for your system, checks it against the release's `SHA256SUMS`, and puts it in the source folder.
3. It runs that release's install script: first its check, which names what is missing, then the install, which backs up your data first.

Run it again to update. When the release has no ready-made build for your system (an Intel Mac, Linux on arm64), or it can't be downloaded or doesn't match its checksum, one line says why, and the install script builds Hersir from the release's checked source instead, as before: that takes several minutes and needs what a build needs ([What every system needs](#what-every-system-needs)).

- hersir.dev sends the line on to [`scripts/get.sh`](https://github.com/Yotech-AI/hersir/blob/production/scripts/get.sh) (on Windows [`scripts/get.ps1`](https://github.com/Yotech-AI/hersir/blob/production/scripts/get.ps1)) on the `production` branch, where you can read it first. The source, the signature and the ready-made builds it gets come from GitHub.
- Older install lines with gizai.app keep working.
- Without git or ssh-keygen (on Linux and macOS also bash and curl), it says what to install first and does nothing else.
- A release that isn't signed yet stops with `vX.Y.Z isn't signed yet: try again in a few minutes.` One whose signature doesn't check isn't installed either, and one line says why: an installed Hersir stays as it is.
- The source folder is the install's own: changes in it are replaced. Your data stays in [its own folder](#your-data).
- `--uninstall --purge` (`-Uninstall -Purge` on Windows) deletes the source folder with your data: the data folder Hersir uses, which is the hersir folder, or, when there is none, the `gizai` folder of an install from before 0.17.0 that holds `gizai.db` ([Your data](#your-data)). On macOS and Windows, `HERSIR_DATA_DIR` (else `GIZAI_DATA_DIR`) names another one.
- CI proves the line: it installs, updates and uninstalls Hersir with it on Ubuntu 24.04, Fedora, Arch Linux, openSUSE Tumbleweed, macOS 15 on Apple silicon and Windows whenever an install script changes, from a ready-made build signed with a test key and from source, and checks that a release whose signature doesn't check installs nothing. It runs hersir.dev's own lines on Ubuntu, macOS and Windows once each release is signed, and every week.

The install script's options go after the line:

| Linux and macOS | Windows | What it does |
|---|---|---|
| `curl -fsSL … \| sh -s -- --check` | `& ([scriptblock]::Create((irm …))) -Check` | Gets the source and shows what is missing |
| `curl -fsSL … \| sh -s -- --uninstall` | `& ([scriptblock]::Create((irm …))) -Uninstall` | Removes Hersir and keeps your data |
| `curl -fsSL … \| sh -s -- --from-source` | `& ([scriptblock]::Create((irm …))) -FromSource` | Builds the release's checked source instead of using its ready-made build |
| `curl -fsSL … \| HERSIR_PREFIX=$HOME/opt/hersir sh` | `$env:HERSIR_PREFIX = 'D:\Apps\Hersir'`, then the line | Installs into another folder than `~/.local` (on Windows `%LOCALAPPDATA%\Programs\Hersir`) |

The scripts' variables from before 0.17.0, `GIZAI_PREFIX`, `GIZAI_REPO` and the others, still work; when both names are set, the `HERSIR_` one wins.

## With a package manager

### Arch Linux and Omarchy: not on the AUR yet

Hersir isn't on the AUR yet: the AUR has paused new accounts, so Hersir's package can't go there for now. On Arch Linux and Omarchy, install Hersir with the one line ([In one line](#in-one-line)): it installs the release's ready-made build for Linux (x86_64), for you alone, and Hersir updates itself ([Updates](#updates)).

### macOS: Homebrew

Hersir is in the Homebrew tap [`yotech-ai/tap`](https://github.com/Yotech-AI/homebrew-tap), as the formula `hersir`, for Macs with Apple silicon:

```sh
brew install yotech-ai/tap/hersir
```

The formula's full name, with its tap, is what lets Homebrew load it from a tap that isn't Homebrew's own, and Homebrew trusts it from then on. As for any formula without a bottle, Homebrew wants Apple's Command Line Tools, up to date, and says so when they aren't (`xcode-select --install`). Then link Hersir into Applications in your home folder, once, so you open it from Finder, Spotlight and the Dock (a formula may not put it there itself):

```sh
mkdir -p ~/Applications && ln -sfn "$(brew --prefix)/opt/hersir/Hersir.app" ~/Applications/Hersir.app
```

- It is the release's ready-made build for macOS, the one the one line installs: `Hersir.app` in Homebrew's own folder, with `hersir-mcp` inside it, signed ad hoc again as the one line does, and the `hersir` and `hersir-mcp` commands. The formula gets a new release only once it is signed, usually the same day, and pins the build's sha256 from the release's signed `SHA256SUMS`.
- A formula, not a cask: Homebrew puts the quarantine mark on what a cask downloads, and macOS would then stop Hersir, which Apple hasn't notarized, until you choose Open Anyway in System Settings, most likely again at every new version. A formula's download gets no mark, so Hersir opens without asking, as after the one line ([Signatures](#signatures)).
- `brew update && brew upgrade hersir` updates it; then restart Hersir. `brew upgrade` on its own looks at the tap only once a day. Hersir doesn't update itself then: Settings → Updates says `Hersir came from Homebrew, so it doesn't update itself. Update it with brew update && brew upgrade hersir, then restart Hersir.`
- `brew uninstall hersir` removes it, and `rm ~/Applications/Hersir.app` the link you made. Your data stays in `~/Library/Application Support/Hersir` ([Your data](#your-data)).
- Use one way to install Hersir, not both: to move from the one line to Homebrew, first remove the one line's install with its `--uninstall`, which keeps your data.

### Windows: Scoop

Hersir has a [Scoop](https://scoop.sh) bucket of its own, [`Yotech-AI/scoop-bucket`](https://github.com/Yotech-AI/scoop-bucket). Add it once, then install Hersir from it, in PowerShell:

```powershell
scoop bucket add hersir https://github.com/Yotech-AI/scoop-bucket
scoop install hersir/hersir
```

- It is the release's ready-made build for Windows (x86_64), the one the one line installs. The bucket gets a new release only once it is signed, usually the same day, and its build is checked against the release's signed `SHA256SUMS`.
- Scoop installs it for you alone: the programs in `~\scoop\apps\hersir\current`, the commands `hersir` and `hersir-mcp`, and Hersir in the Start menu (Scoop Apps → Hersir), whose shortcut carries Hersir's app ID, so Windows shows Hersir's notifications. Neither program needs the Visual C++ Redistributable. Git for Windows, Claude Code and Codex stay your own installs ([What every system needs](#what-every-system-needs)).
- To update it, quit Hersir (Quit Hersir completely, in its tray menu), then run `scoop update; scoop update hersir`: Scoop doesn't update a program that runs, and `scoop update` fetches the bucket first. Hersir doesn't update itself then: Settings → Updates says `Hersir came from Scoop, so it doesn't update itself. Update it with scoop update; scoop update hersir, then restart Hersir.`
- `scoop uninstall hersir` removes it, with its commands and its Start menu shortcut. Your data stays in `%APPDATA%\Hersir`, also with `--purge` ([Your data](#your-data)).
- Scoop doesn't mark what it downloads as coming from the internet, so SmartScreen shouldn't stop Hersir. Smart App Control does stop it ([Signatures](#signatures)).
- Use one way to install Hersir, not both: to move from the one line to Scoop, first remove the one line's install with its `-Uninstall`, which keeps your data.

## What every system needs

- [Claude Code](https://docs.claude.com/en/docs/claude-code) or Codex, installed and logged in; for Claude Code, run `claude` once. The Chief's chat runs on either. Agents can also run on another coding CLI you have installed and logged in (Settings → Coding CLIs).
- git, and ssh-keygen, with which the one line checks a release's signature. ssh-keygen is OpenSSH's client: on Linux the package `openssh-client`, `openssh-clients` or `openssh`; macOS has it, and so do Windows 11 and Git for Windows.
- With the ready-made build, that's all Hersir needs to run, with WebKitGTK 4.1 on Linux and WebView2 on Windows: no Rust, Node.js or compiler. The check (`--check`) names only these.
- To build from source (the one line with `--from-source`, a system without a ready-made build, or a clone), also Rust ([rustup](https://rustup.rs)), Node.js 20 or newer, and what each system lists below for a build. The check names those when it builds.
- Optional, to review cards as pull requests on GitHub: the [GitHub CLI](https://cli.github.com) and an SSH key on your GitHub account. Settings → GitHub shows what's missing and can log gh in.
- Optional, for a project on Bitbucket Cloud: an SSH key on your Bitbucket account (Hersir pushes over SSH to `ssh.bitbucket.org`, Bitbucket's SSH host; run `ssh -T git@ssh.bitbucket.org` once in a terminal and answer yes to trust its host key) and an API token with the scopes `read:user:bitbucket`, `read:pullrequest:bitbucket` and `write:pullrequest:bitbucket` (Atlassian account → Security → API tokens). Save the token with your Atlassian email in Settings → Bitbucket. Hersir keeps them in your keychain.

## Linux

You also need WebKitGTK 4.1. With the ready-made build (for x86_64), the check names its library's package for your distribution; to build, its development packages, a C compiler and pkg-config (`./install.sh --check` in a clone). The tray icon needs libayatana-appindicator: `libayatana-appindicator` on Arch and Omarchy, `libayatana-appindicator3-1` on Debian and Ubuntu (the .deb depends on it). Without it Hersir runs without a tray icon.

Install [in one line](#in-one-line), or build from a clone:

```sh
git clone --branch production https://github.com/Yotech-AI/hersir.git
cd hersir
./install.sh
```

The installer builds Hersir (the one line installs the ready-made build instead) and installs it for your user in `~/.local`, with no sudo: the programs (`hersir` and `hersir-mcp`) in `~/.local/lib/hersir`, and the `hersir` command in `~/.local/bin`, which opens the window. It also adds Hersir to your app launcher.

| Command | What it does |
|---|---|
| `./install.sh --check` | Shows what is missing and the command that installs it |
| `./install.sh` | Installs, or updates (your data is backed up first) |
| `./install.sh --uninstall` | Removes Hersir, also an install from before 0.17.0, and keeps your data in `~/.local/share/hersir`, or in `~/.local/share/gizai` of an install from before 0.17.0 when that holds `gizai.db` and there is no hersir folder ([Your data](#your-data)) |

## macOS

For Macs with Apple silicon (M1 and later). git comes with Apple's Command Line Tools (run `xcode-select --install`) or Homebrew (`brew install git`); that's all the ready-made build needs. To build from source you also need the Command Line Tools themselves, which bring a C compiler, and Node.js, from Homebrew (`brew install node`), mise, nvm or the installer on nodejs.org.

Install [in one line](#in-one-line), with [Homebrew](#macos-homebrew), or build from a clone:

```sh
git clone --branch production https://github.com/Yotech-AI/hersir.git
cd hersir
./install.sh
```

It's the same installer, with the same commands as on Linux. On a Mac it:

- installs `Hersir.app`, the ready-made build's or the one it builds, in `~/.local/lib/hersir` (an install from before 0.17.0 keeps `~/.local/lib/gizai`), with `hersir-mcp` inside it and the app signed ad hoc again, so its seal covers both;
- links it into the Applications folder in your home folder (`~/Applications`): open Hersir from there and keep it in the Dock;
- puts the `hersir` command in `~/.local/bin`, which opens the window.

Hersir's tray icon is in the menu bar.

## Windows

For Windows 11, with the one line, with Scoop ([Windows: Scoop](#windows-scoop)) or from a clone. You also need:

- Git for Windows: Claude Code runs its commands in Git for Windows' Git Bash, and it has an ssh-keygen too;
- WebView2, which comes with Windows 11;
- to build from source only: the Microsoft C++ Build Tools, with "Desktop development with C++" ([download](https://visualstudio.microsoft.com/visual-cpp-build-tools/); the Rust installer offers to install them), Rust and Node.js.

Rust, Node.js and Git can come from winget:

```powershell
winget install --id Rustlang.Rustup -e
winget install --id OpenJS.NodeJS.LTS -e
winget install --id Git.Git -e
```

Then, in a new PowerShell window, install [in one line](#in-one-line), or build from a clone:

```powershell
git clone --branch production https://github.com/Yotech-AI/hersir.git
cd hersir
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1
```

`install.ps1` builds Hersir (the one line installs the ready-made build instead) and installs it in `%LOCALAPPDATA%\Programs\Hersir` (an install from before 0.17.0 keeps `%LOCALAPPDATA%\Programs\Gizai`), without administrator rights: `hersir.exe` and `hersir-mcp.exe`. It adds Hersir to the Start menu with a shortcut that carries Hersir's app ID, which Windows needs to show Hersir's notifications.

Hersir runs the coding CLIs installed on Windows itself, like `claude.exe` or npm's `codex.cmd`. It doesn't use WSL.

| Command | What it does |
|---|---|
| `.\install.ps1 -Check` | Shows what is missing and how to install it |
| `.\install.ps1` | Installs, or updates (your data is backed up first) |
| `.\install.ps1 -Uninstall` | Removes Hersir, also an install from before 0.17.0, and keeps your data in `%APPDATA%\Hersir`, or in `%APPDATA%\Gizai` of an install from before 0.17.0 when that holds `gizai.db` and there is no `%APPDATA%\Hersir` ([Your data](#your-data)) |

If PowerShell won't run scripts, start these the way the block above does: `powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -Check`. The one line needs no such change: it starts `install.ps1` that way itself.

## Signatures

Every release of Hersir is signed with Hersir's own release key: not Apple's or Microsoft's, but a key of Hersir's own, kept on Jeffrey's computer. The one-line install and Update check that signature before anything of the release runs: a release without it, or with one that doesn't check, isn't installed ([how a release is signed](RELEASING.md#making-a-release), step 5).

- The one line checks it with ssh-keygen (`ssh-keygen -Y verify`), against the two release keys it carries itself, the lines of [`release-signers`](../release-signers). It never takes keys from a release.
- The signature covers the commit the release's tag points to and the release's `SHA256SUMS`, which has the checksum of each ready-made build: so it covers the source, and through `SHA256SUMS` the builds.
- No signature: `vX.Y.Z isn't signed yet: try again in a few minutes.` A signature by another key, for another commit or over another `SHA256SUMS`: one line says so. Either way nothing of the release runs and nothing is installed.
- Only then is the ready-made build checked against `SHA256SUMS`. A build that doesn't match isn't used: the one line says so, and builds the checked source instead.

Hersir has no Apple or Microsoft signature yet: there is no Apple Developer account or Windows certificate until Hersir has paid features. The one line and Update download a release's ready-made build with curl (the one line on Windows with PowerShell), which doesn't mark it as downloaded from the internet, and a build made on your own computer isn't a download, so Gatekeeper and SmartScreen shouldn't stop either. Don't download the builds from the release's page in a browser: a browser marks them, and macOS and Windows stop an app with that mark that Apple or Microsoft hasn't signed. If they still stop it:

- macOS: System Settings → Privacy & Security → Open Anyway, or `xattr -dr com.apple.quarantine ~/.local/lib/hersir/Hersir.app`;
- Windows: More info → Run anyway.

Smart App Control is another matter. On a Windows 11 PC that has it on, Windows blocks programs without a signature unless they have a good reputation, however they were installed: with the one line, with Scoop or built on that PC. It has no exception for one app, so Hersir doesn't run on such a PC until it has a Microsoft signature. Windows Security → App & browser control shows whether Smart App Control is on.

After an update, macOS may ask once for your keychain password, as Hersir keeps all its secrets in one item: choose Always Allow. A release's ready-made build for macOS is signed with Hersir's own certificate, so that answer holds from one update to the next; only the first update to such a build asks once more. A build of your own is signed ad hoc, and asks again after each update. Deny, and Hersir asks no more until you press Try again in Settings → Hersir Cloud or Bitbucket.

## First start

The first time Hersir opens, it walks you through four steps:

1. your name, and the coding CLIs and GitHub login it finds on this computer. The CLIs it finds are added to Settings → Coding CLIs. The Backend, Frontend, QA and DevOps Agents run on Claude Code, or on the first CLI found when Claude Code isn't installed; the Chief stays on Claude Code, where its chat runs;
2. your projects: a folder Hersir looks in for git repositories, grouped by owner as clients. Tick the ones Hersir should manage;
3. a team, from the templates Hersir has;
4. a summary. Start adds the clients and projects and opens the Chief's chat, when Claude Code is installed: its first message names the projects and asks the Chief to propose a goal for each, or welcomes you when you added none.

What the agents may do without asking, their MCP servers and any folders beyond their copies of the code come from your coding CLI's own settings: the first start sets none of them.

On the first step, **Restore from Hersir Cloud** brings your data back from a backup instead.

You can skip it. Hersir is set up already: you (named after your login), My company, My team, and five agents (the Chief, Backend, Frontend, QA and DevOps) on Claude Code, or on Codex when only Codex is installed. Change them later on the Team page and in Settings.

`HERSIR_SKIP_ONBOARDING=1` starts Hersir as if you skipped it: for scripts and tests on a new data folder.

`HERSIR_PAUSE_AGENTS=1` starts Hersir with its agents paused (Settings → Agents), at every start with it: for a test Hersir on your real repositories. The Chief's chat answers, but no agent takes a card until you resume them.

`hersir --background` starts Hersir without showing its window, as after closing it: its agents, board checks, chat, Remote and the tray run, and opening Hersir later (the launcher, the tray, the Dock) shows the window. When Hersir runs already, it changes nothing: the window stays as it is.

## Claude Desktop

You can use your Hersir board from the Claude Desktop app on the same computer too: Claude gets the Chief's tools and works by its rules, can ask Hersir's Chief, and can show the board, a card or the Chief's thread in its chat.

1. Open Claude Desktop once, so its settings are there.
2. In Hersir, go to Settings → General → **Claude Desktop**, leave **Add it to Claude Desktop's settings** on and press **Connect**.
3. Quit and reopen Claude Desktop, then ask Claude: "What's on my Hersir board?"

Hersir must be open: otherwise Claude says "Open Hersir first". **Disconnect**, in the same place, ends Claude Desktop's access. The entry Connect adds holds a key with the Chief's powers over your board, which any program running as you could use.

Connect is the way to set it up: there is no Desktop Extension (`.mcpb`) for Hersir. [Claude Desktop](features/claude-desktop.md) has the rest: pasting the entry yourself, what stays yours in Hersir, asking the Chief, the views and the key.

## Updates

Hersir asks GitHub for the latest release 20 seconds after it starts, then every six hours. When a newer one is out and signed, **Update to X.Y.Z** shows in the sidebar's foot, above Usage. Click it and Hersir:

1. gets the release's source and checks its signature against Hersir's own release keys, which are built into Hersir: a release that isn't signed, or whose signature doesn't check, is never installed;
2. downloads the release's ready-made build for your system in the background, while you keep working, and checks it against the release's signed checksums. On a system without one (an Intel Mac, Linux on arm64), or when the download or its checksum fails, it builds the new version from source with your system's install script instead, and Settings → Updates says why;
3. backs up your data;
4. installs the new version;
5. offers a restart.

A newer release that isn't signed yet isn't offered: Settings → Updates says `vX.Y.Z is out, but not signed yet.` Releases are signed shortly after they come out. The download uses curl, so the build isn't marked as downloaded from the internet, and Gatekeeper and SmartScreen don't stop it.

If a step fails, the version you have keeps working, and Settings → Updates says why. Settings → Updates also has Check now, and switches the check off.

You can still update from a terminal: run the [one line](#in-one-line) again, or in a clone `git pull`, then `./install.sh` (on Windows `.\install.ps1`). How an update works, step by step: [docs/RELEASING.md](RELEASING.md#how-hersir-updates-itself).

An update from 0.23.0 or 0.24.0 removes their terminal app, `hersir-tui`: `hersir` in a terminal opens the window again. On Windows it also takes Hersir's folder off your own PATH, where those versions put it.

A Hersir from Homebrew never updates itself: `brew update && brew upgrade hersir` updates it.

A Hersir from Scoop doesn't either: quit it, then `scoop update; scoop update hersir` updates it ([Windows: Scoop](#windows-scoop)).

### What left Hersir, and where to find it now

After 0.24.0, Hersir keeps its board, its workflow and its agents, and everything around them got smaller: one chat with the Chief, where you see what runs and answer what waits, and your own CLI's settings for what your CLI already settles. What went, and where to find it now:

| What left | Where to find it now |
|---|---|
| The Inbox | **Waiting for you**, above the text box of your chat with the Chief: the same questions, approvals, commands to run, held cards and cards to review, each with its buttons ([What waits for you](features/chief.md#what-waits-for-you)). |
| New task (its form, its button and the N key) | Ask the Chief: the project's Coordinator makes the cards. **Ask the Chief for a card**, on a project's tasks or its page, opens the chat with the project named ([Clients, projects and cards](features/board.md#clients-projects-and-cards)). |
| The list of chats, and New chat | One chat with the Chief, which goes on where you left it. Your other chats stay as earlier chats, to read: **Search** (Ctrl+K, Cmd+K on macOS) finds what was written in them ([The chat](features/chief.md#the-chat)). |
| MCP servers in Settings, and an agent's tools, allowed commands, permission mode and folders | Your CLI: add MCP servers the way it adds them, like `claude mcp add`, and set what agents may run in its settings, like `~/.claude/settings.json`. Every run loads them, and what they don't allow asks you in the chat ([Tools per agent](features/tools.md)). |
| The terminal app of 0.23.0 and 0.24.0 | Gone: the update removes it, and `hersir` in a terminal opens the window. Its chats are earlier chats, to read. The terminals in Hersir's window stay ([The Editor and Terminal](features/editor-and-terminal.md)). |

## Your data

Hersir keeps your data in one folder on your computer: the database, logs, worktrees and backups. It is `~/.local/share/hersir` on Linux (`$XDG_DATA_HOME/hersir` when that is set), `~/Library/Application Support/Hersir` on macOS and `%APPDATA%\Hersir` on Windows. `HERSIR_DATA_DIR` points it elsewhere. One Hersir runs per data folder.

An install from before 0.17.0 keeps its data where it is, in `~/.local/share/gizai`, `~/Library/Application Support/Gizai` or `%APPDATA%\Gizai`: Hersir uses the hersir folder when there is one, else the `gizai` folder when it holds Hersir's data (its `gizai.db`), else it makes the hersir folder. It never moves or copies your data.

Each variable Hersir reads has a `HERSIR_` name and, from before 0.17.0, a `GIZAI_` one: `GIZAI_DATA_DIR` still works, and `HERSIR_DATA_DIR` wins when both are set.

It cleans up after itself when it starts and once a day while it runs:

- **Run and chat logs** (`runs/` and `chat/`): kept for 30 days after the run, chat answer or board check ended, then removed. The run stays in the history with its summary, cost and commits; Show output says its log is gone.
- **Hersir's own logs** (`logs/`): one file per start, with what Hersir printed ([When Hersir crashed](../README.md#when-hersir-crashed)). At each start the 20 newest stay, and the log of a start that ended unexpectedly stays until its notice is dismissed.
- **Keys for the Chief's tools** (`api_tokens` in `gizai.db`): each one lasts a chat answer or board check, and is removed a day after it expired or was revoked.
- **Screenshots** of what agents built (`files/`): a card keeps its newest 3 sets, and all of them go 30 days after it reached Done or Cancelled (0 days keeps them). What you attached to a card is never removed.
- **Stored files nothing uses any more** (`files/`): a file no attachment, screenshot or chat message names any more is removed, a day after it was last stored.
- **Backups** (`backups/`): one before every update, install and database upgrade, and `hersir --backup` makes one when you ask. The newest 20 are kept. Their names use your local time, like `hersir-before-update-20261009-143502-123.db`; the ones an older Hersir made, named `gizai-…`, stay and count toward the 20.
- **Backups in a folder you choose** (Settings → General → Backups): copies of the database and your stored files in a folder of your own, like a USB disk or a folder that Dropbox or Syncthing keeps, daily, weekly or when you ask. After each one, this computer's backups past Keep (10 by default) are removed; one made before a restore, and other computers' backups, never are. Keys and passwords are never in them, and they are not encrypted: a synced folder gets your data as it is ([Backups](settings.md#backups)).

### Restore a backup

Settings → General → Backups lists the backups in your folder, each with Restore. Restore says what will happen, saves today's data as a backup first, and checks and copies the backup. Then Restart now swaps it in: Hersir starts with your data as it was then. What changed since, also until the restart, is not kept. Keys and passwords stay as they are on this computer, and agents are paused afterwards. How it works: [Restore](settings.md#restore).

On a new computer, install Hersir ([In one line](#in-one-line)) and plug in the USB disk, or let Dropbox or Syncthing bring the folder. Then go to Settings → General → Backups → Restore from another folder…, choose the `Hersir backups` folder or the folder it is in, and press Restore on a backup. The new computer keeps its own name and its own settings, such as its programs and the Editor's folders. Projects' linked folders and agents' folders come from the backup: change those that are elsewhere on this computer. Sign in again where Hersir asks: keys and passwords are never in a backup.

## No telemetry

Hersir doesn't report on you or your work. Its release check only asks GitHub for the latest release, and sends nothing about you ([Updates](#updates)).

Your code still goes where you send it: your agents' coding CLIs work with their own providers, and Hersir pushes a card's branch to your project's own remote.

## Read more

- [Bring your own CLI](features/cli.md#on-your-own-machine): your own machine, your logins and accounts, and your keys.
- [Claude Desktop](features/claude-desktop.md): your board in the Claude Desktop app.
- [Settings](settings.md): where each setting lives.
- [docs/PLATFORMS.md](PLATFORMS.md): what differs on Linux, macOS and Windows.
- [docs/RELEASING.md](RELEASING.md): how a release is made, how Hersir updates itself, and what its release check reads.
