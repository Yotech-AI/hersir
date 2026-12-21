// HT-153 QA: the one board source (lib/boardSource.ts) the phone's board and card page read through: getBoard(project)
// and getCard(id), over the computer's reads only (list_projects, get_team, list_tasks, item_id, get_task, list_runs,
// live_runs, list_comments). The api is faked: every call is kept, and a call the test didn't answer fails, so a write
// the source made would show in the calls.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Comment, LiveRun, Project, Run, Task, Team } from "../types";

const h = vi.hoisted(() => ({ calls: [] as [string, unknown[]][], answers: {} as Record<string, (...a: unknown[]) => unknown> }));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      h.calls.push([k, a]);
      const f = h.answers[k];
      return f ? Promise.resolve().then(() => f(...a)) : Promise.reject(new Error(`${k} wasn't expected`));
    };
  }
  return out;
});

const src = await import("./boardSource");
const READS = new Set(["listProjects", "getTeam", "listTasks", "itemId", "getTask", "listRuns", "liveRuns", "listComments"]);

const NOW = 1_800_000_000_000;
const team = (): Team => ({
  id: "team1", name: "Team", labels: [],
  members: [{ actorId: "a-fe", name: "Frontend Agent" }, { actorId: "a-qa", name: "QA Agent" }],
  states: [
    { id: "s-done", name: "Done", category: "done", sortKey: "d" },
    { id: "s-backlog", name: "Backlog", category: "backlog", sortKey: "a" },
    { id: "s-todo", name: "To do", category: "unstarted", sortKey: "b" },
    { id: "s-doing", name: "In progress", category: "started", sortKey: "c" },
  ],
} as unknown as Team);
const task = (id: string, o: Partial<Task> = {}): Task => ({
  id, identifier: `KADE-${id.slice(1)}`, title: `Card ${id}`, projectId: "p1", stateId: "s-backlog", stateName: "Backlog", sortKey: id,
  priority: 0, hold: null, withLead: false, archivedAt: null, assigneeName: null, descriptionMd: "", ...o,
} as unknown as Task);
const run = (id: string, o: Partial<Run> = {}): Run => ({
  id, agentId: "a-fe", agentName: "Frontend Agent", status: "succeeded", outcome: null, createdAt: NOW - 1000, startedAt: NOW - 1000, endedAt: NOW, ...o,
} as unknown as Run);
const project = { id: "p1", key: "KADE", name: "Kade portal", teamId: "team1", openCards: 3, active: true, updatedAt: 1 };

beforeEach(() => { h.calls = []; h.answers = {}; });
const onlyReads = () => expect(h.calls.map(([k]) => k).filter((k) => !READS.has(k))).toEqual([]);

describe("listBoardProjects", () => {
  it("the computer's projects, with their team, open cards and whether active", async () => {
    h.answers.listProjects = () => [
      { id: "p1", key: "KADE", name: "Kade portal", teamId: "team1", openTasks: 4, status: "active", updatedAt: 5 },
      { id: "p2", key: "OLD", name: "Old", teamId: null, openTasks: 0, status: "paused", updatedAt: 2 },
    ] as unknown as Project[];
    expect(await src.listBoardProjects()).toEqual([
      { id: "p1", key: "KADE", name: "Kade portal", teamId: "team1", openCards: 4, active: true, updatedAt: 5 },
      { id: "p2", key: "OLD", name: "Old", teamId: null, openCards: 0, active: false, updatedAt: 2 },
    ]);
    onlyReads();
  });
});

describe("getBoard", () => {
  it("the team's columns in their order, each with the project's own cards in order, archived cards left out", async () => {
    h.answers.getTeam = () => team();
    h.answers.listTasks = () => [
      task("t3", { stateId: "s-todo", sortKey: "b" }),
      task("t1", { sortKey: "b" }),
      task("t2", { sortKey: "a" }),
      task("t9", { projectId: "p2" }),
      task("t8", { archivedAt: 5 } as Partial<Task>),
    ];
    h.answers.liveRuns = () => [];
    const b = await src.getBoard(project);
    expect(h.calls.find(([k]) => k === "getTeam")?.[1]).toEqual(["team1"]);
    expect(h.calls.find(([k]) => k === "listTasks")?.[1]).toEqual([{ projectId: "p1" }]);
    expect(b.project).toBe(project);
    expect(b.columns.map((c) => [c.name, c.cards.map((t) => t.id)])).toEqual([
      ["Backlog", ["t2", "t1"]], ["To do", ["t3"]], ["In progress", []], ["Done", []],
    ]);
    expect(b.columns[0]!.cards[0]).toEqual({ id: "t2", identifier: "KADE-2", title: "Card t2", working: null, onHold: false });
    onlyReads();
  });

  it("a card an agent works on has who and since when; one on hold for you is on hold, one whose question is with the Chief isn't", async () => {
    h.answers.getTeam = () => team();
    h.answers.listTasks = () => [task("t1"), task("t2", { hold: "Which colour?" } as Partial<Task>), task("t3", { hold: "x", withLead: true } as Partial<Task>), task("t4")];
    h.answers.liveRuns = () => [
      { runId: "r1", taskId: "t1", agentId: "a-fe" },
      // its run isn't in the list yet: the team's name for the agent, no start
      { runId: "r-gone", taskId: "t4", agentId: "a-qa" },
      { runId: "r5", taskId: "elsewhere", agentId: "a-qa" },
    ] as LiveRun[];
    h.answers.listRuns = (id) => (id === "t1" ? [run("r1", { status: "running", startedAt: NOW - 600_000, endedAt: null })] : []);
    const b = await src.getBoard(project);
    const cards = b.columns[0]!.cards;
    expect(cards.find((c) => c.id === "t1")!.working).toEqual({ agent: "Frontend Agent", sinceMs: NOW - 600_000 });
    expect(cards.find((c) => c.id === "t4")!.working).toEqual({ agent: "QA Agent", sinceMs: null });
    expect(cards.find((c) => c.id === "t2")!.onHold).toBe(true);
    expect(cards.find((c) => c.id === "t3")!.onHold).toBe(false);
    // only the runs of this board's cards are read
    expect(h.calls.filter(([k]) => k === "listRuns").map(([, a]) => a[0]).sort()).toEqual(["t1", "t4"]);
    onlyReads();
  });

  it("live runs that can't be read leave the board without working lines, not without a board", async () => {
    h.answers.getTeam = () => team();
    h.answers.listTasks = () => [task("t1")];
    h.answers.liveRuns = () => { throw new Error("no"); };
    const b = await src.getBoard(project);
    expect(b.columns[0]!.cards[0]!.working).toBeNull();
  });
});

describe("getCard", () => {
  const answerCard = (o: Partial<Task> = {}) => {
    h.answers.itemId = () => "t1";
    h.answers.getTask = () => task("t1", { identifier: "KADE-131", title: "The board on a phone", stateName: "In progress", priority: 2,
      descriptionMd: "Read-only first.", assigneeName: "Backend Agent", ...o } as Partial<Task>);
  };

  it("by its identifier (item_id) or by its internal id: id, title, column, priority, text", async () => {
    answerCard();
    h.answers.listRuns = () => [];
    h.answers.listComments = () => [];
    h.answers.liveRuns = () => [];
    const c = await src.getCard("KADE-131");
    expect(h.calls.find(([k]) => k === "itemId")?.[1]).toEqual(["task", "KADE-131"]);
    expect(h.calls.find(([k]) => k === "getTask")?.[1]).toEqual(["t1"]);
    expect(c).toMatchObject({ id: "t1", identifier: "KADE-131", title: "The board on a phone", projectId: "p1", column: "In progress", priority: 2,
      descriptionMd: "Read-only first.", agent: "Backend Agent", working: null, onHold: false, runs: [], comments: [] });
    h.calls = [];
    await src.getCard("0193-internal-id");
    expect(h.calls.map(([k]) => k)).not.toContain("itemId");
    expect(h.calls.find(([k]) => k === "getTask")?.[1]).toEqual(["0193-internal-id"]);
    onlyReads();
  });

  it("runs newest first with how each went; comments oldest first; the agent at work now is the card's agent", async () => {
    answerCard();
    h.answers.listRuns = () => [
      run("old", { startedAt: NOW - 3_000_000, endedAt: NOW - 2_000_000, outcome: "ready_for_testing" }),
      run("now", { status: "running", startedAt: NOW - 60_000, endedAt: null, agentName: "QA Agent" }),
      run("mid", { startedAt: NOW - 2_000_000, endedAt: NOW - 1_000_000, outcome: "qa_fail" }),
      run("stop", { status: "cancelled", startedAt: NOW - 4_000_000 }),
    ];
    h.answers.listComments = () => [
      { id: "c2", authorName: "QA Agent", bodyMd: "Second", createdAt: 20 },
      { id: "c1", authorName: "Frontend Agent", bodyMd: "First", createdAt: 10 },
    ] as Comment[];
    h.answers.liveRuns = () => [{ runId: "now", taskId: "t1", agentId: "a-qa" }];
    const c = await src.getCard("KADE-131");
    expect(c.runs.map((r) => [r.id, r.running, r.result, r.outcome])).toEqual([
      ["now", true, "live", ""], ["mid", false, "danger", "QA failed"], ["old", false, "success", "ready for testing"], ["stop", false, "off", "stopped"],
    ]);
    expect(c.comments).toEqual([
      { id: "c1", author: "Frontend Agent", at: 10, bodyMd: "First" },
      { id: "c2", author: "QA Agent", at: 20, bodyMd: "Second" },
    ]);
    expect(c.working).toEqual({ agent: "QA Agent", sinceMs: NOW - 60_000 });
    expect(c.agent).toBe("QA Agent");
    onlyReads();
  });

  it("nobody at work: its assignee, else who ran on it last, else none; on hold for you", async () => {
    answerCard({ assigneeName: null, hold: "Which colour?" } as Partial<Task>);
    h.answers.listRuns = () => [run("a", { agentName: "Backend Agent", startedAt: 1 }), run("b", { agentName: "Frontend Agent", startedAt: 2 })];
    h.answers.listComments = () => [];
    h.answers.liveRuns = () => [];
    const c = await src.getCard("KADE-131");
    expect(c.agent).toBe("Frontend Agent");
    expect(c.onHold).toBe(true);
    h.answers.listRuns = () => [];
    expect((await src.getCard("KADE-131")).agent).toBeNull();
  });
});

describe("one source", () => {
  it("sourceFor gives the computer's source; getBoard and getCard read through it", () => {
    expect(src.sourceFor()).toBe(src.computerSource);
    expect(src.sourceFor(project)).toBe(src.computerSource);
    expect(Object.keys(src.computerSource).sort()).toEqual(["board", "card", "projects"]);
  });
});
