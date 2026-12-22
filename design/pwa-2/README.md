# Hersir on the phone, round 3 (HT-129)

app.hersir.dev on a phone, in the look of hersir.dev (Website 3). Nothing in the app changes in this card: Jefsev
reviews this design first, then the fixes get planned as cards (the list is at the end).

Round 3 follows Jefsev's review of round 2 (18 Dec): *"Not yet good enough. The icons are way too big and everything
feels out of touch. Check the design of other AI chat apps running on iOS/Android, like Claude Chat and ChatGPT, and see
how they do the UI."* So this round looked at how Claude's and ChatGPT's phone apps work (*What we borrow*) and drew
every screen again: calmer, the chat and its text box first, and icons of 16 to 22 px with one 1.5 px stroke. Round 2's
scope stays.

The screens are in Figma, file **Giz-AI**, page **Hersir on the phone, round 3 (HT-129)**:
https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI?node-id=664-2. Round 2's page (`649:2`) stays as it was,
so you can compare them.

## What's wrong now

Two things: round 2's design, and the PWA as it is on main.

### Round 2's design

What Jefsev saw, measured on page `649:2`:

1. **Heavy icons.** Every icon had a 2 px stroke, most of them at 22 px, beside 14 and 16 px text, so they looked
   bolder and bigger than the words. *Round 3:* one 1.5 px stroke at every size; 22 px only in the two bars, 20 in
   rows and buttons, 16 to 18 for chevrons and links.
2. **A tab bar of four with labels**, and Settings was one of them: a place you visit once a month took a quarter of
   the bar. The top bar, the text box and the tab bar made three strips around the chat. *Round 3:* three icons right
   under the text box (Chat, Waiting, Board), as in Claude's new iPhone app; Settings, Earlier chats and search move
   to a side menu.
3. **Boxes everywhere.** The board's cards, the Chief's steps and the rows each sat in a raised box, and the board had
   a second title with a colour square under the top bar. *Round 3:* plain rows between hairlines. Boxes are kept for
   what asks you something (the Chief's question, a permission) and for Settings' groups.
4. **Bold rows.** Row titles were Label (16, semibold), so every line looked like a heading. *Round 3:* row titles are
   Body (16, regular), and second lines are Meta (14) in `text-2`.
5. **The text box was a strip**: a field inside a bar, with attach and Send beside it. *Round 3:* one rounded box with
   the text on top, **+** under it on the left and Send (or Stop) on the right, as in both apps.
6. **The Chief's steps were ticked lines**, one per step, above the answer. *Round 3:* they fold into one line you
   can open (*Looked at HT-129 and its last run ›*), like Claude's *Thinking* and ChatGPT's *Thought for 5s*.

Round 2 and round 3 are side by side at the top of the page (frame `676:1042`) for the chat (C3), sign-in (A1) and the
board (B1).

### The PWA now

Round 2 found these by running the PWA as it is on main (78b090f0), headless: `web_host` (the browser tests'
harness: a fake Hersir Cloud and a computer called PC with its Chief on the fake Claude Code), the PWA built twice
(`npm run build:web`, once signed in with the harness's device, once without), and a script that walks it as a new
user in Chromium at 375 × 812 with an iPhone's Safari as its browser. What a script can't do (a real keyboard, a real
iPhone's Home Screen) comes from reading the code, and says so. The fixes now name round 3's frames.

#### Sign-in and pairing: 10 screens and two trips to the computer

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
   question nobody expects (*Sign in Hersir web?*) about Hersir's own app. There is no Google, and *No account yet?*
   sends the person to another site with a plan's name in the sentence. *Fix:* **Continue with Google** first, email
   second (A1). cloud.hersir.dev's pages stay where they are (decision 0004) but are drawn in the app's look (A2 to
   A16). Dropping the approval page for Hersir web is open point 7; A12 draws it in case it stays.
3. **The pairing code can't be typed.** 40 characters after `HP-` (`pairing.ts` `CODE_CHARS`), in groups of four, on a
   phone keyboard, within 5 minutes; one wrong character says *That pairing code has a typing mistake*. *Fix:* the
   phone is already signed in to the same account as the computer, so it lists the account's computers and asks the
   one you pick (P1); the code goes.
4. **Two trips to the computer.** Once to open Add a device four levels deep in its Settings, once to click Add. The
   steps name a path through menus the person has to find on the other screen. *Fix:* the computer asks by itself as
   soon as the phone picks it (Hersir there shows *Add iPhone to PC?* with two numbers); one click there (P2).
5. **Words that are no longer true.** *…and what it may do* (S4): since 1 December a pairing has no choice of what a
   phone may do (`web_host.rs` says so). *Open PC's board* opens the chat. *Fix:* P2's and P3's words.
6. **The phone's name is asked mid-pairing** (S4's field, sent with the join): a choice nobody came to make. *Fix:* the
   name is made from the browser (`deviceName`, as now) and changed in Devices (DV1).
7. **Add to Home Screen interrupts after pairing** (S5, `main.ts` `opened`), on iPhone in Safari, before the first
   message. To check on a real iPhone: whether the Home Screen app starts with what the Safari tab stored; if not,
   the person signs in and pairs a second time there. *Fix:* the hint is on the sign-in screen, before anything is
   stored (A1's last line, which opens I1), and never between pairing and the chat.
8. **Sign out costs every pairing** (*You pair it again with each computer after you sign in*, `WebSettings.tsx`), and
   so does a token that ran out (`main.ts` `signOut` forgets the device). *Fix:* a token that ran out keeps the
   computers (A5, *coming back*); only Sign out forgets them, and its sheet says so (S2).

#### The chat

1. **Your message vanishes when you send it.** The box empties and the message shows only once the computer has stored
   it and told the phone (`useChat` reads the computer's list); over the relay that is a round trip. The walk's
   screenshot 250 ms after Send shows an empty chat with *Working · 0 s* and nothing of what was sent. *Fix:* the
   message shows at once, with *Sending…* under it until the computer has it. That line isn't drawn on its own; it
   sits where C6's *Waits for the connection* and C7's *Waits for PC* sit.
2. **The empty chat speaks to a computer.** *It can add clients, projects and tasks, set up agents, write docs…* and
   the suggestions *Add a client*, *Plan a project*, *Set up my team* (`lib/chat.ts` `SUGGESTIONS`) are the desktop's
   first-day tasks. *Fix:* three questions a phone is for: what needs me, what's running, what changed today (C1).
3. **While an answer comes in** the hint becomes *Message the Chief. It reads it at its next step* (two lines at 375),
   Send turns into a teal **Stop** (teal is for an agent at work, not for a button), and the camera, photos and files
   row stays under the box. *Fix:* the status line has the live dot; Stop is a square in the round button where Send
   was (C3).
4. **The keyboard leaves little room.** `useVisualViewport` keeps the box above the keyboard (good), but the
   *1 waiting for you · 1 of 1* pill, the box and the attach row stay too: on an 812-high phone with the keyboard up
   about 260 px of chat are left (read from `app.css`'s phone rules; a headless browser has no keyboard). *Fix:* one
   **+** for files, the pill becomes Waiting's count in the Places bar, and the Places bar hides while you type (C2).
5. **Offline hides the chat.** Without network the whole chat is swapped for *No connection* (`WebApp.tsx` line 75):
   what was on screen and the draft can't be seen. *Fix:* the chat stays, a band says *No connection*, and a message
   written meanwhile waits on the phone with **Cancel** until it can go (C6).
6. **Reconnecting starts the chat again.** A new session draws the chat anew (`WebApp.tsx`, `DrawerHost`'s key with the
   session's epoch): the place you scrolled to is gone. *Fix:* the list stays and takes what changed.
7. **Earlier chats hide at the top.** The only way in is a link above the chat's first message: in a long chat you
   scroll to its start to find it, and its list has no search on the phone. *Fix:* Earlier chats and a search are in
   the side menu (C9), and the full list has a search field (C8).
8. **Blocks are the desktop's.** The Chief's question numbers its answers (*1 Yes*: the desktop's keys, no use on a
   phone) and sits in a blue box; a card's chip opens *Open this on a computer*; the permission question's three
   buttons sit in one row. *Fix:* answers as buttons without numbers; the permission question says who asks, the
   command and where it runs, with Allow and Always allow side by side and Deny under them; a card's block opens its
   read-only page (C4, C5).
9. **What waits for you is a pill above the box** (*1 waiting for you · 1 of 1* with up and down), a 44-high row that
   pushes the chat up, and the only way to see the list. *Fix:* **Waiting for you** is a place of its own with its
   count in the Places bar (W1 to W3); in the chat, a waiting block stays where it was asked.
10. **The computer chip is the only menu.** The top bar's left holds the computer's initials; its menu mixes *YOUR
    COMPUTERS* (capitals), Pair with a computer, Chat and Settings. *Fix:* the side menu (☰) and the Places bar; the
    computer's name in the top bar opens Switch computer (C10).

## What we borrow

From Claude's and ChatGPT's apps on iPhone and Android, as their makers' help pages, changelogs and design write-ups
describe them, and from Apple's and Google's guidelines. All pages were read on 18 December 2026 through a tool that
summarises them. Everything here is in our own words; no screenshot, icon, font or text of either app is copied. Where
something comes from using the apps and no page we read says it, it says *(from the apps)*. Numbers point to the
sources below.

| What they do | What Hersir takes | Frames |
|---|---|---|
| **Navigation.** Claude's new iPhone look (20 Nov 2026) puts a bar of icons without labels right under the message box (Chat, Projects, Code, Artifacts); Anthropic built its own bar so the box gets more room [1, 2, 3, 4]. Chats, search and your account are in a side menu; the account at its foot opens Settings [1, 3, 18]. ChatGPT's new layout has two tabs and a side menu with search and your profile [5, 6]. | The **Places bar**: three icons under the text box, Chat, Waiting (with its count) and Board, 22 px, no labels, the current one on a pill. A **side menu** (☰) with Search chats and cards, Earlier chats, and you at its foot, which opens Settings. Settings is no longer a tab. | C1 to C10, W1, B1 |
| **The text box.** One rounded box: a short hint, **+** for files and more, the model in the box [8, 9, 10]; ChatGPT's says *Ask anything* [6]. A round arrow to send appears once you type, and turns into a square Stop while it answers *(from the apps)*. | The **Composer**: a rounded box (radius 24) with *Message the Chief*, **+** under the text on the left, Send on the right: dim while empty, blue once there is text, a square Stop while the Chief works. No model picker: the Chief's model is set on the computer. | C1 to C3, Composer `665:39` |
| **Messages.** Your message in a bubble on the right; the answer as plain text across the screen, without an avatar [2, 11]. The model's steps fold into one line above the answer that you can open (Claude's *Thinking*, ChatGPT's *Thought for 5s*) [10, 12]. | Your message in a `raised` bubble; the Chief's answer is plain Body text. Its tool steps are one line you can open; the status line *Working · 12 s* has the live dot. | C2 to C5 |
| **The empty chat.** One greeting and the box, nothing else [8]; ChatGPT adds a few suggestions *(from the apps)*. | *Ask the Chief*, one line under it and three questions a phone is for. | C1 |
| **Icons.** Thin outline icons of one weight, few per screen, all in the text's colour [2] *(the weight and count from the apps)*. Apple asks for a calm bar of one colour [21]; Google's icons are 24 px with a weight you choose [24]. | One outline set at one 1.5 px stroke: 22 px in the bars, 20 in rows and buttons, 16 to 18 for chevrons and links. Colour is only in the 8 px status dots. | Every frame |
| **Asking for permission.** ChatGPT's approval card names the app, the account and the action, with Deny, Allow once and Always allow [13]. Claude pauses until you choose to allow once, always allow or decline [14, 15]. | The permission block names who asks (*Frontend asks to run a command*), the command in mono and where it runs (*In HT-131's worktree on PC*), then Allow, Always allow and Deny. Hersir's Allow is already once. | C5, W1, W2 |
| **Sign-in.** Claude: Continue with Google, Continue with Apple, Continue with email; no separate sign-up [16]. ChatGPT also has email and password, Microsoft and phone [17]. | **Continue with Google** first, **Continue with email** second (A1). Signing up stays its own page, because every Hersir Cloud account has a password and two-step sign-in (A7 to A9, open point 6). No Apple for now. | A1 to A16 |
| **Settings and the plan.** Both open Settings from you at the foot of the side menu; *Manage subscription* opens the page of whoever bills you [18, 7, 19, 20]. | The side menu's foot opens Settings (S1): Account, Devices, Plan and billing. **Upgrade** opens Stripe Checkout and **Manage billing** Stripe's portal; both come back to app.hersir.dev. | C9, S1, AC1, DV1, PB1 to PB9 |
| **Density.** Apple: text 17 pt, targets at least 44 × 44 pt, contrast 4.5:1, check dark and light [22]; sheets have a grabber [23]. Google: targets 48 dp, 8 dp apart [25]; a sheet has a drag handle [26]. Both apps: much empty space and about 16 pt margins *(from the apps)*. | Body 16 (Safari zooms into a field under 16), targets 44 or more, 16 from the sides, rows 12 above and below, hairlines between rows; sheets with a grabber. | Every frame |
| **Appearance.** Both offer System, Light and Dark [19, 20]. Claude offers Atkinson Hyperlegible Next as one of its interface fonts [19]. | Appearance: *Like the phone*, Dark or Light (S1). Atkinson is open point 3. | S1 |

What we leave: ChatGPT's choice of accent colour (Hersir's colours each mean one thing), the model picker and voice in
the text box, swiping across the bar and long-pressing a tab (hidden gestures; three places are one tap each), and
paying through the App Store or Google Play (Hersir bills through Stripe on the web).

Sources, all read on 18 December 2026:

1. Claude Help Center, *Get started with the new look in Claude*: https://support.claude.com/en/articles/18694317-get-started-with-the-new-look-in-claude
2. Claude changelog, *Claude for iOS design refresh*: https://claude.com/changelog/claude-for-ios-design-refresh
3. iThinkDifferent on Claude's new iPhone look: https://www.ithinkdiff.com/?p=357291
4. Design Compass, *Claude mobile app tab bar redesign*: https://designcompass.org/en/2026/11/23/claude-mobile-app-tab-bar-redesign/
5. OpenAI Help Center on ChatGPT's new mobile layout: https://help.openai.com/en/articles/20001723
6. Digital Trends on ChatGPT's new mobile design: https://digitaltrends.com/computing/chatgpt-new-mobile-design
7. OpenAI Help Center, *ChatGPT iOS and Android app FAQ*: https://help.openai.com/en/articles/8142208-chatgpt-ios-and-android-app-faq
8. Pratt IxD, *Design critique: Claude mobile app*: https://ixd.prattsi.org/2026/02/design-critique-claude-mobile-app/
9. Claude Help Center, *Use voice mode*: https://support.claude.com/en/articles/11101966-use-voice-mode
10. Claude Help Center, *Using extended thinking*: https://support.claude.com/en/articles/10574485-using-extended-thinking
11. AI UX Playground, Claude's output teardown: https://aiuxplayground.com/teardowns/claude/output
12. AI UX Playground, ChatGPT's output teardown: https://aiuxplayground.com/teardowns/chatgpt/output
13. OpenAI Help Center, *Managing app permissions in ChatGPT*: https://help.openai.com/en/articles/20001495-managing-app-permissions-in-chatgpt
14. Claude docs, Cowork safety: https://claude.com/docs/cowork/safety
15. Claude Help Center, *Use connectors*: https://support.claude.com/en/articles/11176164-use-connectors
16. Claude Help Center, *Log in to your Claude account*: https://support.claude.com/en/articles/13189465-log-in-to-your-claude-account
17. OpenAI Help Center, *Can I change my authentication method?*: https://help.openai.com/en/articles/4936824-can-i-change-my-authentication-method
18. Claude Help Center, *Cancel your Pro or Max subscription*: https://support.claude.com/en/articles/8325617-cancel-your-pro-or-max-subscription
19. Claude Help Center, *Customizing your appearance settings*: https://support.claude.com/en/articles/8887527-customizing-your-appearance-settings
20. OpenAI Help Center, *Updating your visual experience*: https://help.openai.com/en/articles/11958281-updating-your-visual-experience
21. Apple Human Interface Guidelines, *Tab bars*: https://developer.apple.com/design/human-interface-guidelines/tab-bars
22. Apple Human Interface Guidelines, *Accessibility*: https://developer.apple.com/design/human-interface-guidelines/accessibility
23. Apple Human Interface Guidelines, *Sheets*: https://developer.apple.com/design/human-interface-guidelines/sheets
24. Google Fonts, *Material Symbols guide*: https://developers.google.com/fonts/docs/material_symbols
25. Android Accessibility Help, *Touch target size*: https://support.google.com/accessibility/android/answer/7101858
26. Material Components for Android, *Bottom sheets*: https://github.com/material-components/material-components-android/blob/master/docs/components/BottomSheet.md

## The look

The PWA takes hersir.dev's tokens (the website's `src/styles/global.css`, `--yt-*` and `--color-*`; Figma collections
**YoTech brand 2027** and **Website 3**), light and dark, and adds two of the app's own that the website has no word
for: `live` and `live-soft`. In Figma every colour on the page is bound to those variables (the app's two from the
`GizAi colour` collection); the light frames are the dark ones with the three collections set to Light.

### Colours

| PWA role | From | Dark | Light | Use |
|---|---|---|---|---|
| `page` | yt/white (bg/page) | `#0f1114` | `#ffffff` | The screen; the top bar and the Places bar sit on it, no fill of their own |
| `raised` | yt/cream (bg/raised) | `#1a1e23` | `#f7f7f1` | Your messages, the text box, blocks that ask you something, Settings' groups, fields, secondary buttons |
| `raised-2` | bg/raised-2 | `#23282e` | `#e9e7e1` | A command inside a block, a pressed row, the current place's pill, the search field |
| `float` | yt/surface | `#23282e` | `#ffffff` | Sheets and the side menu, with `--yt-shadow` |
| `line` | color/line-2 | `#ffffff1f` | `#1316191a` | Hairlines between rows, the text box's edge |
| `text` | yt/ink | `#f5f5f2` | `#131619` | Text, titles and icons in the bars |
| `text-2` | yt/text | `#b4bac0` | `#4d545b` | Second lines, the Chief's step line, hints |
| `text-3` | `--yt-subtle-text` | `#8a9096` | `#6b7178` | Times, chevrons, the quietest text (AA on page and raised) |
| `accent` | yt/blue (accent/fill) | `#2563eb` | `#2563eb` | Primary buttons and Send; `on-accent` yt/on-colour `#ffffff` |
| `accent-text` | color/accent-text | `#93b4fb` | `#2563eb` | Links, the focus ring |
| `needs` | color/amber (state/amber) | `#e0a352` | `#9a5800` | Needs you: Waiting's count, the Chief asks, a permission question, payment failed |
| `needs-soft` | color/amber-tint | `#e0a35229` | `#9a58001a` | Behind Waiting's count |
| `live` | the app's `live` | `#2fd3c6` | `#0b7d73` | An agent working now: the status line's dot, a card's working line |
| `live-soft` | the app's `live-soft` | `#2fd3c621` | `#0b7d731a` | Behind a card's working line |
| `success` | color/green (state/green) | `#7cc8a4` | `#187a4b` | Done, checks passed, a computer that is on, a plan that is active |
| `danger` | color/red (state/red) | `#f08b80` | `#b42d29` | Failed, Deny, Sign out, Delete account, a plan that ended, errors |
| `danger-fill` | yt/red | `#dc2626` | `#dc2626` | The one destructive button in a sheet (Sign out) |

**Every status shown by colour has a dot** (8 px, before its word): `live` working now, `needs` needs you, `success`
on, done or active, `danger` failed or ended, and a hollow `text-3` ring for asleep, offline, no plan or cancelled,
which have no colour of their own.

### Type

Inter, as the website's YT styles, and Geist Mono for ids, codes and commands; Geist Bold for the name beside the mark.
No text under 13 px.

| Style | From | Size / line | Weight | Use |
|---|---|---|---|---|
| Hero | YT/H3 | 34 / 1.14, −2.5% | 600 | The sign-in screens' title only |
| Title | YT/Title | 22 / 1.3, −2% | 600 | A page's title: Waiting for you, a card's title, the plan's name |
| Body | YT/Body/M | 16 / 1.5, −0.8% | 400 | Messages, row titles, text, fields (16, so Safari doesn't zoom into a field) |
| Label | YT/Label/L | 16 / 1.25, −1.2% | 600 | Buttons, the top bar's title, a sheet's title |
| Meta | YT/Label/M | 14 / 1.4, −0.6% | 500 | Second lines, column tabs, hints, times |
| Mono | YT/Mono | 13 / 1.4, +4% | 500 | `HT-129`, commands, the numbers to check |
| Logo | YT/Logo | 20 / 1, −3% | Geist 700 | **Hersir** beside the longboat H in yt/blue |

### Icons

One outline set, drawn from lucide's shapes (ISC licence), with nothing taken from Claude's or ChatGPT's icons.

- **One stroke**: 1.5 px at every size. In Figma each icon is drawn at its size with a stroke of 36 ÷ size in its
  24-unit box, so a 16 px chevron and a 22 px place have the same line.
- **Three sizes**: 22 px in the top bar and the Places bar; 20 px in rows, on buttons and in the text box; 16 to 18 px
  for chevrons, external links, the lock in a browser bar and alerts.
- **No colour of their own**: `text` in the bars and on buttons, `text-3` for chevrons and links out, `on-accent` on
  Send. Never filled. Colour is in the 8 px dots only.

### Radius, spacing, sizes

- Radius: `radius/full` (999) for buttons, chips, the current place's pill and avatars; 24 for the text box (half its
  empty height); `radius/xl` (16) for blocks, bubbles, Settings' groups and a sheet's top; `radius/lg` (12) for
  fields, a command's box and notices.
- Spacing: `space/1` to `space/7` (4, 8, 12, 16, 24, 32, 48). 16 from the screen's sides, rows 12 above and below,
  12 between blocks, 24 between groups.
- Buttons: the website's two heights, 52 (a screen's main action, full width) and 42 (a row's or a block's smaller
  ones). Every tap target is at least 44.
- Bars: the top bar is 48 under the phone's status bar (☰ or Back on the left, the place or the computer in the
  middle); the Places bar is 52 under the text box. Both sit on `page`, with no fill.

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
   website's type, so the PWA is in Inter. Claude's own app offers Atkinson Hyperlegible Next as one of its interface
   fonts (*What we borrow*, source 19), so the app's font also works on a phone. Changing it is one font token at the
   same sizes: open point 3.
5. **No mono labels over headings, no 3D blocks.** The website's `YtLabel` (capitals in Geist Mono) and `block-3d` are
   for its pages; on the app's screens headings are sentence case (GA-321's *YOUR COMPUTERS* and *NOTIFICATIONS* go),
   and the website keeps its app figures flat too.
6. **Connected is `success`**, as GA-317 decided: green with its dot, never teal.

## The desktop app on the web

What each page of the desktop app (`src/pages`) becomes on app.hersir.dev, and in which step. This follows:

- **Decision 0004** (Jefsev, 18 Dec): app.hersir.dev is the one place for people; the API and sign-in stay on
  cloud.hersir.dev. So password, two-step sign-in and Delete account stay there, and the app only links to them.
- **Decision 0005**: Teams' shared boards live on Hersir Cloud.
- **The Teams plan** (`docs/research/hersir-cloud-teams.md` on HT-131's branch, 3.11 and 5.1): the web app shows the
  desktop's own screens through `invoke`. A personal project's data comes from its computer over the relay, as the
  chat does now; a shared project's comes from Hersir Cloud through a cloud adapter. The web app never runs an agent,
  never opens the Editor, a terminal or a folder, and never changes a computer's settings.

Where only the computer has the data, the page works while that computer is on. Reading it while the computer is
asleep **needs the cloud to keep** that data, and the row says what.

### The steps

| Step | What comes to the web | Frames | With Teams |
|---|---|---|---|
| Built | The chat, Earlier chats and Waiting for you; round 3 gives them the Places bar and the side menu | C1 to C10, W1 to W3 | |
| 1 | The board and a card's page, read-only | B1, B2 | Phase 2 reads a shared project's board from Hersir Cloud with the same screens |
| 2 | Account, Devices, and Plan and billing | AC1, DV1, PB1 to PB9 | Phase 1 moves the account page here from cloud.hersir.dev (3.11) |
| 3 | Writing on the board: Move to, Comment, a card's text and who it is for | | Phase 3 |
| 4 | Run and Stop on a card's page (the computer starts or stops the agent), and a run's output, live | | |
| 5 | Projects, a project's Overview and Time tracking, Clients, Usage: read-only | | |

### Each page

| Page in `src/pages` | What it is on the desktop | On app.hersir.dev |
|---|---|---|
| Chat | The chat with the Chief; Earlier chats | **Comes to the web: built.** Drawn again here (C1 to C10). |
| Tasks | A project's board or list | **Comes to the web, step 1**: the board, read-only (B1). Writing comes in step 3. A shared project's board comes from Hersir Cloud (decision 0005). |
| Task | A card's page: text, runs, comments, changes, screenshots | **Comes to the web, step 1**: read-only, with *Ask the Chief about HT-131* (B2). Comment and Move to come in step 3, and Run and Stop in step 4. Changes and Screenshots work while the computer is on; otherwise they need the cloud to keep them. Open in editor stays on the desktop. |
| Projects | Every project with its cost | **Comes to the web, step 1** as the board's project picker (B1's top bar); the full page in step 5. |
| Project | The Coordinator's conversation, Overview, Time tracking | **Comes to the web, step 5**: Overview and Time tracking, as the web build already has them. The Coordinator's tab stays on the desktop, as it does in the web build now. |
| Clients | Clients and their projects | **Comes to the web, step 5**, read-only, while the computer is on. With the computer asleep it needs the cloud to keep the clients, and the Teams plan keeps clients' contacts on the computer. |
| Client | A client's contacts and projects | **Comes to the web, step 5**, as Clients. |
| Usage | Tokens and cost per day, agent and project; the CLIs' limits | **Comes to the web, step 5**, read-only, from the computer. Across computers, or with a computer asleep, it needs the cloud to keep each run's tokens and cost. |
| Agent | An agent's work, runs and settings | **Stays on the desktop**, because its settings change what runs on that computer (GA-328 already makes them read-only from another computer). What an agent does now shows in the chat and on a card's page. |
| Team | The agents, the Coordinators, templates | **Stays on the desktop**, because it sets up the agents that run on that computer. |
| Memory | The Chief's notes and their graph | **Stays on the desktop**, because the notes are files on the computer and the Teams plan keeps Memory there. The Chief answers from them in the chat. |
| Docs | A project's docs, served by Hersir | **Stays on the desktop**, because Hersir serves them on that computer only (`docs_server.rs`, on 127.0.0.1). Reading them on the web needs the cloud to keep the docs. |
| Doc | A project doc's editor | **Stays on the desktop**, because the doc is a file in the project's folder, and the web app never opens a folder. |
| Editor | A folder's files, its changes, the code | **Stays on the desktop**, because it opens the project's folder (Teams 3.11). |
| Terminal | A shell on the computer | **Stays on the desktop**, because a terminal on the web could run anything on the computer (Teams 3.11). |
| Onboarding | The first start: you, your folders, the team | **Stays on the desktop**, because it scans the computer's folders and sets up its agents. |
| Settings | Coding CLIs, defaults, runs, Team's rules, Hersir Cloud, Appearance, Notifications | **Comes to the web in part**: Notifications and Appearance (N1, S1) with the built chat. The rest **stays on the desktop**, because it changes what runs on that computer (GA-328). |
| Users | The people cards can be for, in the Settings window | **Stays on the desktop**, because it is that computer's list. A workspace's members are a Teams page on app.hersir.dev (phase 1). |

Places that aren't a page of the desktop app:

| Place | On app.hersir.dev |
|---|---|
| Waiting for you | **Comes to the web: built** as a pill; a place of its own here (W1 to W3). |
| Account | **Comes to the web, step 2** (AC1): name and email, with links out for password, two-step sign-in, Google and Delete account. |
| Devices | **Comes to the web, step 2** (DV1): this phone (Rename), the computers and other phones and browsers, each with Remove. |
| Plan and billing | **Comes to the web, step 2** (PB1 to PB9): the plan in each state; Upgrade opens Stripe Checkout and Manage billing opens Stripe's portal, through `POST /api/v1/billing/checkout` and `/portal` (Teams 3.11); both come back to app.hersir.dev. |
| Sign-in and security: sign up, sign in, verify email, two-step set-up and codes, forgot and change password, Delete account, the approval page | **Stays on cloud.hersir.dev** (decision 0004), drawn in the app's look (A2 to A4, A7 to A16). The app links there from A1 and AC1. |
| A workspace: members, invites, roles, audit log, plan and seats | **Comes to the web with Teams phase 1**, at a computer's width first; not drawn here. |

## The screens

Every screen is drawn four times: 375 × 812 and 430 × 932, dark and light. The 430 frames are the 375 ones resized:
they show what stretches (everything across, the chat down) and what stays (bars, rows, buttons, sheets). The light
frames are the dark ones with the three collections (Website 3, YoTech brand 2027, and `GizAi colour` for `live`) set to
Light. Page `664:2`: https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI?node-id=664-2. A frame's link is the
page's link with the frame's id, `:` written as `-`.

| | Screen | 375 dark | 430 dark | 375 light | 430 light |
|---|---|---|---|---|---|
| A1 | Sign in, first time | `666:2` | `676:1466` | `676:4326` | `676:7186` |
| A2 | Email and password, on cloud.hersir.dev | `666:37` | `676:1481` | `676:4341` | `676:7201` |
| A3 | Authenticator code | `666:92` | `676:1516` | `676:4376` | `676:7236` |
| A4 | Wrong code | `666:137` | `676:1547` | `676:4407` | `676:7267` |
| A5 | Coming back, sign-in ran out | `667:70` | `676:1587` | `676:4447` | `676:7307` |
| A6 | Signed out | `667:120` | `676:1617` | `676:4477` | `676:7337` |
| A7 | Create an account, on cloud.hersir.dev | `667:153` | `676:1630` | `676:4490` | `676:7350` |
| A8 | Check your email, on cloud.hersir.dev | `667:211` | `676:1668` | `676:4528` | `676:7388` |
| A9 | Set up two-step sign-in, on cloud.hersir.dev | `667:249` | `676:1692` | `676:4552` | `676:7412` |
| A10 | Forgot password, link sent | `668:159` | `676:1727` | `676:4587` | `676:7447` |
| A11 | Set a new password, from the email | `668:201` | `676:1755` | `676:4615` | `676:7475` |
| A12 | Sign in Hersir web? (approval) | `668:239` | `676:1779` | `676:4639` | `676:7499` |
| A13 | Google cancelled | `668:275` | `676:1800` | `676:4660` | `676:7520` |
| A14 | Google email not verified | `668:335` | `676:1840` | `676:4700` | `676:7560` |
| A15 | No Hersir account for that email | `668:395` | `676:1880` | `676:4740` | `676:7600` |
| A16 | Code after Google | `668:431` | `676:1901` | `676:4761` | `676:7621` |
| P1 | Pick a computer | `669:329` | `676:1934` | `676:4794` | `676:7654` |
| P2 | Check the numbers on PC | `669:378` | `676:1970` | `676:4830` | `676:7690` |
| P3 | Paired | `669:410` | `676:1988` | `676:4848` | `676:7708` |
| P4 | Failed, PC said no | `669:434` | `676:2001` | `676:4861` | `676:7721` |
| P5 | Expired, no answer | `669:461` | `676:2016` | `676:4876` | `676:7736` |
| P6 | Computer asleep or offline | `669:489` | `676:2032` | `676:4892` | `676:7752` |
| C1 | Chat, empty | `670:345` | `676:2048` | `676:4908` | `676:7768` |
| C2 | Chat, writing with the keyboard up | `670:412` | `676:2076` | `676:4936` | `676:7796` |
| C3 | Chat, answer coming in | `670:523` | `676:2097` | `676:4957` | `676:7817` |
| C4 | Chat, a card and a pull request | `670:592` | `676:2129` | `676:4989` | `676:7849` |
| C5 | Chat, the Chief asks and a permission question | `670:684` | `676:2182` | `676:5042` | `676:7902` |
| C6 | Chat, the phone offline | `671:594` | `676:2220` | `676:5080` | `676:7940` |
| C7 | Chat, the computer asleep | `671:668` | `676:2255` | `676:5115` | `676:7975` |
| C8 | Earlier chats | `671:736` | `676:2284` | `676:5144` | `676:8004` |
| C9 | The side menu | `671:791` | `676:2329` | `676:5189` | `676:8049` |
| C10 | Switch computer | `671:882` | `676:2381` | `676:5241` | `676:8101` |
| W1 | Waiting for you, the list | `672:761` | `676:2439` | `676:5299` | `676:8159` |
| W2 | Waiting for you, one item open | `672:832` | `676:2482` | `676:5342` | `676:8202` |
| W3 | Waiting for you, answered | `672:865` | `676:2503` | `676:5363` | `676:8223` |
| B1 | Board, a project's columns | `672:928` | `676:2538` | `676:5398` | `676:8258` |
| B2 | Board, a card's page | `672:1001` | `676:2583` | `676:5443` | `676:8303` |
| I1 | Add to Home Screen, iPhone | `673:878` | `676:2627` | `676:5487` | `676:8347` |
| N1 | Notifications | `673:934` | `676:2668` | `676:5528` | `676:8388` |
| S1 | Settings | `673:987` | `676:2711` | `676:5571` | `676:8431` |
| S2 | Sign out, the sheet | `673:1085` | `676:2799` | `676:5659` | `676:8519` |
| AC1 | Account | `673:1186` | `676:2897` | `676:5757` | `676:8617` |
| DV1 | Devices | `673:1267` | `676:2968` | `676:5828` | `676:8688` |
| PB1 | Plan and billing, no plan | `674:946` | `676:3037` | `676:5897` | `676:8757` |
| PB2 | Plan and billing, active | `674:979` | `676:3059` | `676:5919` | `676:8779` |
| PB3 | Plan and billing, lapsing: cancelled | `674:1016` | `676:3086` | `676:5946` | `676:8806` |
| PB4 | Plan and billing, lapsing: payment failed | `674:1053` | `676:3113` | `676:5973` | `676:8833` |
| PB5 | Plan and billing, lapsed | `674:1086` | `676:3135` | `676:5995` | `676:8855` |
| PB6 | Upgrade, the sheet | `674:1126` | `676:3164` | `676:6024` | `676:8884` |
| PB7 | Stripe Checkout, Stripe's page | `674:1182` | `676:3218` | `676:6078` | `676:8938` |
| PB8 | Back from Stripe, the plan is on | `674:1208` | `676:3234` | `676:6094` | `676:8954` |
| PB9 | Manage billing, Stripe's portal | `674:1254` | `676:3270` | `676:6130` | `676:8990` |

**Before and after** (`676:1042`, above the rows): round 2's frame on the left of each pair and round 3's on the
right, with what changed under each pair's title. The chat: `676:1048` and `676:1095` (C3); sign-in: `676:1131` and
`676:1150` (A1); the board: `676:1169` and `676:1227` (B1).

**The parts**, in **Parts (round 3, dark)** (`665:4`) at the top of the page: **Composer** (`665:39`: State Empty,
Ready, Working; the Text property) and **Places** (`669:328`: Active Chat, Waiting, Board; Waiting's count). Round 2's
parts are reused: **Phone/Status bar** (`649:4`), **Phone/Home indicator** (`649:14`), **Logo/Hersir** (`649:16`),
**Button** (`649:40`: Kind Primary, Secondary, Deny, Danger, Quiet; Size L 52 and S 42), **Button/Continue with
Google** (`649:41`) and **Phone/Keyboard** (`649:48`). Round 2's Tab bar (`649:243`) isn't used any more.

**The prototype** is on the 375 dark row (130 links), with three starting points: *Sign in and pair, the first time*
(A1), *Coming back* (A5) and *The app* (C1). ☰, Back, the Places bar and the computer's name work on every screen that
has them. Google's own account picker and Stripe's pages aren't drawn: A1's Google button goes straight to A16, and
PB7 and PB9 are dashed placeholders with their address in the browser bar.

What the frames show that isn't a screen of its own:

- **The top bar**: ☰ on the left opens the side menu (C9); in the middle, the place's title, or on the chat the
  computer's name with ⌄, which opens Switch computer (C10). Pages one level down (C8, W2, B2, Settings' pages) have
  Back instead of ☰, and no Places bar.
- **The Places bar** sits under the text box: Chat, Waiting with its count (`needs` with its dot), Board. The current
  place is on a `raised-2` pill. The bar hides while the keyboard is up (C2).
- **The side menu** (C9): Search chats and cards, the four latest Earlier chats and All earlier chats, and at its foot
  you (*Sam Jansen, Settings and account*), which opens Settings.
- **Blocks in the chat** (C4, C5): *The Chief asks* (with a `needs` dot and its two answers side by side), a
  permission question (who asks, the command in mono, where it runs; Allow, Always allow, then Deny), a card (its id in
  mono, its column and its state with a dot) and a pull request.
- **The board is read-only first** (B1, B2, marked with Figma annotations): a project's columns as tabs with their
  counts, cards as rows, and one line: *Read-only on the phone. Ask the Chief to move or change a card.* A card's page
  has one action, *Ask the Chief about HT-131*.
- **Account** (AC1): the profile, then *Sign-in and security, on cloud.hersir.dev* (Password, Two-step sign-in,
  Google) and Delete account, each with a link-out icon: the app changes none of them (decision 0004).
- **Plan and billing** (PB1 to PB9): the plan's state as a dot and a few words, then what it means for the phone.
  Upgrade's sheet (PB6) asks how often and the billing address's country, with a box for a business with a VAT
  number, before Stripe opens.
- **N1's switch per kind is new.** Today a computer has one notification switch per phone (`WebSettings.tsx`, line 5);
  the kinds drawn are a proposal for build card 13.

### Sign-in and pairing, as one flow

> **HT-178 (21 Dec 2026):** pairing went. Signed in means connected: every computer of the account shows by itself,
> P1 to P6 and the QR link are gone, and Switch computer only chooses which computer's chat you see
> (`docs/remote.md`, *The PWA as a device*). The flow below is kept as it was designed.

```mermaid
flowchart TD
  open([Open app.hersir.dev]) --> A1[A1 Sign in]
  A1 -->|Continue with Google| G[Google's account picker]
  G -->|cancelled| A13[A13 Google cancelled]
  G -->|email not verified| A14[A14 Not verified]
  G -->|no Hersir account| A15[A15 No account]
  G --> A16[A16 Code after Google]
  A1 -->|Continue with email| A2[A2 Email and password]
  A2 --> A3[A3 Authenticator code]
  A3 -->|a wrong code| A4[A4 Wrong code] --> A3
  A2 -->|Forgot password?| A10[A10 Link sent] -->|the email's link| A11[A11 New password] --> A3
  A2 -->|Create one| A7[A7 Create an account] --> A8[A8 Check your email] --> A9[A9 Set up two-step sign-in]
  A15 -->|Create an account| A7
  A16 & A3 & A9 --> A12{{"A12 Sign in Hersir web?, only if it stays (open point 7)"}}
  A12 --> P1[P1 Pick a computer, skipped with one]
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
| With Google, one computer | No Google | 5: Continue with Google, pick the Google account, type the code, click Add on the computer, Open the chat |
| With email, two computers | 9 (steps 1 to 9 in the table above) | 6: Continue with email, email and password, the code, pick a computer, click Add on it, Open the chat |
| The approval page | Step 4 | One more tap (Sign in) if it stays: open point 7 |
| Trips to the computer | 2, one four levels deep in its Settings | 1: Hersir there asks by itself |
| Typed on the phone for pairing | A 40-character code, or a QR scan | Nothing |
| Coming back after the sign-in ran out | Sign in and pair every computer again | Sign in: the computers are back (A5) |

What goes: opening Add a device on the computer (step 5), the QR or the typed code (step 6), the phone's name (step
7's field, now in Devices) and Add to Home Screen between pairing and the chat (step 9, now A1's last line and I1).
Why each step that stays is there:

| Step | Why it stays |
|---|---|
| A1, sign in | The account owns the computers: without it the phone can't list them or reach them through the relay. |
| Google's picker, or A2 | Shows it's you. Google's is one tap on a phone already signed in to Google. |
| A3 or A16, the code | Every Hersir Cloud account has two-step sign-in (A8, A9), so the code comes after Google too: open point 1. |
| A12, the approval | Only if it stays: open point 7. |
| P1, pick a computer | Only with two or more; with one, the phone goes straight to P2. |
| P2 and Add on the computer | A person at the computer says yes: a sign-in alone must not open a computer's agents to a phone. The two numbers make sure the request the computer shows is this phone's, not a look-alike. |
| P3, paired | One tap that says which computer said yes and what opens; the chat is next. |

### Words that change

| Where | Now | In this design |
|---|---|---|
| S1's title and text | Sign in to Hersir Cloud. *See and work on your computers' projects from this phone: their boards, cards and chats.* | **Hersir on your phone.** Chat with the Chief on your computer and answer what waits for you, from anywhere. |
| S1's button | Sign in | Continue with Google, Continue with email |
| The approval page | Sign in Hersir web? (Passport's words) | **Sign in Hersir web?** Hersir web on this phone asks to sign in as you@example.com. It gets its own key, which you can remove in Devices. Only continue if you started this in Hersir. |
| S3 | Pair with a computer, three numbered steps | **Pick a computer.** These computers are signed in to your account. The one you pick asks to add this phone. |
| S4 | Accept this phone on PC: it asks 'Add iPhone (Safari) to PC?' and what it may do. | **Add this phone on PC.** PC asks now. Check that it shows these two numbers, then click Add there. |
| S4, done | Paired with PC, **Open PC's board** | **PC added this phone**, **Open the chat** |
| A wrong code | That pairing code has a typing mistake | No pairing code to type. A4: That code didn't work. Codes change every 30 seconds: type the one it shows now. |
| The empty chat | Ask Chief. It can add clients, projects and tasks, set up agents, write docs… | **Ask the Chief.** It works on PC and answers here. |
| Suggestions | Add a client, Plan a project, Set up my team | What needs me?, What's running now?, What changed today? |
| The text box | Message the Chief. It reads it at its next step | Message the Chief; the status line says *Working · 12 s* |
| After Send | Nothing until the computer has it | Sending… under the message |
| Offline | No connection, instead of the chat | No connection. What is here stays, and a new message waits on this phone. The message: Waits for the connection · Cancel |
| The computer asleep | | PC is asleep since 14:05. The Chief answers when it wakes. **Switch** |
| What waits | 1 waiting for you · 1 of 1 | Waiting's count in the Places bar; **Waiting for you**, 3 things on PC |
| The Chief's answers | 1 Yes | Deploy now, Wait for QA |
| A card's link | Open this on a computer. HT-1 opens in Hersir on PC. | The card's page (B2) |
| The board on the phone | | Read-only on the phone. Ask the Chief to move or change a card. |
| The computer menu | YOUR COMPUTERS | The top bar's PC ⌄; **Computers** in Switch computer and in Devices |
| Sign out | You pair it again with each computer after you sign in | **Sign out of this phone?** This phone forgets PC and MacBook. To use them here again, sign in and pair each one. |
| The sign-in ran out | Signed out, every pairing gone | **Sign in again.** Your sign-in on this phone ran out. PC and MacBook stay paired: sign in and they're back. |
| The plan | cloud.hersir.dev's account page | No plan; Active; Cancelled · active until 1 January 2027; Payment failed; Ended on 1 December 2026, each with what it means for the phone (PB1 to PB5). After Stripe: Hersir Personal is on. Thank you. (PB8) |

### Open points for Jefsev

1. **The code after Google.** Every Hersir Cloud account has two-step sign-in, so A16 asks for Hersir's code after
   Google too. Proposed: keep it, because Google doesn't reliably tell a site whether its own two-step check ran, and
   without the code Google would be the weaker way in.
2. **Two numbers instead of a code.** Proposed: a signed-in phone pairs by picking the computer and checking two
   numbers; the QR link stays only for a phone that isn't signed in. The typed 40-character code goes.
3. **Inter or Atkinson Hyperlegible** (clash 4): the website's Inter as drawn, or the app's font at the same sizes,
   which Claude also offers in its app.
4. **The board's first action after read-only.** Proposed: Move to, from a card's page (step 3).
5. **On a real iPhone:** whether the Home Screen app starts with what the Safari tab stored (*The PWA now*, 7).
6. **Can Continue with Google make an account?** Proposed: no. Google signs in to an account that exists, and A15
   offers Create an account, because Delete account and the two-step set-up ask for the account's password, which an
   account made with Google wouldn't have.
7. **Drop the approval page for Hersir web?** Proposed: drop it for Hersir web only. Hersir web is Hersir Cloud's own
   app, the person signed in on cloud.hersir.dev a moment ago to come back to app.hersir.dev, and the question reads
   as a warning about Hersir itself. It stays for Hersir on a computer. A12 draws it in the app's look in case it
   stays.
8. **Places without labels.** Apple's guide asks for a one-word label under each tab icon (source 21); Claude's new
   bar has none. Proposed: no labels, because there are three places, each with its title in the top bar, and the
   icons have names for screen readers. If Jefsev wants labels, they go under the icons in Inter at 13 px (no text is
   smaller) and the bar grows by 16.

## Proposed build cards (not made)

Each fixes what *What's wrong now* names: R for round 2's design, S for sign-in and pairing, C for the chat.

1. **The PWA's tokens, type and icons in the Website 3 look** (`web.css` and the PWA's token file, both themes, the
   dots; one icon set at a 1.5 px stroke in three sizes). Fixes R1, R4 and the look: everything below builds on it.
2. **Sign in with Google or email, in the app's look** (Hersir Cloud's sign-in pages in its repository: sign in,
   create an account, verify email, two-step set-up and code, forgot and new password, the approval page; Continue
   with Google with its three errors and the code after it; `signin.ts`, `screens.tsx` S1). A1 to A16. Fixes S1, S2.
3. **Pair by picking a computer** (Hersir Cloud lists the account's computers to a signed-in phone and passes a pairing
   request; the computer asks *Add iPhone to PC?* by itself with the two numbers both sides work out from both keys;
   `pair.ts`, `pairing.ts`, `src-tauri/src/remote/pairing.rs`, the desktop's dialog). P1 to P6. Fixes S3 to S6. The
   QR link stays for a phone that isn't signed in yet; the typed code goes.
4. **Keep the computers when a token runs out; Sign out as a sheet** (`main.ts` `signOut`, `WebSettings.tsx`). A5, A6,
   S2. Fixes S8.
5. **The Places bar, the side menu and the top bar** (Chat, Waiting, Board under the text box; ☰ with search, Earlier
   chats and you; the computer's name with Switch computer; `WebApp.tsx`, `components/phone`). C9, C10. Fixes R2, C10.
6. **The text box and sending on a phone**: the rounded box with **+**, Send and a square Stop; the message shows at
   once with *Sending…*; the status line with the live dot; the steps folded into one line; the phone's three
   suggestions; the Places bar hidden while typing (`ChatThread.tsx`, `Composer.tsx`, `PhoneAttach.tsx`,
   `lib/chat.ts`). C1 to C3. Fixes R5, R6, C1 to C4.
7. **Offline and reconnecting**: the chat stays readable under a band, a message waits on the phone with Cancel, a new
   session keeps the list and the place (`WebApp.tsx`, `client.ts`). C6, C7. Fixes C5, C6.
8. **Blocks on a phone**: answers without numbers, the permission question with who, what and where, a card's and a
   pull request's block (`AskBlock.tsx`, `WaitingForYou.tsx`, `ChatCard.tsx`). C4, C5. Fixes C8.
9. **Waiting for you as a place** (the list, one item open, answered; the count in the Places bar). W1 to W3. Fixes
   C9.
10. **Earlier chats with search** (in the side menu, and a search field over the full list). C8, C9. Fixes C7.
11. **The board, read-only** (step 1: a project's columns as tabs, cards as rows, a card's page with its text, column,
    runs and comments, and *Ask the Chief about HT-131*). B1, B2. Fixes R3, S1's promise and the card link's dead end.
12. **Account, Devices, and Plan and billing on app.hersir.dev** (step 2, with Teams phase 1: Hersir Cloud's API from
    the PWA, `POST /api/v1/billing/checkout` and `/portal`, links out to cloud.hersir.dev for sign-in and security).
    AC1, DV1, PB1 to PB9. Fixes the one line THIS PHONE has now.
13. **Install and notifications** (the install hint on the sign-in screen on iPhone, the browser's own Install on
    Android, the notification kinds as switches). I1, N1. Fixes S7.
14. **The later steps of the desktop app on the web** (steps 3 to 5 in *The desktop app on the web*), one card each
    when their turn comes.
