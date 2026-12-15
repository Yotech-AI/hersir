// HT-114 QA: where Send back sends a card in Review (lib/sendBack), for both Send back buttons (Waiting for you's review rows
// and the card beside the chat). On a board of Backlog, Research, Design, To do, In progress, Testing, Review:
// - the column of the card's last building run, assigned to that run's agent: a backend card to In progress with Backend
//   Agent, a research card to Research with the R&D Agent, a design card to Design; never the first work column (Research)
//   just because it comes first;
// - QA's, the Chief's, a Coordinator's and DevOps' runs don't build: they are passed over;
// - the builder paused, or gone from the team: the same column, and no one is assigned;
// - no building run: null, and sendBack posts nothing, moves nothing and throws "This card has no builder's run yet; move
//   it with Move to.";
// - sendBack posts the comment first, then assigns the agent (skipped when it is the assignee already), then moves the card
//   to the bottom of the column;
// - the button's title and the text box's placeholder name the column and the agent.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChangeEntry, Member, Run, Team } from "../types";

const api = vi.hoisted(() => ({
  calls: [] as unknown[][],
  task: null as Record<string, unknown> | null, runs: [] as unknown[], activity: [] as unknown[], team: null as unknown,
  tasks: [] as unknown[],
}));
vi.mock("../api", () => ({
  getTask: async (id: string) => { api.calls.push(["getTask", id]); return { ...api.task }; },
  listRuns: async (id: string) => { api.calls.push(["listRuns", id]); return [...api.runs]; },
  taskActivity: async (id: string) => { api.calls.push(["taskActivity", id]); return [...api.activity]; },
  getProject: async (id: string) => { api.calls.push(["getProject", id]); return { id, teamId: "team1" }; },
  getTeam: async (id: string) => { api.calls.push(["getTeam", id]); return api.team; },
  addComment: async (...a: unknown[]) => { api.calls.push(["addComment", ...a]); return "c1"; },
  updateTask: async (...a: unknown[]) => { api.calls.push(["updateTask", ...a]); },
  listTasks: async (f: unknown) => { api.calls.push(["listTasks", f]); return [...api.tasks]; },
  moveTask: async (...a: unknown[]) => { api.calls.push(["moveTask", ...a]); },
}));

const { NO_BUILDER_RUN, sendBack, sendBackPlaceholder, sendBackTitle, sendBackTo, loadSendBack } = await import("./sendBack");
const { keyBetween } = await import("./sortKey");

// ---- My team's board: Backlog, Research, Design, To do, In progress, Testing, Review ----
const states = [
  { id: "s-backlog", name: "Backlog", category: "backlog", sortKey: "a0" },
  { id: "s-research", name: "Research", category: "in_progress", sortKey: "a1", agentIds: ["a-rd"] },
  { id: "s-design", name: "Design", category: "in_progress", sortKey: "a2", agentIds: ["a-design"] },
  { id: "s-todo", name: "To do", category: "ready", sortKey: "a3" },
  { id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a4", agentIds: ["a-be", "a-fe"] },
  { id: "s-test", name: "Testing", category: "testing", sortKey: "a5", agentIds: ["a-qa"] },
  { id: "s-review", name: "Review", category: "review", sortKey: "a6" },
];
const agent = (actorId: string, name: string, roleKey: string, status = "active") =>
  ({ actorId, name, kind: "agent", roleKey, status, handle: roleKey, isLead: false, chatEnabled: false }) as Member;
const members = () => [
  agent("a-be", "Backend Agent", "backend"), agent("a-fe", "Frontend Agent", "frontend"), agent("a-rd", "R&D Agent", "research"),
  agent("a-design", "Design Agent", "design"), agent("a-qa", "QA Agent", "qa"), agent("a-coord", "HT Coordinator", "coordinator"),
  agent("a-lead", "The Chief", "lead"), agent("a-ops", "DevOps Agent", "devops"),
];
const team = (o: Partial<Team> = {}): Team => ({ id: "team1", name: "My team", labels: [], states: states.map((s) => ({ ...s })), members: members(), ...o });

const T = 1_797_000_000_000;
const MIN = 60_000;
const move = (at: number, from: string, to: string): ChangeEntry => ({ at, table: "tasks", op: "update", diff: { column: [from, to] } });
let n = 0;
const run = (agentId: string, agentName: string, start: number, end: number | null, o: Partial<Run> = {}): Run => ({
  id: `r${++n}`, agentId, agentName, taskId: "t1", trigger: "assigned", status: end == null ? "running" : "succeeded",
  createdAt: start, startedAt: start, endedAt: end, costUsdMicros: 0, inputTokens: 0, outputTokens: 0, logPath: "", ...o,
} as Run);

/** A backend card: To do → In progress at its run's start, Backend Agent builds it, In progress → Testing at the end, QA
 *  passes it, Testing → Review. */
const backendCard = () => ({
  runs: [
    run("a-qa", "QA Agent", T + 40 * MIN, T + 50 * MIN, { outcome: "qa_pass" }),
    run("a-be", "Backend Agent", T + MIN, T + 30 * MIN, { outcome: "ready_for_testing" }),
  ],
  activity: [
    { at: T - MIN, table: "tasks", op: "insert", diff: { title: "Orders endpoint" } } as ChangeEntry,
    move(T + MIN, "To do", "In progress"),
    move(T + 30 * MIN, "In progress", "Testing"),
    move(T + 50 * MIN, "Testing", "Review"),
    { at: T + 51 * MIN, table: "comments", op: "insert", diff: { bodyMd: "QA passed" } } as ChangeEntry,
  ],
});

beforeEach(() => {
  api.calls = []; n = 0;
  api.task = { id: "t1", projectId: "p1", stateName: "Review", assigneeId: "a-qa" };
  api.team = team();
  api.tasks = [
    { id: "x1", stateId: "s-prog", sortKey: "a5" }, { id: "x2", stateId: "s-prog", sortKey: "a7" }, { id: "x3", stateId: "s-research", sortKey: "a9" },
    { id: "t1", stateId: "s-review", sortKey: "zz" },
  ];
});

describe("sendBackTo: the column of the card's last building run, to that run's agent", () => {
  it("a backend card whose last building run was Backend Agent in In progress: In progress, Backend Agent; never Research", () => {
    const { runs, activity } = backendCard();
    const to = sendBackTo(runs, activity, "Review", team())!;
    expect(to.column.name).toBe("In progress");
    expect(to.column.id).toBe("s-prog");
    expect(to).toMatchObject({ agentName: "Backend Agent", agentId: "a-be", off: null });
  });

  it("a research card whose last building run was in Research: Research, with that R&D agent", () => {
    const runs = [run("a-rd", "R&D Agent", T + MIN, T + 20 * MIN)];
    const activity = [move(T, "To do", "Research"), move(T + 20 * MIN, "Research", "Review")];
    const to = sendBackTo(runs, activity, "Review", team())!;
    expect([to.column.name, to.agentName, to.agentId, to.off]).toEqual(["Research", "R&D Agent", "a-rd", null]);
  });

  it("a design card goes to Design with its design agent", () => {
    const runs = [run("a-design", "Design Agent", T + MIN, T + 20 * MIN)];
    const activity = [move(T + MIN, "To do", "Design"), move(T + 20 * MIN, "Design", "Review")];
    expect(sendBackTo(runs, activity, "Review", team())).toMatchObject({ column: { name: "Design" }, agentId: "a-design" });
  });

  it("the last building run counts: researched first, then built in In progress, goes to In progress with its builder", () => {
    const runs = [
      run("a-fe", "Frontend Agent", T + 60 * MIN, T + 90 * MIN),
      run("a-rd", "R&D Agent", T + MIN, T + 20 * MIN),
    ];
    const activity = [move(T, "To do", "Research"), move(T + 20 * MIN, "Research", "To do"), move(T + 60 * MIN, "To do", "In progress"),
      move(T + 90 * MIN, "In progress", "Review")];
    expect(sendBackTo(runs, activity, "Review", team())).toMatchObject({ column: { name: "In progress" }, agentName: "Frontend Agent", agentId: "a-fe" });
  });

  it("the runs' order as given doesn't matter: the newest by its start counts", () => {
    const { runs, activity } = backendCard();
    expect(sendBackTo([...runs].reverse(), activity, "Review", team())).toMatchObject({ agentId: "a-be" });
  });

  it("QA's, the Chief's, a Coordinator's and DevOps' runs don't build: they are passed over, also when they ran in a work column", () => {
    const { runs, activity } = backendCard();
    // HT-111's case: the HT Coordinator ran on it (trigger assigned) once it landed in Research
    const later = [
      run("a-coord", "HT Coordinator", T + 61 * MIN, T + 62 * MIN, { roleKey: "coordinator" }),
      run("a-lead", "The Chief", T + 63 * MIN, T + 64 * MIN),
      run("a-ops", "DevOps Agent", T + 65 * MIN, T + 66 * MIN),
    ];
    const act = [...activity, move(T + 60 * MIN, "Review", "Research"), move(T + 67 * MIN, "Research", "Review")];
    expect(sendBackTo([...later, ...runs], act, "Review", team())).toMatchObject({ column: { name: "In progress" }, agentId: "a-be" });
  });

  it("a run's own role (roleKey) wins over the member's", () => {
    const runs = [run("a-be", "Backend Agent", T + MIN, T + 30 * MIN, { roleKey: "qa" })];
    expect(sendBackTo(runs, backendCard().activity, "Review", team())).toBeNull();
  });

  it("a run while the card wasn't in a work column (in Review, in Testing) isn't a building run", () => {
    const runs = [run("a-be", "Backend Agent", T + 55 * MIN, T + 56 * MIN), ...backendCard().runs];
    // the newest run of Backend Agent happened in Review: the one before, in In progress, counts
    expect(sendBackTo(runs, backendCard().activity, "Review", team())).toMatchObject({ column: { name: "In progress" }, agentId: "a-be" });
    const onlyInReview = [run("a-be", "Backend Agent", T + 55 * MIN, T + 56 * MIN)];
    expect(sendBackTo(onlyInReview, backendCard().activity, "Review", team())).toBeNull();
  });

  it("a card made in its work column, without a move before its run, counts that column", () => {
    const runs = [run("a-be", "Backend Agent", T + MIN, T + 30 * MIN)];
    expect(sendBackTo(runs, [move(T + 30 * MIN, "In progress", "Review")], "Review", team())).toMatchObject({ column: { name: "In progress" } });
  });

  it("a run that runs still (no end) counts the columns it was in up to now", () => {
    const runs = [run("a-be", "Backend Agent", T + MIN, null)];
    expect(sendBackTo(runs, [move(T, "To do", "In progress")], "In progress", team())).toMatchObject({ column: { name: "In progress" }, agentId: "a-be" });
  });

  it("the builder paused: the same column, and no one assigned", () => {
    const { runs, activity } = backendCard();
    const paused = team({ members: members().map((m) => (m.actorId === "a-be" ? { ...m, status: "paused" } : m)) });
    expect(sendBackTo(runs, activity, "Review", paused)).toEqual({ column: expect.objectContaining({ name: "In progress" }), agentName: "Backend Agent", agentId: null, off: "paused" });
  });

  it("the builder gone from the team: the same column, and no one assigned", () => {
    const { runs, activity } = backendCard();
    const gone = team({ members: members().filter((m) => m.actorId !== "a-be") });
    expect(sendBackTo(runs, activity, "Review", gone)).toEqual({ column: expect.objectContaining({ name: "In progress" }), agentName: "Backend Agent", agentId: null, off: "gone" });
  });

  it("no building run at all: null, so Send back doesn't guess (no runs, or QA's only)", () => {
    expect(sendBackTo([], [], "Review", team())).toBeNull();
    expect(sendBackTo([run("a-qa", "QA Agent", T, T + MIN)], [move(T - MIN, "In progress", "Testing")], "Review", team())).toBeNull();
  });

  it("a work column renamed since: the work column its agent is on now", () => {
    const runs = [run("a-be", "Backend Agent", T + MIN, T + 30 * MIN)];
    const activity = [move(T + MIN, "To do", "Doing"), move(T + 30 * MIN, "Doing", "Review")];
    expect(sendBackTo(runs, activity, "Review", team())).toMatchObject({ column: { name: "In progress" }, agentId: "a-be" });
  });
});

describe("the title and the placeholder name the column and the agent", () => {
  const to = () => sendBackTo(backendCard().runs, backendCard().activity, "Review", team())!;
  const paused = () => ({ ...to(), agentId: null, off: "paused" as const });
  const gone = () => ({ ...to(), agentId: null, off: "gone" as const });

  it("to its builder", () => {
    expect(sendBackTitle(to())).toBe("Back to In progress, to Backend Agent, with your comment");
    expect(sendBackPlaceholder(to())).toBe("What should change? The card goes back to In progress, to Backend Agent, with your comment.");
  });

  it("its builder paused or gone: the column, and that no one is assigned", () => {
    expect(sendBackTitle(paused())).toBe("Back to In progress with your comment. Backend Agent is paused, so no one is assigned.");
    expect(sendBackPlaceholder(paused())).toBe("What should change? The card goes back to In progress with your comment. Backend Agent is paused, so no one is assigned.");
    expect(sendBackTitle(gone())).toBe("Back to In progress with your comment. Backend Agent is no longer on the team, so no one is assigned.");
  });

  it("not read yet, and no building run", () => {
    expect(sendBackTitle(undefined)).toBe("Back to its builder with your comment");
    expect(sendBackPlaceholder(undefined)).toBe("What should change? The card goes back to its builder with your comment.");
    expect(sendBackTitle(null)).toBe(NO_BUILDER_RUN);
    expect(NO_BUILDER_RUN).toBe("This card has no builder's run yet; move it with Move to.");
  });
});

describe("sendBack: the comment first, then the agent, then the move to the bottom of the column", () => {
  it("a backend card: reads, posts, assigns Backend Agent, moves to the bottom of In progress; never Research", async () => {
    Object.assign(api, backendCard());
    const posted = vi.fn(() => { api.calls.push(["posted"]); });
    const to = await sendBack("t1", "Fix the merge conflict.", posted);
    expect(to).toMatchObject({ column: { id: "s-prog" }, agentId: "a-be" });
    expect(api.calls).toEqual([
      ["getTask", "t1"], ["listRuns", "t1"], ["taskActivity", "t1"], ["getProject", "p1"], ["getTeam", "team1"],
      ["addComment", "t1", "Fix the merge conflict."],
      ["posted"],
      ["updateTask", "t1", { assigneeId: "a-be" }],
      ["listTasks", { projectId: "p1" }],
      ["moveTask", "t1", "s-prog", keyBetween("a7", null)],
    ]);
    expect(String(api.calls.at(-1)![3]) > "a7", "below the column's last card").toBe(true);
    expect(api.calls.some((c) => c[0] === "moveTask" && c[2] === "s-research")).toBe(false);
  });

  it("the builder is the assignee already: no updateTask", async () => {
    Object.assign(api, backendCard());
    api.task = { ...api.task, assigneeId: "a-be" };
    await sendBack("t1", "Again.");
    expect(api.calls.map((c) => c[0])).toEqual(["getTask", "listRuns", "taskActivity", "getProject", "getTeam", "addComment", "listTasks", "moveTask"]);
  });

  it("a research card: to Research with the R&D Agent", async () => {
    api.runs = [run("a-rd", "R&D Agent", T + MIN, T + 20 * MIN)];
    api.activity = [move(T, "To do", "Research"), move(T + 20 * MIN, "Research", "Review")];
    await sendBack("t1", "Look at two more sources.");
    expect(api.calls.find((c) => c[0] === "updateTask")).toEqual(["updateTask", "t1", { assigneeId: "a-rd" }]);
    expect(api.calls.at(-1)).toEqual(["moveTask", "t1", "s-research", keyBetween("a9", null)]);
  });

  it("the builder paused: the comment, then the same column, and no one assigned (the assignee stays as it is)", async () => {
    Object.assign(api, backendCard());
    api.team = team({ members: members().map((m) => (m.actorId === "a-be" ? { ...m, status: "paused" } : m)) });
    await sendBack("t1", "Fix it.");
    expect(api.calls.map((c) => c[0])).toEqual(["getTask", "listRuns", "taskActivity", "getProject", "getTeam", "addComment", "listTasks", "moveTask"]);
    expect(api.calls.at(-1)!.slice(0, 3)).toEqual(["moveTask", "t1", "s-prog"]);
  });

  it("no building run: nothing posted or moved, and it says so", async () => {
    api.runs = [run("a-qa", "QA Agent", T, T + MIN)];
    api.activity = [move(T - MIN, "In progress", "Testing"), move(T + MIN, "Testing", "Review")];
    const posted = vi.fn();
    await expect(sendBack("t1", "Fix it.", posted)).rejects.toThrow(NO_BUILDER_RUN);
    expect(posted).not.toHaveBeenCalled();
    expect(api.calls.map((c) => c[0])).toEqual(["getTask", "listRuns", "taskActivity", "getProject", "getTeam"]);
  });

  it("loadSendBack reads where it goes, writing nothing", async () => {
    Object.assign(api, backendCard());
    expect(await loadSendBack("t1")).toMatchObject({ column: { name: "In progress" }, agentName: "Backend Agent" });
    expect(api.calls.map((c) => c[0])).toEqual(["getTask", "listRuns", "taskActivity", "getProject", "getTeam"]);
  });
});
