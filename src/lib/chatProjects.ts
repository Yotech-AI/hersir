// HT-26: the words and lists of the Projects tab beside the chat (components/chat/ChatProjects.tsx; Figma frames 02 and 03).
// Pure, so tests can give them any state.
import type { Member, ProjectStatus, RunEvent, Task, WorkflowState } from "../types";
import { formatTokens } from "./runs";
import { isRunning, quietText, runningFor } from "./statusBar";

/** The columns whose cards a project block lists as at work: In progress and Testing, as the board has them. */
export const ACTIVE_CATEGORIES = ["in_progress", "testing"] as const;
/** In a block, after the active cards: those waiting in Review. */
export const REVIEW_CATEGORY = "review";

/** A block's cards: the project's cards in In progress and Testing (the board's order: column, then place in it), then
 *  those in Review. Archived cards are never on the board. */
export function blockCards(tasks: Task[], projectId: string, columnOrder: (stateId: string) => number = () => 0): Task[] {
  const mine = tasks.filter((t) => t.projectId === projectId && !(t as { archivedAt?: number | null }).archivedAt);
  const rank = (t: Task) => (t.stateCategory === REVIEW_CATEGORY ? 1 : 0);
  return mine.filter((t) => (ACTIVE_CATEGORIES as readonly string[]).includes(t.stateCategory) || t.stateCategory === REVIEW_CATEGORY)
    .sort((a, b) => rank(a) - rank(b) || columnOrder(a.stateId) - columnOrder(b.stateId) || (a.sortKey < b.sortKey ? -1 : a.sortKey > b.sortKey ? 1 : 0));
}

/** The board's column order for blockCards: a column's place among its team's columns (by their sort key, as the board
 *  draws them); a column whose team isn't known yet goes by its kind: In progress, Testing, then Review. */
export function boardColumnOrder(states: WorkflowState[], tasks: Task[]): (stateId: string) => number {
  const place = new Map([...states].sort((a, b) => (a.sortKey < b.sortKey ? -1 : a.sortKey > b.sortKey ? 1 : 0)).map((st, i) => [st.id, i]));
  const kinds: string[] = [...ACTIVE_CATEGORIES, REVIEW_CATEGORY];
  const kindOf = new Map(tasks.map((t) => [t.stateId, t.stateCategory]));
  return (stateId) => place.get(stateId) ?? 100_000 + Math.max(0, kinds.indexOf(kindOf.get(stateId) ?? ""));
}

/** The block's state line: "working · 10 min" while it runs, else the status bar's words ("2 to review", "idle", …). */
export function blockState(s: ProjectStatus, now: number): string {
  if (isRunning(s)) return s.sinceMs != null ? `${s.state} · ${runningFor(s.sinceMs, now)}` : s.state;
  if (s.state === "asks") return "asks you";
  return quietText(s, now);
}

/** An idle block's one line: "4 cards in Backlog · nothing in progress", or "Nothing in progress" with none waiting. */
export function idleLine(tasks: Task[], projectId: string): string {
  const backlog = tasks.filter((t) => t.projectId === projectId && t.stateCategory === "backlog");
  if (!backlog.length) return "Nothing in progress";
  const n = backlog.length === 1 ? "1 card" : `${backlog.length} cards`;
  return `${n} in ${backlog[0].stateName} · nothing in progress`;
}

const ROLE_BADGE: Record<string, string> = { frontend: "FE", backend: "BE", qa: "QA", devops: "DO", design: "DE", lead: "CH" };

/** An agent's two letters: by its role (FE, BE, QA, DO, DE; CH for the Chief), else the first letters of its name without
 *  "Agent" ("Docs Writer" DW, "Translator" TR). */
export function agentBadge(name: string | null | undefined, role?: string | null): string {
  const byRole = role ? ROLE_BADGE[role] : undefined;
  if (byRole) return byRole;
  const words = (name ?? "").replace(/\bagent\b/gi, "").replace(/\d+/g, "").trim().split(/\s+/).filter(Boolean);
  const byName = words.length && ROLE_BADGE[words[0].toLowerCase()];
  if (byName) return byName;
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return (words[0] ?? "").slice(0, 2).toUpperCase() || "?";
}

/** A step in a run's log: a tool the agent used ("Edit: src/components/Header.tsx"), or its own words. */
export type Step = { at: number | null; kind: "tool" | "text"; text: string };

/** The step an event makes, or null for one the log doesn't show. The agent's words lose its result line. */
export function stepOf(e: RunEvent, at: number | null): Step | null {
  if (e.kind === "tool_use") return { at, kind: "tool", text: e.summary ? `${e.name}: ${e.summary}` : e.name };
  if (e.kind === "text") {
    const t = e.text.replace(/^(?:HERSIR|GIZAI)_RESULT:.*$/gm, "").trim();
    return t ? { at, kind: "text", text: t } : null;
  }
  return null;
}

/** "09:52:07": a step's time, on this computer's clock. */
export const stepTime = (at: number) => new Date(at).toLocaleTimeString("en-GB", { hour12: false });

/** The newest step's quiet line: "Frontend Agent · WEB-41 · Edit: src/components/Header.tsx". */
export const newestLine = (agent: string, card: string, step: string) => [agent, card, step].filter(Boolean).join(" · ");

/** "WEB-41 · Frontend Agent · run 1 · 84k tokens": the foot of an opened block. */
export function runFoot(card: string, agent: string | null, run: number, tokens: number): string {
  return [card, agent ?? "", run > 0 ? `run ${run}` : "", tokens > 0 ? `${formatTokens(tokens)} tokens` : ""].filter(Boolean).join(" · ");
}

/** A span of time: "38 min", "1 h 42 min", "2 h". */
export function spanText(ms: number): string {
  const min = Math.floor(Math.max(0, ms) / 60_000);
  if (min < 60) return `${min} min`;
  const h = Math.floor(min / 60), m = min % 60;
  return m ? `${h} h ${m} min` : `${h} h`;
}

/** The tab's foot: "Today 1 h 42 min · 1.2M tokens". */
export const todayText = (timeMs: number, tokens: number) => `Today ${spanText(timeMs)} · ${formatTokens(tokens)} tokens`;

/** Midnight of today on this computer, and of tomorrow: the stretch the foot counts. */
export function todayRange(now = Date.now()): { since: number; until: number } {
  const d = new Date(now);
  d.setHours(0, 0, 0, 0);
  const since = d.getTime();
  d.setDate(d.getDate() + 1);
  return { since, until: d.getTime() };
}

/** The agent a card's row shows: the one running it now, else its assignee. */
export function rowAgent(t: Task, liveAgent: Member | null | undefined): { name: string; badge: string } | null {
  if (liveAgent) return { name: liveAgent.name, badge: agentBadge(liveAgent.name, liveAgent.roleKey) };
  if (t.assigneeName && t.assigneeKind === "agent") return { name: t.assigneeName, badge: agentBadge(t.assigneeName) };
  return null;
}
