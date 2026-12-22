# Settings

Where each setting lives, what a backup holds and how to restore one, Hersir Cloud's backups, how Hersir looks, what the screenshot settings do, and what happens when you close its window.

## The tabs

Hersir has no MCP servers tab: the Chief and the agents use your CLI's own MCP servers, tools and logins ([Agent tools](agent-tools.md#mcp-servers)). The agent form has no Tools section either; the Chief's one setting for tools from outside Hersir, Ask for my OK or Auto, is in its agent form.

| Tab | What it holds |
|---|---|
| General | Quit, Updates, the Editor's folders, [Claude Desktop](features/claude-desktop.md), Data: where Hersir keeps your data, and the worktrees of finished cards; and Backups: a folder for copies of your data, how often, how many to keep, Back up now, the backups there and Restore |
| Appearance | The font, text sizes, theme and density, and the glass behind the panels |
| Notifications | A switch for each kind of notification |
| Coding CLIs | Hersir starts the CLIs you already use, with their own settings, MCP servers and logins: the Claude Code program with Detect, and a group per CLI with its accounts (the command you type), Add another account, the CLIs found on this computer with Connect, and other CLIs |
| Defaults | What the Chief, the Coordinators and the agents start on (the account, model and effort), and Per project: each project's own line or Default |
| Runs | The limits: runs at once, memory for agent runs and per run, CPU for agents (with the command that turns on CPU and disk priority when your systemd lacks them), spend, minutes and tool calls per run and per chat answer; Pause all agents, Coordinators watch their boards and the Chief's heartbeat, memory and Ask the Chief first; and Screenshots: what Hersir keeps of agents' screenshots, and the previews' ports |
| Team | The team rules: one short text per team that every Coordinator and the Chief get, at most 3,000 characters, with its count and Save team rules |
| GitHub and Bitbucket | gh and how pushes go, Check connection, and your Bitbucket login |
| Hersir Cloud | Your Hersir Cloud account, its storage and your recovery code, your computers, Cloud Backup with its backups and Restore, Restore from Hersir Cloud, and Use from other devices |

Each feature's doc says which settings it uses: [Updates](install.md#updates), [Backups](#backups), [the Editor's folders](features/editor-and-terminal.md#open-a-folder), [Data](features/board.md#a-worktree-for-every-card), [Notifications](features/chief.md#notifications), [Coding CLIs](features/cli.md), [Defaults](features/cli.md#defaults), [Runs](features/board.md#when-agents-start) and [their limits](features/board.md#runs), [Team](features/chief.md#team-rules), [Screenshots](features/screenshots.md), [Claude Desktop](features/claude-desktop.md), [GitHub and Bitbucket](features/testing.md#review-on-github) and [Hersir Cloud](#hersir-cloud).

## Backups

Settings → General → Backups copies your data to a folder you choose: a USB disk, or a folder that Dropbox or Syncthing keeps. Inside it Hersir makes a folder named `Hersir backups` and backs up there, unless the folder you chose is such a folder already (it holds `gizai-backups.json`). Each change saves at once; a value that can't be saved, like Keep 0, shows why under its field and nothing is saved.

- **What a backup holds:** the database and the files Hersir stores (attachments and screenshots).
- **What it never holds:** keys, passwords and sign-ins, which stay in your system's keychain; nor worktrees, run and chat logs, or the source of an update.
- **What it never does:** change your data, unless you restore a backup ([Restore](#restore)), or remove another computer's backups or one made before a restore.
- **Not encrypted:** whoever can open the folder can read the data in it. A folder that Dropbox, Syncthing or another service keeps gets your data unencrypted, on every device it syncs to (and on Dropbox's servers). Choose such a folder only if you trust it with your data.
- **Several computers can share one folder.** Each adds and removes only its own backups, and the stored files are shared by all of them. The list shows another computer's backups with "from" and its name ("from another computer" when it has none).
- **The format**, file by file, is in [docs/backup-format.md](backup-format.md).

| Setting | Default | Range | What it does |
|---|---|---|---|
| Folder | not set: no backups | a full path to a folder Hersir can write in | Browse… picks it with your system's folder picker, Turn off clears it. A folder that can't be used now (a USB disk that isn't plugged in) shows why under it, and backups wait for it. |
| When | Daily | Daily, Weekly or Only when I ask | Daily and Weekly back up when this computer's newest backup in the folder is a day or a week old. Hersir looks 2 minutes after it starts, then every hour. |
| Also when I quit Hersir completely | off | on or off | Quit Hersir completely backs up first and waits for it, usually a few seconds and at most 5 minutes. Closing the window, logging out and shutting down don't back up. |
| Keep | 10 | 1 to 100 | How many of this computer's backups stay in the folder: after each backup, older ones are removed. One made before a restore is never removed, and neither are other computers' backups. |

Back up now makes one at once, in the background, and shows its step while it runs. It can't be pressed without a folder or while a backup runs. Above it the section shows the last backup with its size (its database file, compressed), when the next one is due, and a backup that failed, in red with its time and why. The list shows each backup in the folder, newest first: its time, why it was made (Daily, Weekly, By hand, On quit or Before a restore), its size (the database and its files), the computer it came from when it is another one, and Restore, or why one can't be restored.

### Restore

Each backup that can be restored has Restore, which can't be pressed while a backup or another restore runs. One that can't be restored, such as one a newer Hersir made or one with missing files, says why instead. Below the list, Restore from another folder… opens your system's folder picker and lists that folder's backups, other computers' too: a USB disk on a new computer, say. Choose the `Hersir backups` folder or the folder it is in.

1. **The question.** Restore says which backup it is (why it was made, its time and its computer) and where today's data goes: the backups folder set above, or else the folder you restore from. Cancel changes nothing.
2. **The steps.** Hersir checks the backup, saves today's data as a backup and copies what the restart needs, in the background, and shows each step here and in the sidebar. You can go on working. Cancel restore stops it. If something is wrong, such as a backup from a newer Hersir or a file that is missing or has changed, the reason shows and your data stays as it is.
3. **Ready.** "Restore ready" and the backup's time show here and in the sidebar's foot, above Usage, with Restart now and Cancel restore. Until the restart today's data keeps working, but what you change is not kept. Restart now stops agents at work first, and asks once more when there are any. Cancel restore removes what was copied, and the next start is a normal one; the backup of today's data stays in its folder.
4. **After the restart.** Hersir shows your data as it was then, and a notice here and in the sidebar says how it went, until Dismiss. Agents are paused: resume them in Settings → Runs. If the restore failed, the notice says why, and Hersir started with today's data.

A restore never touches keys and passwords: they stay as they are on this computer, in your system's keychain. This computer also keeps its own identity and its own settings, such as its programs, the Editor's folders, these backup settings and Runs at once. Everything else comes from the backup, also projects' linked folders and agents' folders: on a new computer, change those that are elsewhere there. [docs/backup-format.md](backup-format.md#restore) has it step by step.

## Hersir Cloud

Settings → Hersir Cloud keeps encrypted backups of your data in Hersir Cloud (`cloud.hersir.dev`), off your computer, so you can restore them on a new one. It needs an account with the Personal plan, €5 a month or €48 a year, VAT included. Its controls save at once; Save settings at the top is for the other tabs. A command that can't be done shows Hersir Cloud's own sentence under its field.

- **Sign in** opens your browser: your password, then your authenticator's code. Cancel stops waiting. **Create an account** opens the account page's sign-up in your browser.
- **Your recovery code.** Hersir encrypts your data on this computer before it leaves, and Hersir Cloud can't read it. After the first sign-in on an account, Hersir shows a recovery code once: copy it or save it as a file, then type its last group to turn Cloud Backup on. This can't be skipped. Only your computers and this code can open your backups: if you lose the code and every computer signed in to Hersir Cloud, nobody can open them, Hersir included. **Make a new recovery code** asks first, then shows the new one the same way; the old one stops working once you type the new one's last group, and keeps working if you leave before that.
- **On another computer** signed in to the same account, type the recovery code to back up this computer too and to see your backups.
- **The account** shows your plan and when it renews, with Account page and Sign out. **Storage** shows what your backups use of 10 GB. When it is full, backups stop until there is room: older backups go after 90 days, or delete some on the account page. When the plan ends, Hersir makes no new cloud backups, and your backups can still be restored for a while (the date shows); Renew on the account page starts it again.
- **Your computers** lists the computers on your account, each with its own sign-in. Remove… signs one out of Hersir Cloud at once: a computer you no longer use, or lost.

**Back up**: Daily backs this computer up to Hersir Cloud once a day, Only when I ask only when you press Back up now, and Also when I quit Hersir completely backs up first when you quit Hersir completely. Each backup is kept 7 days, then one a day up to 90 days.

Back up now makes one at once and shows its step (copying, encrypting, uploading with how much, finishing); it can't be pressed while one runs, when the storage is full or after the plan ended. Above it the section shows the last backup, how much it sent and when the next one is due, and a backup that failed, in red with its time and why. The list shows your backups, newest first: when, why (Daily, On quit, By hand or Before a restore), the computer that made it, its size, and Restore, which works as [a folder's Restore](#restore): it asks first, downloads the backup, checks it, saves today's data and finishes when Hersir restarts.

### Restore from Hersir Cloud

On a new computer: on the first screen, **Restore from Hersir Cloud** under step 1, or Settings → Hersir Cloud while signed out. Three steps: Sign in, Your recovery code (Check says whether it opens your backups), and Pick a backup. Then the restore runs as a folder's does, with Cancel restore, and Restart now when it is ready; after the restart your data is there, and the rest of the first screen's setup is skipped.

### Hersir on your other computers

Work on one computer's projects from another one, for example your PC's from your MacBook. The computer that holds the projects (a host) does the work: its agents, folders and runs stay on it, and Hersir keeps no copies of its data elsewhere. Both need Hersir Cloud with the Personal plan. Every device signed in to your Hersir Cloud account is connected to the others at once: there is nothing to pair.

- **On the host:** Settings → Hersir Cloud → **Use from other devices** is on unless you turn it off; the host must stay on. **Keep PC awake while this is on** keeps it from sleeping while you are signed in (on by default on a computer without a battery). A device of your account can do what you can do on PC, apart from what only PC itself does (the terminal, the editor, folders, accounts, backups and updates). *Board and chat only* is gone for now: it didn't hold, as such a device could still start agents by moving a card or through the Chief. A limited mode comes back with the phone app. **Your devices** lists every other device signed in to your account, with its kind and whether it is connected, online or when it was last seen, each with **Last actions** (what it did here in the last 30 days) and **Remove from account…**, which signs it out of Hersir Cloud and ends its sessions at once. A computer signed out of Hersir Cloud (its sign-in ran out, or you signed out) says **Signed out of Hersir Cloud** there, with **Sign in**; until then your other devices show it offline. While devices are connected the sidebar's foot says so, with **Disconnect**.
- **On the other computer:** Settings → Hersir Cloud starts with **Computers**: a row for each computer, this computer first, with its state ("This computer", "Connected", "Offline since 09:12") and its count of what needs you. **Show** switches the whole window to that computer's projects, board, chats and Settings, and closes Settings; the computer the window shows reads "Shown now". While the window shows another computer, a chip at the top left, beside the menu button, says which ("On PC"); a click on it opens Computers. The Chief's chat there is that computer's Chief ("Chief on PC"). The address keeps the computer beside the page (`?hersir.host=…`), so a link opens on the right one. A computer used only for another one's projects opens on that one.
- **A computer that is off** keeps its row and its projects, grayed with the offline icon, and its chip shows that icon; Show opens the offline page, never its data, with Check again and Tell me when it is back. A page left open when it goes off stays grayed under a band, and anything you try gets "PC is offline." at once: nothing waits to be sent later.
- **Only on the host itself:** the Editor and the Terminal, its folders, its agents' settings, the team rules (Team) and the Settings tabs that run programs or sign in to accounts (General, Coding CLIs, Defaults, Runs, GitHub and Bitbucket, Hersir Cloud): on the other computer they say "Change this on PC" and can't be changed.
- **The same repository twice:** adding a folder whose repository is already a project on another computer says so under the folder, with **Open EUQR on PC**; Create project still makes a separate project here.

## Appearance

- **Font:** one font for the whole app: Atkinson Hyperlegible, JetBrains Mono, Inter, Geist or Hack, all bundled.
- **Text size:** one for the chat, one for the interface, and one for tasks and docs. Reading text grows, headings half as much, and IDs and labels stay put; the chat column gets wider with it.
- **Theme and density**, also with the t and d keys.
- **Background → Glass:** Show the desktop through the sidebar. The window is one flat surface; with this on, the sidebar is see-through and your desktop shows through it, blurred and tinted. The pages, the side panel, menus and drawers stay solid. On by default on macOS (vibrancy) and Windows 11 (Mica). Off by default on Linux, where your desktop's compositor does the blurring: on Hyprland, which blurs see-through windows, you can turn it on. On Windows 10 and on Linux desktops other than Hyprland there is no blur: the checkbox is off and can't be turned on. While your system asks for reduced transparency, the sidebar stays solid and the checkbox keeps its value.

Changes show at once and are kept on this computer.

## Screenshots

Agents take [screenshots of what they built](features/screenshots.md), and the card shows them on its Screenshots tab. Their settings live in three places. A run takes screenshots only when its agent has Hersir's browser and Take screenshots of what it built on, the card's Screenshots before Review is on (until you set it, its project's Screenshots), and the project has a Preview command. Since HT-19 no run gets the browser, so no run takes them for now ([Agent tools](agent-tools.md#the-browser-and-screenshots)).

Each value has a default and a range. A value outside its range is refused when you save, with why, like "Screenshots per run must be from 1 to 30."

### Settings → Runs → Screenshots

What Hersir keeps of the screenshots, for every project, and the ports the projects' previews get.

| Setting | Default | Range | What it does |
|---|---|---|---|
| Screenshots per run | 12 | 1 to 30 | Hersir keeps a run's first ones by file name and says in the run what it left out. The agent is told the limit. |
| Largest screenshot (MB) | 10 | 1 to 50 | A bigger file is left out, and the run says so. |
| Keep per card (sets) | 3 | 1 to 20 | A card keeps its newest sets with pictures. Older sets go, and so do older runs that took none. |
| Delete a finished card's screenshots after (days) | 30 | 0 to 365 | Counted from Done or Cancelled. 0 keeps them. |
| Preview ports | 47100 to 47999 | from 1024 to 65535, the lower port first | A run's preview gets a free port from this range and the nine after it, so the range must hold ten ports for each run at once (Runs → Runs at once): 30 with the default 3. |

Old sets go when Hersir starts and once a day, not the moment a newer set arrives ([Old screenshots go](features/screenshots.md#old-screenshots-go)).

### The project's form → Preview

Each project's own (its page → Edit → Preview): whether its cards get screenshots, the preview that serves a card's branch, and the sizes and themes the agents take.

| Setting | Default | Range | What it does |
|---|---|---|---|
| Screenshots: Take screenshots of this project's screens | on | on or off | Off: agents take none on its cards, except on a card whose own switch is on. |
| Preview command | empty | a command | Serves the card's branch with demo data while an agent that takes screenshots works on it. Empty: no preview, so no screenshots. Hersir runs it with `bash -c` (Git Bash on Windows) in the card's worktree, on a free port in `HERSIR_PREVIEW_PORT` (and `PORT`), with `HERSIR_PREVIEW_DIR` for a throwaway database, never your `.env` one (the `GIZAI_PREVIEW_*` names are set too), and ends it with the run ([The preview](features/screenshots.md#the-preview)). |
| Start time (seconds) | 120 | 10 to 600 | The agent starts once the page answers, or after this long without it, and then takes none. |
| Themes: Both themes, dark and light | off | on or off | On: each changed screen in the first theme, and the card's main screen in the other one too. Off: the theme the page opens in. |
| Sizes | Desktop 1280 × 800 and Mobile 390 × 844 | 1 to 4 sizes, each 320 to 3840 wide and 320 to 2400 high | Each changed screen is taken at every size. A size's name has at most 40 characters. |
| Whole page: The whole length of each page | off | on or off | Off: one window's height at each size. |

For Hersir's own project, use Window 1440 × 900 and Small 900 × 600 (its window's default and smallest size), with both themes on.

### The card's Properties

| Setting | Default | Range | What it does |
|---|---|---|---|
| Screenshots: Screenshots before Review | its project's Screenshots switch | on or off | Off: the card's agents take none. Until you set it, it follows the project's switch; once set, Follow `<project>` under it goes back to that. |

## The window and the tray

Hersir keeps running when you close its window (Super+W on Omarchy, or the X button): the agents, the board check and the chat go on.

- A tray icon (top right in Omarchy's Waybar, the menu bar on macOS) has Open Hersir and Quit Hersir completely.
- Starting Hersir again also brings the window back.
- Settings → Quit quits too, and says how many runs and chat answers it stops.

The sidebar starts closed. The menu button at the top left of every page opens it; Close sidebar at the sidebar's top right closes it. Ctrl+\ (Cmd+\ on macOS) opens and closes it from any page. In a terminal Ctrl+\ stays the shell's. The sidebar stays closed or open after a restart, kept on this computer. Search is Ctrl+K (Cmd+K on macOS), from any page.
