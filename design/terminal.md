# Hersir in the terminal: views, keys and colours

`hersir-tui` (`crates/hersir-tui`) is Hersir in a terminal: the board, a card, the Inbox and, from card 9, the Chief, in any terminal
and inside tmux, Zellij or Herdr. It is a client of the Hersir running on the same computer, live, and starts that
Hersir in the background when it doesn't run (see Connecting); `hersir-tui --demo` shows its views with sample data and
needs no Hersir. Card 14 makes `hersir` start it. The research is `docs/research/terminal-app.md` (GA-403); this file is
what was built, and the later cards extend it. The window's design rules (`design/README.md`) hold here too.

To see a view at a size without a terminal: `cargo run -p hersir-tui --example screen -- 120x40 l j Enter` prints the
screen after those keys as text. The screens below were made that way, without colour. With `--hersir` it shows a
running Hersir instead (never starting one; a debug build needs `HERSIR_DATA_DIR`), and `--after <ms>` prints the screen
again after waiting that long for Hersir's events.

## Layout

- **From 120 columns:** the Chief's pane on the left (a third of the width, 40 columns at least), a `│` in `line-2`, then
  the board or a card. The status bar is the bottom line.
- **Under 120 columns:** one pane at a time. The top line lists the panes (`Chief  Board`), the shown one in the focus
  colour; Tab shows the next. Usable at 80 and at 60 columns.
- **Under 20 columns or 3 lines:** "Make the terminal larger".
- **A resize** redraws at the new size at once.
- **The status bar:** on the left `◆ 4 need you` (gold; `Nothing needs you` in `text-3` at 0) and `● 3 at work` (teal; `No
  agent at work` at 0); on the right the connection (`Hersir on <computer>` in `text-2`, `Reconnecting…` in `danger`
  while the connection is lost, `Demo data` with `--demo`) and `? keys`. When it doesn't fit, `? keys` goes first, then
  the counts shorten to `◆ 4` and `● 3`. "Need you" counts as the window's Inbox does (`src/lib/inbox.ts`, ported in
  `inbox.rs`): the cards that need you and the chats that wait for you, as many as the Inbox (`i`) lists; "at work" is the
  runs that work now (`live_runs`).
- **A message** (Hersir's sentence for a call it refused, or why reconnecting doesn't work) takes the counts' place in
  `danger` until the next key, cut to fit beside the connection.
- **`i` opens the Inbox** from every view, in the board's pane (focused); an Inbox open there already comes to the top.

At 160 columns:

```text
 Chief                                               │ My team · All projects                                                                      ← 1–4 of 7 →
                                                     │ Backlog 3                 To do 5                   In progress 3             Testing 1
                                                     │ ───────────────────────── ───────────────────────── ───────────────────────── ──────────────────────────
                                                     │   KADE-4 Driver app: off…   GFW-3 Postcode and hou…   KADE-1 Export invoices… ● KADE-2 Rate limit the p…
                                                     │     Low                       Medium                    High                      Medium
                                                     │ ◆ KADE-5 Driver app: sig… ◆ GFW-5 Wishlist: save a… ● GFW-1 Mollie webhook: …
                The Chief opens here.                │     On hold · Frontend A…     On hold · Medium · F…     Urgent · Backend Age…
                                                     │   GFW-9 Size guide per f… ◆ GFW-6 Checkout: show t… ● KADE-6 Invoice PDF: cl…
                                                     │     Low                       On hold · High · Fro…     Medium · Frontend Ag…
                                                     │                             GFW-7 Stock sync with …
                                                     │                               Medium · Waits for G…
                                                     │                             KADE-8 Urgent: trackin…
                                                     │                               Urgent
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

Until card 9: the pane's name and "The Chief opens here." in `text-3`, centred. Card 9 puts the Chief's Claude Code or Codex
session here.

### Board (`views/board.rs`)

- **The header:** the team, `·`, the project shown (`All projects`), and `· /words` while a search is on. On the right,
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
  projects) float over the board: a list on `float` with a `line-2` border; ↑ ↓ and Enter pick, Esc closes, a click picks.
- **Search** (`/`): the header shows `/` and what you type, with the cursor; the board narrows to the cards whose title (or
  id) holds it, as you type. Enter keeps it, Esc clears it. Esc on the board clears the search, then the project.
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
- **Runs** (as Hersir lists them, newest first): agent, outcome in the window's words and colours (`src/lib/runs.ts`:
  Running in teal, Needs your decision and QA failed in gold, Failed in `danger`, Hit a limit in `warning`, the others in
  `success`), minutes, tokens in and out. Under 76 columns each run takes two lines.
- **Files:** name and size.
- **Find** (`/`): the bottom line shows `/` and what you type; Enter goes to the first line that holds it from where you
  are, `n` to the next (from the top again after the last), Esc stops. The line found has the `selected` fill.
- Esc goes back to the board, on the same card.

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
          The Chief opens here.         │       − It comes once a day.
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

## Keys

One table for every view. A later card adds its view's keys here and in its view's `INFO.keys`; `?` lists the keys of
every view, then the focused view's own, then the mouse, from those lists.

**Only plain keys, and Ctrl+C.** No Ctrl or Alt chord: a multiplexer takes those before hersir-tui sees them (tmux's prefix
`Ctrl+B`; Zellij's modes `Ctrl+G`, `Ctrl+P`, `Ctrl+T`, `Ctrl+N`, `Ctrl+H`, `Ctrl+S`, `Ctrl+O`, `Ctrl+Q` and its `Alt+`
keys; Herdr's prefix keys), and plain letters always reach it. While a search or find takes text, every character is text (q
and ? too), Backspace removes one, Enter and Esc end it, and other keys do nothing.

### Every view

| Keys | Does |
|---|---|
| `↑` `↓` `←` `→`, `h` `j` `k` `l` | Move |
| `Enter` | Open |
| `Esc` | Back (to the view under this one; on the board: clear the search, then the project) |
| `Tab`, `Shift+Tab` | The next pane, the previous one (under 120 columns: show it) |
| `/` | Search (the board: titles; a card: its text) |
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
| `/` | Search the titles; `Enter` keeps the search, `Esc` clears it |
| `t` | Switch team (when there are more) |
| `p` | Show one project's cards |
| `Esc` | Clear the search, then the project |

### Card

| Keys | Does |
|---|---|
| `↑` `↓` `k` `j` | Scroll a line |
| `PgUp` `PgDn`, `Space` | Scroll a page |
| `g` `G`, `Home` `End` | Top, bottom |
| `/` | Find in this card; `Enter` goes to it |
| `n` | The next one found |
| `Esc` | Back to the board, on this card |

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

### Mouse

| | Does |
|---|---|
| Click | Focuses the pane and selects: a card, a column, a pane's name (under 120 columns), an item in a picker, an item in the Inbox. A click on the selected card (or Inbox item) opens it. A click on the header's `←` or `→` scrolls the columns. A click closes the keys; a click outside a picker closes it. |
| Wheel | Scrolls what is under the pointer: a board column, a card, the Inbox, a chat, a picker, the keys. With Shift (or a sideways wheel) the board's columns. |

Selecting text stays the terminal's: Shift+drag in most terminals.

## Colours

Hersir's own tokens (`design/tokens.json`), in `crates/hersir-tui/src/theme.rs`:

| Token | Dark | Light | Draws |
|---|---|---|---|
| `island` (`bg`) | `#181a1c` | `#ffffff` | The screen |
| `text` | `#ededf0` | `#14161b` | Titles, values, Markdown |
| `text-2` | `#a5a8b1` | `#4b4f59` | Ids, who has a card, the project |
| `text-3` | `#8a8e98` | `#636772` | Property names, counts, `No cards`, times, `? keys` |
| `line-2` | `#3f434a` | `#d0d3da` | The columns' rules, the line between panes, the border of what floats |
| `selected` | `#2e3138` | `#e6e9f0` | The selected card, the line found, the picked item |
| `float` | `#22242a` | `#ffffff` | The keys and the pickers |
| `side` | `#141519` | `#f3f4f7` | Code blocks |
| `raised` | `#1f2125` | `#f0f2f5` (`hover`) | `code` in text (light: `raised` is white like the screen, so `hover`) |
| `focus` | `#8aabff` | `#2f5bdb` | **Focus**, bold: the focused pane's view name, the selected column's name, the shown pane's name |
| `accent` | `#6f97ff` | `#2f5bdb` | Links, underlined |
| `live` | `#2fd3c6` | `#0b7d73` | **An agent works on it now**: `●`, `● 3 at work`, `Running`, `works on it` |
| `needs` | `#f2a53a` | `#9a5800` | **Needs you**: `◆`, `◆ 4 need you`, `On hold`, the hold, Needs your decision, QA failed |
| `danger` | `#f2706b` | `#c93530` | `Urgent` (`pr-urgent`), Failed, what couldn't load |
| `success` | `#4cc38a` | `#1a7f4e` | A run that ended well, `☑` |
| `warning` | `#dcd839` | `#756a18` | Hit a limit |

- **Teal only for an agent at work, gold only for needs you, blue for focus and links.** Every other state is a word, not a
  colour.
- **Dark** by default; `--theme light` for light. Both paint their own `island` background, so light reads the same in a
  dark terminal.
- **Truecolor** (`COLORTERM=truecolor` or `24bit`): the tokens' values. **Otherwise the nearest of 256** (the 6×6×6 cube and
  the greys; never the first 16, which are the terminal's own theme).
- **`NO_COLOR`** (set and not empty): no colour at all, not even the background. The marks keep their shapes (`●` `◆`),
  the selected card is reversed, focus and headings are bold, links underlined.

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

## Data

The views ask a `Source` (`source.rs`) for the window's own commands by name and arguments (`list_tasks`, `get_task`,
`get_team`, `get_builds_on`, `list_comments`, `list_runs`, `list_files`, `live_runs`, `list_projects`, `list_teams`,
`you_id`, `list_chat_threads`, `pending_actions`, `chat_messages`, `chat_live`: `src/api.ts`) and its writes
(`approve_pending_action`, `approve_pending_actions`, `discard_pending_action`, `send_chat`, `dismiss_chat`, `update_task`
with `hold: ""`), through the typed `Commands`, into gizai-core's model types (`Task`, `Project`, `Comment`, `Run`,
`FileRow`, `BuildsOn`, `WorkflowState`, `TeamSummary`) or the crate's own small ones (`model.rs`: `Team`, `Member`,
`LiveRun`, `ChatThread`, `PendingCall`, `ChatMessage`, `ChatStatus`). A view that wrote answers `Reply::Wrote` with the
tables it changed, which load again at once (Hersir's own events say so too, a moment later). `--demo`'s source answers from `crates/hersir-tui/demo/`, made by `node crates/hersir-tui/demo/make-demo.mjs`
from the window's browser preview (`src/browser/fixtures.json`) plus a second team, agents at work, a hold, a card in
Deploy on you and one with every kind of Markdown; and for the Inbox the Chief's chats (a question that waits, the thread
"Chief in the terminal" with two calls that wait for your Approve), a card whose agent asks you to run a command and a card
that waits for your OK. With `--demo` the Inbox's writes change the demo data in memory (nothing runs, and the Chief
doesn't reply); other writes say the demo doesn't do them. Without `--demo` the source is the Hersir on this computer
(`hersir.rs`, through `client.rs`); no view knows which it has.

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

hersir-tui watches `rows-changed`, `runs-changed`, `chat-events` and `chat-changed` (`live::WATCH`; the cards that show
runs and the Chief add theirs) and loads again what the open views show, as the window does for the same event:
`rows-changed` loads each read whose tables it names (`live::reads`, from `src/lib/tables.ts`; `pending_actions` also
after the board or memory changed, as a call's preview reads them), `runs-changed` the runs at work, `chat-events` with a
message the open chat's messages, `chat-changed` whether the Chief answers there. What came between two
draws loads once (`App::refresh`). It never asks Hersir again by itself: no polling. The board keeps its selection on its
card while that card is in the selected column; a card keeps its place.

**A lost connection** (Hersir quit, restarted, updated, or replaced the terminal key): the status bar says
`Reconnecting…`; hersir-tui tries again after 0.25 s, then waiting twice as long each time, at most 5 seconds, with the
key as the keychain has it then. Once back it watches again and loads everything again, on the same view and card. It
never starts Hersir again by itself (you may have quit it on purpose), and `q` still closes it.
