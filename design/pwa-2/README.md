# Hersir on the phone, round 2 (HT-129)

app.hersir.dev on a phone, designed again in the look of hersir.dev (Website 3). Nothing in the app changes in this
card: Jefsev reviews this design first, then the fixes get planned as cards (the list is at the end).

The screens are in Figma, file **Giz-AI**, page **Hersir on the phone, round 2 (HT-129)**:
https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI (the page's node and every frame's are in *The screens*).

## What's wrong now

Found by running the PWA as it is on main (78b090f0), headless: `web_host` (the browser tests' harness: a fake Hersir
Cloud and a computer called PC with its Chief on the fake Claude Code), the PWA built twice (`npm run build:web`, once
signed in with the harness's device, once without), and a script that walks it as a new user in Chromium at 375 × 812
with an iPhone's Safari as its browser. What a script can't do (a real keyboard, a real iPhone's Home Screen) comes
from reading the code, and says so.

### Sign-in and pairing: 10 screens and two trips to the computer

Every step from opening app.hersir.dev to the first message, as the walk went:

| # | Where | What the person does | Words on screen |
|---|---|---|---|
| 1 | S1 (`screens.tsx` `SignIn`) | Taps **Sign in** | Sign in to Hersir Cloud. *See and work on your computers' projects from this phone: their boards, cards and chats.* |
| 2 | cloud.hersir.dev | Types email and password, **Sign in** | Hersir Cloud's own page, its own look |
| 3 | cloud.hersir.dev | Types the authenticator's code, **Continue** | Your authenticator's code |
| 4 | cloud.hersir.dev | **Sign in Hersir web?**: accepts (Passport's consent, `signin.ts` step 1) | |
| 5 | S3 (`PairStart`) | Walks to the computer: Settings → Hersir Cloud → Use from other devices → Add a device | Pair with a computer, three numbered steps |
| 6 | S3 | Scans the QR with the camera, or types the code | `HP-06H8-K8TS-0HT7-VEY6-QA2X-821S-9JH3-QDM6-3F63-7V1J` |
| 7 | S4 (`PairWait`) | Walks back to the computer and clicks Add there; may rename the phone | Accept this phone on PC: it asks 'Add iPhone (Safari) to PC?' and what it may do. |
| 8 | S4 | Taps **Open PC's board** | Paired with PC |
| 9 | S5 (`AddToHomeScreen`, iPhone in Safari) | Taps **Not now** | Add Hersir to your Home Screen |
| 10 | The chat (`PhoneChat`) | Writes the first message | Ask Chief. It can add clients, projects and tasks, set up agents… |

Where a person gets stuck, and why:

1. **S1 promises what isn't there.** "Their boards, cards and chats", and after pairing **Open PC's board**: both open
   only the chat; a card's link says *Open this on a computer* (`PhoneOnComputer.tsx`). The words come from GA-321,
   before HT-10 cut the PWA down to the chat (`screens.tsx` lines 172 and 261). *Fix:* the board comes back, read-only
   (B1, B2), and the words say what opens.
2. **Signing in leaves the app.** Steps 2 to 4 are Hersir Cloud's pages in Hersir Cloud's look, and step 4 asks a
   question nobody expects (*Sign in Hersir web?*) about Hersir's own app. No Google, and *No account yet?* sends the
   person to another site with a plan's name in the sentence. *Fix:* **Continue with Google** first, email second
   (A1); cloud.hersir.dev's sign-in pages drawn in the app's look (A2 to A4); Hersir web is Hersir Cloud's own client,
   so it skips Passport's consent (`skipsAuthorization` for a first-party client): step 4 goes.
3. **The pairing code can't be typed.** 40 characters after `HP-` (`pairing.ts` `CODE_CHARS`), in groups of four, on a
   phone keyboard, within 5 minutes; one wrong character says *That pairing code has a typing mistake*. *Fix:* the
   phone is already signed in to the same account as the computer, so it lists the account's computers and asks the
   one you pick (P1); the code goes.
4. **Two trips to the computer.** Once to open Add a device four levels deep in its Settings, once to click Add. The
   steps name a path through menus the person has to find on the other screen. *Fix:* the computer asks by itself as
   soon as the phone picks it (Hersir there shows *Add iPhone to PC?* with two numbers); one click there (P2).
5. **Words that are no longer true.** *…and what it may do* (S4): since 1 December a pairing has no choice of what a
   phone may do (`web_host.rs` says so). *Open PC's board* opens the chat. *Fix:* P2's words.
6. **The phone's name is asked mid-pairing** (S4's field, sent with the join): a choice nobody came to make. *Fix:* the
   name is made from the browser (`deviceName`, as now) and changed in Devices (DV1).
7. **Add to Home Screen interrupts after pairing** (S5, `main.ts` `opened`), on iPhone in Safari, before the first
   message. To check on a real iPhone: whether the Home Screen app starts with what the Safari tab stored; if not,
   the person signs in and pairs a second time there. *Fix:* the hint is on the sign-in screen, before anything is
   stored (A1's last line, I1), and never between pairing and the chat.
8. **Sign out costs every pairing** (*You pair it again with each computer after you sign in*, `WebSettings.tsx`), and
   so does a token that ran out (`main.ts` `signOut` forgets the device). *Fix:* a token that ran out keeps the
   computers (A5, *coming back*); only Sign out forgets them, and its sheet says so (S2).

### The chat

1. **Your message vanishes when you send it.** The box empties and the message shows only once the computer has stored
   it and told the phone (`useChat` reads the computer's list); over the relay that is a round trip. The walk's
   screenshot 250 ms after Send shows an empty chat with *Working · 0 s* and nothing of what was sent. *Fix:* the
   message shows at once, under it *Sending…* until the computer has it (C3).
2. **The empty chat speaks to a computer.** *It can add clients, projects and tasks, set up agents, write docs…* and
   the suggestions *Add a client*, *Plan a project*, *Set up my team* (`lib/chat.ts` `SUGGESTIONS`) are the desktop's
   first-day tasks. *Fix:* three questions a phone is for: what needs me, what runs, what changed today (C1).
3. **While an answer comes in** the hint becomes *Message the Chief. It reads it at its next step* (two lines at 375),
   Send turns into a teal **Stop** (teal is for an agent at work, not for a button), and the camera, photos and files
   row stays under the box. *Fix:* the status line has the live dot; Stop is a plain round button where Send was (C3).
4. **The keyboard leaves little room.** `useVisualViewport` keeps the box above the keyboard (good), but the
   *1 waiting for you · 1 of 1* pill, the box and the attach row stay too: on an 812-high phone with the keyboard up
   about 260 px of chat are left (read from `app.css`'s phone rules; a headless browser has no keyboard). *Fix:* one
   **+** for files, the pill becomes the Waiting tab's count, and the tab bar hides while you type (C2).
5. **Offline hides the chat.** Without network the whole chat is swapped for *No connection* (`WebApp.tsx` line 75):
   what was on screen and the draft can't be seen. *Fix:* the chat stays, a band says *No connection*, and a message
   written meanwhile waits on the phone with **Cancel** until it can go (C6).
6. **Reconnecting starts the chat again.** A new session draws the chat anew (`WebApp.tsx`, `DrawerHost`'s key with the
   session's epoch): the place you scrolled to is gone. *Fix:* the list stays and takes what changed.
7. **Earlier chats hide at the top.** The only way in is a link above the chat's first message: in a long chat you
   scroll to its start to find it, and its list has no search on the phone. *Fix:* a button for Earlier chats in the
   chat's top bar, and a search field over the list (C8).
8. **Blocks are the desktop's.** The Chief's question numbers its answers (*1 Yes*: the desktop's keys, no use on a
   phone) and sits in a blue box; a card's chip opens *Open this on a computer*; the permission question's three
   buttons sit in one row. *Fix:* answers as full-width buttons without numbers, the permission question's three
   stacked (Allow first), a card's block opens its read-only page (C4, C5).
9. **What waits for you is a pill above the box** (*1 waiting for you · 1 of 1* with up and down), a 44-high row that
   pushes the chat up, and the only way to see the list. *Fix:* **Waiting for you** is a place of its own with its
   count on the tab bar (W1 to W3); in the chat a waiting block stays where it was asked.
10. **The computer chip is the only menu.** The top bar's left holds the computer's initials; its menu mixes *YOUR
    COMPUTERS* (capitals), Pair with a computer, Chat and Settings. *Fix:* a tab bar (Chat, Waiting, Board, Settings);
    the computer's name and dot in the top bar switch computers, with room beside it for a workspace later.

## The look

The PWA takes hersir.dev's tokens (the website's `src/styles/global.css`, `--yt-*` and `--color-*`; Figma collections
**YoTech brand 2027** and **Website 3**), light and dark, and adds two of the app's own that the website has no word
for: `live` and `live-soft`. In Figma every colour on the new page is bound to those variables (the app's two from the
GizAi colour collection); the light frames are the dark ones with the three collections set to Light.

### Colours

| PWA role | From | Dark | Light | Use |
|---|---|---|---|---|
| `page` | yt/white (bg/page) | `#0f1114` | `#ffffff` | The screen; the top bar and the tab bar sit on it, no fill of their own |
| `raised` | yt/cream (bg/raised) | `#1a1e23` | `#f7f7f1` | Your messages, blocks, rows' groups, fields, the text box, secondary buttons |
| `raised-2` | bg/raised-2 | `#23282e` | `#e9e7e1` | A command or code inside a block, a pressed row, the selected tab's pill |
| `float` | yt/surface | `#23282e` | `#ffffff` | Sheets and the menu, with `--yt-shadow` |
| `line` | color/line-2 | `#ffffff1f` | `#1316191a` | Hairlines between rows, a sheet's top edge |
| `text` | yt/ink | `#f5f5f2` | `#131619` | Text and titles |
| `text-2` | yt/text | `#b4bac0` | `#4d545b` | Second lines, the Chief's tool lines, hints |
| `text-3` | `--yt-subtle-text` | `#8a9096` | `#6b7178` | Times, the quietest text (AA on page and raised) |
| `accent` | yt/blue (accent/fill) | `#2563eb` | `#2563eb` | Primary buttons and Send; `on-accent` yt/on-colour `#ffffff` |
| `accent-text` | color/accent-text | `#93b4fb` | `#2563eb` | Links, the current tab's label, the focus ring |
| `needs` | color/amber (state/amber) | `#e0a352` | `#9a5800` | Needs you: Waiting for you's count, the Chief asks, a permission question, On hold |
| `needs-soft` | color/amber-tint | `#e0a35229` | `#9a58001a` | Behind the count on the tab bar |
| `live` | the app's `live` | `#2fd3c6` | `#0b7d73` | An agent working now: the status line's dot, a card's working line |
| `live-soft` | the app's `live-soft` | `#2fd3c621` | `#0b7d731a` | Behind a card's working line |
| `success` | color/green (state/green) | `#7cc8a4` | `#187a4b` | Done, checks passed, a computer that is on |
| `danger` | color/red (state/red) | `#f08b80` | `#b42d29` | Failed, Deny, Sign out, errors |
| `danger-fill` | yt/red | `#dc2626` | `#dc2626` | The one destructive button in a sheet (Sign out) |

**Every status shown by colour has a dot** (8 px, before its word): `live` working now, `needs` needs you, `success`
on or done, `danger` failed, and a hollow `text-3` ring for asleep or offline, which has no colour of its own.

### Type

Inter, as the website's YT styles, and Geist Mono for ids, codes and commands; Geist Bold for the name beside the mark.
No text under 13 px.

| Style | From | Size / line | Weight | Use |
|---|---|---|---|---|
| Hero | YT/H3 | 34 / 1.14, −2.5% | 600 | The sign-in screen's title only |
| Title | YT/Title | 22 / 1.3, −2% | 600 | A screen's title: Waiting for you, Settings, a card's title |
| Body | YT/Body/M | 16 / 1.5, −0.8% | 400 | Messages, text, fields (16, so Safari doesn't zoom into a field) |
| Label | YT/Label/L | 16 / 1.25, −1.2% | 600 | Buttons, row names, the top bar's title |
| Meta | YT/Label/M | 14 / 1.4, −0.6% | 500 | Second lines, tabs, hints, times |
| Mono | YT/Mono | 13 / 1.4, +4% | 500 | `HT-129`, commands, the numbers to check |
| Logo | YT/Logo | 20 / 1, −3% | Geist 700 | **Hersir** beside the longboat H in yt/blue |

### Radius, spacing, sizes

- Radius: `radius/full` (999) for buttons, fields, the text box, chips and the tab pill; `radius/xl` (16) for blocks,
  bubbles and a sheet's top; `radius/lg` (12) for a code box and a row's pressed state.
- Spacing: `space/1` to `space/8` (4, 8, 12, 16, 24, 32, 48, 64). 16 from the screen's sides, 12 between blocks, 24
  between groups.
- Buttons: the website's two heights, 52 (a screen's main action, full width) and 42 (a row's or a sheet's smaller
  ones). Every tap target is at least 44.
- Bars: the top bar 52 under the phone's status bar; the tab bar 56 over the home indicator; both on `page`, no fill.

### Where Website 3 and Hersir's rules clash, and what this design chose

1. **No teal on the website.** Hersir's teal means one thing, an agent at work now, so the PWA takes the app's `live`
   and `live-soft` as they are. The website's project colour shop-web (`#5cc2d6`) is teal: projects in the PWA keep
   the colours the computer gives them, and none is drawn teal.
2. **Gold is the website's amber.** color/amber is the app's `needs` in dark exactly, and in light a hair off (`#9a5800`
   against the app's `#995900`): the PWA takes the website's.
3. **Primary is blue, not ink.** The website's YT/Button/Primary is an ink pill (black in light, white in dark).
   Hersir's rule is a blue accent and dark first, where a white pill would glare: primary is accent/fill (yt/blue)
   with white text, secondary the website's cream pill.
4. **Inter, not Atkinson Hyperlegible.** AGENTS.md names Atkinson Hyperlegible Next for the app; the card asks for the
   website's type, so the PWA is in Inter. Changing back is one font token at the same sizes, if Jefsev wants the PWA
   to read as the desktop app.
5. **No mono labels over headings, no 3D blocks.** The website's `YtLabel` (capitals in Geist Mono) and `block-3d` are
   for its pages; on the app's screens headings are sentence case (GA-321's *YOUR COMPUTERS* and *NOTIFICATIONS* go),
   and the website keeps its app figures flat too.
6. **Connected is `success`**, as GA-317 decided: green with its dot, never teal.

## The desktop app on the web

What each place of the desktop app is in app.hersir.dev on a phone: now, in this design, and later.

| The desktop app | Now on the phone | In this design | Later |
|---|---|---|---|
| The chat with the Chief | Full screen, the only place | The Chat tab (C1 to C7) | |
| Earlier chats | A link above the first message | A button in the chat's top bar, with search (C8) | |
| Waiting for you | A pill above the text box | The Waiting tab, its count on the tab (W1 to W3) | |
| A permission question (Allow, Always allow, Deny) | In the chat, one row of buttons | In the chat and in Waiting, stacked (C5, W2) | |
| The board | *Open this on a computer* | The Board tab: a project's columns, read-only (B1) | Move to, from a card's page |
| A card's page | *Open this on a computer* | Title, text, column, runs, comments, read-only; Ask the Chief about it (B2) | Comment, Run, Stop |
| A run's output | Not there | The run's last lines on the card's page | Full screen, live |
| Search | Not on the phone | Earlier chats' search field | Cards and messages |
| Projects, clients | Not there | The Board tab's project picker | |
| Settings: notifications, this phone | One page | Settings → Notifications (N1) | |
| Settings: appearance | Follows the computer's choice | Settings → Appearance: dark, light or the phone's | |
| Account (email, password, two-step sign-in, Google) | cloud.hersir.dev's account page | Settings → Account (AC1) | Delete the account |
| Devices (this phone, the computers, other phones) | One line in Settings | Settings → Devices (DV1) | |
| Plan and billing | cloud.hersir.dev | Settings → Plan and billing (PB1) | Change the plan |
| Hersir Cloud's sign-in pages | Hersir Cloud's own look | The app's look (A2 to A4) | |
| Team, agents, Memory, Docs, Usage, the Editor | Not there | Not there: a computer's | |

## The screens

Every screen is drawn four times: 375 × 812 and 430 × 932, dark and light. The 430 frames are the 375 ones resized:
they show what stretches (everything across, the chat down) and what stays (bars, rows, buttons, sheets). The light
frames are the dark ones with the three collections (Website 3, YoTech brand 2027, and GizAi colour for `live`) set to
Light. Page `649:2`: https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI?node-id=649-2. A frame's link is the
page's with its id, `:` written as `-`.

| | Screen | 375 dark | 430 dark | 375 light | 430 light |
|---|---|---|---|---|---|
| A1 | Sign in, first time | `650:2` | `653:1451` | `653:3820` | `653:5176` |
| A2 | Email and password, on cloud.hersir.dev | `650:41` | `653:1470` | `653:3839` | `653:5195` |
| A3 | Authenticator code | `650:94` | `653:1502` | `653:3871` | `653:5227` |
| A4 | Wrong code | `650:139` | `653:1532` | `653:3901` | `653:5257` |
| A5 | Coming back, sign-in ran out | `650:193` | `653:1571` | `653:3940` | `653:5296` |
| A6 | Signed out | `650:244` | `653:1602` | `653:3971` | `653:5327` |
| P1 | Pick a computer | `650:277` | `653:1615` | `653:3984` | `653:5340` |
| P2 | Check the numbers on PC | `650:326` | `653:1653` | `653:4022` | `653:5378` |
| P3 | Paired | `650:367` | `653:1681` | `653:4050` | `653:5406` |
| P4 | Failed, PC said no | `650:393` | `653:1696` | `653:4065` | `653:5421` |
| P5 | Expired, no answer | `650:421` | `653:1712` | `653:4081` | `653:5437` |
| P6 | Computer asleep or offline | `650:448` | `653:1727` | `653:4096` | `653:5452` |
| C1 | Chat, empty | `651:184` | `653:1761` | `653:4130` | `653:5486` |
| C2 | Chat, writing with the keyboard up | `651:262` | `653:1796` | `653:4165` | `653:5521` |
| C3 | Chat, answer coming in | `651:371` | `653:1826` | `653:4195` | `653:5551` |
| C4 | Chat, a card and a pull request | `651:458` | `653:1873` | `653:4242` | `653:5598` |
| C5 | Chat, the Chief asks and a permission question | `651:556` | `653:1930` | `653:4299` | `653:5655` |
| C6 | Chat, the phone offline | `651:650` | `653:1978` | `653:4347` | `653:5703` |
| C7 | Chat, the computer asleep | `651:737` | `653:2025` | `653:4394` | `653:5750` |
| C8 | Earlier chats | `651:823` | `653:2071` | `653:4440` | `653:5796` |
| W1 | Waiting for you, the list | `652:553` | `653:2127` | `653:4496` | `653:5852` |
| W2 | Waiting for you, one item open | `652:638` | `653:2172` | `653:4541` | `653:5897` |
| W3 | Waiting for you, answered | `652:712` | `653:2203` | `653:4572` | `653:5928` |
| B1 | Board, a project's columns | `652:797` | `653:2248` | `653:4617` | `653:5973` |
| B2 | Board, a card's page | `652:895` | `653:2306` | `653:4675` | `653:6031` |
| I1 | Add to Home Screen, iPhone | `653:757` | `653:2371` | `653:4740` | `653:6096` |
| N1 | Notifications | `653:808` | `653:2408` | `653:4777` | `653:6133` |
| S1 | Settings | `653:918` | `653:2477` | `653:4846` | `653:6202` |
| S2 | Sign out, the sheet | `653:1035` | `653:2554` | `653:4923` | `653:6279` |
| AC1 | Account | `653:1165` | `653:2641` | `653:5010` | `653:6366` |
| DV1 | Devices | `653:1251` | `653:2687` | `653:5056` | `653:6412` |
| PB1 | Plan and billing | `653:1362` | `653:2758` | `653:5127` | `653:6483` |

The parts the frames are built from, in **Parts (dark)** (`649:3`) at the top of the page: **Phone/Status bar**
(`649:4`), **Phone/Home indicator** (`649:14`), **Logo/Hersir** (`649:16`, the longboat H in yt/blue and Hersir in
YT/Logo), **Button** (`649:40`: Kind Primary, Secondary, Deny, Danger, Quiet; Size L 52 and S 42; the Label property),
**Button/Continue with Google** (`649:41`), **Phone/Keyboard** (`649:48`) and **Tab bar** (`649:243`: Active Chat,
Waiting, Board, Settings; hide *Badge* when nothing waits).

What the frames show that isn't a screen of its own:

- **The top bar** is the computer's name with its dot (`success` on, hollow ring asleep or unknown) and a chevron: it
  switches computers. Its left half is all it takes, so a workspace can sit beside it later. The chat's top bar has one
  button on the right, Earlier chats (C8).
- **The tab bar** (Chat, Waiting, Board, Settings) is on every place but sign-in, pairing and a sheet, and hides while
  the keyboard is up (C2). Waiting's count is `needs` with its dot.
- **Blocks** in the chat (C4, C5) are `raised` with radius 16; a command is `raised-2` in Geist Mono. Answers are full
  width, without numbers; the permission question's three are stacked: **Allow** (primary), **Always allow**,
  **Deny** (`danger` text).
- **The board is read-only first** (B1, B2, marked with Figma annotations on B1's list and B2's button): the phone shows
  a project's columns as tabs and a card's page. The one action on a card now is **Ask the Chief about HT-129**, which
  opens the chat with the card in it. Later, each its own card: Move to, Comment, Run, Stop.
- **N1's switch per kind is new.** Today a computer has one notification switch per phone (`WebSettings.tsx`, line 5);
  the kinds drawn are a proposal for build card 13.

### Sign-in and pairing, as one flow

The prototype starts at A1 (*Sign in and pair, first time*; 375 dark). Every button on the path is linked; A5 starts
*Coming back*, C1 starts *The app* (the tab bar, Earlier chats, Waiting, the board and Settings are linked too).

```mermaid
flowchart TD
  open([Open app.hersir.dev]) --> A1[A1 Sign in]
  A1 -->|Continue with Google| G[Google's account picker]
  A1 -->|Continue with email| A2[A2 Email and password]
  A2 --> A3[A3 Authenticator code, only if it's on]
  A3 -->|a wrong code| A4[A4 Wrong code] --> A3
  G --> P1[P1 Pick a computer, skipped with one]
  A3 --> P1
  P1 -->|asleep or Hersir closed| P6[P6 Not answering]
  P1 --> P2[P2 Check the numbers]
  P2 -->|Add, on the computer| P3[P3 Paired] --> C1[C1 The chat]
  P2 -->|Not this phone| P4[P4 PC said no]
  P2 -->|no answer in 2 minutes| P5[P5 No answer]
  P4 & P5 -->|Ask again| P2
  A5[A5 Coming back] -->|sign in| C1
```

From opening app.hersir.dev to the chat, counting what the person does:

| | Now | In this design |
|---|---|---|
| With Google, one computer | No Google | 4: Continue with Google, pick the Google account, click Add on the computer, Open the chat |
| With email and two-step sign-in, two computers | 9 (steps 1 to 9 in the table above) | 6: Continue with email, email and password, the code, pick a computer, click Add on it, Open the chat |
| Trips to the computer | 2, one four levels deep in its Settings | 1: Hersir there asks by itself |
| Typed on the phone for pairing | A 40-character code, or a QR scan | Nothing |
| Coming back after the sign-in ran out | Sign in and pair every computer again | Sign in: the computers are back (A5) |

What goes: Passport's consent (step 4), opening Add a device on the computer (step 5), the QR or the typed code (step
6), the phone's name (step 7's field, now in Devices) and Add to Home Screen between pairing and the chat (step 9, now
A1's last line and I1). Why each step that stays is there:

| Step | Why it stays |
|---|---|
| A1, sign in | The account owns the computers: without it the phone can't list them or reach them through the relay. |
| Google's picker, or A2 | Shows it's you. Google's is one tap on a phone already signed in to Google. |
| A3, the code | Only when the account has two-step sign-in on; whether Google's sign-in skips it is open point 1. |
| P1, pick a computer | Only with two or more; with one, the phone goes straight to P2. |
| P2 and Add on the computer | A person at the computer says yes: a sign-in alone must not open a computer's agents to a phone. The two numbers make sure the request the computer shows is this phone's, not a look-alike. |
| P3, paired | One tap that says which computer said yes and what opens; the chat is next. |

### Words that change

| Where | Now | In this design |
|---|---|---|
| S1's title and text | Sign in to Hersir Cloud. *See and work on your computers' projects from this phone: their boards, cards and chats.* | **Hersir on your phone.** Chat with the Chief on your computer, answer what waits for you and look at the board, from anywhere. |
| S1's button | Sign in | Continue with Google, Continue with email |
| S3 | Pair with a computer, three numbered steps | **Pick a computer.** The computers signed in to your account. The one you pick asks to add this phone. |
| S4 | Accept this phone on PC: it asks 'Add iPhone (Safari) to PC?' and what it may do. | **Add this phone on PC.** PC asks now. Check that it shows these two numbers, then click Add there. |
| S4, done | Paired with PC, **Open PC's board** | **PC added this phone**, **Open the chat** |
| A wrong code | That pairing code has a typing mistake | No code to type. A4: That code didn't work. A code changes every 30 seconds: type the one it shows now. |
| The empty chat | Ask Chief. It can add clients, projects and tasks, set up agents, write docs… | **Ask the Chief on PC.** It reads PC's boards, starts agents and answers here. What it does runs on PC. |
| Suggestions | Add a client, Plan a project, Set up my team | What needs me?, What's running now?, What changed today? |
| While it answers | Message the Chief. It reads it at its next step | Message the Chief; the status line says *Working · 12 s* |
| After Send | Nothing until the computer has it | Sending… under the message |
| Offline | No connection, instead of the chat | No connection. You see what was here; a new message waits on this phone. The message: Waits for the connection · Cancel |
| The computer asleep | | PC is asleep since 14:05. The Chief answers when it wakes. **Switch** |
| What waits | 1 waiting for you · 1 of 1 | The Waiting tab's count; **Waiting for you**, 3 things on PC |
| The Chief's answers | 1 Yes | Yes, deploy now |
| A card's link | Open this on a computer. HT-1 opens in Hersir on PC. | The card's page (B2) |
| The computer menu | YOUR COMPUTERS | The top bar's PC with its dot; Settings → Devices → Computers |
| Sign out | You pair it again with each computer after you sign in | **Sign out of this phone?** This phone forgets PC and MacBook. To use them here again, sign in and pair each one. |
| The sign-in ran out | Signed out, every pairing gone | **Sign in again.** Your sign-in on this phone has run out. PC and MacBook stay paired: sign in and they're back. |

### Open points for Jefsev

1. **Google and the two-step code.** Proposed: signing in with Google skips Hersir Cloud's own code (Google asks for its
   own); email sign-in keeps it.
2. **Two numbers instead of a code.** Proposed: a signed-in phone pairs by picking the computer and checking two
   numbers; the QR link stays only for a phone that isn't signed in. The typed 40-character code goes.
3. **Inter or Atkinson Hyperlegible** (clash 4 above): the website's Inter as drawn, or the app's font at the same sizes.
4. **The board's first action after read-only.** Proposed: Move to, from a card's page.
5. **On a real iPhone:** whether the Home Screen app starts with what the Safari tab stored (*What's wrong now*, 7).
6. **The Coordinator's comments of 18 Dec** couldn't be read in this run. The screens follow the notes that summed them
   up: Google sign-in on the sign-in screens; account, devices, and plan and billing as screens of the app (AC1, DV1,
   PB1); cloud.hersir.dev's sign-in pages in the app's look (A2 to A4); new rows in *The desktop app on the web*. Steps
   6 and 7 of the first comment and its new acceptance line weren't in the notes: check them against this.


## Proposed build cards (not made)

Each fixes what *What's wrong now* names; the numbers point there (S for sign-in and pairing, C for the chat).

1. **The PWA's tokens and type in the Website 3 look** (`web.css` and the PWA's token file, both themes, the dots).
   Fixes the look: everything below builds on it.
2. **Sign in with Google or email, in the app's look** (Hersir Cloud's sign-in pages and the Passport client in its
   repository; `signin.ts`, `screens.tsx` S1). A1 to A4. Fixes S1, S2.
3. **Pair by picking a computer** (Hersir Cloud lists the account's computers to a signed-in phone and passes a pairing
   request; the computer asks *Add iPhone to PC?* by itself with the two numbers both sides work out from both keys;
   `pair.ts`, `pairing.ts`, `src-tauri/src/remote/pairing.rs`, the desktop's dialog). P1 to P6. Fixes S3, S4, S5, S6.
   The QR link stays for a phone that isn't signed in yet; the typed code goes.
4. **Keep the computers when a token runs out; Sign out as a sheet** (`main.ts` `signOut`, `WebSettings.tsx`). A5, A6,
   S2. Fixes S8.
5. **The tab bar and the top bar** (Chat, Waiting, Board, Settings; the computer's name and dot with the switcher;
   `WebApp.tsx`, `components/phone`). Fixes C10.
6. **Sending on a phone**: the message shows at once with *Sending…*, the status line with the live dot, Stop as a
   plain round button, one **+** for files, the phone's three suggestions, the tab bar hidden while typing
   (`ChatThread.tsx`, `Composer.tsx`, `PhoneAttach.tsx`, `lib/chat.ts`). C1 to C3. Fixes C1 to C4.
7. **Offline and reconnecting**: the chat stays readable under a band, a message waits on the phone with Cancel, a new
   session keeps the list and the place (`WebApp.tsx`, `client.ts`). C6, C7. Fixes C5, C6.
8. **Blocks on a phone**: answers without numbers, the permission question stacked, a card's and a pull request's
   block (`AskBlock.tsx`, `WaitingForYou.tsx`, `ChatCard.tsx`). C4, C5. Fixes C8.
9. **Waiting for you as a place** (the list, one item open, answered; the tab's count). W1 to W3. Fixes C9.
10. **Earlier chats with search** (the chat's top-bar button, a search field over the list). C8. Fixes C7.
11. **The board, read-only** (the Board tab: a project's columns as tabs, cards full width; a card's page with its
    text, column, runs and comments, and *Ask the Chief about HT-129*). B1, B2. Fixes S1's promise and the card link's
    dead end.
12. **Account, Devices, Plan and billing in Settings** (Hersir Cloud's API from the PWA; the computers' names and
    states from the account). AC1, DV1, PB1. Fixes the one line THIS PHONE has now.
13. **Install and notifications** (the install hint on the sign-in screen on iPhone, the browser's own Install on
    Android, the notification kinds as switches). I1, N1. Fixes S7.
