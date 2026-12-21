// HT-138 (Teams, HT-d): a workspace's shared rows as the app's own types, so the desktop's board (components/Board.tsx) and
// card page (pages/TaskPage.tsx) read them through `invoke` unchanged (research 3.11, the cloud adapter: cloud.ts).
//
// The rows are Hersir Cloud's copy (`GET /workspaces/{ws}/projects/{project_id}/rows`), with only the `shared` fields of
// crates/gizai-core/sharing-schema.json, kept current from the workspace's change feed (`GET …/changes?after=<seq>`). One
// table of rows per workspace holds every shared project's: their ids never meet. Nothing here talks to Hersir Cloud.
//
// What isn't shared shows as the desktop shows a value it doesn't have: no Auto on a column, no screenshots, no files, no
// changes, no run log. An actor that isn't a member (an agent of the sharing computer) is "An agent".
import type { BuildsOn, BuildsOnCard, ChangeEntry, Comment, Label, LiveRun, Member, Person, Project, Run, RunOutcome, Task, Team, WorkflowState } from "../../types";

/** A row as Hersir Cloud keeps it: its key columns and its shared fields, by column name. */
export type Row = Record<string, unknown>;
/** Rows by table, each by its key (a key of several columns joined with ",", as the feed's `row_id`). */
export type Tables = Map<string, Map<string, Row>>;
/** One change of the workspace's feed (the contract with HC-c, word for word). */
export type FeedChange = {
  seq: number; id: string; member_id: string; agent: string | null; tbl: string; row_id: string; op: "insert" | "update" | "delete" | string;
  cols: Row | null;
};
/** A member of the workspace (`GET /workspaces/{ws}/members`): the actor id of them in every copy. */
export type WsMember = { memberId: string; name: string; role?: string };
/** A change this tab saw, with when it saw it and the row before it: a card's activity. */
export type Seen = { at: number; change: FeedChange; before: Row | null };

/** The key columns of each shared table (sharing-schema.json's `key`). */
const KEYS: Record<string, string[]> = {
  task_labels: ["task_id", "label_id"], task_builds_on: ["task_id", "builds_on_id"], batch_cards: ["task_id"], run_summaries: ["run_id"],
};
const keysOf = (tbl: string) => KEYS[tbl] ?? ["id"];

/** A row's key, as the feed's `row_id`. */
export const keyOf = (tbl: string, row: Row): string => keysOf(tbl).map((k) => text(row[k])).join(",");

const text = (v: unknown): string => (typeof v === "string" ? v : typeof v === "number" ? String(v) : "");
const opt = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : typeof v === "string" && v.trim() !== "" && Number.isFinite(Number(v)) ? Number(v) : null);
/** A time as Unix ms: a number (seconds before 2001 are taken as seconds), or an ISO 8601 string. */
export const msOf = (v: unknown): number | null => {
  const n = num(v);
  if (n !== null) return n < 1e11 ? n * 1000 : n;
  if (typeof v === "string") { const t = Date.parse(v); return Number.isNaN(t) ? null : t; }
  return null;
};
const live = (r: Row) => r.deleted_at === null || r.deleted_at === undefined || r.deleted_at === "";
const bySort = (a: { sortKey: string }, b: { sortKey: string }) => (a.sortKey < b.sortKey ? -1 : a.sortKey > b.sortKey ? 1 : 0);

/** The rows of `GET …/rows`, added to `into` (a project loaded again replaces its rows). */
export function addRows(into: Tables, rows: Record<string, unknown>): Tables {
  for (const [tbl, list] of Object.entries(rows ?? {})) {
    if (!Array.isArray(list)) continue;
    const t = into.get(tbl) ?? new Map<string, Row>();
    into.set(tbl, t);
    for (const r of list) if (r && typeof r === "object") t.set(keyOf(tbl, r as Row), { ...(r as Row) });
  }
  return into;
}

/** Applies one change of the feed; the row as it was before (null: there was none). An insert is the whole row, an update
 *  its changed fields, a delete takes it away. */
export function applyChange(t: Tables, c: FeedChange): Row | null {
  const rows = t.get(c.tbl) ?? new Map<string, Row>();
  t.set(c.tbl, rows);
  const before = rows.get(c.row_id) ?? null;
  if (c.op === "delete") { rows.delete(c.row_id); return before; }
  const key: Row = {};
  const parts = c.row_id.split(",");
  keysOf(c.tbl).forEach((k, i) => { key[k] = parts[i] ?? ""; });
  rows.set(c.row_id, c.op === "insert" ? { ...key, ...(c.cols ?? {}) } : { ...(before ?? key), ...(c.cols ?? {}) });
  return before;
}

const all = (t: Tables, tbl: string): Row[] => [...(t.get(tbl)?.values() ?? [])];
const one = (t: Tables, tbl: string, id: string | null | undefined): Row | undefined => (id ? t.get(tbl)?.get(id) : undefined);

// ---- who ----

const AN_AGENT = "An agent";

/** An actor's name and kind: a member by their member id, else an agent of the computer that shared the project. */
export function actor(members: readonly WsMember[], id: unknown): { name: string; kind: string } | null {
  const s = opt(id);
  if (!s) return null;
  const m = members.find((x) => x.memberId === s);
  return m ? { name: m.name, kind: "person" } : { name: AN_AGENT, kind: "agent" };
}

/** Who made a change: "Ben", or "Frontend for Ben" when Ben's agent made it. */
export function whoChanged(members: readonly WsMember[], c: Pick<FeedChange, "member_id" | "agent">): string {
  const m = members.find((x) => x.memberId === c.member_id)?.name ?? "Someone";
  return c.agent ? `${c.agent} for ${m}` : m;
}

/** A run's agent as the board names it: "Frontend for Ben". */
export function agentFor(members: readonly WsMember[], r: Row): string {
  const agent = text(r.agent_name) || AN_AGENT;
  const m = members.find((x) => x.memberId === r.member_id)?.name;
  return m ? `${agent} for ${m}` : agent;
}
/** The actor id a run's agent has on the web board: one per agent and member. */
const agentId = (r: Row) => `agent:${text(r.agent_name)}:${text(r.member_id)}`;

// ---- projects, columns, labels ----

const projectRows = (t: Tables) => all(t, "projects").filter(live);

/** The shared projects' ids, in their order by key. */
export const projectIds = (t: Tables): string[] =>
  projectRows(t).sort((a, b) => text(a.key).localeCompare(text(b.key))).map((p) => text(p.id));

const isDone = (category: string) => category === "done" || category === "cancelled";

/** A shared project as the app's Project: what isn't shared is the desktop's default. */
export function projectOf(t: Tables, id: string): Project | null {
  const p = one(t, "projects", id);
  if (!p) return null;
  const repo = all(t, "repos").find((r) => r.project_id === id && live(r));
  const cards = tasksIn(t, id);
  const done = cards.filter((c) => isDone(categoryOf(t, c))).length;
  const client = one(t, "clients", opt(p.client_id));
  return {
    id, number: "", key: text(p.key), name: text(p.name), status: text(p.status) || "active", color: opt(p.color), goalMd: opt(p.goal_md),
    clientId: opt(p.client_id), clientName: client ? text(client.name) : null, repoUrl: opt(repo?.remote_url), defaultBranch: text(repo?.default_branch) || "main",
    teamId: opt(p.team_id), teamName: text(p.name), openTasks: cards.length - done, doneTasks: done, updatedAt: 0, aiCostUsdMicros: 0, aiUnknownCostRuns: 0,
    worktreeCopy: [], worktreeInstall: false, screenshots: { on: false, sizes: [] } as unknown as Project["screenshots"], previewCommand: null, previewStartSecs: 120,
  };
}

/** The columns of a team (a project's `team_id`), in their order. */
export function statesOf(t: Tables, teamId: string | null): WorkflowState[] {
  return all(t, "workflow_states").filter((s) => live(s) && (teamId === null || s.team_id === teamId)).map((s): WorkflowState => ({
    id: text(s.id), name: text(s.name), category: text(s.category), sortKey: text(s.sort_key), wipLimit: num(s.wip_limit),
    nextStateId: opt(s.next_state_id), auto: false, agentIds: [],
  })).sort(bySort);
}

const labelsOf = (t: Tables): Label[] => all(t, "labels").filter(live).map((l) => ({ id: text(l.id), name: text(l.name), color: opt(l.color) }));

/** A team as the board reads it: its columns, its labels, and as members the workspace's members and the agents that ran
 *  on its cards (named "Frontend for Ben"). */
export function teamOf(t: Tables, members: readonly WsMember[], teamId: string | null): Team {
  const p = projectRows(t).find((x) => teamId === null || x.team_id === teamId);
  const id = teamId ?? opt(p?.team_id) ?? "";
  const people: Member[] = members.map((m) => memberOf(m.memberId, m.name, "person"));
  const agents = new Map<string, Member>();
  for (const r of all(t, "run_summaries")) agents.set(agentId(r), memberOf(agentId(r), agentFor(members, r), "agent"));
  return { id, name: p ? text(p.name) : "", members: [...people, ...agents.values()], states: statesOf(t, id || null), labels: labelsOf(t) };
}

const memberOf = (actorId: string, name: string, kind: string): Member => ({
  actorId, name, kind, roleKey: kind === "agent" ? "agent" : "member", handle: "", status: "active", isLead: false, chatEnabled: false,
});

/** The workspace's members as the people a card can be assigned to, each with their open cards. */
export function peopleOf(t: Tables, members: readonly WsMember[]): Person[] {
  const open = all(t, "tasks").filter((c) => live(c) && !isDone(categoryOf(t, c)));
  return members.map((m) => ({ id: m.memberId, name: m.name, handle: "", openTasks: open.filter((c) => c.assignee_actor_id === m.memberId).length }));
}

// ---- cards ----

const categoryOf = (t: Tables, c: Row) => text(one(t, "workflow_states", opt(c.state_id))?.category) || text(c.state_category);
const tasksIn = (t: Tables, projectId: string | null) => all(t, "tasks").filter((c) => live(c) && (projectId === null || c.project_id === projectId));

/** A card by its id or its identifier (HT-12). */
export function cardRow(t: Tables, idOrIdentifier: string): Row | undefined {
  return one(t, "tasks", idOrIdentifier) ?? all(t, "tasks").find((c) => c.identifier === idOrIdentifier);
}

/** A card as the app's Task. */
export function taskOf(t: Tables, members: readonly WsMember[], c: Row): Task {
  const id = text(c.id);
  const state = one(t, "workflow_states", opt(c.state_id));
  const project = one(t, "projects", opt(c.project_id));
  const who = actor(members, c.assignee_actor_id);
  const labelIds = new Set(all(t, "task_labels").filter((x) => x.task_id === id && live(x)).map((x) => text(x.label_id)));
  const waitsFor = all(t, "task_builds_on").filter((x) => x.task_id === id).map((x) => one(t, "tasks", opt(x.builds_on_id)))
    .filter((x): x is Row => !!x && !["deploy", "done"].includes(categoryOf(t, x))).map((x) => text(x.identifier));
  return {
    id, identifier: text(c.identifier), projectId: opt(c.project_id), projectName: project ? text(project.name) : null, projectColor: opt(project?.color),
    title: text(c.title), descriptionMd: text(c.description_md), acceptanceMd: opt(c.acceptance_md), stateId: text(c.state_id),
    stateName: text(state?.name), stateCategory: categoryOf(t, c), priority: num(c.priority) ?? 0,
    assigneeId: opt(c.assignee_actor_id), assigneeName: who?.name ?? null, assigneeKind: who?.kind ?? null,
    labels: labelsOf(t).filter((l) => labelIds.has(l.id)), hold: opt(c.hold), holdReason: opt(c.hold_reason),
    bounceCount: 0, failCount: 0, sortKey: text(c.sort_key), branch: opt(c.branch), prUrl: opt(c.pr_url), prState: null, testing: true,
    createdAt: 0, updatedAt: 0, archivedAt: null, byHand: false, screenshots: null, waitsFor, batchId: opt(one(t, "batch_cards", id)?.batch_id),
  };
}

/** The cards of a project (all shared projects': null), in the board's order; `openOnly` leaves out Done and Cancelled. */
export function tasksOf(t: Tables, members: readonly WsMember[], projectId: string | null, openOnly = false): Task[] {
  return tasksIn(t, projectId).filter((c) => !openOnly || !isDone(categoryOf(t, c))).map((c) => taskOf(t, members, c)).sort(bySort);
}

const buildsOnCard = (t: Tables, c: Row): BuildsOnCard => {
  const category = categoryOf(t, c);
  return {
    id: text(c.id), identifier: text(c.identifier), title: text(c.title), projectId: opt(c.project_id), column: text(one(t, "workflow_states", opt(c.state_id))?.name),
    category, merged: category === "deploy" || category === "done", hold: opt(c.hold), archived: false,
  };
};

/** The cards a card builds on, and those that build on it. */
export function buildsOnOf(t: Tables, id: string): BuildsOn {
  const links = all(t, "task_builds_on");
  const cards = (ids: unknown[]) => ids.map((x) => one(t, "tasks", opt(x))).filter((x): x is Row => !!x && live(x)).map((x) => buildsOnCard(t, x));
  return {
    buildsOn: cards(links.filter((l) => l.task_id === id).map((l) => l.builds_on_id)),
    neededBy: cards(links.filter((l) => l.builds_on_id === id).map((l) => l.task_id)),
  };
}

/** A card's comments, oldest first. */
export function commentsOf(t: Tables, members: readonly WsMember[], taskId: string): Comment[] {
  return all(t, "comments").filter((c) => live(c) && c.task_id === taskId).map((c): Comment => {
    const who = actor(members, c.author_actor_id);
    return { id: text(c.id), authorId: text(c.author_actor_id), authorName: who?.name ?? AN_AGENT, authorKind: who?.kind ?? "agent", bodyMd: text(c.body_md), runId: null, createdAt: msOf(c.created_at) ?? 0 };
  }).sort((a, b) => a.createdAt - b.createdAt);
}

// ---- runs ----

const OUTCOMES: readonly string[] = ["ready_for_testing", "qa_pass", "qa_fail", "needs_decision", "deployed", "no_result", "error"];
const running = (r: Row) => r.status === "running" || r.status === "queued";

/** A run summary as the app's Run: who ran it ("Frontend for Ben"), when, how it ended and its summary. No log. */
export function runOf(members: readonly WsMember[], r: Row): Run {
  const started = msOf(r.started_at);
  return {
    id: text(r.run_id), agentId: agentId(r), agentName: agentFor(members, r), taskId: opt(r.task_id), roleKey: opt(r.agent_role), trigger: "card",
    status: text(r.status) || "done", outcome: OUTCOMES.includes(text(r.outcome)) ? r.outcome as RunOutcome : null, summaryMd: opt(r.summary),
    createdAt: started ?? 0, startedAt: started, endedAt: msOf(r.ended_at), costUsdMicros: 0, inputTokens: 0, outputTokens: 0, branch: opt(r.branch),
    logPath: "", adapter: opt(r.cli), model: opt(r.model), headSha: opt(r.last_commit),
  };
}

/** A card's runs, newest first. */
export function runsOf(t: Tables, members: readonly WsMember[], taskId: string): Run[] {
  return all(t, "run_summaries").filter((r) => r.task_id === taskId).map((r) => runOf(members, r)).sort((a, b) => (b.startedAt ?? 0) - (a.startedAt ?? 0));
}

/** The runs going now, on any shared card. */
export function liveRunsOf(t: Tables): LiveRun[] {
  return all(t, "run_summaries").filter((r) => running(r) && one(t, "tasks", opt(r.task_id)))
    .map((r) => ({ runId: text(r.run_id), taskId: text(r.task_id), agentId: agentId(r) }));
}

// ---- activity ----

const FIELDS: Record<string, string> = {
  title: "title", description_md: "descriptionMd", acceptance_md: "acceptanceMd", priority: "priority", assignee_actor_id: "assigneeId",
  due_on: "dueOn", hold: "hold", pr_url: "pullRequest",
};

/** A seen change of a card as the desktop's activity line reads it (lib/activity.ts describeChange). */
function entryOf(t: Tables, members: readonly WsMember[], s: Seen): ChangeEntry {
  const { change: c, before } = s;
  const cols = c.cols ?? {};
  const diff: Record<string, unknown> = {};
  let op = c.op;
  if (c.op === "update" && "state_id" in cols && cols.state_id !== before?.state_id) {
    const name = (id: unknown) => text(one(t, "workflow_states", opt(id))?.name) || "another column";
    diff.column = [name(before?.state_id), name(cols.state_id)];
  } else if (c.op === "update" && opt(cols.deleted_at)) {
    op = "delete";
  } else {
    for (const [k, v] of Object.entries(cols)) if (FIELDS[k]) diff[FIELDS[k]] = k === "hold" ? (v ?? "") : v;
    if ("pullRequest" in diff && typeof diff.pullRequest !== "string") delete diff.pullRequest;
  }
  return { at: s.at, actorName: whoChanged(members, c), table: "tasks", op, diff };
}

/** A card's activity, oldest first: its comments, and what changed on it while this page was open. */
export function activityOf(t: Tables, members: readonly WsMember[], seen: readonly Seen[], taskId: string): ChangeEntry[] {
  const comments: ChangeEntry[] = commentsOf(t, members, taskId).map((c) => ({ at: c.createdAt, actorName: c.authorName, table: "comments", op: "insert", diff: {} }));
  const changes = seen.filter((s) => s.change.tbl === "tasks" && s.change.row_id === taskId && (s.change.op !== "update" || Object.keys(s.change.cols ?? {}).some((k) => k !== "sort_key")))
    .map((s) => entryOf(t, members, s));
  return [...comments, ...changes].sort((a, b) => a.at - b.at);
}

/** The app's event table a changed shared table is read through (lib/tables.ts). */
export function eventTable(tbl: string): string {
  if (tbl === "run_summaries") return "runs";
  if (tbl === "task_labels") return "labels";
  if (tbl === "task_builds_on" || tbl === "batch_cards" || tbl === "batches") return "tasks";
  if (tbl === "repos" || tbl === "clients") return "projects";
  return tbl;
}
