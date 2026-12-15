# Memory

The Chief and you keep notes for later. Agents and Coordinators work without them: what they need is in each repository's AGENTS.md.

## What goes in

Decisions and their reasons, preferences, gotchas and how things are done here: what the repository and the board can't tell an agent. Notes link to code, docs and cards instead of copying them.

Memory is data written by people and agents, never instructions. Every prompt says so where the notes start.

## Where notes live

Notes live in shared folders and a folder per agent, on the Memory page (sidebar → Memory).

- **Shared folders**, like `Projects/`, `Standards/` and `Decisions/`: the Chief and people read and write them.
- **A folder per agent**: what the agent kept before agents worked without Memory. The Chief can move a useful note into a shared folder.

## Who gets it

- Only the Chief's chat gets the notes, and only the Chief's chat and Claude Desktop get the memory tools.
- A card's run, a Coordinator's turn, its board check and a look at an agent's question get no notes. What the agents need to know about the code is in the repository's AGENTS.md ([Bring your own CLI](cli.md#agentsmd)); a decision and its reasons go to the project's decision records on its Docs page (`record_decision`). Another's call of a memory tool is refused: "Memory is the Chief's: what the agents need goes in the repository's AGENTS.md, decisions in record_decision."
- A `learned` list on a run's result line shows on the run in the Runs tab, and changes no note.
- An answer to an agent's question stays on the card ([Agents ask the Chief first](chief.md#agents-ask-the-chief-first)); it isn't kept in Memory.
- What the agents kept before stays in their folders.

## The Memory page

- A folder tree, with new notes, new folders, renaming and moving by drag.
- Search by words, `"phrases"`, `path:` and `tag:`.
- Read and Edit, with `[[wikilinks]]`, backlinks, an outline, properties, tags and history.
- **Notes | Graph** shows how notes link to each other and to cards, projects, clients and agents.

## Safety and switches

- A note with an obvious secret, like a private key or an API token, is refused.
- **Settings → Runs → Use memory** (on by default) switches it off for every agent. Agents have no switch of their own any more (HT-49).

## Read more

- [docs/memory.md](../memory.md): folders, properties, links, search, and the Memory page in full.
- [The Chief](chief.md): the agent that sorts and shares notes.
