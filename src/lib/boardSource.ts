// HT-153: where the board on a phone reads from (design/pwa-2/README.md, *The desktop app on the web*, step 1: B1 and B2).
// The screens (components/phone/PhoneBoard.tsx, PhoneCardPage.tsx) know only what is here: the projects, a project's
// board (its columns with their cards) and a card's page. One source reads them from the computer, with reads the phone
// may already make (dispatch.rs's ALLOWED: list_projects, get_team, list_tasks, get_task, item_id, list_runs, live_runs,
// list_comments); nothing here writes. HT-138: a project shared with a Hersir Cloud workspace has the second source, on
// app.hersir.dev: while its board or a card of it shows there (#/ws/<id>/board, #/ws/<id>/card/<KEY-n>), the web build's
// cloud adapter answers these same reads from the workspace's rows (src/web/teams/cloud.ts), so the phone's screens and
// the desktop's board read a shared project without a second copy of their reads.
import { getTask, getTeam, itemId, listComments, listProjects, listRuns, listTasks, liveRuns } from "../api";
import type { Comment, LiveRun, Member, Project, Run, RunOutcome, Task } from "../types";

/** A project the board can show. `teamId`: the team whose columns its cards are on (null: the first team's). */
export type BoardProject = { id: string; key: string; name: string; teamId: string | null; openCards: number; active: boolean; updatedAt: number };

/** An agent at work on a card now: its name ("" while it isn't known) and since when (ms; null while it isn't known). */
export type Working = { agent: string; sinceMs: number | null };

/** A card on the board: its id, its title, the agent at work on it, and whether it is on hold for you. */
export type BoardCard = { id: string; identifier: string; title: string; working: Working | null; onHold: boolean };

/** A column, with its cards in the board's order. */
export type BoardColumn = { id: string; name: string; category: string; cards: BoardCard[] };

/** A project's board: its columns in order. */
export type Board = { project: BoardProject; columns: BoardColumn[] };

/** How a run went, for the dot before it: live while it works, success, danger, or off (stopped, asked, no colour of its own). */
export type RunResult = "live" | "success" | "danger" | "off";

/** One run on a card: who, when it started and ended (ms; null while it works), and how it went. */
export type CardRun = { id: string; agent: string; startedMs: number; endedMs: number | null; running: boolean; result: RunResult; outcome: string };

/** One comment on a card: who wrote it, when (ms) and its text (Markdown). */
export type CardComment = { id: string; author: string; at: number; bodyMd: string };

/** A card's page: its id, title, column, agent and priority (0 none, 1 urgent … 4 low), the agent at work on it now, its
 *  text, its runs (newest first) and its comments (oldest first). `agent`: who works on it now, else its assignee, else
 *  who ran on it last; null for nobody. */
export type CardPage = {
  id: string; identifier: string; title: string; projectId: string | null; column: string; agent: string | null; priority: number;
  working: Working | null; onHold: boolean; descriptionMd: string; runs: CardRun[]; comments: CardComment[];
};

/** Where a board reads from. */
export type BoardSource = {
  projects(): Promise<BoardProject[]>;
  board(project: BoardProject): Promise<Board>;
  card(id: string): Promise<CardPage>;
};

/** A card's identifier as written (GA-12), not its internal id. */
const IDENTIFIER = /^[A-Za-z][A-Za-z0-9]*-\d+$/;

const bySortKey = (a: { sortKey: string }, b: { sortKey: string }) => (a.sortKey < b.sortKey ? -1 : a.sortKey > b.sortKey ? 1 : 0);

/** A call that throws when made fails as its promise. */
function call<T>(f: () => Promise<T>): Promise<T> {
  try { return f(); } catch (e) { return Promise.reject(e); }
}

const projectOf = (p: Project): BoardProject => ({
  id: p.id, key: p.key, name: p.name, teamId: p.teamId ?? null, openCards: p.openTasks, active: p.status === "active", updatedAt: p.updatedAt,
});

/** A card on hold that waits for you: not one whose question is with the Chief or a Coordinator. */
const holdsForYou = (t: Pick<Task, "hold" | "withLead">): boolean => !!t.hold && !t.withLead;

/** The runs going now on `cards`, each with its agent and its start. `names`: the agents' names by id, for a run not read. */
async function workingOn(cards: readonly { id: string }[], names: ReadonlyMap<string, string>): Promise<Map<string, Working>> {
  const live: LiveRun[] = await call(liveRuns).catch((): LiveRun[] => []);
  const ids = new Set(cards.map((c) => c.id));
  const mine = live.filter((l) => ids.has(l.taskId));
  const rows = await Promise.all(mine.map(async (l): Promise<[string, Working]> => {
    const r = await call(() => listRuns(l.taskId)).then((rs) => rs.find((x) => x.id === l.runId)).catch(() => undefined);
    return [l.taskId, { agent: r?.agentName ?? names.get(l.agentId) ?? "", sinceMs: r ? r.startedAt ?? r.createdAt : null }];
  }));
  return new Map(rows);
}

/** How a run went: live while it works, then as the desktop's run badge says (lib/runs.ts badgeOf), in its own words. */
function resultOf(r: Run): { result: RunResult; outcome: string } {
  if (r.status === "running" || r.status === "queued") return { result: "live", outcome: "" };
  if (r.status === "cancelled") return { result: "off", outcome: "stopped" };
  if (r.status === "timed_out") return { result: "danger", outcome: "hit a limit" };
  const outcome: Partial<Record<RunOutcome, [RunResult, string]>> = {
    ready_for_testing: ["success", "ready for testing"], qa_pass: ["success", "QA passed"], qa_fail: ["danger", "QA failed"],
    // gold is for what needs you now: a run that asked once has the ring (the card's own line says when it is on hold)
    needs_decision: ["off", "asked for a decision"], deployed: ["success", "deployed"], no_result: ["danger", "ended without a result"],
    error: ["danger", "failed"],
  };
  const o = r.outcome ? outcome[r.outcome] : undefined;
  if (o) return { result: o[0], outcome: o[1] };
  if (r.status === "failed") return { result: "danger", outcome: "failed" };
  return { result: "success", outcome: "done" };
}

const runOf = (r: Run): CardRun => ({
  id: r.id, agent: r.agentName, startedMs: r.startedAt ?? r.createdAt, endedMs: r.endedAt ?? null,
  running: r.status === "running" || r.status === "queued", ...resultOf(r),
});

const commentOf = (c: Comment): CardComment => ({ id: c.id, author: c.authorName, at: c.createdAt, bodyMd: c.bodyMd });

/** The board on the computer this phone works with, over the end-to-end encrypted session. */
export const computerSource: BoardSource = {
  async projects() {
    return (await listProjects()).map(projectOf);
  },

  async board(project) {
    const [team, tasks] = await Promise.all([getTeam(project.teamId), listTasks({ projectId: project.id })]);
    const names = new Map(team.members.map((m: Member) => [m.actorId, m.name]));
    const mine = tasks.filter((t) => t.projectId === project.id && !t.archivedAt);
    const working = await workingOn(mine, names);
    const columns = [...team.states].sort(bySortKey).map((s): BoardColumn => ({
      id: s.id, name: s.name, category: s.category,
      cards: mine.filter((t) => t.stateId === s.id).sort(bySortKey).map((t) => ({
        id: t.id, identifier: t.identifier, title: t.title, working: working.get(t.id) ?? null, onHold: holdsForYou(t),
      })),
    }));
    return { project, columns };
  },

  async card(id) {
    const t = await (IDENTIFIER.test(id) ? itemId("task", id) : Promise.resolve(id)).then(getTask);
    const [runs, comments, live] = await Promise.all([
      listRuns(t.id), listComments(t.id), call(liveRuns).catch((): LiveRun[] => []),
    ]);
    const now = live.find((l) => l.taskId === t.id);
    const nowRun = now ? runs.find((r) => r.id === now.runId) : undefined;
    const working: Working | null = now ? { agent: nowRun?.agentName ?? "", sinceMs: nowRun ? nowRun.startedAt ?? nowRun.createdAt : null } : null;
    const newest = [...runs].sort((a, b) => (b.startedAt ?? b.createdAt) - (a.startedAt ?? a.createdAt));
    const agent = working?.agent || t.assigneeName || newest[0]?.agentName || null;
    return {
      id: t.id, identifier: t.identifier, title: t.title, projectId: t.projectId ?? null, column: t.stateName, agent, priority: t.priority,
      working, onHold: holdsForYou(t), descriptionMd: t.descriptionMd ?? "",
      runs: newest.map(runOf), comments: [...comments].sort((a, b) => a.createdAt - b.createdAt).map(commentOf),
    };
  },
};

/** The source a project's board reads from: the computer's, through `invoke`. HT-138: on a workspace's board on
 *  app.hersir.dev, Hersir Cloud answers the same calls (src/web/teams/cloud.ts). */
export function sourceFor(_project?: BoardProject | null): BoardSource {
  return computerSource;
}

/** The projects the board can show. */
export const listBoardProjects = (): Promise<BoardProject[]> => sourceFor().projects();

/** A project's board: its columns, each with its cards. */
export const getBoard = (project: BoardProject): Promise<Board> => sourceFor(project).board(project);

/** A card's page; `id` is its identifier (HT-131) or its internal id. */
export const getCard = (id: string): Promise<CardPage> => sourceFor().card(id);
