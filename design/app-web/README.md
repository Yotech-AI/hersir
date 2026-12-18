# app.hersir.dev at a computer's width (HT-132)

The web version of the desktop app, in a computer's browser, in the hersir.dev (Website 3) look that HT-129 set for
the phone, with room for Teams. Nothing in the app changes in this card: Jefsev reviews this design first, then the
build cards at the end get made.

The screens are in Figma, file **Giz-AI**, page **app.hersir.dev at a computer's width (HT-132)** (`689:2`), next to
HT-129's page for the phone (`664:2`): https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI?node-id=689-2. A
frame's link is the page's link with the frame's id, `:` written as `-`.

It builds on:

- **HT-129**: its tokens, words and parts, and its map of the desktop app on the web (*The desktop app on the web* in
  `design/pwa-2/README.md`, on HT-129's branch; Figma page `664:2`).
- **Decision 0004** (Jefsev, 18 Dec): app.hersir.dev is the one place for people; the API and sign-in stay on
  cloud.hersir.dev. Account, Devices, and Plan and billing are places of the app. Password, two-step sign-in and
  Delete account stay on cloud.hersir.dev, and the app links there.
- **Decision 0005** (Jefsev, 18 Dec): Hersir Cloud Teams goes ahead, option B of `docs/research/hersir-cloud-teams.md`.
  HT-134 draws its screens; this design leaves their places, as the research's 5.1 sketches.

## What is drawn

| The card asks for | Frames |
|---|---|
| 1. The page for a visitor, not signed in | V1 |
| 2. Sign-in and pairing at this width, with cloud.hersir.dev's pages in the app's look | A2 and A3 (on cloud.hersir.dev), P1 to P3 |
| 3. The app's frame, close to the desktop app's, with one switcher | Every app frame; F1 (the switcher open), F2 (a workspace chosen) |
| 4. What is built, and step 1 | C4 and C5 (the chat with its blocks), W2 (Waiting for you), B1 (the board), B2 (a card's page) |
| 5. Account, Devices, and Plan and billing; Settings and Sign out | AC1, DV1, PB1, PB2, S1 |
| 6. What stays on the desktop | B2, one line under Runs |

A screen keeps HT-129's id where it is the same screen at a computer's width (this A2 is the phone's A2, and so on).
V1, F1 and F2 are new.

## The frame

```
+------------------------+-------------------------------------------------------------+
| [H] Hersir        [||] | Tasks  (* HT v)          [lock] Read-only here. Ask the ... |  top bar, 52
| [ PC              <> ] |                                                             |
|  Search        Ctrl K  |  Backlog 5   To do 4   In progress 2   Testing 1   ...      |
|                        |  +--------+  +--------+  +--------+                         |
|  Chat                  |  | HT-141 |  | HT-138 |  | HT-131 |                         |
|  Waiting for you   * 3 |  | ...    |  | ...    |  | * Fron |                         |
|  Tasks                 |  +--------+  +--------+  +--------+                         |
|  Clients         later |                                                             |
|  Projects        later |                                                             |
|  Usage           later |                                                             |
|  Projects              |                                                             |
|   * HT  * GA  * EUQR   |                                                             |
|------------------------|                                                             |
|  Account               |                                                             |
|  Devices               |                                                             |
|  Plan and billing      |                                                             |
|  Settings              |                                                             |
+------------------------+-------------------------------------------------------------+
   sidebar, 248                main area: the rest
```

- **The sidebar** is 248 wide (the desktop's `size-side`) and the window's full height, on `raised`, with one 1 px
  `line` on its right. From the top: the mark and **Hersir** with Close sidebar; the **switcher**; **Search** with its
  shortcut; the places; the projects; and at its foot, over a `line`, what is yours: Account, Devices, Plan and
  billing, Settings. Rows are 34 high, 14 px words (Meta) beside 18 px icons; the current place sits on `raised-2`.
- **The top bar** is 52 high (the desktop's `size-topbar`), on `page`, with no line under it: the place's title on the
  left, its one or two actions on the right.
- **The main area** takes the rest. From 1280 to 1440 the 160 px go to the main area: the board's six columns widen,
  the chat stays a 720 column in the middle, and pages keep their column of at most 640 on the left. The sidebar stays
  248.

### The places, against HT-129's map

| In the sidebar | On the desktop | Here | HT-129's step |
|---|---|---|---|
| The switcher | The head's chip for another computer (HT-43) | The computer this browser talks to, or a workspace (F1, F2) | Built for computers; workspaces come with Teams phase 1 |
| Search, Ctrl K | The palette | Chats and cards | Built for chats; cards with step 1 |
| Chat | Chat | C4, C5 | Built |
| Waiting for you, with its count | In the chat | W2 | Built (a place of its own since HT-129) |
| Tasks | Tasks | B1, B2 | Step 1 |
| Clients, Projects, Usage | The same pages (Usage in the foot) | Marked *later*, not clickable | Step 5 |
| Projects (the section) | A project's page | That project's board; its page in step 5 | Step 1 |
| Account, Devices, Plan and billing | cloud.hersir.dev's account page | AC1, DV1, PB1, PB2 | Step 2 |
| Settings | The Settings window | S1: this browser's notifications, appearance, Sign out | In part, with the built chat |

Not in the sidebar: Editor, Terminal, Agents and Team, Memory, Docs and Users. They stay on the desktop (HT-129's map
says why for each). They are left out rather than shown grey: a row that never opens is noise, and what a card has on
the computer is named on the card's page (B2).

### The switcher, and room for Teams

**F1** opens the switcher: one menu with **Your computers** (PC, checked; MacBook, *Asleep since 08:12* with a hollow
ring) and **Workspaces** (Yotech with the chip *Owner*, Kade with *Viewer*), then **Add a computer**, which opens P1.

- Picking a computer gives the sidebar of F1 and every app frame: that computer's chat, Waiting for you, Tasks and
  projects, over the relay, end to end, as the chat works now.
- Picking a workspace gives **F2**'s sidebar: Tasks, the workspace's shared projects, and a **Workspace** section with
  **Members**, **Audit log** and **Plan and seats**, marked *later*. These are the places HT-134 draws. *Plan and
  seats* is named apart from your own *Plan and billing* in the foot, so the two plans don't read as one.
- A workspace's mark is its first letter in a square with a hairline; a computer's is its icon. A role is a plain chip
  (research 5.1).
- F2's main area is the shared HT board, read-only, as Teams phase 2 shows it from Hersir Cloud. A teammate's running
  agent says whose it is (*Frontend for Ben · 12 min*, research 5.1). Its line says *Read-only for now.* without *Ask
  the Chief*: the Chief belongs to a computer, not to a workspace.

## The screens

18 screens, each drawn four times. The 1440 × 900 frames are the 1280 × 800 ones resized: they show what stretches
and what stays. The light frames are the dark ones with the three collections (Website 3, YoTech brand 2027, and
`GizAi colour` for `live`) set to Light, as on HT-129's page.

| | Screen | 1280 dark | 1440 dark | 1280 light | 1440 light |
|---|---|---|---|---|---|
| V1 | The page for a visitor, not signed in | `691:169` | `696:1913` | `696:1938` | `696:1963` |
| A2 | Sign in, on cloud.hersir.dev | `691:207` | `696:1988` | `696:2022` | `696:2056` |
| A3 | Authenticator code, on cloud.hersir.dev | `691:251` | `696:2090` | `696:2116` | `696:2142` |
| P1 | Pick a computer | `692:196` | `696:2168` | `696:2198` | `696:2228` |
| P2 | Check the numbers on PC | `692:236` | `696:2258` | `696:2293` | `696:2328` |
| P3 | Paired, and Hersir on the phone too | `692:277` | `696:2363` | `696:2379` | `696:2395` |
| F1 | The switcher open: your computers and workspaces | `693:588` | `696:2411` | `696:2485` | `696:2559` |
| F2 | A workspace chosen: places for Members, Audit log and Plan and seats | `694:1071` | `696:2633` | `696:2686` | `696:2739` |
| C4 | Chat, a card and a pull request | `693:216` | `696:2792` | `696:2834` | `696:2876` |
| C5 | Chat, the Chief asks and a permission question | `693:407` | `696:2918` | `696:2951` | `696:2984` |
| W2 | Waiting for you, one item open | `694:655` | `696:3017` | `696:3061` | `696:3105` |
| B1 | Board, read-only, every column | `694:838` | `696:3149` | `696:3202` | `696:3255` |
| B2 | A card's page, read-only, and what stays on PC | `695:1096` | `696:3308` | `696:3364` | `696:3420` |
| AC1 | Account | `695:1292` | `696:3476` | `696:3525` | `696:3574` |
| DV1 | Devices | `696:1367` | `696:3623` | `696:3678` | `696:3733` |
| PB1 | Plan and billing, no plan | `698:6545` | `698:6694` | `698:6710` | `698:6726` |
| PB2 | Plan and billing, active | `696:1566` | `696:3788` | `696:3811` | `696:3834` |
| S1 | Settings, with Sign out | `696:1724` | `696:3857` | `696:3911` | `696:3965` |

**The parts**, in **Parts (computer width, dark)** (`689:5`) at the top of the page:

- **Sidebar/Computer** (`690:2`) and **Sidebar/Workspace** (`690:174`). A frame marks its place by setting that row's
  State to Current.
- **Nav row** (`689:218`): State Default, Current, Later; properties Label, Icon (swap), Count and Count value (the
  gold count on Waiting for you).
- **Project row** (`689:219`): a project's dot and name.
- **Board card** (`689:244`): Line None, Working (`live`), Needs you (`needs`), Passed (`success`); properties ID,
  Title, Line.
- **Icons**: one set drawn from lucide's shapes, at 16, 18 and 20 px, each with a 1.5 px stroke, as HT-129's.

HT-129's parts are used as they are: **Logo/Hersir** (`649:16`), **Button** (`649:40`), **Button/Continue with
Google** (`649:41`) and **Composer** (`665:39`, set to 720 wide).

**Annotations** (Dev Mode) on the 1280 dark frames say what a builder needs: B1's read-only line, B2's line for what
stays on PC and its Properties, F1's menu, F2's and C4's sidebars, P3's QR code and V1's download link.

## What differs from the phone, and why

1. **A sidebar instead of the Places bar and the side menu.** On the phone the text box comes first and three places
   are one tap away. At a computer's width every place fits at once, and the desktop app already has a sidebar:
   someone who knows it finds Chat, Tasks and the projects where they are.
2. **Tasks, not Board**, the desktop's word for the place; the page shows the board (open point 2).
3. **The board shows every column side by side.** The phone shows one column at a time, under tabs.
4. **Waiting for you shows the list and the open item side by side.** The phone opens an item on a screen of its own.
5. **A card's page has its Properties in a pane on the right**, as on the desktop. *Ask the Chief about HT-131* is a
   button in the top bar, not a text box at the foot.
6. **Account, Devices, and Plan and billing are rows in the sidebar's foot**, not rows inside Settings (the phone's
   S1). Settings keeps this browser's notifications, appearance and Sign out.
7. **A question's answers sit in one row**: Allow, Always allow, Deny. On the phone Deny sits under the other two.
8. **Sign-in starts on the visitor's page**: A1's two buttons are on V1, so there is no separate first screen. No Add
   to Home Screen.
9. **Pairing uses the width.** P2 shows what PC asks next to the two numbers, so you know what to look for on the other
   screen. P3 offers a QR code that opens app.hersir.dev on your phone.
10. **Smaller targets.** Sidebar rows are 34 high with 14 px words and 18 px icons, as a pointer needs less than a
    finger (the phone's 44). Messages and page text stay Body 16, and no text is under 13. The icons are the same set
    at the same 1.5 px stroke.

## What differs from the desktop app, and why

1. **HT-129's look**: Inter, the website's colours and radii, and section labels in sentence case, where the desktop
   sets them in capitals. The places, their order and their icons are the desktop's.
2. **The sidebar is open at the start.** The desktop starts with it closed (A9) to give the chat the room. On the web
   the sidebar is how you reach the board and your account, and at 1280 there is room for both. It closes with the
   same button (open point 1).
3. **No rows for what stays on the desktop** (Editor, Terminal, Agents and Team, Memory, Docs, Users), and no **+** to
   make a project: nothing is made from the web before step 3.
4. **The foot holds Account, Devices, Plan and billing, and Settings** instead of Usage, Memory, Users and Settings.
   Usage moves up to the later places, so the foot holds only what is yours.
5. **Read-only**: no drag and no menus that write. A lock and one line in the top bar say so.

## What stays on the desktop

Drawn once, on the card's page (B2), under **Runs**: a monitor icon and one line in `text-3`:

> The run's log, the worktree and the editor are on PC. Open HT-131 in Hersir there.

The same rule holds for every such thing:

- One line, where the thing would be, naming the computer.
- Only words: no path, branch, command output, port, key or token.
- What the computer sends while it is on (a run's state, *Frontend is working · 12 min*) shows like everything else.
  While it is asleep the switcher says so with the hollow ring, and the chat has HT-129's band (*PC is asleep since
  14:05. The Chief answers when it wakes.*).

## The look

HT-129's tokens (its *Colours* table), with no new colours. Where each sits at this width:

- `page`: the main area and its top bar. `raised`: the sidebar, the chat's blocks, the board's cards, Settings'
  groups, fields. `raised-2`: the current place, the switcher, a command, the selected item in Waiting for you.
  `float`: the switcher's menu and PC's question in P2, with **App/shadow-pop**. `line`: the sidebar's right edge, the
  foot's top, the Properties pane's left edge, the list's right edge in W2, hairlines.
- `accent`: primary buttons, a switch that is on, the check on the current computer, links (`accent-text`).
- `live` (teal), only for an agent working now: *Working · 12 s*, *Frontend is working*, *QA is working*, *Frontend
  for Ben*.
- `needs` (gold), only for "needs you": Waiting for you's count, *The Chief asks*, a permission question, *Needs you*
  on a card, the dots in Waiting for you.
- `success`: a computer that is on, checks passed, a run ready for testing, a plan that is active. A hollow `text-3`
  ring: asleep, no plan.
- Project dots: HT `yt/orange`, GA `project/shop-api`, EUQR `project/website`. No project is teal.
- Type, HT-129's styles: Hero 34 (V1 only), Title 22 (a heading inside a page), Label 16 (top bar titles, buttons),
  Body 16 (messages, rows, text), Meta 14 (sidebar rows, the board's card titles, second lines), Mono 13 (ids, commands).
- Icons: 18 in the sidebar, 20 in Settings' groups and pairing's rows, 16 for chevrons, links out and the lock.

Kept on purpose, from the list of UI smells: the board's cards and the chat's blocks are boxes, because each is a thing
you act on; Settings' groups are boxes, as HT-129 keeps them. *On* shows only where computers are listed next to one
that is asleep (P1, DV1), never in the switcher. The QR code is a drawing, not a working code.

## Words that are new at this width

| Where | Words |
|---|---|
| V1 | **Hersir in your browser.** Chat with the Chief on your computer, answer what waits for you and read its boards, from any browser. It needs Hersir running on one of your computers: the agents work there, and this page talks to it. *Use the account your computer signs in with. You sign in on cloud.hersir.dev and come back here.* No Hersir on a computer yet? **Get it at hersir.dev/download** |
| P1 | The one you pick asks to add **this browser** (the phone's words, with *browser* for *phone*) |
| P2 | **Add this browser on PC.** On PC, Hersir shows: **Add Chrome on Windows?** A browser signed in as you@example.com asks to use Hersir on PC. Add it only if it shows the same two numbers. **Not this one**, **Add** |
| P3 | **PC added this browser.** **Hersir on your phone too.** Scan this with your phone's camera to open app.hersir.dev there, then sign in with the same account. |
| The sidebar | *later*; Search, Ctrl K; Workspace; Plan and seats |
| B1 | Read-only here. Ask the Chief to move or change a card. (F2, a workspace: Read-only for now.) |
| B2 | The run's log, the worktree and the editor are on PC. Open HT-131 in Hersir there. |
| S1 | Tell me in this browser when; Like the computer; **Sign out of this browser**; This browser forgets PC and MacBook. To use them here again, sign in and pair each one. |
| PB2 | Stripe's page opens; you come back here after. |

## Not drawn at this width, and why

- **HT-129's other sign-in and pairing states** (A4 to A16, P4 to P6): the same centred column as A2, A3 and P1, with
  HT-129's words. Only the column's width is new (400 for forms, 480 for P1).
- **The chat's other states** (the phone's C1 to C3 and C6 to C10): the same 720 column as C4 and C5. Earlier chats
  opens from the chat's top bar into the main area.
- **PB3 to PB9**: PB1's and PB2's column with HT-129's words. Upgrade's sheet (PB6) becomes a dialog in the middle of
  the page.
- **N1 and S2**: S1 holds N1's switches and S2's words.
- **Teams' own screens** (HT-134), **the later steps' screens** (the build cards below) and a **prototype**.

## Open points for Jefsev

1. **The sidebar open or closed at the start.** The desktop starts closed (A9). Proposed: open on the web, for the
   reasons above.
2. **Tasks or Board.** Proposed: *Tasks* here, the desktop's word. The phone's Places bar has no labels, but its top
   bar says *Board*; one word for both widths is cleaner, so pick one and the other follows.
3. **Ctrl K in a browser.** Chrome and Firefox use it for the address bar's search; the web app takes it only while
   the page has the focus, as Slack, Linear and GitHub do. On a Mac the hint says ⌘K.
4. **P3's QR code opens app.hersir.dev and nothing more.** Proposed: no sign-in by QR code, so a code on someone's
   screen can never sign another person in.
5. **Waiting for you on the desktop.** The web has it as a place of its own (HT-129). If the desktop gets one too, the
   two sidebars match row for row.

## Proposed build cards (not made)

Per step of HT-129's map (*The desktop app on the web*). Each builds on HT-129's card 1 (the PWA's tokens, type and
icons) and goes with the phone's card named, so the two widths are built together.

**Built: the chat and Waiting for you**

1. **The web app's frame at a computer's width**: the sidebar with the desktop's places in their order, the later ones
   marked *later*; the switcher for your computers; Search; the foot (Account, Devices, Plan and billing, Settings);
   the top bar; and the width at which the phone's Places bar and side menu give way to the sidebar (`src/web/*`, the
   web build's styles; reuse the desktop's `Sidebar.tsx` parts where they fit). Every app frame, F1. With HT-129's
   card 5.
2. **Sign-in and pairing at a computer's width**: A1's buttons on the visitor's page, PC's question next to the two
   numbers, the QR code for the phone (V1, A2, A3, P1 to P3). With HT-129's cards 2 and 3.
3. **The chat at a computer's width**: the 720 column, the blocks with their answers in one row, Earlier chats in the
   top bar (C4, C5). With HT-129's cards 6 and 8.
4. **Waiting for you, the list and the open item side by side** (W2). With HT-129's card 9.

**Step 1: the board and a card's page, read-only**

5. **The board, read-only, every column**: the desktop's `Board.tsx` in the web build with no drag and no menus that
   write, the project picker and the read-only line (B1). With HT-129's card 11.
6. **A card's page, read-only**: its text, state, runs, comments and Properties; *Ask the Chief about* the card; the
   one line for what stays on the computer (B2). With HT-129's card 11.

**Step 2: Account, Devices, and Plan and billing**

7. **Account, Devices, and Plan and billing in the sidebar's foot**: Hersir Cloud's API from the web app, Stripe's
   Checkout and portal, and links out to cloud.hersir.dev for sign-in and security (AC1, DV1, PB1, PB2). With
   HT-129's card 12 and Teams phase 1.
8. **Settings in the browser**: this browser's notifications per kind, appearance, and Sign out that says what it
   forgets (S1). With HT-129's cards 4 and 13.

**Step 3: writing on the board**

9. **Move to, Comment, a card's text and who it is for**, on the board and a card's page; the read-only line goes.

**Step 4: Run and Stop**

10. **Run and Stop on a card's page** (the computer starts or stops the agent), and a run's output, live.

**Step 5: the later places**

11. **Projects, a project's Overview and Time tracking, Clients and Usage, read-only**: their rows lose *later*.

**With Teams** (HT-134 draws these first)

12. **Workspaces in the switcher and a workspace's sidebar** (F1, F2): its shared projects' board from Hersir Cloud,
    then Members, Audit log, and Plan and seats.
