// HT-138 (Teams, HT-d; research 3.1, 3.7 and 3.11): the cloud adapter behind `invoke` in the web build. While app.hersir.dev
// shows a workspace's board or one of its cards (`setCloudScope`), the board's and the card's read commands (`list_tasks`,
// `get_task`, `get_team`, `list_comments`, `task_activity`, `list_runs`, `live_runs` …: READS) are answered here, from the
// workspace's rows on Hersir Cloud, so components/Board.tsx and pages/TaskPage.tsx work unchanged, and none of them goes to
// your computer. What would change a card, a comment, a label, a run or a pull request (WRITES) is refused with READ_ONLY:
// only the computer that shares a project writes (T3 a). Anything else (the phone's side menu reads your computer's
// chats) still goes to the computer.
//
// The contract with HC-c (word for word):
// - `GET /workspaces/{ws}/projects/{project_id}/rows` → `{ seq, rows: { <tbl>: [ … ] } }`, every role;
// - `GET /workspaces/{ws}/changes?after=<seq>&limit=500` → `{ changes: [{ seq, id, member_id, agent, tbl, row_id, op, cols }],
//   last_seq }`; `410 too_old`: the rows are loaded again;
// - Reverb: `private-workspace.<ws>` with `ws.changed { seq }` (cloudChanged); while Reverb can't be reached, the app asks
//   every 30 seconds (POLL_EVERY) and once at each reconnect (cloudReconnected).
// Beside it, which projects a workspace shares: `GET /workspaces/{ws}/projects` → `[{ project_id, key, shared_by,
// created_at }]`, read again with each change, as a share or a stop puts nothing in the feed. HC-c's contract doesn't name
// this call yet. And the members' names: `GET /workspaces/{ws}/members` (phase 1).
//
// What changed is told to the screens as the computer tells them: `rows-changed { table }` and `runs-changed`.
//
// HT-142 (HT-f): the board and the card are writable for members and up (HC-d; a viewer never writes): make a card (Add a
// card, `addCard`), edit its title, description, acceptance criteria, priority and assignee (Assign to me too), move it,
// and comment, each as a change of `POST /workspaces/{ws}/changes` `{ device_id, sharing_version, changes: [{ id, tbl,
// row_id, op, cols, base_version }] }`; a description's or acceptance criteria's `base_version` is the feed's place this
// tab has, so a text someone changed meanwhile is refused (`409 version`) rather than lost. Once sent, the feed is read, so
// the change shows here as on every computer. A refusal shows Hersir Cloud's sentence, as it is. What only a computer has
// (labels, runs, files, archive, pull requests) stays refused with READ_ONLY.
//
// HT-171: whose each card is, as on the desktop: `GET /workspaces/{ws}/claims` (HT-170, every role) → `[{ task_id,
// member_id, device_name, expires_at }]`, the live claims of the cards shared there now; read with the rows, again on
// Reverb's `claim.changed`, every 30 seconds while Reverb can't be reached and at each reconnect. A Hersir Cloud without
// the call has none. The board tags a held card "Taken by Ana on PC"; the card says "Taken by" and, while the holder's run
// goes, "Frontend Agent for Ben Smit is working · 12 min" (cloudClaims, cloudClaim).
import { emit } from "@tauri-apps/api/event";
import { forgetKept } from "../../lib/share";
import { TEAMS_ON } from "../../lib/teams";
import type { WebDevice } from "../device";
import { CloudError } from "../errors";
import { members as readMembers, request, type WorkspaceRole } from "./api";
import * as R from "./cloudRows";
import { keyBetween } from "../../lib/sortKey";
import { version as SHARING_VERSION } from "../../../crates/gizai-core/sharing-schema.json";
import type { CardClaim, RunSummary, TaskPatch, WorkspaceMember } from "../../types";

/** While Reverb can't be reached, the feed is asked this often (the contract). */
export const POLL_EVERY = 30_000;
/** The feed's page. */
export const PAGE = 500;
/** The most changes of cards a tab keeps for their activity. */
const SEEN_MAX = 5000;
/** What a command that would write, or one the web board has no answer for, says. */
export const READ_ONLY = "Read-only for now. Cards change on the computers that share them.";

/** A project the workspace shares, as its board's place lists it. */
export type SharedProject = { id: string; key: string; name: string; color: string | null; teamId: string | null };

/** What the web app knows of one workspace's shared projects. */
type Copy = {
  id: string;
  tables: R.Tables;
  members: R.WsMember[];
  /** The projects Hersir Cloud lists as shared (null until first read). */
  listed: { id: string; key: string }[] | null;
  /** The projects whose rows are here. */
  loaded: Set<string>;
  /** The feed's place: every change up to it is in `tables`. */
  seq: number;
  seen: R.Seen[];
  ready: boolean;
  /** Its first read is on its way. */
  loading: boolean;
  error: string | null;
  /** The reads and the feed, one after another. */
  chain: Promise<void>;
  /** HT-171: the live claims, by card id (`GET …/claims`). */
  claims: Map<string, { memberId: string; deviceName: string; expiresAt: number }>;
};

/** The device the calls go with, and the socket's state (the web client's Reverb connection). */
export type CloudLink = { device: WebDevice; relayUp: () => boolean; relay: () => void };

let link: CloudLink | null = null;
let scope: string | null = null;
let timer: ReturnType<typeof setInterval> | null = null;
const copies = new Map<string, Copy>();
const listeners = new Set<() => void>();
let version = 0;

const tell = () => { version++; for (const f of [...listeners]) f(); };
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const path = (ws: string) => `/workspaces/${encodeURIComponent(ws)}`;

/** Starts the adapter with the web app's device and socket: the feed is asked every 30 seconds while the socket is down. */
export function startCloud(l: CloudLink) {
  link = l;
  if (!TEAMS_ON || timer) return;
  timer = setInterval(poll, POLL_EVERY);
}

/** Stops it (sign out, tests). */
export function stopCloud() {
  if (timer) clearInterval(timer);
  timer = null;
  link = null;
  scope = null;
  copies.clear();
  tell();
}

/** The workspace the screens show a board or card of now (null: none, the computer answers). Kept answers of reads go
 *  when it changes, so a read of the computer never shows as the workspace's, or back. */
export function setCloudScope(ws: string | null) {
  const next = TEAMS_ON ? ws : null;
  if (next === scope) return;
  scope = next;
  forgetKept();
  if (next) void open(next);
  tell();
}

export const cloudScope = () => scope;

function copyOf(ws: string): Copy {
  let c = copies.get(ws);
  if (!c) {
    c = { id: ws, tables: new Map(), members: [], listed: null, loaded: new Set(), seq: 0, seen: [], ready: false, loading: false, error: null,
      chain: Promise.resolve(), claims: new Map() };
    copies.set(ws, c);
  }
  return c;
}

/** One step after the ones before it. */
function queue(c: Copy, step: () => Promise<void>): Promise<void> {
  c.chain = c.chain.then(step, step).catch((e) => { c.error = message(e); tell(); });
  return c.chain;
}

/** The workspace's rows, read once, then kept current. */
function open(ws: string): Promise<void> {
  const c = copyOf(ws);
  if (c.ready || c.loading) return c.chain;
  c.loading = true;
  return queue(c, () => load(c).finally(() => { c.loading = false; }));
}

/** Reads the projects, the members and every shared project's rows again (the start, and after `410 too_old`). */
async function load(c: Copy) {
  const d = link?.device;
  if (!d) return;
  const [listed, members] = await Promise.all([listProjects(d, c.id), readMembers(d, c.id)]);
  const tables: R.Tables = new Map();
  let seq: number | null = null;
  for (const p of listed) {
    const r = await rowsOf(d, c.id, p.id);
    if (!r) continue;
    R.addRows(tables, r.rows);
    seq = seq === null ? r.seq : Math.min(seq, r.seq);
  }
  c.tables = tables;
  c.members = members.map((m) => ({ memberId: m.memberId, name: m.name, role: m.role }));
  c.listed = listed;
  c.loaded = new Set(listed.map((p) => p.id));
  c.seq = seq ?? c.seq;
  c.ready = true;
  c.error = null;
  await feed(c);
  await readClaims(c);
  changed(c, ["projects", "tasks", "comments", "workflow_states", "labels", "runs", "actors"]);
}

/** HT-171: `GET …/claims`: the live claims of the workspace's shared cards. A Hersir Cloud without the call, or one that
 *  can't be reached, leaves them as they were: a claim is a tag, never a reason the board doesn't show. */
async function readClaims(c: Copy): Promise<boolean> {
  const d = link?.device;
  if (!d) return false;
  let list: unknown;
  try { list = await request(d, "GET", `${path(c.id)}/claims`); } catch { return false; }
  const next = new Map<string, { memberId: string; deviceName: string; expiresAt: number }>();
  for (const x of Array.isArray(list) ? list : []) {
    const o = (x ?? {}) as Record<string, unknown>;
    if (typeof o.task_id !== "string" || typeof o.member_id !== "string") continue;
    next.set(o.task_id, { memberId: o.member_id, deviceName: typeof o.device_name === "string" ? o.device_name : "", expiresAt: R.msOf(o.expires_at) ?? 0 });
  }
  const same = next.size === c.claims.size && [...next].every(([k, v]) => {
    const w = c.claims.get(k);
    return !!w && w.memberId === v.memberId && w.deviceName === v.deviceName && w.expiresAt === v.expiresAt;
  });
  c.claims = next;
  return !same;
}

/** HT-171: reads the claims again, and the screens that show the workspace draw them. */
function syncClaims(c: Copy): Promise<void> {
  return queue(c, async () => {
    if (!c.ready) return;
    if (await readClaims(c)) {
      tell();
      if (scope === c.id) emit("claims-changed", null).catch(() => {});
    }
  });
}

/** HT-171: Reverb's `claim.changed { task_id }` on `private-workspace.<ws>`: a card was taken, changed hands or was let go. */
export function cloudClaimChanged(ws: string) {
  const c = copies.get(ws);
  if (c?.ready) void syncClaims(c);
}

/** `GET …/projects`: the projects the workspace shares now. */
async function listProjects(d: WebDevice, ws: string): Promise<{ id: string; key: string }[]> {
  const list = await request(d, "GET", `${path(ws)}/projects`).catch((e) => {
    // a Hersir Cloud without the call: no projects to show, not an error
    if (e instanceof CloudError && e.status === 404 && e.code !== "not_member") return [];
    throw e;
  });
  return (Array.isArray(list) ? list : []).map((p) => p as Record<string, unknown>)
    .filter((p) => typeof p.project_id === "string").map((p) => ({ id: p.project_id as string, key: typeof p.key === "string" ? p.key : "" }));
}

/** `GET …/projects/{project_id}/rows`; null for a project that stopped being shared meanwhile. */
async function rowsOf(d: WebDevice, ws: string, projectId: string): Promise<{ seq: number; rows: Record<string, unknown> } | null> {
  try {
    const r = await request(d, "GET", `${path(ws)}/projects/${encodeURIComponent(projectId)}/rows`) as { seq?: unknown; rows?: unknown } | null;
    return { seq: typeof r?.seq === "number" ? r.seq : 0, rows: (r?.rows && typeof r.rows === "object" ? r.rows : {}) as Record<string, unknown> };
  } catch (e) {
    if (e instanceof CloudError && e.status === 404 && e.code !== "not_member") return null;
    throw e;
  }
}

/** The feed after the copy's place, page by page, applied in order; `410 too_old` loads the rows again. */
async function feed(c: Copy): Promise<string[]> {
  const d = link?.device;
  if (!d) return [];
  const tables = new Set<string>();
  for (;;) {
    let page: { changes?: unknown; last_seq?: unknown } | null;
    try {
      page = await request(d, "GET", `${path(c.id)}/changes?after=${c.seq}&limit=${PAGE}`) as typeof page;
    } catch (e) {
      if (e instanceof CloudError && e.status === 410) {
        await load(c);
        return [];
      }
      throw e;
    }
    const list = Array.isArray(page?.changes) ? page.changes as R.FeedChange[] : [];
    const now = Date.now();
    for (const ch of list) {
      if (typeof ch?.seq !== "number" || ch.seq <= c.seq) continue;
      const before = R.applyChange(c.tables, ch);
      if (ch.tbl === "tasks") c.seen.push({ at: now, change: ch, before });
      if (c.seen.length > SEEN_MAX) c.seen.splice(0, c.seen.length - SEEN_MAX);
      tables.add(R.eventTable(ch.tbl));
      c.seq = ch.seq;
    }
    const last = typeof page?.last_seq === "number" ? page.last_seq : c.seq;
    if (list.length < PAGE || last <= c.seq) { c.seq = Math.max(c.seq, last); break; }
  }
  return [...tables];
}

/** Catches up: the projects shared now (one shared or stopped since loads its rows, or takes them away), then the feed. */
function sync(c: Copy): Promise<void> {
  return queue(c, async () => {
    const d = link?.device;
    if (!d) return;
    if (!c.ready) { await load(c); return; }
    const listed = await listProjects(d, c.id);
    const fresh = listed.filter((p) => !c.loaded.has(p.id));
    const gone = [...c.loaded].filter((id) => !listed.some((p) => p.id === id));
    if (gone.length) { await load(c); return; }
    const tables = new Set<string>();
    for (const p of fresh) {
      const r = await rowsOf(d, c.id, p.id);
      if (!r) continue;
      R.addRows(c.tables, r.rows);
      c.loaded.add(p.id);
      ["projects", "tasks", "workflow_states"].forEach((t) => tables.add(t));
    }
    c.listed = listed;
    for (const t of await feed(c)) tables.add(t);
    c.error = null;
    changed(c, [...tables]);
  });
}

/** The screens that show this workspace read what changed again. */
function changed(c: Copy, tables: string[]) {
  tell();
  if (scope !== c.id || tables.length === 0) return;
  for (const table of tables) emit("rows-changed", { table }).catch(() => {});
  if (tables.includes("runs")) emit("runs-changed", {}).catch(() => {});
}

/** Reverb's `ws.changed { seq }` on `private-workspace.<ws>`: a copy behind it catches up. */
export function cloudChanged(ws: string, data: unknown) {
  const c = copies.get(ws);
  if (!c?.ready) return;
  const seq = (data as { seq?: unknown } | null)?.seq;
  if (typeof seq === "number" && seq <= c.seq) return;
  void sync(c);
}

/** The socket is back: every copy asks once. */
export function cloudReconnected() {
  for (const c of copies.values()) if (c.ready) { void sync(c); void syncClaims(c); }
}

/** Every 30 seconds while Reverb can't be reached: every copy asks, and the socket is tried again. */
function poll() {
  if (!link || link.relayUp()) return;
  link.relay();
  for (const c of copies.values()) if (c.ready || c.error) { void sync(c); void syncClaims(c); }
}

/** Reads now, as the 30-second ask does (tests, and a page's Try again). */
export function cloudSync(ws: string): Promise<void> {
  return sync(copyOf(ws));
}

// ---- what the screens see ----

/** The workspace's shared projects (null while they're read) and the error of the last read. */
export function sharedProjects(ws: string): { list: SharedProject[] | null; error: string | null } {
  const c = copies.get(ws);
  if (!c || !c.ready) return { list: null, error: c?.error ?? null };
  const list = R.projectIds(c.tables).map((id) => R.projectOf(c.tables, id)).filter((p): p is NonNullable<typeof p> => !!p)
    .map((p) => ({ id: p.id, key: p.key, name: p.name, color: p.color ?? null, teamId: p.teamId ?? null }));
  return { list, error: c.error };
}

/** Starts reading a workspace's projects for its side and Overview, without answering `invoke`. */
export function watchShared(ws: string) {
  if (TEAMS_ON && link) void open(ws);
}

export function subscribeCloud(f: () => void): () => void {
  listeners.add(f);
  return () => { listeners.delete(f); };
}
export const cloudVersion = () => version;

// ---- the answers ----

const str = (v: unknown) => (typeof v === "string" ? v : "");

/** The board's and the card page's reads, answered from the workspace's rows. */
export const READS: ReadonlySet<string> = new Set([
  "list_projects", "get_project", "get_team", "list_tasks", "get_task", "item_id", "get_builds_on", "list_comments", "task_activity", "list_runs",
  "live_runs", "list_users", "list_files", "list_screenshots", "run_events", "run_commits", "run_changes", "list_clis", "list_batches",
  "list_archived_tasks", "pull_requests_for", "card_changes",
]);
/** What the board and the card page would write with: refused on app.hersir.dev. */
export const WRITES: ReadonlySet<string> = new Set([
  "update_task", "move_task", "move_tasks", "set_task_labels", "add_builds_on", "remove_builds_on", "create_batch", "add_to_batch",
  "remove_from_batch", "archive_task", "archive_tasks", "restore_task", "restore_tasks", "add_comment", "add_files", "remove_file", "save_label",
  "remove_label", "start_run", "stop_run", "continue_run", "continue_after_run_for_me", "open_pull_request", "check_pull_request", "hand_card",
  "start_by_hand", "take_card", "release_card",
]);

/** HT-142: your role and member id in each workspace whose board shows (SharedBoard tells it): who may write. */
const yours = new Map<string, { role: WorkspaceRole; memberId: string }>();
export function setCloudRole(ws: string, role: WorkspaceRole, memberId: string) { yours.set(ws, { role, memberId }); }
/** Whether you write on this workspace's boards: members and up (HC-d). */
export const cloudWrites = (ws: string) => { const r = yours.get(ws)?.role; return r === "owner" || r === "admin" || r === "member"; };

/** The workspace's members, as the card's assignee picker lists them (`isYou` from your member id). */
export function workspaceMembers(ws: string): WorkspaceMember[] {
  const c = copies.get(ws);
  const me = yours.get(ws)?.memberId;
  const roleOf = (r: unknown): WorkspaceRole => (r === "owner" || r === "admin" || r === "member" ? r : "viewer");
  return (c?.members ?? []).map((m) => ({ memberId: m.memberId, actorId: m.memberId, name: m.name, role: roleOf(m.role), isYou: m.memberId === me }));
}

/** HT-171: whose a card is, as the desktop's `cardClaim` answers it: the member (by name) and their computer; `isYours`
 *  when it is your member's (on one of your computers). Null when nobody holds it, or a claim ran out. */
export function cloudClaim(ws: string, taskId: string): CardClaim | null {
  const c = copies.get(ws);
  const h = c?.claims.get(taskId);
  if (!c || !h || (h.expiresAt && h.expiresAt <= Date.now())) return null;
  const name = c.members.find((m) => m.memberId === h.memberId)?.name ?? "Someone";
  return { taskId, memberId: h.memberId, memberName: name, deviceName: h.deviceName, expiresAt: h.expiresAt, isYours: h.memberId === yours.get(ws)?.memberId };
}

/** HT-171: a card's run summaries as the desktop's `cardRunSummaries` answers them, newest first (a teammate's run). */
export function cloudRunSummaries(ws: string, taskId: string): RunSummary[] {
  const c = copies.get(ws);
  const s = (v: unknown) => (typeof v === "string" && v !== "" ? v : null);
  return [...(c?.tables.get("run_summaries")?.values() ?? [])].filter((r) => r.task_id === taskId).map((r): RunSummary => ({
    runId: String(r.run_id ?? ""), taskId, agentName: s(r.agent_name) ?? "An agent", agentRole: s(r.agent_role), memberId: s(r.member_id),
    computerName: s(r.computer_name) ?? "", cli: s(r.cli), model: s(r.model), startedAt: R.msOf(r.started_at), endedAt: R.msOf(r.ended_at),
    status: s(r.status) ?? "done", outcome: s(r.outcome), summary: s(r.summary), branch: s(r.branch),
  })).sort((a, b) => (b.startedAt ?? 0) - (a.startedAt ?? 0));
}

/** HT-171: the live claims of the workspace's cards, by card id. */
export function cloudClaims(ws: string): Map<string, CardClaim> {
  const c = copies.get(ws);
  const out = new Map<string, CardClaim>();
  for (const id of c?.claims.keys() ?? []) { const x = cloudClaim(ws, id); if (x) out.set(id, x); }
  return out;
}

/** Whether the adapter answers `cmd` now: a workspace's board or card shows, and it is one of their reads or writes. */
export const cloudOwns = (cmd: string) => scope !== null && (READS.has(cmd) || WRITES.has(cmd));

/** The answer to `cmd` while a workspace's board shows: its rows' answer to a read, READ_ONLY to a write. Undefined for
 *  any other command, and while no workspace's board shows: the computer answers. */
export function cloudAnswer(cmd: string, args: Record<string, unknown>): Promise<unknown> | undefined {
  const ws = scope;
  if (!ws || !cloudOwns(cmd)) return undefined;
  const c = copyOf(ws);
  return open(ws).then(() => {
    if (!c.ready) throw new Error(c.error ?? READ_ONLY);
    return WRITES.has(cmd) ? write(c, cmd, args) : answer(c, cmd, args);
  });
}

// ---- the writes (HT-142) ----

/** A change going up (the contract with HC-d). */
type Out = { id: string; tbl: string; row_id: string; op: "insert" | "update" | "delete"; cols: R.Row | null; base_version: number | null };

const newId = () => (globalThis.crypto?.randomUUID?.() ?? `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`);

/** The card's fields a patch changes, by the shared column they are. What isn't shared (Testing, Screenshots) isn't. */
const FIELDS: Record<string, string> = {
  title: "title", descriptionMd: "description_md", acceptanceMd: "acceptance_md", priority: "priority", assigneeId: "assignee_actor_id",
  dueOn: "due_on", hold: "hold", holdReason: "hold_reason",
};
const LONG = new Set(["description_md", "acceptance_md"]);

/** Sends the changes; then the feed is read, so they show here. The first refusal's sentence is the error. */
async function send(c: Copy, changes: Out[]): Promise<void> {
  const d = link?.device;
  if (!d) throw new Error(READ_ONLY);
  const r = await request(d, "POST", `${path(c.id)}/changes`, { device_id: d.deviceId, sharing_version: SHARING_VERSION, changes }) as
    { accepted?: unknown; refused?: { message?: unknown }[] } | null;
  await sync(c);
  const refused = Array.isArray(r?.refused) ? r.refused : [];
  if (refused.length) throw new Error(typeof refused[0]?.message === "string" && refused[0].message ? refused[0].message : READ_ONLY);
}

function write(c: Copy, cmd: string, a: Record<string, unknown>): Promise<unknown> {
  if (!cloudWrites(c.id)) return Promise.reject(new Error(READ_ONLY));
  const t = c.tables;
  const card = (id: unknown) => {
    const row = R.cardRow(t, str(id));
    if (!row) throw new Error("This card isn't on the workspace's board.");
    return row;
  };
  const one = (o: Omit<Out, "id">) => send(c, [{ id: newId(), ...o }]);
  switch (cmd) {
    case "update_task": {
      const row = card(a.id);
      const patch = (a.patch ?? {}) as TaskPatch & Record<string, unknown>;
      const cols: R.Row = {};
      for (const [k, v] of Object.entries(patch)) {
        const col = FIELDS[k];
        if (!col) continue;
        cols[col] = (col === "assignee_actor_id" || col === "hold" || col === "hold_reason" || col === "due_on") && v === "" ? null : v;
      }
      if (Object.keys(cols).length === 0) return Promise.reject(new Error(READ_ONLY));
      const long = Object.keys(cols).some((k) => LONG.has(k));
      return one({ tbl: "tasks", row_id: str(row.id), op: "update", cols, base_version: long ? c.seq : null });
    }
    case "move_task": {
      const row = card(a.id);
      const state = t.get("workflow_states")?.get(str(a.stateId));
      return one({ tbl: "tasks", row_id: str(row.id), op: "update", base_version: null,
        cols: { state_id: str(a.stateId), sort_key: str(a.sortKey), ...(state ? { state_category: str(state.category) } : {}) } });
    }
    case "add_comment": {
      const row = card(a.taskId);
      const me = yours.get(c.id)?.memberId ?? null;
      const id = newId();
      return one({ tbl: "comments", row_id: id, op: "insert", base_version: null,
        cols: { id, task_id: str(row.id), author_actor_id: me, body_md: str(a.bodyMd), created_at: Date.now(), deleted_at: null } }).then(() => id);
    }
    default: return Promise.reject(new Error(READ_ONLY));
  }
}

/** Add a card (HT-142): a new card at the bottom of `stateId` in the shared project; Hersir Cloud gives it its number. */
export function addCard(ws: string, projectId: string, stateId: string, title: string): Promise<void> {
  const c = copyOf(ws);
  if (!cloudWrites(ws)) return Promise.reject(new Error(READ_ONLY));
  const t = c.tables;
  const state = t.get("workflow_states")?.get(stateId);
  const last = [...(t.get("tasks")?.values() ?? [])].filter((r) => r.project_id === projectId && r.state_id === stateId)
    .map((r) => str(r.sort_key)).filter(Boolean).sort().pop() ?? null;
  const id = newId();
  return send(c, [{ id: newId(), tbl: "tasks", row_id: id, op: "insert", base_version: null, cols: {
    id, project_id: projectId, title: title.trim(), description_md: "", acceptance_md: "", state_id: stateId,
    state_category: state ? str(state.category) : "", sort_key: keyBetween(last, null), priority: 0, assignee_actor_id: null, deleted_at: null,
  } }]);
}

function answer(c: Copy, cmd: string, a: Record<string, unknown>): unknown {
  const t = c.tables;
  const m = c.members;
  const card = (id: unknown) => {
    const row = R.cardRow(t, str(id));
    if (!row) throw new Error("This card isn't on the workspace's board.");
    return row;
  };
  switch (cmd) {
    case "list_projects": return R.projectIds(t).map((id) => R.projectOf(t, id)).filter(Boolean);
    case "get_project": {
      const p = R.projectOf(t, str(a.id));
      if (!p) throw new Error("This project isn't shared with the workspace.");
      return p;
    }
    case "get_team": return R.teamOf(t, m, typeof a.id === "string" ? a.id : null);
    case "list_tasks": {
      const f = (a.filter ?? {}) as { projectId?: unknown; openOnly?: unknown };
      return R.tasksOf(t, m, typeof f.projectId === "string" ? f.projectId : null, f.openOnly === true);
    }
    case "get_task": return R.taskOf(t, m, card(a.id));
    case "item_id": return str(card(a.key).id);
    case "get_builds_on": return R.buildsOnOf(t, str(card(a.id).id));
    case "list_comments": return R.commentsOf(t, m, str(card(a.taskId).id));
    case "task_activity": return R.activityOf(t, m, c.seen, str(card(a.taskId).id));
    case "list_runs": return R.runsOf(t, m, str(card(a.taskId).id));
    case "live_runs": return R.liveRunsOf(t);
    case "list_users": return R.peopleOf(t, m);
    // not shared (research 3.2, 5.6): files, screenshots, a run's log and commits, a card's changes, the CLIs
    case "list_files": case "list_screenshots": case "run_events": case "run_commits": case "list_clis": case "list_batches":
    case "list_archived_tasks": case "pull_requests_for": return [];
    case "card_changes": case "run_changes": return null;
    default: throw new Error(READ_ONLY);
  }
}
