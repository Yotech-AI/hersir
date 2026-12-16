// Coding CLIs in the UI (GA-3): what each kind offers in the agent form, and the Settings rows.
import { describe, expect, it } from "vitest";
import { draftFrom, inputFrom } from "./agents";
import * as clisLib from "./clis";
import { CLAUDE_CODE, cliName, cliSummary, EFFORTS_BY_KIND, kindOf, parseEnv } from "./clis";
import type { Cli, Member } from "../types";

const clis: Cli[] = [
  { id: CLAUDE_CODE, name: "Claude Code", kind: "claude_code", command: "", env: [], args: "" },
  { id: "c1", name: "Codex", kind: "codex", command: "codex", env: [], args: "" },
  { id: "c2", name: "Claude Code (2nd account)", kind: "claude_code", command: "claude", env: ["CLAUDE_CONFIG_DIR=~/.claude-2"], args: "" },
  { id: "c3", name: "OpenCode", kind: "other", command: "opencode", env: [], args: "run -m {model} {prompt}" },
];

describe("coding CLIs", () => {
  it("finds the kind of an agent's CLI; no CLI is Claude Code", () => {
    expect(kindOf(null, clis)).toBe("claude_code");
    expect(kindOf("c1", clis)).toBe("codex");
    expect(kindOf("c2", clis)).toBe("claude_code");
    expect(kindOf("c3", clis)).toBe("other");
    expect(kindOf(CLAUDE_CODE, null)).toBe("claude_code");
    expect(kindOf("gone", clis)).toBe("other");
  });

  // HT-21: Hersir has no tool rules of its own, so no kind offers permission modes or allowed commands in the agent form
  // (the backend's clis.rs lost each kind's modes and permission_modes with them).
  it("offers no permission modes and no allowed commands for any kind", () => {
    for (const gone of ["PERMISSIONS", "RISKY", "defaultMode", "modeFor", "usesAllowedTools"]) {
      expect(clisLib, gone).not.toHaveProperty(gone);
    }
  });

  it("has the same effort levels as the backend", () => {
    expect(EFFORTS_BY_KIND.claude_code).toEqual(["low", "medium", "high", "xhigh", "max"]);
    // HT-102: the levels Codex's models take; the backend also keeps minimal, which an agent may have saved before and which
    // runs as low, but the screens don't offer it
    expect(EFFORTS_BY_KIND.codex).toEqual(["low", "medium", "high", "xhigh", "max", "ultra"]);
    expect(EFFORTS_BY_KIND.other).toEqual([]);
  });

  it("reads environment lines and says what a CLI runs", () => {
    expect(parseEnv(" CLAUDE_CONFIG_DIR=~/.claude-2 \n\n  A=b ")).toEqual(["CLAUDE_CONFIG_DIR=~/.claude-2", "A=b"]);
    expect(cliSummary({ ...clis[2], path: "/home/u/.local/bin/claude" })).toBe("CLAUDE_CONFIG_DIR=~/.claude-2 /home/u/.local/bin/claude");
    expect(cliSummary(clis[3])).toBe("opencode run -m {model} {prompt}");
    expect(cliSummary({ ...clis[1], args: "ignored" })).toBe("codex");
    expect(cliSummary(clis[0])).toBe("found when needed");
  });

  it("names an agent's CLI", () => {
    expect(cliName(null, clis)).toBe("Claude Code");
    expect(cliName("c2", clis)).toBe("Claude Code (2nd account)");
    expect(cliName("c1", null)).toBe("Coding CLI");
    expect(cliName("gone", clis)).toBe("Unknown CLI");
    expect(cliName(undefined, undefined)).toBe("Claude Code");
  });

  it("the agent form keeps the agent's CLI and sends it as its adapter", () => {
    expect(draftFrom(null).cli).toBe(CLAUDE_CODE);
    // HT-21: an agent saved with a sandbox before keeps its CLI, and the sandbox doesn't come back
    const m = { name: "Codex Agent", roleKey: "backend", adapter: "c1", allowedTools: [], permissionMode: "read-only" } as unknown as Member;
    const d = draftFrom(m);
    expect(d.cli).toBe("c1");
    expect(inputFrom(d).adapter).toBe("c1");
    expect(inputFrom(d)).not.toHaveProperty("permissionMode");
    expect(inputFrom({ ...d, cli: "" }).adapter).toBe(CLAUDE_CODE);
  });
});
