// HT-33 QA: the docs describe the trimmed Hersir. README.md and docs/features name no Inbox, New task, New chat or
// hersir-tui (the card's own search); docs/settings.md keeps Search's key without New task's N; docs/install.md gets "What
// left Hersir, and where to find it now", word for word, and docs/RELEASING.md says the next release's notes get it; the
// feature form offers Waiting for you instead of the Inbox; and the lines the card added to chief.md, board.md, cli.md and
// tools.md are pinned word for word, with their links reaching their sections.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const FEATURES = readdirSync(join(ROOT, "docs/features")).filter((f) => f.endsWith(".md")).map((f) => `docs/features/${f}`);

/** The heading ids of a Markdown file, as GitHub makes them. */
const ids = (md) => [...md.matchAll(/^#+ (.+)$/gm)].map((m) => m[1].toLowerCase().replace(/[^\w\s-]/g, "").trim().replace(/\s+/g, "-"));
/** A `## <title>` section of a Markdown file, up to the next heading of its level or higher. */
const section = (md, heading) => {
  const at = md.indexOf(`\n${heading}\n`);
  expect(at, heading).toBeGreaterThan(-1);
  const level = heading.match(/^#+/)[0].length;
  const rest = md.slice(at + heading.length + 2);
  const end = rest.search(new RegExp(`^#{1,${level}} `, "m"));
  return end === -1 ? rest : rest.slice(0, end);
};

describe("the card's search finds nothing (HT-33's first criterion)", () => {
  it("README.md and docs/features name no Inbox, New task, New chat or hersir-tui, in any case", () => {
    const hits = ["README.md", ...FEATURES].flatMap((doc) =>
      read(doc).split("\n").flatMap((line, i) => (/inbox|new task|new chat|hersir-tui/i.test(line) ? [`${doc}:${i + 1}: ${line.slice(0, 120)}`] : [])));
    expect(hits).toEqual([]);
  });

  it("docs/settings.md keeps Search's key on the sidebar's line, without New task's N (HT-14)", () => {
    const settings = read("docs/settings.md");
    expect(settings).toContain(
      "The sidebar stays closed or open after a restart, kept on this computer. Search is Ctrl+K (Cmd+K on macOS), from any page.\n");
    expect(settings).not.toMatch(/New task|\bN, from any page/);
  });

  it("the feature form offers Waiting for you where the Inbox was", () => {
    const form = read(".github/ISSUE_TEMPLATE/feature.yml");
    expect(form).toContain("        - Tools\n        - Waiting for you\n        - Install and updates\n");
    expect(form).not.toMatch(/inbox/i);
  });
});

const INSTALL_SECTION = `### What left Hersir, and where to find it now

After 0.24.0, Hersir keeps its board, its workflow and its agents, and everything around them got smaller: one chat with the Chief, where you see what runs and answer what waits, and your own CLI's settings for what your CLI already settles. What went, and where to find it now:

| What left | Where to find it now |
|---|---|
| The Inbox | **Waiting for you**, at the end of your chat with the Chief: the same questions, approvals, commands to run, held cards and cards to review, each with its buttons ([What waits for you](features/chief.md#what-waits-for-you)). |
| New task (its form, its button and the N key) | Ask the Chief: the project's Coordinator makes the cards. **Ask the Chief for a card**, on a project's tasks or its page, opens the chat with the project named ([Clients, projects and cards](features/board.md#clients-projects-and-cards)). |
| The list of chats, and New chat | One chat with the Chief, which goes on where you left it. Your other chats stay as earlier chats, to read: **Search** (Ctrl+K, Cmd+K on macOS) finds what was written in them ([The chat](features/chief.md#the-chat)). |
| MCP servers in Settings, and an agent's tools, allowed commands, permission mode and folders | Your CLI: add MCP servers the way it adds them, like \`claude mcp add\`, and set what agents may run in its settings, like \`~/.claude/settings.json\`. Every run loads them, and what they don't allow asks you in the chat ([Tools per agent](features/tools.md)). |
| The terminal app of 0.23.0 and 0.24.0 | Gone: the update removes it, and \`hersir\` in a terminal opens the window. Its chats are earlier chats, to read. The terminals in Hersir's window stay ([The Editor and Terminal](features/editor-and-terminal.md)). |
`;

describe("What left Hersir, and where to find it now (the card's notes of the next version)", () => {
  const install = read("docs/install.md");

  it("docs/install.md has it word for word, under Updates, before Your data", () => {
    expect(install).toContain(`\n${INSTALL_SECTION}\n## Your data\n`);
    expect(install.indexOf("\n## Updates\n")).toBeLessThan(install.indexOf("\n### What left Hersir, and where to find it now\n"));
  });

  it("its five rows are the card's: Inbox, New task, the list of chats, MCP servers and tool rules, the terminal app", () => {
    const rows = INSTALL_SECTION.split("\n").filter((l) => l.startsWith("| ") && !l.startsWith("| What left"));
    expect(rows.map((r) => r.split(" | ")[0].slice(2))).toEqual([
      "The Inbox", "New task (its form, its button and the N key)", "The list of chats, and New chat",
      "MCP servers in Settings, and an agent's tools, allowed commands, permission mode and folders", "The terminal app of 0.23.0 and 0.24.0",
    ]);
  });

  it("it names the version that runs now, which the next release follows", () => {
    expect(JSON.parse(read("package.json")).version).toBe("0.24.0");
  });

  it("its links reach their docs and sections", () => {
    for (const [, path, anchor] of INSTALL_SECTION.matchAll(/\]\(features\/([a-z-]+\.md)(?:#([a-z-]+))?\)/g)) {
      const doc = read(`docs/features/${path}`);
      if (anchor) expect(ids(doc), `${path}#${anchor}`).toContain(anchor);
    }
    expect(ids(install)).toContain("what-left-hersir-and-where-to-find-it-now");
  });

  it("the README links to it, and docs/RELEASING.md says the first release after 0.24.0 puts it in its notes", () => {
    expect(read("README.md")).toContain("What left Hersir as it got\nsmaller, and where to find it now, is in [docs/install.md](docs/install.md#what-left-hersir-and-where-to-find-it-now).");
    expect(read("docs/RELEASING.md")).toContain(
      "**A release that takes something away** says where to find it now, in a section after What's new. The first release after 0.24.0 takes the Inbox, New task, the list of chats, Hersir's own MCP servers and tool rules, and the terminal app away (the plan \"Hersir, trimmed\"): its notes get the section **What left Hersir, and where to find it now**, with the table in [docs/install.md](install.md#what-left-hersir-and-where-to-find-it-now).\n");
  });
});
