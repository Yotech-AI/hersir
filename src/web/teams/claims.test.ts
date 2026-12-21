// HT-171 QA: "Taken by" on app.hersir.dev's board and card (TW42, TW44), from Hersir Cloud's `GET /workspaces/{ws}/claims`
// (HT-170), against a fake Hersir Cloud in `fetch`, as src/web/teams/cloud.test.ts does:
// - the claims are read with the rows; `cloudClaim` says whose a card is (the member's name from the workspace's members,
//   their computer; `isYours` for your own member), and none for a card nobody holds or a claim that ran out; the board's
//   tag is "Taken by Ben on MacBook" (takenTag), the card's property "Ben Smit on MacBook" (takenValue);
// - Reverb's `claim.changed` reads them again and tells the screens (`claims-changed`) only when they changed; a reconnect
//   and the 30 seconds while Reverb is down read them again too;
// - a Hersir Cloud without the call leaves the board as it is, with no claims;
// - `cloudRunSummaries` gives a card's run summaries newest first, as the desktop's `cardRunSummaries` (a teammate's run).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const emitted: { event: string; payload: unknown }[] = [];
vi.mock("@tauri-apps/api/event", () => ({ emit: (event: string, payload: unknown) => { emitted.push({ event, payload }); return Promise.resolve(); } }));
vi.mock("../../lib/share", () => ({ forgetKept: () => {} }));

const cloud = await import("./cloud");
const { cloudClaim, cloudClaims, cloudClaimChanged, cloudReconnected, cloudRunSummaries, setCloudRole, setCloudScope, sharedProjects, startCloud, stopCloud,
  subscribeCloud } = cloud;
const { takenTag, takenValue } = await import("../../lib/teams");

const WS = "ws-1";
const P = "p-1";
const TEAM = "team-1";
const HOUR = 3_600_000;

type Claim = { task_id: string; member_id: string; device_name: string; expires_at: unknown };
let claims: Claim[] | null;
let calls: string[];

const rows = () => ({
  projects: [{ id: P, name: "Kade", key: "KADE", color: "#3b82f6", status: "active", team_id: TEAM }],
  workflow_states: [{ id: "s-todo", team_id: TEAM, name: "To do", category: "ready", sort_key: "a0" }],
  tasks: [
    { id: "t-1", project_id: P, identifier: "KADE-1", title: "Sign-in page", state_id: "s-todo", sort_key: "a0", priority: 2 },
    { id: "t-2", project_id: P, identifier: "KADE-2", title: "Board", state_id: "s-todo", sort_key: "a1", priority: 2 },
    { id: "t-3", project_id: P, identifier: "KADE-3", title: "Mine", state_id: "s-todo", sort_key: "a2", priority: 2 },
  ],
  run_summaries: [
    { run_id: "r-old", task_id: "t-1", agent_name: "QA Agent", member_id: "m-ana", computer_name: "PC", cli: "claude_code", model: "claude-opus-5-5",
      status: "done", outcome: "qa_failed", started_at: 1_700_000_000, ended_at: 1_700_000_600 },
    { run_id: "r-new", task_id: "t-1", agent_name: "Frontend Agent", member_id: "m-ben", computer_name: "MacBook", cli: "claude_code",
      model: "claude-opus-5-5", status: "running", started_at: 1_700_001_000 },
    { run_id: "r-x", task_id: "t-2", agent_name: "Backend Agent", member_id: "m-ben", computer_name: "MacBook", status: "done", started_at: 1_700_000_000 },
  ],
});

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
function serve(url: string): Response {
  const u = new URL(url);
  const path = u.pathname.replace(/^\/api\/v1/, "");
  calls.push(path);
  if (path === `/workspaces/${WS}/projects`) return json(200, [{ project_id: P, key: "KADE", shared_by: "m-ben" }]);
  if (path === `/workspaces/${WS}/members`) return json(200, [
    { member_id: "m-ben", name: "Ben Smit", email: "ben@example.com", role: "member" },
    { member_id: "m-ana", name: "Ana Ruiz", email: "ana@example.com", role: "owner" },
    { member_id: "m-you", name: "Jeffrey", email: "you@example.com", role: "member" },
  ]);
  if (path === `/workspaces/${WS}/projects/${P}/rows`) return json(200, { seq: 3, rows: rows() });
  if (path === `/workspaces/${WS}/changes`) return json(200, { changes: [], last_seq: 3 });
  if (path === `/workspaces/${WS}/claims` && claims) return json(200, claims);
  return json(404, { error: "not_found", message: "No." });
}

const device = { deviceId: "d-1", token: "tok", server: "https://cloud.test", box: {} as never, hosts: [] };
let up = true;
const claimCalls = () => calls.filter((c) => c === `/workspaces/${WS}/claims`).length;
const inAnHour = () => Date.now() + HOUR;

async function open() {
  startCloud({ device, relayUp: () => up, relay: () => {} });
  setCloudRole(WS, "member", "m-you");
  setCloudScope(WS);
  await vi.waitFor(() => expect(sharedProjects(WS).list).not.toBeNull());
  await vi.waitFor(() => expect(claimCalls()).toBeGreaterThan(0));
}

beforeEach(() => {
  claims = [
    { task_id: "t-1", member_id: "m-ben", device_name: "MacBook", expires_at: inAnHour() },
    { task_id: "t-3", member_id: "m-you", device_name: "PC", expires_at: inAnHour() },
  ];
  calls = [];
  up = true;
  emitted.length = 0;
  vi.stubGlobal("fetch", (url: string) => Promise.resolve(serve(url)));
});

afterEach(() => {
  stopCloud();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("Taken by on app.hersir.dev (GET …/claims)", () => {
  it("reads the claims with the rows: whose each held card is, with the member's name and computer, yours marked", async () => {
    await open();
    const ben = cloudClaim(WS, "t-1")!;
    expect(ben).toMatchObject({ taskId: "t-1", memberId: "m-ben", memberName: "Ben Smit", deviceName: "MacBook", isYours: false });
    expect(takenTag(ben)).toBe("Taken by Ben on MacBook");
    expect(takenValue(ben)).toBe("Ben Smit on MacBook");
    const mine = cloudClaim(WS, "t-3")!;
    expect(mine.isYours).toBe(true);
    expect(takenTag(mine)).toBe("Taken by you on PC");
    expect(cloudClaim(WS, "t-2")).toBeNull();
    expect([...cloudClaims(WS).keys()].sort()).toEqual(["t-1", "t-3"]);
  });

  it("a claim that ran out is nobody's; seconds from Hersir Cloud count as seconds", async () => {
    claims = [
      { task_id: "t-1", member_id: "m-ben", device_name: "MacBook", expires_at: Date.now() - 1_000 },
      { task_id: "t-2", member_id: "m-ana", device_name: "PC", expires_at: Math.floor(inAnHour() / 1000) },
      { task_id: "t-3", member_id: "m-ana", device_name: "PC", expires_at: new Date(inAnHour()).toISOString() },
    ];
    await open();
    expect(cloudClaim(WS, "t-1")).toBeNull();
    expect(cloudClaim(WS, "t-2")?.memberName).toBe("Ana Ruiz");
    expect(cloudClaim(WS, "t-3")?.deviceName).toBe("PC");
    expect([...cloudClaims(WS).keys()].sort()).toEqual(["t-2", "t-3"]);
  });

  it("claim.changed reads them again and tells the screens; the same claims again tell nothing", async () => {
    await open();
    let told = 0;
    const off = subscribeCloud(() => { told++; });
    const before = claimCalls();
    emitted.length = 0;
    claims = [{ task_id: "t-2", member_id: "m-ana", device_name: "PC", expires_at: inAnHour() }];
    cloudClaimChanged(WS);
    await vi.waitFor(() => expect(cloudClaim(WS, "t-2")?.memberName).toBe("Ana Ruiz"));
    expect(cloudClaim(WS, "t-1")).toBeNull();
    expect(claimCalls()).toBe(before + 1);
    expect(emitted).toContainEqual({ event: "claims-changed", payload: null });
    expect(told).toBeGreaterThan(0);
    // nothing changed: asked, but nobody is told
    told = 0;
    emitted.length = 0;
    cloudClaimChanged(WS);
    await vi.waitFor(() => expect(claimCalls()).toBe(before + 2));
    await Promise.resolve();
    expect(emitted.filter((e) => e.event === "claims-changed")).toEqual([]);
    expect(told).toBe(0);
    off();
    // another workspace's ring asks nothing of this one
    cloudClaimChanged("ws-other");
    await Promise.resolve();
    expect(claimCalls()).toBe(before + 2);
  });

  it("a reconnect reads them again", async () => {
    await open();
    const before = claimCalls();
    claims = [];
    cloudReconnected();
    await vi.waitFor(() => expect(cloudClaims(WS).size).toBe(0));
    expect(claimCalls()).toBe(before + 1);
  });

  it("while Reverb can't be reached, the 30 seconds read them again; while it is up, they don't", async () => {
    vi.useFakeTimers();
    await open();
    const before = claimCalls();
    claims = [{ task_id: "t-2", member_id: "m-ana", device_name: "PC", expires_at: inAnHour() }];
    await vi.advanceTimersByTimeAsync(cloud.POLL_EVERY);
    expect(claimCalls()).toBe(before);
    up = false;
    await vi.advanceTimersByTimeAsync(cloud.POLL_EVERY);
    await vi.waitFor(() => expect(cloudClaim(WS, "t-2")?.memberName).toBe("Ana Ruiz"));
    expect(claimCalls()).toBe(before + 1);
    expect(cloudClaim(WS, "t-1")).toBeNull();
  });

  it("a Hersir Cloud without the call: the board shows as it is, with no claims", async () => {
    claims = null;
    await open();
    expect(sharedProjects(WS).list?.map((p) => p.key)).toEqual(["KADE"]);
    expect(cloudClaims(WS).size).toBe(0);
    expect(cloudClaim(WS, "t-1")).toBeNull();
  });
});

describe("a teammate's run on app.hersir.dev (cloudRunSummaries)", () => {
  it("a card's run summaries, newest first, as the desktop's RunSummary; none for a card without runs", async () => {
    await open();
    const runs = cloudRunSummaries(WS, "t-1");
    expect(runs.map((r) => r.runId)).toEqual(["r-new", "r-old"]);
    expect(runs[0]).toEqual({ runId: "r-new", taskId: "t-1", agentName: "Frontend Agent", agentRole: null, memberId: "m-ben", computerName: "MacBook",
      cli: "claude_code", model: "claude-opus-5-5", startedAt: 1_700_001_000_000, endedAt: null, status: "running", outcome: null, summary: null, branch: null });
    expect(runs[1]!.endedAt).toBe(1_700_000_600_000);
    expect(cloudRunSummaries(WS, "t-3")).toEqual([]);
    expect(cloudRunSummaries("ws-unknown", "t-1")).toEqual([]);
  });
});
