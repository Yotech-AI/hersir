// HT-26 QA: the words and lists of the Projects tab beside the chat (src/lib/chatProjects.ts; Figma frames 02 and 03), word
// for word as the card gives them:
// - a block's cards are the project's In progress and Testing cards, in the board's order, then those in Review; never
//   Backlog, To do, Done, another project's or an archived card;
// - its state line ("working · 10 min", "2 to review", "idle"); an idle block's line ("4 cards in Backlog · nothing in
//   progress"); the agent's two letters (FE, BE, QA); a step of a run's log ("Edit: src/components/Header.tsx", the agent's
//   words without the result line); the newest step's quiet line; the opened block's foot ("WEB-41 · Frontend Agent · run
//   1 · 84k tokens"); the tab's foot ("Today 1 h 42 min · 1.2M tokens") and the day it counts.
import { describe, expect, it } from "vitest";
import type { Member, ProjectStatus, RunEvent, Task } from "../types";
import * as P from "./chatProjects";

const MIN = 60_000;
const NOW = 1_797_069_600_000; // 2026-12-12 10:00 UTC

const task = (o: Partial<Task> & { id: string }): Task => ({
  identifier: o.id.toUpperCase(), projectId: "p-web", title: o.id, stateId: "s-prog", stateName: "In progress", stateCategory: "in_progress",
  sortKey: "a", labels: [], ...o,
} as unknown as Task);
const status = (o: Partial<ProjectStatus> = {}): ProjectStatus => ({
  project: { id: "p-web", name: "website" }, state: "idle", activeCards: 0, waiting: 0, ...o,
});

describe("a block's cards (blockCards)", () => {
  const tasks = [
    task({ id: "web-40", stateId: "s-test", stateName: "Testing", stateCategory: "testing", sortKey: "a1" }),
    task({ id: "web-41", sortKey: "a2" }),
    task({ id: "web-39", sortKey: "a1" }),
    task({ id: "web-12", stateId: "s-review", stateName: "Review", stateCategory: "review", sortKey: "a0" }),
    task({ id: "web-50", stateId: "s-back", stateName: "Backlog", stateCategory: "backlog" }),
    task({ id: "web-51", stateId: "s-todo", stateName: "To do", stateCategory: "ready" }),
    task({ id: "web-52", stateId: "s-done", stateName: "Done", stateCategory: "done" }),
    task({ id: "web-53", stateId: "s-deploy", stateName: "Deploy", stateCategory: "deploy" }),
    task({ id: "web-54", archivedAt: 5 } as Partial<Task> & { id: string }),
    task({ id: "api-1", projectId: "p-api" }),
  ];
  const order: Record<string, number> = { "s-prog": 2, "s-test": 3, "s-review": 4 };

  it("are the project's In progress and Testing cards in the board's order (column, then place), then those in Review", () => {
    expect(P.blockCards(tasks, "p-web", (s) => order[s] ?? 0).map((t) => t.identifier)).toEqual(["WEB-39", "WEB-41", "WEB-40", "WEB-12"]);
  });

  it("never Backlog, To do, Deploy, Done, an archived card or another project's", () => {
    const ids = P.blockCards(tasks, "p-web").map((t) => t.identifier);
    for (const not of ["WEB-50", "WEB-51", "WEB-52", "WEB-53", "WEB-54", "API-1"]) expect(ids).not.toContain(not);
    expect(P.blockCards(tasks, "p-api").map((t) => t.identifier)).toEqual(["API-1"]);
    expect(P.blockCards(tasks, "p-none")).toEqual([]);
  });

  it("the active columns are In progress and Testing, as the board has them", () => {
    expect(P.ACTIVE_CATEGORIES).toEqual(["in_progress", "testing"]);
    expect(P.REVIEW_CATEGORY).toBe("review");
  });
});

// HT-26 QA round 2: the column order ChatProjects.tsx gives blockCards (boardColumnOrder, the fix for round 1's issue).
describe("the board's column order (boardColumnOrder)", () => {
  const col = (id: string, category: string, sortKey: string) => ({ id, name: id, category, sortKey });
  const tasks = [
    task({ id: "web-40", stateId: "s-test", stateName: "Testing", stateCategory: "testing", sortKey: "a" }),
    task({ id: "web-41", sortKey: "a2" }),
    task({ id: "web-39", sortKey: "a1" }),
    task({ id: "web-12", stateId: "s-review", stateName: "Review", stateCategory: "review", sortKey: "0" }),
  ];

  it("before the team's columns are loaded: In progress, then Testing, then Review, whatever the cards' sort keys", () => {
    const order = P.boardColumnOrder([], tasks);
    expect(order("s-prog")).toBeLessThan(order("s-test"));
    expect(order("s-test")).toBeLessThan(order("s-review"));
    expect(P.blockCards(tasks, "p-web", order).map((t) => t.identifier)).toEqual(["WEB-39", "WEB-41", "WEB-40", "WEB-12"]);
  });

  it("with the team's columns: their place on the board by sort key, in whatever order they come", () => {
    const states = [col("s-review", "review", "e"), col("s-test", "testing", "d"), col("s-back", "backlog", "a"), col("s-prog", "in_progress", "c")];
    const order = P.boardColumnOrder(states, tasks);
    expect([order("s-back"), order("s-prog"), order("s-test"), order("s-review")]).toEqual([0, 1, 2, 3]);
    expect(P.blockCards(tasks, "p-web", order).map((t) => t.identifier)).toEqual(["WEB-39", "WEB-41", "WEB-40", "WEB-12"]);
  });

  it("two columns of the same kind keep the board's order, which their kind alone can't tell", () => {
    const states = [col("s-prog", "in_progress", "c"), col("s-design", "in_progress", "b"), col("s-test", "testing", "d")];
    const mix = [...tasks, task({ id: "web-45", stateId: "s-design", stateName: "Design", sortKey: "z" })];
    const order = P.boardColumnOrder(states, mix);
    expect(order("s-design")).toBeLessThan(order("s-prog"));
    expect(P.blockCards(mix, "p-web", order).map((t) => t.identifier)).toEqual(["WEB-45", "WEB-39", "WEB-41", "WEB-40", "WEB-12"]);
  });

  it("a column the loaded teams don't have goes after the known ones, by its kind", () => {
    const order = P.boardColumnOrder([col("s-test", "testing", "d")], tasks);
    expect(order("s-test")).toBeLessThan(order("s-prog"));
    expect(order("s-prog")).toBeLessThan(order("s-review"));
    expect(order("s-unknown")).toBeGreaterThan(order("s-test"));
  });
});

describe("a block's state line (blockState)", () => {
  it("while it runs: 'working · 10 min', 'testing · 2 h'; without a start only the state", () => {
    expect(P.blockState(status({ state: "working", sinceMs: NOW - 10 * MIN, activeCards: 2 }), NOW)).toBe("working · 10 min");
    expect(P.blockState(status({ state: "testing", sinceMs: NOW - 125 * MIN, activeCards: 1 }), NOW)).toBe("testing · 2 h");
    expect(P.blockState(status({ state: "working", activeCards: 1 }), NOW)).toBe("working");
  });

  it("else the status bar's words: '2 to review', '1 card on hold', 'asks you', 'idle'", () => {
    expect(P.blockState(status({ state: "review", waiting: 2 }), NOW)).toBe("2 to review");
    expect(P.blockState(status({ state: "hold", waiting: 1 }), NOW)).toBe("1 card on hold");
    expect(P.blockState(status({ state: "asks", waiting: 1 }), NOW)).toBe("asks you");
    expect(P.blockState(status(), NOW)).toBe("idle");
  });
});

describe("an idle block's line (idleLine)", () => {
  it("'4 cards in Backlog · nothing in progress', '1 card in …', else 'Nothing in progress'", () => {
    const backlog = (n: number, project = "p-web") => Array.from({ length: n }, (_, i) =>
      task({ id: `b-${project}-${i}`, projectId: project, stateId: "s-back", stateName: "Backlog", stateCategory: "backlog" }));
    expect(P.idleLine([...backlog(4), ...backlog(3, "p-api")], "p-web")).toBe("4 cards in Backlog · nothing in progress");
    expect(P.idleLine(backlog(1), "p-web")).toBe("1 card in Backlog · nothing in progress");
    expect(P.idleLine(backlog(2, "p-api"), "p-web")).toBe("Nothing in progress");
    expect(P.idleLine([], "p-web")).toBe("Nothing in progress");
  });
});

describe("the agent's two letters (agentBadge)", () => {
  it("by its role: FE, BE, QA (and DO, DE, CH for the Chief)", () => {
    expect([P.agentBadge("Frontend Agent", "frontend"), P.agentBadge("Backend Agent 2", "backend"), P.agentBadge("QA Agent", "qa")]).toEqual(["FE", "BE", "QA"]);
    expect([P.agentBadge("Ops", "devops"), P.agentBadge("Designer", "design"), P.agentBadge("Team Lead", "lead")]).toEqual(["DO", "DE", "CH"]);
  });

  it("without a role, by its name: a role word first, else two words' first letters, else its first two letters", () => {
    expect(P.agentBadge("Frontend Agent 2")).toBe("FE");
    expect(P.agentBadge("QA Agent")).toBe("QA");
    expect(P.agentBadge("Docs Writer")).toBe("DW");
    expect(P.agentBadge("Translator")).toBe("TR");
    expect(P.agentBadge("")).toBe("?");
    expect(P.agentBadge(null)).toBe("?");
  });
});

describe("a run's steps (stepOf, stepTime, newestLine, runFoot)", () => {
  it("a tool is 'Name: what' (or its name alone); the agent's words lose the result line; the rest isn't a step", () => {
    expect(P.stepOf({ kind: "tool_use", name: "Edit", summary: "src/components/Header.tsx" }, 5)).toEqual({ at: 5, kind: "tool", text: "Edit: src/components/Header.tsx" });
    expect(P.stepOf({ kind: "tool_use", name: "TodoWrite", summary: "" }, null)).toEqual({ at: null, kind: "tool", text: "TodoWrite" });
    expect(P.stepOf({ kind: "text", text: "The switch works now.\nHERSIR_RESULT: {\"outcome\":\"done\"}" }, 7)).toEqual({ at: 7, kind: "text", text: "The switch works now." });
    expect(P.stepOf({ kind: "text", text: "GIZAI_RESULT: {}" }, 7), "nothing but the result line").toBeNull();
    for (const e of [{ kind: "init", session_id: "s", model: "m" }, { kind: "tool_result", is_error: false, preview: "ok" }, { kind: "other", raw_type: "x" }] as RunEvent[]) {
      expect(P.stepOf(e, 1)).toBeNull();
    }
  });

  it("a step's time is '09:52:07' on this computer's clock", () => {
    const at = new Date(2026, 11, 12, 9, 52, 7).getTime();
    expect(P.stepTime(at)).toBe("09:52:07");
  });

  it("the newest step's line: 'Frontend Agent · WEB-41 · Edit: src/components/Header.tsx'", () => {
    expect(P.newestLine("Frontend Agent", "WEB-41", "Edit: src/components/Header.tsx")).toBe("Frontend Agent · WEB-41 · Edit: src/components/Header.tsx");
  });

  it("an opened block's foot: 'WEB-41 · Frontend Agent · run 1 · 84k tokens', parts left out when unknown", () => {
    expect(P.runFoot("WEB-41", "Frontend Agent", 1, 84_000)).toBe("WEB-41 · Frontend Agent · run 1 · 84k tokens");
    expect(P.runFoot("WEB-41", null, 0, 0)).toBe("WEB-41");
    expect(P.runFoot("WEB-41", "QA Agent", 3, 1_250_000)).toBe("WEB-41 · QA Agent · run 3 · 1.3M tokens");
  });
});

describe("the tab's foot (spanText, todayText, todayRange)", () => {
  it("'Today 1 h 42 min · 1.2M tokens'; '38 min', '2 h', '0 min'", () => {
    expect(P.todayText(102 * MIN, 1_200_000)).toBe("Today 1 h 42 min · 1.2M tokens");
    expect([P.spanText(38 * MIN + 59_000), P.spanText(120 * MIN), P.spanText(0), P.spanText(-5)]).toEqual(["38 min", "2 h", "0 min", "0 min"]);
    expect(P.todayText(0, 0)).toBe("Today 0 min · 0 tokens");
  });

  it("counts today on this computer's clock: from midnight up to the next", () => {
    const now = new Date(2026, 11, 12, 15, 30).getTime();
    const { since, until } = P.todayRange(now);
    expect(since).toBe(new Date(2026, 11, 12).getTime());
    expect(until).toBe(new Date(2026, 11, 13).getTime());
    expect(P.todayRange(since)).toEqual({ since, until });
  });
});

describe("a row's agent (rowAgent)", () => {
  const fe = { actorId: "a-fe", name: "Frontend Agent", roleKey: "frontend" } as Member;
  it("the one running it now, else its agent assignee, else none", () => {
    expect(P.rowAgent(task({ id: "web-41", assigneeName: "Backend Agent", assigneeKind: "agent" } as Partial<Task> & { id: string }), fe)).toEqual({ name: "Frontend Agent", badge: "FE" });
    expect(P.rowAgent(task({ id: "web-41", assigneeName: "Backend Agent", assigneeKind: "agent" } as Partial<Task> & { id: string }), null)).toEqual({ name: "Backend Agent", badge: "BE" });
    expect(P.rowAgent(task({ id: "web-41", assigneeName: "Jefsev", assigneeKind: "user" } as Partial<Task> & { id: string }), null)).toBeNull();
  });
});
