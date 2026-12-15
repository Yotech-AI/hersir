// HT-114: where Send back sends a card in Review, for both Send back buttons (Waiting for you's review rows and the card
// beside the chat). Not the team's first work column: the column of the card's last building run, assigned to that run's
// agent. A backend or frontend card goes to In progress with its builder, a research card to Research with its R&D agent,
// a design card to Design.
// - A building run: a run of an agent whose role builds (not QA, the Chief, a Coordinator or DevOps, as workflow.rs's
//   `allowed` has it) while the card was in a work column (category in_progress: Research, Design, In progress). The card's
//   column during a run comes from its moves in the change log (task_activity), by name, as QA's fail finds where a card
//   came from (workflow.rs `came_from`): the first work column it was in between the run's start and its end, so a card
//   that the run's start moved out of To do counts, and the move its result made at the end doesn't. A column renamed
//   since (its old name no longer on the board) falls back to the work column the run's agent is on now.
// - Its agent active on the team: the card is assigned to it. Paused, or no longer on the team: the card goes to the same
//   column and Send back assigns no one.
// - No building run: Send back doesn't guess; nothing is posted or moved, and it says NO_BUILDER_RUN under the button.
// Your comment is posted first, then the agent is assigned (while the card is still in Review, so no other agent of the
// column takes it first), then the card moves to the bottom of the column.
import { addComment, getProject, getTask, getTeam, listRuns, listTasks, moveTask, taskActivity, updateTask } from "../api";
import type { ChangeEntry, Run, Task, Team, WorkflowState } from "../types";
import { keyBetween } from "./sortKey";

/** Said under Send back when the card has no building run: it isn't sent back anywhere. */
export const NO_BUILDER_RUN = "This card has no builder's run yet; move it with Move to.";

/** The roles whose runs don't build a card (workflow.rs `allowed`): QA, the Chief, a Coordinator and DevOps. */
const NOT_BUILDING = new Set(["qa", "lead", "coordinator", "devops"]);

/** Where Send back sends a card. */
export type SendBackTo = {
  /** The work column of the card's last building run. */
  column: WorkflowState;
  /** That run's agent, by name. */
  agentName: string;
  /** Its id when it is active on the team: the card is assigned to it. Null when it is paused or gone. */
  agentId: string | null;
  /** Why no one is assigned: the agent is paused, or no longer on the team. Null when it is assigned. */
  off: "paused" | "gone" | null;
};

type Move = { at: number; from: string; to: string };

/** The card's moves from one column to another, oldest first, from its change log. */
function movesOf(activity: readonly ChangeEntry[]): Move[] {
  const moves: Move[] = [];
  for (const e of activity) {
    if (e.table !== "tasks") continue;
    const column = (e.diff as { column?: unknown } | null)?.column;
    if (Array.isArray(column) && column.length === 2 && typeof column[0] === "string" && typeof column[1] === "string") {
      moves.push({ at: e.at, from: column[0], to: column[1] });
    }
  }
  return moves.sort((a, b) => a.at - b.at);
}

/** The names of the columns the card was in from `start` to `end` (null: still running), in order. */
function columnsDuring(moves: readonly Move[], now: string, start: number, end: number | null): string[] {
  let at = moves.length ? moves[0]!.from : now;
  const seen: string[] = [];
  for (const m of moves) {
    if (m.at <= start) at = m.to;
    else if (end == null || m.at <= end) seen.push(m.to);
  }
  return [at, ...seen];
}

/** Where Send back sends the card: the column of its last building run, to that run's agent when it is active. `runs`:
 *  the card's runs (listRuns); `activity`: its change log (taskActivity); `column`: the name of the column it is in now;
 *  `team`: its project's team. Null when it has no building run. */
export function sendBackTo(runs: readonly Run[], activity: readonly ChangeEntry[], column: string, team: Team): SendBackTo | null {
  const moves = movesOf(activity);
  const byName = new Map(team.states.map((s) => [s.name, s]));
  const work = (s: WorkflowState | undefined): s is WorkflowState => s?.category === "in_progress";
  const sorted = [...team.states].sort((a, b) => (a.sortKey < b.sortKey ? -1 : a.sortKey > b.sortKey ? 1 : 0));
  const newestFirst = [...runs].sort((a, b) => b.createdAt - a.createdAt);
  for (const run of newestFirst) {
    const member = team.members.find((m) => m.actorId === run.agentId && m.kind === "agent");
    const role = run.roleKey ?? member?.roleKey ?? "";
    if (NOT_BUILDING.has(role)) continue;
    const during = columnsDuring(moves, column, run.startedAt ?? run.createdAt, run.endedAt ?? null);
    let to = during.map((name) => byName.get(name)).find(work);
    // a column renamed since: its old name isn't on the board any more, so the column its agent works in now
    if (!to && during.some((name) => !byName.has(name))) to = sorted.find((s) => work(s) && (s.agentIds ?? []).includes(run.agentId));
    if (!to) continue;
    if (!member) return { column: to, agentName: run.agentName, agentId: null, off: "gone" };
    if (member.status !== "active") return { column: to, agentName: member.name, agentId: null, off: "paused" };
    return { column: to, agentName: member.name, agentId: member.actorId, off: null };
  }
  return null;
}

/** Why Send back assigns no one, after the column: "Backend Agent is paused, so no one is assigned." */
function noOne(to: SendBackTo): string {
  return `${to.agentName} ${to.off === "paused" ? "is paused" : "is no longer on the team"}, so no one is assigned.`;
}

/** The text box's placeholder: "What should change? The card goes back to In progress, to Backend Agent, with your comment."
 *  `to` not read yet (or none): the builder, unnamed; Send back reads it again when pressed. */
export function sendBackPlaceholder(to: SendBackTo | null | undefined): string {
  if (!to) return "What should change? The card goes back to its builder with your comment.";
  return to.agentId
    ? `What should change? The card goes back to ${to.column.name}, to ${to.agentName}, with your comment.`
    : `What should change? The card goes back to ${to.column.name} with your comment. ${noOne(to)}`;
}

/** Send back's title: "Back to In progress, to Backend Agent, with your comment". `to` undefined: not read yet; null: no
 *  building run. */
export function sendBackTitle(to: SendBackTo | null | undefined): string {
  if (to === undefined) return "Back to its builder with your comment";
  if (to === null) return NO_BUILDER_RUN;
  return to.agentId ? `Back to ${to.column.name}, to ${to.agentName}, with your comment` : `Back to ${to.column.name} with your comment. ${noOne(to)}`;
}

/** The card and where Send back sends it, from its runs, its change log and its team. */
async function read(cardId: string): Promise<{ task: Task; to: SendBackTo | null }> {
  const task = await getTask(cardId);
  const [runs, activity, project] = await Promise.all([listRuns(cardId), taskActivity(cardId), task.projectId ? getProject(task.projectId) : null]);
  const team = await getTeam(project?.teamId ?? null);
  return { task, to: sendBackTo(runs, activity, task.stateName, team) };
}

/** Where Send back sends a card, read now: for Send back's title before it is pressed. */
export async function loadSendBack(cardId: string): Promise<SendBackTo | null> {
  return (await read(cardId)).to;
}

/** After your comment is posted: the card to `to`'s agent (when one is assigned), then to the bottom of `to`'s column. */
async function moveBack(task: Pick<Task, "id" | "projectId" | "assigneeId">, to: SendBackTo): Promise<void> {
  if (to.agentId && to.agentId !== task.assigneeId) await updateTask(task.id, { assigneeId: to.agentId });
  const others = (await listTasks({ projectId: task.projectId ?? undefined })).filter((t) => t.stateId === to.column.id && t.id !== task.id);
  await moveTask(task.id, to.column.id, keyBetween(others.map((t) => t.sortKey).sort().pop() ?? null, null));
}

/** Send back, for both buttons: reads where the card goes now, then posts your comment (`posted` is called once it is),
 *  then the assignee and the move. With no building run it throws NO_BUILDER_RUN and posts nothing. */
export async function sendBack(cardId: string, comment: string, posted?: () => void): Promise<SendBackTo> {
  const { task, to } = await read(cardId);
  if (!to) throw new Error(NO_BUILDER_RUN);
  await addComment(cardId, comment);
  posted?.();
  await moveBack(task, to);
  return to;
}
