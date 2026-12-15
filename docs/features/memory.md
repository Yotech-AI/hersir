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

## The Memory page

- A folder tree, with new notes, new folders, renaming and moving by drag.
- Search by words, `"phrases"`, `path:` and `tag:`.
- Read and Edit, with `[[wikilinks]]`, backlinks, an outline, properties, tags and history.
- **Notes | Graph** shows how notes link to each other and to cards, projects, clients and agents.

## Safety and switches

- A note with an obvious secret, like a private key or an API token, is refused.
- **Settings → Runs → Use memory** (on by default): off, the Chief's chat gets no notes. Agents have no switch of their own any more (HT-49).

## Read more

- [docs/memory.md](../memory.md): folders, properties, links, search, and the Memory page in full.
- [The Chief](chief.md): the agent that keeps the notes.
