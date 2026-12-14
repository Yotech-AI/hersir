// HT-48 QA: the words the chat and the side panel use for the projects' Coordinators (lib/coordinators.ts), and how the main
// chat groups a Coordinator's answer (lib/chat.ts groupMessages, HT-45's meta {"kind": "coordinator", "project": "<KEY>",
// "thread": "<id>"}):
// - "HT Coordinator", "HT Coordinator is working…", and the Projects tab's line: "Coordinator idle", "Coordinator working on:
//   <the request's first line>", "Coordinator waits for you";
// - the working lines under the Chief's answer are those of the Coordinators that work on a request the Chief handed on;
// - a Coordinator's answer, and its blocks under it, are a group of their own, marked with its project's key; a Chief answer
//   right before or after it stays its own group, with no key; two projects' answers are two groups.
import { describe, expect, it } from "vitest";
import { coordinatorKey, coordinatorLine, coordinatorName, handedWork, workingLine } from "./coordinators";
import { groupMessages } from "./chat";
import type { ChatMessage, CoordinatorState } from "../types";

const state = (o: Partial<CoordinatorState> = {}): CoordinatorState =>
  ({ projectId: "p-ht", key: "HT", name: "HT Coordinator", threadId: "c-ht", state: "idle", working: false, handed: false, ...o });

describe("the words", () => {
  it("'HT Coordinator' and 'HT Coordinator is working…'", () => {
    expect(coordinatorName("HT")).toBe("HT Coordinator");
    expect(workingLine("HT")).toBe("HT Coordinator is working…");
  });

  it("the Projects tab's line for each state", () => {
    expect(coordinatorLine(state())).toBe("Coordinator idle");
    expect(coordinatorLine(state({ state: "working", working: true, request: "Export to CSV" }))).toBe("Coordinator working on: Export to CSV");
    expect(coordinatorLine(state({ state: "working", working: true }))).toBe("Coordinator working");
    // what it waits for wins over the turn that runs
    expect(coordinatorLine(state({ state: "waits", working: true, request: "Export to CSV" }))).toBe("Coordinator waits for you");
    expect(coordinatorLine(state({ state: "waits" }))).toBe("Coordinator waits for you");
  });
});

describe("handedWork: the working lines under the Chief's answer", () => {
  it("only the Coordinators working on a request the Chief handed on", () => {
    const list = [
      state({ projectId: "p-ht", key: "HT", state: "working", working: true, handed: true, request: "Export" }),
      // your own message in its conversation: its answer stays there
      state({ projectId: "p-web", key: "WEB", state: "working", working: true, handed: false }),
      state({ projectId: "p-api", key: "API" }),
      // it asks you something while its handed turn runs: it still works on it
      state({ projectId: "p-blog", key: "BLOG", state: "waits", working: true, handed: true }),
    ];
    expect(handedWork(list).map((c) => c.key)).toEqual(["HT", "BLOG"]);
    expect(handedWork(null)).toEqual([]);
    expect(handedWork([])).toEqual([]);
  });
});

describe("coordinatorKey", () => {
  it("is the project's key of a Coordinator's message, null for the Chief's and yours", () => {
    expect(coordinatorKey({ kind: "coordinator", project: "HT", thread: "c-ht" })).toBe("HT");
    expect(coordinatorKey({ kind: "switch" })).toBeNull();
    expect(coordinatorKey({ kind: "coordinator" })).toBeNull();
    expect(coordinatorKey({ kind: "coordinator", project: "" })).toBeNull();
    expect(coordinatorKey(null)).toBeNull();
    expect(coordinatorKey(undefined)).toBeNull();
  });
});

describe("groupMessages with a Coordinator's answer", () => {
  const HT = { kind: "coordinator", project: "HT", thread: "c-ht" };
  const m = (id: string, role: string, at: number, meta: ChatMessage["meta"] = null): ChatMessage =>
    ({ id, threadId: "main", role, authorName: meta ? "HT Coordinator" : role === "user" ? "You" : "Chief", bodyMd: id, createdAt: at, meta });

  it("is a group of its own with its key, with its cards made under it; the Chief's answers before and after have none", () => {
    const g = groupMessages([
      m("u1", "user", 0),
      m("chief1", "agent", 1000),
      m("ht1", "agent", 2000, HT),
      m("ht-card", "tool", 2100, HT),
      m("chief2", "agent", 3000),
    ]);
    expect(g.map((x) => [x.side, x.items.map((i) => i.id), x.coordinator ?? null])).toEqual([
      ["user", ["u1"], null],
      ["agent", ["chief1"], null],
      ["agent", ["ht1", "ht-card"], "HT"],
      ["agent", ["chief2"], null],
    ]);
    // the Chief's groups carry no key at all
    expect("coordinator" in g[1]).toBe(false);
  });

  it("two projects' answers right after each other are two groups", () => {
    const WEB = { kind: "coordinator", project: "WEB", thread: "c-web" };
    const g = groupMessages([m("ht1", "agent", 0, HT), m("web1", "agent", 1000, WEB), m("ht2", "agent", 2000, HT)]);
    expect(g.map((x) => x.coordinator)).toEqual(["HT", "WEB", "HT"]);
  });

  it("a note naming HT's Coordinator stays a system note, with no head", () => {
    const g = groupMessages([m("n1", "system", 0, { ...HT, status: "failed" })]);
    expect(g).toHaveLength(1);
    expect(g[0].side).toBe("system");
    expect(g[0].coordinator).toBeUndefined();
  });
});
