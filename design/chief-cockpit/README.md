# Hersir, trimmed: the Chief chat as cockpit (HT-34)

The design is in Figma, in the file **hersir-slim**, on the page **chat** (node `0:1`):
https://www.figma.com/design/uStrIKa2bSfsop3c9hX3dG/hersir-slim?node-id=0-1

These are the notes for the builders. Nothing in the app changes in this card. It belongs to the plan "Hersir, trimmed"
(HT-1 to HT-34): Hersir keeps its board, its workflow and its agents, and what is around them gets smaller, with one
chat with the Chief as the place where you see what runs and answer what waits. The table and the words below are the
plan's, word for word; the table's last column names the cards that build a frame, or says why a frame isn't built. The
Notes sheet in Figma is from before the plan: where it says something else, or still asks, the plan counts.

## The frames

Figma file `uStrIKa2bSfsop3c9hX3dG`, page "chat". A frame opens with
`https://www.figma.com/design/uStrIKa2bSfsop3c9hX3dG/hersir-slim?node-id=<node with - for :>`. Every frame is
1440 × 900, dark, except frame 13 (light). Project names in the frames are samples.

| # | Frame | Node | Cards |
|---|---|---|---|
| 01 | Chat with the status bar | `15:162` | HT-24, HT-25, HT-29 |
| 02 | Side panel, Projects tab | `15:411` | HT-26 |
| 03 | Side panel, a project opened | `15:688` | HT-26 |
| 04 | Settings · Projects | `17:183` | not built: Hersir has its Projects page |
| 05 | Settings · Coding CLIs | `17:478` | HT-15, HT-32 |
| 06 | Settings · Add a Claude account | `17:745` | HT-15 |
| 07 | Settings · Usage | `17:1059` | not built: Hersir has its Usage page |
| 08 | Settings · General | `17:1324` | not built: Hersir keeps its own General tab |
| 09 | Chat · naming a project with @ | `18:2` | HT-23 |
| 10 | Chat · picking the model | `18:182` | HT-23 |
| 11 | Chat · add menu | `18:416` | not built: today's + menu stays |
| 12 | Chat · a project asks | `18:605` | HT-12, HT-17 |
| 13 | Chat · light | `18:815` | |
| 14 | First run · no projects | `20:163` | HT-25, its status bar only; the first run stays as it is |
| 15 | Settings · Defaults | `25:113` | HT-22 |
| 16 | Chat · a project named | `26:6` | HT-23 |
| 17 | Chat · another model for this request | `26:390` | HT-23 |
| 18 | Chat · changed for this request | `26:202` | HT-23 |
| 19 | Chat · sent on another model | `26:654` | HT-23 |
| 20 | Chat · sidebar open | `41:2` | HT-24 |
| 21 | Chat · the board beside the chat | `42:12` | HT-26 |
| 22 | Chat · a card beside the chat | `42:448` | HT-26 |
| 23 | Board | `41:348` | HT-31 |
| 24 | Chat · a plan becomes cards | `43:2` | HT-29 |
| 25 | Chat · what waits for you | `43:296` | HT-12 |
| 26 | Chat · search | `43:847` | HT-28 |
| 27 | Chat · how far a project is | `43:572` | HT-30 |
| | Status bar · states (sheet) | `18:1122` | HT-25 |
| | Pull request card · states (sheet) | `20:157` | HT-29 |
| | Notes | `18:1135` | |

## The screens in words

### The frame of every chat screen

- **Top bar**, 52 high. Left: the menu button (32 × 32, radius 8, the panel-left icon). Right, in this order: the search
  button, the status bar, the settings button.
- **Conversation**: one column, 760 wide, centred, 18 between messages. A line with the day ("Today") starts each day.
- **Text box** at the bottom: 760 wide, radius 20. Placeholder: "Ask the Chief. @ names a project". Under it one quiet
  row: a Project button, which names a project as @ does, and what the Chief answers on:
  "Chief · C · Claude 2 · Sonnet 5.5 · High".
- No list of chats and no title of a chat anywhere.
- Each part comes with its own card: the menu button with HT-24, the status bar with HT-25, search with HT-28, the row
  under the text box with HT-23. A card builds only its own part.

### Status bar (HT-25; frame 01 and the states sheet)

One rounded bar, 34 high, radius 10, of chips with a hair line between them.

- A running chip: a green dot, the project's name, the CLI's badge (a letter in a small square, C for Claude Code),
  "Opus 5.5 · High", then, quieter, "10 min · 3 cards".
- Any other chip: a dot, the name, and its state in quiet text: "2 to review", "idle".
- The sheet's key names the dots: working, testing (QA Agent), asks you, on hold, in review, idle.
- The sheet's rows, by their titles:
  - "Everyday: work in progress": shop-web running, shop-api "2 to review", hersir "Fable 5.2 · High · 2 h · 1 card",
    website "idle".
  - "Side panel open: names and cards": each chip is the dot, the name and a number.
  - "A project asks: it comes first, in amber": the chip "website · asks" on an amber wash, before the others.
  - "A card is on hold: waiting for you": a red dot and "1 card on hold".
  - "Many projects: idle ones fold": the last chip reads "+5 idle".
  - "Nothing is running": "4 projects · all idle".
  - "No projects yet": one chip, "Add a project".

### Sidebar (HT-24; frame 20)

248 wide, the darker strip colour, a line on its right. Top: the mark and "Hersir", and a Close button. Then, in this
order: WORK (Chat, Tasks, Clients, Projects), PROJECTS with +, TERMINAL, EDITOR ("2 changed"), AGENTS ("3 working":
Team, Chief, then the agents), DOCS, MEMORY, and at the foot Usage, Users, Settings. Chat shows "working" beside it
while an answer runs. No New task, no Search, no Inbox. With the sidebar open the top bar has no menu button.

### Side panel (HT-26; frames 02, 03, 21, 22)

Right of the chat, full height, a line on its left: 420 wide on the Projects tab, 560 on the Board tab and a card's tab.
The chat's column keeps its 760 and the status bar turns compact. Head, 52 high: the tabs (Projects, Board, then one per
opened card) and Close.

- **Projects tab** (02): a block per project.
  - A project that works: dot, name, "working · 10 min"; the CLI's badge and "Opus 5.5 · High"; its active cards as rows
    (id, title in one line, the column as a chip, the agent's two-letter badge: FE, BE, QA); and one quiet line with the
    newest step: "Frontend Agent · WEB-41 · Edit: src/components/Header.tsx".
  - A project with work to review: "2 to review", and rows with the pull request's number and the chip Review.
  - An idle project: "idle", its model, and one line: "4 cards in Backlog · nothing in progress".
  - Foot, 44 high: "Today 1 h 42 min · 1.2M tokens" and the link Usage.
- **A project opened** (03): its block grows. Under the card rows: the card's branch (`hersir/web-41-dark-mode-switch`)
  and the live log, a line per step with its time, newest last: "09:52:07 Read: src/theme/tokens.css", with the agent's
  own words between the steps. Foot of the block: "WEB-41 · Frontend Agent · run 1 · 84k tokens" and Stop.
- **Board tab** (21): today's Board tab under a head: a project select, "9 cards open · 3 running", and the link
  "Open the board".
- **Card tab** (22): today's Card tab (crumb, title; for a card in Review the Pull request block and QA's verdict first;
  the fields; acceptance criteria with "6 of 6"; comments; runs). New: the field "Ran on"
  ("C · Claude 2 · Opus 5.5 · High"), "Time" ("38 min · 212k tokens"), and a foot, 53 high: Comment, Send back, Move to,
  and Merge as the primary button. The Pull request block reads "#212 · Open · +182 −40 · Show changes" and
  "Ready to merge into main: the checks passed."

### Waiting for you (HT-12; frames 25 and 12)

Blocks in the chat's column: 760 wide, radius 14, padding 12 and 14, a line around them. Each has a head line, the card
("SITE-44 · Tidy the footer links"), the text, and a row of buttons.

- **Question**: "website asks" · the question in full · the ready answers as buttons ("Delete the pages",
  "Keep them, take the links out") · quiet: "or type your own answer below".
- **Run this for me**: "shop-api asks you to run a command" · the command in a monospace box
  (`sudo apt install libpq-dev`) · quiet: "Agents can't run sudo. Hersir never runs it for you." · Open in terminal, and
  "Done, continue" as the primary button.
- **Card to review**: "shop-api is ready for your review" · "API-41 · QA passed · 38 min" · the card's title ·
  "#212 · +182 −40 · 6 files" · "All 6 acceptance criteria pass." · Open card, Send back, and Merge as the primary
  button.
- **Permission** (frame 12): "The Frontend Agent wants to run a command for WEB-41" · the command in a monospace box ·
  quiet: "Asked by your CLI's own rules. Hersir adds none." · Deny, Always allow, and Allow as the primary button.
- Above the text box a pill, 30 high: "3 waiting for you", then "1 of 3" with an up and a down arrow.

### Another model for one request (HT-23; frames 09, 10, 16 to 19)

Typing @ opens a list of projects, then cards. For each project named in the message, the row under the text box shows
"website · runs on · C · Claude · Opus 5.5 · High". A click opens a menu with Account, Model and Effort, the current
ones ticked, and "Back to the project's default". A changed row is in the accent colour and ends with "this request".
After sending, the note under the Chief's answer reads
"SITE-51 made in website · Pricing page with three plans · Opus 5.5 · High, this card only".

### Cards made (HT-29; frame 24)

One block, radius 14. Head: "24 cards made in shop-web" and, quieter, "3 running · 3 in To do · 18 in Backlog". Rows:
the order number, the id, the title in one line, the agent's badge once it runs, "after WEB-52, WEB-54" in quiet text
when it builds on cards, and the column as a chip. Foot: "Show all 24", "3 run at once", and Open on the board. (The
frame also shows Pause and Change the order: not in this plan.)

### Pull request rows (HT-29; frame 01 and the sheet)

One box, a row per pull request: the title with its number ("Retry webhook deliveries with back-off #212"), under it
"hersir/retry-webhooks → main · QA passed", and at the right "+182 −40", "6 files" and the state as a chip. The sheet
shows the states: Open, Checks running, Checks failed, Merged, Draft.

### Search (HT-28; frame 26)

A dimmed veil over the page and a panel, 680 wide, 64 from the top, centred. Its field holds the query, with Esc at the
right. Under it the scopes as chips with counts (Everything, Messages 12, Cards 3, Pull requests 1, Files 4) and, at the
right, "All projects". Hits in groups, each under a small heading (MESSAGES, CARDS, PULL REQUESTS): a message shows who
wrote it, when ("Today 09:41", "3 Dec") and the line with the match marked; a card its id, title and column; a pull
request its number, title and state. Foot: "↑↓ to move · Enter shows it in the chat · Esc closes" and
"2,318 messages searched, also the ones not loaded".

### Progress (HT-30; frame 27)

A block, radius 14. Head: "shop-web", "working · 4 h 12 min", the CLI's badge, "Claude 2", "Opus 5.5 · High". A strip,
one part per column, as wide as its share, with a legend under it: Done 9, Review 1, Testing 2, In progress 3, To do 3,
Backlog 6. Then the running cards, a row each: the agent's badge, id and title, the newest step
("Edit: src/checkout/Shipping.tsx"), the time ("12 min"). Foot:
"3.4M tokens today · QA sent 2 cards back · nothing waits for you" and Open on the board.

### Board (HT-31; frame 23)

Today's Tasks page. Top bar: the menu button, "Board", a project select ("All projects"), Board | List, and at the right
what every top bar has. Columns 192 wide, each with its count and "Auto" where it is. At the bottom the chat's text box,
with the placeholder "Ask the Chief about the board. @ names a project or a card".

### Settings (HT-15, HT-22, HT-32; frames 05, 06, 15)

The frames show five tabs of an earlier design. Hersir keeps its own tabs (HT-32); only these three pages are built from
the frames.

- **Coding CLIs** (05). Intro: "Hersir starts the CLIs you already use, with their own settings, MCP servers and logins.
  Add an account to run work on a second sign-in of the same CLI." A group per CLI Hersir supports: its badge, name,
  version ("claude 2.1.341") and "Connected". In it a row per account: the name ("Claude", "Claude 2"), "default" on one
  of them, the command (`claude`, `claude2`), and what runs on it ("The Chief · 2 projects"). Under the rows:
  "Add another Claude account". A CLI that is installed but unused shows "Found on this computer" and Connect. (The
  frame lists more CLIs than Hersir supports; leave those out.)
- **Add a Claude account** (06): a dialog with two fields, Name ("Claude Work") and "Command you type" (`claude-work`).
  Hint: "What you type in a terminal to start Claude Code on that account: an alias, a function or a script. Hersir runs
  it through your own shell and tries it once before saving." Buttons: Cancel, Add account.
- **Defaults** (15). Intro: "What the Chief and the agents start on. They use your coding CLI's own settings, MCP
  servers and logins; here you only pick the account, model and effort. At the text box you can pick something else for
  one request." A table, Who / Runs on / Model / Effort, with two rows: "The Chief"
  ("Answers you and hands out the work.") and "Agents" ("The agents that work the cards on the board."). Under it
  "Per project": a row per project with one select, whose first choice reads "Default · Claude 2 · Opus 5.5 · High", and
  the line "Default follows the agents' line above".
