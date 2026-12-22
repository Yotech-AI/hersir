# Hersir Cloud Teams: every screen (HT-134, HT-a)

The design for Teams, so HT-b, HT-d and HT-f, and the desktop's Teams parts, build from one place. It draws the screens
of research 5.1 (`docs/research/hersir-cloud-teams.md`) in every state, with their final texts:

- **app.hersir.dev**: the workspace's home, members, invite and accept, roles, remove and leave (with the code), the
  audit log and its export, plan and seats, the account pages as they move, and the read-only board and card;
- **the desktop**: Settings → Hersir Cloud → Workspaces, Share with a workspace, Open on this computer, a shared
  project in the sidebar, a shared card with Take and "Taken by", the outbox's line, and the conflicts of 3.3;
- **the phone**: the members list, an invite's accept page and the read-only board.

Out of scope, so not drawn: Cloud Agents (HT-g), files on shared cards, shared docs and Memory, guests (5.6), the invite
email itself and Stripe's own pages.

## Where the frames are

**Figma:** file Giz-AI, page **Hersir Cloud Teams (HT-134)**, node `725:2`:
<https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI?node-id=725-2>. 89 screens, each dark and light: 178 frames in
four sections.

| Section | Node | Frames |
|---|---|---|
| app.hersir.dev at a computer's width (web) | `726:2` | TW01–TW47 |
| Desktop app | `726:3` | TD01–TD30 |
| Desktop app: the conflicts of 3.3 | `726:4` | TC01–TC08 |
| Phone (HT-129's look) | `726:5` | TP01–TP04 |

In each section a screen's dark frame is above its light one. A frame is named `<id> <what it shows> · dark` (or
`· light`); the id is the one in the tables below.

**HTML:** the frames are made in this folder, from the desktop app's own CSS and icons, so they look as the app draws
them (HT-132 did the same):

```sh
source scripts/env.sh && node design/teams/build.mjs          # every frame
source scripts/env.sh && node design/teams/build.mjs '^TD2'   # only the ids that match
```

It writes `design/teams/out/` (not committed): `all.html` (every frame, to look at in a browser), `batch-NN.html` (at
most 20 frames each, for Figma) and `frames.json` (ids, titles, sizes).

| File | What's in it |
|---|---|
| `lib.mjs` | The app's CSS read as it is (`src/styles/*.css`, fonts pointed at `src/assets`), lucide-react's icons as the app renders them, the made-up people and projects, the few parts Teams adds (`TEAMS_CSS`) and the shell's helpers. |
| `web.mjs` | TW01–TW47, app.hersir.dev. |
| `desktop.mjs` | TD01–TD30 and TC01–TC08, the desktop app. |
| `phone.mjs` | TP01–TP04, in HT-129's phone look (its colours, Inter and Geist Mono). |
| `build.mjs` | Writes the frames, dark and light. |

**Into Figma:** Figma's MCP `html_to_figma` with the selector `.frame`, a batch at a time, on page `725:2`; then each
frame gets its name and place. Three things in `lib.mjs` are there only for that import, and don't change the look:

- the batches carry the font files as data URIs (without them the import measures every text in a fallback and writes
  Inter);
- in a frame the page's top bar is the island's first line (the app places it over `.main` from inside
  `.page-island`, which clips, and the import dropped it);
- a select is drawn with its chevron icon on the right and a checkbox as a box with a tick (the import put the
  chevron on the left and dropped the tick), and a table cell has no max-width (the import cut the rows' lines).

## What it's built on

- **HT-132's shell** (`design/app-web/README.md`, Figma page `689:2`): the web sidebar with the switcher on top
  ("Y Yotech ⌄", or "On PC ⌄" for a computer), WORK, PROJECTS, then a **WORKSPACE** section; the foot's Usage (later),
  Account and Settings; Account, Devices and Plan and billing in the Settings window. Its sizes: **1390×868** for
  every web screen, and Members and Audit log at **1280×800** too (TW46, TW47).
- **HT-129's phone** (`design/pwa-2/README.md`, page `664:2`): 375×812, its colours, 52 px pill buttons, 8 px dots,
  the Places bar.
- **The desktop's tokens** (`design/tokens.json` → `src/styles/tokens.css`), dark and light, and its fonts Atkinson
  Hyperlegible Next and Mono. Nothing new in the tokens.
- **HT-136's parts**, which this design brings to their final look: `src/components/WorkspacesSettings.tsx`,
  `src/components/ShareProject.tsx` and the words in `src/lib/teams.ts` (see *Texts that differ from HT-136's* below).

The people and names are made up, as HT-129 and HT-132 have them. **You are Sam Jansen** (you@example.com), with two
computers, **PC** (Windows) and **MacBook**. Workspaces: **Yotech** (you're an owner) and **Kade Logistics** (you're a
viewer). Yotech's members: Ana Ruiz (admin, PC), Ben Smit (member, MacBook), Lotte de Vries (member, no computer yet),
and a viewer, Marloes Bakker. Projects: **Groene Fiets webshop** `GFW` (orange, shared from Ana's PC), **Kade portal**
`KADE` (pink, shared from your PC), your own **Shop** `SHOP` (blue, not shared), and Kade Logistics' **Tracking app**
`TRK` (violet, Joris Kok's).

## The colour rules as drawn

- **Gold `--needs` only for a card that waits for your Take**: the card's gold edge and "Waits for your Take" on the
  board (TD18), the Take button (TD21, TD24, TD26, TD30), and "Assigned to you" in Waiting for you (TD30). Nothing
  else is gold: a failed payment is danger red, an invite that waits has a hollow dot.
- **Teal `--live` only for an agent working now**, yours or a teammate's: "Frontend Agent" and "Frontend for Ben" on
  the board (TD18, TW42, TP04), Working now on the Overview (TW04, TW05), the Agent run's dot (TD22, TD25, TW44).
- **A role is a plain chip** (Owner, Admin, Member, Viewer), never a colour; a menu on the chip when you may change it.
- **A status shown by colour has its dot**: Active (green), Payment failed (red), Ended (hollow); an invite that waits
  or ran out (hollow); a change not sent (red); the audit log's failed check (red, with its icon).
- Projects keep their own colours, orange among them, each with its dot. The desktop's own status icons stay as they
  are (In progress is its yellow `--st-progress`, not gold).
- No Inbox, New task or New chat.

## Design decisions

- **The workspace's places on app.hersir.dev**: Overview, Members, Audit log (owners and admins) and Plan and seats
  (owners), in the sidebar's WORKSPACE section, as HT-132 drew it. **Rename** is on the Overview, beside the name;
  **Delete the workspace** is at the end of Plan and seats, where it ends the plan.
- **Make a workspace** is in the switcher (TW01), on app.hersir.dev only: the desktop links there (TD03).
- **The Overview** says what's left to do for a new workspace (TW03: make it, pick a plan, invite, share), and later
  what's working now, the shared projects, the members and the latest on the boards (TW04).
- **The code** (the authenticator's) is one 6-digit field in the dialog itself, never a second step, with one line on
  why it's asked. Leave asks no code (5.3).
- **Removing a member asks what happens to their cards**: give them to someone, where each waits for that member's
  Take, or unassign them (TW15).
- **A shared project on the desktop** sits in a sidebar section named after its workspace (YOTECH), with no "shared"
  marker: the section says it. Your own projects stay under PROJECTS.
- **The outbox is a line in the sidebar's foot** ("2 changes wait to be sent", "Offline: 3 changes wait to be sent",
  "1 change not sent"), which opens the list with Try again and Drop (TD19). Settings → Hersir Cloud lists them too
  (TD01).
- **Take lives in the card's Agent run**, where Run is today, and in Waiting for you; "Taken by" is a property under
  the assignee, and on the board's card.
- **The assignee picker lists the workspace's members** with their computers; a member without one can't take cards
  (TD23).
- **A conflict shows where it happened**, with both versions and one choice (TC01), never as a separate page.
- **The web board and card are the desktop's own**, read-only (phase 2): no drag, no buttons that write, and one line
  at the foot: "Read-only for now. Cards change on the computers that share them."

## Prices (decision 0005, T6)

Hersir Team: **€10 a seat a month, billed yearly (€120 a seat a year)**, or **€12 a seat a month** monthly, **at least 2
seats**, without VAT. One seat for each owner, admin and member; **viewers are free, up to 10**. A seat includes Hersir
Personal for that member. Drawn in TW03, TW10, TW11, TW25–TW29, TW38, TW39: 4 seats yearly is €480 a year; 5 seats
€600; 6 seats €720.

## The frames

Each row: the frame, its nodes (dark, light), the component it is or changes, and the calls and commands of 5.3 it
shows. "New" means a component that doesn't exist yet; the card that builds it picks its file.

### app.hersir.dev (1390×868 unless noted)

| Id | Frame | Dark | Light | Component | 5.3 calls |
|---|---|---|---|---|---|
| TW01 | Switcher: your computers, workspaces, Make a workspace | `728:2` | `728:345` | HT-132's switcher (the web `Sidebar.tsx` head, `HostChip.tsx`'s menu) | `GET /workspaces`; Reverb `workspaces.changed` |
| TW02 | Make a workspace | `728:688` | `728:910` | New: Make a workspace dialog (the app's ask) | `POST /workspaces` |
| TW03 | Overview, a new workspace | `728:1132` | `728:1325` | New: the workspace's Overview page | `GET /workspaces`, `PATCH /workspaces/{ws}` (Rename) |
| TW04 | Overview, owner | `728:1518` | `728:1791` | Overview | `GET /workspaces/{ws}/members`, `GET …/changes?after=`; Reverb `ws.changed`, `claim.changed`, `members.changed` |
| TW05 | Overview, as a viewer | `728:2064` | `728:2241` | Overview, read-only | as TW04 |
| TW06 | Members, owner | `728:2418` | `728:2766` | New: Members page (the app's `.grid` table, as Users) | `GET …/members`, `GET …/invites`, `DELETE …/invites/{id}` (Withdraw), `POST …/invites` (Send again); Reverb `members.changed` |
| TW07 | Members, a role picked (roles) | `728:3114` | `728:3500` | The role chip's menu | `PATCH …/members/{member_id}` †, `DELETE …/members/{member_id}` † |
| TW08 | Members, as a member | `728:3886` | `728:4130` | Members, read-only | `GET …/members` |
| TW09 | Members, only you | `728:4374` | `728:4575` | Members, empty | `GET …/members` |
| TW10 | Invite people | `728:4776` | `728:5199` | New: Invite dialog | `POST /workspaces/{ws}/invites` `{ email, role }` |
| TW11 | Invite, no free seat | `728:5622` | `728:6045` | Invite dialog | `POST …/invites`, refused: no seat (not in 5.3, see Open points) |
| TW12 | Invite, already in Yotech | `728:6468` | `728:6891` | Invite dialog | `POST …/invites`, refused: already a member (not in 5.3) |
| TW13 | Change a role, with the code | `728:7314` | `728:7694` | New: role ask with the code field | `PATCH …/members/{member_id}` † `{ role, code }` |
| TW14 | Change a role, wrong code | `728:8074` | `728:8456` | role ask | `403 code_required` (a code given, and wrong) |
| TW15 | Remove a member, with the code | `728:8838` | `728:9253` | New: remove ask | `DELETE …/members/{member_id}` † `{ code, reassign_to? }` |
| TW16 | Remove a member, wrong code | `728:9668` | `728:10092` | remove ask | `403 code_required` |
| TW17 | Leave the workspace | `728:10516` | `728:10771` | New: leave ask (Members' own row menu, Account's Leave) | `DELETE …/members/{your member_id}` (no code) |
| TW18 | Leave, the only owner | `728:11026` | `728:11388` | leave ask, refused | from `GET …/members` (a server answer for it: Open points) |
| TW19 | Audit log | `728:11750` | `728:12103` | New: Audit log page (`.grid`) | `GET /workspaces/{ws}/audit?before=&limit=100`, `GET …/audit/heads?since=` |
| TW20 | Audit log, the check failed | `728:12456` | `728:12823` | Audit log with its notice | `GET …/audit/heads` (the chain doesn't match a signed head) |
| TW21 | Audit log, nothing matches | `728:13190` | `728:13358` | Audit log, filtered | `GET …/audit` |
| TW22 | Audit log, as a member | `728:13526` | `728:13651` | Audit log, no access | `403 role` |
| TW23 | Export the audit log, with the code | `728:13776` | `728:14175` | New: export dialog | `POST /workspaces/{ws}/audit/export` † `{ from, to, code }` → CSV |
| TW24 | Export, wrong code | `728:14574` | `728:14980` | export dialog | `403 code_required` |
| TW25 | Plan and seats, no plan | `728:15386` | `728:15577` | New: Plan and seats page | `POST /billing/checkout` `{ workspace_id, seats }` → `{ url }` |
| TW26 | Plan and seats, active | `728:15768` | `728:15990` | Plan and seats | `GET /workspaces` (`seats`, `status`), `POST /billing/portal` |
| TW27 | Change seats | `728:16212` | `728:16464` | New: seats dialog | a seats change (not in 5.3: Open points) |
| TW28 | Plan and seats, payment failed | `728:16716` | `728:16958` | Plan and seats with its notice | `GET /workspaces` (`status`), `POST /billing/portal` |
| TW29 | Plan and seats, ended: read-only | `728:17200` | `728:17435` | Plan and seats | `GET /workspaces` (`status`, read-only until), `POST /billing/checkout` |
| TW30 | Delete the workspace | `728:17670` | `728:17939` | New: delete ask (type the name, the code) | `DELETE /workspaces/{ws}` † `{ code }` |
| TW31 | Accept an invite, signed out | `728:18208` | `728:18246` | New: the invite page, `https://app.hersir.dev/invite#t=<token>` | cloud.hersir.dev's sign-in, and back |
| TW32 | Accept an invite, signed in | `728:18284` | `728:18339` | invite page | `POST /invites/accept` `{ token }` |
| TW33 | Accept an invite, joined | `728:18394` | `728:18431` | invite page | answer of `POST /invites/accept` |
| TW34 | Invite ran out | `728:18468` | `728:18499` | invite page | refused: ran out (not in 5.3) |
| TW35 | Invite used or withdrawn | `728:18530` | `728:18561` | invite page | refused: used or withdrawn (not in 5.3) |
| TW36 | Invite for another account | `728:18592` | `728:18625` | invite page | refused: another account (not in 5.3) |
| TW37 | Invite, no free seat | `728:18658` | `728:18689` | invite page | refused: no seat (not in 5.3) |
| TW38 | Account, with workspaces | `728:18720` | `728:18900` | HT-132's Account (Settings window, AC1) with a Workspaces section | `GET /workspaces`, Leave: `DELETE …/members/{your member_id}` |
| TW39 | Plan and billing, a seat includes Personal | `728:19080` | `728:19246` | HT-132's Plan and billing (PB2) | `GET /workspaces`, `POST /billing/portal` |
| TW40 | cloud.hersir.dev: your account moved | `728:19412` | `728:19460` | cloud.hersir.dev's account page (Hersir Cloud's repository) | none |
| TW41 | cloud.hersir.dev: Delete account, with workspaces | `728:19508` | `728:19578` | cloud.hersir.dev's Delete account | `GET /workspaces` |
| TW42 | Board, read-only, a workspace's projects | `728:19648` | `728:20028` | `Board.tsx`, read-only | `GET /workspaces/{ws}/projects/{project_id}/rows`, `GET …/changes?after=`; Reverb `ws.changed`, `claim.changed` |
| TW43 | Board, read-only after the plan ended | `728:20408` | `728:20801` | `Board.tsx` with its notice | as TW42 |
| TW44 | A shared card, read-only | `732:2` | `732:347` | `TaskPage.tsx`, read-only | `GET …/rows` (cards, comments, `run_summaries`) |
| TW45 | A shared card, its runs' summaries | `732:692` | `732:1053` | `TaskPage.tsx`, the Runs tab | `GET …/rows` (`run_summaries`) |
| TW46 | Members at 1280 (1280×800) | `728:22606` | `728:22954` | Members | as TW06 |
| TW47 | Audit log at 1280 (1280×800) | `728:23302` | `728:23655` | Audit log | as TW19 |

† needs the authenticator's code (5.3).

### The desktop (1390×868; a part is drawn at its own size)

| Id | Frame | Dark | Light | Component | 5.3 commands |
|---|---|---|---|---|---|
| TD01 | Settings → Hersir Cloud → Workspaces | `728:24008` | `728:24378` | `WorkspacesSettings.tsx` in `CloudSettings.tsx` (`SettingsWindow.tsx`) | `workspaces()`, `workspaceOpen`, `workspaceClose`, `outbox()`, `outboxRetry`, `outboxDrop`; events `workspaces-changed`, `outbox-changed` |
| TD02 | Workspaces, signed out (900×220) | `728:24748` | `728:24769` | `WorkspacesSettings.tsx` | none |
| TD03 | Workspaces, none yet (900×240) | `728:24790` | `728:24819` | `WorkspacesSettings.tsx` | `workspaces()` → `[]` |
| TD04 | Workspaces, looking (900×240) | `728:24848` | `728:24877` | `WorkspacesSettings.tsx` | `workspaces()` waiting |
| TD05 | Workspaces, Hersir Cloud can't be reached (900×240) | `728:24906` | `728:24935` | `WorkspacesSettings.tsx` | `workspaces()` fails |
| TD06 | Workspaces, the audit log changed (owner, admin; 900×380) | `728:24964` | `728:25047` | `WorkspacesSettings.tsx` with its notice | `GET …/audit/heads` (the core's check) |
| TD07 | Open a workspace on this computer | `728:25130` | `728:25474` | New: open ask | `workspaceOpen(workspaceId)` (`POST …/devices`) |
| TD08 | Close a workspace on this computer | `728:25818` | `728:26162` | New: close ask | `workspaceClose(workspaceId)` (`DELETE …/devices/{device_id}`) |
| TD09 | Share with a workspace | `732:1414` | `732:1679` | `ShareProject.tsx` on `ProjectPage.tsx` | `workspaces()`, `shareProject(projectId, workspaceId)` |
| TD10 | Share, sending the board | `732:1944` | `732:2212` | `ShareProject.tsx` | `shareProject` working (`POST …/projects`) |
| TD11 | Share, the key is taken in the workspace | `732:2480` | `732:2748` | `ShareProject.tsx` | `409 exists` |
| TD12 | Share, no workspace to share with | `728:28102` | `728:28364` | `ShareProject.tsx` | `workspaces()` → `[]` |
| TD13 | Share, your role can't share | `728:28626` | `728:28888` | `ShareProject.tsx` | every workspace's role is viewer (`403 role`) |
| TD14 | Shared: Stop sharing | `728:29150` | `728:29375` | `ShareProject.tsx`'s stop ask | `unshareProject(projectId)` |
| TD15 | Open a shared project on this computer | `732:3016` | `732:3519` | New: Open on this computer dialog | `openSharedProject(workspaceId, projectId, folder, columns)` |
| TD16 | Open, the folder isn't its clone | `732:4022` | `732:4523` | Open on this computer | the folder's remote doesn't match |
| TD17 | Open, the key is taken on this computer | `732:5024` | `732:5545` | Open on this computer, with Rename mine | the key check before `openSharedProject` |
| TD18 | A shared project in the sidebar and its board | `728:32626` | `728:33051` | `Sidebar.tsx` (a section per workspace, the foot's line), `Board.tsx` | `sharedProjects()`, `members()`, `cardClaim()`, `outbox()`; events `claims-changed`, `outbox-changed`, `rows-changed` |
| TD19 | A change not sent: Try again or Drop | `728:33476` | `728:33941` | the outbox's list, from the sidebar's line | `outbox()`, `outboxRetry(id)`, `outboxDrop(id)`; refused with `409 version` / `409 deleted` |
| TD20 | Offline: changes wait, a card made offline | `728:34406` | `728:34834` | `Sidebar.tsx`'s line, `Board.tsx` (a card without its number) | `outbox()`; the number comes with `accepted[].identifier` |
| TD21 | A shared card waits for your Take | `732:6066` | `732:6474` | `TaskPage.tsx`, `RunPanel.tsx` (Agent run), `Properties.tsx` (Taken by) | `cardClaim(taskId)` → none, `takeCard(taskId)` |
| TD22 | A shared card taken by Ben, working | `732:9442` | `732:9852` | `TaskPage.tsx`, `RunPanel.tsx` | `cardClaim(taskId)` → Ben's; event `claims-changed` |
| TD23 | Assign a shared card: the members | `732:7696` | `732:8154` | `Properties.tsx`'s assignee picker (`ItemPicker.tsx`) | `members(workspaceId)` |
| TD24 | Offline: Take waits | `732:8612` | `732:9027` | `RunPanel.tsx` | `takeCard` can't reach Hersir Cloud |
| TD25 | Agent run: taken by you, working here (820×200) | `728:38654` | `728:38685` | `RunPanel.tsx` | `cardClaim` → yours here; Stop: `releaseCard(taskId)` |
| TD26 | Agent run: nobody has taken it (820×200) | `728:38716` | `728:38746` | `RunPanel.tsx` | `takeCard(taskId)` |
| TD27 | Agent run: someone took it first (820×170) | `728:38776` | `728:38797` | `RunPanel.tsx` | `409 claimed` `{ member_id, device_name }` |
| TD28 | Agent run: taken by you on another computer (820×200) | `728:38818` | `728:38843` | `RunPanel.tsx` | `cardClaim` → yours, on MacBook |
| TD29 | Agent run: as a viewer (820×160) | `728:38868` | `728:38887` | `RunPanel.tsx` | `cardClaim`; a viewer can't take |
| TD30 | Waiting for you: cards assigned to you (820×300) | `728:38906` | `728:38962` | `chat/WaitingForYou.tsx` | `takeCard(taskId)` |

### The conflicts of 3.3 (desktop parts, 860 wide)

| Id | Frame | Dark | Light | Component | 5.3 |
|---|---|---|---|---|---|
| TC01 | Conflict: two edits of the description | `728:39018` | `728:39064` | `TaskPage.tsx`'s Description | `409 version` with the row; Use mine sends again on the new version, Keep Ana's is `outboxDrop` |
| TC02 | Conflict: the card was deleted while you wrote | `728:39110` | `728:39136` | `TaskPage.tsx` | `409 deleted` |
| TC03 | Conflict: two moves, the later stands | `728:39162` | `728:39199` | `TaskPage.tsx`'s Activity | the order of `GET …/changes` |
| TC04 | Conflict: your claim ran out while offline | `728:39236` | `728:39264` | `RunPanel.tsx` | `PUT …/claims/{task_id}` fails; `claim.changed` |
| TC05 | A comment that looks like a secret | `728:39292` | `728:39327` | `TaskPage.tsx`'s comment | the core's secret check before `POST …/changes` |
| TC06 | You were removed from the workspace | `728:39362` | `728:39381` | a notice (where Hersir tells you) | Reverb `member.removed`; event `workspaces-changed` |
| TC07 | You became a viewer | `728:39400` | `728:39418` | a notice | `members.changed`; `403 role` on the outbox |
| TC08 | The audit log changed | `728:39436` | `728:39458` | a notice (owners and admins) | `GET …/audit/heads` |

### The phone (375×812)

| Id | Frame | Dark | Light | Component | 5.3 calls |
|---|---|---|---|---|---|
| TP01 | Phone: members | `728:40072` | `728:40186` | HT-129's phone shell (`src/web`), new Members screen | `GET …/members`, `GET …/invites` |
| TP02 | Phone: an invite, signed out | `728:40300` | `728:40345` | the invite page at a phone's width | cloud.hersir.dev's sign-in |
| TP03 | Phone: accept an invite | `728:40390` | `728:40445` | the invite page | `POST /invites/accept` |
| TP04 | Phone: the board, read-only | `728:40500` | `728:40582` | HT-129's board, read-only | `GET …/rows`, `GET …/changes`; Reverb `ws.changed` |

## The parts Teams adds

All in `TEAMS_CSS` (`lib.mjs`), made of the app's tokens only. The rest is the app's own classes.

| Part | Where |
|---|---|
| `.ws-switch`, `.ws-mark` | the switcher: a workspace is a letter in a square, the name cut at 84 px |
| `.later` | "later" at the end of a sidebar row (Usage) |
| `.ws-page`, `.ws-col`, `.ws-sec`, `.ws-rows`, `.ws-row`, `.ws-steps`, `.facepile` | the Overview, Plan and seats, Settings' rows |
| `.mem`, `.role` | a member's line (initials, name, email) and the role chip |
| `.dotw`, `.d.live/.needs/.ok/.fail/.off` | a status with its 8 px dot |
| `.code6` | the authenticator's 6 digits |
| `.ask.wide`, `.ask .fld`, `.role-opt(s)`, `.stepper` | the dialogs: fields, the role choices, the seats' − and + |
| `.claim`, `.btn.take` | the Agent run's line, and Take (gold) |
| `.wrote` | "Written by … · changed by …" under a card's title |
| `.who-tag`, `.live-tag`, `.take-tag`, `.card.waits` | on a board card: taken by, working now (teal), waits for your Take (gold) |
| `.notice`, `.notice.fail` | a notice above a page or in a dialog |
| `.side-line`, `.side-line.fail` | the outbox's line in the sidebar's foot |
| `.conflict` | the two versions side by side |
| `.inv*`, `.btn.google` | the invite page |

## Final texts

The frames' own words, word for word; a frame's sample data (card titles, names, dates) isn't repeated here.

### Switcher, Make a workspace, Overview

- Switcher (TW01): YOUR COMPUTERS: "PC", "On · Windows"; "MacBook", "Asleep since 08:12". WORKSPACES: "Yotech", "2
  projects shared · 5 members", Owner; "Kade Logistics", "1 project shared", Viewer. "Make a workspace", "Add a
  computer".
- Make a workspace (TW02): "Make a workspace". "Where your team shares projects: their boards, cards and comments.
  You're its owner." Name. "Members join once it has a plan. You pick one after this, in Plan and seats." Cancel,
  **Make workspace**.
- Overview, new (TW03): "You made Yotech and you're its owner. What's left before your team works on one board:"
  1 "Make the workspace": "Done. Only you are in it." 2 "Pick a plan": "Members need a seat: €10 a seat a month, billed
  yearly, or €12 monthly, at least 2 seats, without VAT. Viewers are free, up to 10." (Plan and seats) 3 "Invite
  people": "By email, each with a role. They sign in with a Hersir Cloud account of their own." (Invite) 4 "Share a
  project": "In Hersir, on the computer the project is on: the project's page, Share with a workspace. Its board goes
  up; its code, logs and keys stay on that computer." Shared projects, "none yet": "A project shows here once someone
  shares it from Hersir on their computer."
- Overview (TW04): "Yotech" Rename. "Your team's shared projects. Agents run on each member's own computer." Working
  now, "2 agents": "Frontend Agent for Ben Smit", "GFW-7 Wishlist: share a list by link", "MacBook · 12 min". Shared
  projects: "9 open cards · 2 in Review · shared from Ana Ruiz's PC", Open board. Members: "Sam Jansen, Ana Ruiz, Ben
  Smit and Lotte de Vries", "and 1 viewer · Hersir Team, 4 of 5 seats used". Latest on the boards, All activity: "Ana
  Ruiz moved KADE-3 to Review", "Ben Smit took GFW-7 on MacBook", "Lotte de Vries made GFW-9".
- As a viewer (TW05): "You're a viewer: you read its boards, cards and comments, and change nothing." "Joris Kok,
  Marloes Bakker", "and 2 viewers, you among them".

### Members, roles, invites

- Members (TW06): "Members 5", **Invite**. Columns: Name, Role, Computers, Joined. Groups: MEMBERS, VIEWERS, INVITES.
  "Sam Jansen (you)"; "None yet" (no computer). An invite: "Sent by Ana Ruiz on 18 Dec", "Waits, until 25 Dec",
  Withdraw; "Ran out on 15 Dec", Send again. Foot: "4 of 5 seats used · 1 of 10 free viewers · Hersir Team, yearly",
  Plan and seats.
- The role menu (TW07): ROLE. "Owner": "Everything, also the plan, the seats and deleting Yotech. There can be
  several." "Admin": "Invites people, changes roles, removes members, reads the audit log." "Member": "Makes, moves
  and comments on cards, takes them on their computer, shares projects." "Viewer": "Reads the boards, cards and
  comments. Free, up to 10." "Remove from Yotech".
- As a member (TW08): "Only owners and admins invite people and change roles: Sam Jansen and Ana Ruiz."
- Only you (TW09): "Only you so far. Invite the people you work with: each gets an email with a link, and signs in
  with a Hersir Cloud account of their own."
- Invite (TW10–TW12): "Invite people to Yotech". Emails, "Add an email": "One or more. Each gets an email with a link
  that works once, for 7 days." Role: "Member": "Makes, moves and comments on cards, and takes them on their own
  computer. Uses a seat." "Admin": "A member who also invites people, changes roles and reads the audit log. Uses a
  seat." "Viewer": "Reads the boards, cards and comments. Free, up to 10." Under it: "Viewers need no seat: 9 of 10
  free viewers left." or "Uses 1 of the 1 seat left." "The email says that Yotech keeps an audit log of what its
  members do." Cancel, **Send invite** / **Send 2 invites**. No seat: "2 members need 2 seats, and 1 is left. Add a
  seat in Plan and seats, or invite them as viewers." (with Plan and seats). Already in: "ben.smit@example.com is in
  Yotech already."
- Change a role (TW13, TW14): "Make Ben Smit an admin?" "Admins invite people, change roles, remove members and read
  the audit log. Ben keeps the same seat." "Your authenticator's code". "Changing a role asks for it, so a stolen
  sign-in alone can't." Cancel, **Change role**. Wrong code: "That code didn't work. Codes change every 30 seconds:
  type the one it shows now."
- Remove (TW15, TW16): "Remove Ben Smit from Yotech?" "Ben can't open Yotech's projects any more: not here, not on
  Ben's computers." "Ben's MacBook deletes its copies of them at its next contact. Ben's branches and worktrees stay
  there." "What is already on Ben's disk can't be pulled back." "Ben's 3 cards": "Give them to Ana Ruiz": "GFW-7,
  KADE-3 and KADE-6. Each waits for Ana's Take." "Unassign them": "They wait on the board for someone to take them."
  "Your authenticator's code". Cancel, **Remove Ben**.
- Leave (TW17): "Leave Yotech?" "You can't open its projects any more. Your computers delete their copies of them;
  your branches and worktrees stay. Your own projects aren't touched, and your seat is free for someone else." Cancel,
  **Leave Yotech**.
- The only owner (TW18): "You're Yotech's only owner". "Make another member an owner first, then leave. Or delete
  Yotech, at the end of Plan and seats." Close, Members.

### Audit log

- The log (TW19): "Audit log". Filters: "Last 30 days", "Everyone", "All events"; **Export CSV**. Columns: When, Who,
  What, On, IP address. Who: a member and where ("Ana Ruiz · PC", "Sam Jansen · Chrome"), or "Hersir Cloud". What, as
  drawn: "removed a member", "started a run", "took a card", "changed a role" ("Ben Smit: Viewer to Member"), "shared
  a project" ("GFW, from PC"), "sent an invite", "accepted an invite", "opened the workspace", "a claim ran out",
  "exported the audit log" ("16 Nov to 16 Dec"), "deleted a comment", "changed the seats" ("4 to 5"). Foot: "4,812
  events, checked up to 18 Dec 14:02" and "Kept a year. IP addresses are cleared after 30 days."
- The check failed (TW20): "Yotech's audit log changed after this browser saw it on 12 Dec: events before 12 Dec
  18:00 aren't what they were. Tell YoTech at security@hersir.dev." Copy the details. Foot: "The check failed on 18 Dec
  14:02".
- Nothing matches (TW21): "No events match. Try a longer time, or everyone." "0 events".
- As a member (TW22): "Only Yotech's owners and admins see its audit log. Ask Sam Jansen or Ana Ruiz for the events
  about you."
- Export (TW23, TW24): "Export the audit log". "A CSV of every event in the dates you pick. The export shows in the
  audit log too." From, To, "4,812 events." "Your authenticator's code". "An export asks for it, so a stolen sign-in
  alone can't take the log." Cancel, **Export CSV**. Wrong code as TW14.

### Plan and seats

- No plan (TW25): "Plan and seats". "Members need a seat. Viewers are free, up to 10." "Hersir Team". "How often":
  "Yearly is €10 a seat a month, €120 a seat a year. Monthly is €12 a seat a month." Yearly, Monthly. "Seats": "At
  least 2. One for each owner, admin and member; you can add more later." "A seat includes": "Hersir Personal for that
  member: Cloud Backup, 25 GB a seat shared by the workspace, and Hersir on their other computers and phone." "Total":
  "Without VAT. Stripe asks for your VAT number; a business in the EU outside Spain is reverse-charged." "€480 a
  year". **Continue to payment**, "Stripe's page opens; you come back here after."
- Active (TW26): "Plan": "Hersir Team, yearly", "€10 a seat a month, billed yearly, without VAT. Renews on 15 December
  2027.", Active. "Seats": "5 seats, 4 used. Viewers: 1 of 10 free." Change seats. "Billing": "Payment method,
  invoices, VAT number and cancelling are on Stripe's page; you come back here after." Manage billing. "Invoices":
  "The latest three. Every invoice is on Stripe's page." "Hersir Team, 5 seats, a year · €600.00 · Paid", Invoice.
  "Delete Yotech": "Delete the workspace": "Ends the plan and deletes its shared projects from Hersir Cloud. Every
  member's own copy and projects stay on their computers." Delete Yotech.
- Change seats (TW27): "Change seats". "4 in use, so at least 4." "From today: 6 seats, €720 a year without VAT.
  Stripe charges the added seat for the rest of this year now, about €119." Cancel, **Change seats**.
- Payment failed (TW28): "Stripe couldn't take the payment on 15 December". "It tries again on 18, 21 and 25 December.
  If it still fails, Yotech's boards turn read-only for everyone." Manage billing. Chip: Payment failed; invoice "Not
  paid".
- Ended (TW29): "Yotech's plan ended on 25 December 2026". "Its boards are read-only for everyone until 23 February
  2027. Then its shared projects are deleted from Hersir Cloud; every member's copy and own projects stay." Pick a
  plan. "Ended on 25 December 2026.", Ended.
- Delete (TW30): "Delete Yotech?" "Its plan ends and its 2 shared projects are deleted from Hersir Cloud." "Its 4 other
  members can't open them any more. Each member's own copy and own projects stay on their computers." "Its audit log
  is deleted after a year, as it would have been." "Type Yotech to go on". "Your authenticator's code". Cancel,
  **Delete Yotech**.

### Invite pages

- Signed out (TW31; TP02 at a phone's width): "Ana Ruiz invited you to Yotech". "Yotech shares its projects' boards in
  Hersir. You'd join as a member: make, move and comment on cards, and take them on your own computer." "Sign in or
  make an account with cas@kade.example, the address this invite went to. You sign in on cloud.hersir.dev and come
  back here." **Continue with Google**, Continue with email. "The invite works once, until 25 December."
- Signed in (TW32; TP03): "Join Yotech?" "Ana Ruiz invited you as a member." "You can": "See its shared projects, make,
  move and comment on cards, and take them on your own computer, where your own agents run them." "Its owners see":
  "Your name, your email, and the names of the computers you open Yotech on." "Its audit log keeps": "What you do in
  Yotech, when, and from which computer, for a year. Not the text of cards or comments." **Join Yotech**, Not now.
  "Signed in as cas@kade.example · Not you?"
- Joined (TW33): "You're in Yotech". "Its shared projects' boards are here, on app.hersir.dev. To work on its cards
  with your own agents, open Yotech in Hersir on your computer: Settings, Hersir Cloud, Workspaces." **Open Yotech**,
  Get Hersir for your computer.
- Ran out (TW34): "This invite ran out". "Invites work for 7 days, and this one ended on 25 December. Ask Ana Ruiz for a
  new one." Open app.hersir.dev.
- Used or withdrawn (TW35): "This invite can't be used any more". "It was used already, or Ana Ruiz withdrew it. If
  you joined, Yotech is in your switcher."
- Another account (TW36): "This invite is for another account". "It went to cas@kade.example, and you're signed in as
  you@example.com. Sign in with the invite's address, or ask Ana Ruiz to invite you@example.com." **Sign in as
  cas@kade.example**, Not now.
- No free seat (TW37): "Yotech has no free seat". "Ana Ruiz invited you as a member, and every seat is taken. We told
  Ana; once there's a seat, this page lets you in. The invite holds until 25 December." Try again.

### Account, as it moves

- Account (TW38): "Workspaces": "The teams you're in. Each one's members, roles and plan are on its own pages."
  "Yotech", Open, "Owner · your seat includes Hersir Personal."; "Kade Logistics", Leave, "Viewer · free: viewers need
  no seat." Delete account: "Deletes your account, your backups and every pairing. Yotech goes too: you're its only
  owner."
- Plan and billing (TW39): "Hersir Personal", "Through Yotech": "Included in your seat in Yotech: Cloud Backup and
  Hersir on your other devices." "Your own plan": "Hersir Personal, €48 a year, VAT included. Your seat in Yotech
  already covers it: cancel it on Stripe's page so you don't pay twice." "Yotech": "The workspace's plan is on its own
  page, for its owners." "Hersir Team, yearly", "5 seats, 4 used. Renews on 15 December 2027.", Plan and seats.
- cloud.hersir.dev (TW40): "Your account is on app.hersir.dev now". "Your plan, billing, devices and workspaces moved
  there. Your password, two-step sign-in and Delete account stay here." Open app.hersir.dev.
- Delete account there (TW41): "Delete your account?" "This deletes your account, your Cloud Backup copies and every
  pairing. It can't be undone." "Yotech is deleted too": "You're its only owner. Its 2 shared projects go from Hersir
  Cloud for its 4 other members. To keep it, make another member an owner first, on Yotech's Members page." "You leave
  Kade Logistics": "Its owners keep it as it is." Password, "Your authenticator's code", Cancel, **Delete account**.

### Read-only board and card on the web

- Board (TW42; TP04): a teammate's agent is "Frontend for Ben" (teal); a card's assignee is their initials. Foot: "Read-only
  for now. Cards change on the computers that share them."
- Plan ended (TW43): "Yotech's plan ended". "Its boards are read-only for everyone until 23 February 2027. Sam Jansen
  can pick a plan again."
- A card (TW44, TW45): "Written by Lotte de Vries on 9 Dec · changed by Ben Smit 2 h ago". Agent run: "Frontend Agent
  for Ben Smit is working · 12 min", "Taken by Ben Smit on MacBook · Claude Code, Opus 5.5", "The run's log, the
  worktree and the editor are on Ben's MacBook." Property "Taken by": "Ben Smit on MacBook". Runs: "Frontend Agent for
  Ben Smit · working", "QA Agent for Ana Ruiz · QA failed", "… · ready for testing", each with its computer, CLI,
  times and summary; foot: "Each run's log, diff and screenshots stay on the computer that ran it."

### Desktop: Settings → Hersir Cloud → Workspaces

- TD01: Account row: "Hersir Team through Yotech." "Workspaces": "Share projects with a team. Members, roles and the
  plan are on app.hersir.dev." A row: "Yotech", Owner, "open here · 1 project shared from here", Close on this
  computer; "Kade Logistics", Viewer, Open on this computer. Open app.hersir.dev. "Open a workspace here to share this
  computer's projects with it and to take its cards." "Waiting to be sent": "GFW-12: moved to Review", "Waits to be
  sent"; "KADE-4: a comment", "Not sent: KADE-4 was moved to Done by Ben Smit. Your change is kept here." Try again,
  Drop. "Changes wait here while Hersir Cloud can't be reached, and go in order."
- Signed out (TD02): "Sign in to Hersir Cloud above to see your workspaces."
- None (TD03): "No workspaces yet. Make one on app.hersir.dev."
- Looking (TD04): "Looking for your workspaces…"
- Can't be reached (TD05): "Hersir Cloud can't be reached. Hersir tries again in 30 seconds."
- Audit log changed (TD06, TC08): "Yotech's audit log changed after this computer saw it on 12 Dec". "Events before 12
  Dec 18:00 aren't what they were. Tell YoTech at security@hersir.dev." Copy the details.
- Open (TD07): "Open Kade Logistics on this computer?" "Hersir downloads its shared projects' boards: Tracking app, 112
  cards. They show in the sidebar under Kade Logistics. You're a viewer, so you read them here and change nothing."
  Cancel, **Open here**.
- Close (TD08): "Close Yotech on this computer?" "The copy of Groene Fiets webshop goes from this computer; your
  branches and worktrees stay. Kade portal is shared from here: it stays, and keeps sending its changes to Yotech."
  Cancel, **Close here**.

### Desktop: Share with a workspace, Open on this computer

- Share (TD09–TD13): "Share SHOP with a workspace". Workspace [Yotech]. "Its members see the board on app.hersir.dev
  and can open it in Hersir on their own computers. The project stays on this computer, which keeps the board in
  step." "Goes up": "The project's name and key, its columns, cards, comments, labels and short summaries of runs."
  "Stays here": "The code, the folder and its setup commands, run logs, chats, Memory, agents and every key." "A
  comment or description that looks like it holds a secret stays here, and Hersir tells you." Cancel, **Share**.
  Sending: "Sharing… 64 of 128 cards". Key taken: "Yotech has a project SHOP already. Change this project's key first
  (Edit), then share it." No workspace: "No workspaces yet. Make one on app.hersir.dev." A viewer: "Your role can't
  share projects in these workspaces."
- Stop sharing (TD14): "Stop sharing SHOP with Yotech?" "It stays on this computer as it is. The workspace's members
  can't see it any more, and their copies go from their computers." Cancel, **Stop sharing**.
- Open on this computer (TD15–TD17): "Open Groene Fiets webshop on this computer". "To take its cards here, Hersir
  needs your clone of its repository and which of your agents work its columns." Folder, Browse…: "A clone of
  github.com/groene-fiets/webshop, on main." "Its columns here": a column, its agent, "Starts cards by itself". "These
  are this computer's own: the workspace doesn't see them. Your agents start only the cards you take." Cancel,
  **Open**. Not its clone: "~/Herd/webshop is a clone of github.com/sam/webshop-old, not of
  github.com/groene-fiets/webshop." Key taken: "You have a project GFW on this computer already". "Rename it to open
  Yotech's GFW here. The key is in the project's Edit." Rename mine.

### Desktop: the sidebar, the board, a shared card

- Sidebar (TD18): a section per workspace, its name in capitals (YOTECH), its projects with their dots. The foot's
  line: "2 changes wait to be sent"; offline "Offline: 3 changes wait to be sent"; refused "1 change not sent".
- Board cards: "Waits for your Take" (gold); "Frontend Agent" (yours, teal); "Frontend for Ben" (a teammate's, teal);
  "Taken by Ana on PC". A card made offline (TD20): "GFW-?", "Numbered once sent".
- Not sent (TD19): WAITING TO BE SENT. "Not sent: GFW-12 was moved to Done by Ben Smit". "Your move to Review is kept
  here." Drop, **Try again**. "GFW-3: title changed", "Waits to be sent".
- A shared card: "Written by Lotte de Vries on 9 Dec · changed by Ana Ruiz 1 h ago"; the project's badge and
  "Yotech"; properties "Taken by" ("Nobody yet", "Ben Smit on MacBook") and "Workspace".
- Agent run:
  - waits for you (TD21): "Assigned to you by Ana Ruiz". "Your agents start it on this computer: Frontend Agent, on To
    do." "Nobody runs it before you take it." **Take**.
  - a teammate's (TD22): "Frontend Agent for Ben Smit is working · 12 min". "Taken by Ben Smit on MacBook · Claude
    Code, Opus 5.5". "The run's log, the worktree and the editor are on Ben's MacBook."
  - offline (TD24): "Take works once Hersir Cloud can be reached". "A shared card needs its claim from Hersir Cloud
    first, so no two computers run it." Take (off).
  - yours (TD25): "Frontend Agent is working · 4 min". "Taken by you on PC · Claude Code, Opus 5.5 · branch
    hersir/gfw-11-stock-count". Open log, Stop.
  - nobody's (TD26): "Nobody has taken it". "Take it, and your agents start it on this computer." "Runs Frontend Agent,
    on To do". **Take**.
  - taken first (TD27): "Ana Ruiz took GFW-12 on PC a moment ago". "Your agents leave it. Ask Ana in a comment if you
    want it back."
  - your other computer (TD28): "Taken by you on MacBook". "Your agents on PC leave it. Release it on MacBook to take it
    here." Open on MacBook.
  - a viewer (TD29): "Taken by Joris Kok on Laptop". "You can only view Kade Logistics' projects."
- Assignee picker (TD23): YOTECH'S MEMBERS, each with their computers; "No computer yet: can't take cards";
  Unassigned; "A card you give someone waits for their Take."
- Waiting for you (TD30): "Assigned to you", "2 cards in Yotech", Hide for later. A card: "GFW-5 · from Ana Ruiz · To
  do · Frontend Agent starts it here", **Take**.

### Desktop: the conflicts of 3.3

- Two edits (TC01): "Ana Ruiz changed this description while you wrote". "Yours is kept below. Pick one; the other is
  in the card's Activity." Keep Ana's, **Use mine**. "Ana's, saved 14:02" and "Yours", the added words marked.
- Deleted (TC02): "GFW-12 was deleted by Ana Ruiz". "What you wrote is kept below, to copy. An owner or admin can
  restore the card." Copy my text, Restore GFW-12.
- Two moves (TC03): in Activity, "Ana Ruiz moved GFW-12 to Review", "On PC · stands: it came last"; "Ben Smit moved
  GFW-12 to Testing", "On MacBook".
- Claim ran out (TC04): "Your run on GFW-12 went on while you were offline, but Ben Smit took the card". "Its branch
  hersir/gfw-12-retry-webhooks is kept. Ben's agents work on GFW-12 now." Copy branch name.
- A secret (TC05): "This comment looks like it holds a secret, so Hersir didn't share it". "Edit it, or keep it on this
  computer: then only you see it." Keep it here, **Edit**.
- Removed (TC06): "You were removed from Yotech". "Its projects are gone from this computer; your branches and
  worktrees stay." OK.
- A viewer now (TC07): "You can only view Yotech's projects now". "Ana Ruiz made you a viewer. Your 2 waiting changes
  weren't sent: they are in Waiting to be sent, to copy." Waiting to be sent.

### Phone

- Members (TP01): "Members", Invite. "Yotech · 4 of 5 seats used"; "Viewers · 1 of 10 free"; Invites, "Waits, until 25
  Dec"; "No computer yet".
- The invite pages (TP02, TP03) and the board (TP04) say what TW31, TW32 and TW42 say, shorter where the width asks:
  TP03's "Ana Ruiz invited you as a member: make, move and comment on cards, and take them on your own computer."; a
  card on TP04: "Frontend for Ben is working · 12 min", "Sam Jansen · taken on PC".

## Texts that differ from HT-136's

`src/lib/teams.ts` (HT-136) has the first words; these frames change three. No test pins them
(`src/workspacesContract.test.ts` pins only `TEAMS_ON`).

| Constant | Now | In the design |
|---|---|---|
| `WORKSPACES_HINT` | "Open a workspace here to share this computer's projects with it." | "Open a workspace here to share this computer's projects with it and to take its cards." |
| `STOP_TEXT` | "It stays on this computer as it is. The workspace's members can't see it any more." | "… can't see it any more, and their copies go from their computers." |
| `waitingLine` | "3 changes wait to be sent" | the same online; "Offline: 3 changes wait to be sent" while Hersir Cloud can't be reached; "1 change not sent" (a red dot) for a refused one |
| `SHARE_GOES`, `SHARE_STAYS` | "Goes up: …", "Stays here: …" | the same words, with "Goes up" and "Stays here" as the two boxes' headings |

## Open points for Jefsev

1. **A workspace without a plan**: drawn, members join only once it has a plan (TW02), and you pick a plan before you
   invite (TW03). Can it invite viewers before that, as they're free?
2. **Answers 5.3 doesn't list yet**, which these screens need. A proposal for their names: `409 no_seat` (TW11, TW37),
   `409 member` (already in, TW12), `410 invite_expired` (TW34), `410 invite_used` (used or withdrawn, TW35), `403
   invite_account` (TW36), `409 last_owner` (TW18), `403 code_wrong` beside `403 code_required` (TW14), a call to
   change seats on an active plan (TW27; or through `POST /billing/portal`), and a way to restore a deleted card for an
   owner or admin (TC02).
3. **The tamper notice's address**: research has "Tell YoTech."; the frames add "at security@hersir.dev", which needs a
   real address.
4. **Deleting your account deletes a workspace you alone own** (TW38, TW41): drawn so, with the way out (make another
   owner first). Is that the rule, or should deleting the account be refused until there's another owner?
5. **No "shared" marker** on a shared project in the desktop's sidebar (research's sketch had one): its section's name
   says it.

## UI smells kept on purpose

- **Capitals for group labels** (MEMBERS 4, VIEWERS, INVITES, YOTECH, WAITING TO BE SENT, ROLE): the desktop's own
  `.t-group` and sidebar labels, kept so Teams matches the rest.
- **Boxes** only around what you act on: dialogs, the Agent run, notices and a conflict's two versions. Lists and
  Settings rows are plain rows on the background.
- **A Settings group's title and its field label say the same** ("Workspaces" twice, "Waiting to be sent" twice): every
  Settings group does that today (`SettingsWindow.tsx`), so the new ones do too.
- **Initials as avatars**, as the desktop has them; a facepile of initials on the Overview.

## How the frames were checked

Every frame was screenshotted headless (Playwright, dark and light) and looked at, and a sample of the imported frames
in Figma (board, members, role menu, dialogs with fields, the phone). No tests ran: nothing outside `design/teams/`
changed.
