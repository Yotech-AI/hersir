// HT-29: the two blocks under a Chief answer (design/chief-cockpit → Cards made, Pull request rows; Figma frames 01 and 24,
// the sheet "Pull request card · states"). Pure, so it is tested.
// - Cards made: create_task calls that follow each other in one answer, in one project, fold into one block ("24 cards made
//   in shop-web"); up to three stay one line ("2 cards made in shop-api · API-41, API-42"). One call stays a tool card.
// - Pull requests: a row per pull request of the cards the answer links, at most five, then "and N more".
// - HT-23: a card made with a pick (a request on another model, `runsOn`) is a line of its own too, and the line ends with the
//   pick: "SITE-51 made in website · Pricing page with three plans · Opus 5.5 · High, this card only".
import { isHersirTool, toolName } from "./chat";
import type { ChatMessage, PullRow, RunsOn, Task } from "../types";

/** A card one create_task call made, as its result said (`task_done` in src-tauri/src/tools/write.rs). */
export type MadeCard = {
  id: string; identifier: string; title: string; column: string; buildsOn: string[]; project?: string;
  /** HT-23: the card's own pick, when it was made from a request on another model. */
  runsOn?: RunsOn;
};

/** What an answer's messages show, in order: a message as it is, or a run of create_task calls folded into one block. */
export type AnswerPart = { kind: "message"; m: ChatMessage } | { kind: "made"; key: string; cards: MadeCard[] };

/** Up to this many cards made stay one line; more make the block. */
export const MADE_LINE_MAX = 3;
/** The rows the block shows before Show all. */
export const MADE_SHOWN = 6;
/** The pull request rows shown before "and N more". */
export const PULLS_SHOWN = 5;

function parse(text: unknown): Record<string, unknown> | null {
  if (typeof text !== "string") return null;
  try { const v = JSON.parse(text); return v && typeof v === "object" ? v : null; } catch { return null; }
}

/** The card a create_task call made, when the call is one of Hersir's create_task and ended without an error; else null. */
export function madeCard(m: ChatMessage): MadeCard | null {
  const raw = m.toolName ?? "";
  if (m.role !== "tool" || !isHersirTool(raw) || toolName(raw) !== "create_task") return null;
  const t = (m.tool ?? {}) as { input?: unknown; result?: unknown; isError?: boolean };
  if (t.result === undefined || t.isError) return null;
  const task = parse(t.result)?.task as Record<string, unknown> | undefined;
  if (!task || typeof task.id !== "string" || typeof task.identifier !== "string") return null;
  const input = (t.input && typeof t.input === "object" ? t.input : {}) as Record<string, unknown>;
  return {
    id: task.id, identifier: task.identifier, title: typeof task.title === "string" ? task.title : "",
    column: typeof task.column === "string" ? task.column : "",
    buildsOn: Array.isArray(task.builds_on) ? task.builds_on.filter((x): x is string => typeof x === "string") : [],
    project: typeof input.project === "string" && input.project ? input.project : undefined,
    ...(runsOnOf(task.runs_on) ? { runsOn: runsOnOf(task.runs_on)! } : {}),
  };
}

/** A line as a tool's result has it (`{cli, model, effort}`), else undefined. */
function runsOnOf(v: unknown): RunsOn | undefined {
  if (!v || typeof v !== "object") return undefined;
  const r = v as Record<string, unknown>;
  if (typeof r.cli !== "string") return undefined;
  const text = (x: unknown) => (typeof x === "string" && x ? x : null);
  return { cli: r.cli, model: text(r.model), effort: text(r.effort) };
}

/** Whether two cards were made on the same pick (or both on none). */
const samePick = (a: MadeCard, b: MadeCard) => JSON.stringify(a.runsOn ?? null) === JSON.stringify(b.runsOn ?? null);

/** A card's project key, from its identifier: "WEB-52" → "WEB". */
export const keyOf = (identifier: string) => identifier.slice(0, Math.max(0, identifier.lastIndexOf("-"))).toUpperCase();

/** An answer's messages with each run of two or more create_task calls that follow each other, in one project, folded.
 *  HT-23: a run of cards made with the same pick folds from one card on, so its line can say the pick; a run doesn't mix
 *  picks. */
export function foldCardsMade(items: readonly ChatMessage[]): AnswerPart[] {
  const out: AnswerPart[] = [];
  let run: { m: ChatMessage; c: MadeCard }[] = [];
  const flush = () => {
    if (run.length >= 2 || run[0]?.c.runsOn) out.push({ kind: "made", key: run[0]!.m.id, cards: run.map((r) => r.c) });
    else run.forEach((r) => out.push({ kind: "message", m: r.m }));
    run = [];
  };
  for (const m of items) {
    const c = madeCard(m);
    if (c && run.length && (keyOf(run[0]!.c.identifier) !== keyOf(c.identifier) || !samePick(run[0]!.c, c))) flush();
    if (c) { run.push({ m, c }); continue; }
    flush();
    out.push({ kind: "message", m });
  }
  flush();
  return out;
}

/** HT-23: "SITE-51 made in website": one card made with a pick. */
export const madeOne = (identifier: string, project: string) => `${identifier} made in ${project}`;
/** "24 cards made in shop-web". */
export const madeTitle = (n: number, project: string) => `${n} ${n === 1 ? "card" : "cards"} made in ${project}`;
/** "Show all 24". */
export const showAll = (n: number) => `Show all ${n}`;
/** "3 run at once": how many runs Hersir starts at the same time (Settings → Runs). */
export const runAtOnce = (n: number) => `${n} run at once`;
/** "after WEB-52, WEB-54": the cards a card builds on. */
export const afterCards = (ids: readonly string[]) => `after ${ids.join(", ")}`;

/** The columns' kinds, the furthest along first: the head counts them in this order. */
const ALONG = ["done", "deploy", "review", "testing", "in_progress", "ready", "backlog", "cancelled"];

/** The head's quieter line: "3 running · 3 in To do · 18 in Backlog". A running card counts as running only; a card not
 *  known (yet) isn't counted. Columns go furthest along first, then by name. */
export function madeCounts(cards: readonly MadeCard[], now: ReadonlyMap<string, Task>, running: ReadonlySet<string>): string {
  let live = 0;
  const cols = new Map<string, { n: number; rank: number }>();
  for (const c of cards) {
    if (running.has(c.id)) { live++; continue; }
    const t = now.get(c.id);
    const name = t?.stateName ?? c.column;
    if (!name) continue;
    const rank = t ? ALONG.indexOf(t.stateCategory) : ALONG.length;
    const was = cols.get(name);
    cols.set(name, { n: (was?.n ?? 0) + 1, rank: Math.min(was?.rank ?? Infinity, rank < 0 ? ALONG.length : rank) });
  }
  const parts = [...cols].sort(([a, x], [b, y]) => x.rank - y.rank || a.localeCompare(b)).map(([name, { n }]) => `${n} in ${name}`);
  return [...(live ? [`${live} running`] : []), ...parts].join(" · ");
}

/** What the row says after its branches: the checks while they run or once they failed (an open or draft pull request
 *  only), else QA's verdict ("QA passed", "QA failed"); null when there is neither. */
export function pullStanding(r: Pick<PullRow, "state" | "checks" | "qa">): { text: string; kind: "running" | "failed" | "passed" } | null {
  const open = r.state === "open" || r.state === "draft";
  if (open && r.checks === "running") return { text: "Checks running", kind: "running" };
  if (open && r.checks === "failed") return { text: "Checks failed", kind: "failed" };
  if (r.qa === "passed") return { text: "QA passed", kind: "passed" };
  if (r.qa === "failed") return { text: "QA failed", kind: "failed" };
  return null;
}

/** "6 files", "1 file". */
export const filesLabel = (n: number) => `${n} ${n === 1 ? "file" : "files"}`;

/** HT-84: in a pull request's row, when it has conflicts with its base (`conflicts`), in the failed colour. */
export const CONFLICTS = "Conflicts";

/** HT-84: a part of the main chat's merged line ("HT Coordinator merged HT-61 · #459"): text, the card's identifier (a
 *  card chip) or the pull request's number (a link). */
export type MergedPart = { kind: "text" | "card" | "pull"; text: string };

/** HT-84: the merged line's text cut into its parts: the first `identifier` as the card, the last `#number` as the pull
 *  request; the rest as text. What isn't in the text stays text. */
export function mergedParts(text: string, identifier?: string | null, number?: number | null): MergedPart[] {
  const marks: { at: number; len: number; kind: "card" | "pull" }[] = [];
  const card = identifier ? text.indexOf(identifier) : -1;
  if (card >= 0) marks.push({ at: card, len: identifier!.length, kind: "card" });
  const num = number != null ? `#${number}` : "";
  const pull = num ? text.lastIndexOf(num) : -1;
  if (pull >= 0 && (card < 0 || pull >= card + identifier!.length)) marks.push({ at: pull, len: num.length, kind: "pull" });
  const out: MergedPart[] = [];
  let from = 0;
  for (const m of marks.sort((a, b) => a.at - b.at)) {
    if (m.at > from) out.push({ kind: "text", text: text.slice(from, m.at) });
    out.push({ kind: m.kind, text: text.slice(m.at, m.at + m.len) });
    from = m.at + m.len;
  }
  if (from < text.length) out.push({ kind: "text", text: text.slice(from) });
  return out;
}
