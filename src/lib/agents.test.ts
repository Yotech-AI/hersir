import { describe, expect, it } from "vitest";
import { dollarsToMicros, microsToDollars, ruleSentence, wakeupLabel } from "./agents";
import type { Member } from "../types";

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
  // GA-19's Use memory per agent. HT-49: gone: Settings → Runs decides for every agent, and a save leaves one saved off as it is
  it("have no Use memory of their own, and a save sends none, also for an agent saved with it off (HT-49)", () => {
    expect(draftFrom(null)).not.toHaveProperty("memory");
    expect(inputFrom(draftFrom(null)).useMemory).toBeNull();
    const m = { actorId: "a", name: "Backend Agent", kind: "agent", roleKey: "backend", handle: "b", status: "active", isLead: false, allowedTools: [], chatEnabled: false };
    expect(draftFrom({ ...m, useMemory: false })).not.toHaveProperty("memory");
    expect(inputFrom({ ...draftFrom({ ...m, useMemory: false }), model: "sonnet" }).useMemory).toBeNull();
  });
  // HT-49: the form has no Chat: an agent's chat setting stays as saved (null: unchanged), and the Chief keeps it
  it("keep an agent's chat setting: an agent without Chat sends none, the Chief sends Chat on", () => {
    const m = { actorId: "a", name: "Backend Agent", kind: "agent", roleKey: "backend", handle: "b", status: "active", isLead: false, allowedTools: [], chatEnabled: false };
    expect(draftFrom(m).chat).toBe(false);
    expect(inputFrom(draftFrom(m)).chatEnabled).toBeNull();
    expect(inputFrom(draftFrom({ ...m, roleKey: "lead", isLead: true, chatEnabled: true })).chatEnabled).toBe(true);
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

// HT-49: the Chief's board check (its heartbeat, HT-72) moved from the agent form to Settings → Runs: the draft has none, and
// a save sends none (null: unchanged), so the heartbeat stays as saved.
describe("the board check setting", () => {
  const lead = { actorId: "a", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "l", status: "active", isLead: true, allowedTools: [], chatEnabled: true };
  it("is not in the draft, and a save sends none, for the Chief with or without one", () => {
    for (const m of [lead, { ...lead, boardCheckMinutes: 30 }]) {
      const d = draftFrom(m);
      expect(d).not.toHaveProperty("boardCheck");
      expect(d).not.toHaveProperty("boardMinutes");
      expect(inputFrom(d).boardCheckMinutes).toBeNull();
      expect(inputFrom({ ...d, effort: "high" }).boardCheckMinutes).toBeNull();
    }
  });
});

describe("a Team Lead with both a board check and folders (GA-35 and GA-45, merged by GA-47)", () => {
  const lead = { actorId: "a", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "l", status: "active", isLead: true, allowedTools: [],
    chatEnabled: true, boardCheckMinutes: 30, folders: [{ path: "/srv/shared", access: "read" as const }] };
  // HT-49: neither is in the form any more; a save leaves both as saved
  it("loads neither into the form, and a save leaves both as saved, also when another field changes", () => {
    const d = draftFrom(lead);
    expect(d).not.toHaveProperty("folders");
    expect(d).not.toHaveProperty("boardMinutes");
    expect(inputFrom(d)).toMatchObject({ chatEnabled: true, boardCheckMinutes: null, folders: null });
    expect(inputFrom({ ...d, model: "opus" })).toMatchObject({ model: "opus", chatEnabled: true, boardCheckMinutes: null, folders: null });
  });
});

// HT-21: Hersir has no tool rules of its own: the agent form's draft has no permission mode and no allowed commands, a new
// agent starts with none (no DEFAULT_TOOLS any more), and a save sends neither, also for an agent saved with them before.
describe("no permission mode and no allowed commands (HT-21)", () => {
  const old = { actorId: "a", name: "Backend Agent", kind: "agent", roleKey: "backend", handle: "b", status: "active", isLead: false,
    chatEnabled: false, permissionMode: "bypassPermissions", allowedTools: ["Bash(git status:*)", "Bash(*)"] } as unknown as Member;
  it("a new agent's draft and what it saves have neither", () => {
    for (const d of [draftFrom(), draftFrom(null, { name: "Backend Agent", role: "backend" }), draftFrom(null, { name: "Chief", role: "lead", chat: true })]) {
      for (const k of ["permissionMode", "tools", "allowedTools"]) expect(d, k).not.toHaveProperty(k);
      for (const k of ["permissionMode", "allowedTools"]) expect(inputFrom(d), k).not.toHaveProperty(k);
    }
  });
  it("an agent saved with them before loads and saves without them", () => {
    const d = draftFrom(old);
    for (const k of ["permissionMode", "tools", "allowedTools"]) expect(d, k).not.toHaveProperty(k);
    const input = inputFrom({ ...d, model: "sonnet" });
    expect(input).toMatchObject({ name: "Backend Agent", roleKey: "backend", model: "sonnet" });
    for (const k of ["permissionMode", "allowedTools"]) expect(input, k).not.toHaveProperty(k);
  });
});

// GA-271: Web on Allow for the Chief. HT-18: nothing reads it any more, but it stays as saved. HT-20: the agent form has no
// Tools section and Hersir keeps no MCP servers, so the draft has no MCP switches; Web's choice as saved still comes back
// with the form, so a save doesn't lose it.
import { sameCliTools } from "./cliTools";

describe("an agent's Web on Allow as saved (GA-271, HT-20)", () => {
  const chief = (webTrusted?: boolean) => ({
    actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: true, allowedTools: [], chatEnabled: true,
    tools: { mcp: [{ serverId: "s-otus", on: true, toolsOff: [], trusted: true }] },
    cliTools: { webSearch: true, webFetch: true, fetchDomains: [], insecureCerts: false, builtin: [], slashCommands: false, screenshots: false,
      ...(webTrusted === undefined ? {} : { webTrusted }) },
  });

  it("comes back when the form opens again, and the draft keeps no MCP switches", () => {
    const d = draftFrom(chief(true) as never);
    expect(d.cliTools.webTrusted).toBe(true);
    expect(d).not.toHaveProperty("mcp");
    expect(inputFrom(d)).not.toHaveProperty("mcp");
  });

  it("reads as Ask for my OK for an agent saved before the choice existed", () => {
    expect(!!draftFrom(chief() as never).cliTools.webTrusted).toBe(false);
  });

  it("is left as it is when the form is saved without touching it", () => {
    expect(sameCliTools(draftFrom(chief(true) as never).cliTools, draftFrom(chief(true) as never).cliTools)).toBe(true);
  });
});
