# The board decides who works

Each column on your board holds the agents that work its cards, so a card moves from builder to tester to you by itself.

## Clients, projects and cards

- **Clients** with contacts, and **projects** with docs and files.
- **Cards** with labels, priorities and acceptance criteria, on a board or in a list (Ctrl+B switches). What needs you waits for you in the chat ([What waits for you](chief.md#what-waits-for-you)).
- **A dot after a card's id**, on the board and in the list: green while an agent works on the card, orange while it is on hold and waits for you. Its tooltip says who works, or why it is on hold. A card whose question is with its Coordinator or the Chief gets no orange dot: its badge says so.
- **The board fills its width:** the open columns share it, each at least 192 px wide, so the last one ends at the right edge. When they don't fit, the board scrolls sideways. A folded column stays narrow.
- **A project's tasks:** Open tasks on a project shows only its cards, with the project's name in the project select at the top; All projects there shows every project's again. Tasks in the sidebar always shows every project's. Back returns to a project's tasks. The Tasks page keeps your view, sort, group, people and labels on this computer, but not the project.
- **New cards** come from the Chief: there is no form for one. Ask the Chief for a card, on a project's tasks or its page, opens the chat with the project named in the text box.
- **A card's title** is one line of at most 200 characters, as it is the agent's task line: a longer title, or one with a line break, is refused with why, from the card and the Chief alike.
- **Labels** are tags for people, such as Must have and Could have: create, rename, recolour and remove them on the Team page.
- **Archive** a card in Done: it leaves the board and every list, and keeps its ID, comments, runs and branch. The bin on the Tasks page lists archived cards, and Restore puts one back in Done. To archive many at once, use Archive all in Done's head, or tick cards and press Archive ([Many cards at once](#many-cards-at-once)).

## The columns

A card moves through Backlog → To do → In progress → Testing → Review → Deploy → Done. You set this flow up on the Team page (Team → Workflow). Each column:

- holds the agents that work its cards;
- is **Auto**, where its agents pick up its cards by priority as they have room, or **Manual**, where only Run starts one;
- links to the column its cards go to next.

In a new team, To do, In progress and Testing are Auto. Add your own columns, like a Design column with a design agent, linked to Review. Drag columns into any order, or remove one.

## The column decides, labels don't

- Starting a card in To do moves it to To do's next column.
- An agent's done answer moves the card on: In progress → Testing → your Review.
- A card assigned to an agent is started only by that agent.

Testing has rules of its own: a failed test sends a card back, and a card can skip Testing. See [Tested before you see it](testing.md#how-a-card-is-tested).

## The team

- Agents for each role (frontend, backend, design, QA, DevOps), each with its own model and effort. What they may run is up to your CLI's own settings ([Tools per agent](tools.md#what-hersir-still-sets-for-a-run)).
- A new install starts with five: the Chief, and the Backend, Frontend, QA and DevOps Agents. The Backend and Frontend Agents work the cards in To do, and the QA Agent tests them.
- Each project has one Coordinator of its own, which makes its cards, runs its board and answers its agents' questions ([The Coordinators](chief.md#the-coordinators)).
- An org chart of your team: the Chief on top, then one Coordinators node with how many there are and how many work now (a click shows the Coordinators under the chart), then the branches (Design, Development, Quality, Operations and your own), each with one empty spot that adds an agent there.
- The sidebar's Agents shows Team first, then only the agents and Coordinators that work now or wait for you. The Team page lists them all.
- Drag an agent onto a column in Team → Workflow to put it to work there.

### Several teams

Team → New team adds a team with the seven usual columns and no agents. Each team has its own board: its columns, the agents on them, and the cards of its projects. An agent works only the columns it is on, so only its own team's cards. Labels are shared by all teams.

- **A project's team.** A project's cards are on its team's board. With more than one team, the project form has a Team select, and the project page shows the team. A new project starts in the team the board shows; without a pick, in the first team.
- **Moving a project** to another team (its form → Team) asks first: "Move Hersir to Research team? Its 31 cards go to the columns of the same kind, and My team's agents are taken off them." Then all its cards move, archived ones too: each to the new team's first column of the same kind, in board order, else to its first Backlog column. Agents that aren't on the new team come off a card as its assignee, pin or implementer; people stay. The new team's agents pick up the cards in its Auto columns.
- **Refused while a run is under way:** while one of the project's cards has a run live or starting, the move is refused and nothing changes: "Wait for GA-12's run to end, or stop it, before you move Hersir to another team."
- **The board's Team select.** With more than one team, the Tasks page's top bar has a Team select. The board and the list show that team's columns and the cards of its projects; cards without a project go with the first team. The Team page and the sidebar's agents follow the same pick. The chat's Waiting for you still shows every team's cards that need you.

With one team there is no Team select anywhere, and everything works as before. The Chief's tools name the team when there is more than one: [Teams](chief.md#teams).

## When agents start

Agents start when you press Run, or when a card lands in an Auto column they are on (or is assigned to them there). An agent works on several cards at once when its Cards at once allows it.

### The agent form

The agent form keeps only the basics (HT-49):

- A board agent's form has Name, Role, Runs on, Model, Effort, Cards at once and Instructions.
- The Chief's form and a Coordinator's have Runs on, Model, Effort and Instructions. The Chief's also has its one switch for tools from outside Hersir ([Auto](chief.md#auto)).
- What an agent may run, its MCP servers and extra folders come from your CLI's own settings. Agents get no Memory notes: what they need is in the repository's AGENTS.md ([Memory](memory.md)).
- The Chief is the agent with the role lead. Coordinators watch their boards, and the Chief's heartbeat, are in Settings → Runs ([The board check](chief.md#the-board-check)).
- What was saved before stays: a saved monthly budget and saved folders are no longer used.

A start that can't work (Claude Code missing or not logged in, a wrong model, no repository) holds the card "blocked" without counting as a failed run. That agent takes no new cards until you start or edit it, or Hersir restarts.

Settings → Runs sets how many runs go at once, for all agents together. Pause all agents stops the starts from Auto columns; Run still works by hand.

Memory for agent runs, also in Settings → Runs, is how much memory all agent runs may use together: half of the computer's memory until you set it. On Linux the system holds the runs to it, and Hersir stays outside the limit, so a big build can't take Hersir down ([PLATFORMS.md](../PLATFORMS.md#memory-for-agent-runs)). On every system no run starts while the runs use over 80% of it or the computer has under 2 GB free: the card waits with the reason, like Runs at once, and starts by itself once memory frees up.

Memory per run, right under it, is how much one run may use: its agent and everything it starts. It is half of Memory for agent runs until you set it, and never more than that. On Linux the system ends the biggest process of a run that reaches it, and the run goes on, so one runaway test can't slow every other run and chat down; the card's activity and the run's output then name Memory per run ([PLATFORMS.md](../PLATFORMS.md#memory-for-agent-runs)). Runs that start after you save get the new value.

CPU for agents, under Memory per run, is how many of the computer's cores all agents' work may use together: all but a quarter, at least 2 left free, until you set it (12 of 16). On Linux and Windows the system holds them to it at once, also runs at work; macOS has no cap. Agents' work always runs at low priority, below your own programs, and while the computer is busy the queue starts no card: the card's activity says "Waiting: this computer is busy", and it starts by itself once that eases. Your own Run and Continue, and chats, aren't held ([PLATFORMS.md](../PLATFORMS.md#cpu-for-agents)).

A project can also keep how many of its cards are tested at the same time, so a heavy test suite doesn't run several times at once: [Test runs at once](testing.md#test-runs-at-once).

A card that builds on another card waits until that card is merged: [Cards that build on others](#cards-that-build-on-others).

## Cards that build on others

A card that needs another card's code builds on it, like screens on their backend, or a follow-up on its base. It waits until that card is merged, then starts by itself, so a plan of cards runs through in order.

- **Merged** means in a Deploy or Done column. An archived card came from Done, so it counts. A cancelled card never counts.
- **Set it** in the card's Properties → Builds on: Add a card finds a card by ID or title, as @ does, and × takes one off. Any card may be named, another project's too, up to 20. The Chief sets it with `builds_on` ([The Chief](chief.md#cards-that-build-on-others)).
- **Refused:** a card building on itself, more than 20 cards, and a loop, like "GA-227 can't build on GA-225: GA-225 already builds on GA-227." A loop through other cards names them: "…, through GA-226."
- **Needed by**, under Builds on, lists the cards that build on this one.

While it waits:

- No agent takes it; they take their next cards meanwhile. It keeps its place, without a move or a hold, in To do, In progress, Testing or a column of your own.
- The card on the board says "after GA-226, GA-227", with the cards' titles in its tooltip. The line goes once they are merged.
- Run and Continue don't start it, and say why: "GA-227 builds on GA-226, which isn't merged yet. It starts by itself once GA-226 is merged; to start it now, take GA-226 off its Builds on."
- You can still move it to any column. In an Auto column it waits there with its badge.
- When a card it waits for is on hold or cancelled, the board check by its project's Coordinator reports it (`builds_on_blocked`, [The board check](chief.md#the-board-check)). Waiting for a card that is still in work isn't reported.

Once the last of them is merged (its pull request merged, the DevOps Agent's release, or you moving it to Deploy or Done), the agents take it at the next pull, without anyone moving it. Its run's prompt lists the cards it builds on, like "Builds on GA-226: Team templates (backend), merged.", so the agent knows their code is on main.

A card without Builds on works as before.

## A worktree for every card

Every card gets its own git worktree and branch, started from main on GitHub or Bitbucket when the project is linked. Main is fetched through your checkout's own remote for that repository (origin first), so your own git settings apply as they do for your own `git fetch`, like an `insteadOf` rule that sends it to an SSH host alias. Worktrees start warm. Per project, a new worktree gets:

- paths copied from your checkout (`cp --reflink=auto`; on macOS a clone, `cp -c`, else a plain copy);
- missing dependencies installed (`composer install`, `npm ci`);
- a setup command.

A card keeps one worktree for all its runs: builder, QA, merge and fix rounds. A new card takes over a finished card's worktree when one is free. A build folder over 20 GB is emptied first, and the card says so.

Hersir removes a worktree by itself, and the card's activity says so:

- when its pull request is merged, or closed without a merge (then its branch stays);
- when the card goes to Deploy, Done or Cancelled, or is archived, by any way: the board, a tool or by hand;
- when the card is in Backlog, To do or Review and nothing touched it for 14 days (Settings → Data → Remove an idle card's worktree after; 0 keeps them).

It keeps one an agent works in, one with uncommitted changes, and one whose branch has commits that are on neither main nor a remote. The card's activity says once why it stays. A branch with commits main doesn't have is kept. Ignored files, such as `.env` and build folders, don't keep a worktree: they go with it.

Agents' scratch files don't keep a worktree either: they go with it. These are untracked files and folders named like `.qa-*`, `.gizai-tmp*`, `qa-screenshots-*/`, `.qa-shots/`, `*.tsbuildinfo` or `.playwright-mcp/`, at any depth. Nor does a file whose mode alone changed, such as a script that lost its executable bit: it gets its mode back. Any other change keeps the worktree: a changed, deleted or staged file, or any other untracked file. Every card run is told to put its test output, logs, reports and screenshots in its temp folder, never in the worktree.

Before a worktree goes, by any way, Hersir compares each file the project copies into new worktrees, such as `.env`, with your checkout's. One that differs is saved in Hersir's data folder, in `worktree-leftovers/<project key>/<card>/`, and the card's activity says so: "saved .env, which differed from the main checkout, in …". The same file, or one the worktree no longer has, saves nothing. Copied folders, such as `node_modules/`, aren't compared, and a link is never followed. When a file can't be saved, the worktree stays and the card says why.

Each project keeps at most 10 worktrees (Settings → Data → Worktrees per project). At the cap a new card takes over a finished card's worktree, or the oldest finished one that may go is removed. When none can go, the card starts anyway, and Settings → Data says the project is over its cap.

A Rust project's runs share their compiled crates through sccache when it is installed (not on Codex, whose sandbox can't start it). When a project's folder has a `Cargo.toml` and sccache isn't installed, Settings → Data says so: "Install sccache to share Rust builds between cards." Each card keeps its own `target/`: Cargo checks a crate by its files' times, so one shared `target/` could give a card another card's program. `node_modules/` and `vendor/` stay per worktree: two runs at once would both write a shared one.

Settings → Data lists every card's worktree by project, with the disk use per project and in total, and the uncommitted files that keep it (the first 10, then "and N more"). Remove runs in the background: it shows how far it got ("Removed 12 of 95 · 34 GB freed"), you can leave the page meanwhile, and it ends with what stayed and why. Stop ends it after the worktree it is on, never halfway through one; the end line says how many went and "stopped", and the rest stay. git gets 5 minutes per worktree; one that takes longer is stopped and said so, and the rest go on. For a worktree with uncommitted changes, Remove asks to Remove anyway. Its question names the files (the first 5, then "and N more") and says they go into git's stash first, as "`<card>` leftover, removed in Settings", so you can get them back; agents' scratch files are deleted. Remove anyway is only there when every commit of the branch is on a remote. A worktree with commits that aren't pushed stays, and Remove says why: push them first. Remove all finished never removes anyway. A worktree with a nested repository in it stays, and says why: git's checks before a removal or a stash could run that repository's own settings. So does one with a submodule whose folder name isn't valid UTF-8, or that git could read two ways, such as an accented letter written as a letter and a separate accent.

Commit… on a card you work on yourself doesn't commit in a worktree that has a nested repository or a checked-out submodule, and says why: git add would look inside it, with that repository's own settings. Commit those changes yourself in a terminal. A new card's worktree starts with no submodules checked out, so most cards never meet this.

## Runs

- **Live output** while an agent works.
- **Run history**, with the reason each run ended, what started it and the commits it made.
- **Limits:** time and tool-call limits per run, and a spending limit per run. Agents have no monthly budget any more: one saved before no longer counts.

### Continue with a note

Continue picks an agent's run up again, in the same session. The box above Continue takes a note for the agent, like "use the existing CSV writer". The continued run hears it next to why its last run stopped, and it is saved on the card as your comment.

A Coordinator's `continue_agent_run` takes a `note` the same way. On a run that asked for a decision, the Coordinator's note counts as an answer: an agent's question goes to its project's Coordinator first, which answers a fact on the card or asks you ([Agents ask the Chief first](chief.md#agents-ask-the-chief-first)).

### One nudge

A run that ends normally without its `HERSIR_RESULT` line is continued once by itself, in the same session, like Continue. Hersir tells the agent that nothing wakes it up later, to check in the foreground now if it was waiting, and to end with its result line. The Runs list shows it as Nudge (trigger `result_nudge`), apart from a Continue.

- It never happens after Stop, a time or tool-call limit, a failed run or Hersir quitting.
- It happens only when a start is allowed now: agents not paused, the agent active, within its budget and cards at once, and room in Runs at once. Otherwise nothing changes.
- If the nudged run also ends without a result, the card goes on hold "stalled" and waits for you in the chat ([What waits for you](chief.md#what-waits-for-you)).

How an agent waits, during its run, for something outside it, like a CI run: [Waiting in a run](tools.md#waiting-in-a-run).

## Deploy

Deploy is Manual by default, so no agent starts there by itself.

- Press Run for the agent on the column: the DevOps Agent releases what you merged, and its `deployed` answer moves the card to Deploy's next column, Done.
- Or deploy it yourself and drag the card to Done.

### Many cards at once

On the Tasks page's board, Deploy and Done empty out without a drag or a click per card.

- **Move all** (the double arrow in Deploy's head) moves every card in Deploy to its next column, Done. **Archive all** (the archive box in an open Done's head) archives every card in Done. Each asks first, like "Move all 140 cards in Deploy to Done?" or "Archive all 544 cards in Done? The bin on the Tasks page keeps them, and Restore puts one back." Cancel changes nothing.
- **All** means what the column shows now: with a filter or a search on, only the cards that match, the number in the column's head. The cards past the first 50 shown count too.
- **Tick cards** to pick some: each card in Deploy and Done has a checkbox before its ID, shown when you hover over or focus the card. Space ticks a focused card, and Shift+click ticks every card between the last one ticked and this one. Enter and a click on the card still open it, and dragging works as before.
- While a column has ticked cards, every card there shows its checkbox, and the head says "3 selected" with **Move to Done** (Deploy) or **Archive** (Done), and × to clear. They act at once, without a question. Ticking a card in the other column, Escape and × clear the selection, and so does a card leaving the board (a filter, a search, an agent's move).
- Moved cards land at the bottom of Done in their order; archived cards leave the board and are in the bin. The toast says how many, like "Moved 12 cards to Done" or "Archived 12 cards", and **Undo** within 8 seconds puts moved cards back at the bottom of Deploy and restores archived ones to the bottom of Done.
- A card an agent is working on stays where it is, and the toast names it: "Archived 682 cards. GA-303 wasn't: An agent is working on this card." The others go ahead.

The Chat's Board tab and the list (Ctrl+B) have neither. The Chief archives cards in Done, and restores them, when you ask it in a chat ([Archiving cards in Done](chief.md#archiving-cards-in-done)).

## Read more

- [Tested before you see it](testing.md): Testing, pushes and pull requests.
- [What waits for you](chief.md#what-waits-for-you): cards on hold and everything else that needs you.
- [Tools per agent](tools.md): what an agent may do in its run.
- [docs/PLATFORMS.md](../PLATFORMS.md): how a worktree's copies differ on Linux, macOS and Windows.
