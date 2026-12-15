# An AGENTS.md per repository, and Hersir's Memory for the Chief only

Research for HT-69 by the R&D Agent, 14 December 2026; the sizes of Jefsev's Memory added on 15 December. A plan, no code.

- **[V]** = verified: in this repository (file and line, on main at `793fb7b`), in the installed CLIs, or in a primary source (listed in [Sources](#8-sources) with the date read). **[I]** = my judgement.
- The repository is Hersir at `793fb7b` (main, 14 Dec), which is ahead of the release Jefsev runs, **v0.24.0** (`5fdff89`, 10 Dec). Where the two differ for this card, both are named.
- Section numbers follow the card's "Deliver" list: 2 is what uses Memory today, 3 how each CLI reads AGENTS.md, 4 and 5 the proposal, 6 the build cards.

## 1. Summary

- **Memory today** is one store with three kinds of reader: every agent's card run (a Memory block of up to 10,000 characters, chosen by project, client and role), the Chief (its own `Chief/` notes in full plus the paths of all others), and since HT-44 each project's Coordinator (as an agent). Agents write it only through `learned` lines on their result line; the Chief, the Coordinators' answers to questions and people write the rest. The full map with file and line is in [section 2](#2-what-uses-memory-today).
- **Jefsev's Memory is 477 notes and 7.56 million characters** (7,988 versions), read on 15 Dec with a read-only query Jefsev ran ([2.7](#27-sizes-of-jefsevs-memory)). Agents' folders hold 3.5 million (QA alone 1.5 million, one note of 300,231), the Chief's archive 2.5 million, the shared folders 0.93 million; the Chief's live notes are 3,114 characters. A run sees at most 6,000 characters of it in full, under 0.1%: most of what agents learned is never read again.
- **Findings that matter for the plan** ([2.4](#24-gaps-found-on-the-way)). (1) Notes reach runs by `applies_to:` and `project:`, so a note about one package can fill a run on another project: this very run (HT) got 4,191 characters about the Twill AI assistant, cut to fit. (2) Coordinators are told to keep notes in `Projects/`, but the write rule only lets an agent write its own folder, so those writes are refused. (3) The Chief's prompt counts `Chief/Archive/` as live notes: two archived notes fill its 6,000 characters in every session.
- **How the CLIs read AGENTS.md:** Codex reads it natively (32 KiB for all files together). Claude Code reads it natively since 2.1.277, **only when the project has no CLAUDE.md**; otherwise a CLAUDE.md that imports it (`@AGENTS.md`) is the documented way. Gemini reads `GEMINI.md` unless `context.fileName` names AGENTS.md.
- **`--setting-sources user`** (every card run on Claude Code in v0.24.0, the release Jefsev runs, GA-263) **skips the repository's CLAUDE.md**, per Anthropic's SDK docs; the CLI page doesn't say it outright. On main, HT-19 (merged today) starts card runs with `user,project,local`, so they load it. The Chief and Coordinators work in folders of their own, so they never load a repository's file.
- **Recommendation:** project knowledge goes in each repository's AGENTS.md, which agents keep up to date in their own pull requests within a limit of 10,000 characters of the project's own text. Decisions go to the project's Docs (decision records). Hersir's Memory becomes the Chief's: `Chief/` with a limit of 10,000 characters that all goes into every Chief turn, and `Chief/Archive/` (where the Chief already keeps 59 old notes) for everything else, out of every prompt and the limit. Nothing is deleted. The agents' 3.5 million characters are archived, not carried over; each project's Coordinator distils its shared notes into the project's AGENTS.md card.
- **Build cards:** five for HT in two features ([section 6](#6-proposed-cards)), plus one AGENTS.md card per other project for the Chief to make.

## 2. What uses Memory today

### 2.1 The store and its rules

A note is a row in `docs` with `kind = 'memory'`, a path (folder and title), a scope (`shared` or `agent`) and an owner (`crates/gizai-core/src/memory.rs:93-112`, `:246-247`) [V]. Versions, links and secrets checks come from docs (`crates/gizai-core/src/docs.rs:107`, `:119`) [V].

| What | Where | Value |
|---|---|---|
| Shared folders | `memory.rs:16` | `Clients`, `Projects`, `Standards`, `Workflows`, `Deployments`, `Dependencies`, `Decisions`, `Lessons` |
| Own folders | `memory.rs:18-27` | `Agents/<name>/`, `Chief/` (was `Team Lead/`), `Chief/Imported/` |
| Note types | `memory.rs:31` | client, project, standard, workflow, deployment, dependency, decision, lesson, note |
| Caps in a prompt | `memory.rs:33-40` | 6,000 characters in full (3,000 own when the card has shared notes), 4,000 for the list of the rest; a `learned` line at most 300 |
| Who | `memory.rs:43-91` | `Lead` (the Chief), `Person`, `Agent`, `Shares` (an agent in a group). A Coordinator is an `Agent`: it has `is_lead = 0` (`crates/gizai-core/src/coordinator.rs:165`) |
| Read rule | `memory.rs:127-132` | the Chief and people read everything; an agent reads the shared folders and its own |
| Write rule | `memory.rs:136-141`, refusal `:410-418` | the Chief and people write everything; an agent writes only its own folder |
| On or off | `memory.rs:2403-2427` | the setting `memory_on` (Settings → Runs → Use memory) and each agent's `agent_configs.use_memory` |

### 2.2 Readers: who gets which notes

| Reader | How | File and line |
|---|---|---|
| **An agent's card run** (Backend, Frontend, QA, DevOps, Design, R&D, any role) | A Memory section after the task: its own notes (`Agents/<name>/Notes` first, then its note for the card's project `Agents/<name>/<KEY>`), then the shared notes whose `project:`, `client:` or `applies_to:` match; never a note of another project or client. Only a new run; a continued one has it in its session. The notes given are kept on the run for the Runs tab. | `src-tauri/src/runs.rs:1541-1542` → `src-tauri/src/memory.rs:39-60` (`run_block`) → `crates/gizai-core/src/memory.rs:2298-2400` (`prompt_block`, the agents' intro `:2336-2339`); `crates/gizai-agents/src/prompt.rs:134-139` (`with_memory`), used at `runs.rs:1562`; `record_given` `memory.rs:2431-2438`; Runs tab `src/components/RunHistory.tsx:89-92` |
| **The Chief's chat** | Its own notes (`Chief/`, `Notes` first) in full up to 6,000 characters, then the path of every other note up to 4,000; `Chief/Imported/` as one line. Since HT-11 it goes in the message at a session's start and whenever it changed, not in the system prompt. | `src-tauri/src/chat.rs:1485-1492`, `:1415-1430` (`told_lines`), `:1869-1871` → `src-tauri/src/memory.rs:20-34` (`lead_block`); the Chief's intro `memory.rs:2330-2334` |
| **The Chief's board check and its look at a question** (a card without a project) | The same block at the end of the system prompt. | `chat.rs:1863-1866` (`memory_part`), `:2844` |
| **The Chief's run on a card** (lead role) | The same as its chat (`Who::Lead`). | `src-tauri/src/memory.rs:43-54` |
| **A Coordinator** (HT-44, one per project) | As an agent of role `coordinator`: its own folder `Agents/<KEY> Coordinator/` and the shared notes for its project, in its chat turns, its board checks and its looks at agents' questions (HT-47). | `chat.rs:1487-1489`, `:2381-2386` (`coordinator_memory_part`), `:2433`, `:2838` |
| **The memory tools** (`memory_list`, `memory_search`, `memory_read`) | Over Hersir's MCP server: the Chief's chat (`CHIEF_TOOLS`), the Coordinators, board checks, a look at a question (reads only), and Claude Desktop (as you, so everything). Card runs have no Hersir MCP tools, so no memory tools. | definitions `src-tauri/src/tools/mod.rs:907-919`, dispatch `:530-535`, `CHIEF_TOOLS` `:215-222`; `src-tauri/src/tools/memory.rs:9-16` (the agent with Chat on counts as the Chief); the question's rule "you can't … write memory here" `chat.rs:2851-2853` |
| **A project's Docs page → Decisions** | Shared notes in `Decisions/` or of `type: decision` whose `project:` is the project, next to the decision records of `record_decision`. | `crates/gizai-core/src/devdocs.rs:62-83`; `src-tauri/src/devdocs.rs:78-79` |
| **People** | The Memory page, the sidebar, Ctrl+K, the agent page's link to an agent's `Notes`. | [2.5](#25-the-memory-page-the-sidebar-the-switches) |

### 2.3 Writers: who adds what, where

| Writer | What it writes | Where it lands | File and line |
|---|---|---|---|
| **An agent's `learned` list** on its HERSIR_RESULT line | At most 20 lines, each at most 300 characters, labels taken off, a line with a secret left out | Under `## Learned` in `Agents/<name>/<KEY>` (the card's project; made from a template the first time), else `Agents/<name>/Notes`; in a group, the owner's folder with who learned it; the Chief's in `Chief/Notes` | parse `crates/gizai-agents/src/outcome.rs:75-93`; `src-tauri/src/runs.rs:1962`, `:2028-2030`; `src-tauri/src/memory.rs:95-109` (`save_learned`); `crates/gizai-core/src/memory.rs:1285-1334` (`learned`), template `:1273-1276` |
| **The Chief** with `memory_write`, `memory_append`, `memory_move` | Anything, any folder | As asked; after a tool from outside Hersir in the same answer, the write waits for your Approve | `src-tauri/src/tools/memory.rs:53-72`; `crates/gizai-core/src/pending.rs:13`; previews `src-tauri/src/tools/preview.rs:60-62` |
| **A Coordinator** with the same tools | Its instructions say "Keep your project's notes in Memory under Projects/" | Refused for `Projects/` (an agent writes only its own folder); works in `Agents/<KEY> Coordinator/` | `crates/gizai-core/src/seed.rs:245`; `memory.rs:136-141`, `:410-418` |
| **An answer to an agent's question** (the Chief's look, now the Coordinator's, HT-47) | The answer, as the Chief, linked to the card | The shared note the result names (`"memory":{"path","text"}`), else a dated line in `Decisions/<project name>`, made with `type: decision` and `project:` | `crates/gizai-core/src/questions.rs:402-448` (`decisions_path`, `remember`); called at `src-tauri/src/ask_lead.rs:218`; the rule in the prompt `chat.rs:2856-2860` |
| **Your answer to an escalated question** | What people wrote on the card since | `Decisions/<project name>`, as the Chief | `questions.rs:457-490` (`learn_from_person`) |
| **People** on the Memory page | New notes, edits, renames, moves | Any folder | `src-tauri/src/commands.rs:350-392`; the page saves through the doc API (`src/components/memory/NotePane.tsx:8`) |
| **The import of Claude Code's own memory** (GA-85), at every start | Each `projects/*/memory/*.md` of Hersir's own places, once per file | `Chief/Imported/<folder>/<file>` and an open thread in `Chief/Notes` | `src-tauri/src/lib.rs:806` → `src-tauri/src/memory.rs:68-89`; `crates/gizai-core/src/memory_import.rs:120` (`places`), `:207` (`import`), `:502` |
| **Hersir at start** | One-time moves: `Team Lead/` → `Chief/` (GA-258), groups (GA-96), learned lines into notes per project (GA-172), an `Agents/<name>/Notes` for each agent | Those folders | `src-tauri/src/lib.rs:353-372`; `memory.rs:1922`, `:1605`, `:1828`, `:1248` |
| **Making, renaming, grouping an agent** | Its `Notes`, its folder's name, a group's folder | `Agents/` | `crates/gizai-core/src/team.rs:439`, `:450`, `:454`, `:529`, `:554`, `:556`; `crates/gizai-core/src/templates.rs:1318` |
| **The DevOps role** | Reports deploy facts as `learned` lines; the Chief folds them into `Deployments/<KEY>` | `Agents/DevOps Agent/<KEY>`, then `Deployments/<KEY>` | `crates/gizai-core/roles/devops.md:32-47` |

The instructions that make agents write: the same `## Memory` paragraph in `crates/gizai-core/roles/backend.md:29-30`, `frontend.md:29-30`, `qa.md:35-36` and `devops.md:55-56` [V]; Design and other roles get Backend's or Frontend's text (`seed.rs:265-294`). Agents' saved instructions are copies: the R&D Agent's own (this run's prompt) has the same paragraph. The Chief: `seed.rs:257` and its `Chief/Notes` template, which still sends it to the shared folders (`memory.rs:1193-1201`). The Coordinator: `seed.rs:245`.

### 2.4 Gaps found on the way

1. **Coordinators can't keep what they are told to keep.** `seed.rs:245` says "Keep your project's notes in Memory under Projects/", but a Coordinator is `Who::Agent` (`memory.rs:79-91`, `coordinator.rs:165`) and `can_write` refuses a shared folder: "you can't write Projects/…: an agent writes only in its own folder" (`memory.rs:410-413`) [V, read in the code; not run]. No test covers it (`src-tauri/tests/it/ht44_coordinators_test.rs:40` only pins the sentence).
2. **Notes reach runs they don't fit.** `applies_to: all` gives a note to every run on every project (`memory.rs:2218-2240`). This run (HT-69) got `Dependencies/Twill AI assistant` (4,191 characters, cut at about 2,000), a package with no Hersir project, and two `Lessons/` notes by path [V, this run's own prompt].
3. **A Coordinator's chat gets the agents' intro**, which asks for a `learned` list on a HERSIR_RESULT line (`memory.rs:2336-2339`), which a chat answer doesn't have [V].
4. **Some texts still say Team Lead**, like the sidebar's comment (`src/components/Sidebar.tsx:263-265`) [V]. Harmless.
5. **The Chief's prompt counts its archive as live notes.** `prompt_block` takes every note under `Chief/` (but `Chief/Imported/`) as the Chief's own, `Notes` first and the rest by path (`memory.rs:2302-2316`), and shows them in full until 6,000 characters are used (`:2347-2378`). With `Chief/Notes` at 3,114 characters, the next two by path, both in `Chief/Archive/` (1,346 and 1,161), fill the rest in every session, and the 4,000 characters of paths after them are almost all archive titles, so the shared and agents' notes are never listed [V: the code and the sizes in 2.7; I: which two notes, worked out by hand].
6. **Agents' notes grow without end.** Each `learned` line is appended, never pruned, and each append saves a new version of the whole note (`docs.rs`, `doc_versions.body_md`): QA's biggest note is 300,231 characters, and agents' folders hold 18,180 dated lines. A run reads the newest 3,000 characters of its own notes at most (2.7) [V].

### 2.5 The Memory page, the sidebar, the switches

| Piece | File and line |
|---|---|
| Memory page (592 lines): tree, search, New note with a type and template, recent changes | `src/pages/MemoryPage.tsx:47-592`; New note `:509-558`; types `src/lib/memory.ts:562-611` (721 lines) |
| Graph and note views | `src/components/memory/` (GraphCanvas 503, MemoryGraph 196, GraphPanel 155, NotePane 343, NoteView 160, WikiPicker 43 lines); `src/lib/graph.ts` (550) |
| Routes `#/memory`, `/shared`, `/agent/<id>`, `/graph` | `src/router.ts:38-48`, `:72`, `:99-101`; `src/App.tsx:39`, `:360` |
| Sidebar: the Chief (every note), then each agent with its count | `src/components/Sidebar.tsx:76-77`, `:146`, `:263-297` |
| Ctrl+K lists notes | `src/components/CommandPalette.tsx:118-180`; `src/lib/palette.ts:7`, `:124` |
| Agent page link to its `Notes` | `src/pages/AgentPage.tsx:62`, `:99`; command `agent_notes` `src-tauri/src/commands.rs:323` |
| Agent form: Use memory, Shares memory with | `src/components/AgentForm.tsx:279-284`, `SharesField` `:104-125`; `src/lib/agents.ts:54-57`, `:88-90`, `:101-109` |
| `shares_memory_with` (GA-96): groups, joining, leaving, the owner renamed or removed | `crates/gizai-core/src/memory.rs:1471-1680` (`set_shares_in` `:1530`, `fold_in` `:1634`); `get_agent`/`create_agent`/`update_agent` take it by name (`docs/memory.md:88-91`) |
| Settings → Runs → Use memory | `src/components/MemorySetting.tsx:16-18`; `src/pages/SettingsPage.tsx:193`; command `set_memory_enabled` `commands.rs:391` |
| Commands | `agent_notes`, `memory_notes`, `memory_create`, `memory_move`, `memory_search`, `memory_recent`, `memory_enabled`, `set_memory_enabled`: `commands.rs:323-392`, `src-tauri/src/lib.rs:973-975`, all on `ALLOWED` in `src-tauri/src/remote/dispatch.rs:306-313`; `src/api.ts:140-153`; `src/types.ts:150-153`, `:327-370` |

### 2.6 The docs and their tests

- `docs/features/memory.md` (47 lines): the user-facing page. **No script pins it word for word**; `scripts/chief-docs.test.mjs:182` checks one link in it, and `scripts/panel-words.test.mjs:14-16` checks every features page's words [V].
- `docs/memory.md` (403 lines): the full model. Pinned by `scripts/chief-docs.test.mjs:120`, `:132-139`, `:203-215`, `scripts/docs-placeholders.test.mjs:77-91`, `scripts/one-long-chat-docs.test.mjs:31-35` and `src-tauri/tests/it/pending_actions_test.rs:992-993` [V].
- Tests on Memory itself, by line count: core `crates/gizai-core/tests/it/memory_test.rs` (1,067), `memory_groups_test.rs` (636), `memory_import_test.rs` (753), `memory_per_project_test.rs` (507), `memory_page_test.rs` (219), `lead_folder_test.rs` (327); app `src-tauri/tests/it/memory_flow_test.rs` (589), `memory_groups_flow_test.rs` (308), `memory_per_project_flow_test.rs` (76), `chief_folder_flow_test.rs` (159), `claude_memory_switch_test.rs` (204); agents `crates/gizai-agents/tests/it/memory_result_test.rs` (48); frontend `src/lib/memory.test.ts` (887), `memoryIndex.test.tsx` (565), `memoryGroups.test.ts` (110), `graph.test.ts` (621), `MemorySetting.test.tsx` (81), `AgentForm.test.tsx:80-84`, `:187-249`, `RunHistoryMemory.test.tsx` (49); the self-test's memory starts `src/selftest.ts:2043`, `:2107`, `:2409`, `:2574`, run by `scripts/ui-test.sh` steps 12-13 (`:274-283`) [V].
- Not this feature: every `run_memory*` file is the memory (RAM) limit of agent runs.

### 2.7 Sizes of Jefsev's Memory

**How they were read.** This repository's rules say "Don't open, copy or change `~/.local/share/gizai`" (`CLAUDE.md`, Never), so I wrote a query and Jefsev ran it on 15 December 2026: `sqlite3 -readonly …/gizai.db < memory-sizes.sql`. It reads folders, counts and lengths only, never a note's text. The query and its output stay in the card's worktree, not committed. Characters as SQLite's `length()` counts them. This doc names folders, agents and project keys, no note titles [V].

**All of Memory: 477 notes, 7,562,402 characters, 7,988 versions.** Each version keeps the note's whole text (`doc_versions.body_md`, `crates/gizai-core/migrations/0001_init.sql:173-181`), so the database holds a good deal more than that [I: the versions' size wasn't measured].

| Folder | Notes | Characters | Biggest note | Dated lines (`- 20…`) | With `applies_to:` | With `project:` |
|---|---:|---:|---:|---:|---:|---:|
| `Agents/` (7 agents, 30 Coordinators) | 139 | 3,516,271 | 300,231 | 18,180 | 1 | 102 |
| `Chief/Notes` | 1 | 3,114 | 3,114 | 0 | 0 | 0 |
| `Chief/Archive/` | 59 | 2,500,770 | 706,454 | 25 | 5 | 33 |
| `Chief/Imported/` (from Claude Code's memory) | 209 | 612,825 | 22,263 | 0 | 0 | 0 |
| `Projects/` | 18 | 567,955 | 89,690 | 104 | 16 | 17 |
| `Deployments/` | 10 | 172,142 | 118,305 | 69 | 10 | 10 |
| `Decisions/` | 25 | 158,854 | 41,415 | 268 | 12 | 22 |
| `Lessons/` | 10 | 20,182 | 8,818 | 1 | 8 | 3 |
| `Dependencies/` | 1 | 4,191 | 4,191 | 0 | 1 | 0 |
| `Workflows/` | 2 | 3,017 | 2,518 | 1 | 1 | 1 |
| `Standards/` | 2 | 1,786 | 1,170 | 1 | 1 | 1 |
| `Clients/` | 1 | 1,295 | 1,295 | 0 | 1 | 0 |
| **All** | **477** | **7,562,402** | 706,454 | | | |

The shared folders together: 69 notes, 929,422 characters.

| Agent's folder | Notes | Characters | Biggest note | Dated lines |
|---|---:|---:|---:|---:|
| `Agents/QA Agent` | 26 | 1,547,967 | 300,231 | 8,065 |
| `Agents/Backend Agent` | 24 | 823,986 | 152,820 | 4,266 |
| `Agents/Frontend Agent` | 21 | 747,051 | 190,549 | 3,899 |
| `Agents/Design Agent` | 11 | 192,218 | 61,494 | 1,016 |
| `Agents/DevOps Agent` | 14 | 125,461 | 63,578 | 642 |
| `Agents/R&D Agent` | 9 | 42,594 | 19,159 | 231 |
| `Agents/Cyber Security Agent` | 4 | 11,721 | 8,682 | 58 |
| `Agents/HT Coordinator` | 1 | 18,186 | 18,186 | 0 |
| `Agents/DSO Coordinator`, `Agents/SDH Coordinator` | 1 each | 1,471 and 1,379 | | 2 and 1 |
| the 27 other Coordinators' folders | 1 each | 156 to 159 each (the empty template) | | 0 |

**Agents' notes per project** (`Agents/<name>/<KEY>`, all agents together): GA 672,419 (7 notes), DSO 649,857 (7), SDH 415,499 (6), UNIV 375,706 (5), OO 357,670 (6), YO 240,520 (4), DU 130,624 (4), HT 118,537 (4), DST 92,642 (6), GW 77,307 (4), QC 62,947, APPI 57,610, BEYO 57,063, DOVE 35,863, MN 33,408, EUQR 32,820, HC 23,327, then 11 projects under 10,000 each; the agents' `Notes`: 37 notes, 28,559. **Decision records** on Docs pages (`record_decision`): UNIV 16, SDH 3, DSO 1.

**What the numbers say** [I]:
- A card run gets at most 6,000 characters of notes in full, 3,000 of them its own (`memory.rs:33-38`): under 0.1% of Memory. On GA, an agent's own GA note averages 96,000 characters (672,419 over 7 notes), so a run sees its newest 3% or so. The rest of 18,180 learned lines is kept but not read.
- The Chief's live notes fit easily: `Chief/Notes` is 3,114 characters. Its archive (2.5 million) is where the size is, and it leaks into its prompt (gap 5).
- What is worth carrying into repositories is in the shared notes: 929,422 characters, mostly `Projects/` (18 notes, about 31,500 each) and `Deployments/` (10, about 17,200 each). Too long to paste into cards as they are; each project's Coordinator can read and distil them (it reads the shared folders, `memory.rs:127-132`).
- `Chief/Imported/` holds 209 notes from Claude Code's own memory that wait to be sorted (GA-85).
- 30 Coordinators, so 30 active projects; only HT's Coordinator wrote notes of size (in its own folder, as `Projects/` is refused: gap 1).

## 3. How each CLI reads AGENTS.md

### 3.1 Per CLI

| | Claude Code | Codex CLI | Gemini CLI |
|---|---|---|---|
| Its own file | `CLAUDE.md`, `.claude/CLAUDE.md`, `CLAUDE.local.md`, from the working folder up; `~/.claude/CLAUDE.md`; a managed file; `.claude/rules/` [V: memory docs] | `AGENTS.md` (or `AGENTS.override.md`) from the git root down to the working folder, one per folder, plus `~/.codex/AGENTS.md` [V: Codex AGENTS.md guide] | `GEMINI.md` in `~/.gemini/`, the workspace and its parents, and folders a tool touches [V: gemini-md.md] |
| AGENTS.md | **Native since 2.1.277, only when the project has no CLAUDE.md** (setting *Project instructions*: `claude-md-or-agents-md` by default; also `claude-md-and-agents-md`, `claude-md`, `managed-only`; read only from user, `--settings` or managed settings) [V: memory docs; changelog 2.1.277; the strings are in the installed 2.1.341 binary]. With a CLAUDE.md: import it with `@AGENTS.md` (the docs' advice; a symlink works but not for Windows users) [V] | Native: it is Codex's own file [V] | Only when `context.fileName` names it, like `["AGENTS.md", "GEMINI.md"]`; the default is `GEMINI.md` (`DEFAULT_CONTEXT_FILENAME`) [V: configuration docs, source] |
| Imports | `@path`, relative to the importing file, four hops deep, not inside code spans; a path outside the working folder asks once in an interactive session [V] | none | `@file.md`, five levels [V] |
| Size | "target under 200 lines"; a warning from 40,000 characters per file; a file over 4 MiB is skipped [V] | `project_doc_max_bytes`, **32 KiB for all files together**; past it the file is cut and later ones skipped, with a warning [V: docs and `codex-rs/core/src/agents_md.rs`] | none documented [V] |
| Headless | the same in `-p` [I: nothing says otherwise] | `codex exec` loads it the same way (its tests `exec_includes_workspace_agents_md_in_request`); no flag skips it [V] | the same [I] |
| Installed here | 2.1.341 (`/usr/lib/claude-code`) [V] | 0.175.0 [V] | a mise shim; version not read [V] |

### 3.2 `--setting-sources user` and the files Hersir's runs load

**What the docs say.** The CLI reference only says the flag is a "Comma-separated list of setting sources to load (`user`, `project`, `local`)". The Agent SDK page, whose `settingSources` the SDK passes to the same CLI, says `"project"` covers "project CLAUDE.md and `.claude/rules/*.md`", `"user"` covers "user CLAUDE.md", `"local"` covers "CLAUDE.local.md", and "To load CLAUDE.md project instructions, include `"project"` in `settingSources`". The memory page adds "Project rules are skipped if you exclude `project` from `--setting-sources`" [V, read 14 Dec]. **So with `--setting-sources user`, Claude Code loads `~/.claude/CLAUDE.md` but not the repository's CLAUDE.md, `.claude/CLAUDE.md`, rules or CLAUDE.local.md** [I: the CLI page doesn't say it in so many words; the SDK page and the rules sentence do; a scratch run with `/context` would settle it, which this run may not do]. Whether it also stops the built-in AGENTS.md reader is not documented [I: likely, as it reads the file as project instructions].

**What Hersir passes, per run** [V]:

| Run | v0.24.0 (installed) | main `793fb7b` | Working folder | Loads the repository's file? |
|---|---|---|---|---|
| A card run on Claude Code | `--setting-sources user` (`git show v0.24.0:crates/gizai-agents/src/claude.rs`, line 82) | `--setting-sources user,project,local` (HT-19: `crates/gizai-agents/src/claude.rs:10`, `:121-123`; `crates/gizai-agents/src/cli.rs:186-201`) | the card's worktree | **v0.24.0: no** (only because the role text says "Follow the project's own conventions and docs (README, CLAUDE.md, AGENTS.md …)", `roles/backend.md:7`, does an agent read it). **main: yes**, CLAUDE.md; AGENTS.md only when there is no CLAUDE.md or it imports it |
| A card run on Codex | `codex exec` | the same (`cli.rs:226-262`) | the worktree | yes, AGENTS.md from the git root down |
| A card run on Gemini | `GEMINI_CLI_SYSTEM_SETTINGS_PATH` to a copy of your system settings with `advanced.ignoreLocalEnv` (GA-322) | the same (`cli.rs:333-349`, `:408`) | the worktree | `GEMINI.md` yes; AGENTS.md no |
| The Chief's chat, board check, look at a question | `--restricted`, which Hersir describes as "ignore user, project and local settings files" (`git show v0.24.0:src-tauri/src/chat.rs`, lines 1643, 1927, 2137) | your CLI's own setup, no flag (HT-17: `claude.rs:66-70`, `src-tauri/src/chat.rs:2048-2066`) | `<data>/lead` (`chat.rs:2083-2086`) | no: no repository there |
| A Coordinator's chat, board check, look at a question | — | the same as the Chief's | `<data>/coordinators/<KEY>` (`src-tauri/src/coordinator.rs:105-107`); its code copy only through `--add-dir` | no: "By default, CLAUDE.md files from these directories are not loaded" (`--add-dir`), unless `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1` [V: memory docs] |
| The model list probe | `--setting-sources user` | the same (`crates/gizai-agents/src/models.rs:70`) | — | not needed |

Two more facts: `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`, which every Hersir run on Claude Code sets (`claude.rs:7`, `:86-90`; `cli.rs:196`), turns off only auto memory, not CLAUDE.md [V: env-vars docs]. Hersir sets neither `CLAUDE_CODE_DISABLE_CLAUDE_MDS` nor `--bare`, which would turn CLAUDE.md off [V].

### 3.3 What Jefsev's repositories have today

Read only, in `~/Herd`, 14 Dec [V]. Bytes; "Boost" is Laravel Boost's generated block (`<laravel-boost-guidelines>`), rewritten by `php artisan boost:update`.

| Repository (project, where known) | CLAUDE.md | AGENTS.md | Notes |
|---|---|---|---|
| `gizai` (GA, HT) | 5,391 | — | Hersir itself |
| `otus-os` (OO) | 148 | 8,832 | already the pattern: CLAUDE.md is a stub with `@AGENTS.md` |
| `stapsgewijz` (YO) | 17,033 | 17,033 | the same text twice; 17,019 of it Boost; own rules in `.ai/guidelines/stapsgewijz.md`; Boost writes for six agents |
| `spoorwegmuseum` (MN) | 15,574 | — | 15,436 Boost; Boost writes for Claude Code only |
| `quiz-cms` (QC) | 9,054 | — | all Boost |
| `gizai-website` (GW) | — | — | none |
| `euqr` (EUQR [I]) | 7,922 | 7,641 | nearly all Boost; the two differ |
| `beyonder_v2` (BEYO [I]) | 10,394 | — | all Boost |
| `unividual-university` (UNIV [I]) | — | — | none |
| others in `~/Herd` | | | `donaseen`, `doq-statistieken`, `sts_dias`: the same text twice; `doq-studio`, `hersir-cloud`, `matomo`: AGENTS.md only; `nieuwbouwers` 130,859 and `3r` 30,344 CLAUDE.md; whether they are Hersir projects is in the database, not read |

The project keys of MN, QC, YO, OO and GW come from `docs/research/screenshots.md:614`; EUQR, BEYO and UNIV from Memory's notes [I].

## 4. The feature and its options

### 4.1 What Jefsev asked

"Yes AGENTS.md per repo and proper use of it so not to bloated. And i would suggest only having Memory for the Chief and strictly about the system and settings and user preferences." In the card's words: each repository gets a short AGENTS.md, kept up to date through cards, with a size limit and a rule on what belongs; Memory is the Chief's only, with a size limit shown in Memory; the agents' and shared folders go or move.

### 4.2 Where project knowledge lives: options

| | A. AGENTS.md in the repository, agents keep it in their pull requests **(recommended)** | B. AGENTS.md, written only by cards the Coordinator plans from agents' `learned` lines | C. Keep Memory for agents, smaller and stricter |
|---|---|---|---|
| How | Agents read it (natively or told to). When an agent learns something the next one needs, it adds a line to AGENTS.md in the same pull request, within the limit. QA sees it in the diff. The Coordinator plans a "make AGENTS.md shorter" card when it is over. | Agents keep giving `learned` lines; Hersir keeps them on the run; the Coordinator gathers them into an AGENTS.md card now and then. | Fix routing (`applies_to`), cap notes, keep agents' folders. |
| For | One place, versioned with the code, works on every CLI and for people; review in the pull request; no new storage | A person (or the Coordinator) curates every line, so less bloat | Least change |
| Against | Two cards adding at the same spot can conflict; agents may add too much (the limit and QA are the brake) | Slow; lines wait; a second process to run | Against what Jefsev asked; knowledge stays outside the repository and only Hersir's agents see it |
| Size | cards 1-3 below | +1 card (the gathering in the board check) | 1-2 cards |

**A**, because it is what the CLIs and the AGENTS.md standard expect, it needs no new storage, and the pull request already has a reviewer (QA). The `learned` list stays readable for saved instructions that still ask for it, but is no longer kept in Memory [I].

### 4.3 What goes where

| Kind of knowledge | Goes in | Why |
|---|---|---|
| How to set up, run, test and build; the layout; conventions; gotchas in the code; what never to do in this repository | **AGENTS.md** in the repository | every agent on every CLI, and people, read it with the code |
| Longer how-tos: deploy and release, architecture, research | **The project's docs** (`docs/` in the repository, shown on its Docs page), linked from AGENTS.md | too long for every run; read when needed |
| Decisions and their reasons | **Question for Jefsev (Q1)**; recommended: the project's decision records (Docs → Decisions, `record_decision`), with a one-line rule in AGENTS.md when it changes how code is written | numbered, with context, already built (`crates/gizai-core/migrations/0025_docs_records.sql:15-32`) |
| Jefsev's preferences, how Jefsev and the Chief work, Hersir's setup and why (which project may merge, budgets, accounts by name, open threads) | **The Chief's Memory** | not in any repository; only the Chief needs it |
| A client's facts (contacts, how they like to work) | **The client's notes** in Hersir (`clients.notes_md`, `crates/gizai-core/src/model.rs:24`), or the Chief's Memory for how Jefsev deals with them | a field that exists; not code |
| Rules for every agent on every project (like "commands for Jefsev must work in fish") | **Hersir's run rules**, when Hersir knows it (the user's shell); else Jefsev's own `~/.claude/CLAUDE.md` and `~/.codex/AGENTS.md`, which runs load as user files | Hersir doesn't write those files (`CLAUDE.md`: never write in `~/.claude`) |
| Secrets | nowhere: write where they are kept | as today (`memory.rs:1142-1188`) |

## 5. The design

### 5.1 AGENTS.md: the rule and the limit

Every AGENTS.md ends with the same short section [I]:

```markdown
## Keeping this file

- For every coding agent and person: how to set up, run, test and build; the layout; conventions; gotchas; what never to do.
- Not here: history, decisions and their reasons (Docs → Decisions), long how-tos (docs/), anything about one card, secrets.
- At most 10,000 characters of this project's own text. Add a line in its section in the pull request that needs it; make room by cutting what is no longer true.
```

**The limit: 10,000 characters of the project's own text** [I]. It counts AGENTS.md without a Laravel Boost block, because that block is generated, curated by Boost and 9,000 to 17,000 characters by itself (3.3). Hersir's own CLAUDE.md is 5,391 characters, so its AGENTS.md fits with room for the gotchas in `Projects/HT`. A second check: the whole file over 30,000 characters warns, as Codex reads only 32 KiB of all AGENTS.md files together.

**How Hersir keeps it** (card 2):
- A card run's prompt names it: "This repository's AGENTS.md … (7,412 of 10,000 characters)". Every CLI reads it this way even when it doesn't load the file itself.
- Gemini runs load it: the run's system settings name `context.fileName` `["AGENTS.md", "GEMINI.md"]`.
- The Coordinator gets its copy's AGENTS.md in its message, as it gets Memory today (HT-11's `told_lines`), and a line when it is over the limit, so it plans a card to make it shorter.
- No hard refusal: a pull request that goes over is not refused; the Coordinator's card fixes it [I: a refusal would block a card on a shared file it didn't make long].

**CLAUDE.md** stays, as a stub, in repositories that aren't on Boost: `@AGENTS.md` and one line on why. Claude Code then reads AGENTS.md through the import on every version and every *Project instructions* setting, and links and tools that name CLAUDE.md keep working (`README.md:156`, `CONTRIBUTING.md:40`, `scripts/community-files.test.mjs:419`, `:481`) [V for the files; I for the choice]. **On Laravel Boost**: Boost writes both files when `boost.json` names `claude_code` and `codex`; the project's own rules go in `.ai/guidelines/<project>.md` so both copies get them, as `stapsgewijz` does. Two identical files cost nothing with Claude Code's default setting, which reads only CLAUDE.md when it exists [I: Boost's update behaviour from its markers and `boost.json`, not from its docs].

### 5.2 The Chief's Memory

**Folders.** `Chief/`, with `Chief/Notes` first, and its `Chief/Archive/`, which the Chief already uses for old notes (59 of them, 2.5 million characters, 2.7). The archive is read only on the Memory page and out of every prompt and of the limit; everything that isn't the Chief's moves there (5.3). A note outside `Chief/` is refused, with the folder named [I].

**The limit: 10,000 characters for everything in `Chief/` outside `Chief/Archive/`, and all of it goes into every Chief turn** [I]. That is today's budget (6,000 in full + 4,000 of paths, `memory.rs:33-38`), so the Chief's prompt doesn't grow, and the rule is simple: what is in Memory is what the Chief always knows. Today that part is `Chief/Notes` alone, 3,114 characters (2.7), so the limit leaves room. A `memory_write` or `memory_append` that would pass it is refused: "Memory is full (10,000 characters): make a note shorter or move it to Chief/Archive/ first." The Chief's Memory block starts with "Memory: 3,114 of 10,000 characters." and has no list of archived paths (gap 5 goes); `memory_search` and `memory_read` still find archived notes. The Memory page shows the count as a bar, and the sidebar's Memory row the number.

**Who reads and writes.** The Chief, and you on the Memory page and in Claude Desktop. Agents, Coordinators, board checks and looks at questions get no Memory block and no memory tools [I: Coordinators have their AGENTS.md and the board; the Chief hands them what Jefsev wants].

**The answers to agents' questions** stay on the card as the Coordinator's comment (as now); they are no longer saved in `Decisions/` (`questions.rs:415`, `:460`). A lasting rule goes in AGENTS.md through a card, or in a decision record (Q1).

**The Claude Code memory import** (GA-85) stops: auto memory is off in every Hersir run (A7), and new notes would go to the Chief's limit. Its 209 notes go to `Chief/Archive/Imported/` [I].

### 5.3 What happens to each folder

Once, at Hersir's start, after a backup, like the `Team Lead/` move (GA-258, `memory.rs:1922-1982`): every note outside `Chief/` moves to `Chief/Archive/<its path>`, and `Chief/Imported/` to `Chief/Archive/Imported/`, each with its text, properties and versions, and the links to it follow (`memory_move`'s rewrite). Nothing is deleted [I].

**What is carried over first, and what isn't** [I]. The agents' notes (3.5 million characters, 18,180 learned lines, 2.7) are archived, not carried: they are too big to sort by hand, a run only ever read their newest 3,000 characters, and an agent that writes a project's AGENTS.md still gets those newest lines in its own run while Memory is on. The shared notes (0.93 million) are where the lasting facts are: before the release with card 3, each project's Coordinator reads its project's shared notes (`Projects/<KEY>`, `Deployments/<KEY>`, `Decisions/<name>` and the `Standards/` and `Lessons/` that apply) and writes the project's AGENTS.md card with what is still true, distilled (6.3). The Chief does the same for its own: preferences and Hersir's setup into `Chief/Notes`.

| Folder | Read and written today by | Its useful content goes to | Then |
|---|---|---|---|
| `Chief/Notes` | the Chief, people | stays (3,114 characters) | stays |
| `Chief/Archive/` | the Chief, people | — | stays, now out of the prompt and the limit |
| `Chief/Imported/` | the import (GA-85) | a deploy note to the repository's docs; the rest nowhere | `Chief/Archive/Imported/` |
| `Agents/<name>/Notes`, `Agents/<name>/<KEY>` | the agent (`learned`), its group, the Chief | not carried in bulk (above); the writer of a project's AGENTS.md sees its own newest lines | `Chief/Archive/` |
| `Projects/<KEY>` | the Chief, people (Coordinators can't, 2.4) | code facts → AGENTS.md; long ones → docs; Hersir settings and why → `Chief/` | `Chief/Archive/` |
| `Clients/` | the Chief, people | the client's notes in Hersir; how Jefsev deals with a client → `Chief/` | `Chief/Archive/` |
| `Standards/` | the Chief, people | the parts that apply → each repository's AGENTS.md | `Chief/Archive/` |
| `Workflows/` | the Chief, people | Hersir's own setup → `Chief/` | `Chief/Archive/` |
| `Deployments/<KEY>` | the Chief, people, DevOps by `learned` | the repository's deploy doc (`docs/DEPLOY.md` or its release doc), linked from AGENTS.md; the DevOps role reads it there | `Chief/Archive/` |
| `Dependencies/` | the Chief, people | the package's own repository (README, CHANGELOG, its AGENTS.md); one line and a link in each repository that uses it | `Chief/Archive/` |
| `Decisions/` | the Chief (answers), people; Docs → Decisions shows them | **Q1**; recommended: the project's decision records | `Chief/Archive/` |
| `Lessons/` | the Chief, people | about a repository → its AGENTS.md; about Jefsev → `Chief/` and the run rules (fish); about Hersir's tests → HT's AGENTS.md | `Chief/Archive/` |

### 5.4 Screens

No new screen; four get smaller [I]. Today's look and components stay (`FormSection`, `Field`, the sidebar's rows).

```
Sidebar                    Memory page                                  Agent form
┌──────────────────┐       ┌───────────────────────────────────────────┐   ┌──────────────────────┐
│ Agents           │       │ Memory   3,114 of 10,000 characters ▓░░░░ │   │ … Instructions       │
│ Memory    3,114  │       │ ▾ Chief/            │ Notes                │   │ (no Memory section)  │
│                  │       │   ▸ Archive/ (read) │ …                    │   └──────────────────────┘
└──────────────────┘       └───────────────────────────────────────────┘
```

- **Sidebar:** one Memory row with the characters used; no row per agent (`Sidebar.tsx:263-297`).
- **Memory page:** the bar above the tree; New note makes a `note` in `Chief/`; `Chief/Archive/` notes open in Read, with Edit and New note off there; the routes `#/memory/shared` and `#/memory/agent/<id>` open `#/memory`.
- **Agent form:** the Memory section goes (Use memory, Shares memory with: `AgentForm.tsx:279-284`); the columns stay (A8).
- **Settings → Runs → Use memory:** stays, as one switch for the Chief's notes, with its text changed.
- **The agent page** shows no notes link for an agent that isn't the Chief.

### 5.5 Security and privacy

- AGENTS.md is in the repository and may be public: no client secrets, no personal data beyond what the repository has. The "Keeping this file" section says so. Secrets stay refused in Memory (`memory.rs:1142-1188`).
- An agent writes AGENTS.md in its own pull request, reviewed by QA and merged by a person or the Coordinator where allowed; a repository's AGENTS.md is instructions to every CLI, so a line in it is as strong as a line in CLAUDE.md today [I].
- The Gemini setting only adds file names to what Gemini reads; it starts nothing.
- This doc names no client and quotes no note: the sizes are per folder, agent and project key.

### 5.6 Tests

Rust with the fake CLIs, as `CLAUDE.md` asks: the prompt line and the Coordinator's message (`crates/gizai-agents/tests/it/prompt_test.rs`, a chat flow test), Gemini's settings file (`repo_settings_test.rs` writes a `GEMINI.md` already, `:349`), the archive move (a core test like `lead_folder_test.rs`), the limit, the refusals, no Memory block for agents (the `memory_flow_test.rs` cases turn around). Frontend: the sidebar, Memory page, agent form and settings tests named in 2.6. Docs: `docs/memory.md`, `docs/features/memory.md` and their pins in the same card. `scripts/ui-test.sh` for the frontend card (memory starts 12-13).

### 5.7 Left out

Deleting notes (the archive instead; 7.5 million characters and their versions stay in the database), Hersir editing `~/.claude/CLAUDE.md` or other user files, a hard refusal of an over-long AGENTS.md, a per-project limit setting, semantic search, and moving notes automatically into repositories (that needs judgement: the Chief and the Coordinators do it through cards).

## 6. Proposed cards

Two features, five cards for HT, in this order. None adds a migration (the archive move is a one-time step at start with a setting, as GA-258 was), so the migration chain is untouched. Cards 2 and 3 change `src-tauri/src/chat.rs`: they go after the plan's chat.rs chain (HT-23) or rebase on it.

### 6.1 Feature 1: an AGENTS.md per repository

**Card 1. Hersir's own AGENTS.md** — To do, backend (docs only). Builds on nothing.
- Moves the text of `CLAUDE.md` into `AGENTS.md`, adds the "Keeping this file" section (5.1, word for word), and folds in what HT's Coordinator distilled into the card from `Projects/HT`, `Projects/` notes on GA, its own `Agents/HT Coordinator/Notes` (18,186 characters) and `Lessons/Never write to the real CLI settings…`, each only if still true.
- `CLAUDE.md` becomes: a title, "Claude Code reads this file; the rules for every coding agent are in AGENTS.md, imported here so there is one copy.", and `@AGENTS.md`.
- `README.md:156` and `CONTRIBUTING.md:40` name AGENTS.md; `scripts/community-files.test.mjs` checks AGENTS.md where it checked CLAUDE.md.
- Acceptance: [ ] AGENTS.md has every rule CLAUDE.md had; [ ] at most 10,000 characters; [ ] CLAUDE.md is the stub with `@AGENTS.md`; [ ] `npm test` passes; [ ] no code changed.

**Card 2. Agents read AGENTS.md on every CLI** — To do, backend. Builds on card 1 (for a real file to test by hand only; it can start at once).
- A card run's prompt, in "How this run works", when the worktree has `AGENTS.md`: the line in the contract below, with its size.
- Gemini runs: the run's system settings (`gemini_settings`, `crates/gizai-agents/src/cli.rs:333`) get `context.fileName` `["AGENTS.md", "GEMINI.md"]`, plus any names your system settings had, without doubles.
- A Coordinator's chat turn, board check and look at a question get its code copy's `AGENTS.md` (else nothing) in the message, like Memory (`told_lines`, `chat.rs:1415-1430`): at a session's start and when it changed. Over the limit: the line in the contract.
- `docs/features/cli.md` (or `docs/agent-tools.md`) says how runs get AGENTS.md; its pinned docs test in the same card.
- Contract (word for word):
  - `gizai_agents::agents_md::LIMIT: usize = 10_000`; `gizai_agents::agents_md::own_chars(text: &str) -> usize` counts characters outside a `<laravel-boost-guidelines>` … `</laravel-boost-guidelines>` block.
  - The run line: `This repository's AGENTS.md has its rules for every coding agent ({own} of 10,000 characters of its own text). Read it first if your CLI didn't load it. What the next agent here needs to know (a command, a convention, a gotcha) goes in it, in this pull request, in its section and within its limit; never a secret.`
  - The Coordinator's heading: `## AGENTS.md ({own} of 10,000 characters)`, then the file; over the limit, after it: `(AGENTS.md is over its limit of 10,000 characters: plan a card that makes it shorter.)`
- Acceptance: [ ] a run in a worktree with AGENTS.md has the line, one without has nothing new; [ ] a Gemini run's settings file names both files and keeps yours; [ ] a Coordinator's first turn has the file, the next only when it changed; [ ] the over-limit line shows at 10,001 characters of own text and not for a Boost block; [ ] tests with the fake CLIs; `cargo test --workspace`, `npm test`, `npm run build` pass.

### 6.2 Feature 2: Memory for the Chief only

**Card 3. Agents and Coordinators work without Memory** — To do, backend. Builds on card 2. Ship it in a release only after every active project's AGENTS.md card (6.3) is merged [I].
- Card runs, Coordinators' turns, board checks and looks at questions get no Memory block (`runs.rs:1541`, `chat.rs:1489`, `:2383-2386`, `:2838`); only the Chief's do.
- A `learned` list still parses and shows on the run in the Runs tab, but is no longer saved in Memory (`runs.rs:2028-2030`).
- Answers to questions are no longer kept in memory (`questions.rs:415-448` `remember` and `:460-490` `learn_from_person` are not called; the result's `memory` field is ignored); the question prompt (`chat.rs:2856-2860`) says a lasting rule goes in the answer for the Coordinator to add to AGENTS.md through a card.
- Memory tools only for the Chief's turns and Claude Desktop.
- `record_decision` keeps a record also when the project's Docs is off or hides Decisions (`src-tauri/src/tools/write.rs:1013-1017`, which now refuses with "save the decision in Memory instead, in Decisions/"); the page shows it once Docs is on.
- Texts: the roles' `## Memory` paragraph (`roles/backend.md:29-30`, `frontend.md:29-30`, `qa.md:35-36`, `devops.md:55-56`) becomes an `## AGENTS.md` paragraph (the run line's rule); DevOps reads and updates the repository's deploy doc instead of `Deployments/<KEY>` (`devops.md:8`, `:32-47`); the Coordinator's line (`seed.rs:245`) says: decisions with `record_decision`, what agents need in AGENTS.md through a card. The run rules name the user's shell for `run_for_me` commands (fish here).
- Once at start: an agent's saved instructions whose `## Memory` paragraph is word for word a template's get the new one; others are listed in an open thread in `Chief/Notes` (as GA-258 did for `Team Lead/`).
- Acceptance: [ ] no Memory section in a card run's prompt, a Coordinator's turn, a board check or a question; [ ] a `learned` list shows on the run and changes no note; [ ] an answered question saves nothing in Memory; [ ] a Coordinator's `memory_read` is refused; [ ] `record_decision` works with Docs off; [ ] role templates and their pinned tests (`role_template_test.rs`) follow; [ ] fake-CLI tests; the four test commands pass.

**Card 4. Memory is the Chief's, with a limit** — To do, backend. Builds on card 3.
- Folders: `Chief/` only (constant `memory::LEAD`), with the archive `Chief/Archive/` (new constant `memory::ARCHIVE = "Chief/Archive"`); a new note elsewhere is refused with the folder named; archived notes are read only (a move out of the archive is allowed for the Chief and people).
- Once at start, after a backup (`backups/hersir-before-chief-memory-<time>.db`) and once per database (setting `memory_chief_only`): every note outside `Chief/` moves to `Chief/Archive/<its path>`, and `Chief/Imported/` to `Chief/Archive/Imported/`, with their versions; links follow; all or nothing, tried again at the next start on a failure. On Jefsev's data that is 417 notes (2.7).
- The limit: `memory::LIMIT = 10_000` characters over every note in `Chief/` outside the archive; a write or append over it is refused with the sentence in 5.2; the Chief's block starts `Memory: {chars} of 10,000 characters.` and has those notes in full, no archived note and no list of paths.
- The Claude Code memory import stops (`src-tauri/src/lib.rs:806`).
- Docs → Decisions lists the decision records only: archived notes no longer show there (`crates/gizai-core/src/devdocs.rs:62-83` reads shared `Decisions/` notes).
- The groups' code (`shares_memory_with`) stays but does nothing; the columns stay.
- `docs/memory.md` rewritten short, with its pins (`chief-docs.test.mjs`, `docs-placeholders.test.mjs`, `one-long-chat-docs.test.mjs`, `pending_actions_test.rs:992-993`).
- Contract for card 5 (word for word): a new read command `memory_size` on `ALLOWED` in `src-tauri/src/remote/dispatch.rs`, answering `{ "chars": <number>, "limit": 10000 }`; `src/api.ts` `memorySize(): Promise<MemorySize>`; `src/types.ts` `export type MemorySize = { chars: number; limit: number };`. `agent_notes` stays and answers `null` for an agent that isn't the Chief.
- Acceptance: [ ] after the first start every note is in `Chief/`, everything not the Chief's in `Chief/Archive/`, with links working and the backup made; [ ] a second start changes nothing; [ ] a write that passes 10,000 is refused and one that shrinks is saved; [ ] the Chief's block has its live notes and the count, and no archived note; [ ] no import at start; [ ] `memory_size` answers; [ ] the four test commands pass.

**Card 5. The Memory screens for the Chief only** — To do, frontend. Builds on card 4.
- Sidebar: one Memory row with `chars` from `memorySize()`; Memory page: the bar ("3,114 of 10,000 characters"), New note in `Chief/` only and of type note, `Chief/Archive/` read only, the old routes open `#/memory`; agent form: no Memory section; Settings → Runs → Use memory: hint texts "Off: the Chief's chat gets no notes." and "The Chief's chat gets its notes from Memory." (each one line, `SettingsTexts.test.ts` style); the agent page hides its notes link when `agentNotes` answers null.
- `docs/features/memory.md` rewritten: what the Chief keeps, the limit, AGENTS.md for project knowledge, the archive.
- Acceptance: [ ] the sidebar, page, form and settings show as above; [ ] their tests (`MemorySetting.test.tsx`, `AgentForm.test.tsx`, `SidebarFold.test.tsx`, `memoryIndex.test.tsx`, `router.test.ts`) follow; [ ] `scripts/ui-test.sh` passes (memory starts 12-13 changed with it); [ ] `npm test`, `npm run build` pass.

**At the same time:** card 1 with anything. Card 2 after the chat.rs chain. Cards 3, 4, 5 in order. The other projects' cards (6.3) with anything, but before the release with card 3.

### 6.3 For the Chief: each other project's AGENTS.md

One card per active project (30 Coordinators, so 30 projects; GA and HT share Hersir's repository), on that project's board, To do, its builder (backend): "Write AGENTS.md for <KEY>". The Chief hands each to the project's Coordinator, which reads the project's shared notes (`Projects/<KEY>`, `Deployments/<KEY>`, `Decisions/<name>` per Q1, and the `Standards/` and `Lessons/` that apply) and writes the card with what is still true, distilled: the notes are too long to paste (`Projects/` averages 31,500 characters a note, 2.7). The agents' notes per project stay in the archive; the builder's own run still gets its newest lines. By size of what agents kept, the first are GA and HT, DSO, SDH, UNIV, OO, YO, DU, DST and GW. The card:

- **No Boost** (`gizai-website`, `unividual-university`, `otus-os`): write AGENTS.md (or keep it, for `otus-os`) with "Keeping this file"; CLAUDE.md the stub with `@AGENTS.md`; the deploy note to the repository's deploy doc.
- **Laravel Boost** (`spoorwegmuseum`, `quiz-cms`, `stapsgewijz`, `euqr`, `beyonder_v2`): `boost.json` names `claude_code` and `codex`; the project's own rules and the Memory lines in `.ai/guidelines/<project>.md`; `php artisan boost:update`; "Keeping this file" outside the Boost block. For `euqr`, the two files' differences are settled first.
- Acceptance: [ ] AGENTS.md has the project's own rules and "Keeping this file"; [ ] at most 10,000 characters of its own text; [ ] Claude Code gets it (a stub or Boost's CLAUDE.md); [ ] no secret; [ ] the deploy note is in the repository.

And for Jefsev, not a card: rules for every agent on every project go in `~/.claude/CLAUDE.md` and `~/.codex/AGENTS.md`, which runs load as your own files.

## 7. Open questions

1. **What happens to Decisions?** Today: 25 notes, 158,854 characters, 268 dated answers in Memory, and 20 decision records on Docs pages (UNIV 16, SDH 3, DSO 1). (a) **Recommended:** each project's decisions become its decision records on the Docs page (`record_decision`, numbered, with context and alternatives), made by its Coordinator from its `Decisions/` note, keeping those still in force; a decision that changes how code is written also gets one line in AGENTS.md. `Decisions/` goes to `Chief/Archive/`. (b) Decision files in the repository (`docs/decisions/0001-….md`): every CLI reads them with the code, but each one needs a pull request. (c) Keep `Decisions/` in Memory, for the Chief only: agents no longer see them.
2. **The limits:** 10,000 characters of a project's own text in AGENTS.md, and 10,000 for the Chief's live notes (today 3,114), all of it in every Chief turn. Recommended as is.
3. **Archive, not delete,** for the old folders, in `Chief/Archive/`: recommended (nothing is lost, nothing reaches a prompt). The cost: 7.5 million characters and their 7,988 versions stay in the database; deleting the archive can come later, as its own card.
4. **Agents write AGENTS.md in their own pull requests** (option A), not through cards the Coordinator gathers (B): recommended.
5. **Laravel repositories:** let Boost write both files and keep the project's own rules in `.ai/guidelines/`: recommended.
6. **Settings → Use memory** stays as one switch for the Chief's notes: recommended; or remove it.
7. **Release order:** release card 3 only after every active project's AGENTS.md is merged: recommended.

## 8. Sources

Read on 14 December 2026.

- Claude Code, memory and AGENTS.md: https://code.claude.com/docs/en/memory
- Claude Code CLI reference (`--setting-sources`): https://code.claude.com/docs/en/cli-reference
- Claude Code Agent SDK, setting sources and CLAUDE.md: https://code.claude.com/docs/en/agent-sdk/claude-code-features
- Claude Code permissions (`--setting-sources user` and `.mcp.json`): https://code.claude.com/docs/en/permissions
- Claude Code environment variables (`CLAUDE_CODE_DISABLE_AUTO_MEMORY`, `CLAUDE_CODE_DISABLE_CLAUDE_MDS`): https://code.claude.com/docs/en/env-vars
- Claude Code changelog (2.1.277 AGENTS.md, 2.1.281, 2.1.69, 2.1.211): https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md
- Claude Code 2.1.341 as installed (`/usr/lib/claude-code/claude`, package `claude-code 2.1.341-1`): its strings for *Project instructions* (`claude-md-or-agents-md`, `claude-md-and-agents-md`, `managed-only`) and `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD`, read with `grep -a`, not run.
- Codex, AGENTS.md: https://learn.chatgpt.com/docs/agent-configuration/agents-md (where https://developers.openai.com/codex/guides/agents-md leads)
- Codex source, the AGENTS.md loader: https://github.com/openai/codex/blob/main/codex-rs/core/src/agents_md.rs ; `codex exec` tests: https://github.com/openai/codex/blob/main/codex-rs/exec/tests/suite/agents_md.rs
- Gemini CLI, context files: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/gemini-md.md ; settings: https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md ; imports: https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/memport.md
- AGENTS.md: https://agents.md
