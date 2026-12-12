// HT-30: the progress block under a Chief answer (Figma frame 27): what show_progress returned
// (src-tauri/src/tools/progress.rs), saved with the answer, so an old answer's block keeps the numbers of its moment and
// says "then" beside its time. Pure, so it is tested.
import { isHersirTool, toolName } from "./chat";
import { formatTokens } from "./runs";
import type { ChatMessage } from "../types";

export const SHOW_PROGRESS = "show_progress";

/** A column with cards, furthest along first. */
export type ProgressColumn = { name: string; category: string; cards: number };
/** A card an agent ran on at that moment. */
export type ProgressRun = { task: string; title: string; column: string; agent: string; role: string; step: string | null; minutes: number };
/** show_progress's result, as the block reads it. */
export type Progress = {
  project: { id?: string; key: string; name: string; color?: string | null };
  /** When it was taken (ms). */
  at: number;
  state: "working" | "testing" | "idle";
  /** Since the oldest run on its cards started; null while nothing runs. */
  minutes: number | null;
  cli: { kind: string; name: string } | null;
  model: string | null;
  effort: string | null;
  columns: ProgressColumn[];
  open: number;
  done: number;
  running: ProgressRun[];
  runningCount: number;
  tokensToday: number;
  sentBackToday: number;
  waiting: number;
};

/** An answer older than this shows "then" beside its time: its numbers are those of that moment. */
export const THEN_AFTER_MS = 10 * 60_000;

const str = (v: unknown): string => (typeof v === "string" ? v : "");
const num = (v: unknown): number => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const optStr = (v: unknown): string | null => (typeof v === "string" && v ? v : null);

function parse(text: unknown): Record<string, unknown> | null {
  if (typeof text !== "string") return null;
  try { const v = JSON.parse(text); return v && typeof v === "object" && !Array.isArray(v) ? v : null; } catch { return null; }
}

/** What a show_progress call returned, when the message is one of Hersir's show_progress calls that ended without an error
 *  and its result reads as one; else null (it shows as a tool card then). */
export function progressOf(m: ChatMessage): Progress | null {
  const raw = m.toolName ?? "";
  if (m.role !== "tool" || !isHersirTool(raw) || toolName(raw) !== SHOW_PROGRESS) return null;
  const t = (m.tool ?? {}) as { result?: unknown; isError?: boolean };
  if (t.result === undefined || t.isError) return null;
  const r = parse(t.result);
  const p = r?.project as Record<string, unknown> | undefined;
  if (!r || !p || typeof p.name !== "string" || !Array.isArray(r.columns)) return null;
  const columns: ProgressColumn[] = r.columns.flatMap((c) => {
    const o = (c && typeof c === "object" ? c : {}) as Record<string, unknown>;
    return typeof o.name === "string" && num(o.cards) > 0 ? [{ name: o.name, category: str(o.category), cards: num(o.cards) }] : [];
  });
  const running: ProgressRun[] = (Array.isArray(r.running) ? r.running : []).flatMap((x) => {
    const o = (x && typeof x === "object" ? x : {}) as Record<string, unknown>;
    return typeof o.task === "string" ? [{
      task: o.task, title: str(o.title), column: str(o.column), agent: str(o.agent), role: str(o.role), step: optStr(o.step), minutes: num(o.minutes),
    }] : [];
  });
  const cli = r.cli && typeof r.cli === "object" ? r.cli as Record<string, unknown> : null;
  const state = r.state === "working" || r.state === "testing" ? r.state : "idle";
  return {
    project: { id: optStr(p.id) ?? undefined, key: str(p.key), name: p.name, color: optStr(p.color) },
    at: num(r.at) || m.createdAt,
    state,
    minutes: typeof r.minutes === "number" ? r.minutes : null,
    cli: cli ? { kind: str(cli.kind), name: str(cli.name) } : null,
    model: optStr(r.model),
    effort: optStr(r.effort),
    columns,
    open: num(r.open),
    done: num(r.done),
    running,
    runningCount: Math.max(num(r.running_count), running.length),
    tokensToday: num(r.tokens_today),
    sentBackToday: num(r.sent_back_today),
    waiting: num(r.waiting),
  };
}

/** The cards the strip shows: every column's added up, the project's open and done cards. */
export const stripTotal = (p: Pick<Progress, "columns">) => p.columns.reduce((n, c) => n + c.cards, 0);

/** "12 min", "4 h", "4 h 12 min". */
export function duration(minutes: number): string {
  const m = Math.max(0, Math.floor(minutes));
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60), rest = m % 60;
  return rest ? `${h} h ${rest} min` : `${h} h`;
}

/** Whether the block is of an older answer: taken more than `THEN_AFTER_MS` before `now`. */
export const isThen = (at: number, now: number) => now - at > THEN_AFTER_MS;

/** The head's quieter part: "working · 4 h 12 min", "testing · 7 min", "idle"; with "then" beside the time on an old
 *  answer ("working · 4 h 12 min then", "idle then"). */
export function headState(p: Pick<Progress, "state" | "minutes">, then: boolean): string {
  const time = p.state !== "idle" && p.minutes != null ? ` · ${duration(p.minutes)}` : "";
  return `${p.state}${time}${then ? " then" : ""}`;
}

/** A model as people say it: "claude-opus-5-5" and "opus" read "Opus 5.5" and "Opus"; one Hersir doesn't know stays as it is. */
export function modelLabel(model: string | null | undefined): string {
  const m = (model ?? "").trim().replace(/\[[^\]]*\]$/, "");
  if (!m) return "";
  const named = /^(?:claude-)?(opus|sonnet|haiku|fable)(?:-(\d+)(?:[-.](\d{1,2}))?)?(?:-\d{6,})?$/i.exec(m);
  if (!named) return m;
  const [, family, major, minor] = named;
  const name = family![0]!.toUpperCase() + family!.slice(1).toLowerCase();
  return major ? `${name} ${major}${minor ? `.${minor}` : ""}` : name;
}

/** An effort level in a word: "high" reads "High", "xhigh" "Extra high". */
export function effortLabel(effort: string | null | undefined): string {
  const e = (effort ?? "").trim().toLowerCase();
  if (!e) return "";
  if (e === "xhigh") return "Extra high";
  return e[0]!.toUpperCase() + e.slice(1);
}

/** "Opus 5.5 · High": the runs' model and effort, either left out when unknown. */
export const modelText = (p: Pick<Progress, "model" | "effort">) => [modelLabel(p.model), effortLabel(p.effort)].filter(Boolean).join(" · ");

/** The letter in the CLI's badge: C for Claude Code, X for Codex, G for Gemini, else the first letter of its name. */
export function cliLetter(kind: string | null | undefined, name: string | null | undefined): string {
  if (kind === "claude_code") return "C";
  if (kind === "codex") return "X";
  if (kind === "gemini") return "G";
  return (name ?? "").trim().charAt(0).toUpperCase() || "?";
}

/** The foot's line: "3.4M tokens today · QA sent 2 cards back · nothing waits for you"; without the cards QA sent back
 *  when it sent none today. */
export function footText(p: Pick<Progress, "tokensToday" | "sentBackToday" | "waiting">): string {
  const back = p.sentBackToday > 0 ? `QA sent ${p.sentBackToday} ${p.sentBackToday === 1 ? "card" : "cards"} back` : null;
  const waits = p.waiting === 0 ? "nothing waits for you" : `${p.waiting} ${p.waiting === 1 ? "thing waits" : "things wait"} for you`;
  return [`${formatTokens(p.tokensToday)} tokens today`, back, waits].filter(Boolean).join(" · ");
}

/** What a running card's row says after its title: its newest step, else its column. */
export const stepText = (r: Pick<ProgressRun, "step" | "column">) => r.step ?? r.column;

/** "and 2 more running", when the result listed fewer running cards than ran. */
export const moreRunning = (p: Pick<Progress, "running" | "runningCount">): string | null => {
  const n = p.runningCount - p.running.length;
  return n > 0 ? `and ${n} more running` : null;
};

/** The strip's name for screen readers: "Done 9, Review 1, Testing 2 of 24 cards". */
export const stripLabel = (p: Pick<Progress, "columns">) =>
  `${p.columns.map((c) => `${c.name} ${c.cards}`).join(", ")} of ${stripTotal(p)} ${stripTotal(p) === 1 ? "card" : "cards"}`;
