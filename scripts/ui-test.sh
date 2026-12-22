#!/usr/bin/env bash
# UI tests in a HEADLESS cage against a fresh copy of the demo data (.devdata/demo):
#  1. board: drags a To do card into In progress with pointer events; checks the database.
#  2. task page: opens the description editor, types, saves with Ctrl+Enter; checks the database. GA-41: in the editor
#     @ lists the kinds and @task. only tasks; ↓, Escape (closes only the picker), Enter and a click link a task and a
#     project without closing the edit box; @zzqq stays a mention; the saved links show as chips and one opens its project.
#  3. doc page: saves with Ctrl+S, then forces a conflict and keeps our text.
#  4. team page (GA-53): Design first and one empty spot per branch; the Development spot opens the agent form with its
#     role and no wake-up; picking a role fills in its instructions (GA-63), and the form has no permission mode or
#     allowed commands, nor does the saved agent (HT-21),
#     and the agent lands on To do and In progress; its card dragged from the chart onto Testing (and
#     not onto Review), "+ Agent" and ×; Manual and Auto; the next column
#     and the backend's refusals (a link to itself, Auto without a next column); Review; Add column; dragging a column by
#     its grip; the bins of the last Backlog and Done; the removal confirm and removing a column; a new label, a name in use
#     and removing a label; a new branch with its empty spot, removed again; "New label…" in Properties.
#  5. agent run: Run on a task with the fake Claude Code, watch it live, Stop, Run again → card in Testing.
#  6. chat: set up the Chief from the Chat page (HT-49: its form has only the basics), send a message; the fake Claude Code
#     calls Hersir's create_task through the real hersir-mcp shim and socket, which the Chief may no longer call (HT-46: a
#     project's Coordinator makes cards): the tool card shows it refused and no card is made. Then HT-65's pill under
#     the text box: its popover lists the CLIs (Codex disabled, with why), the models with a search and Show more, and Reasoning;
#     Medium on Claude Code 2 saves the Chief's line there; while a slow answer is written, Enter queues a message, which
#     shows as queued and goes by itself when the answer is done, on Claude Code 2.
#     GA-41: + opens upward with Add files and Link an item, which opens the @ picker above the text box; Enter links a
#     task without sending and the sent message shows it as a chip; Tauri's drag-and-drop events (sent through its event
#     system: a real OS drop can't be made headless) show the drop state and add a file (a folder is refused), which is
#     sent and shown; the text box stops growing at 200 px; while the Team Lead is paused, + and drops are off; after
#     reopening the chat the chip and the file are still there; the chip opens the task in a Card tab beside the chat
#     (GA-297), and Ctrl+click (Cmd+click on macOS) opens its page.
#  7. usage (GA-33): Usage in the sidebar's Company section above Team. GA-62: it opens on the Subscription tab, a block
#     per coding CLI entry (Claude Code, Claude Code 2, Codex, OpenCode) with prep_usage's limits (HT-98: a Claude Code
#     account's weekly and Fable limits, no session limit, and no agents or chats under a block; HT-67: the sidebar's
#     foot has Memory after Usage).
#     Then the Total, Agents and Projects tabs and the period
#     switch against prep_usage's runs (an unknown cost, a chat turn, a run 20 days ago), and the tabs agree; then the
#     Projects list's AI usage column, sorted by its header.
#  8. settings (GA-60): Settings opens and scrolls to Settings → Bitbucket (its email field), under Settings → GitHub
#     (GA-42: on the GitHub and Bitbucket tab).
#  9. project form (GA-60): the New project drawer opens with its Repository field (a GitHub or Bitbucket link).
# 10. the one chat and its earlier chats (HT-9, GA-46), against prep_chats' 36 chats: #/chat shows Chat 1, the one you wrote
#     in last, with the day above its messages, the Chief's question "Which database?" in it and the text box, and no list of
#     chats and no New chat; the link Earlier chats above its first message opens #/chats (Chat / Earlier chats, the search
#     focused, the 35 others); a word from the oldest chat's Chief message finds only that chat, marked; "0%" matches
#     literally; no match says so; the hit opens the chat to read ("An earlier chat. Read only.", no text box), and Back to
#     the chat goes back; #/inbox opens the chat (HT-13). HT-82: the question is its block in the chat (its title, "Question ·
#     The Chief asks", its text, Type your own answer and ×); Waiting for you leaves it out as the block under the chat's
#     last answer (only Ready for review) and the pill still counts 2; Type your own answer opens the chat at it, the text box
#     saying the next message answers it and the message in view, and so does its address opened from another page.
# 11. appearance (GA-42), against prep_chats' data: #/settings/appearance opens Settings on the Appearance tab with Font, the
#     three text sizes, Theme, Density and Reset to defaults (off); at the defaults nothing is on <html> and the sizes are the
#     design system's; each font choice shows in its own font and every font loads from the app. Clicks pick the largest sizes:
#     they show at once and are kept; reading text grows fully (task list, task page, its editor, the New project drawer, a doc,
#     a chat and its composer), titles half, IDs, pills, dates, avatars, group labels, badges, hints and icons at most 1px;
#     rows grow, the chat column, sidebar and board columns get wider, and in the 1280 px window nothing is cut off or scrolls
#     sideways, in dark and in light. Compact; each font everywhere at once. GA-143: the mountains along the bottom are on at
#     the defaults (.app's first child, fixed along the bottom edge at the window's width, 14% of its height within 80–128px,
#     under the page so clicks there reach the page, aria-hidden, in band-line; html holds the canvas, body and the sidebar are
#     see-through), in light too; "Show mountains along the bottom" turns them off and on at once, and leaves them off for the
#     second start, where they are still off and Reset to defaults turns them on. Then a second start: Geist, light, compact and
#     the sizes are still there, and Reset to defaults brings everything back (so later starts begin at the defaults).
#     GA-294 (islandsPagesState), at the defaults in dark and at the largest sizes in light: the task list's,
#     Projects' and Clients' toolbars are their island's header (at its top, 44px + --ui-box, no fill or line); a card's
#     page is the card (its 40px header with Card, Changes and Screenshots as 28px tabs, the selected one in `selected`)
#     and Properties (320 wide, right after it with one 1px line on its left, its 40px header; HT-38: bg, square corners,
#     no gap; N there opens nothing, HT-14); the New project drawer floats 6px in
#     from the window's top, right and bottom edges, 1024 wide, 10px corners, float with a line-2 border all round, over a
#     scrim covering the window, nothing under it moving; the palette and the Filters popover are float with a line-2 border.
#     GA-291, first, at the defaults (HT-24: a self-test start opens the sidebar, kept as hersir.sidebar.open): the
#     sidebar's head is the mark and "Hersir" with Close sidebar at its top right (28px, its tooltip with Ctrl+\,
#     aria-expanded, aria-controls #sidebar), the Chat row right after it, no New task, Search or Inbox row; a click closes the
#     sidebar and the focus moves to the menu button. Closed, on every page but #/terminal and again at 900 x 600: the
#     toolbar 12px from the window's left edge in the top bar's 52px row (HT-38) is one menu button (Show sidebar, panel-left, 28px)
#     with no count on it (HT-13), the top bar from its right edge with the crumbs 12px after it
#     and nothing under it or cut off, the page the window's width, edge to edge. Ctrl+K opens Search with it
#     closed and N opens nothing (HT-14); Ctrl+\ opens and closes it, from a text field too, not with Shift or Alt; in xterm.js with the app's key
#     filter it is the shell's \x1c and the sidebar stays; Show sidebar opens it and the focus moves to Close sidebar.
# 12. memory (GA-68), against prep_memory's notes, in Chief/ with two older ones in Chief/Archive/ (HT-90: Memory is the
#     Chief's): HT-67: the sidebar has no Memory section; its foot reads Usage, Memory, Users, Settings, Memory marked.
#     HT-91: Memory's row there shows the characters the Chief's notes use (as memory_size answers, the limit in its
#     tooltip), and a bar above the tree says "<n> of 10,000 characters", filled that far in the accent colour. The top bar
#     has no Folder and the tree one top folder, Chief, with the archive in it. Chief/Use SQLite reads with its wikilinks
#     (one to a heading, by an alias), a dashed one to a note that doesn't exist, an embedded note and KADE-1 as a card chip;
#     the panel has its outgoing links, outline, properties and tags. Resting on a link previews the note (or offers to
#     make it), which closes when the mouse leaves the link and stays while it moves into the preview; clicking it opens
#     Deploy steps, with a linked and an unlinked mention, which Link makes a link. Search by tag: and by words with path:,
#     marked; a tag filters the tree; Ctrl+K finds a note. In the tree a rename, and a drag into Chief/Archive and out of it
#     again; an archived note has no Rename, the archive no New note. The missing link makes the note (New note has only
#     Title and Folder, no Type or template; its Folder only Chief, its hint how full Memory is), a note of type note, and
#     then finds it; in its editor [[ lists notes and [[Note# their headings, and Ctrl+click on a link opens its note;
#     KADE-1 opens the card. Recently changed lists every note and that the Chief wrote its Notes in a run on KADE-1; the
#     foot's count and the bar have grown with the new note. Search finds archived notes (path:"Chief/Archive" only those)
#     and an archived note reads with its link; it opens read only though Edit was chosen last (Edit off, no Save, "Read
#     only · version N", its title and properties not to change, both New note buttons off), and back in Chief/ they are on.
#     The old addresses #/memory/agent/<id> and #/memory/shared, and their note and graph forms, open #/memory's notes.
#     Then on the demo data (no Chief, no notes), on the old route memory/shared: no Folder, the foot's Memory says 0 and
#     the bar "0 of 10,000 characters", the page says what Memory is (the Chief's, at most 10,000 characters), the tree
#     has only Chief, New note has no Type and its Folder only Chief with 0 of 10,000 characters, and from the board the
#     foot's Memory opens #/memory in the window, no Settings window.
# 13. memory graph (GA-69), against prep_graph's 500 notes (HT-90: the Chief's in Chief/, the rest in Chief/Archive/), in
#     four starts on the same data: (a) #/memory/graph loads and
#     settles quickly, a dot's size follows its links, missing notes are dim dots; pointing at a dot lights it and its lines
#     in the accent and dims the rest, a click opens the note, Notes | Graph and Back, dragging a dot (the layout follows),
#     the wheel zooms around the pointer, labels fade in, panning, the zoom buttons and keys, the arrow keys' connections
#     list, and no teal or magenta pixel in dark or light; (b) the settings panel's Filters, Groups (one, Chief), Display and
#     Forces, kept when the page opens again, Animate and Restore; (c) the local graph (depth, incoming, outgoing, its
#     connections, following the open note), an agent's old graph address opens #/memory's notes, no graph (HT-91), and on
#     #/memory/graph every note shows and the Filters keep its old folder in Chief/Archive/ with what its notes name, and
#     reduced motion gives a still layout; (d) a click on a dim dot offers New note with its name (in Chief when the note
#     linking it is archived), on a card, agent or tag dot opens the card, the agent or the tree filtered by the tag.
# 14. changes (GA-112), against prep_changes' repository and cards, in two starts: (a) a card in its worktree: Changes +/−
#     in the tab, the list (9 files, 2 not committed, "Since main"), a click in the list puts its file at the top; the
#     1,500-line src/big.ts shows git's 40 one-line changes and the list's +40 −40, removed lines their old numbers, folds
#     keep 3 lines around changes (6 and 30 unchanged lines), ↓ 20 leaves 10 and a click shows all; the diff colours in dark
#     and light; n, p, Alt+↓, [ and Esc; Show changes beside both runs, and each run's changes only; no branch, branch
#     only, merged and no changes. (b) speed: the 2,000-line (32 files) and the 15,000-line (245 files) cards show their
#     first screen within 300 ms of the Changes tab and scroll for 3 s without a frame over 100 ms.
# 15. terminal (GA-135), in KADE-1's worktree, with /bin/sh in a scratch home folder: #/terminal's New terminal opens the
#     folder picker titled "New terminal in", and picking KADE-1 starts a terminal on its page, fitted, with the focus;
#     typing echo gizai-probe prints it; leaving the page and coming back shows the same view with what it printed
#     meanwhile (off screen it holds no WebGL context); seq 1 6000 keeps 5,000 lines of scrollback; the colours are the
#     term-* tokens and follow the theme at once, the font follows Settings → Appearance and the view fits again;
#     Ctrl+K, Ctrl+W, Ctrl+P, Ctrl+B, n, t and d reach the shell and do nothing in Gizai; Ctrl+Shift+F finds and Escape
#     closes; Ctrl+Shift+C and Ctrl+Shift+V copy and paste (when the cage has a clipboard); a second place takes the view
#     and the page offers Show here, which takes it back; WebGL draws where hardware WebGL2 exists, and the DOM renderer
#     draws the same screen with WebGL off and after its context is lost; yes for 10 s keeps the window drawing and
#     Ctrl+C stops it within a second; closing the terminal disposes of its view.
# 16. terminal panel (GA-137), in KADE-1's worktree and ~/Herd/panel-site, with /bin/sh in a scratch home folder, in two
#     starts on the same WebKit storage: (a) the Editor's Terminal button between Fetch and Open in, off on a card that
#     isn't pinned to you until Edit anyway; it opens the panel at 30% of the code column with a terminal in the folder's
#     root (pwd prints it); the button and Ctrl+` (also from inside the terminal) hide it and the shell keeps running;
#     Ctrl+W, Ctrl+P and Ctrl+B reach the shell and Ctrl+Shift+F finds in the terminal, none reaching the Editor; the drag
#     handle stops at 120px of code and 120px of terminal, a double click gives 30% back, ↑ and ↓ move it 5%; another folder
#     opens it at the same height with its own terminals, Ctrl+Shift+` adds one and closing the last tab hides it; a
#     terminal opened elsewhere is a tab; Own page shows the same view on #/terminal/<id>; Show in Editor opens the panel on
#     its tab, it shows again when the folder opens again and, once hidden, stays hidden; while another place has the view
#     the panel shows the placeholder with Show here. (b) After a restart the
#     panel opens at the height kept, in both folders.
#     Ctrl+C stops it within a second; closing the terminal disposes of its view. GA-136 (TF1): KADE-1 isn't pinned to you, so
#     the picker asks first and Edit anyway starts it; its row is in the sidebar's Terminal (between Projects and Editor,
#     KADE-1 in mono, selected), its tab on the page in a 32px strip, and the top bar says the folder, sh and the size; + after
#     the tabs starts another terminal there without a picker, and exit closes it (its row and tab go, the page shows the
#     first again); with both closed the sidebar has one row, New terminal, and the page is #/terminal.
# 17. folder picker (GA-146), with four cards' worktrees (titles of one, two and more lines; identifiers of three widths:
#     GFW-1, KADE-1, KADE-123), a project's linked folder and a folder in ~/Herd, in a scratch home folder: New terminal's
#     picker (the Terminal page and the sidebar's +, at the default sizes, the largest and compact) and the Editor's (the
#     Editor page and the sidebar's +) are 480px wide inside the window; a card's title shows on at most two lines, cut off
#     after the second, in a row as tall as it (a one-line row as high as before); no row runs over another; every card
#     title starts at one place, with the glyph and the identifier on its first line; the tooltip starts with the full
#     title; project and folder rows are one row high with the path on the right; ↑, ↓ and Escape; in the Editor's picker
#     Enter opens a folder and a click opens a card's worktree.
# 18. editor rows (GA-151), on the folder picker's data with GFW-2 by hand, KADE-123 titled "Fix" and 12 new files in GFW-1:
#     with none open, the sidebar's Open a folder row and + open the picker; with the six open, at the default sizes, the
#     largest, compact and both, every Editor row is as tall as the sidebar's other rows and none runs over another; a
#     card's identifier shows whole on one line with its title right after it on one line, a long one ending in an ellipsis
#     and "Fix" whole; "12 changed", "by hand", "updating" and a folder's "3 behind" show whole on the right; a card row's
#     tooltip starts with its full title, a by-hand row's and the folder rows' are as before; folded, the heading says
#     "1 behind"; the right-click menu has Copy path, Remove from the list and Open card.
# 19. editor order (GA-157), on the same data with order-g, order-h and order-i in ~/Herd: eight folders picked in turn from
#     the sidebar's + each join the Editor list at the bottom; a click on each row opens its page and marks it, no row
#     moving; a listed folder picked again stays put; a ninth: the one opened longest ago leaves, the others keep their
#     order. Then a restart: the same list in the same order, a click moves nothing, and Remove from the list takes one off.
# 20. screenshots (GA-185), against prep_screenshots' GFW-2 in Review with six runs' sets (the browser mode's): Card |
#     Changes | Screenshots with the newest round's 6; the sets newest first with agent, answer, when, count, commit and
#     View the run; thumbnails with caption, size, theme and file name, drawn from blob: URLs; the four older runs folded,
#     with what was left out, the preview that didn't start and the runs that took none, each with why; Not taken this
#     time; one run's set at …/screenshots/<run>. The larger view: Fit | 100% (and 1), Previous and Next (and ← →), Compare
#     (C) side by side and with the slider, Unchanged and New, Open; Esc closes it and the focus goes back to the picture.
#     Leaving the tab frees every blob: URL; the board's sign (only on GFW-2 in Review: 6) opens the tab.
# 21. paste guard (GA-222, Linux), in a cage of its own, whose clipboard and primary selection start empty: in the agent
#     form's Name field (Team → Add agent; HT-49 took its folder field, where the crash was) WebKit pastes the way Ctrl+V does ("Paste") and middle-click does
#     ("PasteGlobalSelection"); Gizai still answers after each; with nothing copied the guard's count (selftest_paste) rises
#     and the field is unchanged, but text selected in it is replaced by nothing (WebKit's own paste of an empty clipboard,
#     as before 2.54.1); with "GA-222 text" on the clipboard the same paste puts exactly that in the field.
# 22. team templates (GA-227), on the demo data, with the file dialogs answered inside the app (no window opens): the top
#     bar's Export template before New team; New team with Empty as before (focus, subtitle, seven columns, no agents, opened);
#     Export without warnings goes straight to the save dialog with "<team name>.hersir-team.json", writes the file and says
#     "Saved …"; Software team's check (seven columns, five agents, no extra commands), renamed, made and opened; a template
#     file (JSON only) and its check against preview_team_template: columns, agents, CLIs, no modes or extra commands (HT-21:
#     a template's are left out, with a note), missing servers, labels, every note and the paused line above the agents,
#     made with its agents paused; Export with warnings lists each, Cancel and Escape save nothing, Export anyway saves; a
#     bad file shows the refusal and Create team stays off; the Software team exported and made again from its file has the
#     same columns and agents, names aside.
# 23. chat side island (GA-296; GA-278's terminal panel before it), against prep_chats' Chief and chats, with /bin/sh in a
#     scratch home folder with ~/Herd/chat-site and ~/Herd/chat-other, in two starts on the same WebKit storage: (a) in chat
#     A, the one you write in, the conversation is flat on bg (HT-38) over the page's width (no list of chats, no line above the text
#     box); one Open (panel-right, a chevron, a menu) ends the top bar, no New chat and no Open terminal; its New terminal
#     opens the picker titled "Open terminal in" under it while the chat has no terminal; a pick starts a terminal in the
#     side island right of the conversation at 45% of the page's room, with the focus, its folder in mono (pwd prints it) and
#     its sidebar row, and the tool strip 41px wide (a 1px line on its left, 6px either side of its button) at the window's
#     right edge, the conversation, the panel and the strip edge to edge: the Terminal icon, 1, selected (a pill in selected), its
#     tooltip "Terminal, 1 open (Ctrl+`)"; New terminal in… adds a tab, the island's + (a menu) and Ctrl+Shift+` start one
#     in the shown terminal's folder; × on sleep asks first, a middle click closes a waiting one, Ctrl+PgUp, Ctrl+PgDn, ← →
#     and F2; Hide keeps sleep 600 running and the strip stays (none selected), a click on the icon shows the island, on the
#     selected icon hides it, Ctrl+` (also from inside the terminal) and Alt+1 do the same, Alt+1 inside the terminal
#     reaches the shell, Alt+2, Alt+3 and Alt+4 do nothing yet; the icon's right-click menu (and the context menu key):
#     Terminal · 2 open, Hide or Show, Close all; the handle, the 1px line left of the panel, between 360px of panel and 400px of conversation, a
#     double click and ← →; chat B (an earlier one) and Earlier chats show none of A's tabs, B its own; back in A (also from
#     another page, at its own address and after a message sent there) its tabs and width, sleep still running; Own page closes
#     the tab here; the app drawn 1100, 1000 and 900px wide keeps the island and the strip; the largest text size and light;
#     Close all asks while sleep runs (Cancel keeps them), then closes them all: no island, no strip. (b) After a restart the
#     island opens at the width kept (55%).
#     GA-302: with the island as without it the messages and the text box stay centred in the conversation, as wide as
#     before or filling a narrower one (opened, hidden, dragged to its limits, 1100 and 1000px wide, 900 × 600 as with
#     GA-296's rule and the text box in full, the largest text size, after Close all), and Earlier chats with a terminal of its
#     own: its search and list centred, also with the island narrowed.
# 24. Open in terminal (GA-279), against prep_chats' Chief and prep_chat_terminal's chat, with /bin/sh in a scratch home
#     folder with ~/Herd/doq-studio (and resources/embed-test in it), ~/Herd/shop, ~/Herd/kade-portal and ~/Herd/invoice-api:
#     a row under each of the Chief's text messages that asks you to run a command and nowhere else (not under a tool call,
#     a message that only mentions a command or a file, plain text, your messages): a quiet button per folder named, in the
#     order named, at most 3, for a subfolder and an absolute path too; Open in terminal… for none. Right under the message,
#     left-aligned with its text, the terminal icon, the folder in mono and its tooltip. A click opens the chat's terminal
#     panel with a terminal in ~/Herd/doq-studio (pwd), with the focus, nothing typed; after Hide a second click shows the
#     same one; while sleep 30 runs a click starts a new tab there, which the subfolder's button shows again; the second
#     folder's button opens its own; Open in terminal… opens the picker titled "Open terminal in" under it and a pick opens
#     the terminal there; beside the panel the row of three buttons wraps.
# 25. cards beside the chat (GA-297), against prep_chats' Chief and prep_chat_cards' chat about KADE-1 and GFW-2, in two starts
#     on the same WebKit storage: (a) the chat opens both as Card tabs, KADE-1 shown, the strip's Card 2 selected with Alt+4 in
#     its title; KADE-1's tab: id, project, title, Column, Hold with the reason's end, Read in comments and Clear hold (GA-314,
#     not clicked), Assignee, Labels,
#     the description folded after 4 lines, the criteria 2 of 5 with Show all 5, the latest 2 of 4 comments, the runs newest
#     first, a foot with Comment and Move to; Read in comments opens KADE-1's page at its comment with the reason, and back
#     in the chat its tab is still open; GFW-2 in Review: the pull request and QA's verdict first, no Run or Continue; GFW-2
#     put on a hold whose reason is in no comment: Read in comments opens its page at the top of its comments, and Clear
#     hold takes the hold off, the row going without a reload;
#     Comment posts from the tab and Move to moves the card, the tab following both; a card chip's hover card says Click to
#     open beside the chat (a project's Click to open), a click opens the card in a tab or shows its tab, Ctrl+click opens its
#     page; Alt+4 hides and shows the cards, Ctrl+W closes the shown one, Own page opens the card's page and closes its tab;
#     on a card's page a chip still opens the page; every tab closed, the chat opened again opens none. (b) After a restart,
#     the chat opens with nothing beside it.
# 26. an image pasted into the Chief Chat's text box (GA-304, Linux), against prep_chats' Chief (resumed), in a cage of its own
#     whose clipboard starts empty; WebKit pastes the way Ctrl+V does ("Paste"): with nothing copied and text selected, and
#     in an empty box, the text box takes the paste, paste_clipboard_image (the clipboard plugin in Rust) answers null: no
#     chip, no banner, the text and its selection unchanged, the paste guard's count rises and Hersir still answers; with
#     "GA-304 text" copied the paste puts it in place of the selection and adds no chip; the Chief paused, a paste adds
#     nothing. The cage has no data-control protocol, so only the page could put an image on its clipboard: the report says
#     whether it could (imageOnClipboard), and when it can, the paste adds one chip that says Pasted from the clipboard.
# 27. the Coordinators on screen (HT-48), against prep_coordinators' Chief, KADE's Coordinator's thread and a main chat with its
#     answer: the answer's head (KADE's colour dot, "KADE Coordinator", no tool rows; none over the Chief's answer); Kade portal's
#     line in the side panel's Projects tab ("Coordinator idle", Open); a message to the Chief, who hands a request on to KADE:
#     "Coordinator working on: <the request>" in the Projects tab while it works, and no "KADE Coordinator is working…" in the
#     main chat (HT-55); its answer comes in by itself and the line is idle again, without a reload; a click on the head opens
#     the tab "KADE Coordinator" with its thread's messages and tool rows; a message there that hangs shows Stop and the line
#     under its answer with what it does and for how long there (HT-61: "Writing · 2 s"), and Stop ends its turn; a message
#     there gets its answer in the tab and nothing new in the main chat. HT-80: a click on Kade portal on the Projects page
#     opens its page (#/project/<id>) on the Coordinator tab, the first of Coordinator, Overview and Time tracking, with the
#     same conversation; a message there gets its answer there; only the conversation scrolls, its text box at the page's
#     foot, at most 760 wide; Overview is #/project/<id>/overview, Time tracking #/project/<id>/time, and Back and Forward go
#     between the three tabs.
# 28. Hide for later (HT-62), against prep_chats' data: the question "Which database?" and GFW-2 to review wait; HT-82: the
#     question is its block in the chat, so the block to hide is Ready for review under Waiting for you. In two
#     starts on the same WebKit storage: (a) Hide for later in its block's head takes the block away from the end of the
#     chat, the pill still says "2 waiting for you" and has "Show 1 hidden", and hersir.waiting.hidden keeps it; (b) after a
#     restart the block is still hidden, with the same pill; Show 1 hidden brings it back in view, marked current, the
#     button goes, and hersir.waiting.hidden is empty again.
# 29. the summary of the boards (HT-73), against prep_board_summary's main chat, quiet for 40 minutes, and the summary a beat
#     posted there: the Chief's line "What moved on the boards since HH:MM." and a block per project, Kade portal (7 rows)
#     before Groene Fiets webshop (3); each head with the colour dot, the name and the counts ("2 running · 1 waits for you ·
#     1 on hold · 3 finished"); numbered rows with the id, the title, the agent's badge on a running card only and a chip (the
#     column, "Waits for you" in --needs, "On hold"); the first 6, then Show all 7 and Show fewer; the time and Open on the
#     board in each foot. In dark and in light the block's colours follow the theme, and a still of the screen in each goes to
#     .devdata/uitest-shots (board-summary-dark.png, board-summary-light.png). A row opens its card beside the chat, and Open
#     on the board the Board tab.
# 30. the Chief chat's text box keeps its draft (HT-85), against prep_chats' data, in two starts on the same WebKit storage:
#     (a) text typed in the box is kept in hersir.chat.drafts, and is still in the box after the board and back; (b) after a
#     restart the text is back; emptying the box takes its draft away.
# 31. the cards to review (HT-84), against prep_review_block's SHOP-1 (#88) and SHOP-2 (#91) in Review, their pull requests
#     from its fake gh (SHOP-2 has conflicts with its base): one block in the chat's corner (opened), "Ready for review" with
#     "2 cards", a row per card (the title, #number with GitHub's icon, the identifier, "branch → base", QA passed, the lines
#     and files); SHOP-2's "Conflicts" in --danger and its Merge off with why in its title, SHOP-1's Merge on; the pill says
#     "2 waiting for you" and "1 of 1". In dark and in light the block follows the theme, and a still of each goes to
#     .devdata/uitest-shots (review-block-dark.png, review-block-light.png).
# 32. a batch on the board (HT-112), against prep_batch's Shop board: the batch Checkout of SHOP-1 (merged into the feature
#     branch), SHOP-2 and SHOP-3, all in Review with SHOP-4 and SHOP-5 (in no batch) in the board's order SHOP-5, SHOP-3, SHOP-4,
#     SHOP-1, SHOP-2. Review shows SHOP-5, the group of SHOP-1, SHOP-2 and SHOP-3 under "Checkout" and "1 of 3 merged into the
#     feature branch" (its dot In progress's), then SHOP-4; the three name the batch first in their quiet line, the other two
#     don't. A still in dark and in light (batch-dark.png, batch-light.png). Then the check of SHOP-2's pull request (its fake
#     gh says merged) makes it "2 of 3 merged into the feature branch" on the page as it is, and SHOP-3's makes the QA card
#     "Batch: Checkout" in Testing, under the batch's name without the mark, and "With QA" in both lanes (a still,
#     batch-qa-dark.png). No Inbox, New task or New chat on the page.
# 33. the chat on an Other that speaks ACP (HT-106), against prep_acp_chat's data: the Chief's line is my-agent, the fake ACP
#     CLI (crates/gizai-agents/tests/fake-acp.cjs, run by node), beside aider, an Other that reads plain text. The Chief's pill
#     shows M; a message is answered there ("Sure, on it.", Hersir's get_overview with no question, "Here is the overview.").
#     The pill's popover has Claude Code and my-agent as choices (my-agent with a text box for the model), aider greyed with
#     "reads plain text only: …", which it says in place of its models when picked; Esc closes it. Settings → Coding CLIs shows
#     both forms with their letters and my-agent's can't lines; Settings → Defaults offers the Chief and the Coordinators my-agent,
#     not aider. No Gemini, Inbox, New task or New chat.
# 34. Teams (HT-160), on scripts/teams-cage.sh: a fake Hersir Cloud (its control endpoint sets up the workspace Yotech with
#     Ana, its owner, Ben, a member, and Vera, a viewer) and two Hersirs, each in a headless cage of its own on the debug
#     build target/debug/hersir-teams (a release build never reads HERSIR_CLOUD_URL or HERSIR_FAKE_KEYCHAIN): PC, on a
#     copy of the demo data, as Ana, and Laptop, on new data, as Ben. Each signs in with Settings → Hersir Cloud's Sign in,
#     without a browser (HERSIR_CLOUD_SIGN_IN_AS); Laptop, Ben's first computer, saves his recovery code and turns Cloud
#     Backup on, then opens Yotech on this computer. The steps mode's see: and type: check and type. (a) sharing: PC shares a project with the workspace, and it shows under
#     Yotech in PC's sidebar; (b) Laptop opens it with Open on this computer, and it shows in Laptop's sidebar with PC's
#     cards; (c) Laptop takes a card, and PC shows "Taken by Ben on Laptop" within a few seconds; (d) the fake refuses one
#     of Laptop's changes (Ben made a viewer), and Laptop's outbox line shows the refusal with Try again and Drop. Only the
#     PIDs the helper started are ended, also after a failing step. docs/teams.md → Teams in the UI test says how a later
#     Teams card adds its steps.
# Makes .devdata/demo when it is missing, and builds the app when it is missing or stale (scripts/app-ready.sh).
# usage: scripts/ui-test.sh
set -uo pipefail
cd "$(dirname "$0")/.."
# A brand-new worktree has no demo data and no app yet; an app older than its sources is built again.
source scripts/app-ready.sh
gz_demo || { echo "could not make the demo data"; exit 1; }
gz_app || { echo "could not build the app"; exit 1; }
# The chat test needs hersir-mcp next to the app (a fresh checkout doesn't have it yet; the crate gizai-mcp builds it).
(source scripts/env.sh && cargo build --release -q -p gizai-mcp) || { echo "could not build hersir-mcp"; exit 1; }
# Every test copy points Claude Code at the fake, so the agent form's model list never starts the real claude.
fresh() { rm -rf .devdata/uitest && mkdir -p .devdata/uitest && cp -r .devdata/demo/. .devdata/uitest/
  python3 -c "import sqlite3,json,time,sys; c=sqlite3.connect('.devdata/uitest/gizai.db'); c.execute(\"insert or replace into settings(key,org_id,value_json,updated_at) values('claude_bin','',?,?)\", (json.dumps(sys.argv[1]), int(time.time()*1000))); c.commit()" "$PWD/crates/gizai-agents/tests/fake-claude.sh"; }
fail=0
fresh; DATA=$PWD/.devdata/uitest ROUTE=board scripts/smoke-cage.sh || fail=1
fresh
TASK=$(python3 -c "import sqlite3; print(sqlite3.connect('.devdata/uitest/gizai.db').execute(\"select id from tasks where identifier='KADE-1'\").fetchone()[0])")
DATA=$PWD/.devdata/uitest ROUTE="task/$TASK" scripts/smoke-cage.sh || fail=1
fresh
DOC=$(python3 -c "import sqlite3; print(sqlite3.connect('.devdata/uitest/gizai.db').execute(\"select id from docs where title='Requirements'\").fetchone()[0])")
DATA=$PWD/.devdata/uitest ROUTE="doc/$DOC" scripts/smoke-cage.sh || fail=1
fresh
DATA=$PWD/.devdata/uitest ROUTE=team scripts/smoke-cage.sh || fail=1
fresh
rm -rf .devdata/uitest-repo && mkdir -p .devdata/uitest-repo && git -C .devdata/uitest-repo init -q -b main \
  && git -C .devdata/uitest-repo -c user.email=t@t -c user.name=t commit -q --allow-empty -m init
FAKE=$PWD/crates/gizai-agents/tests/fake-claude.sh
RUNTASK=$(source scripts/env.sh && cargo run -q -p gizai-core --example prep_run -- .devdata/uitest "$PWD/.devdata/uitest-repo" "$FAKE")
DATA=$PWD/.devdata/uitest ROUTE="task/$RUNTASK" MODE=run scripts/smoke-cage.sh || fail=1
fresh
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chat -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude-chat.py")
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=chat scripts/smoke-cage.sh || fail=1
fresh
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_usage -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE=usage scripts/smoke-cage.sh || fail=1
fresh
DATA=$PWD/.devdata/uitest ROUTE=settings MODE='steps:#/settings/github;#s-bb-email' scripts/smoke-cage.sh || fail=1
fresh
DATA=$PWD/.devdata/uitest ROUTE=projects MODE=open:project scripts/smoke-cage.sh || fail=1
fresh
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chats -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=archive scripts/smoke-cage.sh || fail=1
fresh
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chats -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE=settings/appearance MODE=appearance-set TIMEOUT=80 scripts/smoke-cage.sh || fail=1
# the same WebKit storage (.devdata/xdg): a restart
DATA=$PWD/.devdata/uitest ROUTE=settings/appearance MODE=appearance-kept scripts/smoke-cage.sh || fail=1
fresh
MEM=$(source scripts/env.sh && cargo run -q -p gizai-core --example prep_memory -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE="memory/${MEM% *}" MODE="memory:${MEM#* }" TIMEOUT=60 scripts/smoke-cage.sh || fail=1
fresh
DATA=$PWD/.devdata/uitest ROUTE=memory/shared MODE=memory-empty scripts/smoke-cage.sh || fail=1
fresh
GRAPH=$(source scripts/env.sh && cargo run -q -p gizai-core --example prep_graph -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE=memory/graph MODE="memory:graph-a $GRAPH" scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=memory/graph MODE="memory:graph-b $GRAPH" scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=memory/graph MODE="memory:graph-c $GRAPH" scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=memory/graph MODE="memory:graph-d $GRAPH" scripts/smoke-cage.sh || fail=1
fresh
rm -rf .devdata/uitest-changes && mkdir -p .devdata/uitest-changes
CHG=$(source scripts/env.sh && cargo run -q -p gizai-core --example prep_changes -- .devdata/uitest "$PWD/.devdata/uitest-changes")
DATA=$PWD/.devdata/uitest ROUTE="task/${CHG%% *}/changes" MODE="changes-a:$CHG" scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE="task/${CHG%% *}" MODE="changes-b:$CHG" scripts/smoke-cage.sh || fail=1
fresh
# KADE-1 gets a branch and its worktree folder, so it is one of the Editor's folders (a card's worktree)
KADE1=$(python3 -c "import sqlite3; c=sqlite3.connect('.devdata/uitest/gizai.db'); c.execute(\"update tasks set branch='gizai/kade-1-terminal' where identifier='KADE-1'\"); c.commit(); print(c.execute(\"select p.key from tasks t join projects p on p.id = t.project_id where t.identifier='KADE-1'\").fetchone()[0])")
mkdir -p ".devdata/uitest/worktrees/$KADE1/KADE-1" && rm -rf .devdata/uitest-home && mkdir -p .devdata/uitest-home
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:KADE-1 GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=90 scripts/smoke-cage.sh || fail=1
fresh
KADE1=$(python3 -c "import sqlite3; c=sqlite3.connect('.devdata/uitest/gizai.db'); c.execute(\"update tasks set branch='gizai/kade-1-terminal' where identifier='KADE-1'\"); c.commit(); print(c.execute(\"select p.key from tasks t join projects p on p.id = t.project_id where t.identifier='KADE-1'\").fetchone()[0])")
mkdir -p ".devdata/uitest/worktrees/$KADE1/KADE-1" && printf '# KADE-1\n' > ".devdata/uitest/worktrees/$KADE1/KADE-1/README.md"
rm -rf .devdata/uitest-home && mkdir -p .devdata/uitest-home/Herd/panel-site
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:panel-a:KADE-1 GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=120 scripts/smoke-cage.sh || fail=1
# the same WebKit storage (.devdata/xdg): a restart
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:panel-b:KADE-1 GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=60 scripts/smoke-cage.sh || fail=1
fresh
# GA-146: GFW-1, GFW-2, KADE-1 and KADE-123 (KADE-3, renumbered for a wider identifier) get worktrees, with titles of one
# line, two lines and more; Kade portal is linked to ~/Herd/kade-portal, and ~/Herd/picker-site is a folder in ~/Herd
rm -rf .devdata/uitest-home && mkdir -p .devdata/uitest-home/Herd/kade-portal .devdata/uitest-home/Herd/picker-site
python3 - "$PWD/.devdata/uitest-home/Herd/kade-portal" <<'PY'
import os, sqlite3, sys, time
c = sqlite3.connect('.devdata/uitest/gizai.db')
c.execute("update tasks set identifier='KADE-123' where identifier='KADE-3'")
titles = {'GFW-1': None, 'GFW-2': 'Figma 3: overview, newsletters, recruitment, campaigns and exports for the spring',
          'KADE-1': 'Brandbook in Figma: the GizAi logo, favicon, colours, type, icons, illustrations, photography, tone of voice'
                    ' and every template we send to clients, with a page per channel', 'KADE-123': None}
for ident, title in titles.items():
    c.execute("update tasks set branch=?, title=coalesce(?, title) where identifier=?", (f"gizai/{ident.lower()}-picker", title, ident))
    key = c.execute("select p.key from tasks t join projects p on p.id = t.project_id where t.identifier=?", (ident,)).fetchone()[0]
    os.makedirs(f".devdata/uitest/worktrees/{key}/{ident}", exist_ok=True)
now = int(time.time() * 1000)
c.execute("insert into repos(id, created_at, updated_at, project_id, provider, remote_url, local_path) select 'picker-repo', ?, ?, id, 'git',"
          " 'https://example.invalid/kade-portal.git', ? from projects where key='KADE'", (now, now, sys.argv[1]))
c.commit()
PY
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:picker GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=60 scripts/smoke-cage.sh || fail=1
# GA-151: the sidebar's Editor rows, on the same data: GFW-2 pinned to you (by hand), KADE-123 titled "Fix", and GFW-1 with
# a long title and 12 new files in its own repository ("12 changed")
python3 - <<'PY'
import sqlite3, subprocess
c = sqlite3.connect('.devdata/uitest/gizai.db')
c.execute("update tasks set pinned_actor_id=(select id from actors where kind='person' order by created_at limit 1) where identifier='GFW-2'")
c.execute("update tasks set title='Fix' where identifier='KADE-123'")
c.execute("update tasks set title='Newsletter templates for the spring campaign, with a page per channel and every export' where identifier='GFW-1'")
c.commit()
key = c.execute("select p.key from tasks t join projects p on p.id = t.project_id where t.identifier='GFW-1'").fetchone()[0]
wt = f".devdata/uitest/worktrees/{key}/GFW-1"
subprocess.run(["git", "init", "-q", "-b", "gizai/gfw-1-picker", wt], check=True)
for i in range(12):
    open(f"{wt}/new-{i + 1}.txt", "w").write("new\n")
PY
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:rows GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=60 scripts/smoke-cage.sh || fail=1
# GA-157: the order of the sidebar's Editor list, on the same data with three more folders in ~/Herd; b is a restart of a
mkdir -p .devdata/uitest-home/Herd/order-g .devdata/uitest-home/Herd/order-h .devdata/uitest-home/Herd/order-i
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:order-a GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=90 scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:order-b GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=60 scripts/smoke-cage.sh || fail=1
fresh
# GA-185: GFW-2's screenshot sets; prep_screenshots prints its id and its six runs', which the probe gets
SHOTS=$(source scripts/env.sh && cargo run -q -p gizai-core --example prep_screenshots -- .devdata/uitest)
DATA=$PWD/.devdata/uitest ROUTE="task/${SHOTS%% *}/screenshots" MODE="screenshots:$SHOTS" TIMEOUT=60 scripts/smoke-cage.sh || fail=1
fresh
# GA-222: a fresh cage has an empty clipboard and primary selection (Linux only: the guard is WebKitGTK's)
DATA=$PWD/.devdata/uitest ROUTE=projects MODE=paste scripts/smoke-cage.sh || fail=1
fresh
# GA-304: the same paste in the Chief Chat's text box, in a cage of its own (its clipboard starts empty), with prep_chats' Chief
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chats -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=paste TIMEOUT=60 scripts/smoke-cage.sh || fail=1
fresh
# GA-227: a template file with what the check shows (extra commands, an MCP server that isn't set up, a Codex agent, an agent
# name the Software team takes, new labels, settings out of range, text that looks private) and one in format 2, refused
rm -rf .devdata/uitest-templates && mkdir -p .devdata/uitest-templates
cat > ".devdata/uitest-templates/Mobile team.gizai-team.json" <<'JSON'
{
  "format": "gizai-team", "format_version": 1, "app_version": "0.14.0",
  "name": "Mobile team", "description_md": "Our notes are in /home/someone/mobile-notes.",
  "labels": [{ "name": "mobile", "color": "#ff8800" }, { "name": "ios", "color": null }],
  "columns": [
    { "name": "Backlog", "kind": "backlog", "auto": false, "next": null, "agents": [] },
    { "name": "Build", "kind": "in_progress", "auto": true, "next": "Check", "agents": ["Backend Agent", "App Agent"] },
    { "name": "Check", "kind": "testing", "auto": false, "next": "Shipped", "agents": ["Codex Agent"] },
    { "name": "Shipped", "kind": "done", "auto": false, "next": null, "agents": [] }
  ],
  "agents": [
    { "name": "Backend Agent", "role": "backend", "cli": "claude_code", "model": "opus", "effort": "high", "permission_mode": "acceptEdits",
      "instructions_md": "Mail jef@example.com when the build breaks.", "allowed_tools": ["Bash(git status:*)", "Bash(rm -rf build:*)"],
      "mcp_servers": [{ "name": "probe-figma", "tools_off": [] }] },
    { "name": "App Agent", "role": "frontend", "cli": "claude_code", "permission_mode": "bypassPermissions", "instructions_md": "Build the app.",
      "cards_at_once": 40 },
    { "name": "Codex Agent", "role": "qa", "cli": "codex", "model": "gpt-5", "effort": "medium", "permission_mode": "workspace-write",
      "instructions_md": "Test the app." }
  ]
}
JSON
printf '{ "format": "gizai-team", "format_version": 2, "name": "Too new", "columns": [], "agents": [] }\n' > .devdata/uitest-templates/bad.json
DATA=$PWD/.devdata/uitest ROUTE=team MODE="templates:$PWD/.devdata/uitest-templates" TIMEOUT=120 scripts/smoke-cage.sh || fail=1
fresh
# GA-296 (GA-278 before it): the Chat's side island and tool strip, with the Chief of prep_chats and two folders in ~/Herd; b is a restart on the same WebKit storage
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chats -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
rm -rf .devdata/uitest-home && mkdir -p .devdata/uitest-home/Herd/chat-site .devdata/uitest-home/Herd/chat-other
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:chat-a GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=240 scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:chat-b GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=60 scripts/smoke-cage.sh || fail=1
fresh
# GA-279: Open in terminal under a Chief answer, with the Chief of prep_chats, prep_chat_terminal's chat and four folders in ~/Herd
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chats -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
rm -rf .devdata/uitest-home && mkdir -p .devdata/uitest-home/Herd/doq-studio/resources/embed-test .devdata/uitest-home/Herd/shop \
  .devdata/uitest-home/Herd/kade-portal .devdata/uitest-home/Herd/invoice-api
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chat_terminal -- .devdata/uitest "$PWD/.devdata/uitest-home" > /dev/null)
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:chat-run GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=120 scripts/smoke-cage.sh || fail=1
fresh
# GA-297: cards beside the chat, with the Chief of prep_chats and prep_chat_cards' chat; b is a restart on the same WebKit storage
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chats -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chat_cards -- .devdata/uitest > /dev/null)
rm -rf .devdata/uitest-home && mkdir -p .devdata/uitest-home
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:chat-cards-a GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=120 scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=terminal MODE=terminal:chat-cards-b GZ_SHELL=/bin/sh GZ_HOME=$PWD/.devdata/uitest-home TIMEOUT=60 scripts/smoke-cage.sh || fail=1
fresh
# HT-48: the Coordinators on screen, with prep_coordinators' Chief and KADE's Coordinator (the fake chat Claude answers both);
# HT-60: then in both conversations a scroll up while a long answer streams (FAKE_CHAT_SLOW, FAKE_CHAT_STREAM) holds
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_coordinators -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude-chat.py")
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=coordinators TIMEOUT=180 scripts/smoke-cage.sh || fail=1
fresh
# HT-62: Hide for later, with the Chief of prep_chats and its question; b is a restart on the same WebKit storage
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_chats -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=waiting-hide-a scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=waiting-hide-b scripts/smoke-cage.sh || fail=1
# HT-85: the Chief chat's text box keeps its draft, on the same data; b is a restart on the same WebKit storage
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=draft-a scripts/smoke-cage.sh || fail=1
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=draft-b scripts/smoke-cage.sh || fail=1
fresh
# HT-73: the summary of the boards in the quiet main chat, with prep_board_summary's Chief and summary; stills in dark and light
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_board_summary -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh" > /dev/null)
rm -rf .devdata/uitest-shots && mkdir -p .devdata/uitest-shots
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=board-summary GZ_SHOTS=$PWD/.devdata/uitest-shots TIMEOUT=60 scripts/smoke-cage.sh || fail=1
[ -s .devdata/uitest-shots/board-summary-dark.png ] || { echo "UI FAIL: no still of the summary of the boards in dark"; fail=1; }
[ -s .devdata/uitest-shots/board-summary-light.png ] || { echo "UI FAIL: no still of the summary of the boards in light"; fail=1; }
fresh
# HT-84: the cards to review as one block, with prep_review_block's two cards in Review and its fake gh; stills in dark and light
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_review_block -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh" > /dev/null)
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=review-block GZ_SHOTS=$PWD/.devdata/uitest-shots TIMEOUT=60 scripts/smoke-cage.sh || fail=1
[ -s .devdata/uitest-shots/review-block-dark.png ] || { echo "UI FAIL: no still of the cards to review in dark"; fail=1; }
[ -s .devdata/uitest-shots/review-block-light.png ] || { echo "UI FAIL: no still of the cards to review in light"; fail=1; }
fresh
# HT-112: a batch on the board, with prep_batch's Shop (its batch Checkout and its fake gh); stills in dark and light
SHOP=$(source scripts/env.sh && cargo run -q -p gizai-core --example prep_batch -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh")
DATA=$PWD/.devdata/uitest ROUTE="board/project/$SHOP" MODE=batch GZ_SHOTS=$PWD/.devdata/uitest-shots TIMEOUT=60 scripts/smoke-cage.sh || fail=1
[ -s .devdata/uitest-shots/batch-dark.png ] || { echo "UI FAIL: no still of the batch on the board in dark"; fail=1; }
[ -s .devdata/uitest-shots/batch-light.png ] || { echo "UI FAIL: no still of the batch on the board in light"; fail=1; }
[ -s .devdata/uitest-shots/batch-qa-dark.png ] || { echo "UI FAIL: no still of the batch with QA"; fail=1; }
fresh
# HT-106: the Chief on an Other that speaks ACP (the fake, run by node), beside an Other that reads plain text (prep_acp_chat)
NODE=$(node -e 'process.stdout.write(process.execPath)')
(source scripts/env.sh && cargo run -q -p gizai-core --example prep_acp_chat -- .devdata/uitest "$PWD/crates/gizai-agents/tests/fake-claude.sh" "$NODE" "$PWD/crates/gizai-agents/tests/fake-acp.cjs")
DATA=$PWD/.devdata/uitest ROUTE=chat MODE=acp-chat TIMEOUT=120 scripts/smoke-cage.sh || fail=1
# 34. Teams (HT-160): scripts/teams-cage.sh's fake Hersir Cloud and two Hersirs, PC (Ana) and Laptop (Ben), each in a cage of
# its own on the debug build. docs/teams.md → Teams in the UI test says how a later Teams card adds its steps here.
source scripts/teams-cage.sh
TEAMS_SHOTS=$PWD/.devdata/teams/shots
teams_steps() {
  local gfw gfw3 yt side untick folder claimed seen
  read -r gfw gfw3 < <(python3 -c "import sqlite3; c=sqlite3.connect('.devdata/demo/gizai.db'); print(*[c.execute(q).fetchone()[0] for q in (\"select id from projects where key='GFW'\", \"select id from tasks where identifier='GFW-3'\")])")
  [ -n "$gfw3" ] || { echo "UI FAIL: Teams: no GFW or GFW-3 in the demo data"; return 1; }
  yt='.nav-section[aria-label="Yotech"]'
  side='[data-side-toggle][aria-expanded="false"]'   # opens the sidebar when it is closed
  untick='.open-shared-ask .ws-row input[type="checkbox"]:checked'   # one column's Starts cards by itself, when one is ticked
  teams_hersir PC ana@example.com .devdata/demo && teams_hersir Laptop ben@example.com || return 1
  # (a) sharing: PC signs in with Settings → Hersir Cloud's Sign in (no browser), shares Groene Fiets webshop with Yotech,
  # and it shows under Yotech in PC's sidebar; the fake has it
  teams_run PC settings/cloud "steps:signin=.btn.primary:text(Sign in);see@20000:button:text(Sign out);#/project/$gfw/overview;share=button:text(Share with a workspace);share-go@3000=.share-ask .btn.primary:text(Share);see@20000:button:text(Shared with Yotech);$side;see:$yt a.nav-item:text(Groene Fiets webshop)" 90 \
    || { echo "UI FAIL: Teams (a) sharing"; return 1; }
  [ "$(teams_ctl GET /teams/projects ws="$TEAMS_WS" | teams_json 'any(p["key"] == "GFW" and not p["stopped"] for p in v)')" = true ] \
    || { echo "UI FAIL: Teams (a): the fake has no GFW in Yotech"; return 1; }
  # (b) Laptop signs in as Ben (Ben's first computer: it saves his recovery code and turns Cloud Backup on, as Settings →
  # Hersir Cloud asks before it shows the workspaces), opens Yotech on this computer, then Groene Fiets webshop with Open on
  # this computer (a folder typed in), with Starts cards by itself unticked on every column (a new Hersir's To do, In
  # progress and Testing start cards by themselves, HT-171): it shows under Yotech in Laptop's sidebar, and its board has
  # PC's cards; Laptop's copy of it starts no card by itself
  folder=$TEAMS_DIR/Laptop/groene-fiets && mkdir -p "$folder"
  teams_run Laptop settings/cloud "steps:signin=.btn.primary:text(Sign in);see@20000:button:text(Sign out);see@20000:.cloud-code-text;type:#cloud-last-group|{last:.cloud-code-text};backup=.btn.primary:text(Turn on Cloud Backup);see@20000:.cloud-workspaces button:text(Open on this computer);open-ws=.cloud-workspaces button:text(Open on this computer);open-here=.ask .btn.primary:text(Open here);see:.cloud-workspaces:text(open here);$side;see@20000:$yt .nav-item.dim:text(Groene Fiets webshop)" 90 \
    || { echo "UI FAIL: Teams (b) Laptop's sign-in and Yotech"; return 1; }
  teams_run Laptop settings/cloud "steps:$side;open-row=$yt .nav-item.dim:text(Groene Fiets webshop);type:#open-shared-folder|$folder;see:.open-shared-ask .ws-row input[type=\"checkbox\"];$untick;$untick;$untick;$untick;$untick;open-go@3000=.open-shared-ask .btn.primary:text(Open);see@30000:$yt a.nav-item:text(Groene Fiets webshop);#/board/project/$gfw;see@20000:[data-card=\"GFW-1\"]:text(Mollie webhook);see:[data-card=\"GFW-3\"]:text(Postcode and house number lookup)" 120 \
    || { echo "UI FAIL: Teams (b) opening on a second Hersir"; return 1; }
  [ "$(python3 -c "import sqlite3, sys; c = sqlite3.connect(sys.argv[1]); print(c.execute(\"select count(*) from workflow_states s join projects p on p.team_id = s.team_id where p.key = 'GFW' and p.deleted_at is null and s.deleted_at is null and s.auto = 1\").fetchone()[0])" "$TEAMS_DIR/Laptop/data/gizai.db")" = 0 ] \
    || { echo "UI FAIL: Teams (b): a column of Laptop's Groene Fiets webshop starts cards by itself"; return 1; }
  # (c) PC shows the board (its still "shown" says when), then Laptop takes GFW-3 (the board's start route, as the task route
  # runs the self-test's editor probe); PC shows "Taken by Ben on Laptop", within 10 s of the fake having Ben's claim (PC's
  # still "seen" says when)
  teams_start PC "board/project/$gfw" "steps:see@30000:[data-card=\"GFW-3\"];$side;shown=$yt .nav-label;see@60000:[data-card=\"GFW-3\"]:text(Taken by Ben on Laptop);seen=[data-card=\"GFW-3\"]:text(Taken by Ben on Laptop)" 150
  teams_until 60 test -s "$TEAMS_SHOTS/PC/shown-after.png" || { echo "UI FAIL: Teams (c): PC's board didn't show"; teams_wait PC; return 1; }
  ! teams_claimed ben@example.com || { echo "UI FAIL: Teams (c): Ben held GFW-3 before Laptop took it"; teams_wait PC; return 1; }
  teams_start Laptop "board/project/$gfw" "steps:#/task/$gfw3;take=.shared-claim-line button, button.take:text(Take);wait:30000" 90
  teams_until 60 teams_claimed ben@example.com || { echo "UI FAIL: Teams (c): Laptop's Take didn't reach the fake"; teams_wait PC; teams_wait Laptop; return 1; }
  claimed=$(date +%s.%N)
  teams_wait PC || { echo "UI FAIL: Teams (c): PC didn't show Taken by Ben on Laptop"; teams_wait Laptop; return 1; }
  seen=$(python3 -c "import os, sys; print(os.path.getmtime(sys.argv[1]))" "$TEAMS_SHOTS/PC/seen-before.png") || { teams_wait Laptop; return 1; }
  python3 -c "import sys; d = float(sys.argv[2]) - float(sys.argv[1]); print(f'Teams (c): PC showed Taken by Ben on Laptop {d:.1f} s after the take'); sys.exit(d > 10)" "$claimed" "$seen" \
    || { echo "UI FAIL: Teams (c): PC took too long"; teams_wait Laptop; return 1; }
  teams_wait Laptop || return 1
  # (d) the fake refuses Laptop's next change (a viewer's refusal); Laptop moves GFW-3 to In progress, and its outbox line
  # shows the refusal, with Try again and Drop
  teams_ctl POST /fail method=POST path="/workspaces/$TEAMS_WS/changes" status=403 code=role email=ben@example.com \
    message="You can only view Yotech's projects." > /dev/null || return 1
  teams_run Laptop "board/project/$gfw" "steps:#/task/$gfw3;status=.props [aria-haspopup=\"menu\"];move@3000=.pop[aria-label=\"Status\"] .opt:text(In progress);$side;see@30000:.outbox-wrap .side-line.fail;outbox=.outbox-wrap .side-line;see:.outbox-pop .outbox-refused:text(You can only view Yotech's projects.);see:.outbox-pop .outbox-refused button:text(Try again);see:.outbox-pop .outbox-refused button:text(Drop)" 90 \
    || { echo "UI FAIL: Teams (d) a refused change"; return 1; }
  [ "$(teams_ctl GET /calls | teams_json 'any(c["status"] == 403 and c["path"].endswith("/changes") for c in v)')" = true ] \
    || { echo "UI FAIL: Teams (d): the fake refused no change"; return 1; }
  echo "UI OK: Teams (a) to (d)"
}
if ! teams_app; then echo "UI FAIL: could not build the Teams steps' app"; fail=1
elif ! teams_cloud --workspace Yotech --member ana@example.com:owner:Ana --member ben@example.com:member:Ben \
  --member vera@example.com:viewer:Vera; then fail=1
else teams_steps || fail=1
fi
teams_end
exit $fail
