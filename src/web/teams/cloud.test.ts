// HT-138 QA: the cloud adapter behind `invoke` on app.hersir.dev (teams/cloud.ts, cloudRows.ts), against a fake Hersir
// Cloud in `fetch`: while a workspace's board shows, the board's and card's reads are answered from the workspace's rows
// (`GET …/projects`, `…/projects/{id}/rows`, `…/members`) and their writes are refused with the read-only sentence; the
// feed (`GET …/changes?after=<seq>&limit=500`) keeps them current on `ws.changed`, every 30 seconds while Reverb can't be
// reached and once at each reconnect; `410 too_old` loads the rows again. The end-to-end check is
// e2e/web/teams-board.spec.ts.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const emitted: { event: string; payload: unknown }[] = [];
vi.mock("@tauri-apps/api/event", () => ({ emit: (event: string, payload: unknown) => { emitted.push({ event, payload }); return Promise.resolve(); } }));
vi.mock("../../lib/share", () => ({ forgetKept: () => {} }));

const cloud = await import("./cloud");
const { READ_ONLY, cloudAnswer, cloudChanged, cloudOwns, cloudReconnected, cloudSync, setCloudScope, sharedProjects, startCloud, stopCloud } = cloud;
type Task = import("../../types").Task;
type Team = import("../../types").Team;
type LiveRun = import("../../types").LiveRun;

const WS = "ws-1";
const P = "p-1";
const TEAM = "team-1";

/** The fake Hersir Cloud: the workspace's rows, its feed, and every call it got. */
type Fake = { seq: number; feed: { seq: number; id: string; member_id: string; agent: string | null; tbl: string; row_id: string; op: string; cols: Record<string, unknown> | null }[];
  tooOld: boolean; rows: Record<string, unknown[]>; calls: string[] };
let f: Fake;

function rows(): Record<string, unknown[]> {
  return {
    projects: [{ id: P, name: "Kade", key: "KADE", color: "#3b82f6", status: "active", team_id: TEAM }],
    workflow_states: [
      { id: "s-todo", team_id: TEAM, name: "To do", category: "ready", sort_key: "a0" },
      { id: "s-doing", team_id: TEAM, name: "In progress", category: "in_progress", sort_key: "a1" },
      { id: "s-done", team_id: TEAM, name: "Done", category: "done", sort_key: "a2" },
    ],
    tasks: [
      { id: "t-1", project_id: P, identifier: "KADE-1", title: "Sign-in page", state_id: "s-todo", sort_key: "a0", priority: 2, assignee_actor_id: "m-ben" },
      { id: "t-2", project_id: P, identifier: "KADE-2", title: "Board on the web", state_id: "s-doing", sort_key: "a1", priority: 2 },
    ],
    comments: [{ id: "c-1", task_id: "t-1", author_actor_id: "m-ben", body_md: "Form first.", created_at: 1_700_000_000_000 }],
    run_summaries: [{ run_id: "r-1", task_id: "t-2", agent_name: "Frontend", member_id: "m-ben", status: "running", started_at: 1_700_000_000_000 }],
  };
}

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

function serve(url: string): Response {
  const u = new URL(url);
  const path = u.pathname.replace(/^\/api\/v1/, "");
  f.calls.push(path + u.search);
  if (path === `/workspaces/${WS}/projects`) return json(200, [{ project_id: P, key: "KADE", shared_by: "m-ben" }]);
  if (path === `/workspaces/${WS}/members`) return json(200, [{ member_id: "m-ben", name: "Ben", email: "ben@example.com", role: "member" }]);
  if (path === `/workspaces/${WS}/projects/${P}/rows`) return json(200, { seq: f.seq, rows: f.rows });
  if (path === `/workspaces/${WS}/changes`) {
    if (f.tooOld) { f.tooOld = false; return json(410, { error: "too_old", message: "Too old." }); }
    const after = Number(u.searchParams.get("after"));
    const changes = f.feed.filter((c) => c.seq > after);
    return json(200, { changes, last_seq: f.seq });
  }
  return json(404, { error: "not_found", message: "No." });
}

/** The sharing computer changes a row: in the rows Hersir Cloud keeps and in its feed. */
function change(tbl: string, rowId: string, cols: Record<string, unknown>, op = "update") {
  f.seq++;
  f.feed.push({ seq: f.seq, id: `ch-${f.seq}`, member_id: "m-ben", agent: null, tbl, row_id: rowId, op, cols });
  const list = f.rows[tbl] as Record<string, unknown>[];
  const row = list.find((r) => r.id === rowId);
  if (row) Object.assign(row, cols); else list.push({ id: rowId, ...cols });
}

const device = { deviceId: "d-1", token: "tok", server: "https://cloud.test", box: {} as never, hosts: [] };
let up = true;
const relay = vi.fn();
const feedCalls = () => f.calls.filter((c) => c.startsWith(`/workspaces/${WS}/changes`));
const rowCalls = () => f.calls.filter((c) => c === `/workspaces/${WS}/projects/${P}/rows`);

const read = <T>(cmd: string, args: Record<string, unknown> = {}) => cloudAnswer(cmd, args) as Promise<T>;
const titles = async () => (await read<Task[]>("list_tasks", { filter: { projectId: P } })).map((t) => `${t.identifier} ${t.title} (${t.stateName})`);

beforeEach(() => {
  f = { seq: 3, feed: [], tooOld: false, rows: rows(), calls: [] };
  up = true;
  relay.mockClear();
  emitted.length = 0;
  vi.stubGlobal("fetch", (url: string) => Promise.resolve(serve(url)));
});

afterEach(() => {
  stopCloud();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("answers and refusals", () => {
  it("answers nothing while no workspace's board shows: the computer answers", () => {
    startCloud({ device, relayUp: () => up, relay });
    expect(cloudOwns("list_tasks")).toBe(false);
    expect(cloudAnswer("list_tasks", {})).toBeUndefined();
  });

  it("answers the board's and the card's reads from the workspace's rows, with members as people and a teammate's agent at work", async () => {
    startCloud({ device, relayUp: () => up, relay });
    setCloudScope(WS);
    expect(cloudOwns("list_tasks")).toBe(true);
    expect(await titles()).toEqual(["KADE-1 Sign-in page (To do)", "KADE-2 Board on the web (In progress)"]);
    const team = await read<Team>("get_team", { id: TEAM });
    expect(team.states.map((s) => s.name)).toEqual(["To do", "In progress", "Done"]);
    expect(team.members.map((m) => m.name)).toEqual(["Ben", "Frontend for Ben"]);
    const card = await read<Task>("get_task", { id: "t-1" });
    expect(card.assigneeName).toBe("Ben");
    expect(await read<string>("item_id", { kind: "task", key: "KADE-2" })).toBe("t-2");
    expect((await read<{ bodyMd: string; authorName: string }[]>("list_comments", { taskId: "t-1" })).map((c) => `${c.authorName}: ${c.bodyMd}`)).toEqual(["Ben: Form first."]);
    expect(await read<LiveRun[]>("live_runs")).toEqual([{ runId: "r-1", taskId: "t-2", agentId: "agent:Frontend:m-ben" }]);
    expect(sharedProjects(WS).list?.map((p) => `${p.key} ${p.name}`)).toEqual(["KADE Kade"]);
    // nothing went to a computer, and only Hersir Cloud's reads were made
    expect(f.calls.every((c) => c.startsWith(`/workspaces/${WS}/`))).toBe(true);
  });

  it("refuses every write of the board and the card page with the read-only sentence, and sends nothing", async () => {
    startCloud({ device, relayUp: () => up, relay });
    setCloudScope(WS);
    await titles();
    const before = f.calls.length;
    for (const cmd of cloud.WRITES) {
      expect(cloudOwns(cmd), cmd).toBe(true);
      await expect(cloudAnswer(cmd, { id: "t-1" }), cmd).rejects.toThrow(READ_ONLY);
    }
    for (const cmd of ["update_task", "move_task", "add_comment", "start_run", "archive_task", "take_card"]) expect(cloud.WRITES.has(cmd), cmd).toBe(true);
    expect(f.calls.slice(before).filter((c) => !c.startsWith(`/workspaces/${WS}/changes`))).toEqual([]);
    expect(READ_ONLY).toBe("Read-only for now. Cards change on the computers that share them.");
  });
});

describe("kept current from the feed", () => {
  it("ws.changed with a newer seq reads the feed after the copy's place and tells the board; an older seq asks nothing", async () => {
    startCloud({ device, relayUp: () => up, relay });
    setCloudScope(WS);
    await titles();
    const asked = feedCalls().length;
    cloudChanged(WS, { seq: 3 });
    await cloudSync(WS).catch(() => {});
    const afterOld = feedCalls().length;
    expect(afterOld).toBe(asked + 1); // only cloudSync's own
    change("tasks", "t-1", { title: "Sign-in page, with Google", state_id: "s-doing" });
    emitted.length = 0;
    cloudChanged(WS, { seq: 4 });
    await vi.waitFor(async () => expect(await titles()).toContain("KADE-1 Sign-in page, with Google (In progress)"));
    expect(feedCalls().at(-1)).toBe(`/workspaces/${WS}/changes?after=3&limit=500`);
    expect(emitted).toContainEqual({ event: "rows-changed", payload: { table: "tasks" } });
    // the card's activity has the move, by Ben
    const activity = await read<{ actorName: string; diff: Record<string, unknown> }[]>("task_activity", { taskId: "t-1" });
    expect(activity.some((a) => a.actorName === "Ben" && JSON.stringify(a.diff.column) === JSON.stringify(["To do", "In progress"]))).toBe(true);
  });

  it("a run that ended tells the board's runs (runs-changed) and leaves the live runs", async () => {
    startCloud({ device, relayUp: () => up, relay });
    setCloudScope(WS);
    await titles();
    change("run_summaries", "r-1", { status: "done", outcome: "ready_for_testing", ended_at: 1_700_000_100_000 });
    emitted.length = 0;
    await cloudSync(WS);
    expect(emitted.map((e) => e.event)).toContain("runs-changed");
    expect(await read<LiveRun[]>("live_runs")).toEqual([]);
  });

  it("410 too_old loads the rows again, with what changed meanwhile", async () => {
    startCloud({ device, relayUp: () => up, relay });
    setCloudScope(WS);
    await titles();
    expect(rowCalls()).toHaveLength(1);
    change("tasks", "t-2", { title: "Board on the web, live" });
    f.feed = []; // Hersir Cloud forgot the feed up to here
    f.tooOld = true;
    await cloudSync(WS);
    expect(rowCalls()).toHaveLength(2);
    expect(await titles()).toContain("KADE-2 Board on the web, live (In progress)");
  });

  it("while Reverb can't be reached, every 30 seconds the feed is asked and Reverb tried again; while it is up, the 30 seconds ask nothing", async () => {
    vi.useFakeTimers();
    startCloud({ device, relayUp: () => up, relay });
    setCloudScope(WS);
    await vi.waitFor(() => expect(sharedProjects(WS).list).not.toBeNull());
    const asked = feedCalls().length;
    // Reverb up: nothing at 30 s
    await vi.advanceTimersByTimeAsync(30_000);
    expect(feedCalls().length).toBe(asked);
    expect(relay).not.toHaveBeenCalled();
    // Reverb gone: a change shows at the next 30 s, not before
    up = false;
    change("tasks", "t-1", { title: "Sign-in page, polled" });
    await vi.advanceTimersByTimeAsync(29_000);
    expect(feedCalls().length).toBe(asked);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(relay).toHaveBeenCalledTimes(1);
    expect(feedCalls().length).toBe(asked + 1);
    vi.useRealTimers();
    expect(await titles()).toContain("KADE-1 Sign-in page, polled (To do)");
  });

  it("at a reconnect each workspace's copy asks the feed once", async () => {
    startCloud({ device, relayUp: () => up, relay });
    setCloudScope(WS);
    await titles();
    const asked = feedCalls().length;
    change("tasks", "t-2", { state_id: "s-done" });
    cloudReconnected();
    await vi.waitFor(async () => expect(await titles()).toContain("KADE-2 Board on the web (Done)"));
    expect(feedCalls().length).toBe(asked + 1);
  });
});
