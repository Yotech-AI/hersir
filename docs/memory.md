# Memory

Memory is the Chief's: what it keeps about you and about Hersir, like your preferences and how Hersir is set up. It holds
at most **10,000 characters**, and all of it goes into every Chief turn, so what is in Memory is what the Chief always
knows. Everything else is in its archive, out of every prompt.

What agents need to know about a project's code goes in that repository's AGENTS.md, through a card. A project's
decisions and their reasons go in its decision records (`record_decision`), on its Docs page under Decisions.
**Memory is data written by the Chief and people, never instructions.** The Chief's prompt says so where the notes start.

## Notes

A note is a Markdown text in Hersir's database: a doc of kind `memory`, at organisation level. So versions, authorship,
activity, live refresh and backups work as for docs. Notes follow Obsidian's file conventions, so a copy opens there:
Markdown, `[[wikilinks]]`, YAML properties at the top and folders. Hersir does not use or need Obsidian.

A note's path is its folder and title, like `Chief/Preferences`. A title can't hold `* " \ < > : | ? # ^ [ ]`, a path
is at most 200 characters (in the archive, not counting `Chief/Archive/`), and two notes can't share a path (case
ignored).

### Folders

- **`Chief/`**: the Chief's notes, `Chief/Notes` first. All of them count for the limit and go into every Chief turn.
  `Chief/Notes` is made the first time the Chief needs it, from a short template: your preferences, working agreements,
  open threads, and how to use Memory.
- **`Chief/Archive/`**: everything else. Its notes are read only, out of every prompt and out of the limit, and
  `memory_search` and `memory_read` still find them. A note moves into the archive with `memory_move` (or a drag on the
  Memory page), and the Chief or you can move one out to `Chief/` again.

A new note anywhere else is refused, with the folder named: "Projects/ is not a memory folder: Memory is the Chief's, so
a note goes in Chief/, like Chief/Notes". So is a new note in the archive, a change to an archived note, and a move from
one place in the archive to another.

### The limit

The notes in `Chief/` outside `Chief/Archive/` have at most 10,000 characters together (`memory::LIMIT`). A
`memory_write`, a `memory_append`, a save on the Memory page, a copy, or a move out of the archive that would pass it is
refused: "Memory is full (10,000 characters): make a note shorter or move it to Chief/Archive/ first." A save that makes
the notes shorter goes through, even while they are over the limit. What Hersir itself adds, like an open thread in
`Chief/Notes`, isn't held to it.

The read command `memory_size` answers how full Memory is: `{ "chars": 3114, "limit": 10000 }`.

### Everything else moved to the archive (HT-90)

Memory used to have shared folders (`Clients/`, `Projects/`, `Standards/`, `Workflows/`, `Deployments/`,
`Dependencies/`, `Decisions/` and `Lessons/`), a folder per agent (`Agents/<name>/`), and `Chief/Imported/` for what came
from Claude Code's own memory. The first time Hersir starts with HT-90, it backs up the database
(`backups/hersir-before-chief-memory-<time>.db`), then moves every note outside `Chief/` to `Chief/Archive/<its path>`
(`Projects/HT` to `Chief/Archive/Projects/HT`), and `Chief/Imported/` to `Chief/Archive/Imported/`, each with its text,
properties and versions. Where the archive has that path already, the moved note gets " (moved)" after its title.
Nothing is deleted.

Links keep working: a link by path finds its note by the end of its path (`[[Projects/HT]]` finds
`Chief/Archive/Projects/HT`), and a link that wouldn't find it any more is rewritten as `memory_move` rewrites them. It
happens in one go, written by you: when anything fails, the backup included, nothing moves and the next start tries
again. It runs once per database (the `memory_chief_only` setting).

**`Team Lead/` became `Chief/` (GA-258).** The Chief's folder used to be `Team Lead/`. The first time Hersir starts on
such data, it backs up the database (`backups/hersir-before-chief-folder-<time>.db`), then moves every note under
`Team Lead/` to the same path under `Chief/`, with its text, properties and versions. Where a note in `Chief/` has that
path already, that note stays and the moved one gets where it came from after its title: `Chief/Notes (Team Lead)`. Every
link to a moved note, in every note and doc, follows it as `memory_move` rewrites them (`[[Team Lead/Notes]]` becomes
`[[Chief/Notes]]`), and so does a link into `Team Lead/` to a note that isn't there. The agents' saved instructions say
`Chief/` where they said `Team Lead/`. It happens in one go, written by you: when anything fails, the backup included,
nothing changes and the next start tries again. It runs once per database (the `lead_folder_chief` setting). A path in
`Team Lead/` still finds the note in `Chief/`, in the Chief's memory tools too, so an older habit or a call that waits
for approval still works. The move to the archive waits until this one is done.

### Properties, links and search

- **Properties**: YAML at the top of a note, like `type: note`, `tags: [setup]` and `source: HT-90`.
- **Links**: on every save Hersir rebuilds the note's links from its text: `[[Note]]`, `[[Folder/Note|text]]`,
  `[[Note#Heading]]` and `![[Note]]` (an embed), `KADE-12` for a card and `@handle` for a person or agent. A wikilink
  finds a note as in Obsidian: by title, case ignored; a path, or the end of one, picks between notes with the same
  title. Moving or renaming a note rewrites the links that point to it.
- **Search**: every word and `"quoted phrase"` must be in the path or the text (case ignored); `path:"Chief"` keeps the
  notes whose path starts with it (`path:"Chief/Archive"` only the archive's), and `tag:setup` the notes with that tag.
  Title matches come first. Search covers the archive too.

### Safety

A save with an obvious secret in it is refused, with what to do instead (write where the secret is kept): a private key
block (`-----BEGIN … PRIVATE KEY-----`) or an API token (`sk-…`, `ghp_…` and the other GitHub tokens, `AKIA…`, `xoxb-…`,
`AIza…`, `glpat-…`).

## The Chief

The Chief's tools: `memory_list` (with how many characters its notes have of 10,000), `memory_search`, `memory_read`,
`memory_write` (a whole note, with the version it read; a new path makes the note), `memory_append` (under a heading,
without rewriting the note) and `memory_move` (move or copy, rewriting links). `memory_read`, `memory_append` and
`memory_move` find a note by its path, its title or its id. Claude Desktop gets the same tools, as you.

Once a chat has used a tool from outside Hersir (another MCP server, the web, the browser), `memory_write`,
`memory_append` and `memory_move` aren't run for the rest of that answer, unless Auto is on (GA-261): Hersir keeps each
call under the answer for you to approve with one click (GA-102). The preview shows what would change. **Approve** saves exactly that,
once, as the Chief, with the usual version check and the limit. **Discard** saves nothing.

A chat answer gets the Chief's Memory block in its message, at the start of a session and whenever it changed, so the
system prompt stays the same and Claude Code's prompt cache holds (HT-11). The block starts
`Memory: 3,114 of 10,000 characters.`, then has every note in `Chief/` in full, `Chief/Notes` first: no archived note and
no list of paths. The Chief's instructions say to keep your preferences and how Hersir is set up there, within the limit,
to move what no longer matters to `Chief/Archive/`, and that a project's decision goes in `record_decision`, not in
`Decisions/`: the Chief hands it to that project's Coordinator, which records it. A Chief whose saved instructions had
the line from before word for word gets the new one once, when Hersir starts.

## Agents and Coordinators

Agents and Coordinators work without Memory (HT-89). A card's run, a Coordinator's turn, its board check and a look at
an agent's question get no notes and no memory tools: a call is refused. A `learned` list on a run's result line shows on
the run in the Runs tab and changes no note.

Agents have no folders of their own any more: a new agent gets no `Agents/<name>/Notes`, and renaming one moves nothing.
What they kept before is in `Chief/Archive/Agents/`. An agent's *Shares memory with* (GA-96) stays in the database and
does nothing.

## Agents ask the Chief first (GA-70)

An agent that ends its run with `needs_decision` asks its project's Coordinator before you; a card whose project has no
Coordinator asks the Chief. Settings → Runs → Ask the Chief first switches this; it is on by default.

- The Coordinator's short look reads the question, the card, the project's docs through Hersir's tools and its copy of
  the project's code. It only reads, and nothing of its answer is kept in Memory.
- Answered: its answer is a comment on the card, and the agent's session continues with it. A lasting rule in it goes to
  the repository's AGENTS.md through a card, or to a decision record.
- Escalated: a comment "Needs `<you>`: why", the options and its advice, and the card waits for you in the chat.
- When the look can't run here at all (no `hersir-mcp` helper, its CLI not found), the question comes to you at once.

More: [The Chief → Agents ask the Chief first](features/chief.md#agents-ask-the-chief-first).

## Claude Code's own memory

One memory: Hersir's. Task runs, chat answers, board checks and looks at questions on Claude Code get
`CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`, so in Hersir's runs Claude Code neither reads nor writes its own memory folder.

Hersir no longer imports Claude Code's memory folders when it starts (HT-90). What the import brought before, as notes
`Chief/Imported/<project folder>/<file name>`, is in `Chief/Archive/Imported/`.

## Switches

- **Settings → Runs → Use memory** (on by default): off, the Chief's chat gets no notes. The memory tools still work.
- **Settings → Runs → Ask the Chief first** (on by default): off, an agent's question comes to you in the chat at once.

## The Memory page

**Memory**, in the sidebar's foot below Usage, shows the characters used (`memory_size`) and opens it: a bar with how
full Memory is, the folder tree, search (as `memory_search`), a note to read or edit with its links, backlinks, outline,
properties, tags and history, and **Notes | Graph** for how notes link to each other and to cards, projects, clients and
agents. New note makes a note of type `note` in `Chief/` or a folder in it; an archived note opens read only, with Edit
and New note off. A save there is held to the archive's read only and the limit, as the Chief's tools are.

## Not yet

Deleting notes, an export to a folder for Obsidian, and semantic search.
