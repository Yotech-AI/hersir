// HT-22 QA: Settings → Defaults' words and lines (src/lib/runsOn.ts): the card's texts word for word, a line in words
// ("Claude 2 · Opus 5.5 · High"), the first choice of a select that follows a line ("Default · Claude 2 · Opus 5.5 · High"),
// what fits when the account changes, and which line an agent's "Default" follows (the Chief's, the Coordinators', the
// agents').
import { describe, expect, it } from "vitest";
import type { Cli, RunsOnDefaults } from "../types";
import {
  BUILTIN, DEFAULT_ROWS, DEFAULTS_TEXT, DEFAULTS_TITLE, PER_PROJECT, PER_PROJECT_NOTE, cliName, defaultChoice, defaultLineName, defaultLineOf, lineText,
  onCli, sameLine,
} from "./runsOn";

const clis: Cli[] = [
  { id: "claude_code", name: "Claude Code", kind: "claude_code", command: "", env: [], args: "" },
  { id: "c2", name: "Claude 2", kind: "claude_code", command: "claude2", env: [], args: "" },
  { id: "cx", name: "Codex", kind: "codex", command: "codex", env: [], args: "" },
];
const d: RunsOnDefaults = {
  chief: { cli: "c2", model: "claude-opus-5-5", effort: "high" },
  coordinators: { cli: "claude_code", model: "claude-sonnet-5-5", effort: null },
  agents: { cli: "cx", model: "gpt-5-codex", effort: "xhigh" },
};

describe("Settings → Defaults, in words", () => {
  it("has the card's title, intro, rows and Per project texts word for word", () => {
    expect(DEFAULTS_TITLE).toBe("Defaults");
    expect(DEFAULTS_TEXT).toBe("What the Chief and the agents start on. They use your coding CLI's own settings, MCP servers and logins; here you only pick the account, model and effort. At the text box you can pick something else for one request.");
    expect(DEFAULT_ROWS.map((r) => [r.key, r.who, r.text])).toEqual([
      ["chief", "The Chief", "Answers you and hands out the work."],
      ["coordinators", "Coordinators", "Each project's Coordinator: it plans the project's cards and runs its board."],
      ["agents", "Agents", "The agents that work the cards on the board."],
    ]);
    expect(PER_PROJECT).toBe("Per project");
    expect(PER_PROJECT_NOTE).toBe("Default follows the agents' line above");
  });

  it("reads a line as its account, model and effort, and the select's first choice as Default · that line", () => {
    expect(lineText(d.chief, clis)).toBe("Claude 2 · Opus 5.5 · High");
    expect(defaultChoice(d.chief, clis)).toBe("Default · Claude 2 · Opus 5.5 · High");
    expect(lineText(d.agents, clis)).toBe("Codex · gpt-5-codex · Extra high");
    expect(lineText(d.coordinators, clis)).toBe("Claude Code · Sonnet 5.5");
    // no line yet: the built-in Claude Code with its own model and effort
    expect(lineText(null, clis)).toBe("Claude Code");
    expect(defaultChoice(undefined, null)).toBe("Default · Claude Code");
    expect(BUILTIN).toEqual({ cli: "claude_code", model: null, effort: null });
    // an account that is gone shows its id
    expect(cliName("gone", clis)).toBe("gone");
    expect(cliName("", clis)).toBe("Claude Code");
  });

  it("keeps on another account what fits it: the model on the same kind of CLI, an effort its kind takes", () => {
    expect(onCli(d.chief, "claude_code", clis)).toEqual({ cli: "claude_code", model: "claude-opus-5-5", effort: "high" });
    expect(onCli(d.chief, "cx", clis)).toEqual({ cli: "cx", model: null, effort: "high" });
    // HT-102: Codex's models take max too; minimal, which runs as low, isn't kept
    expect(onCli({ cli: "c2", model: "claude-opus-5-5", effort: "max" }, "cx", clis)).toEqual({ cli: "cx", model: null, effort: "max" });
    expect(onCli({ cli: "cx", model: "gpt-5-codex", effort: "minimal" }, "cx", clis)).toEqual({ cli: "cx", model: "gpt-5-codex", effort: null });
    expect(onCli({ cli: "cx", model: "gpt-5-codex", effort: "ultra" }, "c2", clis)).toEqual({ cli: "c2", model: null, effort: null }); // Claude Code takes no ultra
    expect(onCli(d.agents, "c2", clis)).toEqual({ cli: "c2", model: null, effort: "xhigh" });
  });

  it("sees two lines as the same when only empty model or effort and the built-in's id differ", () => {
    expect(sameLine({ cli: "", model: "", effort: null }, BUILTIN)).toBe(true);
    expect(sameLine({ cli: "c2", model: " opus ", effort: "high" }, { cli: "c2", model: "opus", effort: "high" })).toBe(true);
    expect(sameLine(d.chief, { ...d.chief, effort: "low" })).toBe(false);
  });

  it("gives an agent on Default the Chief's line, the Coordinators' line or the agents' line", () => {
    expect(defaultLineOf({ chatEnabled: true, coordinatorOf: null }, d)).toBe(d.chief);
    expect(defaultLineOf({ chatEnabled: false, coordinatorOf: "p-ht" }, d)).toBe(d.coordinators);
    expect(defaultLineOf({ chatEnabled: false, coordinatorOf: null }, d)).toBe(d.agents);
    expect(defaultLineOf(null, null)).toBe(BUILTIN);
    expect(defaultLineName({ chatEnabled: true, coordinatorOf: null })).toBe("the Chief's line");
    expect(defaultLineName({ chatEnabled: false, coordinatorOf: "p-ht" })).toBe("the Coordinators' line");
    expect(defaultLineName({ chatEnabled: false, coordinatorOf: null })).toBe("the agents' line (or its card's project's line)");
  });
});
