// HT-19 QA: Tools per agent says, word for word, that a Claude Code card's run goes on your CLI's own setup: the settings
// it loads, where its permission mode comes from, the linked folder's local settings in the worktree, the question in the
// chat, and that QA needs `gh pr view` and `gh pr list` allowed in your CLI, or it asks. The words match what Hersir does.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const DOC = "docs/features/tools.md";

describe("Claude Code runs on your own setup, in the docs (HT-19)", () => {
  it("has its own section near the top, after the line that says so", () => {
    const doc = read(DOC);
    expect(doc).toContain("Each agent gets the commands its role allows, the folders you give it, and the tools you switch on for it. An agent on " +
      "Claude Code runs on your CLI's own setup instead.\n\n## Claude Code runs on your own setup\n\n");
    expect(doc.indexOf("## Claude Code runs on your own setup")).toBeLessThan(doc.indexOf("## Off until you switch it on"));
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
