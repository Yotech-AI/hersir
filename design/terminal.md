# Hersir in the terminal: views, keys and colours

`hersir-tui` (`crates/hersir-tui`) is Hersir in a terminal: the board, a card and, from card 9, the Chief, in any terminal
and inside tmux, Zellij or Herdr. It is a client of the Hersir running on the same computer (card 3); until then
`hersir-tui --demo` shows its views with sample data. Card 14 makes `hersir` start it. The research is
`docs/research/terminal-app.md` (GA-403); this file is what was built, and the later cards extend it. The window's design
rules (`design/README.md`) hold here too.

To see a view at a size without a terminal: `cargo run -p hersir-tui --example screen -- 120x40 l j Enter` prints the
screen after those keys as text. The screens below were made that way, without colour.

## Layout

- **From 120 columns:** the Chief's pane on the left (a third of the width, 40 columns at least), a `│` in `line-2`, then
  the board or a card. The status bar is the bottom line.
- **Under 120 columns:** one pane at a time. The top line lists the panes (`Chief  Board`), the shown one in the focus
  colour; Tab shows the next. Usable at 80 and at 60 columns.
- **Under 20 columns or 3 lines:** "Make the terminal larger".
- **A resize** redraws at the new size at once.
- **The status bar:** on the left `◆ 4 need you` (gold; `Nothing needs you` in `text-3` at 0) and `● 3 at work` (teal; `No
  agent at work` at 0); on the right the connection (`Demo data`; card 3: Hersir's) and `? keys`. When it doesn't fit,
  `? keys` goes first, then the counts shorten to `◆ 4` and `● 3`.

At 160 columns:

```text
 Chief                                               │ My team · All projects                                                                      ← 1–4 of 7 →
                                                     │ Backlog 3                 To do 5                   In progress 3             Testing 1
                                                     │ ───────────────────────── ───────────────────────── ───────────────────────── ──────────────────────────
                                                     │   KADE-4 Driver app: off…   GFW-3 Postcode and hou…   KADE-1 Export invoices… ● KADE-2 Rate limit the p…
                                                     │     Low                       Medium                    High                      Medium
                                                     │   KADE-5 Driver app: sig… ◆ GFW-5 Wishlist: save a… ● GFW-1 Mollie webhook: …
                                                     │   GFW-9 Size guide per f…     On hold · Medium · F…     Urgent · Backend Age…
                                                     │     Low                     GFW-6 Checkout: show t… ● KADE-6 Invoice PDF: cl…
                The Chief opens here.                │                               High · Frontend Agent     Medium · Frontend Ag…
                                                     │                             GFW-7 Stock sync with …
                                                     │                               Medium · Waits for G…
                                                     │                             KADE-8 Urgent: trackin…
                                                     │                               Urgent
 ◆ 4 need you   ● 3 at work                                                                                                                  Demo data   ? keys
```

At 60 columns:

```text
 Chief  Board
 My team · All projects                        ← 1–2 of 7 →
 Backlog 3                    To do 5
 ──────────────────────────── ─────────────────────────────
   KADE-4 Driver app: offlin…   GFW-3 Postcode and house n…
     Low                          Medium
   KADE-5 Driver app: sign-o… ◆ GFW-5 Wishlist: save a bik…
   GFW-9 Size guide per fram…     On hold · Medium · Front…
     Low                        GFW-6 Checkout: show the d…
                                  High · Frontend Agent
                                GFW-7 Stock sync with the …
                                  Medium · Waits for GFW-1
 ◆ 4 need you   ● 3 at work              Demo data   ? keys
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

### Mouse

| | Does |
|---|---|
| Click | Focuses the pane and selects: a card, a column, a pane's name (under 120 columns), an item in a picker. A click on the selected card opens it. A click on the header's `←` or `→` scrolls the columns. A click closes the keys; a click outside a picker closes it. |
| Wheel | Scrolls what is under the pointer: a board column, a card, a picker, the keys. With Shift (or a sideways wheel) the board's columns. |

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
   `mouse` and `typing` when it needs them).
2. Add `<name>` to `views![…]` in `views/mod.rs`. That is the only line outside the module.
3. Another view opens it with `Reply::Open(Route::item("<name>", id))`, by name; Esc comes back. A pane that starts with
   it is a line in `PANES` (`app.rs`).
4. Add its keys to the tables above.

## Data

The views ask a `Source` (`source.rs`) for the window's own commands by name and arguments (`list_tasks`, `get_task`,
`get_team`, `get_builds_on`, `list_comments`, `list_runs`, `list_files`, `live_runs`, `list_projects`, `list_teams`,
`you_id`: `src/api.ts`), through the typed `Commands`, into gizai-core's model types (`Task`, `Project`, `Comment`, `Run`,
`FileRow`, `BuildsOn`, `WorkflowState`, `TeamSummary`) or the crate's own small ones (`model.rs`: `Team`, `Member`,
`LiveRun`). `--demo`'s source answers from `crates/hersir-tui/demo/`, made by `node crates/hersir-tui/demo/make-demo.mjs`
from the window's browser preview (`src/browser/fixtures.json`) plus a second team, agents at work, a hold, a card in
Deploy on you and one with every kind of Markdown. Card 3 adds the source over Hersir's socket; no view knows which it
has.
