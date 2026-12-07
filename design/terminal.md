# Hersir in the terminal: views, keys and colours

`hersir-tui` (`crates/hersir-tui`) is Hersir in a terminal: the board, a card and, from card 9, the Chief, in any terminal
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
  the counts shorten to `◆ 4` and `● 3`. "Need you" counts as the window's Inbox does (`src/lib/inbox.ts`): the cards
  that need you and the chats that wait for you; "at work" is the runs that work now (`live_runs`).
- **A message** (Hersir's sentence for a call it refused, or why reconnecting doesn't work) takes the counts' place in
  `danger` until the next key, cut to fit beside the connection.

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
- **What a card opens** (GA-411): `c` its Changes, `s` its Screenshots, `f` its Files (each a view over the card, Esc
  comes back), `e` your editor and `!` your shell in its worktree, `p` its pull request in the browser (see Hand-offs).
  `e` and `!` are refused in the status line with "An agent is working on it: you can open it when the run ends." while
  a run of the card works (`live_runs`), "This card has no worktree yet." when no run made one, and "This card's worktree
  was removed." when its folder is gone; `p` says "This card has no pull request yet." without one.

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
- **One run's changes** (`r`, `run_changes`): a list of "All changes" and each run (`Run by Backend Agent · QA passed · 2h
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

## Hand-offs (GA-411)

What hersir-tui leaves to other programs (`handoff.rs`). A view asks with `Reply::Hand`; the program does it
(`main.rs`), so a test never starts one.

- **Your editor** (`e` on a card): `$VISUAL`, else `$EDITOR` (its words split at spaces: `code --wait`), else `nano`
  (`notepad` on Windows), in the card's worktree: its latest run's `worktreePath`. An editor that opens folders (Vim,
  Neovim, Helix, Emacs, VS Code and most) gets `.`; nano, micro and the like start in the folder without a file.
- **Your shell** (`!` on a card): `$SHELL`, else `/bin/sh` (`%COMSPEC%`, else `cmd.exe`, on Windows), in the worktree.
- **The editor and the shell take the terminal:** hersir-tui stops reading keys, gives the terminal back as it was (the
  main screen, no raw mode, no mouse, the cursor), waits for them to exit, then takes it again, clears it, draws
  everything anew and loads everything again (the worktree may have changed). Ctrl+C and Ctrl+\\ are theirs meanwhile:
  hersir-tui ignores them on Linux and macOS until they exit.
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
| `c` | Its changes |
| `s` | Its screenshots |
| `f` | Its files, its project's and its client's |
| `e` | Your editor in its worktree (refused while an agent works on it) |
| `!` | Your shell in its worktree (refused while an agent works on it) |
| `p` | Its pull request in the browser |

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
| `r` | One run's changes, or all of them again |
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
| `warning` | `#dcd839` | `#756a18` | Hit a limit, what a screenshot set left out |
| `diff-add` | `#4cc38a` | `#167347` | An added line's number and `+`, `+` counts, `A` |
| `diff-del` | `#f2706b` | `#b42d29` | A removed line's number and `−`, `−` counts, `D` |
| `diff-add-soft` | `#1d2b27` | `#eaf8ef` | Behind an added line (the token's rgba over `island`) |
| `diff-del-soft` | `#2e2324` | `#fdefef` | Behind a removed line |
| `diff-fold` | `#202228` | `#f1f3f8` | Folded unchanged lines, with `text-2` |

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
`you_id`, `card_changes`, `run_changes`, `card_file_diff`, `list_screenshots`, and to the terminal `open_file` and
`screenshot_bytes` with the file's path: `src/api.ts`), through the typed `Commands`, into gizai-core's model types (`Task`, `Project`, `Comment`, `Run`,
`FileRow`, `BuildsOn`, `WorkflowState`, `TeamSummary`, `ScreenshotSet`) or the crate's own small ones (`model.rs`: `Team`,
`Member`, `LiveRun`, `CardChanges`, `FileDiff`, `FileHere`). `--demo`'s source answers from `crates/hersir-tui/demo/`, made by `node crates/hersir-tui/demo/make-demo.mjs`
from the window's browser preview (`src/browser/fixtures.json`) plus a second team, agents at work, a hold, a card in
Deploy on you and one with every kind of Markdown; for GA-411 a worktree's changes on GFW-1 (added, changed, renamed,
binary, not committed yet), each run's changes, the project's and the client's files, and one picture (`demo/shot.png`)
that `--demo` writes to `hersir-tui-demo` in the temporary folder for every screenshot. Without `--demo` the source is the Hersir on this computer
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

hersir-tui watches `rows-changed` and `runs-changed` (`live::WATCH`; the cards that show runs, the Inbox and the Chief add
theirs) and loads again what the open views show, as the window does for the same event: `rows-changed` loads each read
whose tables it names (`live::reads`, from `src/lib/tables.ts`), `runs-changed` the runs at work. What came between two
draws loads once (`App::refresh`). It never asks Hersir again by itself: no polling. The board keeps its selection on its
card while that card is in the selected column; a card keeps its place.

**A lost connection** (Hersir quit, restarted, updated, or replaced the terminal key): the status bar says
`Reconnecting…`; hersir-tui tries again after 0.25 s, then waiting twice as long each time, at most 5 seconds, with the
key as the keychain has it then. Once back it watches again and loads everything again, on the same view and card. It
never starts Hersir again by itself (you may have quit it on purpose), and `q` still closes it.
