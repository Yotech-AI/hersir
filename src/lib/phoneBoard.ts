// HT-153 (design/pwa-2/README.md, *The screens* → "The board is read-only first"; Figma Giz-AI B1 and B2): what the board
// and a card's page say on a phone (components/phone/PhoneBoard.tsx, PhoneCardPage.tsx). Pure, so it is tested.
import type { BoardColumn, BoardProject, CardRun, Working } from "./boardSource";
import { waitedFor } from "./waiting";

/** B1's one line, over the Places bar. */
export const READ_ONLY_LINE = "Read-only on the phone. Ask the Chief to move or change a card.";

/** The project picker's title, and its list's name. */
export const PROJECTS_TITLE = "Projects";

/** The board's top bar while no project is known yet. */
export const NO_PROJECT = "Board";

/** B2's labels, each before its value. */
export const COLUMN_LABEL = "Column";
export const AGENT_LABEL = "Agent";
export const PRIORITY_LABEL = "Priority";

/** B2's sections. */
export const DESCRIPTION_HEAD = "Description";
export const RUNS_HEAD = "Runs";
export const COMMENTS_HEAD = "Comments";

/** A card's priority by its number: 0 none, 1 urgent … 4 low. */
const PRIORITIES = ["None", "Urgent", "High", "Medium", "Low"];
export const priorityName = (p: number): string => PRIORITIES[p] ?? "None";

/** The Agent row's value: who, or None. */
export const agentName = (name: string | null | undefined): string => name?.trim() || "None";

/** The text box's hint at the foot of a card's page: "Ask the Chief about HT-131". */
export const askAbout = (identifier: string): string => `Ask the Chief about ${identifier}`;

/** What the text box sends to the chat: the card named, then what was typed: "About HT-131: why is this on hold?". */
export const aboutCard = (identifier: string, text: string): string => `About ${identifier}: ${text.trim()}`;

/** How long ago, in a row: "just now", "12 min ago", "1 h ago", "yesterday", "3 days ago". */
export function ago(at: number, now = Date.now()): string {
  const w = waitedFor(at, now);
  if (w === "just now") return w;
  if (w === "1 day") return "yesterday";
  return `${w} ago`;
}

/** An agent at work on a card: "Frontend is working · 12 min"; its name not known yet, "An agent is working"; its start not
 *  known yet, without the time. */
export function workingLine(w: Working, now = Date.now()): string {
  const who = `${w.agent.trim() || "An agent"} is working`;
  return w.sinceMs === null ? who : `${who} · ${waitedFor(w.sinceMs, now)}`;
}

/** A card on hold for you, in a row and on its page. */
export const ON_HOLD = "On hold";

/** A run's row: "Frontend · started 12 min ago" while it works, "Frontend · yesterday · ready for testing" once it ended. */
export function runLine(r: CardRun, now = Date.now()): string {
  const who = r.agent.trim() || "An agent";
  if (r.running) return `${who} · started ${ago(r.startedMs, now)}`;
  return [who, ago(r.endedMs ?? r.startedMs, now), r.outcome].filter(Boolean).join(" · ");
}

/** A comment's first line: "QA · 1 h ago". */
export const commentHead = (author: string, at: number, now = Date.now()): string => `${author.trim() || "Someone"} · ${ago(at, now)}`;

/** No runs, no comments, no text, said in their section. */
export const NO_RUNS = "No runs yet.";
export const NO_COMMENTS = "No comments yet.";
export const NO_DESCRIPTION = "No description.";

/** A column without cards. */
export const emptyColumn = (name: string): string => `No cards in ${name}.`;

/** No projects on the computer. `host`: its name. */
export const noProjects = (host: string | null | undefined): string => `No projects on ${host?.trim() || "your computer"} yet.`;

/** The picker's second line under a project: "4 open cards", "1 open card", "No open cards". */
export const openCards = (n: number): string => (n === 0 ? "No open cards" : n === 1 ? "1 open card" : `${n} open cards`);

/** The column a board opens at: `kept` when it is one of them (the one shown last), else the first one an agent works in,
 *  else the first that is started with cards, else the first with cards, else the first. Null without columns. */
export function firstColumn(columns: readonly BoardColumn[], kept?: string | null): string | null {
  if (kept && columns.some((c) => c.id === kept)) return kept;
  const pick = columns.find((c) => c.cards.some((t) => t.working))
    ?? columns.find((c) => c.category === "started" && c.cards.length > 0)
    ?? columns.find((c) => c.cards.length > 0)
    ?? columns[0];
  return pick?.id ?? null;
}

/** The projects in the picker: the active ones, newest work first, and `current` among them when it isn't active; every
 *  project when none is active. */
export function pickerProjects(all: readonly BoardProject[], current?: string | null): BoardProject[] {
  const active = all.filter((p) => p.active || p.id === current);
  return [...(active.length ? active : all)].sort((a, b) => b.updatedAt - a.updatedAt);
}

/** The project a board opens at: `wanted` (the address's, or the one shown last) when it is there, else the first of the
 *  picker's. Null without projects. */
export function firstProject(all: readonly BoardProject[], wanted?: string | null): BoardProject | null {
  return (wanted ? all.find((p) => p.id === wanted) : undefined) ?? pickerProjects(all)[0] ?? null;
}
