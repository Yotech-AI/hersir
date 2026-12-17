// GA-96 QA: agents that share one memory folder, the UI's pure parts. The agent form's Shares memory with in
// src/lib/agents.ts (HT-49: gone from the form; sharing saved before stays as saved), and where an agent's memory is for
// the sidebar and the Memory page (memoryHome, sharersOf, and the scope and count they give) in src/lib/memory.ts.
import { describe, expect, it } from "vitest";
import { draftFrom, inputFrom, isLeadDraft } from "./agents";
import { inScope, memoryHome, memoryScope, noteCount, sharersOf } from "./memory";
import type { Member, MemoryNote } from "../types";

const agent = (actorId: string, name: string, more: Partial<Member> = {}): Member => ({
  actorId, name, kind: "agent", roleKey: "backend", handle: name.toLowerCase().replace(/ /g, "-"), status: "active", isLead: false,
  chatEnabled: false, ...more,
});
const lead = agent("lead", "Team Lead", { roleKey: "lead", isLead: true, chatEnabled: true });
const be = agent("be", "Backend Agent");
const be2 = agent("be2", "Backend Agent 2", { sharesMemoryWith: "be" });
const fe = agent("fe", "Frontend Agent", { roleKey: "frontend" });
const chat = agent("chat", "Chat Agent", { chatEnabled: true });
const leadNoChat = agent("lead2", "Second Lead", { roleKey: "lead", isLead: true });
const gone = agent("old", "Old Agent", { status: "archived" });
const team = [lead, be, be2, fe, chat, leadNoChat, gone];

// HT-49: the agent form no longer offers Shares memory with (its choices and what a pick stored went with it). The draft
// has no shared folder, and a save sends none (null: unchanged), so an agent that shared memory before still shares it, and
// a new agent gets its own folder.
describe("Shares memory with: saved and loaded", () => {
  it("is not in the draft, and a save sends none, for a new agent and one saved before it existed", () => {
    for (const d of [draftFrom(null), draftFrom(be), draftFrom({ ...be, sharesMemoryWith: null })]) {
      expect(d).not.toHaveProperty("memoryWith");
      expect(inputFrom(d).sharesMemoryWith).toBeNull();
    }
  });
  it("leaves an agent that shares a folder as saved, also when another field changes", () => {
    const d = draftFrom(be2);
    expect(d).not.toHaveProperty("memoryWith");
    expect(inputFrom(d).sharesMemoryWith).toBeNull();
    expect(inputFrom({ ...d, model: "sonnet" }).sharesMemoryWith).toBeNull();
  });
  it("is never sent for the Team Lead either: the lead role or Chat on keeps its own notes", () => {
    const d = { ...draftFrom(be2) };
    expect(isLeadDraft(d)).toBe(false);
    expect(isLeadDraft({ ...d, role: "lead" })).toBe(true);
    expect(isLeadDraft({ ...d, chat: true })).toBe(true);
    expect(inputFrom({ ...d, role: "lead" }).sharesMemoryWith).toBeNull();
    expect(inputFrom({ ...d, chat: true }).sharesMemoryWith).toBeNull();
  });
});

describe("where an agent's memory is (the sidebar and the Memory page)", () => {
  const note = (id: string, path: string, ownerId?: string): MemoryNote =>
    ({ id, path, scope: ownerId ? "agent" : "shared", ownerId, bodyMd: "", currentVersion: 1, updatedAt: 1, chars: 0 });
  const notes = [
    note("n1", "Agents/Backend Agent/Notes", "be"), note("n2", "Agents/Backend Agent/Gotchas", "be"),
    note("n3", "Agents/Frontend Agent/Notes", "fe"), note("n4", "Standards/Rust style"), note("n5", "Agents/Other Team Agent/Notes", "other"),
  ];

  it("is its own folder for an agent that shares with nobody, as before", () => {
    expect(memoryHome(be, team, notes)).toEqual({ ownerId: "be", name: "Backend Agent", shares: false });
    expect(memoryHome(fe, team, notes)).toEqual({ ownerId: "fe", name: "Frontend Agent", shares: false });
    expect(memoryHome({ ...fe, sharesMemoryWith: "fe" }, team, notes).shares).toBe(false);
  });
  it("is the group's folder for an agent that shares, by the owner's name", () => {
    expect(memoryHome(be2, team, notes)).toEqual({ ownerId: "be", name: "Backend Agent", shares: true });
  });
  it("finds the folder's name in the notes when the owner is on another team, else says Agent", () => {
    const x = agent("x", "Shop Agent", { sharesMemoryWith: "other" });
    expect(memoryHome(x, team, notes)).toEqual({ ownerId: "other", name: "Other Team Agent", shares: true });
    expect(memoryHome(agent("y", "Y", { sharesMemoryWith: "nobody" }), team, notes)).toEqual({ ownerId: "nobody", name: "Agent", shares: true });
  });
  it("names the agents that share an owner's folder", () => {
    expect(sharersOf("be", team)).toEqual(["Backend Agent 2"]);
    expect(sharersOf("fe", team)).toEqual([]);
    expect(sharersOf("be2", [...team, agent("be3", "Backend Agent 3", { sharesMemoryWith: "be" })])).toEqual([]);
  });
  it("gives every member of a group the group's folder and its count; the others keep theirs", () => {
    const scopeOf = (m: Member) => { const h = memoryHome(m, team, notes); return memoryScope(h.ownerId, h.name); };
    expect(scopeOf(be2)).toEqual(scopeOf(be));
    expect(scopeOf(be2)).toEqual({ kind: "agent", agentId: "be", folder: "Agents/Backend Agent" });
    expect(notes.filter((n) => inScope(n, scopeOf(be2))).map((n) => n.path)).toEqual(["Agents/Backend Agent/Notes", "Agents/Backend Agent/Gotchas"]);
    expect([noteCount(notes, scopeOf(be)), noteCount(notes, scopeOf(be2)), noteCount(notes, scopeOf(fe))]).toEqual([2, 2, 1]);
    // the Frontend Agent's and the shared notes are never in the group's view
    expect(notes.filter((n) => inScope(n, scopeOf(be2))).some((n) => n.ownerId === "fe" || n.scope === "shared")).toBe(false);
  });
});
