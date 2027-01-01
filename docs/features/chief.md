# The Chief

The Chief is the agent you chat with. Each project's Coordinator looks after that project's board for you, and answers what it can of its agents' questions before they reach you.

## What it can do

The Chief talks with you and keeps you up to date; each project's Coordinator does the work ([The Coordinators](#the-coordinators)). So the Chief stays quick: it gets no copies of the code and no folders, and its prompt tells it not to research, read code or use your other MCP servers itself. In a chat it can:

- look things up with Hersir's tools: the board, what waits for you, clients, projects, cards, agents, docs, people and the columns, and how far a project is (`show_progress`);
- hand every request about a project's work (cards, runs, code, research, MCP use, pull requests) to that project's Coordinator with `hand_to_coordinator`, with everything you said and the files you added; a request for several projects goes to each of their Coordinators, and each answer comes into the chat by itself;
- set up what belongs to no single project: clients and their contacts, projects, agents, columns, labels and people;
- read the files you add to a message, and the files on a client, project or card, in a copy of each in its own folder: text, PDFs and images, Word, Excel, PowerPoint, OpenDocument and RTF files through a readable copy of their text, and Pages, Keynote, Numbers, .doc and .ppt files through a PDF copy when LibreOffice is installed ([below](#files-it-reads-as-text)); not a file over 100 MB;
- ask you for a decision, with its recommendation;
- read and keep notes in [memory](memory.md): your preferences and how Hersir is set up, within 10,000 characters; a project's decision goes to its Coordinator, for its decision records (`record_decision`);
- update a project's linked folder, after your yes.

Any other of Hersir's tools from the Chief's chat is refused, and nothing changes: `create_task`, say, gets "create_task is the Coordinator's now: hand the request to the project's Coordinator with hand_to_coordinator." That holds whatever its instructions say: a Chief whose instructions you saved keeps them as they are, and a new Chief starts with the new ones. Claude Desktop keeps every tool it had ([Claude Desktop](claude-desktop.md)).

Its chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP ([Bring your own CLI](cli.md)). So does each Coordinator's.

## Your own Claude Code setup

The Chief's answers run on your own Claude Code setup, as when you type `claude`: your settings, MCP servers, skills, hooks and permission mode. So do the answers, board checks and looks at an agent's question of each project's Coordinator, and the Chief's look at a question from a project without one. Hersir sets no tools or permission rules of its own for them. It adds only its own tools (`mcp__hersir`), which never ask, and it keeps:

- the model and effort from the agent form, and the limits per answer ([Limits per answer](#limits-per-answer));
- the copies of the code and the folders a run reads read only, and Claude Code refuses an edit there: a Coordinator reads its own project's copy, also in its board checks and its looks at its agents' questions, the Chief's look at an agent's question the copies, and the Chief's chat none ([Copies of your code](#copies-of-your-code));
- Claude Code's own memory off: the Chief keeps its notes in [memory](memory.md);
- the secrets in Hersir's own environment out of it.

So the Chief may now use what your Claude Code allows, like web search or a tool of one of your MCP servers. A tool your rules don't allow asks you first. The answer waits on it, so the question slides up in the sheet above the text box, before the Chief's own questions ([What waits for you](#what-waits-for-you)), like "The Chief asks to run a command" with the command, or "The Chief asks to use WebFetch" with the page. A Coordinator's question goes there too, with its project: "HT's Coordinator asks to run a command".

- **Allow** runs it this once.
- **Always allow** runs it, and Claude Code keeps the rule it suggested, so it asks no more for that.
- **Deny** doesn't run it, and the Chief goes on without it.

A line stays in the chat, such as "You allowed the Chief to run `npm test`". A question nobody answers is denied a minute before the answer's time limit, "No answer in time", so the answer can still end. A board check and a look at an agent's question have nobody watching: what they ask is denied at once, and their summary says so.

Its prompt still leaves building to the agents: the Chief hands a project's work to its Coordinator, which plans it as cards and doesn't write code itself ([The Coordinators](#the-coordinators)).

On a new install, the first start ends in your chat with the Chief: it welcomes you, says in a few lines what it and the team can do, and asks whether you'd like help setting up agents, clients, projects, tasks or anything else ([First start](../install.md#first-start)).

## The Coordinators

Each project has its own Coordinator, which runs that project's board. The Chief hands it your requests about the project, and it does the work behind them with Hersir's tools:

- it reads the project's code in its own read-only copy, and uses your MCP servers and the web when a request needs them;
- it turns a request into cards an agent can build from, with their acceptance criteria, and cards that build on each other when one needs another's code ([below](#cards-that-build-on-others));
- it moves cards, comments on them, archives and restores them ([below](#archiving-cards-in-done)), and keeps the project's docs and decisions;
- it starts and continues the agents' runs, answers an agent's question when it is a fact it can check, and merges a pull request that QA passed, in a project where you allow it ([The Chief may merge](testing.md#the-chief-may-merge));
- it reads the files you added, and attaches one to a card or the project;
- it records a decision and its reasons on the project's Docs page (`record_decision`), and plans a card when the repository's AGENTS.md needs a line; it has no [memory](memory.md) of its own.

A Coordinator works only on its own project: what the team or another project needs goes back to the Chief, in its answer. What it asks you waits under [Waiting for you](#what-waits-for-you), with its project. Its answer comes into your chat by itself, with the cards it made under it.

## Team rules

Team rules are one short text per team with the working rules every Coordinator follows, such as which column new cards go to. They are at most 3,000 characters: a longer text is refused, with the reason.

- Every Coordinator of the team gets them with each turn, board check and look at an agent's question, under the heading "Team rules", after its role's instructions. The Chief gets every team's.
- A chat turn gets them in its message only when they changed since its session last had them, so the prompt cache holds.
- You edit them in Settings → Team, in one text box with its character count. The Chief changes them with `set_team_rules`; a Coordinator is refused, and so is a board check.
- At the first start with team rules, a team whose rules are empty gets them once: the section "## Team rules" of the first of its Coordinators' instructions that has one, word for word without its heading line; else the notes in `Standards/` (or `Chief/Archive/Standards/`), each under its title, within the limit; else nothing. Hersir changes no agent's instructions.
- A project's decisions stay in its decision records (`record_decision`), and what its agents need in its AGENTS.md.

## The chat

- **One chat:** you write in one chat with the Chief, and it goes on where you left it, also after a restart. The first time, that is the chat you wrote in last; when there is none, Hersir makes one, **Chat with the Chief**. The Chat page shows that chat, with a line where each day starts (**Today**, **Yesterday**, **3 Dec**) and the time with each message. What Claude hands the Chief from Claude Desktop goes in it too, with a small "From Claude Desktop" line over it ([Ask the Chief](claude-desktop.md#ask-the-chief)). Every other chat is an earlier chat, there to read. So are the chats of the Chief in a terminal, "Chief in the terminal", from the terminal app of 0.23.0 and 0.24.0.
- **What the Chief asks you** lands in that chat too: a question or an approval about one or more cards, from a board check for example, as a message of the Chief's labelled Question or Approval. It waits for you until you answer or dismiss it. It shows as a block in the chat where it was asked, with an accent line on its left; a Coordinator's asks show as blocks under its answer. Its head says Question or Approval, who asks, the title and the cards. Its ready answers are numbered rows, 1, 2 and 3, and the asker's pick says **Recommended**: a click on a row, or its number while a row has the focus, sends that answer, and **Type your own answer** makes your next message the answer. The oldest ask that waits slides up in a sheet above the text box, as in Claude, and is one line in the chat; it isn't under Waiting for you and the pill doesn't count it. Its rows work the same, and the chevron folds it. Ctrl+1, Ctrl+2 and on (Cmd+1 on macOS) send an answer from anywhere but a terminal, also while you type, and its rows show those keys; a number alone sends one while you aren't typing. It has no row to type in: as in T3 Code, while it is there the text box takes your own answer, saying "Type your own answer, or pick one above", and Send says **Send answer**. To write the Chief something else first, press **Hide for later** or ×. Once it no longer waits, the block folds to one line: "You answered: …", "You dismissed it", or "Closed by HT Coordinator: …" with why, as the Chief or a Coordinator closes its own ask once it no longer matters. A click on the line opens it again, to read. Its notification, and its block under [Waiting for you](#what-waits-for-you), open the chat at it. There a bar above the text box says what your next message answers, with up to three ready answers from the Chief: a click sends one as written. The Chief gets your answer together with what it asked and how those cards are now. × in the bar or on its block dismisses it, and the message stays in the chat. Asked again about the same cards, the new question takes the old one's place. A question that waited in a chat of its own, from before this, is moved to your one chat when Hersir starts.
- **More than plain answers:** the Chief can put a line under an answer that says what it means. When you may pick more than one, the rows have tick boxes: a click ticks an answer or takes the tick back, and **Send 2 answers** sends the ones ticked, joined by commas. With two to four questions at once, the block asks them one at a time, "Question 1 of 3" over the rows: a pick goes on to the next one (with tick boxes, **Next** does), **Back** goes back with your picks kept, and **Send answers** on the last one sends a line for each question. An answer can also have a preview, such as a piece of code or a sketch. It shows beside the rows, named over it: the preview of the answer you point at or move to, and before that the recommended one's. Where there is no room beside the rows, it goes under them. The keys pick as a click does. The bar above the text box offers no ready answers for tick boxes or several questions: you answer those on the block. In the phone app the block shows no lines under answers and no previews, and has no buttons for tick boxes or several questions: you type the answer.
- **Model and effort:** one trigger in the text box, beside Send, shows what the Chief answers on, like **Chief · C Opus 5.5**: the CLI's letter and the model; its tooltip adds the effort. A click opens a panel upward over the chat with a row per line, its switches all in sight: the coding CLIs by their letters (one that can't run that line is greyed with its reason, like "not signed in", "reads plain text only" or a Codex too old for the chat: its tooltip says why, and so does a line under the row when you click it), the model (with a search when the list is long, a text box for a CLI that lists none), and **Reasoning** with the efforts that model takes, when it takes any. The first row is the **Chief**'s. A change saves at once, as the Chief's line in Settings → Defaults ([Defaults](cli.md#defaults)), and the next message runs on it; another Claude Code account gets the conversation handed over. Tab moves between the switches, and Esc or a click outside closes the panel. An answer that hits a usage limit offers Answer on another account, which moves the Chief's line to that account. The hint for @ stays on the left of that row.
- **The Coordinators' model and effort:** the panel's **Coordinators** row sets what every project's Coordinator answers on, or says **mixed** when they differ; then its tooltip says how many run on which, like "28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High". A change saves at once, as the Coordinators' line in Settings → Defaults ([Defaults](cli.md#defaults)), and every Coordinator runs on it from its next turn, also one with a line of its own; one that is answering finishes on the line it started on. Under it is a row for each Coordinator the Projects tab lists, like **HT Coordinator**: a change there is for that Coordinator only, from its next turn, and **Default** puts it back on the Coordinators' line. These rows aren't in the phone app.
- **For one request:** each project you name with @ in the text box gets a row under **This request** with what its agents run on. A change there holds only for the cards this message makes in that project. The trigger then ends with **· 1 change** in the accent colour (**· 2 changes** for two), and **Back to the project's default** undoes it.
- **A Coordinator's conversation,** in its tab beside the chat or on its project's Coordinator tab, has the same text box: + for files or a link, the hint for @, Send and Stop, and what you type and add stays there until you send it, apart from the Chief's and each other Coordinator's. A file you add goes to that Coordinator with your message. Its pill shows what that Coordinator answers on, like **C Opus 5.5 · Max**. A pick changes only that Coordinator, from its next turn; the first choice, **Default · Opus 5.5 · Max**, puts it back on the Coordinators' line in Settings → Defaults.
- **A queue:** a message you send while the Chief answers goes into that answer at once, as in Claude Code, and shows in the chat: the Chief reads it at its next step, and the text box says so ("Message the Chief. It reads it at its next step"). One the answer ended before reading goes as the next answer by itself. A message from Claude Desktop, one sent while the Chief answers Claude Desktop (that answer has Claude Desktop's limits), or one sent before the answer's Claude Code has started, waits in a queue instead, and those go together when the answer is done. After a stopped or failed answer, queued messages and one the Chief didn't read wait in the queue for Send now. A Coordinator's conversation works the same way.
- **While the Chief answers,** a quiet line under its answer says what it does and for how long, counting every second: "Starting Claude Code", "Thinking", "Writing", "Running" and the tool, "Compacting the conversation", "Waiting for your OK below" (its Claude Code asks you something under [Waiting for you](#what-waits-for-you)) or "The API is busy, trying again". Once the answer has had more than one step, the line adds how long the whole answer took, like "Running Bash · 8 s · 1 min 3 s in all". A Coordinator's conversation has the same line.
- **An answer's steps:** the tools the Chief called for an answer fold into one quiet line where the first call was, like "3 steps". While the Chief answers, the line is open, with a row for each call; once the answer is written it folds, and a click opens it again. A call that was refused, or one that waits for your OK, stays in sight as a row of its own. A Coordinator's conversation folds its steps the same way.
- **After Stop:** where the answer ended, a quiet row with a stop sign says "Stopped by you", under what the Chief had written so far. While that row is the chat's last word and the text box is empty, Send says **Resume**: it sends "Continue where you stopped." as your message, and the Chief goes on. After Hersir quit mid-answer, the row says "Stopped because Hersir quit." and Resume works the same. A Coordinator's conversation has the same row and button.
- **A Coordinator at work** on what the Chief handed it has no such line in your chat: its own conversation, the side panel and the status bar show it working, and its answer comes into the chat by itself.
- **Scroll up while it answers:** the chat follows the answer only while you are at its end. Scroll up to read, and it stays where you are; **Jump to the latest**, the round button above the text box, goes back to the end and follows again.
- **The status bar** on top of the chat has a chip for each project that works or waits for you: its dot, its name, and how long it has run and how many cards (like "12 min · 3 cards"), or "asks", "1 card on hold" or "2 to review". One that asks comes first, in amber; the idle ones fold into "+2 idle" at the end, and with nothing going on it says "4 projects · all idle". A chip's tooltip also names the account, model and effort it runs on. A click on a chip opens that project in the side panel's Projects tab, beside the chat.
- **What moved, by itself:** when you haven't written in the chat for 30 minutes and something moved on the boards since, a beat of the Chief's heartbeat posts "What moved on the boards since 14:05.", with a block per project: what runs, what waits for you, what is on hold and what finished. A row opens its card beside the chat, and Open on the board opens that project's board. It needs at least 3 cards to show, and comes again only after you wrote, or after 5 more cards changed column. Hersir writes it in code, so it spends nothing, and the Chief's session doesn't hear it.
- **Earlier chats:** every chat besides your one chat is an earlier chat, and **Search**, below, finds what was written in them. A message found there opens its chat to read, at that message, under the line "An earlier chat. Read only.", with **Back to the chat** beside it: it has no text box, and calls of the Chief that wait for your OK there still have Approve and Discard. No chat is hidden or deleted.
- **Search:** the search icon in the chat's top bar, or Ctrl+K (Cmd+K on macOS) on any page, looks through every message you and the Chief wrote, in your chat and in earlier chats, also those the chat hasn't loaded, and through cards, pull requests and files; under Everything also your projects, clients and Memory notes. The chips narrow it to Messages, Cards, Pull requests or Files, each with how many it found, and All projects to one project. Hits come in groups, with the words that match marked: a message with who wrote it and when, a card with its column, a pull request with its state. ↑ and ↓ move, Enter on a message shows it in its chat, marked, with the messages before it loaded when it is further up, Enter on a card or a pull request opens the card in a Card tab beside the chat, and Esc closes the search.
- **A long chat** opens and scrolls like a short one: only the messages in sight, and a few around them, are on the page. So the window's Find (Ctrl+F) only finds words in those; **Search** finds a message further up or down. It opens with its newest 100 messages: **Show earlier messages** at the top, or scrolling up to the top, adds the 100 before them, and what you were reading stays where it was. Going back to one of the last 5 chats you opened shows its messages at once, then what changed since; on another computer's workspace too ([Remote](../remote.md#a-long-chat)).
- **The turn map:** left of the chat, a short dash stands for each message you sent, and the dash of the part in view is brighter. Resting the pointer on a dash, or tabbing to it, shows your message and the start of the answer to it; a click goes there. The dashes cover the messages the chat has loaded, so the earliest show once you scroll up to them. It shows once you have sent two messages, and not on a phone.
- **A fresh start now and then:** the chat stays one chat, but the Chief doesn't keep one session for ever. A message 12 hours after its last answer, or after an answer that filled more than 60% of the model's context, starts a new session with a short hand-over: the last 20 messages, what waits for you and the cards that run. The chat shows one quiet line, "The Chief started fresh here". Today's date and the Chief's Memory go with your message only when they changed, so the Chief's rules stay the same from message to message and Claude Code's prompt cache keeps working. An answer's details (the Chief's runs) say how much of its input came from that cache, like "80% from cache".
- **The text box** is taller while it is empty, as in Claude. At its foot, inside the box, is one row: + on the left, Send on the right (Stop beside Send while the Chief answers). Under the box is one more row: the hint for @ on the left, **Chief · …** on the right.
- **Files:** + at the bottom left of the text box adds files to a message (Add files, or drop them on the Chat page) or links an item. An image on the clipboard, such as a screenshot, pasted into the text box (Ctrl+V, Cmd+V on macOS) is added as a file too, `pasted-image-<date>_<time>.png`; a paste with text pastes the text, as before. What you type, and the files you add, stay in the text box until you send them, also when you go to another page and after a restart. A message's files are kept with it; the Chief reads a copy of each in its own folder ([Files it reads as text](#files-it-reads-as-text)), also an image, and hands them on with a request, so the project's Coordinator can read them and attach one to a card or the project. Word, Excel, PowerPoint, OpenDocument and RTF files also get a text copy for the Chief, with headings, lists and tables as Markdown. Pages, Keynote, Numbers, .doc and .ppt files get a PDF copy instead, when LibreOffice is installed.
- **A terminal beside the chat:** **New terminal**, under + in the side panel's header, starts a terminal in a folder you pick, in the side panel on the right of the conversation, so you can run the commands the Chief asks for without leaving the chat. Each chat keeps its own, and the tool strip on the window's right edge shows or hides them ([Terminals in the Chat](editor-and-terminal.md#in-the-chat)).
- **Cards beside the chat:** a click on a card's chip in the chat (GA-259) opens the card in a Card tab in the side panel, or shows its tab when it is open already; Ctrl+click (Cmd+click on macOS) opens the card's page instead. On the Chat page the chip's hover card says **Click to open beside the chat**. An earlier chat the Chief started about cards (a board check's question, before those came in your one chat) opens them as Card tabs the first time you open it, the first one shown; once you close them or hide the side panel, the chat opens as you left it, also after a restart. See [Cards beside the chat](#cards-beside-the-chat).
- **Open in terminal under an answer:** when the Chief asks you to run commands (in code after Run, or in a sh code block), **Open in terminal** shows under its answer, with the folder the answer names, such as `~/Herd/shop`: a project's folder or a folder in your Editor folders, also when it names a folder or a file inside one. A click opens a terminal in that folder beside the chat; a second click shows the same one while it waits for a command. An answer that names no such folder has Open in terminal…, which asks for the folder. It never types or runs anything for you: the terminal starts in the folder and waits for you.
- **File names in an answer:** a file the Chief names in code, like `src/api.ts` or `src/api.ts:12`, is a link with a file icon when it is a file in the chat project's folder or one of your Editor folders. A click opens it in an Editor tab beside the chat, at that line when it names one. A name Hersir can't find there stays plain code.
- **Under a message:** resting the pointer on an answer, or on one of your messages, shows a row of buttons under it. **Copy** puts its text on the clipboard. **Reply**, under an answer, puts its start in the text box as a quote, above what you typed. **Edit**, under your message, puts it in the text box, after what you typed, to change. What you send then goes at the end of the chat, and the old message stays where it was: its first line, for the Chief, says which message it replaces, and the chat shows it with "Edited" above it. While you edit, a line above the text box says so; its X makes what you send a plain message. Earlier chats and a Coordinator's conversation have Copy only.

## What waits for you

Everything that needs you waits under **Waiting for you**, the oldest first: the Chief's questions, calls that wait for your OK, commands to run, held cards and cards to review. On a computer it floats in the bottom right corner of your chat with the Chief, so the conversation stays in sight. On top is the pill: how many wait ("3 waiting for you"), where you are ("1 of 3"), and up and down. Under it the block you are at is open, with its buttons, and each of the others is a row with its title, its card and the first words of its text; a click on a row opens its block. The pill's last button folds it all to the pill, and opens it again. It is as wide as the room beside the chat, from 300 to 360 pixels, and starts folded when the window leaves less, so then it covers the chat only once you open it. It also folds to the pill while the sheet above the text box holds what Claude Code asks before a tool runs, so one thing with buttons is in front of you. In the phone app it is a place of its own, and waits at the end of the chat too, every block open, with no pill above the text box.

1. **From the Chief:** what it asks you in your chat with it, labelled Question or Approval, as the same block as in the chat, with its ready answers as numbered rows, Type your own answer and × to dismiss it ([The chat](#the-chat)). What a Coordinator asks shows the same way. The asks under the chat's last answer don't show here again: the pill still counts them, and up and down go to them in the chat. And each call that waits for your OK, with Discard and Approve ([Approve with one click](#approve-with-one-click)). What its Claude Code, or a Coordinator's, asks before a tool runs isn't listed here: the answer waits on it, so it is the sheet above the text box, before any question, with Deny, Always allow and Allow, and the pill doesn't count it ([Your own Claude Code setup](#your-own-claude-code-setup)).
2. **Run this for me:** a card whose agent asks you to run commands for it, with the commands, Copy, Open in terminal and Done, continue.
3. **Cards that need you:** a card on hold, with why and Clear hold. The cards waiting for your review are one block, **Ready for review**, with how many ("3 cards"), where the oldest of them would be. It has a row per card, the oldest first, and after five rows "and 2 more". A row's title opens the card beside the chat (Ctrl+click or Cmd+click its page), and its **#459**, with GitHub's or Bitbucket's icon, opens the pull request. Then come the card's identifier, "branch → base", its checks or QA's verdict, **Conflicts** when it has conflicts with its base, the lines and files, and the screenshots. On the right are Send back, which opens a comment field under the row, and **Merge**. Merge is off, and says why, while the pull request has conflicts or its checks failed. On Bitbucket the row has **Open on Bitbucket** in Merge's place: Hersir merges on GitHub only. A card without a pull request says "No pull request", with Open card and Send back. The pill counts each card, and up and down step to the block once. Hide for later hides the whole block; a card that reaches Review later shows it again. A card in Review waits for you unless another person reviews it, so a card the Chief or a Coordinator made waits for you too. It waits while its pull request is open, or when it has none: once Hersir's pull request check sees it merged or closed, the card no longer waits and leaves the block, also while it is still in Review. A card in Deploy doesn't wait here: you deploy from the board.

Under its text each block has one row. On the left are the cards it is about, each as a chip with its open pull request: a click on a chip opens the card beside the chat, Ctrl+click (Cmd+click on macOS) its page, and **Pull request #316** opens it on GitHub or Bitbucket. Hersir fills these in from the cards themselves, whoever asks. On the right are its buttons, the main one last. A question or an approval in the chat has the same links under it.

A block you dealt with leaves; for a card a line stays in the chat, such as "You merged API-41". A merge by the Chief or a Coordinator leaves a line too, such as "HT Coordinator merged HT-61 · #459", and so does one made on GitHub or Bitbucket: "HT-61 was merged on GitHub · #459". In such a line the card is a chip that opens it beside the chat, and **#459** opens the pull request.

**Hide for later** in a block's head takes it out of Waiting for you. It still waits, and the pill still counts it. While one or more are hidden, the pill has **Show 2 hidden**, which shows them again in their place and goes to the first of them; up and down go through the blocks that show. A hidden block stays hidden after a restart, until you show it again or it no longer waits; a card to review stays hidden until it leaves Review or its pull request is merged or closed. Something new that waits always shows, also about the same card. The notification of a question from the Chief, or from an agent before a tool runs, opens the chat at it and shows it again; a card's notification opens the card.

### Why a card is on hold

- **Blocked:** a start that couldn't work ([When agents start](board.md#when-agents-start)), or a push that failed ([Hersir pushes after every run](testing.md#hersir-pushes-after-every-run)).
- **Stalled:** a run that ended twice without its result line ([One nudge](board.md#one-nudge)), or three runs that ended without a result, for example ones that failed or hit a limit.
- **Needs a decision:** an agent asked a question, or QA sent the card back three times. When it can, the card's project's Coordinator looks at an agent's question before you and brings you only what it can't answer; otherwise the question comes straight to you ([Agents ask the Chief first](#agents-ask-the-chief-first)).
- **Waiting for your OK:** the Chief put the card in an Auto column, or changed it there, after it used a tool from outside Hersir ([docs/agent-tools.md](../agent-tools.md#safety-rules)).

Dragging a held card back to To do or In progress takes the hold off.

### Run this for me

An agent that needs a command it may not run (sudo, an install, a command its list refuses) asks you for it. It ends with `needs_decision` and names the commands in `run_for_me` on its result line:

```
HERSIR_RESULT: {"outcome":"needs_decision","summary":"…","issues":[],"run_for_me":["sudo pacman -S libayatana-appindicator"]}
```

Older result lines still work, also ones that start with `GIZAI_RESULT:`, the line's name before. "How this run works" and the role instructions tell agents how to ask.

An agent starts a command that needs a folder with a `cd` to its full path, and sends output it must read afterwards to a file in its worktree outside `.gizai-tmp`, because Hersir empties that folder when a run starts and when it ends.

1. The card goes on hold and waits for you in the chat, and on its Run panel: each command exactly as written, with a copy button. When your shell isn't bash, zsh or sh, such as fish, each shows and copies wrapped in `bash -c '…'`, so it works when you paste it.
2. Run the commands in a terminal and press **Done, continue**.
3. The run continues with your note that the commands were run, also saved on the card, so the agent checks that they worked and carries on.

The commands still show when Hersir's push after that run failed.

### Notifications

Hersir sends a desktop notification when:

- a card goes on hold;
- a card waits for your review;
- the Chief asks you something in your chat with it (a question or an approval), or waits for your OK on a call it couldn't make after a tool from outside Hersir;
- the Chief answered while the Hersir window was hidden or in the background.

Each kind has a switch in Settings → Notifications, all on by default. Clicking a notification while it shows opens the card or the chat, where the desktop's notifications support it (Omarchy's do). Otherwise Open Hersir in the tray brings the window back ([The window and the tray](../settings.md#the-window-and-the-tray)).

## Link anything with @

@ in the chat and in every Markdown text box links a task, project, client, agent, person or doc.

- Only @ lists the kinds, `@task.` (and the others) one kind, and typing searches by ID, key or name.
- `@task.` shows the tasks under a heading per column, in the board's order.
- The link shows as a chip with the item's name, which opens the item (Ctrl+click while you edit).

## Approve with one click

When an answer of the Chief's used a tool from outside Hersir (an MCP server, the web, the browser), what that tool returned could steer the rest of that answer. So for the rest of that answer, what the Chief does waits for your Approve. It counts per answer, not per chat: the next answer starts clean, also in your one chat ([The chat](#the-chat)), which a mark per chat would keep waiting for your Approve for ever. Say an answer searches the web and then adds a card to To do with `create_task`: the card waits for your OK. Your next message gets an answer that uses only Hersir's tools: nothing waits. The chat adds no note when an answer uses such a tool, and no line above the text box: what waits shows under [Waiting for you](#what-waits-for-you) and under the answer, which says why, like "This answer used `<tool>`, a tool from outside Hersir, so Hersir didn't run this.", with the tool in words, like search on the otus server or fetching a web page.

A tool the Chief doesn't have marks nothing. A chat answer has the tools your own Claude Code setup gives it ([Your own Claude Code setup](#your-own-claude-code-setup)), as Claude Code lists them when it starts. When the Chief calls any other tool, Claude Code refuses the call without running it ("No such tool available"), so nothing came in from outside: the answer isn't marked. Read, Glob, Grep and TodoWrite never mark an answer. A tool that asks you first marks it when the Chief calls it, also when you then deny it.

The Chief's calls that wait start or continue runs, change agents or columns, attach a file, update a linked folder, save to memory, merge a pull request, archive cards, comment on a card, change a card's title, description, acceptance criteria, assignee or the cards it builds on (in a column that isn't Auto; in an Auto column the card waits on hold instead, [below](#cards-that-wait-for-your-ok)), give a card's hold a new reason, change a project's repository, folder, main branch or goal, or add a project with any of those. A change to a project's name, colour, status, client or Test runs at once applies at once, and so do a new project without them and restoring archived cards, which only undoes an archive. When the Chief asks you something after such a tool, the question runs and marks nothing: your reply starts a new answer. When it hands work to a project's Coordinator after such a tool (`hand_to_coordinator`), the request carries the tool: the Coordinator's answer to it starts marked, as the request could carry what the tool returned. Each call that waits shows under [Waiting for you](#what-waits-for-you), and under the answer that tried it:

- with a line about what it does and a preview: a note's new text and what changes, the card and agent, the settings that change, the file and where it goes, the comment's text, each field of a card or project that changes, old and new, and the cards an archive takes, like "Archive 683 cards in Done" (one card: "Archive GA-12"), with the ones it would skip and why;
- with **Approve** and **Discard**, and **Approve all** when there are several.

The Chief's tool line says what happened to each call: one that worked reads as before, like "Changed task DU-37"; one that waits for you reads "Waiting for your OK: add to note Chief/Notes"; one that was refused reads "Couldn't change task DU-37", with the reason under it.

Approve runs exactly that call once, with every other rule in force; it isn't kept again, and a card it changes doesn't go on hold. Discard runs nothing. The chat notes what happened and the Chief hears it in its next answer. Approving doesn't start a new answer: once nothing waits and the Chief isn't answering, a last note says its answer is done, so send a message to go on. Until you decide, the chat waits for you under [Waiting for you](#what-waits-for-you), also after a restart.

The same holds in each project's Coordinator's conversation: a call of the Coordinator's waits for your Approve only when the same answer of that Coordinator used a tool from outside Hersir before it, or answers such a request from the Chief. Its next answer starts clean. The call shows under Waiting for you with its project's key, like "HT's Coordinator waits for your OK", with Approve and Discard; once nothing of its waits any more, the Coordinator goes on, and its answer comes into your chat.

Tools that only read never wait, and an answer that used no tool from outside Hersir works as before. With the Chief's tools from outside Hersir on Auto, nothing waits for such a tool in any answer ([Auto](#auto)).

No change to an agent waits for your Approve by itself any more (HT-21): Hersir has no tool rules of its own, so a move to Codex saves at once, and a permission mode or allowed commands are refused at once: "Hersir has no tool rules of its own. Set them in your CLI." ([What Hersir still sets for a run](tools.md#what-hersir-still-sets-for-a-run), [the details](../agent-tools.md#safety-rules)).

### Sources you trust

There is no choice per source any more: one switch decides for all of them ([Auto](#auto)). An MCP server, the browser or Web that you set to **Allow** before counts like any other source now: after the Chief uses it, the rest of that answer waits for your Approve, unless Auto is on. The Chief's agent form has no Tools section any more, so nothing shows **After the Chief uses it:** for them: the Chief's MCP servers and web tools are your CLI's own now. Hersir keeps the old choices as they were saved, and nothing reads them.

#### Auto

The Chief's agent form has one switch for its tools from outside Hersir (GA-418): **After the Chief uses a tool from outside Hersir:** with **Ask for my OK** or **Auto**. Ask for my OK is the default, also for a Chief saved before this switch existed: everything works as above, and the form says under it "What the Chief does after such a tool waits for your OK, until its answer ends." The Coordinators follow the same switch. Only the agent form changes it: the Chief can't, from chat (`update_agent` or `create_agent` with `outside_auto` or `outsideAuto` is refused, and nothing changes). Other agents' forms don't show it.

Under **Auto** the form warns: "Nothing waits for your OK: what the Chief does runs at once in every chat, also after it used the web, the browser or an MCP server. What they return could steer the Chief." Choose it only when you trust every source the Chief has, like MCP servers you picked yourself. With Auto:

- No answer waits for your OK because of a tool from outside Hersir, the Chief's nor a Coordinator's. The calls that would wait (above) run at once, with every other rule in force, and no card goes on the hold "Waiting for your OK" ([below](#cards-that-wait-for-your-ok)).
- The prompts of the Chief and the Coordinators leave out their line on tools from outside Hersir, and the tools' answers no longer say a new card waits on hold for your OK.
- No "The Chief waits for your OK" comes for these, on the desktop or on your phone: nothing waits.

What stays the same with Auto:

- Calls that already wait for your Approve, and cards already on the hold that waits for your OK, wait until you decide: **Approve** and **Discard** work as before, nothing that waits runs by itself, and only you take those holds off.
- Claude Desktop works as before (its own Allow prompt is the check), and so do board checks, which use no tool from outside Hersir.
- Every other rule.

**Back to Ask for my OK**, an answer under way that used such a tool waits again from its next call.

### Cards that wait for your OK

In an answer that used a tool from outside Hersir, a card the Chief puts in an Auto column (its agents pick it up by themselves), or whose title, description, acceptance criteria, assignee or cards it builds on it changes there, is saved on hold: "Waiting for your OK: the Chief put this card here after using `<tool>`, a tool from outside Hersir. Check it, then take it off hold." No agent starts it.

Under the Chief's answer, **Waiting for your OK** lists the cards that answer put on that hold, while they are on it: the card (a click opens it beside the chat), its column and **OK**, which takes the hold off as Clear hold on the card does, so its column's agents can start it. **Approve all** shows when two or more things wait there: it runs the answer's waiting calls, then takes its cards' holds off. A card whose hold went (taken off on the card, moved by hand, another hold) leaves the list at once. It stays out when another answer puts it on that hold again later: then it shows under that answer. The Chief tells you so too: the tool's result says you can OK the card under its answer or on the card, and that it shouldn't try to take the hold off itself.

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
- `create_project` takes `team` (the first team when left out). `update_project` with `team` moves the project and all its cards, as the project form does, with the same refusal while one of its cards has a run live or starting. A board check never moves a project, and neither does an answer that used a tool from outside Hersir.
- `get_project` and `list_projects` show each project's team.

## Archiving cards in Done

Ask the Chief in a chat, like "Archive Done", and it archives the cards in Done, as the board's Archive all does ([Many cards at once](board.md#many-cards-at-once)). Archived cards leave the board and every list, and keep their ID, comments, runs and branch; the bin on the Tasks page keeps them.

- `archive_tasks` takes `tasks`, the cards' identifiers like `["GA-12"]`, or `all_done: true` for every card in the team's Done column, with `project` for only that project's cards. Exactly one of the two: neither or both is refused with why, and nothing is archived. With more than one team and no project, `all_done` needs `team`, as `add_column` does.
- A card outside Done, one already archived and one an agent is working on are skipped with why; the others are archived, in one go.
- Its answer says how many it archived and names them, at most 50 with `more` for the rest, and every skipped card with its reason: `{"ok": true, "done": "archived", "archived": 683, "tasks": ["GA-12", …], "more": 633, "skipped": [{"task": "GA-303", "reason": "An agent is working on this card"}]}`.
- `restore_tasks` takes `tasks`, the archived cards' identifiers, and puts them back at the bottom of their Done column, as they were. A card that isn't archived is skipped: "GA-12 isn't archived".
- `list_tasks` with `archived: true` lists the archived cards, and `get_task` finds one by its identifier.
- A board check never archives or restores cards: it asks you in the chat instead. In an answer that used a tool from outside Hersir, an archive waits for your Approve ([Approve with one click](#approve-with-one-click)); a restore runs at once.

## How long cards took

The Chief estimates a new card from how long similar cards really took: the agents' time and tokens, counted as on the project's Time tracking tab (GA-331). Each start, Continue and nudge is a run. A run counts from its start to its end, up to now while it works; a run cut off when Hersir closed counts at most the run time limit (Settings → Runs). The chats with the Chief and the Coordinators, and the Coordinators' board checks, have no card, so they count nowhere.

- `get_task` gives the card `agent_time`, over all its runs: `{"runs": 4, "minutes": 95, "working_now": false, "input_tokens": 12345678, "output_tokens": 234567}`. Each of its latest 5 runs has `minutes` (null for a run that never started) and `tokens` (input and output).
- `list_tasks` gives every card `agent_minutes` and `tokens` (0 for a card without runs), also with `archived: true`.
- `get_project` gives `time_tracking`: `cards_with_runs`, and the runs, agent minutes and tokens over all its cards, archived ones too. Its `done_cards` counts the cards in Done that had runs, with the median and 90th percentile of their agent minutes (null when there are none).

Minutes are whole minutes, rounded. Input tokens include the cache.

## The board check

Hersir looks at the boards every minute, in code: no model runs and nothing is spent. It looks for answered questions, held and stuck cards, and cards no agent will start.

When a project has something new, Hersir wakes that project's Coordinator for a board check, in the Coordinator's own conversation. It waits until the project's board has been quiet for 2 minutes, and starts at most 10 minutes after the first change, so a burst of changes goes in one check. A project with nothing new gets no check.

CI that still runs wakes no one. While the checks on a card's pull request in Review run, the pull request check follows them, and the card isn't offered for a merge. Once they have ended, passed, failed or cancelled, the card's activity says so, and the Coordinator gets one check that says how they ended and which check failed. A check's message starts with what changed since the Coordinator's last check, and says the rest of the board is as it was.

What goes on by itself wakes no one: a run that moves a card on, QA sending a card back to its builder, a merge on GitHub, a hold taken off, a card moved to another column. The next check lists these with what changed.

When a project has open findings, or a card QA passed whose CI has run for 2 hours, and its Coordinator has had no check for 2 hours, it gets one quiet safety check. A job that waits for a runner counts as running until GitHub cancels it. Saying nothing is fine there.

The Coordinator gets its agents going again (Continue or Run), and asks you what it can't decide, labelled Question or Approval: one for each card that needs you ([The chat](#the-chat)). A check posts in your chat with the Chief only when it did something or something waits for you. What it asks you waits under Waiting for you too, with its project ([What waits for you](#what-waits-for-you)), until you answer or dismiss it. You can also answer on the card.

A merge that GitHub refuses puts the card on hold, with GitHub's words: a merge conflict, or blocked for another refusal, like a branch rule. The hold comes off when the pull request is merged after all.

The pull request check puts a card in Review on hold for a merge conflict too, when its pull request conflicts with the main branch, and takes that hold off once GitHub says the pull request can merge again. The project's Coordinator sends a card held for a merge conflict back to QA without asking you: QA merges the main branch in, fixes the conflicts, runs the tests of the part they touch and pushes. It asks you only when a conflict needs a product choice. Until then the card waits for your review as before, with no notification that it is on hold.

Settings → Runs has the board watch (HT-49):

- **Coordinators watch their boards**, on by default: Hersir wakes a project's Coordinator when something happens on its board.
- **The Chief's heartbeat**, under it: every N minutes the Chief looks across the boards for anything stuck. The minutes go from 5 to 1440; empty turns it off. It can't be changed while the switch above is off. The Chief's `update_agent` with `board_check_minutes` sets it too; `create_agent` refuses it.

## The Chief's heartbeat

The heartbeat runs next to the Coordinators' wake-ups, not instead of them. At each beat Hersir looks in code across all boards and Coordinators for anything stuck: a Coordinator that doesn't take what it was woken for, or a card that stands still, like a run stopped part way that nobody continued or a hold nobody took off. What waits for you, and a card that waits for the cards it builds on, is never stuck.

The Chief gets a short turn only when something new is stuck: it hands a stuck card to its project's Coordinator, or tells you. With nothing new there is no turn and nothing is spent. A beat also posts what moved on the boards in a quiet chat ([The chat](#the-chat)).

## Agents ask the Chief first

An agent that ends its run asking for a decision (`needs_decision`) asks its project's Coordinator before you. Settings → Runs → Ask the Chief first switches this; it is on by default. A card whose project has no Coordinator asks the Chief, and a card of an archived project asks you.

- The card stays on hold but doesn't wait for you yet: "With HT Coordinator" on the card, and the badge Coordinator on the board and in the list ("With the Chief" and Chief when the Chief has it).
- A short run of the Coordinator, in its own conversation, reads the question, and looks at the card, the project's docs and its copy of the project's code.
- When that settles a fact, it answers with a comment on the card. The agent's session continues with that answer as its Continue note. The answer stays on the card and isn't kept in memory: a lasting rule in it goes to the repository's AGENTS.md through a card, or to a decision record.
- Or it asks you: a comment "Needs `<you>`: why, the options, my advice", and the card waits for you in the chat with "HT Coordinator escalated to you: why" ("Chief escalated to you: why" when the Chief asked).

Money, scope, deadlines, client messages, security, deleting and anything it can't find always come to you. So does any error, timeout or run without an answer. At most one try per question and two per card, and the question right after the Coordinator's answer comes to you.

Run this for me requests and failed pushes skip the Coordinator. When you answer a question it escalated, your answer stays on the card. The Runs tab shows who answered and what its look cost, on its budget: "HT Coordinator's look".

More: [docs/memory.md](../memory.md#agents-ask-the-chief-first-ga-70).

## Copies of your code

Hersir keeps a read-only copy of each active project's code: `<data dir>/code/<KEY>`, a worktree without a branch, at the commit a new card starts from. Your own checkouts are never passed to a chat.

- **A Coordinator** reads its own project's copy, refreshed before each of its answers ([The Coordinators](#the-coordinators)).
- **The Chief's chat** reads no copy and no folder: its answers get no `--add-dir`, and its prompt names neither, so it hands code questions to the project's Coordinator. Its answer doesn't wait for the copies: they are refreshed in the background.
- **A Coordinator's board check** and **its look at an agent's question** read its own project's copy as it is, without waiting for a refresh. **The Chief's look at a question** from a project without a Coordinator reads the copies as they are.

## Files it reads as text

Claude Code's Read opens text, PDFs and images, but not Word, Excel or PowerPoint files. So beside its copy of such a file (`<data dir>/lead/files/<file id>/<name>`) Hersir writes a readable copy, `<name>.md`: the file's text as Markdown, which starts with "Text of `<name>`, made by Hersir for reading: layout and pictures are left out." (GA-310). A file added to a message is named with `(to read: <path>)`, and get_client, get_project and get_task give it `readable_path`. The Chief reads that one, and so does a Coordinator it hands the file to; attach_file, a Coordinator's tool, still takes the file's own copy.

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

Each of the Chief's answers has a time and a tool-call limit, and so do each Coordinator's answers, its board checks and its looks at an agent's question. Set them in Settings → Runs: Minutes and Tool calls per chat answer, 15 and 60 unless you change them (5 to 240 minutes, 20 to 500 tool calls).

A change counts from the next answer, and an answer that stops at a limit says which one. Time that only waits for a background job doesn't count.

## Background jobs

On Claude Code, the Chief and the Coordinators can start a command that goes on in the background, such as a long build. Their answer is done when its text is done, also while that job still runs:

- your next message, or a request the Chief hands on, goes into the same session right away, as a new answer with its own time and tool calls, and the job goes on;
- when the job ends, they may write a new answer about it. A Coordinator's goes to the main chat too when the job came from a request the Chief handed on;
- when your message can't go into that session (you changed Runs on, say, or it doesn't react within 10 seconds), Hersir stops the job and answers in a resumed session. The chat says "The background job was stopped to answer your message.";
- a job can run for at most 4 hours after the last answer. Then Hersir stops it, and the chat says so.

While a job runs, a quiet row at the end of its conversation says what it is and for how long, like "Background job: Watch CI · 12 min", with **Stop job**, which ends that job. With more than three jobs, "and 2 more" opens the rest. A Coordinator's conversation shows its own jobs, and the rows are on your phone and at app.hersir.dev too.

Stop during an answer also ends the jobs that answer's session runs. Quitting Hersir ends them too.

## Cards beside the chat

A Card tab is for reading and checking a card without leaving the chat. Top to bottom: the card's status (with its hold), its id and project, its title; on a card in Review its pull request and QA's verdict first (the QA Agent's hand-over; a click opens its comment on the card's page); then its column, its hold and the reason (a long reason shows its end and **Read in comments**, which opens the card's page on its Comments tab at the comment that holds the reason, or at the top of its comments when none does; the Card tab stays open beside the chat), **Clear hold** on every hold, which takes the hold off as Clear hold on the card's page does (an error shows under it, and the hold stays), who it is assigned to and its labels; the description (folded after 4 lines, **Show more**), the acceptance criteria (**2 of 6** checked, the first 3, then **Show all 6**), the latest 2 comments (**Show all**) and the latest 3 runs (a click opens the run on the card's page). It stays up to date while the card changes.

Its foot has **Comment** (the foot becomes the comment box: Ctrl+Enter or Comment posts it, Esc or Cancel closes it), **Run** or **Continue** where the card's page has them (not on a card in Review or Done), and **Move to**, which moves the card to the bottom of the column you pick. **Own page** in the side panel's header opens the card's page, and its tab closes. A card that was archived, or is gone, keeps its tab, which says so.

The tool strip shows the Card icon with how many cards are open; a click or Alt+4 (Option+4 on macOS) shows or hides them, and its right-click menu has **Close all**. Ctrl+W (Cmd+W) closes the shown Card tab.

## Read more

- [Memory](memory.md): the notes the Chief keeps.
- [docs/agent-tools.md](../agent-tools.md): the Chief's safety rules and how it merges pull requests.
- [docs/memory.md](../memory.md): the Chief's memory tools.
