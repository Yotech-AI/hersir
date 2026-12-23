// HT-142 QA: the writable web board's writes (src/web/teams/cloud.ts), against a fake Hersir Cloud in `fetch`, as
// cloud.test.ts (HT-138) reads it. For a member and up (HC-d) each write is one change of `POST /workspaces/{ws}/changes`
// `{ device_id, sharing_version, changes: [{ id, tbl, row_id, op, cols, base_version }] }`: the card's title, description,
// acceptance criteria, priority and assignee (Assign to me too), a move, a comment and Add a card; a description's or
// acceptance criteria's `base_version` is the card's version on Hersir Cloud (HT-186); then the feed is read, so the change shows here as
// on every computer. A refusal rejects with Hersir Cloud's sentence, as it is. A viewer, or a tab that doesn't know its
// role, writes nothing: every write rejects with READ_ONLY and nothing is sent. What only a computer has (labels, runs,
// files, archive) stays READ_ONLY for a member too. Every column sent is on the sharing schema's list.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import schema from "../../../crates/gizai-core/sharing-schema.json";

vi.mock("@tauri-apps/api/event", () => ({ emit: () => Promise.resolve() }));
vi.mock("../../lib/share", () => ({ forgetKept: () => {} }));

const cloud = await import("./cloud");
const { READ_ONLY, addCard, cloudAnswer, cloudWrites, setCloudRole, setCloudScope, startCloud, stopCloud, workspaceMembers } = cloud;
type Task = import("../../types").Task;

const WS = "ws-1";
const P = "p-1";
const TEAM = "team-1";

type Change = { id: string; tbl: string; row_id: string; op: string; cols: Record<string, unknown> | null; base_version: number | null };
type Post = { device_id: string; sharing_version: number; changes: Change[] };
type FeedRow = { seq: number; id: string; member_id: string; agent: string | null; tbl: string; row_id: string; op: string; cols: Record<string, unknown> | null };
type Fake = { seq: number; feed: FeedRow[]; rows: Record<string, Record<string, unknown>[]>; posts: Post[]; calls: string[];
  /** The next POST's changes are refused with this error and sentence. */
  refuse: { error: string; message: string } | null; next: number };
let f: Fake;

function rows(): Record<string, Record<string, unknown>[]> {
  return {
    projects: [{ id: P, name: "Kade", key: "KADE", color: "#3b82f6", status: "active", team_id: TEAM }],
    workflow_states: [
      { id: "s-todo", team_id: TEAM, name: "To do", category: "ready", sort_key: "a0" },
      { id: "s-doing", team_id: TEAM, name: "In progress", category: "in_progress", sort_key: "a1" },
      { id: "s-done", team_id: TEAM, name: "Done", category: "done", sort_key: "a2" },
    ],
    tasks: [
      { id: "t-1", project_id: P, identifier: "KADE-1", title: "Sign-in page", description_md: "Old text", state_id: "s-todo", sort_key: "a0", priority: 2,
        assignee_actor_id: "m-ben", version: 7 },
      { id: "t-2", project_id: P, identifier: "KADE-2", title: "Board on the web", state_id: "s-todo", sort_key: "a1", priority: 2, version: 1 },
    ],
    comments: [],
  };
}

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

/** Hersir Cloud takes a change: in its rows and its feed, a new card with its number. */
function take(c: Change) {
  f.seq++;
  const cols = { ...(c.cols ?? {}) };
  if (c.op === "insert" && c.tbl === "tasks") cols.identifier = `KADE-${f.next++}`;
  f.feed.push({ seq: f.seq, id: c.id, member_id: "m-you", agent: null, tbl: c.tbl, row_id: c.row_id, op: c.op, cols });
  const list = (f.rows[c.tbl] ??= []);
  const row = list.find((r) => r.id === c.row_id);
  // each row counts its own versions (HT-186); the feed doesn't say them
  const version = (Number(row?.version) || 0) + 1;
  if (row) Object.assign(row, cols, { version }); else list.push({ id: c.row_id, ...cols, version });
  return { id: c.id, seq: f.seq, version, ...(cols.identifier ? { identifier: cols.identifier } : {}) };
}

function serve(url: string, init?: RequestInit): Response {
  const u = new URL(url);
  const path = u.pathname.replace(/^\/api\/v1/, "");
  const method = init?.method ?? "GET";
  f.calls.push(`${method} ${path}${u.search}`);
  if (method === "GET" && path === `/workspaces/${WS}/projects`) return json(200, [{ project_id: P, key: "KADE", shared_by: "m-ben" }]);
  if (method === "GET" && path === `/workspaces/${WS}/members`) return json(200, [
    { member_id: "m-ben", name: "Ben Smit", email: "ben@example.com", role: "owner" },
    { member_id: "m-you", name: "Jeffrey", email: "j@example.com", role: "member" },
    { member_id: "m-cas", name: "Cas", email: "cas@example.com", role: "viewer" },
  ]);
  if (method === "GET" && path === `/workspaces/${WS}/projects/${P}/rows`) return json(200, { seq: f.seq, rows: f.rows });
  if (method === "GET" && path === `/workspaces/${WS}/changes`) {
    const after = Number(u.searchParams.get("after"));
    return json(200, { changes: f.feed.filter((c) => c.seq > after), last_seq: f.seq });
  }
  if (method === "POST" && path === `/workspaces/${WS}/changes`) {
    const body = JSON.parse(String(init?.body)) as Post;
    f.posts.push(body);
    if (f.refuse) {
      const r = f.refuse;
      f.refuse = null;
      return json(200, { accepted: [], refused: body.changes.map((c) => ({ id: c.id, ...r, row: null })) });
    }
    return json(200, { accepted: body.changes.map(take), refused: [] });
  }
  return json(404, { error: "not_found", message: "No." });
}

const device = { deviceId: "d-1", token: "tok", server: "https://cloud.test", box: {} as never, hosts: [] };
const read = <T>(cmd: string, args: Record<string, unknown> = {}) => cloudAnswer(cmd, args) as Promise<T>;
const card = async (id: string) => read<Task>("get_task", { id });
const posts = () => f.posts.flatMap((p) => p.changes);
const last = () => posts().at(-1)!;

async function asMember(role: "owner" | "admin" | "member" | "viewer" = "member") {
  startCloud({ device, relayUp: () => true, relay: () => {} });
  setCloudRole(WS, role, "m-you");
  setCloudScope(WS);
  await read("list_tasks", { filter: { projectId: P } });
}

beforeEach(() => {
  f = { seq: 3, feed: [], rows: rows(), posts: [], calls: [], refuse: null, next: 3 };
  vi.stubGlobal("fetch", (url: string, init?: RequestInit) => Promise.resolve(serve(url, init)));
});

afterEach(() => {
  stopCloud();
  vi.unstubAllGlobals();
});

describe("a member writes on the board and the card", () => {
  it("a title goes up as one change with the device and the sharing version, and shows from the feed", async () => {
    await asMember();
    expect(cloudWrites(WS)).toBe(true);
    await read("update_task", { id: "t-1", patch: { title: "Sign-in page, with Google" } });
    expect(f.posts).toHaveLength(1);
    const p = f.posts[0]!;
    expect(p.device_id).toBe("d-1");
    expect(p.sharing_version).toBe(schema.version);
    expect(p.changes).toHaveLength(1);
    expect(p.changes[0]).toMatchObject({ tbl: "tasks", row_id: "t-1", op: "update", cols: { title: "Sign-in page, with Google" }, base_version: null });
    expect(p.changes[0]!.id).toMatch(/\S{8,}/);
    // the feed was read after the send: the card shows the new title here
    expect(f.calls.at(-1)).toBe(`GET /workspaces/${WS}/changes?after=3&limit=500`);
    expect((await card("t-1")).title).toBe("Sign-in page, with Google");
  });

  it("a description and acceptance criteria carry the card's own version as base_version, one more with each change of it; priority doesn't", async () => {
    await asMember();
    await read("update_task", { id: "t-1", patch: { descriptionMd: "New text" } });
    expect(last()).toMatchObject({ cols: { description_md: "New text" }, base_version: 7 });
    await read("update_task", { id: "t-1", patch: { acceptanceMd: "- [ ] Works" } });
    expect(last()).toMatchObject({ cols: { acceptance_md: "- [ ] Works" }, base_version: 8 });
    await read("update_task", { id: "t-1", patch: { priority: 1 } });
    expect(last()).toMatchObject({ cols: { priority: 1 }, base_version: null });
    // someone else's change of this card counts, another card's doesn't
    take({ id: "x1", tbl: "tasks", row_id: "t-1", op: "update", cols: { title: "Renamed" }, base_version: null });
    take({ id: "x2", tbl: "tasks", row_id: "t-2", op: "update", cols: { title: "Another" }, base_version: null });
    cloud.cloudChanged(WS, { seq: f.seq });
    await vi.waitFor(async () => expect((await card("t-1")).title).toBe("Renamed"));
    await read("update_task", { id: "t-1", patch: { acceptanceMd: "- [x] Works" } });
    expect(last()).toMatchObject({ base_version: 11 });
    await read("update_task", { id: "t-1", patch: { acceptanceMd: "- [ ] Works" } });
    const t = await card("t-1");
    expect([t.descriptionMd, t.acceptanceMd, t.priority]).toEqual(["New text", "- [ ] Works", 1]);
  });

  it("the assignee: a member, Assign to me (your member id), and Unassigned as null", async () => {
    await asMember();
    await read("update_task", { id: "t-2", patch: { assigneeId: "m-ben" } });
    expect(last().cols).toEqual({ assignee_actor_id: "m-ben" });
    await read("update_task", { id: "t-2", patch: { assigneeId: "m-you" } });
    expect(last().cols).toEqual({ assignee_actor_id: "m-you" });
    expect((await card("t-2")).assigneeName).toBe("Jeffrey");
    await read("update_task", { id: "t-2", patch: { assigneeId: "" } });
    expect(last().cols).toEqual({ assignee_actor_id: null });
    expect((await card("t-2")).assigneeId ?? null).toBeNull();
  });

  it("a move sends the column, its category and the sort key, and the board shows it in its new column", async () => {
    await asMember();
    await read("move_task", { id: "t-1", stateId: "s-doing", sortKey: "a5" });
    expect(last()).toMatchObject({ tbl: "tasks", row_id: "t-1", op: "update", base_version: null,
      cols: { state_id: "s-doing", sort_key: "a5", state_category: "in_progress" } });
    expect((await card("t-1")).stateName).toBe("In progress");
  });

  it("a comment is an insert by your member, and shows under the card", async () => {
    await asMember();
    const id = await read<string>("add_comment", { taskId: "t-1", bodyMd: "Form first." });
    expect(last()).toMatchObject({ tbl: "comments", row_id: id, op: "insert", base_version: null,
      cols: { id, task_id: "t-1", author_actor_id: "m-you", body_md: "Form first.", deleted_at: null } });
    expect(typeof last().cols!.created_at).toBe("number");
    const list = await read<{ bodyMd: string; authorName: string }[]>("list_comments", { taskId: "t-1" });
    expect(list.map((c) => `${c.authorName}: ${c.bodyMd}`)).toEqual(["Jeffrey: Form first."]);
  });

  it("Add a card makes one at the bottom of its column, and Hersir Cloud numbers it", async () => {
    await asMember();
    await addCard(WS, P, "s-todo", "  Password reset  ");
    const c = last();
    expect(c).toMatchObject({ tbl: "tasks", op: "insert", base_version: null, cols: { id: c.row_id, project_id: P, title: "Password reset",
      description_md: "", acceptance_md: "", state_id: "s-todo", state_category: "ready", priority: 0, assignee_actor_id: null, deleted_at: null } });
    expect(String(c.cols!.sort_key) > "a1").toBe(true);
    const list = await read<Task[]>("list_tasks", { filter: { projectId: P } });
    expect(list.map((t) => `${t.identifier} ${t.title} (${t.stateName})`)).toContain("KADE-3 Password reset (To do)");
  });

  it("an owner and an admin write as a member does", async () => {
    for (const role of ["owner", "admin"] as const) {
      await asMember(role);
      expect(cloudWrites(WS), role).toBe(true);
      await read("update_task", { id: "t-1", patch: { title: `By an ${role}` } });
      expect(last().cols, role).toEqual({ title: `By an ${role}` });
      stopCloud();
    }
  });

  it("every column a write sends is on the sharing schema's list of its table", async () => {
    await asMember();
    await read("update_task", { id: "t-1", patch: { title: "T", descriptionMd: "D", acceptanceMd: "A", priority: 3, assigneeId: "m-ben", dueOn: "2026-12-31",
      hold: "", holdReason: "" } });
    await read("move_task", { id: "t-1", stateId: "s-doing", sortKey: "a7" });
    await read("add_comment", { taskId: "t-1", bodyMd: "C" });
    await addCard(WS, P, "s-todo", "New");
    const shared = schema.shared as Record<string, { key: string; fields: string[] }>;
    for (const c of posts()) {
      const t = shared[c.tbl];
      expect(t, c.tbl).toBeDefined();
      const allowed = new Set([...t!.key.split(","), ...t!.fields]);
      for (const k of Object.keys(c.cols ?? {})) expect(allowed.has(k), `${c.tbl}.${k}`).toBe(true);
    }
  });

  it("what isn't shared (Testing) sends nothing and is refused with READ_ONLY", async () => {
    await asMember();
    await expect(read("update_task", { id: "t-1", patch: { testing: false } })).rejects.toThrow(READ_ONLY);
    expect(f.posts).toEqual([]);
  });

  it("what only a computer has stays READ_ONLY for a member: labels, runs, archive, files, Take", async () => {
    await asMember();
    for (const cmd of ["set_task_labels", "start_run", "archive_task", "take_card", "release_card"]) {
      if (!cloud.WRITES.has(cmd)) continue;
      await expect(read(cmd, { id: "t-1", taskId: "t-1" }), cmd).rejects.toThrow(READ_ONLY);
    }
    expect(f.posts).toEqual([]);
  });
});

describe("refusals", () => {
  it("a description someone changed meanwhile is refused with Hersir Cloud's sentence, and the card keeps its text", async () => {
    await asMember();
    f.refuse = { error: "version", message: "Ben Smit changed this while you wrote. Yours is kept." };
    await expect(read("update_task", { id: "t-1", patch: { descriptionMd: "Mine" } })).rejects.toThrow("Ben Smit changed this while you wrote. Yours is kept.");
    expect((await card("t-1")).descriptionMd).toBe("Old text");
  });

  it("a card that isn't on the workspace's board is refused before anything is sent", async () => {
    await asMember();
    await expect(read("update_task", { id: "t-nope", patch: { title: "X" } })).rejects.toThrow("This card isn't on the workspace's board.");
    expect(f.posts).toEqual([]);
  });
});

describe("a viewer writes nothing (criterion 4, on the web)", () => {
  it("every write and Add a card reject with READ_ONLY, and no change is sent", async () => {
    await asMember("viewer");
    expect(cloudWrites(WS)).toBe(false);
    for (const cmd of cloud.WRITES) {
      await expect(read(cmd, { id: "t-1", taskId: "t-1", stateId: "s-doing", sortKey: "a5", bodyMd: "x", patch: { title: "x" } }), cmd).rejects.toThrow(READ_ONLY);
    }
    await expect(addCard(WS, P, "s-todo", "Nope")).rejects.toThrow(READ_ONLY);
    expect(f.posts).toEqual([]);
    expect(f.calls.filter((c) => c.startsWith("POST"))).toEqual([]);
  });
});

describe("a workspace whose plan ended (HT-186)", () => {
  it("is read, not written: every write rejects and nothing is sent, for its owner too", async () => {
    startCloud({ device, relayUp: () => true, relay: () => {} });
    setCloudRole(WS, "owner", "m-you", true);
    setCloudScope(WS);
    await read("list_tasks", { filter: { projectId: P } });
    expect(cloudWrites(WS)).toBe(false);
    await expect(read("update_task", { id: "t-1", patch: { title: "X" } })).rejects.toThrow(READ_ONLY);
    await expect(addCard(WS, P, "s-todo", "Nope")).rejects.toThrow(READ_ONLY);
    expect(f.posts).toEqual([]);
    expect((await card("t-1")).title).toBe("Sign-in page");
  });
});

describe("a share and a stop in the feed (HT-186)", () => {
  it("a shared_projects entry is no row, and a project shared again loads its new rows", async () => {
    await asMember();
    f.rows.tasks![0]!.title = "Shared again";
    f.seq += 2;
    f.feed.push({ seq: f.seq - 1, id: "s1", member_id: "m-ben", agent: null, tbl: "shared_projects", row_id: P, op: "delete", cols: null });
    f.feed.push({ seq: f.seq, id: "s2", member_id: "m-ben", agent: null, tbl: "shared_projects", row_id: P, op: "insert", cols: { key: "KADE" } });
    cloud.cloudChanged(WS, { seq: f.seq });
    await vi.waitFor(async () => expect((await card("t-1")).title).toBe("Shared again"));
    const rowsReads = f.calls.filter((c) => c.endsWith("/rows")).length;
    expect(rowsReads).toBe(2);
    // read once: it doesn't load again with each change after
    take({ id: "x3", tbl: "tasks", row_id: "t-1", op: "update", cols: { title: "Then renamed" }, base_version: null });
    cloud.cloudChanged(WS, { seq: f.seq });
    await vi.waitFor(async () => expect((await card("t-1")).title).toBe("Then renamed"));
    expect(f.calls.filter((c) => c.endsWith("/rows")).length).toBe(rowsReads);
  });
});

describe("the workspace's members for the assignee picker", () => {
  it("lists every member with their role, you marked", async () => {
    await asMember();
    expect(workspaceMembers(WS).map((m) => `${m.name} ${m.role}${m.isYou ? " (you)" : ""} ${m.actorId}`)).toEqual([
      "Ben Smit owner m-ben", "Jeffrey member (you) m-you", "Cas viewer m-cas",
    ]);
  });
});
