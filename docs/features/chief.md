# The Chief

The Chief is the agent you chat with: it looks after your board for you, and answers what it can of the other agents' questions before they reach you.

## What it can do

The Chief manages clients, projects, cards and agents with Hersir's own tools. In a chat it can:

- make and change clients, projects, cards and docs, and comment on and move cards;
- archive cards in Done when you ask, and restore them ([below](#archiving-cards-in-done));
- split bigger work into cards that build on each other, so they start in order by themselves ([below](#cards-that-build-on-others));
- start and continue agents' runs, and add or change agents and columns;
- attach a file you gave it to a card, project or client;
- read the files on a client, project or card, in a copy of each in its own folder: text, PDFs and images, Word, Excel, PowerPoint, OpenDocument and RTF files through a readable copy of their text, and Pages, Keynote, Numbers, .doc and .ppt files through a PDF copy when LibreOffice is installed ([below](#files-it-reads-as-text)); not a file over 100 MB;
- read and keep notes in [memory](memory.md);
- update a project's linked folder, after your yes;
- merge a pull request that QA passed, in a project where you allow it ([The Chief may merge](testing.md#the-chief-may-merge)).

Its chat runs on Claude Code ([Bring your own CLI](cli.md)).

## Your own Claude Code setup

The Chief's answers run on your own Claude Code setup, as when you type `claude`: your settings, MCP servers, skills, hooks and permission mode. So do its board checks, its look at an agent's question and the answers of each project's Coordinator. Hersir sets no tools or permission rules of its own for them. It adds only its own tools (`mcp__hersir`), which never ask, and it keeps:

- the model and effort from the agent form, and the limits per answer ([Limits per answer](#limits-per-answer));
- its copies of the code and its own folders read only: it reads them, and Claude Code refuses an edit there;
- Claude Code's own memory off: the Chief keeps its notes in [memory](memory.md);
- the secrets in Hersir's own environment out of it.

So the Chief may now use what your Claude Code allows, like web search or a tool of one of your MCP servers. A tool your rules don't allow asks you first: the question waits under [Waiting for you](#what-waits-for-you), like "The Chief asks to run a command" with the command, or "The Chief asks to use WebFetch" with the page. A Coordinator's question waits there too, with its project: "HT's Coordinator asks to run a command".

- **Allow** runs it this once.
- **Always allow** runs it, and Claude Code keeps the rule it suggested, so it asks no more for that.
- **Deny** doesn't run it, and the Chief goes on without it.

A line stays in the chat, such as "You allowed the Chief to run `npm test`". A question nobody answers is denied a minute before the answer's time limit, "No answer in time", so the answer can still end. A board check and a look at an agent's question have nobody watching: what they ask is denied at once, and their summary says so.

Its prompt still leaves building to the agents: the Chief plans work as cards and doesn't write code itself, and neither does a Coordinator.

On a new install, the first start ends in your chat with the Chief: it welcomes you, says in a few lines what it and the team can do, and asks whether you'd like help setting up agents, clients, projects, tasks or anything else ([First start](../install.md#first-start)).

## The chat

- **One chat:** you write in one chat with the Chief, and it goes on where you left it, also after a restart. The first time, that is the chat you wrote in last; when there is none, Hersir makes one, **Chat with the Chief**. The Chat page shows that chat, with a line where each day starts (**Today**, **Yesterday**, **3 Dec**) and the time with each message. What Claude hands the Chief from Claude Desktop goes in it too, with a small "From Claude Desktop" line over it ([Ask the Chief](claude-desktop.md#ask-the-chief)). Every other chat is an earlier chat, there to read. So are the chats of the Chief in a terminal, "Chief in the terminal", from the terminal app of 0.23.0 and 0.24.0.
- **What the Chief asks you** lands in that chat too: a question or an approval about one or more cards, from a board check for example, as a message of the Chief's labelled Question or Approval. It waits for you until you answer or dismiss it. Its notification, and its block under [Waiting for you](#what-waits-for-you), open the chat at it. There a bar above the text box says what your next message answers, with up to three ready answers from the Chief: a click sends one as written. The Chief gets your answer together with what it asked and how those cards are now. × in the bar or on its block dismisses it, and the message stays in the chat. Asked again about the same cards, the new question takes the old one's place. A question that waited in a chat of its own, from before this, is moved to your one chat when Hersir starts.
- **Runs on**, under the text box, moves one chat to another Claude Code account (Settings → Coding CLIs), for example when one is near its weekly limit. The new account gets the conversation handed over, and the chat notes the switch. An answer that hits a usage limit offers Answer on another account.
- **A queue:** messages you send while the Chief answers wait in a queue and go together when the answer is done. After a stopped or failed answer they wait for Send now.
- **Earlier chats:** every chat besides your one chat is an earlier chat, and **Search**, below, finds what was written in them. A message found there opens its chat to read, at that message, under the line "An earlier chat. Read only.", with **Back to the chat** beside it: it has no text box, and calls of the Chief that wait for your OK there still have Approve and Discard. No chat is hidden or deleted.
- **Search:** the search icon in the chat's top bar, or Ctrl+K (Cmd+K on macOS) on any page, looks through every message you and the Chief wrote, in your chat and in earlier chats, also those the chat hasn't loaded, and through cards, pull requests and files; under Everything also your projects, clients and Memory notes. The chips narrow it to Messages, Cards, Pull requests or Files, each with how many it found, and All projects to one project. Hits come in groups, with the words that match marked: a message with who wrote it and when, a card with its column, a pull request with its state. ↑ and ↓ move, Enter on a message shows it in its chat, marked, with the messages before it loaded when it is further up, Enter on a card or a pull request opens the card in a Card tab beside the chat, and Esc closes the search.
- **A long chat** opens and scrolls like a short one: only the messages in sight, and a few around them, are on the page. So the window's Find (Ctrl+F) only finds words in those; **Search** finds a message further up or down. It opens with its newest 100 messages: **Show earlier messages** at the top, or scrolling up to the top, adds the 100 before them, and what you were reading stays where it was. Going back to one of the last 5 chats you opened shows its messages at once, then what changed since; on another computer's workspace too ([Remote](../remote.md#a-long-chat)).
- **A fresh start now and then:** the chat stays one chat, but the Chief doesn't keep one session for ever. A message 12 hours after its last answer, or after an answer that filled more than 60% of the model's context, starts a new session with a short hand-over: the last 20 messages, what waits for you and the cards that run. The chat shows one quiet line, "The Chief started fresh here". Today's date and the Chief's Memory go with your message only when they changed, so the Chief's rules stay the same from message to message and Claude Code's prompt cache keeps working. An answer's details (the Chief's runs) say how much of its input came from that cache, like "80% from cache".
- **Files:** + next to the text box adds files to a message (Add files, or drop them on the Chat page) or links an item. An image on the clipboard, such as a screenshot, pasted into the text box (Ctrl+V, Cmd+V on macOS) is added as a file too, `pasted-image-<date>_<time>.png`; a paste with text pastes the text, as before. A message's files are kept with it; the Chief reads a copy of each in its own folder ([Files it reads as text](#files-it-reads-as-text)) and can attach one to a task, project or client. Word, Excel, PowerPoint, OpenDocument and RTF files also get a text copy for the Chief, with headings, lists and tables as Markdown. Pages, Keynote, Numbers, .doc and .ppt files get a PDF copy instead, when LibreOffice is installed.
- **A terminal beside the chat:** **New terminal**, under + in the side panel's header, starts a terminal in a folder you pick, in the side panel on the right of the conversation, so you can run the commands the Chief asks for without leaving the chat. Each chat keeps its own, and the tool strip on the window's right edge shows or hides them ([Terminals in the Chat](editor-and-terminal.md#in-the-chat)).
- **Cards beside the chat:** a click on a card's chip in the chat (GA-259) opens the card in a Card tab in the side panel, or shows its tab when it is open already; Ctrl+click (Cmd+click on macOS) opens the card's page instead. On the Chat page the chip's hover card says **Click to open beside the chat**. An earlier chat the Chief started about cards (a board check's question, before those came in your one chat) opens them as Card tabs the first time you open it, the first one shown; once you close them or hide the side panel, the chat opens as you left it, also after a restart. See [Cards beside the chat](#cards-beside-the-chat).
- **Open in terminal under an answer:** when the Chief asks you to run commands (in code after Run, or in a sh code block), **Open in terminal** shows under its answer, with the folder the answer names, such as `~/Herd/shop`: a project's folder or a folder in your Editor folders, also when it names a folder or a file inside one. A click opens a terminal in that folder beside the chat; a second click shows the same one while it waits for a command. An answer that names no such folder has Open in terminal…, which asks for the folder. It never types or runs anything for you: the terminal starts in the folder and waits for you.

## What waits for you

Everything that needs you waits at the end of your chat with the Chief, under **Waiting for you**, the oldest first: the Chief's questions, calls that wait for your OK, commands to run, held cards and cards to review or deploy. Each is a block with its buttons, and a pill above the text box says how many wait ("3 waiting for you"), with up and down to go through them.

1. **From the Chief:** what it asks you in your chat with it, labelled Question or Approval, with its ready answers, Answer and × to dismiss it ([The chat](#the-chat)). And each call that waits for your OK, with Discard and Approve ([Approve with one click](#approve-with-one-click)). And what its Claude Code, or a Coordinator's, asks before a tool runs, with Deny, Always allow and Allow ([Your own Claude Code setup](#your-own-claude-code-setup)).
2. **Run this for me:** a card whose agent asks you to run commands for it, with the commands, Copy, Open in terminal and Done, continue.
3. **Cards that need you:** a card on hold, with why, Open card and Clear hold; a card waiting for your review, with its pull request, Open card, Send back and Merge; a card waiting for your deploy, with Open card.

A block you dealt with leaves; for a card a line stays in the chat, such as "You merged API-41".

### Why a card is on hold

- **Blocked:** a start that couldn't work ([When agents start](board.md#when-agents-start)), or a push that failed ([Hersir pushes after every run](testing.md#hersir-pushes-after-every-run)).
- **Stalled:** a run that ended twice without its result line ([One nudge](board.md#one-nudge)), or three runs that ended without a result, for example ones that failed or hit a limit.
- **Needs a decision:** an agent asked a question, or QA sent the card back three times. When it can, the Chief looks at an agent's question before you and brings you only what it can't answer; otherwise the question comes straight to you ([Agents ask the Chief first](#agents-ask-the-chief-first)).
- **Waiting for your OK:** the Chief put the card in an Auto column, or changed it there, after it used a tool from outside Hersir ([docs/agent-tools.md](../agent-tools.md#safety-rules)).

Dragging a held card back to To do or In progress takes the hold off.

### Run this for me

An agent that needs a command it may not run (sudo, an install, a command its list refuses) asks you for it. It ends with `needs_decision` and names the commands in `run_for_me` on its result line:

```
HERSIR_RESULT: {"outcome":"needs_decision","summary":"…","issues":[],"run_for_me":["sudo pacman -S libayatana-appindicator"]}
```

Older result lines still work, also ones that start with `GIZAI_RESULT:`, the line's name before. "How this run works" and the role instructions tell agents how to ask.

An agent starts a command that needs a folder with a `cd` to its full path, and sends output it must read afterwards to a file in its worktree outside `.gizai-tmp`, because Hersir empties that folder when a run starts and when it ends.

1. The card goes on hold and waits for you in the chat, and on its Run panel: each command exactly as written, with a copy button.
2. Run the commands in a terminal and press **Done, continue**.
3. The run continues with your note that the commands were run, also saved on the card, so the agent checks that they worked and carries on.

The commands still show when Hersir's push after that run failed.

### Notifications

Hersir sends a desktop notification when:

- a card goes on hold;
- a card waits for your review or deploy;
- the Chief asks you something in your chat with it (a question or an approval), or waits for your OK on a call it couldn't make after a tool from outside Hersir;
- the Chief answered while the Hersir window was hidden or in the background.

Each kind has a switch in Settings → Notifications, all on by default. Clicking a notification while it shows opens the card or the chat, where the desktop's notifications support it (Omarchy's do). Otherwise Open Hersir in the tray brings the window back ([The window and the tray](../settings.md#the-window-and-the-tray)).

## Link anything with @

@ in the chat and in every Markdown text box links a task, project, client, agent, person or doc.

- Only @ lists the kinds, `@task.` (and the others) one kind, and typing searches by ID, key or name.
- `@task.` shows the tasks under a heading per column, in the board's order.
- The link shows as a chip with the item's name, which opens the item (Ctrl+click while you edit).

## Approve with one click

Once a chat used a tool from outside Hersir (an MCP server, the web, the browser), what that tool returned stays in the chat's session and could steer the Chief. So the chat keeps a mark: for the rest of the chat, also in later messages, in a new session and after a restart of Hersir, what the Chief does there waits for your Approve. The chat says so once, when it is marked: "This chat used `<tool>`, a tool from outside Hersir: from now on, what the Chief does here waits for your Approve.", with the tool in words, like search on the otus server or fetching a web page. Above the text box, a marked chat keeps saying it: "This chat used `<tool>`, a tool from outside Hersir: what the Chief does here waits for your OK." You write in one chat ([The chat](#the-chat)), so it stays marked.

A tool the Chief doesn't have marks nothing. A chat answer has the tools your own Claude Code setup gives it ([Your own Claude Code setup](#your-own-claude-code-setup)), as Claude Code lists them when it starts. When the Chief calls any other tool, Claude Code refuses the call without running it ("No such tool available"), so nothing came in from outside: the chat isn't marked and says nothing about it. Read, Glob, Grep and TodoWrite never mark a chat. A tool that asks you first marks it when the Chief calls it, also when you then deny it.

The Chief's calls that wait start or continue runs, change agents or columns, attach a file, update a linked folder, save to memory, merge a pull request, archive cards, comment on a card, change a card's title, description, acceptance criteria, assignee or the cards it builds on (in a column that isn't Auto; in an Auto column the card waits on hold instead, [below](#cards-that-wait-for-your-ok)), give a card's hold a new reason, change a project's repository, folder, main branch or goal, or add a project with any of those. A change to a project's name, colour, status, client or Test runs at once applies at once, and so do a new project without them and restoring archived cards, which only undoes an archive. When the Chief asks you something from another chat that is marked, the chat it lands in is marked too, as the question could carry what the outside tool returned: it says "The Chief wrote here from a chat that used `<tool>`, a tool from outside Hersir: from now on, what the Chief does here waits for your Approve." Each call that waits shows under the answer that tried it:

- with a line about what it does and a preview: a note's new text and what changes, the card and agent, the settings that change, the file and where it goes, the comment's text, each field of a card or project that changes, old and new, and the cards an archive takes, like "Archive 683 cards in Done" (one card: "Archive GA-12"), with the ones it would skip and why;
- with **Approve** and **Discard**, and **Approve all** when there are several.

The Chief's tool line says what happened to each call: one that worked reads as before, like "Changed task DU-37"; one that waits for you reads "Waiting for your OK: add to note Chief/Notes"; one that was refused reads "Couldn't change task DU-37", with the reason under it.

Approve runs exactly that call once, with every other rule in force; it isn't kept again, and a card it changes doesn't go on hold. Discard runs nothing. The chat notes what happened and the Chief hears it in its next answer. Approving doesn't start a new answer: once nothing waits and the Chief isn't answering, a last note says its answer is done, so send a message to go on. Until you decide, the chat waits for you under [Waiting for you](#what-waits-for-you), also after a restart.

Tools that only read never wait, and a chat that never used a tool from outside Hersir works as before. With the Chief's tools from outside Hersir on Auto, nothing waits for such a tool in any chat ([Auto](#auto)).

Some changes to an agent wait for your Approve in any chat, also one that never used a tool from outside Hersir, as the Chief reads text other people and agents wrote: a command the agent doesn't have yet, beyond the few safe ones in Hersir's default list; a move to Codex or Gemini, which don't keep an agent to its allowed commands (Codex has no list at all); and another permission mode that isn't stricter than the one it runs with, like acceptEdits to dontAsk or auto (a new agent is weighed against its CLI's usual one). The preview names each, from and to, under **Needs your OK**, like "Runs on: Claude Code → Codex, which doesn't keep the agent to its allowed commands" or "Permission mode: acceptEdits → auto". A move to Claude Code and a stricter mode, like plan, save at once, and the agent form saves any of these, as before ([the details](../agent-tools.md#safety-rules)).

### Sources you trust

Like Claude's connectors, each source the Chief has gets a choice in its agent form → Tools: each MCP server, the browser and Web show **After the Chief uses it:** with **Ask for my OK** or **Allow**. One switch above them sets all of them at once to Auto ([Auto](#auto)). Every source starts on Ask for my OK, also one saved before this choice existed, and only the agent form changes it: the Chief can't, from chat (`update_agent` with `trusted` or `webTrusted` is refused, and nothing changes). Other agents' forms don't show it.

- **Ask for my OK** (the default): after the Chief uses the source, the chat is marked and its calls wait for your Approve, as above.
- **Allow**: its tools don't mark the chat, so what the Chief does after using them runs at once, and the chat shows no line about them. For Web, that is web search and fetching pages; for the browser, its tools; for an MCP server, its tools. The form warns under it: "What `<name>` returns can steer the Chief: with Allow, what the Chief does after using it runs without your OK." Choose it only for a source you trust, like your own OTUS.

A source on Ask still marks the chat when the Chief uses it, also after one on Allow in the same answer.

#### Auto

Above the choices per source, the Chief's agent form → Tools has one switch for all of them (GA-418): **After the Chief uses a tool from outside Hersir:** with **Ask for my OK** or **Auto**. Ask for my OK is the default, also for a Chief saved before this switch existed: everything works as above, with a choice per source. Only the agent form changes it: the Chief can't, from chat (`update_agent` or `create_agent` with `outside_auto` or `outsideAuto` is refused, and nothing changes). Other agents' forms don't show it.

Under **Auto** the form warns: "Nothing waits for your OK: what the Chief does runs at once in every chat, also after it used the web, the browser or an MCP server. What they return could steer the Chief." Choose it only when you trust every source the Chief has, like MCP servers you picked yourself. With Auto:

- No chat waits for your OK because of a tool from outside Hersir. The Chief's calls that would wait (above) run at once, with every other rule in force, and no card goes on the hold "Waiting for your OK" ([below](#cards-that-wait-for-your-ok)).
- No chat shows the line above the text box, also one that used such a tool before you chose Auto, and none gets a note when it uses one now, nor when the Chief asks you something from there. Hersir gives every chat `outsideTool` null, so the window, Remote and the phone show nothing. A note a chat got before you chose Auto stays where it is in the chat. Hersir still keeps which tool marked each chat, without a note.
- The Chief's prompt leaves out its line on tools from outside Hersir and on the sources on Allow, and the tools' answers no longer say a new card waits on hold for your OK.
- No "The Chief waits for your OK" comes for these, on the desktop or on your phone: nothing waits.
- The choices per source are disabled and say **Auto is on**. They keep their values.

What stays the same with Auto:

- Calls that already wait for your Approve, and cards already on the hold that waits for your OK, wait until you decide: **Approve** and **Discard** work as before, nothing that waits runs by itself, and only you take those holds off.
- An agent change that needs your OK waits for it in any chat, as before: a command the agent doesn't have yet, a move to Codex or Gemini, or a permission mode that isn't stricter ([above](#approve-with-one-click)).
- Claude Desktop works as before (its own Allow prompt is the check), and so do board checks, which use no tool from outside Hersir.
- Every other rule.

**Back to Ask for my OK**, the chats marked before or during Auto wait again and show their line above the text box, and the choices per source are as they were.

### Cards that wait for your OK

In a marked chat, a card the Chief puts in an Auto column (its agents pick it up by themselves), or whose title, description, acceptance criteria, assignee or cards it builds on it changes there, is saved on hold: "Waiting for your OK: the Chief put this card here after using `<tool>`, a tool from outside Hersir. Check it, then take it off hold." No agent starts it.

Under the Chief's answer, **Waiting for your OK** lists the cards that answer put on that hold, while they are on it: the card (a click opens it beside the chat), its column and **OK**, which takes the hold off as Clear hold on the card does, so its column's agents can start it. **Approve all** shows when two or more things wait there: it runs the answer's waiting calls, then takes its cards' holds off. A card whose hold went (taken off on the card, moved by hand, another hold) leaves the list at once. It stays out when another chat puts it on that hold again later: then it shows under that chat's answer. The Chief tells you so too: the tool's result says you can OK the card under its answer or on the card, and that it shouldn't try to take the hold off itself.

Only you take that hold off: **Clear hold** on the card or in its Card tab beside the chat (or Continue, or a move by hand into To do or In progress), or **Approve** on a call of the Chief's that waited for you and takes it off, like a Continue (its preview says so). The Chief can't, from a chat or a board check: taking the hold off (`update_task` with `clear_hold`), putting another hold in its place, Continue and Run on that card are refused with "Only the user takes this hold off, on the card: it waits for their OK after a tool from outside Hersir." A board check leaves such a card alone. Other holds come off as before, from a chat and from a board check.

The rules behind it: [docs/agent-tools.md](../agent-tools.md#safety-rules).

## Cards that build on others

The Chief splits bigger work into cards that build on each other: a backend before its screens, a base before its follow-ups. A card waits until the cards it builds on are merged, then starts by itself ([Cards that build on others](board.md#cards-that-build-on-others)). Its starting instructions say: "When a card needs another card's code, set builds_on: it then starts by itself once that card is merged."

- `create_task` and `update_task` take `builds_on`: the identifiers of the cards it builds on, like `["GA-226"]`. On `update_task` it is the full new list, and an empty list clears it. A card building on itself, more than 20 cards and a loop are refused with why, and nothing changes.
- `get_task` shows `builds_on` (each card's identifier, title, column, and `merged` true or false) and `needed_by` (the cards that build on it).
- `list_tasks` shows `waits_for` on a card that waits: the cards it builds on that aren't merged yet.
- `start_agent_run` and `continue_agent_run` on a card that waits don't start it, and say which cards it waits for.
- `check_board` reports a card that waits for a card on hold or cancelled: kind `waiting`, code `builds_on_blocked`, like "GA-227 waits for GA-226, which is on hold: needs_decision". A card that waits for one still in work is no finding.

## Teams

With more than one team, each with its own board ([Several teams](board.md#several-teams)), the Chief's tools name the team, by its name or id. With one team, `team` may be left out, as before.

- `add_column`, `set_column` and `create_agent` take `team`. With more than one team, a call without it is refused with the teams' names: "Name the team: My team or Research team."
- `get_workflow` takes `team` for one team's columns; without it, each team's columns come under its name. `list_agents` takes `team` for one team's agents, and with more than one team says each agent's team.
- `create_project` takes `team` (the first team when left out). `update_project` with `team` moves the project and all its cards, as the project form does, with the same refusal while one of its cards has a run live or starting. A board check never moves a project, and neither does a chat that used a tool from outside Hersir.
- `get_project` and `list_projects` show each project's team.

## Archiving cards in Done

Ask the Chief in a chat, like "Archive Done", and it archives the cards in Done, as the board's Archive all does ([Many cards at once](board.md#many-cards-at-once)). Archived cards leave the board and every list, and keep their ID, comments, runs and branch; the bin on the Tasks page keeps them.

- `archive_tasks` takes `tasks`, the cards' identifiers like `["GA-12"]`, or `all_done: true` for every card in the team's Done column, with `project` for only that project's cards. Exactly one of the two: neither or both is refused with why, and nothing is archived. With more than one team and no project, `all_done` needs `team`, as `add_column` does.
- A card outside Done, one already archived and one an agent is working on are skipped with why; the others are archived, in one go.
- Its answer says how many it archived and names them, at most 50 with `more` for the rest, and every skipped card with its reason: `{"ok": true, "done": "archived", "archived": 683, "tasks": ["GA-12", …], "more": 633, "skipped": [{"task": "GA-303", "reason": "An agent is working on this card"}]}`.
- `restore_tasks` takes `tasks`, the archived cards' identifiers, and puts them back at the bottom of their Done column, as they were. A card that isn't archived is skipped: "GA-12 isn't archived".
- `list_tasks` with `archived: true` lists the archived cards, and `get_task` finds one by its identifier.
- A board check never archives or restores cards: it asks you in the chat instead. In a chat that used a tool from outside Hersir, an archive waits for your Approve ([Approve with one click](#approve-with-one-click)); a restore runs at once.

## How long cards took

The Chief estimates a new card from how long similar cards really took: the agents' time and tokens, counted as on the project's Time tracking tab (GA-331). Each start, Continue and nudge is a run. A run counts from its start to its end, up to now while it works; a run cut off when Hersir closed counts at most the run time limit (Settings → Agents and runs). The Chief's chats and board checks have no card, so they count nowhere.

- `get_task` gives the card `agent_time`, over all its runs: `{"runs": 4, "minutes": 95, "working_now": false, "input_tokens": 12345678, "output_tokens": 234567}`. Each of its latest 5 runs has `minutes` (null for a run that never started) and `tokens` (input and output).
- `list_tasks` gives every card `agent_minutes` and `tokens` (0 for a card without runs), also with `archived: true`.
- `get_project` gives `time_tracking`: `cards_with_runs`, and the runs, agent minutes and tokens over all its cards, archived ones too. Its `done_cards` counts the cards in Done that had runs, with the median and 90th percentile of their agent minutes (null when there are none).

Minutes are whole minutes, rounded. Input tokens include the cache.

## The board check

Agent settings → Chat → Check the board every 15 min, off until you turn it on; the minutes go from 5 to 1440. It looks for answered questions, held and stuck cards, and cards no agent will start.

Only something new starts it. It gets agents going again (Continue or Run), and asks you what it can't decide in your chat with it, labelled Question or Approval: one for each card that needs you ([The chat](#the-chat)). Each waits for you at the end of the chat too ([What waits for you](#what-waits-for-you)), until you answer or dismiss it. You can also answer on the card.

## Agents ask the Chief first

An agent that ends its run asking for a decision (`needs_decision`) asks the Chief before you. Settings → Runs → Ask the Chief first switches this; it is on by default.

- The card stays on hold but doesn't wait for you yet ("With the Chief").
- A short run of the Chief reads the question, and looks in memory, the card, the docs and its copies of the code.
- It answers with a comment on the card. The agent's session continues with that answer as its Continue note, and the answer is kept in memory, linked to the card.
- Or it asks you: a comment "Needs `<you>`: why, the options, my advice", and the card waits for you in the chat with "Chief escalated to you: why".

Money, scope, deadlines, client messages, security, deleting and anything it can't find always come to you. So does any error, timeout or run without an answer. At most one try per question and two per card, and the question right after the Chief's answer comes to you.

Run this for me requests and failed pushes skip the Chief. When you answer a question it escalated, the Chief keeps your answer in memory as the agent starts again. The Runs tab shows who answered and what the Chief's look cost (on its budget).

More: [docs/memory.md](../memory.md#agents-ask-the-chief-first-ga-70).

## It reads your code

The Chief reads its own read-only copy of each active project's code: `<data dir>/code/<KEY>`, a worktree without a branch. The copy is kept at the commit a new card starts from and refreshed before each answer. Your own checkouts are never passed to it.

## Files it reads as text

Claude Code's Read opens text, PDFs and images, but not Word, Excel or PowerPoint files. So beside its copy of such a file (`<data dir>/lead/files/<file id>/<name>`) Hersir writes a readable copy, `<name>.md`: the file's text as Markdown, which starts with "Text of `<name>`, made by Hersir for reading: layout and pictures are left out." (GA-310). A file added to a message is named with `(to read: <path>)`, and get_client, get_project and get_task give it `readable_path`. The Chief reads that one; attach_file still takes the file's own copy.

- **Word** (.docx, .docm, .dotx) and **OpenDocument text** (.odt): the headings, paragraphs, lists and tables in order, with tracked insertions and without tracked deletions, `[picture]` for a picture; then Headers and footers, Footnotes, Endnotes and Comments (`author: text`), when there are any.
- **Excel** (.xlsx, .xlsm, .xlsb, .xls) and **OpenDocument spreadsheets** (.ods): each sheet under its name as a table, dates as dates. At most 5,000 rows a sheet; a line says how many more there are. Rows and columns without a value are left out.
- **PowerPoint** (.pptx) and **OpenDocument presentations** (.odp): each slide in order under Slide 1, Slide 2…, its title first, then its text and `Notes:` with its speaker notes.
- **RTF**: its text, paragraphs kept.

Tables come as Markdown tables; in every table cell `|` is written as `\|` and a line break becomes a space, so the table stays whole.

A readable copy is made the first time the file is sent or listed (also for a file added before this came), and kept after that. A file Hersir can't read (a renamed file, a cut-off one, one with a password) still comes with its own copy, and says why it has no readable copy: `(no readable copy: <why>)` in the message, `readable_error` in the tools. Hersir reads at most 200 MB of any part of a document, unpacks nothing to disk and fetches nothing a document points at; a readable copy is at most 20 MB, and a longer text is cut with a last line that says so.

**Pages, Keynote, Numbers, .doc and .ppt** (.pages, .key, .numbers, .doc, .dot, .ppt and .pps, GA-311): their formats are closed or binary, so Hersir doesn't read them itself. When LibreOffice is installed, Hersir has it make a PDF of such a file beside the copy, `<name>.pdf`, and that PDF is the readable copy: `(to read: …/<name>.pdf)` in the message, `readable_path` in the tools. The Chief reads it with Read: all pages, with layout and pictures.

- Hersir finds LibreOffice as `soffice`, else `libreoffice`, on the PATH it gives the coding CLIs; on macOS also in `/Applications/LibreOffice.app`, on Windows also under Program Files. It looks each time a PDF has to be made, so LibreOffice installed a moment ago is found.
- LibreOffice runs with a profile folder of Hersir's own (`<data dir>/libreoffice`), so a LibreOffice window you have open doesn't take the job and stays as it was. One file at a time; two files in a message each get their PDF.
- A conversion may take 120 s. After that Hersir ends LibreOffice, with everything it started, and the file says so: `(no readable copy: LibreOffice took more than 120 s to make its PDF, so Hersir stopped it)`. One that fails gives what LibreOffice said, like `(no readable copy: LibreOffice couldn't make a PDF of it (Error: source file could not be loaded))`.
- Without LibreOffice: `(no readable copy: Hersir needs LibreOffice to read .pages files: install it from https://www.libreoffice.org, or save the file as PDF or .docx)`, and `readable_error` in the tools. The file's own copy still comes.
- The PDF is made once and kept, also when LibreOffice is removed later; it is made again only when it is missing.

## It updates your linked folders, after your yes

When a project's linked folder has dependencies behind main (`vendor/` or `node_modules/` missing, or a lock file that differs from main's), the Chief tells you what an update would do. After your yes it updates the folder:

- with uncommitted changes in tracked files, only if you agreed: put them in git's stash first (git stash pop brings them back);
- a fast-forward to main, switching branch only if you agreed;
- then `composer install` or `npm ci`;
- never a merge, a reset or the setup command.

## Limits per answer

Each of the Chief's answers has a time and a tool-call limit, and so do its board check and its look at an agent's question. Set them in Settings → Runs: Minutes and Tool calls per chat answer, 15 and 60 unless you change them (5 to 240 minutes, 20 to 500 tool calls).

A change counts from the next answer, and an answer that stops at a limit says which one.

## Cards beside the chat

A Card tab is for reading and checking a card without leaving the chat. Top to bottom: the card's status (with its hold), its id and project, its title; on a card in Review its pull request and QA's verdict first (the QA Agent's hand-over; a click opens its comment on the card's page); then its column, its hold and the reason (a long reason shows its end and **Read in comments**, which opens the card's page on its Comments tab at the comment that holds the reason, or at the top of its comments when none does; the Card tab stays open beside the chat), **Clear hold** on every hold, which takes the hold off as Clear hold on the card's page does (an error shows under it, and the hold stays), who it is assigned to and its labels; the description (folded after 4 lines, **Show more**), the acceptance criteria (**2 of 6** checked, the first 3, then **Show all 6**), the latest 2 comments (**Show all**) and the latest 3 runs (a click opens the run on the card's page). It stays up to date while the card changes.

Its foot has **Comment** (the foot becomes the comment box: Ctrl+Enter or Comment posts it, Esc or Cancel closes it), **Run** or **Continue** where the card's page has them (not on a card in Review or Done), and **Move to**, which moves the card to the bottom of the column you pick. **Own page** in the side panel's header opens the card's page, and its tab closes. A card that was archived, or is gone, keeps its tab, which says so.

The tool strip shows the Card icon with how many cards are open; a click or Alt+4 (Option+4 on macOS) shows or hides them, and its right-click menu has **Close all**. Ctrl+W (Cmd+W) closes the shown Card tab.

## Read more

- [Memory](memory.md): the notes the Chief keeps.
- [docs/agent-tools.md](../agent-tools.md): the Chief's safety rules and how it merges pull requests.
- [docs/memory.md](../memory.md): the Chief's memory tools.
