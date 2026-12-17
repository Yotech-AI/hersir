// HT-46 QA: a lean Chief. docs/features/chief.md says, word for word, what the Chief does now (look things up, hand a
// project's work to its Coordinator, set up what belongs to no single project, files, decisions, Memory, the linked folder),
// that any other Hersir tool from its chat is refused with the sentence the code gives, and what the Coordinators do; its
// section on the copies of the code says the Chief's chat reads none. Each link reaches its section.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const tools = read("src-tauri/src/tools/mod.rs");
const chat = read("src-tauri/src/chat.rs");

/** A Markdown file's `## title` section, up to the next heading of that level or higher. */
function section(md, title) {
  const head = `## ${title}\n`;
  const at = md.indexOf(`\n${head}`);
  if (at < 0) return null;
  const rest = md.slice(at + head.length + 1);
  const next = rest.search(/^#{1,2} /m);
  return next < 0 ? rest : rest.slice(0, next);
}

/** The headings of a Markdown doc as GitHub makes their anchors. */
const anchors = (md) => [...md.matchAll(/^#{1,6} (.+)$/gm)].map(([, h]) => h.toLowerCase().replace(/[^a-z0-9 -]/g, "").replace(/ /g, "-"));

const WHAT = `
The Chief talks with you and keeps you up to date; each project's Coordinator does the work ([The Coordinators](#the-coordinators)). So the Chief stays quick: it gets no copies of the code and no folders, and its prompt tells it not to research, read code or use your other MCP servers itself. In a chat it can:

- look things up with Hersir's tools: the board, what waits for you, clients, projects, cards, agents, docs, people and the columns, and how far a project is (\`show_progress\`);
- hand every request about a project's work (cards, runs, code, research, MCP use, pull requests) to that project's Coordinator with \`hand_to_coordinator\`, with everything you said and the files you added; a request for several projects goes to each of their Coordinators, and each answer comes into the chat by itself;
- set up what belongs to no single project: clients and their contacts, projects, agents, columns, labels and people;
- read the files you add to a message, and the files on a client, project or card, in a copy of each in its own folder: text, PDFs and images, Word, Excel, PowerPoint, OpenDocument and RTF files through a readable copy of their text, and Pages, Keynote, Numbers, .doc and .ppt files through a PDF copy when LibreOffice is installed ([below](#files-it-reads-as-text)); not a file over 100 MB;
- ask you for a decision, with its recommendation;
- read and keep notes in [memory](memory.md): your preferences and how Hersir is set up, within 10,000 characters; a project's decision goes to its Coordinator, for its decision records (\`record_decision\`);
- update a project's linked folder, after your yes.

Any other of Hersir's tools from the Chief's chat is refused, and nothing changes: \`create_task\`, say, gets "create_task is the Coordinator's now: hand the request to the project's Coordinator with hand_to_coordinator." That holds whatever its instructions say: a Chief whose instructions you saved keeps them as they are, and a new Chief starts with the new ones. Claude Desktop keeps every tool it had ([Claude Desktop](claude-desktop.md)).

Its chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP ([Bring your own CLI](cli.md)). So does each Coordinator's.

`;

const COORDINATORS = `
Each project has its own Coordinator, which runs that project's board. The Chief hands it your requests about the project, and it does the work behind them with Hersir's tools:

- it reads the project's code in its own read-only copy, and uses your MCP servers and the web when a request needs them;
- it turns a request into cards an agent can build from, with their acceptance criteria, and cards that build on each other when one needs another's code ([below](#cards-that-build-on-others));
- it moves cards, comments on them, archives and restores them ([below](#archiving-cards-in-done)), and keeps the project's docs and decisions;
- it starts and continues the agents' runs, answers an agent's question when it is a fact it can check, and merges a pull request that QA passed, in a project where you allow it ([The Chief may merge](testing.md#the-chief-may-merge));
- it reads the files you added, and attaches one to a card or the project;
- it records a decision and its reasons on the project's Docs page (\`record_decision\`), and plans a card when the repository's AGENTS.md needs a line; it has no [memory](memory.md) of its own.

A Coordinator works only on its own project: what the team or another project needs goes back to the Chief, in its answer. What it asks you waits under [Waiting for you](#what-waits-for-you), with its project. Its answer comes into your chat by itself, with the cards it made under it.

`;

const COPIES = `
Hersir keeps a read-only copy of each active project's code: \`<data dir>/code/<KEY>\`, a worktree without a branch, at the commit a new card starts from. Your own checkouts are never passed to a chat.

- **A Coordinator** reads its own project's copy, refreshed before each of its answers ([The Coordinators](#the-coordinators)).
- **The Chief's chat** reads no copy and no folder: its answers get no \`--add-dir\`, and its prompt names neither, so it hands code questions to the project's Coordinator. Its answer doesn't wait for the copies: they are refreshed in the background.
- **A Coordinator's board check** and **its look at an agent's question** read its own project's copy as it is, without waiting for a refresh. **The Chief's look at a question** from a project without a Coordinator reads the copies as they are.

`;

describe("chief.md: a lean Chief (HT-46)", () => {
  it("What it can do, word for word", () => {
    expect(section(chief, "What it can do")).toBe(WHAT);
  });

  it("the refusal it quotes is the one the code gives, and the hand-on line is the prompt's", () => {
    expect(tools).toContain('format!("{tool} is the Coordinator\'s now: hand the request to the project\'s Coordinator with hand_to_coordinator.")');
    expect(chat).toContain("Hand every request about a project's work (cards, runs, code, research, MCP use, pull requests) to that \\\n    project's Coordinator with hand_to_coordinator. Don't do that research yourself.");
  });

  it("The Coordinators, word for word, right before The chat", () => {
    expect(section(chief, "The Coordinators")).toBe(COORDINATORS);
    expect(chief.indexOf("## The Coordinators\n")).toBeLessThan(chief.indexOf("## The chat\n"));
  });

  it("Copies of your code, word for word, in place of It reads your code", () => {
    expect(section(chief, "Copies of your code")).toBe(COPIES);
    expect(chief).not.toContain("## It reads your code");
    expect(chief).not.toContain("The Chief reads its own read-only copy of each active project's code");
  });

  it("each link inside the doc reaches a section", () => {
    const have = anchors(chief);
    for (const [, a] of `${WHAT}${COORDINATORS}${COPIES}`.matchAll(/\]\(#([a-z0-9-]+)\)/g)) {
      expect(have, a).toContain(a);
    }
  });
});
