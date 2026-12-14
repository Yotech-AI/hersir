Hersir is a desktop app for agentic software development: clients, projects, tasks and a team of
local AI coding agents, used all day by one developer. The interface is an operational console:
dense, dark, calm, and honest about what agents are doing. Paperclip and Linear are the reference;
Hersir keeps their scanning density and adds its own meaning for colour.

## Content fundamentals

- **Plain words from the user's side.** A task, a project, a run, an agent. Never "issue",
  "ticket", "job" or "worker". Columns are Backlog, To do, In progress, Testing, Review, Done.
- **Sentence case everywhere**, including buttons and headings: "New task", "Add agent",
  "Latest run". Capitals only for list group heads and sidebar section labels (`t-group`,
  `t-nav-label`), which are set uppercase in CSS, never typed in capitals.
- **Buttons say what happens:** "Create project", "Save changes", "Run", "Stop", "Add files".
  The result echoes the verb: "Saved", "Stopped".
- **Errors say what went wrong and how to fix it**, without apology:
  "Link a git repository to Kade portal first (project page → Edit)."
  "Claude Code not found: set its path in Settings."
- **Empty states invite one action:** "No agents yet. Add one per job: a Frontend, a Backend and a
  QA agent is a good start."
- **Machine values are monospace** (`t-id`, `t-code`): task IDs (`KADE-41`), run IDs, branches
  (`gizai/kade-41-export-invoices`), paths, costs in tables.
- English UI; Dutch business data (KvK, BTW, IBAN) keeps its Dutch field names.
- No emoji in the interface.

## Visual foundations

**Dark first.** The `dark` theme is the default; `light` swaps the same token names (Settings →
Appearance, or the t key).

**Islands on a background** (`design/islands/README.md` has the sizes, the states and the contrast). The window is a
background with islands on it, and what floats goes over both:

- **The background** is a gradient straight down, `canvas-from` to `canvas-to`, with `canvas-glow` falling from the top
  left (full for 45% of the way, gone at 60% of the width and 75% of the height): one cool blue, low in chroma, the
  window's own light, never `accent`, `live` or `needs`. In dark it is a clear step lighter than the islands; in
  light a soft grey a step below the white islands. It is opaque for now; the glass (`glass-*`, the gradient partly
  transparent over the desktop the system blurs) comes later.
- **The islands**: the sidebar and each page, in `island` (`#1a1b1e` in dark, `#fcfcfd` in light, Figma's hersir-slim since HT-37), with `island-radius` (10)
  corners, `island-gap` (6) from the window's edges and from each other. **No border and no shadow**: the step in fill
  from the background alone sets an island apart, and the gaps split the window where 1px borders did. An island shows
  no sign of the focus; what has the focus shows it.
- **On the background**: each page's top bar (`size-topbar`, 44, no fill, no border) over its island. Faint text and
  icons there are `text-2` (`text-3` falls under 3:1 on the glass); buttons have no fill until hovered
  (`canvas-hover`, translucent), a secondary button keeping its `line-2` border; a chip with coloured text (the
  Chief's) sits on `island`.
- **On an island**, what sits on it steps up from it: `bg` is the island (code, terminals and the chat sit right on
  it); `raised` for cards, panels, the text box and the controls (inputs, selects, checkboxes, `kbd`, segmented
  controls); `hover` and `selected` fills; `side` for a recess (the board's rails, code blocks). Lines inside an
  island stay: `line` for hairlines and card borders, `line-2` for controls. Scrollbars have no track: a
  `size-scroll` (6px) pill in `scroll-thumb`, `scroll-thumb-hover` under the pointer, 2px from the edge.
- **What floats** (menus, popovers, the palette, tooltips, drawers, toasts, a dragged card, the chip's hover card) is
  `float`: a step lighter than the islands in dark, white in light, solid, with a 1px `line-2` border and
  `shadow-pop` (`shadow-drawer` for a drawer, `shadow-drag` for a dragged card). `overlay` is its old name. Shadows
  only on what floats.

**Colour carries meaning, never decoration.**
- `accent` (blue) is the one interactive colour: primary buttons, links, focus, selection.
- `live` (teal) means only "an agent is working on this right now": the pulse dot, the Live badge,
  the working strip on a card, the border of a live run card. Never use teal for anything else.
- `needs` (gold, Hersir's amber) means "a person is needed": Review, holds, the Inbox count. Every other status
  colour keeps at least 35° of hue (OKLCH) and a ΔE2000 of 15 from it, in both themes: In progress (`st-progress`) and
  `warning` are a yellow for that (GA-230).
- The terminal's own colours (`term-*`) are what programs print, not Hersir's states: `term-cyan` is a sky blue and
  `term-magenta` a violet, at least 35° of hue (OKLCH) from `live` and `needs`, so a program's cyan never reads as an
  agent at work, nor its magenta as "needs you".
- The background's gradient (`canvas-*`) is the window's own light, not a state: one cool blue, low in chroma, as the
  mountains along the bottom were (`band-*`, GA-139; gone from the onboarding too since GA-295).
- `success`, `warning`, `danger` are run and form outcomes. Each badge pairs its colour with a word.
- Status is shown by glyph shape *and* hue (see StatusIcon), so it reads without colour:
  Backlog dashed circle `st-backlog`, To do open circle `st-todo`, In progress half circle
  `st-progress`, Testing three-quarter circle `st-testing`, Review circle with a dot `st-review`,
  Done filled check `st-done`, On hold circle with a minus `st-blocked`, Cancelled struck circle
  `st-cancelled`. Task status and run state are separate signals: a card can be In progress with no
  live run.
- Priority is grey bars; only Urgent is coloured (`pr-urgent`).
- Labels and projects pick from the decorative `c-*` colours, always shown as a dot next to the
  name.

**Code and diffs.** Code (the Changes view, the Editor, code in Markdown) has colours of its own: `syn-*` for syntax and
`diff-*` for changes. They appear only inside code: never on buttons, badges, status, labels or charts.

- **Changes are green and red of their own.** An added line has `diff-add-soft` behind it and a removed line
  `diff-del-soft`; the characters that changed get `diff-add-strong` or `diff-del-strong` on top. The + and − marks, a
  changed line's number, the A and D letters and the counts (`+964 −112`, in mono) are `diff-add` and `diff-del`. A fold
  bar is `diff-fold` with `text-2`. They're near `success` and `danger` but separate: those mean run and form outcomes,
  so neither stands in for the other.
- **Git's marks** on a file in the Editor's tree, tabs and status bar: A and U are `git-added` (`diff-add`), D and C
  `git-deleted` (`diff-del`), M and R gold `git-modified`, which is also the dot on a folder with changes inside.
- **Syntax uses four hues and the greys.** Violet `syn-keyword` (and `syn-meta`), blue `syn-function` (and `syn-tag`),
  gold `syn-type` (and `syn-attribute`), orange `syn-string` (and `syn-number`). Names stay `text`, operators and
  punctuation `text-2`, comments `syn-comment`. `syn-invalid` is `danger` with a wavy underline.
- **No teal in code**: it means an agent at work. **No green or red in syntax**: they mean added and removed. The
  gold of `syn-type` and `git-modified` and the orange of `syn-string` are near `needs` since it became Hersir's gold
  (GA-230); they stay, because code colours appear only inside code and never on a state.
- **Contrast:** every syntax and diff text colour is at least 4.5:1 on `bg` and `raised` in both themes, and on changed
  lines; on a changed word every one but comments (3.4:1 in dark) and `syn-invalid`. Check a new value against all four
  before it goes in.
- **Never colour alone:** changed lines keep their + or −, removed lines their old number, status letters their word
  (tooltip and screen readers), and "Not committed" is written in the file's header.
- **Type:** code is `t-code` in `--font-mono`, which Settings → Appearance changes as everywhere. No italic or bold for
  syntax: the bundled fonts have no italic, and colour already does the work. In text, write arrows with Lucide's
  `arrow-right`: → isn't in Atkinson Hyperlegible's files (↑ and ↓ are).
- **In the code:** `src/lib/codeTheme.ts` maps Lezer's highlighting tags to these tokens (the table in
  `code-editor/README.md`) and gives CodeMirror the mono font; `src/lib/codeLanguages.ts` picks a file's language by
  its name, and `src/lib/blade.ts` is Blade's.

**Type.** One family, Atkinson Hyperlegible Next (`--font-sans`), chosen for long days of reading
code-adjacent text; Atkinson Hyperlegible Mono (`--font-mono`) for machine values. Use the styles,
not ad-hoc sizes: `t-body` (13.5px) for UI, `t-row` (14px, 500) for task titles in lists,
`t-prose` (15px/24px) for rendered Markdown, `t-small` for meta, `t-caption` for hints,
`t-group` for group heads, `t-entity-title` for agent/project/client names, `t-task-title` on the
task page, `t-drawer-title` in drawers.

Settings → Appearance lets the user pick another font for the whole app, each setting both
families: JetBrains Mono, Inter (code in JetBrains Mono), Geist (code in Geist Mono) or Hack. All
ship with the app. It also has three text sizes, in px of each part's main text: Chat (15 by
default), Interface (13.5, `fs`) and Tasks and docs (15, `t-prose`). Reading text grows by the whole
step, headings by about half, and small things (IDs, label pills, times, badges, keyboard hints,
group labels, avatars, icons) stay the same or grow at most 1px. Rows, the sidebar, board columns
and the chat column grow with the text. So: size text with the `fs*` tokens, and give a size that
should never grow its own px value (see TextSizes).

**Spacing and shape.** A 4px grid: `space-1` … `space-8`. List pages use a `space-5` (20px)
gutter; detail pages `space-6`–`space-8`. Rows are `size-row` (40px). Radii by role: `radius-s` for
chips and small controls, `radius` for buttons, inputs, rows and nav items, `radius-l` for cards
and panels, `radius-pill` for badges. Never round everything the same.

**Layout.** Three zones: the sidebar island (`size-side`), the main column, and on detail pages a
properties panel (`size-props`) that can be closed. There is no org rail: Hersir has one
organisation. The main column is the page's top bar (`size-topbar`, on the background) with breadcrumbs and page
actions, over the page's island; a page with several panes keeps them in that one island for now, except the Editor
(below). List pages have their
view toolbar as their island's header (44 high, padding `0 8`, no line under it; New task on the left; view switch,
Filters, Sort, Group on the right). A card's page is two islands (`design/islands-pages/README.md`): the card, with
Card, Changes and Screenshots as island tabs in its header, and Properties beside it as an island of its own with a
header. Pages with parts (Usage, Settings) show them as tabs, the open one in the address. The
Editor is islands of its own, `island-gap` apart: the file tree (`size-tree`, rows `size-tree-row`); the code, with
the open files as island tabs (`size-island-tab`, the open one a pill) in its header (`size-island-head`) and the
status bar (`size-statusbar`) at its bottom; and the terminal panel. The tree's rows and the status bar grow with the
text like the sidebar and rows. The Terminal page's tabs are `size-term-tab`; the Editor's terminal panel starts at
`size-term-panel` of the code column, within `size-term-panel-min` and `size-term-code-min`, and the `size-handle`
gap above it is its drag handle.

**The Chief chat as cockpit** (`design/chief-cockpit/README.md` has the frames in Figma and the screens in words) comes
next, from the plan "Hersir, trimmed" (HT-1 to HT-34): one chat with the Chief as the place where you see what runs and
answer what waits, with a status bar at the top, the sidebar closed until you open it, a side panel for the projects,
the board and a card, and blocks with buttons in the chat. Its cards build it part by part; the layout above is today's.

**Drawers, not dialogs.** Every create and edit form (new task, new project, edit client, add
agent, agent settings, new doc) slides in from the right in a Drawer at least `size-drawer`
(1024px) wide, over a `scrim`. The drawer is an island of its own floating over the work islands: `island-gap` in from
the window's top, right and bottom edges, `island-radius` on every corner, `float` with a `line-2` border all round and
`shadow-drawer`; the islands under it don't move. Forms inside use sections: a 220px intro column (heading + one
sentence) and a two-column field grid. The footer is sticky with the primary action on the right.
Centered dialogs are only for confirmations of one sentence.

**Markdown is edited with a toolbar.** Every Markdown field (description, acceptance criteria,
comments, docs, agent instructions, project goal) uses the MarkdownEditor: a toolbar (heading,
bold, italic, quote, code, link | numbered list, bullet list, checklist | rule, table) above a
live-preview surface. Ctrl+Enter saves, Escape cancels.

**Motion.** Only the live pulse moves on its own. Drawers slide 200ms, the scrim fades 160ms.
Everything respects `prefers-reduced-motion`.

**States.** Hover = `hover` fill. Current = `selected` fill. Focus = a 2px `focus` ring, offset
1px, at least 3:1 on every surface. Disabled = 45% opacity, no pointer.

## Iconography

Lucide icons (ISC licence), drawn at 16px with a 1.75 stroke in `currentColor`; 14px inside small
buttons, 20px in empty states. The Icons asset group holds the set Hersir uses. Status glyphs are
Hersir's own (StatusIcon), drawn on a 16px grid. Map concepts consistently:

| Concept | Icon |
|---|---|
| New task | `square-pen` |
| Chat | `messages-square`; send `arrow-up`; notes `info` |
| Inbox | `inbox` |
| Tasks | `list-todo` |
| Clients | `building-2` |
| Projects | `folder-kanban` |
| Team | `network` |
| Users | `users` |
| Settings | `settings` |
| Search | `search` |
| List / board view | `list` / `columns-3` |
| Filters, sort, group | `list-filter`, `arrow-up-down`, `layers` |
| Run / pause / stop | `play`, `pause`, `square` |
| Attachments, docs | `paperclip`, `file-text` |
| Screenshots, compare | `images`, `columns-2` |
| Branch, commit, terminal | `git-branch`, `git-commit-horizontal`, `terminal` |
| Agent roles | lead `crown`, frontend `monitor`, backend `server`, design `palette`, QA `flask-conical`, DevOps `container`, other `bot` |

No emoji, no illustrations. The logo is the longboat H (`design/brand/`): inside the window it shows in one colour (`text-2`).
