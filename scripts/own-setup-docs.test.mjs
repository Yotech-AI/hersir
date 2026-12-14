// HT-17 QA: the Chief and the Coordinators answer on your CLI's own setup. docs/features/chief.md says, word for word,
// what the Chief may now do on your own Claude Code setup, what Hersir keeps, how its CLI's questions wait under Waiting
// for you with Allow, Always allow and Deny, that a run nobody watches denies them at once, and that its prompt still
// leaves building to the agents. What waits for you and the paragraph on tools from outside Hersir name it, and
// docs/features/tools.md says the Chief's chat has your skills and hooks; each link reaches the section.
// HT-19 QA: Tools per agent says, word for word, that a Claude Code card's run goes on your CLI's own setup: the settings
// it loads, where its permission mode comes from, the linked folder's local settings in the worktree, the question in the
// chat, and that QA needs `gh pr view` and `gh pr list` allowed in your CLI, or it asks. The words match what Hersir does.
// HT-46 QA: the section's last line says the Chief hands a project's work to its Coordinator, which plans it as cards; and
// its read-only line names which run reads which copies and folders: the Chief's chat none.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const DOC = "docs/features/tools.md";
const chief = read("docs/features/chief.md");
const tools = read(DOC);

const SECTION = `## Your own Claude Code setup

The Chief's answers run on your own Claude Code setup, as when you type \`claude\`: your settings, MCP servers, skills, hooks and permission mode. So do its board checks, its look at an agent's question and the answers of each project's Coordinator. Hersir sets no tools or permission rules of its own for them. It adds only its own tools (\`mcp__hersir\`), which never ask, and it keeps:

- the model and effort from the agent form, and the limits per answer ([Limits per answer](#limits-per-answer));
- the copies of the code and the folders a run reads read only, and Claude Code refuses an edit there: a Coordinator reads its own project's copy and its own folders, a board check and the Chief's look at an agent's question the copies and the Chief's folders, and the Chief's chat none ([Copies of your code](#copies-of-your-code));
- Claude Code's own memory off: the Chief keeps its notes in [memory](memory.md);
- the secrets in Hersir's own environment out of it.

So the Chief may now use what your Claude Code allows, like web search or a tool of one of your MCP servers. A tool your rules don't allow asks you first: the question waits under [Waiting for you](#what-waits-for-you), like "The Chief asks to run a command" with the command, or "The Chief asks to use WebFetch" with the page. A Coordinator's question waits there too, with its project: "HT's Coordinator asks to run a command".

- **Allow** runs it this once.
- **Always allow** runs it, and Claude Code keeps the rule it suggested, so it asks no more for that.
- **Deny** doesn't run it, and the Chief goes on without it.

A line stays in the chat, such as "You allowed the Chief to run \`npm test\`". A question nobody answers is denied a minute before the answer's time limit, "No answer in time", so the answer can still end. A board check and a look at an agent's question have nobody watching: what they ask is denied at once, and their summary says so.

Its prompt still leaves building to the agents: the Chief hands a project's work to its Coordinator, which plans it as cards and doesn't write code itself ([The Coordinators](#the-coordinators)).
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
    // HT-20: no switch in the agent form any more, so nothing about one shown disabled
    expect(tools).toContain("- The Chief's chat has yours anyway, as it runs on your own Claude Code setup ([Your own Claude Code setup](chief.md#your-own-claude-code-setup)).\n");
    expect(tools).not.toContain("show the switch disabled");
    expect(tools).not.toContain("The Chief's chat never gets them");
  });

  it("each link reaches its section", () => {
    for (const a of ["your-own-claude-code-setup", "what-waits-for-you", "limits-per-answer"]) expect(anchors(chief), a).toContain(a);
  });
});

describe("Claude Code runs on your own setup, in the docs (HT-19)", () => {
  it("has its own section near the top, after the line that says so", () => {
    const doc = read(DOC);
    // HT-20: no tools to switch on in Hersir any more
    expect(doc).toContain("Each agent gets the commands its role allows and the folders you give it. Its tools and MCP servers are your CLI's own: " +
      "Hersir keeps no list of them, and the agent form has no Tools section (HT-20). An agent on Claude Code runs on your CLI's own setup." +
      "\n\n## Claude Code runs on your own setup\n\n");
    expect(doc.indexOf("## Claude Code runs on your own setup")).toBeLessThan(doc.indexOf("## MCP servers"));
    expect(doc).not.toContain("## Off until you switch it on");
  });

  it("says, word for word, what a run loads, which mode it gets, and what the worktree gets", () => {
    const doc = read(DOC);
    for (const line of [
      "A card's run on Claude Code loads your own Claude Code settings and the project's (`--setting-sources user,project,local`). Your MCP " +
        "servers, hooks, skills, slash commands and allowed tools come with them. Hersir adds no tool rules of its own: only the rules that keep " +
        "an agent's read folders read only.\n",
      "- **The permission mode.** The run gets the first `permissions.defaultMode` it finds: in the linked folder's `.claude/settings.local.json`, " +
        "then its `.claude/settings.json`, then the same two in each folder above it up to your home folder, then your user settings " +
        "(`~/.claude/settings.json`). With none set, it gets `acceptEdits`, so a file edit never asks.\n",
      "- **The project's local settings.** A new card's worktree gets the linked folder's `.claude/settings.local.json`, like its `vendor/` and " +
        "`node_modules/`. Hersir adds `/.claude/settings.local.json` to the repository's `.git/info/exclude`, so the file is in none of the " +
        "card's commits.\n",
      "- **What your settings don't allow asks.** The question waits in the chat under Waiting for you, with the agent, the card and the " +
        "command: **Allow** lets the run go on, **Always allow** also asks no more for what Claude Code suggests, and **Deny** makes the agent go " +
        "on without it. With no answer by the run's time limit, the run ends with `needs_decision` and the question in its summary, and the " +
        "card goes on hold.\n",
      "- **QA needs `gh pr view` and `gh pr list` allowed in your CLI, or it asks.** For example, in `~/.claude/settings.json`: " +
        "`\"permissions\": {\"allow\": [\"Bash(gh pr view:*)\", \"Bash(gh pr list:*)\"]}`.\n",
      "- Claude Code's own memory stays off: agents keep their notes in Hersir's Memory.\n",
    ]) expect(doc).toContain(line);
  });

  // HT-19 meets HT-17 (#432): a card's run and the Chief's chat have your own. HT-20: the switch went with the Tools section.
  it("a Claude Code run has your slash commands and skills, and the Chief's chat has yours too", () => {
    const doc = read(DOC);
    expect(doc).toContain("A Claude Code run has the built-in tools, slash commands, skills and hooks of your own settings ([Claude Code runs on " +
      "your own setup](#claude-code-runs-on-your-own-setup)).\n\n- The Chief's chat has yours anyway, as it runs on your own Claude Code setup");
    expect(doc).not.toContain("**Slash commands and skills**");
    expect(doc).not.toContain("Hooks stay off, and settings still come only from your user settings.");
    expect(doc).not.toContain("get `SlashCommand` and `Skill`");
  });

  it("the words match the code: the setting sources, the mode without one, the local file and its exclude line", () => {
    expect(read("crates/gizai-agents/src/claude.rs")).toContain('pub const OWN_SETTING_SOURCES: &str = "user,project,local";');
    const settings = read("crates/gizai-agents/src/claude_settings.rs");
    expect(settings).toContain('pub const NO_MODE: &str = "acceptEdits";');
    expect(settings).toContain('pub const LOCAL_SETTINGS: &str = ".claude/settings.local.json";');
    expect(settings).toContain('for name in ["settings.local.json", "settings.json"] {');
    expect(read("crates/gizai-agents/src/worktree.rs")).toContain('pub const CLAUDE_LOCAL_EXCLUDE: &str = "/.claude/settings.local.json";');
    // the buttons the doc names are the chat's
    const block = read("src/components/chat/WaitingForYou.tsx");
    for (const b of [">Deny</BusyButton>", ">Always allow</BusyButton>", ">Allow</BusyButton>"]) expect(block).toContain(b);
    // the answer a Deny gives the agent
    expect(read("src-tauri/src/runs.rs")).toContain('pub const DENIED: &str = "The user denied this in Hersir\'s chat. Go on without it.";');
  });
});
