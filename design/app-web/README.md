# app.hersir.dev at a computer's width (HT-132), round 2

The web version of the desktop app, in a computer's browser, with room for Teams. Nothing in the app changes in this
card: Jefsev reviews this design first, then the build cards at the end get made.

**Round 2** starts from today's desktop app. Jefsev on round 1 (18 Dec): *"Design is not good enough. We spend some
time on Hersir trimmed to improve the Chat UI, kanban board and more. Make sure the design for the web feels the same.
Also do a 1390 width not only 1280."* So every web screen here is the desktop's own screen, made of the desktop's own
parts, with only what the web needs changed. Round 1's frames are gone from the page.

The screens are in Figma, file **Giz-AI**, page **app.hersir.dev at a computer's width (HT-132)** (`689:2`):
https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI?node-id=689-2. A frame's link is the page's link with the
frame's id, `:` written as `-`.

It builds on:

- **Today's desktop app**: its screenshots in [`desktop-now/`](desktop-now/) (below).
- **HT-129**: its map of the desktop app on the web (*The desktop app on the web* in `design/pwa-2/README.md`), its
  sign-in and pairing flow, and its words. Where HT-129's phone look and the desktop app differ at a computer's width,
  the desktop app wins.
- **Decision 0004** (Jefsev, 18 Dec): app.hersir.dev is the one place for people; the API and sign-in stay on
  cloud.hersir.dev. Account, Devices, and Plan and billing are screens of the app. Password, two-step sign-in and
  Delete account stay on cloud.hersir.dev, and the app links there.
- **Decision 0005** (Jefsev, 18 Dec): Hersir Cloud Teams goes ahead, option B of `docs/research/hersir-cloud-teams.md`.
  HT-134 draws its screens; this design leaves their places, as the research's 5.1 sketches.

## How the frames are made

Each frame is the desktop app's own screen, not a drawing of it:

1. The desktop UI runs in a browser with its fake backend (`npm run browser`, GA-185: the demo data's fixtures), in
   headless Chromium, at 1280 × 800, 1390 × 868 and 1440 × 900, in the desktop's dark and light themes.
2. The chat gets made-up messages, blocks and Waiting for you on top of the fixtures (the Chief, a pull request row,
   cards made, the Chief asks, a permission question, cards to review), so every block the card names is on screen.
3. The web's changes are made on that screen with the desktop's own classes and tokens: the switcher, *later*, the
   read-only lines, the line for what stays on PC, the Settings window's Account, Devices and Plan and billing, and the
   pages for sign-in and pairing on the desktop's first-start frame (onboarding).
4. The screen is converted into editable Figma layers (text, frames, vectors; no pictures of the UI).
   The converter put each app screen's top bar just outside a parent that clips; in every frame it was moved up
   one level so it shows, where the desktop has it.

So spacing, type sizes, controls, the sidebar, the chat's status bar, side panel, blocks and text box, the board and a
card's page are the desktop's to the pixel. The frames are plain layers, not instances of library parts: the parts are
the desktop's React components, and the build cards reuse those, not a Figma copy. The light frames are the same
screens in the desktop's light theme.

## Today's desktop app

Taken with `scripts/shot-cage.sh` in a headless cage (never on Jefsev's screen), on the demo data with prep_chats' and
prep_review_block's additions (the Chief's question, two cards to review with their pull requests), each at 1280 × 800,
1390 × 868 and 1440 × 900 (file names end in the size). The window's title bar is cage's.

| Screenshot | What it shows |
|---|---|
| `chat-waiting-*.png` | The chat with the Chief, the sidebar closed (A9): the Chief asks, Waiting for you with the cards to review and their pull requests, the pill, the text box and the row under it, the status bar |
| `chat-side-panel-*.png` | The chat with its side panel open on Projects |
| `chat-search-*.png` | The chat's search (Ctrl K) |
| `sidebar-open-*.png` | The sidebar open: Work, Projects, Terminal, Editor, Agents, Docs, and the foot |
| `board-*.png` | A project's board, every column, with the sidebar open |
| `board-sidebar-closed-*.png` | The same board with the sidebar closed |
| `card-page-*.png` | A card's page: its text, Agent run, comments, and Properties |
| `settings-*.png` | The Settings window over the chat |
| `chat-waiting-light-1280x800.png`, `board-light-1280x800.png` | The chat and the board in light |

Not in a screenshot: a permission question and cards made, because they come from a live run and from a Chief's
answer that made cards, which the demo data has neither of. The web frames show both from their components
(`WaitingForYou.tsx`, `ChatBlocks.tsx`), as the desktop draws them.

## The frames

20 screens, each at three widths in dark and light: 120 frames. On the page, a row per width and theme (1280 dark,
1390 dark, 1440 dark, 1280 light, 1390 light, 1440 light), a column per screen, in the order of the table.

| Screen | 1280 dark | 1390 dark | 1440 dark | 1280 light | 1390 light | 1440 light |
|---|---|---|---|---|---|---|
| V1 The page for a visitor, not signed in | `711:7053` | `711:17215` | `711:27373` | `711:37533` | `711:47695` | `711:57853` |
| A2 Sign in, on cloud.hersir.dev | `711:7120` | `711:17282` | `711:27440` | `711:37600` | `711:47762` | `711:57920` |
| A3 Authenticator code, on cloud.hersir.dev | `711:7183` | `711:17345` | `711:27503` | `711:37663` | `711:47825` | `711:57983` |
| P1 Pick a computer | `711:7228` | `711:17390` | `711:27548` | `711:37708` | `711:47870` | `711:58028` |
| P2 Check the numbers on PC | `711:7295` | `711:17457` | `711:27615` | `711:37775` | `711:47937` | `711:58095` |
| P3 Paired, and Hersir on the phone too | `711:7364` | `711:17526` | `711:27684` | `711:37844` | `711:48006` | `711:58164` |
| F1 The switcher open: your computers and workspaces | `711:7591` | `711:17753` | `711:27911` | `711:38071` | `711:48233` | `711:58391` |
| F2 A workspace chosen: places for Members, Audit log and Plan and seats | `711:8384` | `711:18546` | `711:28704` | `711:38864` | `711:49026` | `711:59184` |
| C4 Chat, cards made and a pull request | `711:8820` | `711:18982` | `711:29140` | `711:39300` | `711:49462` | `711:59620` |
| C5 Chat, the Chief asks and a permission question | `711:9461` | `711:19623` | `711:29781` | `711:39941` | `711:50103` | `711:60261` |
| C6 Chat with a card open beside it, read-only | `711:10102` | `711:20264` | `711:30422` | `711:40582` | `711:50744` | `711:60902` |
| C7 Search | `711:11032` | `711:21190` | `711:31350` | `711:41512` | `711:51670` | `711:61830` |
| W2 Waiting for you, at the end of the chat | `711:11912` | `711:22070` | `711:32230` | `711:42392` | `711:52550` | `711:62710` |
| B1 Board, read-only, every column | `711:12644` | `711:22802` | `711:32962` | `711:43124` | `711:53282` | `711:63442` |
| B2 A card's page, read-only, and what stays on PC | `711:13069` | `711:23227` | `711:33387` | `711:43549` | `711:53707` | `711:63867` |
| AC1 Account | `711:13357` | `711:23515` | `711:33675` | `711:43837` | `711:53995` | `711:64155` |
| DV1 Devices | `711:14153` | `711:24311` | `711:34471` | `711:44633` | `711:54791` | `711:64951` |
| PB1 Plan and billing, no plan | `711:14956` | `711:25114` | `711:35274` | `711:45436` | `711:55594` | `711:65754` |
| PB2 Plan and billing, active | `711:15688` | `711:25846` | `711:36006` | `711:46168` | `711:56326` | `711:66486` |
| S1 Settings: notifications in this browser | `711:16457` | `711:26615` | `711:36775` | `711:46937` | `711:57095` | `711:67255` |

## Each screen, against the desktop

### V1 The page for a visitor, not signed in

| | |
|---|---|
| Follows | The desktop's first start (onboarding): its top row with the logo and one column, 560 wide |
| Differs on the web | Our words: *Hersir in your browser*, that it needs Hersir running on a computer, Continue with Google or email, and *Get it at hersir.dev/download*. The progress bars and Skip setup go: there are no steps yet. Why: a visitor needs one plain page before sign-in, and the first-start frame is the desktop's own page without a sidebar |

### A2 Sign in and A3 Authenticator code, on cloud.hersir.dev

| | |
|---|---|
| Follows | The same first-start frame, with the desktop's fields and buttons |
| Differs on the web | It is cloud.hersir.dev's page (decision 0004), drawn in the app's look: its domain at the top right, Continue with Google first (HT-129), then email and password; A3 the six-digit code. Why: sign-in stays on cloud.hersir.dev, but it should not feel like another product |

### P1 Pick a computer, P2 Check the numbers on PC, P3 Paired

| | |
|---|---|
| Follows | The first-start frame; the computer rows are Settings → Hersir Cloud → Computers (`host-row`) |
| Differs on the web | HT-129's pairing at a computer's width: P2 shows the two numbers and, beside them, what PC asks (*Add Chrome on Windows?*), so you know what to look for there; P3 offers a QR code that opens app.hersir.dev on your phone. Why: the width has room to show both sides of the check at once |

### F1 The switcher open: your computers and workspaces

| | |
|---|---|
| Follows | The chat with the sidebar open (`sidebar-open-*.png`); the switcher is the desktop's HostChip (*On PC*, HT-43) with a chevron, its menu the desktop's popover (`.pop`) |
| Differs on the web | The chip is always there and opens one menu: Your computers (PC, checked; MacBook, asleep with a hollow ring), Workspaces (Yotech, *Owner*; Kade Logistics, *Viewer*), Add a computer. The sidebar has only what the web has (see *The sidebar* below). Why: on the web you always look at one computer or one workspace (research 5.1) |

### F2 A workspace chosen

| | |
|---|---|
| Follows | The board with the sidebar open (`board-*.png`) |
| Differs on the web | The switcher says *Yotech*. The sidebar: Tasks, the shared projects, and a **Workspace** section with **Members**, **Audit log** and **Plan and seats**, marked *later*: HT-134's places. No text box and no Ask the Chief: the Chief belongs to a computer. The row under the board: *Read-only for now. Cards change on the computers that share them.* |

### C4 Chat, cards made and a pull request

| | |
|---|---|
| Follows | The chat (`chat-waiting-*.png`), sidebar closed (A9), with its status bar and the row under the text box |
| Differs on the web | Only the switcher beside the menu button, as the desktop's HostChip sits there with the sidebar closed. The blocks are the desktop's: the pull request rows (HT-29, HT-40), the linked cards, *4 cards made in GFW* (HT-29) |

### C5 Chat, the Chief asks and a permission question

| | |
|---|---|
| Follows | `chat-waiting-*.png` |
| Differs on the web | Nothing but the switcher: the Chief asks (with *Type your own answer*), Waiting for you with *Backend Agent asks to run a command* (Deny, Always allow, Allow, HT-19) and *Ready for review* (Send back, Merge), the pill *3 waiting for you* |

### C6 Chat with a card open beside it

| | |
|---|---|
| Follows | `chat-side-panel-*.png`: the side panel, here on GFW-2's Card tab (GA-297) |
| Differs on the web | Read-only but for what the chat can already do: no Push branch, Comment, Move to or Show changes; Send back and Merge stay, as in Waiting for you. Why: writing on a card comes with step 3 |

### C7 Search

| | |
|---|---|
| Follows | `chat-search-*.png`: the desktop's search (Ctrl K), with its scopes |
| Differs on the web | Nothing. In a browser Ctrl K is taken only while the page has the focus (round 1's open point 3) |

### W2 Waiting for you, at the end of the chat

| | |
|---|---|
| Follows | `chat-waiting-*.png` with the sidebar open (`sidebar-open-*.png`) |
| Differs on the web | Waiting for you is where the desktop has it: at the end of the chat, with the pill above the text box, not a place of its own (round 1's open point 5, which the desktop settles). The sidebar is the web's |

### B1 Board, read-only, every column

| | |
|---|---|
| Follows | `board-*.png` |
| Differs on the web | The row under the text box says *Read-only here. Ask the Chief to move or change a card.*, with a lock, where the desktop says what @ does. No drag and no menus that write. Ask the Chief about the board stays: the chat is built. Why: one line where you would act, and the way to act |

### B2 A card's page, read-only, and what stays on PC

| | |
|---|---|
| Follows | `card-page-*.png` |
| Differs on the web | No Edit, Add files, Add a card, Comment, Changes or Screenshots tab. **Agent run** keeps what PC sends (*Backend Agent is working · 12 min*, teal: an agent at work) and, under it, the one line for what stays on the computer. The top bar gets *Ask the Chief about KADE-1* |

### AC1 Account, DV1 Devices, PB1 and PB2 Plan and billing, S1 Notifications

| | |
|---|---|
| Follows | `settings-*.png`: the Settings window, its search, its groups and sections (`form-section`, `field`), Settings → Hersir Cloud's Computers rows |
| Differs on the web | The window's groups are the web's: **Account** (Account, Devices, Plan and billing), **Settings** (Appearance, Notifications), Usage *later*. Account has the profile, *Sign-in and security* with links out to cloud.hersir.dev (Password, Two-step sign-in, Delete account), and *Sign out of this browser*. Devices lists your computers and your browsers and phones. Plan and billing shows Hersir Personal, no plan (Upgrade) or active (Manage billing, invoices). S1 is this browser's notifications. Why: on the desktop what is yours sits in this window, and decision 0004 makes these screens of the app |

## The sidebar

```
+--------------------------+
| H Hersir   [On PC v] [|] |  the head: the switcher, Close sidebar
|                          |
| WORK                     |
|  Chat                    |
|  Tasks                   |
|  Clients           later |
|  Projects          later |
|                          |
| PROJECTS                 |
|  * Groene Fiets webshop  |
|  * Kade portal           |
|                          |
|--------------------------|
|  Usage             later |
|  Account                 |
|  Settings                |
+--------------------------+
```

The desktop's sidebar, rows, section labels, widths and icons, with:

| On the desktop | On the web | Why |
|---|---|---|
| The head: the mark, Hersir, Close sidebar; *On PC* only on another computer | The switcher (*On PC* ⌄, or *Yotech* ⌄) always there, beside Close sidebar, and beside the menu button while the sidebar is closed | You always look at one computer or one workspace |
| Work: Chat, Tasks, Clients, Projects | The same; Clients and Projects say *later* and don't open | HT-129's map: step 5 |
| Projects, with + | The same, without + | Nothing is made from the web before step 3 |
| Terminal, Editor, Agents, Docs | Left out | They stay on the desktop (HT-129's map says why for each); a row that never opens is noise |
| The foot: Usage, Memory, Users, Settings | Usage (*later*), Account, Settings | Memory and Users stay on the desktop; Account opens the Settings window at Account |
| A workspace | Tasks, its shared projects, and Workspace: Members, Audit log, Plan and seats, *later* | HT-134's places; *Plan and seats* is named apart from your own Plan and billing |

The sidebar starts closed, as on the desktop (A9; round 1's open point 1, which the desktop settles). With it closed
the switcher stays beside the menu button.

### The places, against HT-129's map

| Place | Here | HT-129's step |
|---|---|---|
| The switcher | Every app frame; F1, F2 | Built for computers; workspaces come with Teams phase 1 |
| Search, Ctrl K | C7 | Built for chats; cards with step 1 |
| Chat | C4 to C7 | Built |
| Waiting for you | The end of the chat and the pill (C5, W2) | Built |
| Tasks | B1, B2 | Step 1 |
| Clients, Projects, Usage | *later* | Step 5 |
| Projects (the section) | That project's board | Step 1 |
| Account, Devices, Plan and billing | AC1, DV1, PB1, PB2 | Step 2 |
| Settings | S1: this browser's notifications; Appearance | In part, with the built chat |

## What stays on the desktop

Drawn once, on the card's page (B2), under **Agent run**: a monitor icon and one line in `text-2`:

> The run's log, the worktree and the editor are on PC. Open KADE-1 in Hersir there.

The same rule holds for every such thing:

- One line, where the thing would be, naming the computer.
- Only words: no path, branch, command output, port, key or token.
- What the computer sends while it is on (*Backend Agent is working · 12 min*) shows like everything else. While it is
  asleep the switcher says so with the hollow ring, and the chat has HT-129's band (*PC is asleep since 14:05. The
  Chief answers when it wakes.*).

## The look

The desktop's own: its tokens (`design/tokens.json`, `src/styles/tokens.css`), Atkinson Hyperlegible Next and Mono, its
radii and sizes, dark first with the blue accent, and its light theme. No new colours. The few things the web adds
(the switcher's menu rows, *later*, the read-only line, the line for what stays on PC, the numbers in P2, the QR code)
use the desktop's tokens and classes.

- `live` (teal) only for an agent working now: *working* on a board card, the card page's *Backend Agent is working*.
- `needs` (gold) only for what needs you: the status bar's *asks*, Waiting for you, *The Chief asks*.
- Projects keep a colour of their own with a dot: Groene Fiets webshop orange, Kade portal pink. None is teal or gold.

**This differs from the phone.** HT-145 gave the web build HT-129's tokens (`src/web/web-tokens.css`: Inter, the
website's colours and radii), which the shared parts take on the phone. At a computer's width the desktop wins, so the
build card for the frame (card 1 below) loads the desktop's tokens and fonts above the phone's width and keeps
`web-tokens.css` for the phone.

Kept on purpose, from the list of UI smells: the board's cards, the chat's blocks, the Settings window and its groups
are boxes, because they are the desktop's and each is a thing you act on. The section labels in capitals (WORK,
PROJECTS) are the desktop's. *On* and *Active* show only where computers or plans are listed next to ones that aren't.
The QR code is a drawing, not a working code.

Not kept, for the build to fix: at 1280 wide with the sidebar open, the board's toolbar is full, and in B1 the
status bar's first project (Groene Fiets webshop) is cut at the right edge. The desktop has the same layout; its
screenshot fits only because the demo names are short (*Shop 2 · +2 idle*, `desktop-now/board-1280x800.png`).
The status bar already folds other projects into *+N*; it should also end a long first name with an ellipsis.
At 1390 and 1440 it fits.

## Words that are new at this width

| Where | Words |
|---|---|
| V1 | **Hersir in your browser.** Chat with the Chief on your computer, answer what waits for you and read your boards, from any browser. It needs Hersir running on one of your computers: the agents work there, and this page talks to it. Use the account your computer signs in with. You sign in on cloud.hersir.dev and come back here. No Hersir on a computer yet? **Get it at hersir.dev/download** |
| A2, A3 | **Sign in to Hersir.** Hersir web asks to sign in. You go back to app.hersir.dev after. **Two-step sign-in.** Type the 6-digit code your authenticator app shows for Hersir. |
| P1 | The one you pick asks to add **this browser**. A computer that sleeps can't answer. Wake it, or pick another one. |
| P2 | **Add this browser on PC.** On PC, Hersir shows: **Add Chrome on Windows?** A browser signed in as you@example.com asks to use Hersir on PC. Add it only if it shows the same two numbers. **Not this one**, **Add** |
| P3 | **PC added this browser.** **Hersir on your phone too.** Scan this with your phone's camera to open app.hersir.dev there, then sign in with the same account. |
| The switcher | Your computers; Workspaces; Add a computer; *later* |
| F2 | Workspace; Members; Audit log; Plan and seats; Read-only for now. Cards change on the computers that share them. |
| B1 | Read-only here. Ask the Chief to move or change a card. |
| B2 | The run's log, the worktree and the editor are on PC. Open KADE-1 in Hersir there. Ask the Chief about KADE-1 |
| AC1 | Sign-in and security: these stay on cloud.hersir.dev: the app only links there. **Sign out of this browser**: This browser forgets PC and MacBook. To use them here again, sign in and pair each one. |
| PB1, PB2 | Hersir Personal; No plan; Active; Upgrade; Manage billing; Stripe's page opens; you come back here after. |
| S1 | Tell me in this browser when; Only while this browser runs. |

## Round 1's open points, taken

| Open point | Taken as |
|---|---|
| 1. The sidebar open or closed at the start | Closed, as the desktop (A9) |
| 2. Tasks or Board | As the desktop: *Tasks* in the sidebar, *Board* as the page's title |
| 3. Ctrl K in a browser | Taken while the page has the focus, as proposed; ⌘K on a Mac |
| 4. P3's QR code | It opens app.hersir.dev and nothing more, as proposed: no sign-in by QR code |
| 5. Waiting for you on the desktop | As the desktop: at the end of the chat with the pill, not a place of its own |

## Not drawn at this width, and why

- **HT-129's other sign-in and pairing states** (A4 to A16, P4 to P6): the same first-start column with HT-129's words.
- **The chat's other states**: the desktop's, as they are. Earlier chats open from the chat as on the desktop.
- **PB3 to PB9**: PB1's and PB2's section with HT-129's words; Upgrade's sheet becomes a dialog over the window.
- **Appearance**: the desktop's tab as it is (theme, sizes).
- **Teams' own screens** (HT-134), **the later steps' screens** (the build cards below) and a **prototype**.

## Proposed build cards (not made)

Per step of HT-129's map (*The desktop app on the web*). Each reuses the desktop's components as they are.

**Built: the chat and Waiting for you**

1. **The web app's frame at a computer's width**: the desktop's sidebar and its toolbar in the web build, with only
   the web's places (*later* where HT-129's map says so), the switcher in the head (computers now, workspaces with
   Teams), the foot (Usage *later*, Account, Settings); the desktop's tokens and fonts above the phone's width, the
   phone keeping `web-tokens.css`; the status bar ends a long project name with an ellipsis (it is cut at 1280
   in B1 today). Every app frame, F1.
2. **Sign-in and pairing at a computer's width** on the desktop's first-start frame: the visitor's page, PC's question
   beside the two numbers, the QR code for the phone (V1, A2, A3, P1 to P3). With HT-129's cards 2 and 3.
3. **The chat at a computer's width as on the desktop**: its status bar, the side panel with a card read-only (no
   Push branch, Comment, Move to), the blocks, search (C4 to C7, W2).

**Step 1: the board and a card's page, read-only**

4. **The board, read-only**: the desktop's board in the web build with no drag and no menus that write, the read-only
   line under the text box (B1).
5. **A card's page, read-only**: no Edit, Add files, Comment, Changes or Screenshots; Agent run with what PC sends and
   the one line for what stays on the computer; *Ask the Chief about* the card (B2).

**Step 2: Account, Devices, and Plan and billing**

6. **The Settings window on the web**: Account (links out to cloud.hersir.dev, Sign out of this browser), Devices, and
   Plan and billing with Stripe's Checkout and portal; Appearance and Notifications (AC1, DV1, PB1, PB2, S1). With
   HT-129's card 12 and Teams phase 1.

**Step 3: writing on the board**

7. **Move to, Comment, a card's text and who it is for**, on the board, a card's page and the side panel; the
   read-only line goes.

**Step 4: Run and Stop**

8. **Run and Stop on a card's page** (the computer starts or stops the agent), and a run's output, live.

**Step 5: the later places**

9. **Projects, a project's Overview and Time tracking, Clients and Usage, read-only**: their rows lose *later*.

**With Teams** (HT-134 draws these first)

10. **Workspaces in the switcher and a workspace's sidebar** (F1, F2): its shared projects' board from Hersir Cloud,
    then Members, Audit log, and Plan and seats.
