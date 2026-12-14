// HT-17 QA: the Chief and the Coordinators answer on your CLI's own setup. docs/features/chief.md says, word for word,
// what the Chief may now do on your own Claude Code setup, what Hersir keeps, how its CLI's questions wait under Waiting
// for you with Allow, Always allow and Deny, that a run nobody watches denies them at once, and that its prompt still
// leaves building to the agents. What waits for you and the paragraph on tools from outside Hersir name it, and
// docs/features/tools.md says the Chief's chat has your skills and hooks; each link reaches the section.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const tools = read("docs/features/tools.md");

const SECTION = `## Your own Claude Code setup

The Chief's answers run on your own Claude Code setup, as when you type \`claude\`: your settings, MCP servers, skills, hooks and permission mode. So do its board checks, its look at an agent's question and the answers of each project's Coordinator. Hersir sets no tools or permission rules of its own for them. It adds only its own tools (\`mcp__hersir\`), which never ask, and it keeps:

- the model and effort from the agent form, and the limits per answer ([Limits per answer](#limits-per-answer));
- its copies of the code and its own folders read only: it reads them, and Claude Code refuses an edit there;
- Claude Code's own memory off: the Chief keeps its notes in [memory](memory.md);
- the secrets in Hersir's own environment out of it.

So the Chief may now use what your Claude Code allows, like web search or a tool of one of your MCP servers. A tool your rules don't allow asks you first: the question waits under [Waiting for you](#what-waits-for-you), like "The Chief asks to run a command" with the command, or "The Chief asks to use WebFetch" with the page. A Coordinator's question waits there too, with its project: "HT's Coordinator asks to run a command".

- **Allow** runs it this once.
- **Always allow** runs it, and Claude Code keeps the rule it suggested, so it asks no more for that.
- **Deny** doesn't run it, and the Chief goes on without it.

A line stays in the chat, such as "You allowed the Chief to run \`npm test\`". A question nobody answers is denied a minute before the answer's time limit, "No answer in time", so the answer can still end. A board check and a look at an agent's question have nobody watching: what they ask is denied at once, and their summary says so.

Its prompt still leaves building to the agents: the Chief plans work as cards and doesn't write code itself, and neither does a Coordinator.
`;

/** The headings of a Markdown doc as GitHub makes their anchors. */
const anchors = (md) => [...md.matchAll(/^#{1,6} (.+)$/gm)].map(([, h]) => h.toLowerCase().replace(/[^a-z0-9 -]/g, "").replace(/ /g, "-"));

describe("chief.md: Your own Claude Code setup (HT-17)", () => {
  it("the section, word for word, right after the line on Bring your own CLI", () => {
    expect(chief).toContain(`Its chat runs on Claude Code ([Bring your own CLI](cli.md)).\n\n${SECTION}\nOn a new install,`);
  });

  it("says what the Chief may now do, and that its prompt still leaves building to the agents", () => {
    expect(SECTION).toContain("So the Chief may now use what your Claude Code allows");
    expect(SECTION).toContain("Its prompt still leaves building to the agents");
  });

  it("What waits for you names the three answers, and the outside tools paragraph the tools your setup gives", () => {
    expect(chief).toContain("And what its Claude Code, or a Coordinator's, asks before a tool runs, with Deny, Always allow and Allow ([Your own Claude Code setup](#your-own-claude-code-setup)).");
    expect(chief).toContain("A chat answer has the tools your own Claude Code setup gives it ([Your own Claude Code setup](#your-own-claude-code-setup)), as Claude Code lists them when it starts.");
    expect(chief).toContain("Read, Glob, Grep and TodoWrite never mark an answer. A tool that asks you first marks it when the Chief calls it, also when you then deny it.");
    expect(chief).not.toContain("A chat answer has Read, Glob and Grep, web search and fetching pages while Web is on");
  });

  it("tools.md: the Chief's chat has your skills and hooks, as it runs on your own setup", () => {
    expect(tools).toContain("- The Chief's chat has yours anyway, as it runs on your own Claude Code setup ([Your own Claude Code setup](chief.md#your-own-claude-code-setup)). Codex and Gemini agents show the switch disabled, with why.");
    expect(tools).not.toContain("The Chief's chat never gets them");
  });

  it("each link reaches its section", () => {
    for (const a of ["your-own-claude-code-setup", "what-waits-for-you", "limits-per-answer"]) expect(anchors(chief), a).toContain(a);
  });
});
