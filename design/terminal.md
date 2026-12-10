# Hersir in the terminal: views, keys and colours

`hersir-tui` (`crates/hersir-tui`) is Hersir in a terminal: the board, a card, who works now and a run's log, the Inbox
and, from card 9, the Chief, in any terminal
and inside tmux, Zellij or Herdr. It is a client of the Hersir running on the same computer, live, and starts that
Hersir in the background when it doesn't run (see Connecting); `hersir-tui --demo` shows its views with sample data and
needs no Hersir. It works with commands typed after `>` (`>card GFW-5`, `>edit GFW`, `>sidebar`: see The command line).
Its settings are in `config.toml` (see Settings), and it tells the terminal around it its state, its title and, when
asked, rings the bell (see The terminal around it).
Card 14 makes `hersir` start it. The research is `docs/research/terminal-app.md` (GA-403); this file is
what was built, and the later cards extend it. The window's design rules (`design/README.md`) hold here too.

To see a view at a size without a terminal: `cargo run -p hersir-tui --example screen -- 120x40 l j Enter` prints the
screen after those keys as text. The screens below were made that way, without colour. With `--hersir` it shows a
running Hersir instead (never starting one; a debug build needs `HERSIR_DATA_DIR`), and `--after <ms>` prints the screen
again after waiting that long for Hersir's events. With `--config <path>` it reads a settings file first (the layout, your keys)
and prints the lines it would show for what is wrong in it.

## Layout

- **From 120 columns:** the Chief's pane on the left (a third of the width, 40 columns at least), a `│` in `line-2`, then
  the board or a card. The status bar is the bottom line. `config.toml` can put the Chief's pane on the right (after the
  board's, for Tab and the panes' names too) or leave it out until `>chief` or `z` (`layout.chief`), and give it another
  width (`layout.chief_width`: columns, or a share; at least 20 columns, and 20 left for the board); see Settings.
- **Under 120 columns:** one pane at a time. The top line lists the panes (`Chief  Board`), the shown one in the focus
  colour; Tab shows the next. Usable at 80 and at 60 columns.
- **Under 20 columns or 3 lines:** "Make the terminal larger".
- **A resize** redraws at the new size at once.
- **The status bar:** on the left `◆ 4 need you` (gold; `Nothing needs you` in `text-3` at 0) and `● 3 at work` (teal; `No
  agent at work` at 0); on the right the connection (`Hersir on <computer>` in `text-2`, `Reconnecting…` in `danger`
  while the connection is lost, `Demo data` with `--demo`) and `? keys`. When it doesn't fit, `? keys` goes first, then
  the counts shorten to `◆ 4` and `● 3`. "Need you" counts as the window's Inbox does (`src/lib/inbox.ts`, ported in
  `inbox.rs`): the cards that need you and the chats that wait for you, as many as the Inbox (`i`) lists; "at work" is the
  runs that work now (`live_runs`). `w`, or a click on the "at work" count, opens At work. In `hersir-tui chief` there is
  no status bar: its left part leads the Chief's header line (GA-432, see Chief).
- **A message** (Hersir's sentence for a call it refused, or why reconnecting doesn't work) takes the counts' place in
  `danger` until the next key, cut to fit beside the connection.
- **`i` opens the Inbox** from every view, in the board's pane (focused); an Inbox open there already comes to the top.
- **The sidebar** (`>sidebar`), when shown, comes first: from 120 columns sidebar, Chief, board; under 120 beside the one
  pane shown; under 80 over the pane (see The sidebar).
- **`>board hide`** hides the board's pane: from 120 columns the Chief's pane takes its width; under 120 the Chief's pane
  shows and the top line lists only it. `>board show` (or `i`, `w`, a section, a command that opens a card) brings it
  back with the focus.
- **`z`** (in any view that doesn't use it, outside the Chief's pane) makes the Chief's pane full screen with the focus,
  as `>board hide` does; Ctrl+] in the pane, or `>board show`, brings the board back with the focus. The Chief's CLI is
  resized to the pane each time and draws itself again.
- **`hersir-tui chief [<name>]`** shows only the Chief's pane, full screen, without the panes' names, on the session
  `<name>` (`hersir chief DSO`) or the default one (GA-432). There is no status bar: what needs you and the agents at work
  lead the pane's header line, and the CLI gets the bottom row (see Chief). Ctrl+] closes hersir-tui and the sessions keep
  running in Hersir. A command that shows another view (`>board show`, `>card GA-12`, `>inbox`, a click on the at-work
  count) turns it into the full layout, with the status bar, where Ctrl+] leaves the pane as usual.
- **The command line** (`>`, `/` and every list to pick from) covers the bottom line while it is open (the status bar; in
  `hersir-tui chief` the pane's last row), its list floating above it.

At 160 columns:

```text
 1 Chief  2 DSO  +   Claude Code                 ◆ 2 │ My team · All projects                                                                      ← 1–4 of 7 →
> Split GA-403's plan into cards                     │ Backlog 3                 To do 5                   In progress 3             Testing 1
                                                     │ ───────────────────────── ───────────────────────── ───────────────────────── ──────────────────────────
● I'll make one card per phase, in Backlog.          │   KADE-4 Driver app: off…   GFW-3 Postcode and hou…   KADE-1 Export invoices… ● KADE-2 Rate limit the p…
                                                     │     Low                       Medium                    High                      Medium
● hersir - create_task (MCP)                         │ ◆ KADE-5 Driver app: sig… ◆ GFW-5 Wishlist: save a… ● GFW-1 Mollie webhook: …
  ⎿  Made GA-404 in Backlog                          │     On hold · Frontend A…     On hold · Medium · F…     Urgent · Backend Age…
● hersir - move_task (MCP)                           │   GFW-9 Size guide per f… ◆ GFW-6 Checkout: show t… ● KADE-6 Invoice PDF: cl…
  ⎿  Waiting for your OK: move GFW-7 to In progress  │     Low                       On hold · High · Fro…     Medium · Frontend Ag…
                                                     │                             GFW-7 Stock sync with …
>                                                    │                               Medium · Waits for G…
                                                     │                             KADE-8 Urgent: trackin…
                                                     │                               Urgent
                                                     │
                                                     │
 ◆ 8 need you   ● 3 at work                                                                                                                  Demo data   ? keys
```

At 60 columns:

```text
 Chief  Board
 My team · All projects                        ← 1–2 of 7 →
 Backlog 3                    To do 5
 ──────────────────────────── ─────────────────────────────
   KADE-4 Driver app: offlin…   GFW-3 Postcode and house n…
     Low                          Medium
 ◆ KADE-5 Driver app: sign-o… ◆ GFW-5 Wishlist: save a bik…
     On hold · Frontend Agent     On hold · Medium · Front…
   GFW-9 Size guide per fram… ◆ GFW-6 Checkout: show the d…
     Low                          On hold · High · Fronten…
                                GFW-7 Stock sync with the …
                                  Medium · Waits for GFW-1
                              ↓ 1 more
 ◆ 8 need you   ● 3 at work              Demo data   ? keys
```

## The views

### Chief (`views/chief.rs`)

The Chief's Claude Code or Codex sessions (GA-413; several since GA-431 and GA-432, each by its name, as tabs), each
running in a Hersir terminal named "Chief" or "Chief · DSO" (contract C2, GA-407) and drawn through hersir-tui's own
terminal emulator (`emulator.rs`, on the `vt100` crate), so it looks as it does on its
own: its colours (the 16 the terminal's own, 256 and truecolor; truecolor turned to the nearest of 256 where the terminal
has no truecolor), bold, dim, italic, underline and inverse, wide characters (emoji, CJK), the cursor where the CLI puts
it, and its menus and permission prompts. Its default colours are the screen's (Colours): `text` on your terminal's own
background with the theme on auto, on `island` with a fixed theme. A CLI that asks its terminal's colours (OSC 10 and
11) gets `text` and the terminal's own background as hersir-tui read it at start; `island` when only `COLORFGBG` said
it, or with a fixed theme. Under 120 columns it is one of the panes (`Chief  Board`); in `hersir-tui
chief` the only one.

In Claude Code, `@` also lists Hersir's cards, projects, clients, agents, people and docs. The one you pick is attached to your message. Codex has no such menu.
(GA-435: Hersir's MCP server lists them as resources on the connection of the Chief's CLI in the terminal only, as
`hersir:task://GA-12`; hersir-tui draws nothing of its own for it.)

```text
 Chief  Board
 1 Chief  2 DSO  +   Claude Code               ◆ 2 calls wait for your OK · >approve  Ctrl+] leaves
> Split GA-403's plan into cards

● I'll make one card per phase, in Backlog.

● hersir - create_task (MCP)
  ⎿  Made GA-404 in Backlog
● hersir - move_task (MCP)
  ⎿  Waiting for your OK: move GFW-7 to In progress

> hello



 ◆ 8 need you   ● 3 at work                                                      Demo data   ? keys
```

- **Opening:** at its first draw, `chief_terminal_open` at the pane's size with `runsOn` from `[chief] runs_on` in
  config.toml (null by default: the Chief's own Runs on; see Settings), `fresh` false and `name` (GA-432: `hersir-tui
  chief <name>`'s, null for the default session): it continues that session's last terminal session, or starts one. Then
  `attach`: what the terminal kept, then its output as it comes. Every message of output is acknowledged once it is on the
  pane's screen (`terminal_ack`), so output never piles up in Hersir; keys, sizes and acknowledgements go without waiting
  for Hersir's answer, in order. Then the other sessions that run (`chief_terminal_list`) get their tabs, each attached
  too, unless another place shows it (see One place at a time). Under 120 columns nothing opens until the pane shows.
- **The tabs** (GA-432), on the header line in place of the pane's name: one for each of the Chief's sessions that runs
  (`chief_terminal_list`, read again at each `terminals-changed`), in its order (the default first, then by name in the
  order they opened), plus the shown tab when its session ended or was refused, then `+` (`text-2`). A tab is its number
  and name, two spaces apart: `1 Chief  2 DSO  3 YO  +`, the default named `Chief`. The shown tab is bold in the focus
  colour (`strong` while the pane hasn't the focus), the others `text-2`. Another tab whose chat has calls that wait for
  your OK shows their count after its name in gold: `2 DSO ◆3` (the shown tab's count is the bar). After the tabs, three
  spaces, the shown session's CLI and, scrolled back, `· 12 lines up` (`text-3`). When `chief_terminal_list` is refused
  (a Hersir from before GA-431) only the pane's own session shows, without `+`.
- **Switching tabs:** a click on a tab, `Alt+1` … `Alt+9` for the tab with that number, `Ctrl+PgDn` and `Ctrl+PgUp` for
  the next and the previous one, around at the ends. These keys never reach a CLI (nor does any Alt+digit); they work in
  every view and the sidebar, showing the Chief's pane with the focus (from the board, under 120 columns, `layout.chief =
  "off"`); not while the keys, the command line or the questions are open. `[keys]` can move them. Each tab keeps its own
  screen and history (its own emulator): the pane stays attached to every session's terminal that runs, acknowledges each
  one's output also while its tab isn't shown, and sends each the pane's size, so a switch shows at once with no new
  `attach`. Only the shown tab is drawn and gets the keys, a paste and the wheel. Showing another tab closes the calls that
  wait (below), and drops the tab left when its session doesn't run.
- **A new session:** a click on `+` or `>chief new` asks on the bottom line `Name of the new session:` (in a box above:
  `New session of the Chief`, `Enter opens it · Esc opens nothing`). Enter opens it (`chief_terminal_open` with `name`,
  `fresh` false) in a new tab, shown; Esc opens nothing. `>chief DSO` shows that session's tab, opening it when it doesn't
  run (continuing its chat's last session); names match regardless of case, spelled as Hersir keeps them. `>chief` shows
  the default one. A refused open (a name that isn't one, a tenth session, a second session on Codex) shows Hersir's
  sentence in the tab, with `Enter tries again`.
- **The bar:** on the right of the header line, `◆ 2 calls wait for your OK` in gold while the shown session's chat ("Chief
  in the terminal", or "Chief in the terminal · DSO") has calls that wait for your Approve (its `pendingActions`, loaded
  again at `rows-changed` and `chat-changed`, so a new one shows within a second), then how to open them (`· y` outside
  the pane, `· >approve` in it); while you type in the pane, `Ctrl+] leaves`. When the line doesn't fit: `Ctrl+] leaves`
  goes first, then the bar shortens to `◆ 2 calls wait for your OK`, `◆ 2 wait for your OK` and `◆ 2`, then the counts
  shorten (in `hersir-tui chief`), the CLI's name goes (`12 lines up` stays), then `+` and the tabs from the end, never
  the shown one, and only then `12 lines up`.
- **In `hersir-tui chief`** the status bar moves into the header line: its left part leads it, before the tabs, as the
  status bar draws it (`◆ 5 need you   No agent at work`, `● 2 at work`; `◆ 5   ● 2` when narrow), and a click on the
  at-work count opens At work (in the full layout). Hersir's sentence for a refused call takes their place in `danger`
  until the next key (cut only once the CLI's name and the other tabs went). On the right, the connection only while it
  has a problem (`Reconnecting…` in `danger`). There is no status line at the bottom: the CLI gets that row, and the
  command line and the questions open on it, over the pane, their list above.

  ```text
   ◆ 5 need you   No agent at work   1 Chief  2 DSO ◆3  +   Claude Code                 Ctrl+] leaves
  ```
- **Focus:** a click in the pane, Tab from the other pane, `z`, `>chief`, `Alt+1` … `Alt+9`, `Ctrl+PgDn` or `Ctrl+PgUp`
  gives it the focus; the cursor shows only then.
  With the focus every key goes to the CLI as a terminal sends it (xterm's sequences; the arrows as the CLI asked, with
  Shift, Alt and Ctrl), Tab, Shift+Tab, Esc, Ctrl+C, the arrows, q, ?, i, w, `/` and `:` too, but two: **Ctrl+]** leaves
  the pane (to the board, shown again when hidden), and **`>`** opens Hersir's command line at any time, also in the
  middle of a message (see Commands). A click outside the pane leaves it too.
- **Paste** reaches the CLI as one paste: between `ESC [200~` and `ESC [201~` when the CLI asked for bracketed paste,
  line breaks as Enter. Windows' console has no bracketed paste, so there a paste comes as keys; keys that come together
  (faster than anyone types: they wait to be read at once) are one paste again.
- **The wheel** scrolls the pane's history (2,000 lines), or goes to the CLI as its own mouse report when it asked for
  the mouse; typing goes back to the bottom.
- **Resizing** the terminal or zooming (`z`, `>board hide`): the CLI gets the pane's size (`terminal_resize`) and draws
  itself again. The bar is in the header line, so its coming and going doesn't resize the CLI.
- **The calls that wait for your OK:** `y` (outside the pane; not `a`, which is a card's actions on the board, a card
  and a run's log), `>approve` or a click on the bar opens card 7's Approve list (`approvals.rs`) in the pane, over the
  CLI: what Hersir answered last, why they wait, each call as the Inbox shows it, the selected one filled. `a` approves
  the selected call (it runs, once), `d` discards it, `A` approves every call shown in that order, ↑ ↓ (j k) choose, Esc
  goes back to the CLI.
- **The session ends** when the CLI exits (its terminal leaves `terminals-changed`'s list, or is listed as ended) or with
  `>chief stop`: the pane keeps the last screen and says `The Chief's session ended.` (`The Chief's session DSO ended.`)
  with `Enter continues it · n starts a new one` (`chief_terminal_open` with `fresh` false, or true, and the tab's
  `name`). `>chief start`, `>chief stop` (`End the Chief's session DSO?`), Enter and n act on the shown tab only. An
  ended tab stays while it is shown and goes once another tab is.
- **Refused:** a refused `chief_terminal_open` shows Hersir's sentence in `danger` in its tab (`The Chief already runs
  in a terminal on Codex: end that session first.`), with `Enter tries again · n starts a new session`.
- **One place at a time** (GA-423): the Chief shows live in one place, the place that attached last: the window or a
  hersir-tui, as the window's terminals move between its own places. Opening the pane takes it (at start, `>chief`,
  `>chief open`, `>chief resume`, `hersir-tui chief`; a session it starts is listed as shown in hersir-tui from the
  start, so the window doesn't take it first, and shows nowhere when the pane hasn't attached within 10 seconds); the
  window's Chief terminal then says `Chief is shown in hersir-tui.` with **Show here**. When the window (its Show here)
  or another hersir-tui takes it, Hersir tells this
  one (C1's `terminal-taken`), and the pane stops drawing the CLI and says where it is:

  ```text
   1 Chief  2 DSO  +   Claude Code                                                Ctrl+] leaves

   The Chief is shown in the window.
   Enter: show it here
  ```

  At the bottom of the pane, as `The Chief's session ended.` is: `The Chief is shown in the window.`, `The Chief is
  shown in another hersir-tui.`, or `The Chief isn't shown anywhere.` once the place that had it let go (the window
  takes it back by itself then, so that one shows a moment only), kept right from `terminals-changed`'s `attachedTo`.
  Meanwhile no key reaches the CLI and the pane sends it nothing, no size and no acknowledgement: **Enter** shows it
  here again (a clean screen, then the pane's size, so the CLI draws itself again at it), **Ctrl+]** leaves the pane,
  **`>`** opens the command line, as it does while the Chief shows here, and other keys, a paste and the wheel do
  nothing. Typing in a pane never takes the Chief back by itself. Each tab is on its own (its session's terminal): `The
  Chief's session DSO is shown in the window.`, with Enter to show it here; showing a tab whose session shows elsewhere
  doesn't take it.
- **`q` only detaches** (as closing hersir-tui ends its connection): the session keeps running in Hersir, and the next
  hersir-tui shows it again. A hersir-tui that has the Chief frees it as it closes: the open window shows it live again
  by itself, and another hersir-tui that showed it elsewhere says `The Chief is shown in the window.` After a lost
  connection a pane that had the Chief attaches again once back; one that showed it elsewhere asks Hersir where it
  shows now (`terminal_list`).
- **`--demo`** has two sessions, Chief and DSO, each on "Claude Code" with its own terminal and chat (two calls wait in
  "Chief in the terminal", none in DSO's): what you type shows, Enter answers that nothing runs, Ctrl+C starts a new
  line, Ctrl+D on an empty line ends the session as the CLI exiting would. A new session opens with a name of 1 to 24
  letters, digits, `-`, `_` or `.` (not open, resume, start, stop or new), nine at most.

### Board (`views/board.rs`)

- **The header:** the team, `·`, the project shown (`All projects`). On the right,
  when not every column fits: `← 2–4 of 7 →` (an arrow in `text-3` when it can't go further; a click on one scrolls).
- **Columns** side by side in board order (the team's `states` by `sortKey`), each at least 24 columns wide, as many as fit;
  the rest are a step sideways (`←` `→`, `h` `l`, Shift+wheel). Each has its name (bold; in the focus colour for the
  selected column while the pane has the focus) and its number of cards (`text-3`; `3/4` with a WIP limit), over a rule.
  An empty one says `No cards`.
- **A card** on one or two lines. The first: a mark, the id (`text-2`), the title (`text`), cut with `…`. The mark is `●`
  in teal while an agent works on it (a live run), else `◆` in gold when it needs you (on hold, unless its question is
  with the Chief; or in Review or Deploy on you: the window's `needsYou`), else nothing. The second, after four spaces:
  `On hold` (gold; `With the Chief` in `text-2` when the Chief has the question), the priority (`Urgent` in `danger`, the
  others in `text-3`), who has it (`text-2`), `Waits for GFW-1`; left out when it has none of them.
- **The selected card** has a `selected` fill (bold while the pane has the focus; reversed without colour). Each column
  remembers its selected card and scrolls by itself: `↑ 2 more` and `↓ 3 more` (`text-3`) show what is above and below.
- **The team switcher** (`t`, with more than one team) and **the project filter** (`p`: `All projects` and the team's
  projects) are the fuzzy finder in the command line: `t` is `>team `, `p` is `>board show `, with the team or project
  shown selected; type to narrow, ↑ ↓ and Enter pick, Esc closes and changes nothing, a click picks.
- **`/`** is the search over every card (see The command line), no longer a filter of the board. Esc on the board shows
  every project's cards again.
- **Couldn't load:** "Couldn't load the board: …" in `danger`, or the first command that failed on the line under the
  header.

### Card (`views/card.rs`)

```text
 ◆ GFW-5 · Groene Fiets webshop                  1–21 of 40
 Wishlist: save a bike for later

 Column        To do
 Assignee      Frontend Agent
 Priority      Medium
 Labels        frontend
 Builds on     None
 Needed by     None
 Hold          ◆ Needs your decision
               Should a wishlist without an account live in
               the browser, or ask the customer to sign in
               first?
 Pull request  None yet

 Description
   Context

   Customers want to keep a bike for later and find it
   again on their next visit, also without an account.
```

- **The header:** the mark, the id (bold; in the focus colour while the pane has the focus), the project; on the right
  `1–21 of 40` when it scrolls.
- **Then, scrolling:** the title (bold, wrapped); the properties, each name in `text-3` in a column of 14: Column (and `●
  Backend Agent works on it` in teal), Assignee (`(you)` after your name), Priority, Labels, Builds on and Needed by (a
  card per line: id, title, column or `merged`, `On hold` in gold), Hold (`◆ Needs your decision` in gold and the reason
  under it; the window's hold names, `src/lib/holds.ts`), Pull request (`#41 · Open` and its address underlined in
  `accent`), Branch.
- **Description** and **Acceptance criteria** (`2 of 4` ticked) as Markdown in terminal text: headings bold (an `#` heading
  underlined too), **bold**, *italic*, `code` on `raised`, lists with `•` and numbers, checkboxes `☐` and `☑` (in
  `success`), quotes after `│`, code blocks on `side` broken at the width, tables as rows split by `│`, a link underlined
  with its address after it in `text-3`, an image as its alt text.
- **Comments** (newest last): the author bold, `· 40m ago` (the window's `relTime`), the comment as Markdown.
- **Runs** (every run of the card, newest first, as Hersir lists them and sorted so whatever order they come in): agent,
  outcome in the window's words and colours (`src/lib/runs.ts`: Running in teal, Needs your decision and QA failed in
  gold, Failed in `danger`, Hit a limit in `warning`, the others in `success`), minutes, tokens in and out. Under 76
  columns each run takes two lines. **Enter selects a run**: the first one in sight, else the newest (the card scrolls to
  it); the selected run has the `selected` fill, ↑ ↓ (k j) go to the run above or below, Enter opens its log (Run), Esc
  leaves the runs and the keys scroll again (as any other key does). A click selects a run; a click on the selected run
  opens it.
- **Files:** name and size.
- **Find** (`/`): in a card `/` stays find in this card (not the search over the cards). The bottom line shows `/` and
  what you type; Enter goes to the first line that holds it from where you are, `n` to the next (from the top again after
  the last), Esc stops. The line found has the `selected` fill.
- Esc goes back to the board, on the same card.
- **What a card opens** (GA-411): `c` its Changes, `s` its Screenshots, `f` its Files (each a view over the card, Esc
  comes back), `e` your editor and `!` your shell in its worktree, `p` its pull request in the browser (see Hand-offs).
  `e` and `!` are refused in the status line with "An agent is working on it: you can open it when the run ends." while
  a run of the card works (`live_runs`), "This card has no worktree yet." when no run made one, and "This card's worktree
  was removed." when its folder is gone; `p` says "This card has no pull request yet." without one.
- **Testing** (`On` or `Off`) is a property, after Labels; an archived card has `Archived  2d ago by … · x restores it`.
- **What you change on it** (GA-412): see A card's actions. `a` lists them all.

### At work (`views/work.rs`)

`w` in any view (not while typing a search), or a click on the status bar's `● 3 at work`, opens it in the board's pane
(over what that pane shows; Esc goes back there).

```text
 Chief                                  │ At work 3
                                        │ ● KADE-6 Invoice PDF: client logo and IBAN in the footer
                                        │   Frontend Agent · In progress · 2 min
                                        │   Read resources/views/pdf/invoice.blade.php
                                        │ ● KADE-2 Rate limit the public tracking endpoint
                                        │   QA Agent · Testing · 6 min
                                        │   Bash npx playwright test tests/tracking.spec.ts
                                        │ ● GFW-1  Mollie webhook: retry failed payment updates
                                        │   Backend Agent · In progress · 14 min
                                        │   Read resources/views/admin/orders/index.blade.php
                                        │
 ◆ 4 need you   ● 3 at work                                                                          Demo data   ? keys
```

- **The header:** `At work` (bold; in the focus colour while the pane has the focus) and how many (`text-3`); on the
  right `↑ 1 ↓ 2 more` when not every run fits.
- **Every run that works now** (`live_runs`, the same runs as the window's and the status bar's count), newest first:
  `●` in teal, the card's id (`text-2`) and title (`text`), the agent (`text`), the card's column (`text-2`) and how
  long it has run (`text-3`); under it, its log's last line (a tool call, the agent's last line of text, Hersir's note in
  `warning`, an error or a refused call in `danger`; a result that went well doesn't count). From 90 columns a run takes
  two lines, the card, agent, column and time side by side; narrower, three: the card, then agent · column · time, then
  the last line. Titles and last lines are cut with `…`.
- **Live:** a run that starts or ends shows or goes as Hersir says so (`runs-changed`), and the last lines follow the
  runs' logs (`run-events`); the minutes count on by themselves. The selected run stays selected while others come and
  go.
- **The selected run** has the `selected` fill; Enter opens its log. `No agent at work.` (`text-3`) when none works.

### Run (`views/run.rs`)

A run's log, as the window's run panel shows it (`src/components/RunPanel.tsx` and `RunHistory.tsx`). It opens from At
work and from a card's runs.

```text
 Chief  Board
 ● GFW-1 · Backend Agent · Running                                  24–42 of 47
 Mollie webhook: retry failed payment updates
 Started 14m ago · 14 min · 410k in · 5k out · $0.62
────────────────────────────────────────────────────────────────────────────────
    "id": "tr_WDqYK6vllg",
    "status": "paid",
    "metadata": {
      "order_id": 1042
    }
  }

 Bash php artisan test --filter=RetryPaymentEvents
   ▾ Error
     FAILED  Tests\Feature\RetryPaymentEventsTest > it puts the order on needs
     attention after three failures
       Expected: true
       Received: false
 Refused: Bash curl -X POST https://api.mollie.com/v2/payments (not in the
   agent's allowed commands)
 Edit app/Jobs/RetryPaymentEvents.php
   ▸ The file app/Jobs/RetryPaymentEvents.php has been updated.
 Bash php artisan test --filter=RetryPaymentEvents
   ▸ PASS  Tests\Feature\RetryPaymentEventsTest …
 Not following · 5 more below · G follows the end
 ◆ 4 need you   ● 3 at work                                  Demo data   ? keys
```

- **The header** (it stays while the log scrolls): `●` in teal while the run works, the card's id (bold; in the focus
  colour while the pane has the focus), the agent and the run's state in the window's words and colours (as on the card);
  on the right `24–42 of 47` when it scrolls. Under it the card's title (wrapped), then `Started 14m ago · 14 min · 410k
  in · 5k out · $0.62` in `text-3` (wrapped between its parts, never inside one), then a rule in `line-2`.
- **The log**, a line per event, oldest first:
  - `Started · <model>` and `MCP servers: …` in `text-3`;
  - the agent's text as Markdown (as a card's description; its `HERSIR_RESULT` line left out), with an empty line around
    it; code blocks and JSON in it keep their indent;
  - a tool call: its name (bold) and its input in short (`text-2`), wrapped under itself;
  - its result, folded on one line under it: `▸` and its first line (`text-3`; `▸ Error: …` in `danger` when the call
    failed; `…` when there is more). Unfolded: `▾ Output` (or `▾ Error`) and the output as it is, its lines and their
    indent kept, a longer line broken with its indent kept;
  - a refused call: `Refused: <tool> <input> (<why>)` in `danger`;
  - Hersir's notes in `warning` (`Hersir pushed …` in `success`); `Stopped at the tool-call limit` and the like in
    `danger`;
  - the end: `Done · 41 turns` in `success`, or `Ended with <why> · 600 turns` in `danger`;
  - once the run has ended: its outcome in its words and colour (bold), and its summary as Markdown, or why it ended
    (the window's `runReason`), or `No summary.`
  - `No output yet.` while a run that works has none; `No output.`; or `Couldn't load its output: …` in `danger`.
- **The cursor:** one line has the `selected` fill; ↑ ↓ move it, and the log scrolls to keep it in sight. Enter on a
  result (or on the tool call just above it) unfolds or folds it.
- **Following**, as `tail -f`: the log opens at its end, and while the cursor is on the last line it stays there as new
  lines come. Up, a page up, the top or the wheel up stop following; while the run works the bottom line then says `Not
  following · 5 more below · G follows the end`. `G`, `End` or `f` go to the end and follow again, as going down to
  the last line (or the wheel down to the end) does.
- **Its events** come from `run_events` (`runId`, `afterSeq`: the last 500) when it opens, then from `run-events`,
  merged by `seq`: one copy each, in order, the last 500 kept (as the window's `mergeEvents`). When a batch starts past
  the event after the last one it has, when the connection comes back, and when the run ends, it asks `run_events` for
  the events after its last `seq`, so none is missed or doubled. While you read above the end, the oldest events that go
  past 500 leave without moving what you read.
- **A long log** (a run's 500 events can make thousands of lines): each event's lines are made once for the width and
  its fold and kept; only the lines in sight are drawn.
- Esc goes back to the view it came from.

### Changes (`views/changes.rs`)

```text
 ● GFW-1 · Changes
 Since origin/main
 +32 −7 · 5 files · * 2 files not committed yet

 M app/Http/Controllers/MollieWebhookController.php                       +5 −7
 A app/Jobs/RetryPaymentEvents.php                                       +22 −0
 R docs/payments.md → docs/payments/webhooks.md                         Renamed
 A public/img/needs-attention.png                                      Binary *
 A …rders/needs-attention/list-of-orders-that-need-attention.blade.php  +5 −0 *
```

- **The card's changes** (`card_changes`): the same files and counts as the window's Changes tab. Under the header, where
  they come from, in the window's words (`sourceLine`, `src/lib/changes.ts`): `Since origin/main` for the worktree,
  `From branch … (its worktree was removed)`, else Hersir's `note` (the range saved at the merge, the merge commit, the
  pull request's diff); then the totals (`+` in `diff-add`, `−` in `diff-del`), the files and, when some aren't
  committed yet, how many (`*`).
- **A file per line:** its status letter (`A` in `diff-add`, `D` in `diff-del`, `M` `R` `C` `T` in `text-2`), its path
  (the folder in `text-3`, `old → new` for a rename, cut from the left so the name stays), and on the right its counts,
  `Binary`, `Renamed` or `Copied`, and `*` when not committed yet. The selected one has the `selected` fill.
- **No changes:** "No changes yet" and "The first run makes this card's branch." without a branch; "No changes" and the
  note (or "This card's branch has no changes against origin/main.") with an empty one; the window's "Hersir can't find
  what this card changed" and why, when Hersir can't.
- **One run's changes** (`r`, `run_changes`): the fuzzy finder in the command line over "All changes" and each run (`Run by Backend Agent · QA passed · 2h
  ago`); a run shows `One run` in the header, `Run by …` as where its changes come from, and what it committed.
- **A file's diff** (`Enter`, `card_file_diff` with the changes' `from` and `to`): the file's line over it, then every
  line with its numbers. An added line has `+`, its new number in `diff-add` and `diff-add-soft` behind it; a removed one
  `−`, its old number in `diff-del` and `diff-del-soft`; an unchanged one both numbers in `text-3`. Git's hunks decide
  which lines changed, as in the window. Long lines wrap under themselves; a tab is four spaces. **Under 160 columns**
  (the terminal's) one column: old number, new number, mark, text. **From 160** side by side: the old text on the left,
  the new one on the right, ` │ ` between, each removed line beside the added line at its place in the change.
- Unchanged stretches fold, keeping three lines next to a change (`⋯ 37 unchanged lines` on `diff-fold`); `z` shows them
  all, and folds them again. A pull request's diff (no texts) folds what it leaves out: `⋯ 12 unchanged lines aren't in
  the pull request's diff`. A binary file says its sizes (`Binary file added: 14 KB.`), one over 1 MB "Too big to show
  here", a rename without changes "Renamed, no changes.".
- It loads again when a run starts or ends (as the window's tab) and after your editor or shell, on the same file.

One column (80 columns):

```text
 ● GFW-1 · Changes · 1 of 5                                          1–12 of 32
 M app/Http/Controllers/MollieWebhookController.php                       +5 −7
  1  1   <?php
  2  2
  3  3   namespace App\Http\Controllers;
  4  4
  5    − use App\Models\Order;
     5 + use App\Jobs\HandlePaymentEvent;
     6 + use App\Models\PaymentEvent;
  6  7   use Illuminate\Http\Request;
  7    − use Mollie\Laravel\Facades\Mollie;
```

Side by side (the card's pane at 160 columns):

```text
 ● GFW-1 · Changes · 1 of 5                                                                     1–9 of 30
 M app/Http/Controllers/MollieWebhookController.php                                                 +5 −7
  4                                                 │  4
  5 − use App\Models\Order;                         │  5 + use App\Jobs\HandlePaymentEvent;
                                                    │  6 + use App\Models\PaymentEvent;
  6   use Illuminate\Http\Request;                  │  7   use Illuminate\Http\Request;
  7 − use Mollie\Laravel\Facades\Mollie;            │
```

### Screenshots (`views/shots.rs`)

```text
 ◆ GFW-2 · Screenshots · 11 screenshots                               1–9 of 27
 QA Agent · QA passed · 2h ago · 1e61cc6
   AC 1: the slider filters the list as you drag                       1280×800
   AC 3: a range without bikes says what to try                        1280×800

 Frontend Agent · Ready for testing · 3h ago · 1e61cc6
   Product list with the price slider below the menu                   1280×800
```

- **The sets** (`list_screenshots`), newest run first: who ran it (bold), its answer in the window's words and colours
  (`answerOf`, `src/lib/screenshots.ts`), when, its commit (7 characters); then each screenshot's caption and size, and the
  window's sentences for a set without pictures, a preview that didn't start (`danger`) and what was left out (`warning`).
  None at all: "No screenshots yet." and the window's line under it.
- **Enter shows the selected one in the terminal** when it draws pictures (see Pictures): it fills the pane under its
  caption and size, scaled to fit; `←` `→` the previous and next; Esc back to the list. Where the terminal draws none,
  Enter opens it in the system viewer instead, and `o` always does (from the list and from a picture).

### Files (`views/files.rs`)

- **The files** (`list_files`) on the card (`Card GFW-1 2`), on its project (`Project Groene Fiets webshop 1`) and on its
  project's client (`Client De Groene Fiets 2`): each part's name bold and its count, then each file's name and size; "No
  files." under an empty part.
- **Enter** opens the selected file in the app the system opens it with; **`e`** reads a text file in your editor ("… isn't
  text: Enter opens it in its app." for another). Both get a read-only copy (see Hand-offs): nothing changes Hersir's file.

### Inbox (`views/inbox.rs`)

What needs you, as the window's Inbox lists it (`TasksPage` with `inboxFor`; the rules are `src/lib/inbox.ts`, ported in
`inbox.rs` with the same names): the same items, in the same order, and the same count as the status bar's `◆ 8 need
you` and the window's badge. It updates live: a new hold, a card reaching Review or Deploy on you, a chat that waits or a
kept call shows at the next event, without a key.

```text
 Chief                                  │ Inbox 8                                                            1–31 of 46
                                        │ From the Chief 2
                                        │ ◆ Approval  Chief in the terminal, 7 Dec 14:02 · 2 to approve · 12m ago
                                        │     This chat used fetching a web page, a tool from outside Hersir, so Hersir
                                        │     didn't run these.
                                        │     Move GFW-7 to In progress
                                        │       move_task
                                        │       Card    GFW-7 Stock sync with the warehouse every 15 minutes, and a
                                        │               war…
                                        │       Column  To do → In progress
                                        │     Save a new version of the note Lessons/Warehouse CSV
                                        │       memory_write
                                        │       Note  Lessons/Warehouse CSV
                                        │         # Warehouse CSV
                                        │
                                        │         The warehouse exports its stock as CSV, one row per SKU.
                                        │       − It comes once a day.
                                        │       + It comes every 15 minutes, in `stock_on_hand`.
                                        │       + Two failed reads in a row warn in the admin.
                                        │ ◆ Question  GFW-5: a wishlist in the browser, or after signi… GFW-5 · 25m ago
                                        │
                                        │ Run this for me 1
                                        │ ◆ KADE-5 Driver app: sign-off photo on delivery
                                        │     Blocked · Frontend Agent · Kade portal
                                        │     The Frontend Agent needs adb to put the driver app on the test phone.
                                        │     Frontend Agent asks you to run:
                                        │       sudo pacman -S android-tools
                                        │
                                        │ To do · My team 2
                                        │ ◆ GFW-6 Checkout: show the delivery date before payment
                                        │     Waits for your OK · High · Frontend Agent · Groene Fiets webshop
                                        │     Waiting for your OK: the Chief put this card here after using WebFetch, a
                                        │ Enter answer · A approve all 2
 ◆ 8 need you   ● 3 at work                                                                          Demo data   ? keys
```

- **The header:** `Inbox` (in the focus colour while the pane has the focus) and its count (`text-3`); on the right
  `1–31 of 46` when it scrolls. Under it, what Hersir answered to the last Approve, Discard, Approve all, Clear hold, OK
  or ×: the call's own sentence (`Approved: move GFW-7 to In progress. …`, `Discarded: …`) in `success`, or Hersir's
  sentence when it refused (`It was approved already, so it doesn't run again.`) in `danger`. It stays until the next of
  those keys or Esc.
- **From the Chief** (newest first, `waitingChats`): `◆`, the label (`Question`, `Approval`: `chatLabel`) in gold, the
  title, `· 2 to approve` while calls wait, the cards it is about (`text-2`), when (`relTime`). Under a chat with calls
  that wait for your Approve (`pending_actions`; the thread "Chief in the terminal" of card 9 like any chat): why they wait
  (the window's sentence) and each call as the window's `PendingActions` shows it: its line (bold), its tool (`text-3`),
  what it is about and what changes (`label  from → value`), why approving fails now (`warning`), and its text (on
  `side`) or diff (`+` in `success`, `−` in `danger`, long unchanged runs folded to a count), at most 12 lines.
- **Run this for me** (last updated first, `asksToRun`): the card, its hold, who asks, and the commands on `side`. Done,
  continue stays the window's for now.
- **The other cards that need you**, a group per column in board order (with more than one team `To do · My team`), last
  updated first: `◆` (`●` in teal while an agent works on it), the id, the title; then the hold's name in gold (`Waits for
  your OK` for one the Chief's change put on after a tool from outside Hersir; `Waits for your review` or `Waits for your
  deploy` on a card in Review or Deploy on you), the priority, who has it, the project; then why it is on hold, on at most
  two lines.
- **The selected item** has the `selected` fill, as on the board; it stays on its item as the list changes (on the next
  one when it left). The bottom line says what its keys do: `a approve · d discard · A approve all 2 · Enter the chat`,
  `Enter answer · x dismiss`, `Enter open · c clear hold`, `Enter open · o OK: only you take this hold off`.
- **Approve** (`a`) runs that call, once (`approve_pending_action`); **Discard** (`d`) runs nothing
  (`discard_pending_action`); **Approve all** (`A`) runs exactly the calls on screen, in their order
  (`approve_pending_actions` with their ids): a call that arrived after the last draw isn't in it.
- **Clear hold** (`c`) and **OK** (`o`, on a card that waits for your OK) take the hold off as the window's Clear hold and
  OK do (`update_task` with `hold: ""`). `c` on a card in Review or Deploy says it isn't on hold; `o` on another hold says
  `c` clears it; a hold Hersir refuses to take off shows Hersir's sentence, never a failure without one.
- **×** (`x`) on a question or approval of the Chief's that waits: `dismiss_chat`, and it leaves the Inbox as in the
  window. A chat with calls that wait has no ×: it says it stays until you approve or discard each.
- **Enter** opens the card (the card's view; Esc comes back here), or a chat's answer view (also from one of its calls).
- **Empty:** "Nothing needs you." and the window's line under it.

**The Approve list** (`approvals.rs`) is a part, not a view: the calls of a chat (`load`), a call's lines at a width
(`call_lines`), why they wait (`why`), and Approve, Discard and Approve all with what Hersir answered (`Said`). The Inbox
shows it under each chat; the Chief's pane (card 9) shows it for its own thread.

### Chat (`views/chat.rs`)

A chat of the Chief's that waits for you, to answer it: Enter on it in the Inbox opens it, with the box taking text.

```text
 Chief  Board
 ◆ Question  GFW-5: a wishlist in the browser, or after sig…
 Chief · 25m ago
   GFW-5 waits for a decision, and I'd rather ask you than
   guess.

   Should a wishlist without an account live in the
   browser, or should the shop ask the customer to sign in
   first?

   • In the browser: it works at once, but it is gone on
     another device.
   • Sign in first: one list everywhere, one step more.



────────────────────────────────────────────────────────────
 ›
 Enter send · Esc leave the box
 ◆ 8 need you   ● 3 at work              Demo data   ? keys
```

- **The header:** `◆` and the label in gold while it waits (the label alone in `text-2` after), the title (in the focus
  colour while the pane has the focus); on the right where it is scrolled to.
- **The messages,** oldest first and scrolled to the newest: yours and the Chief's, each its author (bold) and when, then
  the message as Markdown as a card's description is drawn; Hersir's notes (what you decided on a call) in `text-3`. Tool
  calls and the rest of the Chat page (the queue, files, Runs on) aren't here.
- **While the Chief answers** (`chat_live`, again at each `chat-changed`): `● The Chief is answering…` in teal. Its reply
  comes in live (`chat-events` with a message) and shows when it is a message, not word by word.
- **The box:** a rule (`line-2`), `›` and what you type (its end when it is longer than the line), the cursor while it
  takes text; under it its keys. Enter sends (`send_chat` with this thread); Esc leaves the box (the text stays); `e`
  outside it opens your editor for a longer answer. `Sent. The Chief's reply shows here when it is done.` in `success`, or
  why it couldn't go in `danger`.
- **`$EDITOR`:** `$VISUAL`, else `$EDITOR` (split as a shell splits it: `code --wait` works), else `nano` (on Windows
  `notepad`), on a file of its own in the temporary folder that starts with what the box holds. Meanwhile hersir-tui gives
  the terminal back (no mouse, no alternate screen, raw mode off) and its key reader reads nothing, so every key is the
  editor's. When the editor closes, the screen is hersir-tui's again, drawn whole, as it was; what was saved is sent (an
  empty file sends nothing and says so; an editor that ends with an error sends nothing either).
- **×** (`x`, outside the box): as in the Inbox.

### Memory (`views/memory.rs`, GA-415)

Memory's notes, as the window's Memory page has them (`src/pages/MemoryPage.tsx`). It opens from the sidebar, `>memory`,
`>memory [note]` and the search.

- **The notes** (`memory_notes`): a group per folder (bold, with its count), each note's title and when it changed
  (`text-3`); Enter reads the selected one. The header: `Memory` and how many; `Memory off` in `warning` while it is off.
- **A note:** the header shows its path. Under it `Updated 2h ago by Backend Agent · version 4` (`text-3`), its
  properties (the frontmatter) as `name  value`, and its text as Markdown, as a card's description is drawn.
- **Its links:** `Links` (its `[[…]]`, found as the window finds them: by title, a path picking between notes of one
  title, its own folder first) and `Linked from` (the notes whose links find it). Enter selects the first link in sight,
  ↑ ↓ the next, Enter follows it. A link to no note says `No note yet`, and Enter makes that note.
- **The search** (`/` in Memory; elsewhere `/` searches cards, notes and docs): typed on the bottom line, `memory_search`
  as you type (words, "phrases", `path:` and `tag:`), each note with the line that matched. Enter keeps the results, Esc
  stops.
- **Recently changed** (`r`, `memory_recent`): each note's last version, who wrote it (`You`, or an agent `in a run on
  GFW-3`), when and its version.
- **New** (`n`, `>memory add`): its path on the bottom line, then your editor with the window's template; saving it makes
  the note (`memory_create`) and opens it. A path that exists already or a title with `* " \ < > : | ? # ^ [ ]` is
  refused in the window's words.
- **Edit** (`e`): the note in your editor, saved as a new version (`save_doc` with its version). A note someone else saved
  meanwhile is refused with Hersir's sentence.
- **Move** (`m`): a new path (`memory_move`).
- **Memory on or off** (`M`), for every agent (`set_memory_enabled`).
- **Empty:** "No notes yet" and "Agents keep what they learn here, and the Chief its notes. n makes a note."
- Esc goes back from a link to the note, from a note to where it was opened (to the notes when Memory opened on it, by
  the search or `>memory <note>`, as Docs goes to the project's list), then out of Memory.

### Docs (`views/docs.rs`, GA-415)

A project's docs and its decision records, as the window has them: the docs of the project's Docs tab (`list_docs`,
`get_doc`) and the decisions of its Docs page (`docs_index`'s `decisions`; the page's web server, `docs_serve`, stays in
the window). It opens from the sidebar, `>doc`, `>doc [title]` and the search, on the project in view, else the first;
`p` picks another project with the fuzzy finder.

- **The header:** `Docs · GFW Groene Fiets webshop`; on the right where it is scrolled to.
- **The list:** `Docs 2`, each doc's title with `v4 · 2h ago`; then `Decisions 3`, the latest first: date, number, title
  and status (`text-2`). Empty: "No docs yet: n writes one." and "No decisions yet: they come from
  docs/decisions/NNNN-title.md, the Chief's records and the decision notes in Memory." When Hersir says Docs is off for
  the project: "Docs is off for this project: turn it on in the project's settings, under Docs."
- **A doc:** its title (bold), `GFW Groene Fiets webshop · version 4 · saved 2h ago` (`text-3`), then its text as
  Markdown, without a first heading that only repeats the title.
- **A decision:** `0003 · title` (bold); then its status, `Decided <date>` and its file; then each part (Context,
  Decision, Consequences…) with its heading bold, then its related files. Hersir's HTML for it is turned back into
  Markdown to draw it.
- **Writing:** `e` opens the doc in your editor; saving there makes a new version (`save_doc` from the version you read),
  and closing without a change saves nothing. When someone saved meanwhile, Hersir's sentence shows with "Save yours as a
  new version?": Enter saves yours from the current version, Esc discards yours (the window's conflict bar). `n` and `>doc
  add` ask for a title (`create_doc`), then show the new doc and open your editor. `r` renames it (`rename_doc`).
- The bottom line says what the keys do. Esc goes back to the list (on the doc or decision you read), then back.

### Usage (`views/usage.rs`, GA-415)

As the window's Usage page (`src/pages/UsagePage.tsx`: `usage_summary`, `subscription_limits`). It opens from the sidebar
and `>usage`.

```text
 Usage · This month · 1 Nov – 6 Nov                                  1–16 of 39
 p Today · P 30 days · s the subscriptions' limits
 API cost        $8.95  an estimate at API prices, not a bill
                 + an unknown cost for 1 run
 Input tokens    6.71M  cache reads and writes count as input
 Output tokens   157K
 Runs            23 runs · 7 chat turns

 API cost per day · $8.95 + unknown in 6 days
 1 Nov  █▏                                        $0.07 · 55.3K tokens
 2 Nov  █████████████████████▉                    $1.44 · 1.11M tokens
 3 Nov  ████████████████████████████████████▍     $2.40 · 1.84M tokens
```

- **The header:** `Usage · This month · 1 Nov – 6 Nov`, or `Usage · Subscription`. The line under it says what `p`, `P`
  and `s` do. The periods are the window's: Today, 7 days, 30 days, This month (first, as in the window).
- **Usage:** API cost (`+ an unknown cost for 1 run` under it when there is one), input tokens, output tokens, and runs
  and chat turns. Then the cost per day, a bar per UTC day in eighths (`█▉▊▋▌▍▎▏`, in `text-2`) with the cost and tokens
  beside it; the bars are tokens when no run reported a cost.
- **Per agent and per project:** two lines each: the name and the cost, then a share bar, the share, runs, input and
  output. The projects end with "Chat (no project)" and "Cards without a project". The numbers are the window's, so they
  add up to the same total. The cost note comes last. The window's Total, Agents and Projects tabs are one page here.
- **Empty:** "No runs this month." and the window's line under it.
- **Subscription** (`s`): each coding CLI with its kind and account folder; each limit with a bar and its share
  (`warning` from 80%, `danger` once reached), or "Not reported yet"; under it `Resets in 2h 10m · as of 12m ago · a
  window of 5 hours`. Then where the numbers come from, the agents on it (`(paused)`), the chats that run on it, and the
  window's note. Times are relative here, where the window says clock times.

### Settings (`views/settings.rs`, GA-415)

The window's Settings that work without the window, a section at a time, each with the window's own commands and words.
Each section is a part of its own (`views/settings/<key>.rs`, the trait `Part`): Runs and limits, Coding CLIs, MCP servers,
Notifications, Data and backups, Worktrees, Updates, Remote, Claude Desktop, Hersir Cloud, Terminal key; Appearance and
GitHub and Bitbucket say "Open it in the window: hersir --window."

- **Runs and limits:** the window's Runs fields (runs at once with its warning, memory for agent runs and per run, CPU,
  spend, minutes and tool calls per run and per chat answer), Pause all agents, Ask the Chief first, and the screenshot
  limits, each with the window's hint and checks. **Coding CLIs:** Claude Code's program and Detect, the other CLIs
  (add, change, `x` remove, find the installed ones: `list_clis`, `find_clis`, `save_clis`). **MCP servers:** each
  server, its tools and their risk, and whether the Chief's use of it is Allow or Ask for my OK (`save_agent_mcp`); sign
  out, `x` remove. Adding, importing, editing and signing in to a server stay in the window. **Notifications:** the four
  switches. **Worktrees:** the finished cards' worktrees, `x` removes one (anyway, after a question, with uncommitted
  changes), Remove all. **Claude Desktop:** connect, connect again, disconnect.
- **Data and backups:** the data folder; the backup settings (folder, when, also when I quit, keep), the last and next
  backup, Back up now (`back_up_now`), the backups in the folder; Enter on one restores it after the window's question
  ("Restore the backup of 3h ago? Hersir restarts to finish."): `start_restore`, then Restart now (`restart_to_restore`).
  Restoring from another folder or from Hersir Cloud stays in the window. **Updates:** the window's lines, Check now,
  New releases on or off, Update to <version> and its steps, then Restart Hersir (`restart_gizai`). **Remote:** on or
  off, keep awake, the paired devices (`x` removes one), and Add a device: its QR code drawn in half blocks (the
  window's `src/lib/qr.ts`, ported), the code to type and how long it works, then the window's question to add the device
  that joined (`remote_pair_answer`). **Hersir Cloud:** this computer's name, the account, storage, your computers (`x`),
  Cloud Backup; signing in and the recovery code stay in the window (Hersir's sign-in waits for the browser longer than a
  terminal call may). **Terminal key:** its fingerprint, when it was made and last used (`terminal_client_status`); Make a
  new key asks first ("Make a new terminal key? The old one stops working at once."), then `terminal_client_new_key`.

```text
 Settings · Runs and limits
 Runs and limits       │ Runs at once            3
 Coding CLIs           │ Memory for agent runs   16 GB
 MCP servers           │ Memory per run          8 GB
 Notifications         │ …
 Enter change
```

- **The header:** `Settings` (in the focus colour while the pane has the focus) and the section shown; on the right where
  it is scrolled to.
- **The sections** on the left, 24 columns and a `│` in `line-2`, from 70 columns (the pane's); narrower the list and a
  section show one at a time. The section shown is in the focus colour; while the keys go to the list it has the
  `selected` fill.
- **A section:** its values, each name in `text-3` in a column of 24 (narrower in a narrow pane), and the rows you act on;
  the chosen one has the `selected` fill. The bottom line says what its keys do (`Enter change`, `Enter switch`, `x
  remove`).
- **Changing a value** asks on the bottom line (a question of `form.rs`, starting with the value now): Enter saves it as
  the window's Save settings does (`get_settings`, the field changed, `save_settings`); a value the window refuses is
  refused with the window's sentence. A switch saves at once.
- **Restore and Make a new key can't be undone:** they ask first on the bottom line (Enter does it, Esc doesn't). After a
  restore or an update Hersir restarts, the status bar says `Reconnecting…` and hersir-tui connects again by itself (see
  Connecting); after a new terminal key it reconnects with the new key from the keychain, and the old one is refused.
- **Live:** a section loads again when Hersir says what it shows changed: the `settings` rows, `backups-changed`,
  `restore-changed`, `update-changed` (`live::SETTINGS_EVENTS`). Remote's pairing and Hersir Cloud's sign-in get no event
  in the terminal: while one waits, its section asks again every 2 seconds and draws each second (`View::due`,
  `View::tick`), and only then.
- **`--demo`** shows sample settings; its writes say "The demo doesn't change this: it has no Hersir."

## Projects, clients, the team, agents, people and labels (GA-414)

The window's pages for what Hersir works for and with, as views in the board's pane, each a line in the sidebar
(Projects, Clients, Team, Agents, People, Labels) and opened by its commands. A list is a header (its name bold, then its
count and what it shows in `text-3`), its columns' titles in `text-3`, then a row each, the selected one on `selected`.
Its columns fit the width: the name takes what the others leave, and when they don't fit the ones that matter least go
first (`table.rs`). What is out of sight shows on the header's right (`↓ 3 more`). A page (a project, a client, an agent)
is its header, then headings in bold with their fields (`text-3` names in a column of 16, `—` for an empty one) and its
rows; it opens at its top with nothing selected: ↓ selects the first row in sight, PgUp PgDn scroll a page, and its text
reads between its rows.

Every change goes through Hersir with the window's own command, and Hersir checks its rules: a refusal shows Hersir's
sentence (in the questions, which stay open; else in the status line) and changes nothing. What a change wrote loads
again at once here, and the window gets Hersir's `rows-changed` as for its own changes, so each shows the other's within
a second. The counts too, as on the window's pages: the Projects list, a project's page and a client's page load the
projects again when a project, client, card or run is written, the Clients list its clients when a client, contact,
project or card is, People when a person or card is. The board, the sidebar and the pickers don't show those counts, and
a card's write doesn't load their projects or clients again (the window's `COUNTS`). A change opens the window's form as questions on their summary (`Form::at_summary`): every field with its value
now; choosing one asks it, Enter saves them all as the window's Save does, and nothing changed saves nothing. Long texts
(a project's goal, a client's notes, an agent's instructions and allowed commands) are written in your editor; closing
it without a change saves nothing. The forms and writes are in `manage.rs`.

### Projects (`views/projects.rs`) and a project (`views/project.rs`)

```text
 Projects 3 · Active · f shows another
 Key   Project               Client               Status  Team     Open
 GFW   Groene Fiets webshop  De Groene Fiets      Active  My team     4
 KADE  Kade portal           Kade Logistics B.V.  Active  My team     4
 KDA   Kade driver app       Kade Logistics B.V.  Active  Mobile      3
```

- **The list** (`Data::projects`): key (in the project's own colour), name, client (`Internal` in `text-3` without one),
  status, team (with more than one team) and open cards. `f` shows another status, Active first, as the window's chips
  (Active, Paused, Done, All, Planned). From 60 columns the team and the client go first.
- **A project's page:** `● Groene Fiets webshop GFW · 2026-002 · De Groene Fiets · Active · My team` (the dot in its
  colour), then **Goal** (Markdown; `No goal written yet. Agents read it with every card: d writes it.`, and where that
  doesn't fit on one line `d writes it.` starts the next), **Cards** (its open and done counts, then its cards per
  column in the board's order, each `● at work` in teal, `needs you` in gold, or
  who has it), **Repository** (folder, link, main branch, merging, and what `check_repo` says of the folder: `On main ·
  clean`, `uncommitted changes` in `warning`, `Not a git repository` in `danger`), **Budget**, **Docs** (title, version,
  when), **Files** (name, size, when) and **Time tracking** (`project_time`: its agent time, tokens and runs, then per
  card with runs its agent time and tokens, teal while one runs). Enter opens the selected card, or a file in its app.

**`>project add`** asks one question at a time, with the window's rules:

1. **Name** (needed).
2. **Task key**: the window's `suggestKey` of the name (`Kade Logistics portal` → `KLP`, one word → its first 4
   letters, always starting with a letter; accents go first, as the window's NFD: `Café Örebro shop` → `COS`); 2 to
   6 letters or digits, else `The task key is 2 to 6 letters or digits.`
3. **Client**: `Internal (no client)` first, then every client. Typed text that is no client's name offers `New client:
   <name>` first: Enter makes that client at once (`save_client`, with only its name) and picks it; Hersir's refusal
   shows in the list's title and the list stays.
4. **Folder**: the folder hersir-tui started in when it is a git repository, else none. Tab completes a folder (`~` is
   your home; hidden folders only after a `.`); the box says what `check_repo` finds (`Git repository · on branch main`,
   `This folder isn't a git repository`, `There is no such folder`).
5. **Repository** link: the folder's GitHub or Bitbucket remote, as `check_repo` finds it.
6. **Main branch**: `main`.
7. **Team**: only with more than one team; the board's team first.

The summary adds what it didn't ask, each changeable: status Active, the first colour (Blue), and the folder's
suggested copies (`suggestCopy`: `.env`, `vendor/`). Enter creates the project (`save_project`), opens its page and asks
`Write its goal now? Agents read it with every card.`: Enter opens your editor, Esc leaves it for later. Esc creates
nothing; a client made on the way stays.

**`>project edit [project]`** (and `e` on the list or the page) is the window's project form on its summary: name, client
(a new one as above), team (with more than one), status, colour, folder, repository, main branch, merging (You merge,
Chief may merge), setup command, test runs at once, budget in euros and hours, and the goal. Another team asks first,
with the window's sentence (`Move GFW to Mobile? Its 9 cards go to the columns of the same kind, and My team's agents
are taken off them.`). `d` on the page writes the goal in your editor; `s` sets its status from a list.

### Clients (`views/clients.rs`) and a client (`views/client.rs`)

```text
 Clients 3 · All · f shows another
 Client               Main contact    City       KvK       BTW-nummer      Projects  Open  Status
 Atelier Mees         —               Haarlem                                     0     0  Lead
 De Groene Fiets      —               Utrecht    68873310  NL857712093B01         1     4  Active
 Kade Logistics B.V.  Marloes Visser  Amsterdam                                   1     4  Active
```

- **The list** (`Data::clients`): the window's columns; `f` shows one status (All first, then Active, Lead, Inactive).
- **A client's page:** its name with its kind and status; **Details** (legal name, KvK-nummer, BTW-nummer, IBAN, email,
  phone, website, address, country, payment terms); **Notes** (Markdown); **Contacts** (name, role, email, phone,
  `Primary`); **Projects** (key in its colour, name, status, open cards). Enter on a contact changes it (the window's
  contact form: name, role, email, phone, primary); on a project opens it. `c` adds a contact (the first is the primary
  one), `x` asks `Remove Sanne Visser from this client? Daan Bakker becomes the primary contact.` first, `d` writes the
  notes in your editor.

**`>client add`** asks the name, then each of the window's client fields in its form's order (legal name, type, status,
KvK-nummer, BTW-nummer, IBAN, payment terms, email, phone, website, street, postal code, city, country, notes), each
starting with the window's default (Company, Active, 30 days, NL) so Enter skips it; then the summary; Enter creates the
client and opens it. **`>client edit [client]`** is the same form on its summary.

### Team (`views/teams.rs`)

```text
 Team My team · 7 columns · t switches team
 Column       Mode    Next            Agents
 Backlog      —       —               —
 To do        Auto    In progress     Frontend Agent, Backend Agent
 In progress  Auto    Testing         Frontend Agent, Backend Agent
 Testing      Auto    Review          QA Agent
 Review       —       Merged: Deploy  —
 Deploy       Manual  Done            None
 Done         —       —               —
```

- The board's team's columns in the board's order (`t` switches team, with more than one): Auto or Manual, the next
  column (Review's: where merged cards go) and the agents on it. Backlog, Review, Done and Cancelled take no agents and
  are never Auto (`—`), as in the window.
- On the selected column: **Enter** or **`a`** lists the team's agents with `✓` before those on it; Enter takes or
  leaves one (`add_column_agent`, `remove_column_agent`) and the list stays, its first row `Done` closes it. **`m`**
  switches Auto and Manual (`set_column`; Hersir refuses Auto without a next column, with its sentence), **`n`** picks
  the next column (`None` clears it), **`r`** renames the column (`rename_state`).

### Agents (`views/agents.rs`) and an agent (`views/agent.rs`)

```text
 Agents 5 · 3 at work
 Agent           Role      Status  Team     Columns             Model    Working on  This month  Budget
 Backend Agent   Backend   Active  My team  To do, In progress  Default  ● GFW-1          $6.12       —
 Chief           Chief     Active  My team  None                Default  —                $0.00       —
```

- **The list:** every agent on every team (`get_team`), by name: role (Chief, QA, DevOps as the window names them),
  status, team (with more than one), the columns it is on, its model, the card it works on now (teal), what its runs cost
  this month (`usage_summary` for `month`) and its monthly budget. `p` pauses or resumes the selected agent
  (`set_agent_status`).
- **An agent's page:** its name, role, status and team, `● at work on GFW-1` in teal while it works; **Settings** (Runs
  on, model, effort, cards at once, budget, this month's spend, permission mode with the window's sentence for it, the
  columns it is on, its allowed commands); **Instructions** (Markdown); **Recent runs** (`agent_runs`: the card, how it
  ended, its title, when, how long, what it cost; teal while it runs). Enter opens the selected run in the run view; a
  run on no card (a board check, a chat) has no log to open there.

**`>agent edit [agent]`** (and `e`) is the window's agent form on its summary: name, model, effort (the CLI's levels;
Default), cards at once (1 to 10), budget in dollars a month (empty: none), Runs on (the coding CLIs), permission mode
(the CLI's modes, each with the window's sentence), allowed commands (one per line, in your editor) and instructions (in
your editor). What it leaves out (chat, board checks, folders, memory) stays as it is. **A change that widens what the
agent may run asks first** with what it allows: `Let Backend Agent run anything without asking (bypassPermissions), and
run Bash(cargo test:*)?`: a mode that runs anything (bypassPermissions, danger-full-access, yolo), new allowed commands.
The window shows a warning under such a mode; the terminal asks, as a confirmation is its warning. `d` on the page
writes the instructions in your editor.

**`>agent add`** makes an agent from a role: the team (with more than one; the board's first), the role (Chief,
Frontend, Backend, Design, QA, DevOps), the name (`Frontend Agent`, `Chief`), Runs on; the summary adds the permission
mode (the CLI's recommended one), cards at once (1) and the budget (none). Enter adds it with the role's instructions and
allowed commands (`role_template`, `role_tools`), as the window starts a new agent, and opens its page; a mode that runs
anything asks first.

**`>agent pause [agent]`**, **`>agent resume [agent]`**: the one named, else the one in view, else they ask.

### People (`views/people.rs`) and Labels (`views/labels.rs`)

- **People** (`list_users`): name, @handle, email, open cards. `n` (`>person add`) asks the name (it becomes their
  @handle) and the email, then adds them (`add_user`).
- **Labels** (`list_labels`): name, colour (`●` in it, with its name: Blue, Teal, …), cards. `n` (`>label add`) asks the
  name; the summary adds its colour, the first of the palette no label has yet, as the window. Enter or `e` changes the
  selected label's name or colour (`save_label`; a name in use is refused with Hersir's sentence).

## The command line (GA-419)

Hersir's commands start with `>` (Jefsev, 7 Dec 2026): `/` stays Claude Code's and Codex's, `:` vim's, so Hersir's
commands work next to them (card 9 opens this command line from the Chief's pane with `>`, at any time: GA-429).
The code: `cmdline.rs` (the prompt and its list), `finder.rs` (the fuzzy finder), `commands.rs` (the registry and the
commands of no view), `sidebar.rs`, `folder.rs` (a project's files).

```text
 Chief  Board
 My team · All projects                                            ← 1–3 of 7 →
 Backlog 3                 To do 5                   In progress 3
 ───────────────────────── ───────────────────────── ──────────────────────────
   KADE-4 Driver app: off…   GFW-3 Postcode and hou…   KADE-1 Export invoices …
     Low                       Medium                    High
┌ Commands ────────────────────────────────────────────────────────────────────┐
│ >board show [project]   Show the board, with focus; with a project only its …│
│ >board [project]        The same as >board show                              │
│ >board hide             Hide the board: the Chief's pane takes its width     │
└──────────────────────────────────────────────────────────────────────────────┘
 >bo
```

- **`>`** (in every view, while nothing takes text) opens a prompt on the bottom line, over the status bar: ` >`, what
  you type and the cursor (its end when it is longer than the line). Above it floats a list on `float` with a `line-2`
  border, the width of the screen, at most two thirds of its height: the commands that start with your words, each with
  its description (`text-3`), and once a command's words and a space are typed, its argument's items (`>card ` lists the
  cards, `>edit ` the projects, `>board ` the board commands and then the projects).
- **The longest command whose words match wins**, and what follows is its argument (`>board show GFW`). An item whose key
  is typed exactly (a card's id, a project's key, a team's name, any case) is the one picked, whatever ranks first.
- **A command that needs an argument you didn't give asks for it** with the fuzzy finder: the prompt becomes `>card ` and
  lists the cards. A command that acts on a card or a project takes the one in view (the card shown, the board's project),
  else asks.
- **A free argument** (`>card continue [note]`) is typed text, not an item: no list floats, and Enter runs the command
  with what follows its words.
- **Keys:** ↑ ↓, PgUp PgDn, Home End choose a row; Tab completes the chosen row (a command's words, a space after one that
  takes something; an item's key after its command); Enter runs the chosen row, also with nothing typed (`>`, ↓ to
  `>sidebar`, Enter); a click runs a row; Esc closes and changes nothing; Backspace on an empty prompt closes it; a click
  outside the list closes it. While it is open every character is text (q, ?, j, k, g and G too). ↑ on an empty
  prompt's first row brings back the commands you ran, newest first (this session only; ↓ goes forward again); on any
  other row, or before you ran one, ↑ chooses the row above.
- **Words that are no command search** as `/` does (`>wishlist` finds GFW-5, Enter opens it). Words that are neither:
  `No command >xyz. Type > to see them.` in the status line, in `danger`; an argument that matches nothing: `No card
  ZZZ-9.`
- **From the Chief's pane** (`>`, at any time, see Commands) the command line opens over the pane: `>`
  typed first closes it and types one `>` into the CLI (`>>` types a `>`), Esc or Ctrl+C closes it and sends nothing, and
  after a command the focus goes where the command says, else back to the pane. A command that asks questions
  (`>card add`, a confirmation) or gives a list to pick from keeps the keys until it closes: typing, Enter, a paste and
  Ctrl+] are its, none of it reaches the CLI; Esc or Ctrl+C closes the questions and makes nothing, and the pane has the
  keys again.
- **`/`** opens the same prompt with `/` over every open card (`Data.tasks`), matched by id and title, best match first:
  `GFW-5  Wishlist: save a bike for later · To do · Groene Fiets webshop`; after the cards Memory's notes (by path and
  title, `memory_notes`) and every project's docs (by title and project, `list_docs`), GA-415, then the projects, by key
  and name (`GFW  Groene Fiets webshop · Project`), and the clients, by name (`De Groene Fiets · Client`), GA-414
  (`commands::found`). Once something is typed the cards, notes and docs rank by how well they match, and the projects
  and clients come after every one of them that matches (`commands::search`). Its title is `Search`. Enter opens the
  card, the note in Memory, the doc in Docs, or the project's or client's page, in the board's pane. In a card `/` stays
  find in this card.

### The fuzzy finder

One finder for every list you pick from: the commands' arguments, the search, the board's team switcher (`t`) and project
filter (`p`), Changes' runs (`r`), `>edit`'s files, and the later cards' pickers (`Reply::Pick`).

- **fzf's matching** (the `nucleo-matcher` crate, as the Helix editor uses it; MPL-2.0, as `cssparser` and `selectors`
  Hersir already ships): the letters in order, with gaps (`wishlst` finds "Wishlist: save a bike for later"); matches at
  the start and at word starts rank higher; smart case (a capital makes it match case); fzf's `'exact`, `^start`, `end$`
  and `!not` work too. Best match first; among equal matches the list's order (cards by id), for files the shorter path
  first.
- **The look:** the title says what it lists and how many match, `Card 3 of 20` (`…` after it while a folder's files
  still come in); the letters that matched are bold; the chosen row has the `selected` fill; `Nothing matches.` in
  `text-3`.
- **Never holding up drawing or keys:** a key only restarts the matching; the program matches between draws, at most
  8 ms at a time, and comes back every 15 ms while there is more (`App::busy`, `App::tick`). Letters added at the end only
  match what matched before. With 50,000 file names, a release build takes 3 ms for the longest key and its draw and
  has matched everything after about 25 ms: `cargo run --release -p hersir-tui --example screen -- 120x40 --finder 50000
  s r c m a i n` says so.
- **A preview from 120 columns,** beside the list after a `│`: a card's title, column, assignee and the first lines of its
  description; a file's first lines (`Not text.` for another).

```text
┌ Card 3 of 20 ────────────────────────────────────────────────────────────────────────────────────────────────────────┐
│ GFW-5  Wishlist: save a bike for later · To do · Groene Fiets …│ Wishlist: save a bike for later                     │
│ GFW-7  Stock sync with the warehouse every 15 minutes, and a w…│                                                     │
│ GFW-8  Mollie refunds from the order page · Deploy · Groene Fi…│ Column    To do                                     │
│                                                                │ Assignee  Frontend Agent                            │
│                                                                │                                                     │
│                                                                │ Context                                             │
└──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────┘
 >card wish
```

### `>edit [project]`

The fuzzy finder over the project's files, in its linked folder (`repoPath` in `list_projects`), as git sees them: `git
ls-files --cached --others --exclude-standard` (the tracked files, and new files `.gitignore` doesn't hide). A folder
that isn't in a git repository (or no git): every file, skipping hidden folders, `node_modules`, `vendor` and `target`.
The files are found on a thread of their own and the list fills as they come, so a big repository never freezes the
screen. Enter opens the file in `$VISUAL` or `$EDITOR` in the project's folder (see Hand-offs), and hersir-tui comes back
fully drawn. The argument completes from the projects' keys and names; without one, the project in view (the card's, or
the one the board shows), else it asks which. A project without a folder says `KADE has no folder.`; a folder that is
gone, `GFW's folder isn't there: <path>`.

### The sidebar

`>sidebar` shows Hersir's sections at the left edge, as the window's sidebar; `>sidebar` again hides it. hersir-tui starts
with it as it was when it last closed, kept in `state.toml` (see Settings); hidden the first time, and in `hersir-tui
chief`.

```text
 Board            │ 1 Chief  2 DSO  +   Claude Code           ◆ 2 │ My team · All projects                                                         ← 1–3 of 7 →
 Inbox          8 │> Split GA-403's plan into cards               │ Backlog 3                     To do 5                       In progress 3
 Runs           3 │                                               │ ───────────────────────────── ───────────────────────────── ───────────────────────────────
 Projects         │● I'll make one card per phase, in Backlog.    │   KADE-4 Driver app: offline…   GFW-3 Postcode and house n…   KADE-1 Export invoices as CS…
 Clients          │                                               │     Low                           Medium                        High
 Team             │● hersir - create_task (MCP)                   │ ◆ KADE-5 Driver app: sign-of… ◆ GFW-5 Wishlist: save a bik… ● GFW-1 Mollie webhook: retry …
 Agents           │  ⎿  Made GA-404 in Backlog                    │     On hold · Frontend Agent      On hold · Medium · Front…     Urgent · Backend Agent
 People           │● hersir - move_task (MCP)                     │   GFW-9 Size guide per frame… ◆ GFW-6 Checkout: show the d… ● KADE-6 Invoice PDF: client l…
 Labels           │  ⎿  Waiting for your OK: move GFW-7 to In prog│     Low                           On hold · High · Fronten…     Medium · Frontend Agent
 Memory           │                                               │                                 GFW-7 Stock sync with the …
 Docs             │>                                              │                                   Medium · Waits for GFW-1
 Usage            │                                               │                                 KADE-8 Urgent: tracking pa…
 Settings         │                                               │                                   Urgent
```

- **Its sections** (`SECTIONS` in `sidebar.rs`, each with the route it opens; a later card adds its line there): Board,
  Inbox with the needs-you count (gold, as the status bar's), Runs with the at-work count (teal), then Projects,
  Clients, Team (the board's team), Agents, People and Labels (GA-414), then Memory, Docs, Usage and Settings (GA-415); a
  count of 0 shows nothing. The board's team switcher (`t`, `>team`) stays. The section open in the board's pane (the
  board, the Inbox, At work, one of the others, or the one under a card opened from it) is in the focus colour. The
  others open over the board (one open already comes to the top); Esc goes back to the board.
- **18 columns and a `│`** in `line-2`. From 120 columns: sidebar, Chief, board. From 80: the sidebar beside the one pane
  shown. Under 80: it floats over the pane (on `float`) and hides after a pick.
- **Keys:** while shown it comes first for Tab and Shift+Tab; with the focus ↑ ↓ (k j), g G choose a section (the
  `selected` fill), Enter opens it in the board's pane (which gets the focus), Esc gives the focus back. A click opens a
  section.

## A card's actions (GA-412)

Everything the window lets you do with a card (`actions.rs`), each with the window's own command (`src/api.ts`), from a
card (its keys), from the board (the selected card: `a`, `m`, `K` `J`; `n` a new card, `X` archive Done), from a run's log
(`S`, `U`, `a`) and with the commands (`>card move`, …; the Commands table). Each asks as `Reply::Do`, which the program
runs with the card as Hersir has it then.

```text
┌ GFW-5 actions 18 of 18 ──────────────────────────────────────────────────────┐
│ r   Rename: edit the title                                                   │
│ d   Edit the description in your editor                                      │
│ A   Edit the acceptance criteria in your editor                              │
│ m   Move to another column                                                   │
│ K   Move up in its column                                                    │
│ J   Move down in its column                                                  │
│ @   Assignee: a person or an agent                                           │
└──────────────────────────────────────────────────────────────────────────────┘
 >card edit GFW-5
```

- **The actions menu** (`a`, `>card edit [id]`): the fuzzy finder over this card's actions now, each with its key (Stop
  only while an agent works on it, Continue only after a run that stopped part-way, Clear hold and OK only on a hold,
  Archive in Done, Restore on an archived card); Enter does the one chosen.
- **Title** (`r`): a one-line box on the bottom line with the title; Enter saves it, an unchanged title saves nothing.
  **Description** (`d`) and **acceptance criteria** (`A`): Markdown in `$VISUAL` or `$EDITOR` (else `nano`, `notepad` on
  Windows) with hersir-tui suspended, as the Chat's `e` (see Hand-offs); closing it without a change saves nothing
  (`update_task`).
- **Move** (`m`, `>card move [column]`): the team's columns, the card's selected; it goes to the bottom of the column
  picked, as the window's Properties (`move_task` with a sort key after the column's last card). **Up and down** in its
  column (`K` `J`, `>card up`, `>card down`): a sort key between the cards around its new place (gizai-core's
  `sortkey`, the window's `keyForDrop`); at the top or bottom it says so.
- **Fields:** the assignee (`@`: Nobody, the people from `list_users`, then the team's agents, a paused one marked), the
  labels (`#`: the team's labels, `✓` before the card's; Enter takes or leaves one and the list stays; its first row,
  `Done: …`, closes it: `set_task_labels`), the priority (`P`), builds on (`b`: every open card, `✓` before those it
  builds on; Enter takes or leaves one: `add_builds_on`, `remove_builds_on`) and testing (`t`: On or Off). Each is the
  fuzzy finder in the command line, the card's value selected. In the labels and builds on, typing matches only the
  word `Done` of the first row (the names after it are in `text-3`), and once something is typed that row comes after
  every match: typing a name the card has and Enter leaves it.
- **A comment** (`C`): a one-line box; Enter adds it, `Tab` writes it in your editor and saving there adds it
  (`add_comment`).
- **Archive** (`x` on a card in Done, `archive_task`) and **restore** (`x` on an archived card, `restore_task`).
  `>card restore` away from an archived card lists the archived cards (`list_archived_tasks`, newest first); Enter
  restores one. **Archive every card in Done** (`X` on the board, `>card archive-done`): the cards in the Done columns of
  the board's team (of the project it shows), after a question on the bottom line with how many (`Archive the 4 cards in
  Done?  Enter archives them · Esc keeps them`); `archive_tasks`, and the cards it skipped with why in the status line.
- **Run** (`R`, `>card run [agent]`): the team's active agents (a paused one isn't offered), the suggested one first
  (`suggest_agent`: `suggested: assigned` or `suggested: on the column`); `start_run`. Refused here as in the window
  while the card is on hold ("clear the hold to run an agent") or an agent works on it. **Stop** (`S`): the card's live
  run (`stop_run`). **Continue** (`U`, `>card continue [note]`): the card's latest run when it stopped part-way after doing
  some work (the window's `canContinue`); `U` asks for a note in a one-line box (Enter with none continues without),
  the command takes it after its words (`>card continue use the CSV writer`); `continue_run`, and the note shows on the
  card as your comment. From a run's log, and on a run selected on a card, `S` and `U` act on that run.
- **Clear hold** (`H`) and **OK** (`o`, on a card that waits for your OK) as the Inbox's `c` and `o` (`update_task` with
  `hold: ""`).
- **Every change goes through Hersir.** What a write changed loads again at once (`Reply::Wrote`) and again at Hersir's
  `rows-changed` and `runs-changed`; nothing changes on screen before Hersir says so. A refusal shows Hersir's sentence in
  the status line (in `danger`) and changes nothing; the questions stay open with it.
- **`--demo`** answers a card's writes with "The demo doesn't change cards." (Clear hold and OK work there, as in the Inbox).

### The questions (`form.rs`)

A part of its own, not of a view: `>card add` asks with it, and GA-414 reuses it for `>project add` and `>client add`.

```text
┌ New card ────────────────────────────────────────────────────────────────────┐
│ Make the card                                                                │
│ Project       GFW  Groene Fiets webshop                                      │
│ Title         Wishlist: share a list                                         │
│ Column        Backlog                                                        │
│ Assignee      Frontend Agent                                                 │
│ Labels        frontend                                                       │
│ Priority      Medium                                                         │
│ Testing       On                                                             │
│ Description   Context (12 lines)                                             │
│ Acceptance    None                                                           │
└──────────────────────────────────────────────────────────────────────────────┘
 Enter makes the card · Esc makes nothing · ↓ change an answer
```

- **One question at a time** on the bottom line (over the status bar, as the command line), each starting with its
  default so Enter moves on. A box above it says which (`New card 2 of 9`) and what the keys do, or why Enter did
  nothing (`Give the card a title.`, Hersir's sentence) in `danger`.
- **Kinds:** a line of text (`Ask::Text`); one of a list (`Ask::One`: the fuzzy finder, as the command line's, the
  default selected); several of a list (`Ask::Many`: `✓` before those taken, Enter takes or leaves one, the first row
  `Done: …` moves on, and once something is typed it comes after every match, as in the labels' list); Markdown (`Ask::Long`: Enter skips it, or keeps what was written; `e` writes it in your editor);
  one of a list or a new one (`Ask::OneOrNew`, GA-414: typed text that is no item's offers `New client: <text>` first,
  made at once); a folder (`Ask::Folder`, GA-414: Tab completes it, the box says what Hersir finds there).
  Each question is asked with the answers before it, so a column comes from the project's team.
- **The summary:** every answer, its name in `text-3` in a column of 14; the first row (`Make the card`) is selected:
  Enter does it. ↑ ↓ (k j) choose an answer and Enter (or a click) goes back to its question, then to the summary
  again. An answer that no longer fits (a column of another team after the project changed) takes its question's
  default.
- **Esc** makes nothing, from any question or the summary; **Backspace** on an empty answer goes to the question before.
- **A question asked only from the summary** (`Question::later`, GA-414: a new project's status and colour) has its
  default there and isn't counted in `2 of 7`. **A form that starts on its summary** (`Form::at_summary`, GA-414: every
  edit) shows every field with its value now.
- A form of **one question** (the title, a comment, Continue's note) has no summary: Enter does it. A form of **no
  question** is a confirmation (`Form::confirm`): Enter does it, Esc doesn't.

- **A form with a `Guide`** (GA-444, the first-time setup) looks things up while it asks and makes its answers in steps:
  see The first-time setup. There Esc goes back a question and closes the form only on the first question and the summary.

**`>card add`** asks: the project (the one the board shows, else the first of the board's team), the title (needed), the
column (the team's first), the assignee (the first active agent on that column, as `suggest_agent` answers for a card
with nobody assigned; else Nobody), labels, priority (none), testing (On), the description and the acceptance criteria.
Enter on the summary makes the card (`create_task`) and opens it; Hersir's refusal keeps the summary open with its
sentence.

### The first-time setup (`setup.rs`, GA-444)

```text
┌ Welcome to Hersir ───────────────────────────────────────────────────────────┐
│ Start with the Chief                                                         │
│ Your name                Erwin                                               │
│ Projects folder          /home/erwin/projects                                │
│ Repositories             4 projects for 2 clients                            │
│ Team                     Software team                                       │
│ What your agents may do  Careful                                             │
│ Tools from Claude Code   None                                                │
│                                                                              │
│ Your first message to the Chief:                                             │
│ Hi! I just installed Hersir. It added these projects from                    │
│ /home/erwin/projects:                                                        │
│ - api (API), for Groene Fiets                                                │
└ PgDn: 9 more lines ──────────────────────────────────────────────────────────┘
 Enter starts · Esc closes the setup · ↓ changes an answer
```

The window's onboarding as one form, over the board, when hersir-tui starts and `onboarding_pending` is true: never with
`--demo` or in `hersir-tui chief`. Its rules and texts are the window's (`onboarding.rs` is `src/lib/onboarding.ts` in
Rust: a change to one is a change to both), and every question starts with the window's default.

| Question | Starts with | Says |
|---|---|---|
| Your name | your name as Hersir has it; needed | the coding CLIs found, your GitHub account, where to get Claude Code when it isn't installed, and that a backup is restored in the window |
| Projects folder | the usual folder in your home folder that holds a repository; empty: no projects | how many repositories it holds, or what is wrong with it (the scan's sentence). Tab completes and looks there; a folder without repositories says so once, and the next Enter goes on |
| Repositories | the ones active in the last 90 days, ticked | the window's groups and order: name, client (or `your own work`), stack and last activity. A project already is in `text-3` and can't be ticked. Asked only when the folder has any |
| Team | Software team | each template with the agents it brings |
| What your agents may do | Careful | the window's levels, only those that can be picked now |
| Tools from Claude Code | none | each MCP server Hersir doesn't have: its name here (`github-2` when `github` is taken), the Claude Code it is in, its command or address. Asked only when there are any |

- **Looking things up** happens while the first question is asked, without holding up the screen (`job.rs`,
  `Source::start`); Enter there waits for it and then goes on by itself. gh is waited for at most 4 seconds.
- **Its boxes:** over a line of text, a paragraph per thing found, then the keys. A list has its keys in its bottom border
  and, when a row is wider than the list, the chosen one in full under the rows (three lines kept for it). The count of
  matches shows only once something is typed.
- **The summary:** the answers, then what went wrong in `danger`, then the first message to the Chief, whole: PgDn, PgUp and
  the wheel scroll it, and the bottom border says how many lines there are more. The first row is `Start with the Chief`, or
  `Add my projects` without Claude Code (then no message shows, as none is sent). Another folder forgets the repositories
  ticked: that question comes first, then the summary.
- **Start** does what the window's `finish` does, in its order, and the bottom line says what (`Adding webshop, 2 of 4`).
  Meanwhile no key changes anything, but Ctrl+C still closes hersir-tui. It first asks `onboarding_pending` again: set up
  meanwhile in the window, it makes nothing and says `Hersir is set up already.` A failure shows in the summary; what was
  made stays, and the next Start skips it.
- **After it:** the Chief's chat, or the board with why there is none.
- **A note** (`Reply::Note`): what happened, in a box over the status bar until the next key or click, in as many lines as it
  takes: `Setup closed. >setup opens it again, >setup skip leaves it for good.`, `Hersir is set up already.`, why there is no
  chat. The status line would cut these at 80 columns, and nothing is wrong, so it isn't in `danger`.

`scripts/try-setup.sh --terminal` tries it on test data.

## Hand-offs (GA-411)

What hersir-tui leaves to other programs (`handoff.rs`). A view asks with `Reply::Hand`; the program does it
(`main.rs`), so a test never starts one.

- **Your editor** (`e` on a card): the same editor as the Chat's `e` (`editor::command`): `$VISUAL`, else `$EDITOR` (split
  as a shell splits it: `code --wait`), else `nano` (`notepad` on Windows), in the card's worktree: its latest run's
  `worktreePath`. An editor that opens folders (Vim, Neovim, Helix, Emacs, VS Code and most) gets `.`; nano, micro and the
  like start in the folder without a file.
- **Your shell** (`!` on a card): `$SHELL`, else `/bin/sh` (`%COMSPEC%`, else `cmd.exe`, on Windows), in the worktree.
- **A project's file** (`>edit`, GA-419): the same editor with the file's path (relative to the folder), started in the
  project's folder.
- **The editor and the shell take the terminal** as the Chat's editor does (`term::suspend` and `term::resume`, with the
  same pause of the key reader): hersir-tui stops reading keys, gives the terminal back as it was (the main screen, no raw
  mode, no mouse, the cursor), waits for them to exit, then takes it again, clears it, draws everything anew and loads
  everything again (the worktree may have changed). Ctrl+C and Ctrl+\\ are theirs meanwhile: hersir-tui ignores them on
  Linux and macOS until they exit.
- **A file's app and the system viewer** (Files `Enter`, Screenshots `o`): `xdg-open` on Linux and the BSDs, `open` on
  macOS, `start` on Windows, beside hersir-tui (a session of its own, so it stays when the terminal closes). **A text file
  to read** (Files `e`): the editor, waiting as above.
- **Copies:** Hersir answers the terminal with the path of the file it keeps (`open_file`, `screenshot_bytes`: contract
  C1). hersir-tui never opens that file itself: it copies it under its own name to `hersir-tui/<stored name>/` in the
  temporary folder, read only, and opens the copy (a copy there of the same size is used again).
- **The pull request** (`p`): its address in the browser (`xdg-open`, `open`, Windows' `url.dll`).
- What couldn't start says why in the status line ("hersir-tui couldn't find your editor, hx. Set $EDITOR to the editor
  you use.").

## Pictures (GA-411)

- **Which terminals:** ratatui-image (`images.rs`) asks the terminal which of kitty's graphics protocol, iTerm2's inline
  images and sixel it draws, and the size of its cells: kitty, Ghostty, WezTerm (iTerm2's protocol), iTerm2, foot and
  other sixel terminals answer. It asks once, when Screenshots first opens, with hersir-tui's own reading of keys paused
  (the answer comes as input); a terminal that doesn't answer costs at most 2 seconds, once. A terminal with none of the
  three gets no pictures in the terminal: its screenshots open in the system viewer (half blocks show no text).
- **Inside tmux:** pictures go through tmux's passthrough only when it is on already (`allow-passthrough` `on` or `all`
  for the pane: `tmux display -p "#{allow-passthrough}"`); hersir-tui never turns it on. Off (tmux's default) means the
  system viewer.
- **Never a broken screen:** when a picture goes or changes, hersir-tui clears the screen and draws again, so no part of
  it stays; a resize and the way back from your editor or shell redraw everything.

## Keys

One table for every view. A later card adds its view's keys here and in its view's `INFO.keys`; `?` lists the keys of
every view, then the focused view's own, then the mouse, from those lists.

**Only plain keys, and Ctrl+C.** No Ctrl or Alt chord: a multiplexer takes those before hersir-tui sees them (tmux's prefix
`Ctrl+B`; Zellij's modes `Ctrl+G`, `Ctrl+P`, `Ctrl+T`, `Ctrl+N`, `Ctrl+H`, `Ctrl+S`, `Ctrl+O`, `Ctrl+Q` and its `Alt+`
keys; Herdr's prefix keys), and plain letters always reach it. The exceptions are the Chief's pane's, where every other key
is the CLI's: **Ctrl+]** leaves it (neither Claude Code nor Codex nor those multiplexers use it), and its sessions' tabs
(GA-432) switch with **Alt+1…9** and **Ctrl+PgDn**, **Ctrl+PgUp** (the tabs are a click too, for when a multiplexer
takes them; `[keys]` moves them). While the command line or a find takes text, every
character is text (q and ? too), Backspace removes one, Enter and Esc end it, and other keys do nothing (in the command
line ↑ ↓ PgUp PgDn Home End choose and Tab completes).

**Your own keys** (`[keys]` in `config.toml`, see Settings): any key of these tables moves to another,
`">" = "\\"` for example. The new key then does what the old one did in every view, and the old one does nothing (in
the Chief's pane it goes to the CLI). It counts only where hersir-tui reads keys as keys: while something takes text
(the command line, a find, the questions, the Chief's CLI) every key is the text it types. In the Chief's pane the
command key moves too (`\` opens the command line at any time, `\\` types a `\`, `>` goes to the CLI), and so
does Ctrl+]. `?` and the status bar's `? keys` show the moved keys; the hints inside the views (the Chief's bar's `· y`,
a view's bottom line) still name the defaults. A move is refused, with a line in the status bar that says why, when its
key isn't one of these, when the new key already does something else (unless that key moves too: `"q" = "x"` with
`"x" = "q"` swaps them), when two moves want the same new key, or for Ctrl+C, which always closes.

### Every view

| Keys | Does |
|---|---|
| `↑` `↓` `←` `→`, `h` `j` `k` `l` | Move |
| `Enter` | Open |
| `Esc` | Back (to the view under this one; on the board: show every project's cards again) |
| `Tab`, `Shift+Tab` | The next pane, the previous one (under 120 columns: show it); the sidebar first while shown |
| `>` | Commands: type to narrow them, Enter runs one (see Commands) |
| `/` | Search: every card, by id and title, then the projects and clients (in a card: find in it) |
| `w` | At work: the runs that work now |
| `z` | The Chief's pane full screen, with the focus (Ctrl+] or `>board show`: the board again) |
| `y` | The calls in the Chief's session that wait for your OK, in its pane |
| `Alt+1…9` | The Chief's session with that number (its tab), in its pane, with the focus; also while you type in the pane |
| `Ctrl+PgDn`, `Ctrl+PgUp` | The Chief's next session, the previous one (around at the ends), in its pane, with the focus |
| `?` | The keys (↑ ↓ scroll them; `Esc` or `?` closes) |
| `i` | The Inbox: what needs you (in the board's pane) |
| `q`, `Ctrl+C` | Close hersir-tui; Hersir keeps running |

### Board

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The card above, below |
| `←` `→` `h` `l` | The column left, right (scrolls sideways when it isn't shown) |
| `Enter` | Open the selected card |
| `PgUp` `PgDn` | A page up or down the column |
| `g` `G`, `Home` `End` | The column's first or last card |
| `t` | Switch team (when there are more): `>team ` |
| `p` | Show one project's cards: `>board show ` |
| `Esc` | Show every project's cards again |
| `a` | The selected card's actions, each with its key (see A card's actions) |
| `m` | Move the selected card to another column |
| `K` `J` | Move the selected card up, down in its column |
| `n` | A new card: `>card add` |
| `X` | Archive every card in Done (asks first, with how many) |

### Card

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | Scroll a line |
| `PgUp` `PgDn`, `Space` | Scroll a page |
| `g` `G`, `Home` `End` | Top, bottom |
| `/` | Find in this card; `Enter` goes to it |
| `n` | The next one found |
| `Enter` | Select a run (the first in sight, else the newest); on a run: open its log |
| `↑` `↓` `k` `j` on a run | The run above, below |
| `Esc` | Back to the board, on this card (on a run: scroll again) |
| `c` | Its changes |
| `s` | Its screenshots |
| `f` | Its files, its project's and its client's |
| `e` | Your editor in its worktree (refused while an agent works on it) |
| `!` | Your shell in its worktree (refused while an agent works on it) |
| `p` | Its pull request in the browser |
| `a` | Its actions: every one, with its key |
| `r` | Rename: edit the title in a one-line box |
| `d` | Edit the description in your editor |
| `A` | Edit the acceptance criteria in your editor |
| `m` | Move to another column |
| `K` `J` | Move up, down in its column |
| `@` | Assignee: a person or an agent |
| `#` | Labels: Enter takes or leaves one |
| `P` | Priority |
| `b` | Builds on: Enter takes or leaves a card |
| `t` | Testing on or off |
| `C` | Add a comment (`Tab` in the box: in your editor) |
| `R` | Run: start an agent on it (the suggested one first) |
| `S` | Stop the agent that works on it (on a selected run: that run) |
| `U` | Continue its stopped run, with a note (on a selected run: that run) |
| `H` | Clear hold |
| `o` | OK: take off the hold that waits for your OK |
| `x` | Archive a card in Done; on an archived card: restore it |

### Chief

With the focus in the pane and its session open, every key goes to the Chief's CLI but these (and the tab keys of
Every view: no Alt+digit reaches the CLI):

| Keys | Does |
|---|---|
| `Ctrl+]` | Leave the pane (to the board, shown again when hidden); in `hersir-tui chief`: close, the sessions keep running |
| `>` | Hersir's command line over the pane, at any time; `>>` types one `>` |

After the session ended or was refused: `Enter` continues it (tries again), `n` starts a new one. While the Chief shows
in the window or another hersir-tui (GA-423): `Enter` shows it here, `Ctrl+]` leaves the pane, `>` opens the command
line, and no other key does anything. In the calls that wait for your OK: `a` approve, `d` discard, `A` approve all, `↑`
`↓` (`j` `k`) choose, `Esc` back to the CLI.

### At work

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The run above, below |
| `g` `G`, `Home` `End` | The first, the last run |
| `Enter` | Open the selected run's log |
| `Esc` | Back |

### Run

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The line above, below (up stops following) |
| `PgUp` `PgDn`, `Space` | A page up, down |
| `g`, `Home` | The first line |
| `G`, `End`, `f` | The end, and follow it while the run works |
| `Enter` | Unfold or fold a tool call's result |
| `S` | Stop this run while it works |
| `U` | Continue this run when it stopped part-way, with a note |
| `a` | The card's actions |
| `Esc` | Back |

### Changes

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The file above, below; in a diff: scroll a line |
| `Enter` | The selected file's diff |
| `PgUp` `PgDn`, `Space` | A page up or down (`Space` in a diff) |
| `g` `G`, `Home` `End` | Top, bottom |
| `n` `p` | In a diff: the next, the previous file |
| `]` `[` | In a diff: the next, the previous change |
| `z` | In a diff: show or fold the unchanged lines |
| `r` | One run's changes, or all of them again (in the fuzzy finder) |
| `Esc` | Back to the files, then to the card |

### Screenshots

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The screenshot above, below |
| `Enter` | Show it in the terminal (in the system viewer when the terminal draws no pictures) |
| `o` | Open it in the system viewer |
| `←` `→` `h` `l` | Showing one: the previous, the next |
| `g` `G`, `Home` `End` | The first, the last |
| `Esc` | Back to the list, then to the card |

### Files

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The file above, below |
| `Enter` | Open it in its app (a copy) |
| `e` | Read a text file in your editor (a read-only copy) |
| `g` `G`, `Home` `End` | The first, the last |
| `Esc` | Back to the card |

### Inbox

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The item above, below (a chat, a call, a card) |
| `PgUp` `PgDn` | A page up or down |
| `g` `G`, `Home` `End` | The first or last item |
| `Enter` | Open the card, or the chat's answer view (also from one of its calls) |
| `a` | Approve the selected call: it runs, once |
| `d` | Discard the selected call: nothing runs |
| `A` | Approve all: every call on screen, in this order |
| `c` | Clear hold on the selected card |
| `o` | OK on a card that waits for your OK after a tool from outside Hersir |
| `x` | Dismiss the selected chat (a question or approval of the Chief's) |
| `Esc` | Clear what Hersir answered, then back |

### Chat

| Keys | Does |
|---|---|
| `Enter` | In the box: send the answer; outside it: type in the box |
| `Esc` | Leave the box (the text stays); outside it: back to the Inbox |
| `e` | Write the answer in `$VISUAL` or `$EDITOR`; saving it sends it |
| `x` | Dismiss the chat (a question or approval of the Chief's) |
| `↑` `↓` `k` `j` | Scroll a line (outside the box) |
| `PgUp` `PgDn` | Scroll a page (also in the box) |
| `g` `G`, `Home` `End` | Top, bottom (outside the box) |

While the box takes text every character is text (`q`, `?`, `i` and `e` too), as in a search.

### Projects

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The project above, below |
| `Enter` | Open the selected project |
| `n` | New project (`>project add`) |
| `e` | Change the selected project (`>project edit`) |
| `f` | Show another status: Active, Paused, Done, All, Planned |
| `Esc` | Back |

### Project

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The card or file above, below (above the first: scroll up) |
| `PgUp` `PgDn`, `g` `G` | A page up or down; the top, the end |
| `Enter` | Open the selected card, or the file in its app |
| `e` | Change the project (`>project edit`) |
| `d` | Write its goal in your editor |
| `s` | Set its status |
| `Esc` | Back |

### Clients

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The client above, below |
| `Enter` | Open the selected client |
| `n` | New client (`>client add`) |
| `e` | Change the selected client (`>client edit`) |
| `f` | Show one status: All, Active, Lead, Inactive |
| `Esc` | Back |

### Client

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The contact or project above, below |
| `Enter` | Change the selected contact, or open the project |
| `c` | Add a contact |
| `x` | Remove the selected contact (asks first) |
| `e` | Change the client (`>client edit`) |
| `d` | Write its notes in your editor |
| `Esc` | Back |

### Team

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The column above, below |
| `Enter`, `a` | The column's agents: Enter takes one on or off |
| `m` | Auto or Manual |
| `n` | Its next column |
| `r` | Rename the column |
| `t` | Switch team (when there are more) |
| `Esc` | Back |

### Agents

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The agent above, below |
| `Enter` | Open the selected agent: settings, instructions, runs |
| `n` | New agent from a role (`>agent add`) |
| `e` | Change the selected agent (`>agent edit`) |
| `p` | Pause or resume the selected agent |
| `Esc` | Back |

### Agent

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The run above, below |
| `Enter` | Open the selected run's log |
| `e` | Change its settings (`>agent edit`) |
| `d` | Write its instructions in your editor |
| `p` | Pause or resume it |
| `Esc` | Back |

### People

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The person above, below |
| `n` | Add a person (`>person add`) |
| `Esc` | Back |

### Labels

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The label above, below |
| `Enter`, `e` | Rename or recolour the selected label |
| `n` | New label (`>label add`) |
| `Esc` | Back |

### Memory

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The note above, below; in a note: scroll, or the link above, below |
| `Enter` | Read the selected note; in a note: select a link (the first in sight), then follow it |
| `/` | Search the notes: words, "phrases", path: and tag: |
| `r` | Recently changed: who wrote each note last |
| `n` | A new note: its path, then your editor |
| `e` | Edit the note in your editor |
| `m` | Move the note: a new path |
| `M` | Memory on or off, for every agent |
| `PgUp` `PgDn`, `Space` | A page up or down |
| `g` `G`, `Home` `End` | Top, bottom |
| `Esc` | Back: the link, the note, then out of Memory |

### Docs

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | The doc or decision above, below; reading one: scroll a line |
| `Enter` | Read the selected doc or decision |
| `e` | Write the doc in your editor: saving it saves a new version |
| `n` | A new doc: its title, then your editor |
| `r` | Rename the doc |
| `p` | Another project's docs |
| `PgUp` `PgDn`, `Space` | A page up, down |
| `g` `G`, `Home` `End` | The first, the last; reading: top, bottom |
| `Esc` | Back to the list, then back |

### Usage

| Keys | Does |
|---|---|
| `p` `P` | The next period, the one before (Today, 7 days, 30 days, This month) |
| `s` | The Subscription tab; `s` again the usage |
| `u` | The usage: totals, per day, per agent, per project |
| `↑` `↓` `k` `j` | Scroll a line |
| `PgUp` `PgDn`, `Space` | Scroll a page |
| `g` `G`, `Home` `End` | Top, bottom |
| `Esc` | Back |

### Settings

| Keys | Does |
|---|---|
| `↑` `↓` `j` `k` | A section; in a section: a row |
| `Enter`, `→` `l` | Go into the section; on a row: do it (change, switch, make…) |
| `x` | On a device, a computer, a worktree, a CLI or an MCP server: remove it (asks first) |
| `L` | On an MCP server: list its tools again |
| `PgUp` `PgDn` | A page up or down |
| `g` `G`, `Home` `End` | The first, the last |
| `Esc`, `←` `h` | Back to the sections, then back |

### Commands

`?` lists them after the keys, from each view's `INFO.commands` and `commands::OWN`, in this order. A later card adds its
commands here and in its view's module.

| Command | Does |
|---|---|
| `>board show [project]` | Show the board, with focus; with a project only its cards (as p) |
| `>board [project]` | The same as >board show |
| `>board hide` | Hide the board: the Chief's pane takes its width |
| `>team [name]` | Switch the board's team (as t) |
| `>card [id]` | Open a card |
| `>card add` | A new card: asks for each field, then makes it |
| `>card edit [id]` | The card's actions, each with its key (as a) |
| `>card title` | Edit the title (as r) |
| `>card description` | Edit the description in your editor (as d) |
| `>card criteria` | Edit the acceptance criteria in your editor (as A) |
| `>card move [column]` | Move to another column (as m) |
| `>card up` | Move up in its column (as K) |
| `>card down` | Move down in its column (as J) |
| `>card assign [who]` | The assignee: a person or an agent (as @) |
| `>card label` | Take or leave labels (as #) |
| `>card priority` | The priority (as P) |
| `>card builds-on` | The cards it builds on (as b) |
| `>card testing` | Testing on or off (as t) |
| `>card comment` | Add a comment (as C) |
| `>card run [agent]` | Run: start an agent on it (as R) |
| `>card stop` | Stop the agent that works on it (as S) |
| `>card continue [note]` | Continue its stopped run, with a note (as U) |
| `>card archive` | Archive a card in Done (as x) |
| `>card archive-done` | Archive every card in Done (asks first, with how many) |
| `>card restore` | Restore an archived card (as x on one; else the archived cards) |
| `>card clear-hold` | Clear hold (as H) |
| `>card ok` | OK: take off the hold that waits for your OK (as o) |
| `>changes [id]` | The card's changes (as c on a card) |
| `>screenshots [id]` | The card's screenshots (as s) |
| `>files [id]` | The card's files, its project's and its client's (as f) |
| `>shell [id]` | Your shell in the card's worktree (as !) |
| `>pr [id]` | The card's pull request in the browser (as p) |
| `>chief [name]` | The Chief's pane, with focus: the default session, or the session name (opened when it doesn't run) |
| `>chief open` | The same as >chief |
| `>chief resume` | The same as >chief |
| `>chief new` | A new session of the Chief beside the others: asks its name |
| `>chief start` | A new session in the tab shown (asks first while one is open) |
| `>chief stop` | End the session in the tab shown (asks first) |
| `>approve` | The calls that wait for your OK in the tab shown (as y) |
| `>runs` | At work: the runs that work now (as w) |
| `>inbox` | The Inbox: what needs you (as i) |
| `>project [project]` | A project's page (without one: the Projects list) |
| `>project add` | A new project, one question at a time, then a summary |
| `>project edit [project]` | Change a project: the one in view, else pick one |
| `>client [client]` | A client's page (without one: the Clients list) |
| `>client add` | A new client: its name, then each field (Enter skips one) |
| `>client edit [client]` | Change a client: the one in view, else pick one |
| `>team columns` | The team's columns: their agents, Auto or Manual, next column |
| `>agent [agent]` | An agent's page (without one: the Agents list) |
| `>agent add` | A new agent from a role, with the role's instructions |
| `>agent edit [agent]` | Change an agent's settings: the one in view, else pick one |
| `>agent pause [agent]` | Pause an agent: it starts no new run |
| `>agent resume [agent]` | Resume a paused agent |
| `>person add` | Add a person: their name (their @handle) and email |
| `>label add` | A new label: its name, and its colour |
| `>memory [note]` | Memory: its notes; with a note, read it (e edits it) |
| `>memory add` | A new note: its path, then your editor |
| `>doc [title]` | Docs: the project's docs; with a doc, read it |
| `>doc add` | A new doc in the project in view: its title, then your editor |
| `>usage` | Usage: tokens and cost, and the subscriptions' limits |
| `>settings [section]` | Settings; with a section, that one |
| `>sidebar` | Show or hide the sidebar |
| `>edit [project]` | Open a file of the project's folder in your editor |
| `>setup` | The first-time setup: your name, projects and team |
| `>setup skip` | Leave the first-time setup for good |
| `>keys` | The keys and the commands (as ?) |
| `>quit` | Close hersir-tui (as q); Hersir keeps running |

**`>` in the Chief's pane:** with the focus there, `>` opens this command line over the pane at any time instead of
going to the CLI: at a message's start and in the middle of one, after Backspace, Esc, an arrow, Tab, a paste or a
permission prompt's answer (GA-429: hersir-tui can't see whether the CLI's input is empty). In the command line `>` as
its first character closes it and sends one `>` (so `>>` types a `>`); Esc and Ctrl+C send nothing. Every other key
goes to the CLI, `/` and `:` included, and a paste goes as one, with any `>` in it.

`>chief`, `>chief open` and `>chief resume` show the Chief's pane with the focus (under 120 columns: that pane) on the
default session's tab and continue its last session (`chief_terminal_open` with `fresh` false). `>chief DSO` does the
same for the session DSO: its tab when it runs, else a new tab that opens it (`name` `DSO`); the name is typed, so the
command line has no list for it. `>chief new` asks `Name of the new session:` (Enter opens it, Esc opens nothing), as a
click on the tabs' `+` does. `>chief start` and `>chief stop` act on the tab shown and ask in the command line first
while its session is open (`End the Chief's session and start a new one?`, `End the Chief's session?`, for another
session `End the Chief's session DSO?`: `y` chooses `Yes` (chosen first) and `n` chooses `No`, as ↑ and ↓ do; Enter does
the chosen one, Esc keeps the session; other characters do nothing), then end it (`terminal_close`) and, for start,
open a new one (`fresh` true). `>board hide` and
`>board show` are the pane's zoom too; in `hersir-tui chief` a command that shows a view turns it into the full layout.

`>changes`, `>screenshots`, `>files`, `>shell` and `>pr` run the card's own code for its key (`c`, `s`, `f`, `!`, `p`), on
the card given, else the one in view, else they ask which.

### Mouse

| | Does |
|---|---|
| Click | Focuses the pane and selects: a card, a column, a pane's name (under 120 columns), a row of the command line's list (it runs), a section of the sidebar (it opens), a run (on a card, in At work), a line of a run's log, an item in the Inbox, a row of a list or a page (GA-414), the Chief's pane (it gets the focus; a click outside it leaves it). A click on the Chief's bar opens
the calls that wait for your OK; on one of its tabs, shows that session; on its `+`, asks the name of a new session. A click on the selected card, run, Inbox item or row opens it; on the selected line of a log, it unfolds or folds its result. A click on the status bar's "at work" count (in `hersir-tui chief`, the Chief's header's) opens At work. A click on the header's `←` or `→` scrolls the columns. A click closes the keys; a click outside the command line's list closes it. |
| Wheel | Scrolls what is under the pointer: a board column, a card, a run's log, the Inbox, a chat, the command line's list, the keys, the Chief's history (or the CLI's own, when it asked for the mouse); in At work it moves the selection. With Shift (or a sideways wheel) the board's columns. |

Selecting text stays the terminal's: Shift+drag in most terminals.

## Colours

Hersir's own tokens (`design/tokens.json`), in `crates/hersir-tui/src/theme.rs`:

| Token | Dark | Light | Draws |
|---|---|---|---|
| `island` (`bg`) | `#181a1c` | `#ffffff` | The screen, with a fixed theme or when the terminal didn't say its background; on auto hersir-tui draws on your terminal's own background |
| `text` | `#ededf0` | `#14161b` | Titles, values, Markdown |
| `text-2` | `#a5a8b1` | `#4b4f59` | Ids, who has a card, the project |
| `text-3` | `#8a8e98` | `#636772` | Property names, counts, `No cards`, times, `? keys` |
| `line-2` | `#3f434a` | `#d0d3da` | The columns' rules, the line between panes, the border of what floats |
| `selected` | `#2e3138` | `#e6e9f0` | The selected card, the line found, the chosen row of the command line |
| `float` | `#22242a` | `#ffffff` | The keys, the command line's list, the sidebar under 80 columns |
| `side` | `#141519` | `#f3f4f7` | Code blocks |
| `raised` | `#1f2125` | `#f0f2f5` (`hover`) | `code` in text (light: `raised` is white like the screen, so `hover`) |
| `focus` | `#8aabff` | `#2f5bdb` | **Focus**, bold: the focused pane's view name, the selected column's name, the shown pane's name, the sidebar's open section |
| `accent` | `#6f97ff` | `#2f5bdb` | Links, underlined |
| `live` | `#2fd3c6` | `#0b7d73` | **An agent works on it now**: `●`, `● 3 at work`, `Running`, `works on it`, the runs in At work, a live run's header |
| `needs` | `#f2a53a` | `#9a5800` | **Needs you**: `◆`, `◆ 4 need you`, `On hold`, the hold, Needs your decision, QA failed |
| `danger` | `#f2706b` | `#c93530` | `Urgent` (`pr-urgent`), Failed, what couldn't load, a tool call's error, a refused call, a run's cap |
| `success` | `#4cc38a` | `#1a7f4e` | A run that ended well, `☑`, `Done` and `Hersir pushed …` in a run's log |
| `warning` | `#dcd839` | `#756a18` | Hit a limit, Hersir's notes in a run's log, what a screenshot set left out |
| `diff-add` | `#4cc38a` | `#167347` | An added line's number and `+`, `+` counts, `A` |
| `diff-del` | `#f2706b` | `#b42d29` | A removed line's number and `−`, `−` counts, `D` |
| `diff-add-soft` | `#1d2b27` | `#eaf8ef` | Behind an added line (the token's rgba over `island`) |
| `diff-del-soft` | `#2e2324` | `#fdefef` | Behind a removed line |
| `diff-fold` | `#202228` | `#f1f3f8` | Folded unchanged lines, with `text-2` |

- **Teal only for an agent at work, gold only for needs you, blue for focus and links.** Every other state is a word, not a
  colour. A project's and a label's own colour (`Theme::swatch`) marks only them: a project's key or dot, a label's dot.
- **Dark or light** as the terminal's background is (`theme = "auto"`, the default): hersir-tui asks the terminal its
  background colour (OSC 11, followed by DA1 so a terminal that doesn't answer costs nothing; at most 0.5 s for one that
  answers neither) and takes light when it is light; without an answer `COLORFGBG` (Konsole, rxvt) decides, else dark.
  Not asked on Windows. `theme = "dark"` or `"light"` in config.toml, or `--theme dark` or `light`, fixes it.
- **The background.** With the theme on auto, hersir-tui draws on your terminal's own background (GA-430): once the
  terminal said it (its OSC 11 answer, or `COLORFGBG`), the screen, every pane, the sidebar, the status bar and the
  Chief's pane (the CLI's default background, and the area past its screen) paint none of their own (Reset). What has a
  fill keeps it: the selected card or line (`selected`), what floats (`float`), code blocks (`side`), `code` in text
  (`raised`) and the diff lines (`diff-*`); the text colours are the same. A fixed theme paints Hersir's own `island`,
  so light reads the same in a dark terminal. So does auto when the terminal said nothing (no OSC 11 answer and no
  `COLORFGBG`, as on Windows, where it isn't asked and its terminals set no `COLORFGBG`), so the text stays readable:
  dark on `island`.
- **Truecolor** (`color = "auto"`, the default: `COLORTERM=truecolor` or `24bit`; else `TERM` ending in `-direct` or
  naming a terminal with 24-bit colour, `xterm-kitty`, `xterm-ghostty`, `alacritty`, `wezterm`, `foot`, `contour`; or
  `TERM_PROGRAM` `iTerm.app`, `WezTerm`, `ghostty` or `vscode`; or Windows Terminal's `WT_SESSION`): the tokens' values.
  **Otherwise the nearest of 256** (the 6×6×6 cube and the greys; never the first 16, which are the terminal's own
  theme). `TERM=dumb`: no colour. tmux sets `TERM=tmux-256color` and `COLORTERM=truecolor` in its panes (3.8 does) and
  draws the nearest of 256 itself for a terminal outside it without 24-bit colour. `color = "truecolor"`, `"256"` or
  `"none"` fixes it.
- **`NO_COLOR`** (set and not empty): no colour at all, not even the background, whatever `color` says. The marks keep their shapes (`●` `◆`),
  the selected card is reversed, focus and headings are bold, links underlined.

## Settings (GA-416)

**`config.toml`** holds hersir-tui's settings: `$XDG_CONFIG_HOME/hersir/config.toml` (by default
`~/.config/hersir/config.toml`) on Linux and macOS, `%APPDATA%\Hersir\config.toml` on Windows; `hersir-tui --config
<path>` reads another file. It is yours: hersir-tui only reads it, never writes it, so your comments stay. Without it
every setting is its default. `crates/hersir-tui/src/config.rs` reads it.

`hersir-tui --print-config` prints every setting with its default and a comment, as a file to start from:

```toml
# hersir-tui's settings. On Linux and macOS: $XDG_CONFIG_HOME/hersir/config.toml (by default
# ~/.config/hersir/config.toml); on Windows: %APPDATA%\Hersir\config.toml. hersir-tui --config <path> reads another
# file. Each setting below has its default; keep only the ones you change. hersir-tui never writes this file. A wrong
# value is named in the status bar, and its default is used.

# The colours: auto (light or dark from the terminal's background, and drawn on it), dark or light (on Hersir's own
# background). --theme overrides it.
theme = "auto"
# How many colours: auto (from COLORTERM and TERM), truecolor, 256 or none. NO_COLOR=1 always means none.
color = "auto"
# Clicks and the wheel. Off: the terminal selects text without Shift.
mouse = true
# The terminal's bell, once, when something new needs you while the terminal isn't focused.
bell = false
# The terminal's title: Hersir, with what needs you ("Hersir · 2 need you"); the terminal's own again at the end.
title = true
# Hersir's state for the terminal around it (Herdr, Zellij 0.46 or later, Rex) as OSC 7501: needs you, working or idle.
status = true

[layout]
# The Chief's pane, from 120 columns: left, right or off (hidden until >chief).
chief = "left"
# Its width: auto (a third, at least 40 columns), a number of columns (50) or a share ("40%").
chief_width = "auto"
# The view hersir-tui opens on: board, inbox or chief.
start = "board"

[keys]
# A key from the key list (?) moved to another: "key" = "new key". The new key does what the key did, and the key
# does nothing. For example the command key, also in the Chief's pane:
# ">" = "\\"

[chief]
# The coding CLI the Chief in the terminal runs on, by its name in Settings → Coding CLIs ("Codex"); empty: the
# Chief's own Runs on in Hersir.
runs_on = ""
```

- **`theme`, `color`:** see Colours. `--theme` wins over `theme`; `NO_COLOR` wins over `color`.
- **`mouse = false`:** hersir-tui doesn't take the mouse, so the terminal selects text without Shift; clicks and the
  wheel do nothing in hersir-tui.
- **`layout`:** `chief = "right"` puts the Chief's pane after the board's (on the right from 120 columns, second in the
  panes' names under 120, after the board for Tab); `"off"` hides it until `>chief`, `y` or `z` shows it (its session
  isn't opened until then). `chief_width` is `"auto"` (a third, 40 columns at least), a number of columns (`50`, 1 to
  1000) or a share (`"40%"`, 10 % to 90 %); either way at least 20 columns, and 20 left for the board. `start` is the
  view it opens on: `"board"`, `"inbox"` (the Inbox in the board's pane), or `"chief"` (the Chief's pane with the
  focus). `hersir-tui chief` ignores `layout`.
- **`[keys]`:** see Keys.
- **`[chief] runs_on`:** the coding CLI the Chief in the terminal runs on, by its name as Settings → Coding CLIs lists it
  (`"Codex"`; Hersir also takes its id, or the name in another case), sent as `runsOn` to `chief_terminal_open`. Hersir's
  own Runs on for the Chief doesn't change. Empty (the default): the Chief's own Runs on. While the Chief already runs in
  a terminal on another CLI (started from the window), Hersir refuses with its sentence in the pane, and Enter tries
  again.
- **`mouse`, `bell`, `title`, `status`:** see The terminal around it.
- **A wrong value** says which in the status bar, and its default is used: `config.toml: theme is auto, dark or light, not
  "blue"; auto is used`, `config.toml has no setting foo`, `config.toml: [keys] j for q is taken: j already does
  something else; q stays`. Several are joined with `·`. A file that isn't TOML says on which line, and every setting is
  its default; a `--config` file that isn't there says so. Never a crash; the line goes at the next key, as every
  message.

**`state.toml`** is hersir-tui's own, not a setting: `$XDG_STATE_HOME/hersir/state.toml` (by default
`~/.local/state/hersir/state.toml`) on Linux and macOS, `%LOCALAPPDATA%\Hersir\state.toml` on Windows. It keeps whether
the sidebar was shown (`sidebar = true`), written each time the sidebar shows or hides (`>sidebar`, or the floating one
hiding after a pick), so hersir-tui starts with the sidebar as it was at the last close. Missing, unreadable or broken:
the sidebar starts hidden, without a word. `hersir-tui chief` starts without it.

## The terminal around it (GA-416)

hersir-tui runs in any terminal, and inside tmux, Zellij or Herdr, like any program: no plugin, and it drives none of them.
It tells the terminal around it three things (`crates/hersir-tui/src/outside.rs`), each written when it changes, after a
draw.

- **The status** (`status = true`): the Program Status Protocol, OSC 7501, which Zellij 0.46 and later, Rex and the
  Herdr app read (the research, `docs/research/terminal-app.md` §3.6): `ESC ] 7501 ; state=…:kind=…:app=hersir:msg=…
  ESC \` with `msg` in base64.
  - `state=blocked:kind=question`, `msg` "2 need you", while anything needs you as the status bar counts it (the
    Inbox), or the Chief's CLI says it waits for you (then counted as one more; with nothing else, its own `kind` and "The
    Chief waits for you");
  - `state=working`, `msg` "3 at work" or "The Chief works", while an agent works (`live_runs`) or the Chief's CLI says
    it works;
  - `state=idle` otherwise, and `state=clear` at the exit.

  The Chief's CLI (Claude Code from 2.1.295, Codex from 0.163.0) writes its own OSC 7501 in the pane: the Chief's pane
  answers its question (`OSC 7501 ; ?`) as a terminal that reads it, and keeps what it reports (`Emulator::reported`;
  blocked before working before idle, by record), while its session is open.
- **The title** (`title = true`): `Hersir`, or `Hersir · 1 needs you`, `Hersir · 2 need you` (OSC 2). The terminal's own
  title is pushed on its title stack first (`CSI 22;0t`) and popped at the exit (`CSI 23;0t`), after an empty title, so a
  terminal without the stack shows its default title instead of Hersir's.
- **The bell** (`bell = false` by default): with `bell = true`, BEL once when something new needs you (a card, a chat, the
  Chief's CLI waiting) while the terminal isn't focused. hersir-tui then asks the terminal for focus events (`CSI ?
  1004 h`); a terminal that never reports them counts as not focused, so it rings there. Nothing rings for what needed
  you when hersir-tui started.

**Inside tmux** (`TMUX` set) the status goes through tmux's passthrough (`ESC P tmux; … ESC \`, each `ESC` doubled), which
reaches the terminal around tmux when tmux allows it (`set -g allow-passthrough on`; off by default, then tmux drops it).
The title is tmux's pane title (`#{pane_title}`; the terminal's own title only with tmux's `set-titles on`), and the bell
is tmux's bell (`monitor-bell`, `bell-action`). Focus events reach hersir-tui only with `set -g focus-events on`. tmux has
no title stack, so at the exit the pane's title is empty and tmux shows its default.

**Keys and the multiplexers:** hersir-tui's keys are plain keys, with Ctrl+C and Ctrl+] (see Keys): none is tmux's prefix
(Ctrl+B), Zellij's mode keys (Ctrl+G, P, T, N, H, S, O, Q, and Alt+…) or Herdr's prefix (Ctrl+B). Moving a key onto one of
those with `[keys]` gives it to the multiplexer.

### Checked terminals and multiplexers

On Jefsev's computer (Omarchy, Linux), 8 Dec 2026, with `hersir-tui --demo` (debug build) and a settings file and state
folder of the check's own (`XDG_CONFIG_HOME`, `XDG_STATE_HOME`). Installed there: Ghostty, foot, tmux 3.8 and Herdr 0.9.5;
not installed: Alacritty, kitty, WezTerm, GNOME Terminal, Konsole, Zellij, Rex; Windows Terminal, macOS Terminal and
iTerm2 are other systems.

| Where | Checked | Works | Differences |
|---|---|---|---|
| tmux 3.8 (its own server, `-f /dev/null`, 120×30) | Keys sent with `send-keys` (`w`, `>`, Tab, typing in the Chief's pane, Ctrl+], `q`), what hersir-tui wrote (`pipe-pane`), the pane's title, `>sidebar` then `q` and a new start | Every key; 24-bit colour (tmux sets `COLORTERM=truecolor`); the title `Hersir · 8 need you` as `#{pane_title}`; OSC 7501 wrapped in tmux's passthrough, and `state=clear` at `q`; the title popped; the sidebar shown again at the next start, hidden after it was hidden, hidden with a broken `state.toml`; `config.toml` never written | `send-keys Escape >` arrives as Alt+> (tmux's `escape-time`), as with any program; no title stack, so the pane's title is tmux's default after `q`. Not checked: the mouse (send-keys can't click), and whether the passthrough reaches a terminal around tmux (the server was detached) |
| Herdr 0.9.5 (a named session of its own, inside that tmux) | hersir-tui `--demo` in a Herdr pane; `herdr pane list` | It draws, keys work, the pane's `terminal_title` is `Hersir · 8 need you`, and after `q` the shell's title again | **Herdr 0.9.5 doesn't show OSC 7501**: while hersir-tui writes `state=blocked` (checked twice, the second time with `TMUX` unset), the pane's `agent_status` stays `unknown` and Herdr's agents list stays empty. Herdr learns an agent's state from its screen (rules for known agents) or from `herdr pane report-agent`; the research says the Herdr app reads OSC 7501, so a later Herdr may show it. Its prefix is Ctrl+B: no clash |
| Ghostty, foot | Not run: they open windows on the desktop, so they are for a check by hand | — | 24-bit colour is chosen from their `TERM` (`xterm-ghostty`, `foot`) even without `COLORTERM`. Whether each keeps a title stack (so the title comes back exactly) wasn't checked |
| Zellij 0.46+ | Not installed | — | Its docs say its inbox reads OSC 7501 from every pane, `blocked` as needs you, and passes the pane that most needs you on to a terminal around it that reads OSC 7501 (`host_status`) |

The parts that don't need a terminal (the settings, moved keys, the layout, the status's bytes) can be seen with the screen
example's `--config`, and the program's own escape sequences in a pseudo-terminal (`tests/it/program.rs`).

## Adding a view

1. Write `crates/hersir-tui/src/views/<name>.rs` with `pub const INFO: ViewInfo` (its name, its title, its keys and an
   `open` function that loads what it shows from the `Source`) and a type that implements `View` (`draw`, `key`, and
   `mouse` and `typing` when it needs them). A view that loads its own data also implements `changed`: it loads again
   the reads that `Changed::read` says may have changed, and stays where it is (see Live). Add the tables of a read the
   window has and `live::reads` doesn't yet, from `src/lib/tables.ts`.
2. Add `<name>` to `views![…]` in `views/mod.rs`. That is the only line outside the module.
3. Another view opens it with `Reply::Open(Route::item("<name>", id))`, by name; Esc comes back. A pane that starts with
   it is a line in `PANES` (`app.rs`).
4. Add its keys to the tables above.

## Adding a command

1. Write it as a line in its view's module, in `COMMANDS` (the view's `INFO.commands`): `Command { words, arg, what, run
   }`. Its words are separate (`card add`), so `>card ` lists the card commands. A command of no view goes in `OWN`
   (`commands.rs`).
2. Its argument, when it takes one, is an `Arg`: its name in `?` (`[project]`), the list's title, the items to pick from
   (`fn(&Ctx, &About) -> Vec<Item>`: an item's id is what `run` gets, its key what Tab completes and what typed exactly
   picks it) and its preview from 120 columns (`Preview::Cards`, `Preview::Files`). `commands::CARD` and
   `commands::PROJECT` are there to share.
3. `run` gets the argument (`Call::arg`) and what is in view (`Call::about`: the card, project and team; a view says what
   it shows with `View::about`) and answers a `Reply`: `Open` a view (in the board's pane), `Ask` for its argument when it
   has none, `Act` for a view's own code (the view gets `View::command`, as its key does), `Pick` from a list of its own
   (`>edit`'s files), `Go` to a section, `Pane`, `Sidebar`, `Keys`, `Quit`, `Hand`, `Say`; `Do` one of a card's actions
   (`actions.rs`), `Form` questions (`form.rs`), `Write` a text in your editor, `All` several in order.
4. Add it to the Commands table above, with `>` before it.

## Data

The views ask a `Source` (`source.rs`) for the window's own commands by name and arguments (`list_tasks`, `get_task`,
`get_team`, `get_builds_on`, `list_comments`, `list_runs`, `list_files`, `live_runs`, `run_events`, `list_projects`,
`list_teams`, `you_id`, `list_chat_threads`, `pending_actions`, `chat_messages`, `chat_live`, `card_changes`, for
Memory, Docs, Usage and Settings (GA-415) their own reads and writes, each named in its view's section,
`run_changes`, `card_file_diff`, `list_screenshots`, and to the terminal `open_file` and `screenshot_bytes` with the file's
path: `src/api.ts`) and its writes (`approve_pending_action`, `approve_pending_actions`, `discard_pending_action`,
`send_chat`, `dismiss_chat`, `update_task` with `hold: ""`; for a card's actions `list_users`, `suggest_agent`,
`list_archived_tasks`, `create_task`, `update_task`, `move_task`, `set_task_labels`, `add_builds_on`, `remove_builds_on`,
`add_comment`, `archive_task`, `archive_tasks`, `restore_task`, `start_run`, `stop_run`, `continue_run`), the Chief's
terminal (`chief_terminal_open`, `chief_terminal_thread`, `terminal_close`; `terminal_input`, `terminal_resize` and
`terminal_ack` sent without waiting for an answer, `Source::send`; C1's `attach` and `detach`), through the typed
`Commands`, into gizai-core's model types
(`Task`, `Project`, `Comment`, `Run`, `FileRow`, `BuildsOn`, `WorkflowState`, `TeamSummary`, `ScreenshotSet`) or the
crate's own small ones (`model.rs`: `Team`, `Member`, `LiveRun`, `SeqEvent` with `RunEvent`, gizai-agents' run events
without what the log doesn't show, `ChatThread`, `PendingCall`, `ChatMessage`, `ChatStatus`, `CardChanges`, `FileDiff`,
`FileHere`). A view that wrote answers `Reply::Wrote` with the tables it changed, which load again at once (Hersir's own
events say so too, a moment later). `--demo`'s source answers from
`crates/hersir-tui/demo/`, made by `node crates/hersir-tui/demo/make-demo.mjs` from the window's browser preview
(`src/browser/fixtures.json`) plus a second team, agents at work, a hold, a card in Deploy on you and one with every kind
of Markdown, and each run's log (`run_events`): GFW-1's live run has text, tool calls with results that went well and one
that failed, JSON, a refused call and notes; its earlier run hit its limit after 2,400 events, of which it gives the last
500, as Hersir does. For the Inbox it adds the Chief's chats (a question that waits, the thread "Chief in the terminal"
with two calls that wait for your Approve), a card whose agent asks you to run a command and a card that waits for your
OK. With `--demo` the Inbox's writes change the demo data in memory (nothing runs, and the Chief doesn't reply); other
writes say the demo doesn't do them. For GA-411: a worktree's changes on GFW-1 (added, changed, renamed, binary, not
committed yet), each run's changes, the project's and the client's files, and one picture (`demo/shot.png`) that
`--demo` writes to `hersir-tui-demo` in the temporary folder for every screenshot. For GA-414: every project's page (the
Kade driver app's folder has uncommitted changes), each client's contacts, every agent's page and its runs on the demo's
cards, and this month's spend per agent; their writes say the demo doesn't do them. Without `--demo` the source is the
Hersir on this computer (`hersir.rs`, through `client.rs`); no view knows which it has.

GA-414 adds the reads `get_project`, `check_repo`, `list_docs`, `project_time`, `list_clients`, `get_client`,
`list_contacts`, `list_labels`, `get_agent`, `agent_runs`, `usage_summary`, `list_clis`, `role_template`, `role_tools`
and `project_team_move` (what moving a project would do), and the writes `save_project`, `save_client`, `save_contact`,
`remove_contact`, `add_user`, `save_label`, `update_agent`, `add_agent`, `set_agent_status`, `set_column`,
`add_column_agent`, `remove_column_agent` and `rename_state`, into gizai-core's `Client`, `ClientInput`, `Contact`,
`Person`, `LabelInfo`, `ProjectTime` and `Usage`, and the crate's `RepoCheck`, `DocRow`, `Cli` and `Member` with an
agent's settings. `Data::clients` holds every client, for the search and the project questions.

GA-444 adds, for the first-time setup, the reads `onboarding_pending`, `find_clis`, `github_status`,
`projects_folder_guess`, `scan_projects_folder`, `check_agent_folders`, `team_templates`, `preview_team_template`,
`scan_claude_code_mcp` and `list_mcp_servers`, and the writes `save_clis`, `import_team_template`, `save_client`,
`save_project`, `import_mcp_servers`, `finish_onboarding` and `skip_onboarding`. They go through `Source::start`, whose
answer comes later, so the screen draws meanwhile and what goes wrong shows in the setup, not in the status line.

## Connecting (GA-406)

`hersir-tui` (without `--demo`) uses the Hersir running on this computer through its client API, contract C1
(`docs/remote.md`, "The terminal app on this computer"). The client is `client.rs`, on its own so later cards reuse it
(the Chief's pane attaches to a terminal with it).

- **Where:** the data folder is `gizai_mcp::data_dir()` (`HERSIR_DATA_DIR` overrides it, as for Hersir), the socket
  `gizai_mcp::socket_path` of it, the key in the keychain (service `Hersir`, account `terminal:<data dir key>`, read with
  the keyring crate; a debug build reads `HERSIR_FAKE_KEYCHAIN` instead when it is set, as a debug Hersir writes it). On
  macOS the keychain may ask once whether hersir-tui may read it.
- **Starting Hersir:** when the socket doesn't answer, hersir-tui runs `hersir --background` (the `hersir` in its own
  folder; on macOS `Hersir.app/Contents/MacOS/hersir` beside it or in /Applications or ~/Applications; else the one on
  PATH) with `HERSIR_DATA_DIR` set to the folder it waits for, in a session of its own on Linux and macOS and as a
  detached process on Windows, in the home folder and without the terminal's tmux, Zellij and screen variables, so
  closing the terminal leaves it running. It prints "Starting Hersir…" and waits, at most 30 seconds in all, for the
  socket and then for a hello Hersir accepts, before the screen is hersir-tui's: at its first start Hersir's socket can
  answer before it has made the terminal key (in the keychain first, then in its database), so meanwhile hersir-tui
  reads the key again and says hello again every 0.2 s, rather than saying "Start Hersir once".
- **Never a second Hersir:** while the data folder's lock (`gizai.lock`) is held, a Hersir runs (or is starting):
  hersir-tui prints "Waiting for Hersir…", waits 10 seconds for its socket, then says Hersir doesn't answer and stops.
  Once its socket answers, it waits for its key as for a Hersir it started, within the same 30 seconds. A Hersir that
  was running already gets one hello: no key or a key it refuses stops hersir-tui at once.
- **What stops it** (printed, exit code 1): no keychain (on Linux: no Secret Service such as gnome-keyring or KeePassXC),
  no key yet ("Start Hersir once: it makes the terminal key."), Hersir's refusal of the key, a hersir-tui older than the
  welcome's `min_client` ("Update Hersir: hersir-tui <its version> is older than Hersir <version> serves."), a Hersir
  without the client API ("Hersir <version> has no terminal API yet: update Hersir.", the version from `hersir
  --version` when it says it), and a Hersir that doesn't start within 30 seconds.
- **A debug build** (`cargo run`, `cargo test`) only uses a data folder named by `HERSIR_DATA_DIR`: without it, it says
  so and exits with 2, so a test never reaches your own Hersir or starts `target/debug/hersir` on your data.

### Live

hersir-tui watches `rows-changed`, `runs-changed`, `run-events`, `chat-events`, `chat-changed` and `terminals-changed`
(`live::WATCH`; the Chief's pane sees its session end in the last, and while the Chief shows elsewhere, where it shows:
`attachedTo`) and loads again what the open views show, as the window does for the same event: `rows-changed`
loads each read whose tables it names (`live::reads`, from `src/lib/tables.ts`; `pending_actions` also after the board or
memory changed, as a call's preview reads them; what doesn't show a read's counts leaves out the tables that only feed
them, `live::counts` from its `COUNTS`, as the window's `counts: false`), `runs-changed` the runs at work, `chat-events` with a message the open
chat's messages, `chat-changed` whether the Chief answers there. `run-events` (a live run's new events, at most once per
run every 250 ms) load nothing: the views that show a run take them as they come (`Changed::run_events`). What came
between two draws loads once (`App::refresh`). An attached terminal's output (`terminal-output`) is no event: it goes to
the Chief's pane as it comes and loads nothing; so does `terminal-taken` (another place took the terminal, GA-423). It
never asks Hersir again by itself: no polling. While an agent works the screen is drawn again each second, so how long
a run has run counts on; that asks Hersir nothing. The board keeps its selection on its card while that card is in the
selected column; a card keeps its place.

**A lost connection** (Hersir quit, restarted, updated, or replaced the terminal key): the status bar says
`Reconnecting…`; hersir-tui tries again after 0.25 s, then waiting twice as long each time, at most 5 seconds, with the
key as the keychain has it then. Once back it watches again and loads everything again, on the same view and card. It
never starts Hersir again by itself (you may have quit it on purpose), and `q` still closes it.
