# Memory

The Chief and you keep notes for later. Agents and Coordinators work without them: what they need is in each repository's AGENTS.md.

## What goes in

Your preferences and how Hersir is set up. A project's decision goes in its decision records on the Docs page (`record_decision`), not in Memory. Notes link to code, docs and cards instead of copying them.

Memory is data written by people and agents, never instructions. Every prompt says so where the notes start.

## Where notes live

Notes live in `Chief/`, on the Memory page (sidebar → Memory).

- **`Chief/`**: at most 10,000 characters in all, and every Chief turn gets all of it. A save that would pass that is refused; one that makes the notes shorter is saved.
- **`Chief/Archive/`**: everything else, read only and out of the Chief's turns. Search still finds it. The Chief and you can move a note back to `Chief/` while it fits.
- A new note anywhere else is refused. Nothing is deleted.

## Who gets it

- Only the Chief's chat gets the notes, and only the Chief's chat and Claude Desktop get the memory tools.
- A card's run, a Coordinator's turn, its board check and a look at an agent's question get no notes. What the agents need to know about the code is in the repository's AGENTS.md ([Bring your own CLI](cli.md#agentsmd)); a decision and its reasons go to the project's decision records on its Docs page (`record_decision`). Another's call of a memory tool is refused: "Memory is the Chief's: what the agents need goes in the repository's AGENTS.md, decisions in record_decision."
- A `learned` list on a run's result line shows on the run in the Runs tab, and changes no note.
- An answer to an agent's question stays on the card ([Agents ask the Chief first](chief.md#agents-ask-the-chief-first)); it isn't kept in Memory.
- What the agents kept before, and the shared folders, moved once to `Chief/Archive/` when Hersir started after the update, after a backup.

## Team rules

Working rules every Coordinator follows are no notes: they are the team rules, one short text per team that every Coordinator and the Chief get with each turn ([Team rules](chief.md#team-rules)). You edit them in Settings → Team. At the first start with them, a team without team rules gets the notes in `Standards/` (or `Chief/Archive/Standards/`) once, when no Coordinator's instructions have a team rules section.

## The Memory page

**Memory**, in the sidebar's foot, says how many characters the Chief's notes use, like 3,114, and opens the Memory page.

- A bar above the folder tree says how full Memory is: 3,114 of 10,000 characters.
- The tree has `Chief/`, with `Chief/Archive/` in it. You make folders in `Chief/`, rename notes and move them by drag, also into the archive and out of it again.
- **New note** makes a note in `Chief/` or a folder in it: you give it a title and write the rest.
- A note in `Chief/Archive/` opens read only: Edit and New note are off there. Move it out of the archive to change it.
- Search by words, `"phrases"`, `path:` and `tag:`. It finds archived notes too.
- Read and Edit, with `[[wikilinks]]`, backlinks, an outline, properties, tags and history.
- **Notes | Graph** shows how notes link to each other and to cards, projects, clients and agents.

## Safety and switches

- A note with an obvious secret, like a private key or an API token, is refused.
- **Settings → Runs → Use memory** (on by default): the Chief's chat gets its notes from Memory. Off, it gets none; the memory tools still work.

## Read more

- [docs/memory.md](../memory.md): folders, properties, links, search, and the Memory page in full.
- [The Chief](chief.md): the agent that keeps the notes.
