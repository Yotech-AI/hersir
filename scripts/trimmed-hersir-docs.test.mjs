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
| The Inbox | **Waiting for you**, above the text box of your chat with the Chief: the same questions, approvals, commands to run, held cards and cards to review, each with its buttons ([What waits for you](features/chief.md#what-waits-for-you)). |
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

  // HT-121: 0.24.0 is the last version before the trimmed Hersir, so the version that runs now is later, by its numbers
  // (as strings, "0.9.0" would come after "0.24.0" and "0.100.0" before it).
  it("the version that runs now is later than 0.24.0, the last one before the trimmed Hersir, which it names", () => {
    const version = JSON.parse(read("package.json")).version;
    expect(version).toMatch(/^\d+\.\d+\.\d+$/);
    const [now, named] = [version, "0.24.0"].map((v) => v.split(".").map(Number));
    const differs = now.findIndex((n, i) => n !== named[i]);
    expect(differs > -1 && now[differs] > named[differs], `${version} is later than 0.24.0`).toBe(true);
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

// The lines the card added to the feature docs, word for word (the project's rule: change a doc and its test together).
const CHIEF_LINES = [
  "- **A Coordinator at work** on what the Chief handed it has no such line in your chat: its own conversation, the side panel and the status bar show it working, and its answer comes into the chat by itself.",
  "- **Scroll up while it answers:** the chat follows the answer only while you are at its end. Scroll up to read, and it stays where you are; **Jump to the latest**, the round button above the text box, goes back to the end and follows again.",
  "- **The status bar** on top of the chat has a chip for each project that works or waits for you: its dot, its name, and how long it has run and how many cards (like \"12 min · 3 cards\"), or \"asks\", \"1 card on hold\" or \"2 to review\". One that asks comes first, in amber; the idle ones fold into \"+2 idle\" at the end, and with nothing going on it says \"4 projects · all idle\". A chip's tooltip also names the account, model and effort it runs on. A click on a chip opens that project in the side panel's Projects tab, beside the chat.",
  "- **What moved, by itself:** when you haven't written in the chat for 30 minutes and something moved on the boards since, a beat of the Chief's heartbeat posts \"What moved on the boards since 14:05.\", with a block per project: what runs, what waits for you, what is on hold and what finished. A row opens its card beside the chat, and Open on the board opens that project's board. It needs at least 3 cards to show, and comes again only after you wrote, or after 5 more cards changed column. Hersir writes it in code, so it spends nothing, and the Chief's session doesn't hear it.",
  "- **The text box** is taller while it is empty, as in Claude. At its foot, inside the box, is one row: + on the left, Send on the right (Stop beside Send while the Chief answers). Under the box is one more row: the hint for @ on the left, **Chief · …** on the right.",
  "1. The card goes on hold and waits for you in the chat, and on its Run panel: each command exactly as written, with a copy button. When your shell isn't bash, zsh or sh, such as fish, each shows and copies wrapped in `bash -c '…'`, so it works when you paste it.",
];

const BOARD_LINES = [
  "- **A dot after a card's id**, on the board and in the list: green while an agent works on the card, orange while it is on hold and waits for you. Its tooltip says who works, or why it is on hold. A card whose question is with its Coordinator or the Chief gets no orange dot: its badge says so.",
  "- **The board fills its width:** the open columns share it, each at least 192 px wide, so the last one ends at the right edge. When they don't fit, the board scrolls sideways. A folded column stays narrow.",
  "- Each project has one Coordinator of its own, which makes its cards, runs its board and answers its agents' questions ([The Coordinators](chief.md#the-coordinators)).",
  "- An org chart of your team: the Chief on top, then one Coordinators node with how many there are and how many work now (a click shows the Coordinators under the chart), then the branches (Design, Development, Quality, Operations and your own), each with one empty spot that adds an agent there.",
  "- The sidebar's Agents shows Team first, then only the agents and Coordinators that work now or wait for you. The Team page lists them all.",
];

const CLI_LINES = [
  "- **Coordinators:** each project's Coordinator, which plans the project's cards and runs its board. On any account that can run the chat too. The **Coordinators** row of the panel under the chat's text box, **Chief · …**, sets it as well ([The chat](chief.md#the-chat)).",
  "For a project where nothing runs, the Projects panel beside the chat shows its own line, else the agents' default. The status bar's chips show only a project's name, time and cards: a chip's tooltip names the account, model and effort it runs on.",
  "- Agents have no folders of Hersir's own: a run gets its card's worktree, its temp folder and a Coordinator's copy of its project's code, and any other folder only from your CLI's own settings ([Folders](tools.md#folders)).",
];

const TOOLS_LINES = [
  "The sources have no choice of their own any more ([Sources you trust](chief.md#sources-you-trust)). The Chief's form has one switch for it, under Agent: **After the Chief uses a tool from outside Hersir:**, with **Ask for my OK** (the default) or **Auto**: with Auto nothing waits for your OK after such a tool, in any answer. See [Auto](chief.md#auto).",
];

const HEARTBEAT = `## The Chief's heartbeat

The heartbeat runs next to the Coordinators' wake-ups, not instead of them. At each beat Hersir looks in code across all boards and Coordinators for anything stuck: a Coordinator that doesn't take what it was woken for, or a card that stands still, like a run stopped part way that nobody continued or a hold nobody took off. What waits for you, and a card that waits for the cards it builds on, is never stuck.

The Chief gets a short turn only when something new is stuck: it hands a stuck card to its project's Coordinator, or tells you. With nothing new there is no turn and nothing is spent. A beat also posts what moved on the boards in a quiet chat ([The chat](#the-chat)).
`;

describe("the feature docs describe the trimmed Hersir, word for word (HT-33)", () => {
  const chief = read("docs/features/chief.md");
  const board = read("docs/features/board.md");
  const cli = read("docs/features/cli.md");
  const tools = read("docs/features/tools.md");

  it("chief.md: the chat's new lines are in The chat, and Run this for me says when a command is wrapped in bash -c", () => {
    const chat = section(chief, "## The chat");
    for (const line of CHIEF_LINES.slice(0, 5)) expect(chat.split("\n"), line.slice(0, 40)).toContain(line);
    // the text box's line comes right before Files, whose + is inside the box now (HT-53)
    const lines = chat.split("\n");
    expect(lines[lines.indexOf(CHIEF_LINES[4]) + 1]).toMatch(/^- \*\*Files:\*\* \+ at the bottom left of the text box adds files/);
    expect(chief).not.toContain("+ next to the text box");
    expect(section(chief, "### Run this for me").split("\n")).toContain(CHIEF_LINES[5]);
  });

  it("chief.md: The Chief's heartbeat has a section of its own, right after The board check, and its link reaches The chat", () => {
    expect(chief).toContain(`\n${HEARTBEAT}\n## Agents ask the Chief first\n`);
    expect(ids(chief)).toEqual(expect.arrayContaining(["the-chat", "the-board-check", "the-chiefs-heartbeat"]));
    expect(ids(chief).indexOf("the-chiefs-heartbeat")).toBe(ids(chief).indexOf("the-board-check") + 1);
  });

  it("board.md: the card's dot and the board's width under Clients, projects and cards; the Coordinators, the org chart and the sidebar's Agents under The team", () => {
    const cards = section(board, "## Clients, projects and cards").split("\n");
    for (const line of BOARD_LINES.slice(0, 2)) expect(cards, line.slice(0, 40)).toContain(line);
    const team = section(board, "## The team").split("\n");
    for (const line of BOARD_LINES.slice(2)) expect(team, line.slice(0, 40)).toContain(line);
    // the Coordinators' link reaches chief.md's section
    expect(ids(chief)).toContain("the-coordinators");
  });

  it("cli.md: the Coordinators' line, the status bar's chips and the agents' folders", () => {
    for (const line of CLI_LINES) expect(cli.split("\n"), line.slice(0, 40)).toContain(line);
    expect(ids(tools)).toContain("folders");
  });

  it("tools.md: the Chief's one switch sits under Agent, as the form has no Permissions any more (HT-49)", () => {
    expect(tools.split("\n")).toContain(TOOLS_LINES[0]);
    expect(tools).not.toMatch(/form → Permissions|form's Permissions/);
    expect(read("docs/agent-tools.md")).toContain("The Chief's agent form has one switch for all its sources, under Agent since HT-49 took its Permissions section away");
  });
});

// What the lines above say, checked against the code that does it, so a doc and its feature can't drift apart unseen.
describe("what the new lines say is what the code does (HT-33)", () => {
  it("what moved: 30 quiet minutes, at least 3 cards, again after 5 more, and its heading (HT-73)", () => {
    const rs = read("crates/gizai-core/src/board_summary.rs");
    expect(rs).toContain("pub const QUIET_MS: i64 = 30 * 60_000;");
    expect(rs).toContain("pub const MOVED_AGAIN: usize = 5;");
    expect(rs).toContain("pub const MIN_ROWS: usize = 3;");
    expect(rs).toContain('"What moved on the boards since 14:05."');
    expect(read("src/components/chat/BoardSummaryBlock.tsx")).toContain("Open on the board</button>");
    expect(CHIEF_LINES[3]).toMatch(/for 30 minutes .*"What moved on the boards since 14:05\.".*Open on the board opens.* at least 3 cards .* after 5 more cards changed column/);
  });

  it("the status bar's words are the chips' (HT-25, HT-66)", () => {
    const bar = read("src/lib/statusBar.ts");
    expect(bar).toContain('case "asks": return "asks";');
    expect(bar).toContain('"1 card on hold"');
    expect(bar).toContain("return `${s.waiting} to review`;");
    expect(bar).toContain("· all idle`;");
    expect(read("src/components/chat/StatusBar.tsx")).toMatch(/idle/);
    // a running chip's tooltip names the account, model and effort
    expect(bar).toContain("const parts = isRunning(s) ? [STATE_NAME[s.state], s.account ?? \"\", modelText(s), quietText(s, now)] : [quietText(s, now)];");
  });

  it("the board's columns are at least 192 px (HT-75) and Jump to the latest is the button's name (HT-60)", () => {
    expect(read("src/styles/tokens.css")).toContain("--size-board-col: 192px;");
    expect(BOARD_LINES[1]).toContain("each at least 192 px wide");
    expect(read("src/components/chat/JumpToLatest.tsx")).toContain('aria-label="Jump to the latest" title="Jump to the latest"');
  });

  it("the Coordinators' row says Coordinators, under the one trigger 'Chief · …', and the Chief's switch is in the form's Agent section (HT-59, HT-123, HT-49)", () => {
    // HT-123: the chat's pills became one trigger whose panel has the Coordinators' row; the pill stays for the board's box
    expect(read("src/components/chat/RunsOnPill.tsx")).toContain('{who && <span className="runs-on-pill-who">{who} ·</span>}');
    const panel = read("src/components/chat/RunsOnPanel.tsx");
    expect(panel).toContain('const CHIEF = "Chief";');
    expect(panel).toContain('<span className="runs-on-trigger-who">{CHIEF} ·</span>');
    expect(panel).toContain('<LineRow name="Coordinators" ');
    expect(read("src/components/chat/ChatThread.tsx")).toContain("<RunsOnPanel chief={{ value: runsOn, onPick: pickLine }} ");
    expect(read("src/components/chat/ChatThread.tsx")).not.toContain('<RunsOnPill who="Coordinators" ');
    const form = read("src/components/AgentForm.tsx");
    const agent = form.slice(form.indexOf('<FormSection title="Agent"'), form.indexOf("</FormSection>", form.indexOf('<FormSection title="Agent"')));
    expect(agent).toContain("<OutsideChoice ");
    expect(read("src/lib/outside.ts")).toContain("After the Chief uses a tool from outside Hersir:");
  });
});
