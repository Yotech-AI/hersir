# Hersir in the terminal

Type `hersir` in any terminal and Hersir opens right there: the Chief, an interactive Claude Code or Codex session, in one pane, with the board, cards, runs and the Inbox beside it. It works in any terminal, also inside tmux, Zellij or Herdr. On Windows the command is `hersir-tui` ([Windows](#windows)).

The terminal app is a client of the Hersir already running on your computer: one database, live, so the window and the terminal can be open at once and each shows what the other changes. When Hersir isn't running, `hersir` starts it in the background, without its window, and opening the app later shows the window of that same Hersir.

Jefsev decided this on 7 Dec 2026, after the research on a terminal app (GA-403):

- `hersir` in a terminal opens Hersir there from now on, and `hersir --window` is how a terminal opens the window.
- The Chief in the terminal is its coding CLI itself, with the CLI's full tools and prompts, in a pane beside the board.
- It is a client of the Hersir that runs, never a second Hersir: one database, and the window and the terminal at once.
- Hersir on your other computers and the phone ([Remote](../remote.md)) keep working either way, and agents' runs stay as they are.

## The commands

On Linux and macOS:

| You type | What happens |
|---|---|
| `hersir` | In a terminal: Hersir right there (the program `hersir-tui`, which comes with Hersir). Without a terminal (the app menu, the Dock, the desktop entry, an autostart): the window, as before. |
| `hersir chief` | Only the Chief's sessions, full screen in the terminal, on the default one. Ctrl+] closes hersir-tui, and the sessions keep running. |
| `hersir chief <name>` | The same, on the Chief's session `<name>`, like `hersir chief DSO`: it opens when it doesn't run, continuing its chat's last session. Each session has its own terminal and its own chat, so you can talk to the Chief about several things at once. |
| `hersir --window` | The window: it starts Hersir, or shows the window of the Hersir that runs. |
| `hersir --background` | Hersir without its window, as after closing it: agents, board checks, chat, Remote and the tray run. When Hersir runs already, it changes nothing. |
| `hersir --version`, `--help`, `--backup [name]` | As before: the version, the help, and a backup of your data. |

- **The terminal is hersir-tui's:** `hersir` runs hersir-tui in its own place, so it gets the whole terminal, and when you press `q` the terminal is as it was before. Closing hersir-tui never stops Hersir.
- **hersir-tui's own options** pass on to it, also after `hersir chief`: `hersir --theme light`, `hersir --config <file>`. `hersir-tui --help` lists them, and `hersir-tui --demo` shows the board with sample data, without Hersir.
- **Without hersir-tui beside it** (a build of your own, a broken install), `hersir` in a terminal says so and opens the window.
- **Starting Hersir:** when Hersir doesn't run, hersir-tui prints "Starting Hersir…" and starts it with `hersir --background`, in a session of its own, so closing the terminal doesn't stop it. Once Hersir runs, hersir-tui never starts it again by itself: when you quit Hersir, hersir-tui says "Reconnecting…" until Hersir is back.

## The first time

On a new install `hersir` first asks what the window's setup asks ([Install → First start](../install.md#first-start)): your name, your projects folder and which repositories in it Hersir should manage, the team, what your agents may do, and which tools to take over from Claude Code.

- **Every question starts with a default**, so Enter takes you through. In a list, Enter ticks a row and the first row, `Done`, goes on. Esc goes back a question.
- **The summary** shows your answers and the whole first message to the Chief. Its first row starts: Hersir adds your clients and projects, says which one it is at, and opens the chat with the Chief. Choose another row to change that answer. When something can't be added, the summary says why; what was added stays, and starting again adds only the rest.
- **Esc on the first question or the summary** closes the setup and makes nothing. `>setup` opens it again, and so does the next `hersir`. `>setup skip` leaves it for good.
- **Without Claude Code** the setup says where to get it and still adds your projects. The Chief needs Claude Code, so there is no chat yet.
- **Only in the window:** restoring a backup from Hersir Cloud (`hersir --window`).

`hersir chief` doesn't ask these questions. When you finish or skip the setup in the terminal, the window's setup closes too, and the other way around Start in the terminal says that Hersir is set up already.

## One Hersir, two places

The window and the terminal app are the same Hersir, so they share everything: your clients, projects, cards, runs, the Inbox, Memory and settings. A card moved in one place moves in the other within a second. Any number of hersir-tui can be open next to the window, in several terminals at once.

- **Agents** run in Hersir, never in hersir-tui. Closing every terminal leaves them at work.
- **Remote:** your other computers and the phone keep reaching this Hersir, whether its window is open, hidden, or never shown.
- **The Chief** shows live in one place at a time: the window or a terminal app, whichever showed it last. The other says where it is, with Show here in the window and Enter in the terminal app ([The Chief in a terminal](chief.md#in-a-terminal)).

## The Chief in the terminal

The Chief's pane is its coding CLI, Claude Code or Codex, in a terminal of Hersir's named Chief: the Chief's Runs on, or the CLI the settings file names ([The settings file](#the-settings-file)). There it has the CLI's full tools and prompts: your own settings, MCP servers, skills, slash commands and hooks, each with the CLI's own permission prompts. Hersir never starts it with a flag that skips them. Every key in the pane goes to the CLI; Ctrl+] leaves it, and `>` opens Hersir's commands at any time (`>>` types a `>`).

In Claude Code, `@` also lists Hersir's cards, projects, clients, agents, people and docs. The one you pick is attached to your message. Codex has no such menu.

Because Hersir can't see what the CLI's own tools do, Hersir's OK rule holds there:

- **On Claude Code** Hersir asks with Claude Code's own prompt. While the session used no tool from outside Hersir, Hersir's calls that change something run at once. Once it used one (a web page, a shell command, an MCP server that isn't on Allow), each call of Hersir's tools that changes something asks you in Claude Code's prompt, with the reason; a call that didn't come through that prompt waits for your Approve in the chat and the Inbox.
- **On Codex** each call of Hersir's tools that changes something waits for your Approve in the chat and the Inbox: Codex's own hooks can't ask you.
- **On Auto** (the Chief's tools from outside Hersir, in Settings) nothing waits for that, as in any chat.

The details, with its chat "Chief in the terminal", its usage and its status line, are in [The Chief → In a terminal](chief.md#in-a-terminal).

### Several sessions, as tabs

The Chief can run several sessions at once, each by its name: `hersir chief DSO` opens the session DSO, `hersir chief` the default one. The top line of the Chief's pane has a tab for each session that runs, then `+`:

```text
 ◆ 5 need you   No agent at work   1 Chief  2 DSO ◆3  3 YO  +   Claude Code            Ctrl+] leaves
```

- **The tabs** are numbered in the order the sessions opened, the default (`Chief`) first. The one shown is bold. A tab whose chat has calls that wait for your OK shows how many (`◆3`); the shown one's count is on the right, as before.
- **Switching:** click a tab, press `Alt+1` … `Alt+9` for the tab with that number, or `Ctrl+PgDn` and `Ctrl+PgUp` for the next and the previous one (around at the ends). These keys work anywhere in hersir-tui, show the Chief's pane with the focus, and never reach the CLI. Each tab keeps its own screen and history, so a switch shows at once.
- **A new session:** click `+`, or type `>chief new`, then its name (1 to 24 letters, digits, `-`, `_` or `.`), and Enter. Esc opens nothing. `>chief DSO` shows the session DSO, opening it when it doesn't run; `>chief` shows the default one. When Hersir refuses (a name it doesn't take, a tenth session, a second session on Codex) the tab says why, with Enter to try again.
- **One session at a time** for the rest: `>chief start`, `>chief stop`, `>approve` and the count of calls that wait act on the tab shown. A tab whose session ended stays while you look at it, and goes when you show another.
- **In `hersir chief`** what needs you and the agents at work show at the start of that top line, and there is no status line at the bottom: the CLI gets that row. A click on the agents at work opens At work. The connection shows on the right only while it is lost (`Reconnecting…`). In `hersir` (the board beside it) the status line stays at the bottom.
- **Elsewhere:** a session shows live in one place at a time. When the window or another hersir-tui shows it, its tab says where, with Enter to show it here.

## Keys

`?` lists every key, of every view and of the one you are in. The main ones:

| Keys | Does |
|---|---|
| Arrows, or `h` `j` `k` `l` | Move |
| `Enter`, `Esc` | Open, back |
| `Tab` | The next pane |
| `>` | Hersir's commands: type to narrow them, Enter runs one. In the Chief's pane too, at any time; `>>` types a `>` there |
| `/` | Search the cards, projects and clients |
| `i` | The Inbox: what needs you |
| `w` | At work: the runs that work now |
| `z` | The Chief's pane full screen; Ctrl+] or `>board show` brings the board back |
| `y` | The calls in the Chief's session that wait for your OK |
| `Alt+1` … `Alt+9` | The Chief's session with that number (its tabs) |
| `Ctrl+PgDn`, `Ctrl+PgUp` | The Chief's next session, the previous one |
| `q`, `Ctrl+C` | Close hersir-tui; Hersir keeps running |

The keys are plain keys, with Ctrl+C, Ctrl+] and the Chief's tabs' keys, so tmux's, Zellij's and Herdr's own keys stay theirs. You can move any of them to another key with `[keys]` in the settings file. The full lists are in [design/terminal.md](../../design/terminal.md#keys).

## The settings file

hersir-tui reads its settings from `~/.config/hersir/config.toml` (`$XDG_CONFIG_HOME/hersir/config.toml` when that is set) on Linux and macOS, and `%APPDATA%\Hersir\config.toml` on Windows; `--config <file>` reads another one. It only reads the file, never writes it, so your comments stay. Without it every setting is its default. `hersir-tui --print-config` prints every setting with its default and what it does, as a file to start from.

- `theme`: `auto` (light or dark from the terminal's background, and hersir-tui draws on your terminal's own background), `dark` or `light` (Hersir's own background, the same in any terminal); `color`: how many colours.
- `mouse`, `bell`, `title` and `status`: clicks and the wheel, the bell when something new needs you while the terminal isn't focused, the terminal's title (like "Hersir · 2 need you"), and Hersir's state for the terminal around it.
- `[layout]`: where the Chief's pane is (left, right or off), its width, and the view hersir-tui opens on (the board, the Inbox or the Chief's session).
- `[keys]`: your own keys, like `">" = "\\"`.
- `[chief] runs_on`: the coding CLI the Chief in the terminal runs on, by its name in Settings → Coding CLIs, like `"Codex"`.

A wrong value is named in the status bar, and its default is used.

## The terminal key

hersir-tui signs in to Hersir with the terminal key. Hersir makes it the first time it starts and keeps it in your system's keychain only, never in a file: service `Hersir`, account `terminal:` and a key for your data folder. The key has your rights over this Hersir, like a GitHub token. Hersir keeps only its fingerprint.

- **macOS** asks once whether hersir-tui may read the key from your keychain: choose Always Allow.
- **Linux** needs a Secret Service, such as gnome-keyring or KeePassXC with its Secret Service on. Without one, Hersir can't keep the key, and hersir-tui says "no keychain is running".
- **Windows** keeps it in the Credential Manager, with nothing to set up.

Settings → MCP servers → **Terminal app** shows the key's fingerprint, when it was made and when a terminal app last used it, like "Made 23 Nov 2026, 14:02 · Last used 8 Dec 2026, 09:15". **Make a new key** replaces it, after asking: "A hersir-tui that is open now reconnects with the new key; anything else with the old key is refused." Use it when you think the key got out.

## tmux, Zellij and Herdr

hersir-tui runs inside tmux, Zellij or Herdr like any program: no plugin, and it drives none of them.

- **The status** (`status = true`) tells Zellij 0.46 and later, and the terminals that read it, whether Hersir needs you, works or is idle (the Program Status Protocol, OSC 7501). Inside tmux it goes through tmux's passthrough, which needs `set -g allow-passthrough on`.
- **The title** is the pane's title in a multiplexer, like "Hersir · 2 need you", and the terminal's own title again at the end.
- **The bell** (`bell = true`) rings once when something new needs you while the terminal isn't focused; in tmux, focus reaches hersir-tui only with `set -g focus-events on`.
- **Herdr** shows the title; version 0.9.5 doesn't show the status yet.

What was checked in which terminal is in [design/terminal.md](../../design/terminal.md#checked-terminals-and-multiplexers).

## Windows

`hersir.exe` is a window program without a console, so on Windows `hersir` opens the window as before, and the terminal's command is `hersir-tui`: `hersir-tui` for Hersir in the terminal, `hersir-tui chief` for the Chief's session.

- **install.ps1** puts Hersir's folder (`%LOCALAPPDATA%\Programs\Hersir`) on your own PATH, so a terminal opened after the install finds `hersir-tui`. Uninstalling takes it off again.
- **Scoop** puts `hersir-tui` on the PATH with its other commands.
- Type it in a terminal such as Windows Terminal. Your data and the settings file are in `%APPDATA%\Hersir`.

## Read more

- [The Chief → In a terminal](chief.md#in-a-terminal): the Chief's session, its OK rule and its usage.
- [Install](../install.md): what each install puts where, `hersir-tui` included.
- [design/terminal.md](../../design/terminal.md): every view, key and colour of the terminal app.
