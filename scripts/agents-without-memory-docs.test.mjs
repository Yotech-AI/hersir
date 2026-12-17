// HT-89 QA: docs/features/memory.md, docs.md and tools.md say what HT-89 built: agents and Coordinators work without Memory.
// Only the Chief's chat gets the notes, and only the Chief's chat and Claude Desktop the memory tools; another's call is refused
// with the code's sentence; a `learned` list shows on the run and changes no note; an answer to an agent's question stays on the
// card; record_decision keeps a record also with Docs off. Word for word, and the sentence is the code's.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const memory = read("docs/features/memory.md");
const docs = read("docs/features/docs.md");

/** The text of a `## ` section, without its heading, up to the next `## `. */
const section = (md, title) => {
  const at = md.indexOf(`\n## ${title}\n`);
  expect(at, title).toBeGreaterThanOrEqual(0);
  const start = at + `\n## ${title}\n`.length;
  const end = md.indexOf("\n## ", start);
  return md.slice(start, end < 0 ? undefined : end);
};

const SENTENCE = "Memory is the Chief's: what the agents need goes in the repository's AGENTS.md, decisions in record_decision.";

const WHO = `
- Only the Chief's chat gets the notes, and only the Chief's chat and Claude Desktop get the memory tools.
- A card's run, a Coordinator's turn, its board check and a look at an agent's question get no notes. What the agents need to know about the code is in the repository's AGENTS.md ([Bring your own CLI](cli.md#agentsmd)); a decision and its reasons go to the project's decision records on its Docs page (\`record_decision\`). Another's call of a memory tool is refused: "${SENTENCE}"
- A \`learned\` list on a run's result line shows on the run in the Runs tab, and changes no note.
- An answer to an agent's question stays on the card ([Agents ask the Chief first](chief.md#agents-ask-the-chief-first)); it isn't kept in Memory.
- What the agents kept before, and the shared folders, moved once to \`Chief/Archive/\` when Hersir started after the update, after a backup.
`;

describe("memory.md: agents and Coordinators work without Memory (HT-89)", () => {
  it("the intro says so", () => {
    expect(memory).toContain("# Memory\n\nThe Chief and you keep notes for later. Agents and Coordinators work without them: what they need is in each repository's AGENTS.md.\n");
    expect(memory).not.toContain("every run gets the notes for its card");
  });

  it("Who gets it, word for word, in place of In every run", () => {
    expect(section(memory, "Who gets it")).toBe(WHO);
    expect(memory).not.toContain("\n## In every run\n");
    expect(memory).not.toContain("Memory works the same on every CLI");
  });

  it("the refusal it quotes is the code's, and the learned line's note says the same", () => {
    const tools = read("src-tauri/src/tools/mod.rs");
    expect(tools).toContain('pub const MEMORY_IS_THE_CHIEFS: &str = "Memory is the Chief\'s: what the agents need goes in the repository\'s AGENTS.md, decisions in \\\n    record_decision.";');
    expect(read("src-tauri/src/runs.rs")).toContain("pub const LEARNED_NOT_KEPT: &str = \"What this run learned isn't kept: Memory is the Chief's. What the next agent here needs goes in the \\\nrepository's AGENTS.md.\";");
  });

  // HT-90 QA: since HT-90 the agents' folders and the shared ones are in Chief/Archive/ (ht90-memory-docs.test.mjs pins
  // Where notes live); what stays of HT-89 here: no folder per agent, and no agents that take turns.
  it("the agents' folders: what they kept before, and the agent form no longer shares one", () => {
    expect(memory).not.toContain("**A folder per agent**");
    expect(memory).not.toContain("Agents that take turns");
  });
});

describe("docs.md: decision records with Docs off (HT-89)", () => {
  it("the Chief's and the Coordinators' records are kept also for a project without Docs or with Decisions off", () => {
    expect(docs).toContain("- **The Chief's and the Coordinators' records:** the Chief, or the project's Coordinator, records a decision it makes or\n  puts forward about a project with its `record_decision` tool");
    expect(docs).toContain("A project without Docs, or with Decisions switched off, keeps its records too: the page shows them once both are on.");
    expect(docs).not.toContain("keeps its decisions in Memory");
  });

  // HT-90 QA: Decisions shows no Memory note any more (ht90-memory-docs.test.mjs pins its line); what stays of HT-89: the
  // answers stay on the card, and the agents' runs get no notes.
  it("answers to the agents' questions no longer go to Decisions/, and the agents' runs get no notes", () => {
    expect(docs).toContain("Answers to the agents'\n  questions stay on the card ([Agents ask the Chief first](chief.md#agents-ask-the-chief-first)), and the agents' runs get\n  no Memory notes.");
    expect(docs).not.toContain("The project's agents get those notes in their runs too.");
  });
});
