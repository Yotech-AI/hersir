import { describe, expect, it } from "vitest";
import { DEFAULT_TOOLS, dollarsToMicros, microsToDollars, parseTools, ruleSentence, wakeupLabel } from "./agents";

describe("wakeupLabel", () => {
  it("names the three wake-ups", () => {
    expect(wakeupLabel("manual", null)).toBe("Manual");
    expect(wakeupLabel("on_assign", null)).toBe("When assigned");
    expect(wakeupLabel("heartbeat", 15)).toBe("Every 15 min");
    expect(wakeupLabel("heartbeat", 60)).toBe("Every hour");
    expect(wakeupLabel("heartbeat", 90)).toBe("Every 90 min");
  });
});

describe("money", () => {
  it("converts dollars and micros both ways", () => {
    expect(dollarsToMicros("2.5")).toBe(2_500_000);
    expect(dollarsToMicros("")).toBeNull();
    expect(dollarsToMicros("abc")).toBeNull();
    expect(microsToDollars(420_000)).toBe("0.42");
    expect(microsToDollars(null)).toBe("");
  });
});

describe("parseTools", () => {
  it("takes one tool per line and drops blanks", () => {
    expect(parseTools("Bash(npm test:*)\n\n  Read \n")).toEqual(["Bash(npm test:*)", "Read"]);
  });
});

describe("ruleSentence", () => {
  const team = { labels: [{ id: "L1", name: "frontend" }], states: [{ id: "S4", name: "Testing" }] };
  it("reads like the mockup", () => {
    expect(ruleSentence({ kind: "label", matchLabelId: "L1", targetRole: "frontend" }, team)).toBe("A card labelled frontend goes to a frontend agent");
    expect(ruleSentence({ kind: "column", matchStateId: "S4", targetRole: "qa" }, team)).toBe("A card that enters Testing goes to a qa agent");
    expect(ruleSentence({ kind: "label", matchLabelId: "gone", targetRole: "x" }, team)).toBe("A card labelled (deleted label) goes to a x agent");
  });
});

import { draftFrom, inputFrom, ROLES, roleLabel } from "./agents";

describe("agent drafts", () => {
  it("start from a preset: the Chat page's Chief", () => {
    const d = draftFrom(null, { name: "Chief", role: "lead", chat: true });
    expect(d).toMatchObject({ name: "Chief", role: "lead", chat: true });
    expect(inputFrom(d)).toMatchObject({ name: "Chief", roleKey: "lead", chatEnabled: true });
  });
  it("have no wake-up or heartbeat: the columns decide when an agent works (GA-53)", () => {
    const m = { actorId: "a", name: "Backend Agent", kind: "agent", roleKey: "backend", handle: "b", status: "active", isLead: false, allowedTools: [],
      chatEnabled: false, wakeup: "heartbeat", heartbeatMinutes: 20 };
    const d = draftFrom(m);
    expect(d).not.toHaveProperty("wakeup");
    expect(d).not.toHaveProperty("minutes");
    // an old setting isn't sent back, so it goes on save
    const input = inputFrom(d);
    expect(input).not.toHaveProperty("wakeup");
    expect(input).not.toHaveProperty("heartbeatMinutes");
    expect(inputFrom(draftFrom(null))).not.toHaveProperty("wakeup");
  });
  it("use memory unless the agent has it off, and send the switch back (GA-19)", () => {
    expect(draftFrom(null).memory).toBe(true);
    expect(inputFrom(draftFrom(null)).useMemory).toBe(true);
    const m = { actorId: "a", name: "Backend Agent", kind: "agent", roleKey: "backend", handle: "b", status: "active", isLead: false, allowedTools: [], chatEnabled: false };
    expect(draftFrom(m).memory).toBe(true);
    expect(draftFrom({ ...m, useMemory: false }).memory).toBe(false);
    expect(inputFrom({ ...draftFrom(m), memory: false }).useMemory).toBe(false);
  });
  it("keep an agent's chat setting and send it back", () => {
    const m = { actorId: "a", name: "Backend Agent", kind: "agent", roleKey: "backend", handle: "b", status: "active", isLead: false, allowedTools: [], chatEnabled: false };
    expect(draftFrom(m).chat).toBe(false);
    expect(inputFrom(draftFrom(m)).chatEnabled).toBe(false);
  });
  it("offer the software roles with readable names", () => {
    expect(ROLES).toEqual(["lead", "frontend", "backend", "design", "qa", "devops"]);
    expect(ROLES.map(roleLabel)).toEqual(["Chief", "Frontend", "Backend", "Design", "QA", "DevOps"]);
    expect(roleLabel("api")).toBe("Api");
  });
});

describe("agent effort", () => {
  it("round-trips, and empty means Claude Code's default", () => {
    const m = { actorId: "a", name: "Frontend Agent", kind: "agent", roleKey: "frontend", handle: "f", status: "active", isLead: false, allowedTools: [], chatEnabled: false, effort: "xhigh" };
    expect(draftFrom(m).effort).toBe("xhigh");
    expect(inputFrom(draftFrom(m)).effort).toBe("xhigh");
    expect(inputFrom({ ...draftFrom(m), effort: "" }).effort).toBeNull();
    expect(draftFrom(null).effort).toBe("");
  });
});

describe("cards at once", () => {
  it("starts at one for a new agent and round-trips a saved number", () => {
    expect(draftFrom(null).maxRuns).toBe("1");
    expect(inputFrom({ ...draftFrom(null), maxRuns: "6" }).maxRuns).toBe(6);
  });
  it("sends nothing for an empty or bad number, so the agent keeps its setting", () => {
    expect(inputFrom({ ...draftFrom(null), maxRuns: "" }).maxRuns).toBeNull();
    expect(inputFrom({ ...draftFrom(null), maxRuns: "x" }).maxRuns).toBeNull();
  });
});

describe("the board check setting", () => {
  const lead = { actorId: "a", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "l", status: "active", isLead: true, allowedTools: [], chatEnabled: true };
  it("is off for an existing agent, 15 min when turned on, and sent as 0 when off", () => {
    const d = draftFrom(lead);
    expect(d).toMatchObject({ boardCheck: false, boardMinutes: "15" });
    expect(inputFrom(d).boardCheckMinutes).toBe(0);
    expect(inputFrom({ ...d, boardCheck: true }).boardCheckMinutes).toBe(15);
  });
  it("keeps the agent's interval, and goes off with Chat", () => {
    const d = draftFrom({ ...lead, boardCheckMinutes: 30 });
    expect(d).toMatchObject({ boardCheck: true, boardMinutes: "30" });
    expect(inputFrom(d).boardCheckMinutes).toBe(30);
    expect(inputFrom({ ...d, chat: false }).boardCheckMinutes).toBe(0);
  });
});

describe("a Team Lead with both a board check and folders (GA-35 and GA-45, merged by GA-47)", () => {
  const lead = { actorId: "a", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "l", status: "active", isLead: true, allowedTools: [],
    chatEnabled: true, boardCheckMinutes: 30, folders: [{ path: "/srv/shared", access: "read" as const }] };
  it("loads and sends both, and changing one keeps the other", () => {
    const d = draftFrom(lead);
    expect(d).toMatchObject({ boardCheck: true, boardMinutes: "30", folders: [{ path: "/srv/shared", access: "read" }] });
    expect(inputFrom(d)).toMatchObject({ boardCheckMinutes: 30, folders: [{ path: "/srv/shared", access: "read" }] });
    expect(inputFrom({ ...d, boardMinutes: "60" })).toMatchObject({ boardCheckMinutes: 60, folders: [{ path: "/srv/shared", access: "read" }] });
    const more = { ...d, folders: [...d.folders, { path: " /srv/out ", access: "change" as const }] };
    expect(inputFrom(more)).toMatchObject({ boardCheckMinutes: 30, folders: [{ path: "/srv/shared", access: "read" }, { path: "/srv/out", access: "change" }] });
    // Chat off turns the check off, not the folders
    expect(inputFrom({ ...d, chat: false })).toMatchObject({ boardCheckMinutes: 0, folders: [{ path: "/srv/shared", access: "read" }] });
  });
});

describe("DEFAULT_TOOLS", () => {
  // GA-48: new agents also get the read-only helpers agents use in pipes (the same list as crates/hersir-engine/src/runs.rs,
  // checked in src-tauri/tests/it/agent_runs_test.rs)
  it("has the read-only helpers, after the usual commands, each once", () => {
    for (const h of ["head", "tail", "wc", "sort", "uniq", "cut", "diff", "grep", "jq", "pwd", "which", "tree"]) {
      expect(DEFAULT_TOOLS).toContain(`Bash(${h}:*)`);
    }
    for (const t of ["Bash(git status:*)", "Bash(git commit:*)", "Bash(npm:*)", "Bash(cargo:*)", "Bash(cat:*)", "Bash(rg:*)"]) {
      expect(DEFAULT_TOOLS).toContain(t);
    }
    expect(DEFAULT_TOOLS).toHaveLength(29);
    expect(new Set(DEFAULT_TOOLS).size).toBe(DEFAULT_TOOLS.length);
  });
  // GA-54: and sleep, so an agent can wait in the foreground between checks (CI, a release, a deploy)
  it("lets new agents run sleep", () => {
    expect(DEFAULT_TOOLS).toContain("Bash(sleep:*)");
    expect(DEFAULT_TOOLS.at(-1)).toBe("Bash(sleep:*)");
  });
  it("is what the form for a new agent starts with", () => {
    expect(parseTools(draftFrom().tools)).toEqual(DEFAULT_TOOLS);
    expect(parseTools(draftFrom(null, { name: "Backend Agent", role: "backend" }).tools)).toEqual(DEFAULT_TOOLS);
  });
});

// GA-271: After the Chief uses it (Ask for my OK or Allow), per MCP server, the browser and Web. The form opens from the
// saved agent, so a choice of Allow is still there when it opens again (after a restart too), and choosing Ask again is a
// change the form saves.
import { cleanSwitches, sameSwitches, switchServer, switchTool, trustServer } from "./mcp";
import { sameCliTools, switchBrowser } from "./cliTools";
import type { AgentDraft } from "./agents";

describe("an agent's sources on Allow (GA-271)", () => {
  const chief = (mcp: { serverId: string; on: boolean; toolsOff: string[]; trusted?: boolean }[], webTrusted?: boolean) => ({
    actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: true, allowedTools: [], chatEnabled: true,
    tools: { mcp },
    cliTools: { webSearch: true, webFetch: true, fetchDomains: [], insecureCerts: false, builtin: [], slashCommands: false, screenshots: false,
      ...(webTrusted === undefined ? {} : { webTrusted }) },
  });
  const saved = chief([{ serverId: "s-otus", on: true, toolsOff: [], trusted: true }, { serverId: "chrome-devtools", on: true, toolsOff: [], trusted: true },
    { serverId: "s-linear", on: true, toolsOff: [], trusted: false }], true);

  it("come back when the form opens again: each server, the browser and Web", () => {
    const d = draftFrom(saved);
    expect(d.mcp.map((s) => [s.serverId, !!s.trusted])).toEqual([["s-otus", true], ["chrome-devtools", true], ["s-linear", false]]);
    expect(d.cliTools.webTrusted).toBe(true);
  });

  it("read as Ask for my OK for an agent saved before the choice existed", () => {
    const d = draftFrom(chief([{ serverId: "s-otus", on: true, toolsOff: ["delete_note"] }]));
    expect(d.mcp.map((s) => !!s.trusted)).toEqual([false]);
    expect(!!d.cliTools.webTrusted).toBe(false);
    expect(d.mcp[0]!.toolsOff).toEqual(["delete_note"]);
  });

  it("are left as they are when the form is saved without touching them, and choosing Ask again is saved", () => {
    const initial = draftFrom(saved);
    // nothing touched: nothing to save, and a save of the servers anyway keeps Allow
    expect(sameSwitches(draftFrom(saved).mcp, initial.mcp)).toBe(true);
    expect(cleanSwitches(draftFrom(saved).mcp).filter((s) => s.trusted).map((s) => s.serverId)).toEqual(["s-otus", "chrome-devtools"]);
    // Ask for my OK again for Otus, and for Web: each is a change to save, and what is saved says Ask
    const asked = trustServer(initial.mcp, "s-otus", false);
    expect(sameSwitches(asked, initial.mcp)).toBe(false);
    expect(cleanSwitches(asked).find((s) => s.serverId === "s-otus")?.trusted).toBe(false);
    expect(sameCliTools({ ...initial.cliTools, webTrusted: false }, initial.cliTools)).toBe(false);
  });

  it("stay on Allow when another switch in the form changes: a server, a tool, the browser or a new server", () => {
    const allowed = (l: AgentDraft["mcp"]) => cleanSwitches(l).filter((s) => s.trusted).map((s) => s.serverId).sort();
    const initial = draftFrom(saved);
    // another server off, one of its tools off, a server new to this agent on: Otus and the browser stay on Allow
    for (const mcp of [switchServer(initial.mcp, "s-linear", false), switchTool(initial.mcp, "s-linear", "create_issue", false),
                       switchServer(initial.mcp, "s-notion", true), switchTool(initial.mcp, "s-otus", "delete_note", false)]) {
      expect(sameSwitches(mcp, initial.mcp)).toBe(false);
      expect(allowed(mcp)).toEqual(["chrome-devtools", "s-otus"]);
    }
    // a server on Allow switched off keeps its choice, so it is still Allow when switched on again
    const otusOff = switchServer(initial.mcp, "s-otus", false);
    expect(cleanSwitches(otusOff).find((s) => s.serverId === "s-otus")).toEqual({ serverId: "s-otus", on: false, toolsOff: [], trusted: true });
    expect(switchServer(otusOff, "s-otus", true).find((s) => s.serverId === "s-otus")?.trusted).toBe(true);
    // the browser switched off and on again (Browser row) keeps Allow too
    expect(switchBrowser(switchBrowser(initial.mcp, false), true).find((s) => s.serverId === "chrome-devtools")?.trusted).toBe(true);
  });
});
