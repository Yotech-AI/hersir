// HT-25: the words of the chat's status bar (components/chat/StatusBar.tsx), and how it folds when it doesn't fit.
import type { ProjectStatus } from "../types";

/** The dot's name per state, as the bar's key names them. */
export const STATE_NAME: Record<ProjectStatus["state"], string> = {
  asks: "asks you", hold: "on hold", working: "working", testing: "testing (QA Agent)", review: "in review", idle: "idle",
};

/** A model as people say it: "claude-opus-5-5" and "opus" read "Opus 5.5" and "Opus"; one Hersir doesn't know stays as it is. */
export function modelLabel(model: string | null | undefined): string {
  const m = (model ?? "").trim().replace(/\[[^\]]*\]$/, "");
  if (!m) return "";
  const named = /^(?:claude-)?(opus|sonnet|haiku|fable)(?:-(\d+)(?:[-.](\d{1,2}))?)?(?:-\d{6,})?$/i.exec(m);
  if (!named) return m;
  const [, family, major, minor] = named;
  const name = family[0].toUpperCase() + family.slice(1).toLowerCase();
  return major ? `${name} ${major}${minor ? `.${minor}` : ""}` : name;
}

/** An effort level in a word: "high" reads "High", "xhigh" "Extra high". */
export function effortLabel(effort: string | null | undefined): string {
  const e = (effort ?? "").trim().toLowerCase();
  if (!e) return "";
  if (e === "xhigh") return "Extra high";
  return e[0].toUpperCase() + e.slice(1);
}

/** The letter in the CLI's badge: C for Claude Code, X for Codex, G for Gemini, else the first letter of its name. */
export function cliLetter(kind: string | null | undefined, account: string | null | undefined): string {
  if (kind === "claude_code") return "C";
  if (kind === "codex") return "X";
  if (kind === "gemini") return "G";
  return (account ?? "").trim().charAt(0).toUpperCase() || "?";
}

/** How long it runs: "1 min" up to an hour, then "2 h", then "3 d". */
export function runningFor(sinceMs: number, now: number): string {
  const min = Math.max(1, Math.floor((now - sinceMs) / 60_000));
  if (min < 60) return `${min} min`;
  const h = Math.floor(min / 60);
  return h < 24 ? `${h} h` : `${Math.floor(h / 24)} d`;
}

export const cardsText = (n: number) => (n === 1 ? "1 card" : `${n} cards`);

/** A running chip (working or testing). */
export const isRunning = (s: ProjectStatus) => s.state === "working" || s.state === "testing";

/** "Opus 5.5 · High": the live runs' model and effort, either left out when unknown. */
export function modelText(s: ProjectStatus): string {
  return [modelLabel(s.model), effortLabel(s.effort)].filter(Boolean).join(" · ");
}

/** The quiet part of a chip: "10 min · 3 cards" while it runs, "2 to review", "1 card on hold", "asks", "idle". */
export function quietText(s: ProjectStatus, now: number): string {
  switch (s.state) {
    case "working":
    case "testing":
      return [s.sinceMs != null ? runningFor(s.sinceMs, now) : "", s.activeCards > 0 ? cardsText(s.activeCards) : ""].filter(Boolean).join(" · ");
    case "asks": return "asks";
    case "hold": return s.waiting > 1 ? `on hold · ${s.waiting} waiting` : "1 card on hold";
    case "review": return `${s.waiting} to review`;
    default: return "idle";
  }
}

/** With the side panel open a chip shows its name and one number: its cards while it runs, else what waits for you. None
 *  for 0. */
export function compactCount(s: ProjectStatus): number | null {
  const n = isRunning(s) ? s.activeCards : s.waiting;
  return n > 0 ? n : null;
}

/** The chip's whole text, for its tooltip and screen readers: "shop-web: working, Claude Code, Opus 5.5 · High, 10 min · 3 cards". */
export function chipTitle(s: ProjectStatus, now: number): string {
  const parts = isRunning(s) ? [STATE_NAME[s.state], s.account ?? "", modelText(s), quietText(s, now)] : [quietText(s, now)];
  return `${s.project.name}: ${parts.filter(Boolean).join(", ")}`;
}

/** "4 projects · all idle" when nothing runs and nothing waits; null otherwise (and with no projects). */
export function allIdle(list: ProjectStatus[]): string | null {
  if (list.length === 0 || list.some((s) => s.state !== "idle")) return null;
  return `${list.length === 1 ? "1 project" : `${list.length} projects`} · all idle`;
}

/** What the bar shows: the chips by index into the list, compact or not, and the fold chip at the end. */
export type Fit = { shown: number[]; compact: boolean; fold: { n: number; idle: boolean } | null };

/** Which chips fit in `room` pixels, given each chip's width in full (`full`) and compact (`small`) form and the fold
 *  chip's (`foldW`). First every chip in full; then idle ones fold into "+N idle" from the end; then the chips go compact
 *  and the idle ones fold again; then, compact, chips fold from the end into "+N more". `forceCompact`: the side panel is
 *  open. The list comes in the bar's order, so the idle ones are last. */
export function fit(list: ProjectStatus[], full: number[], small: number[], foldW: number, room: number, forceCompact: boolean): Fit {
  const idleFrom = list.findIndex((s) => s.state === "idle");
  const busy = idleFrom < 0 ? list.length : idleFrom;
  const sum = (ws: number[], n: number) => ws.slice(0, n).reduce((a, b) => a + b, 0);
  for (const compact of forceCompact ? [true] : [false, true]) {
    const ws = compact ? small : full;
    if (sum(ws, list.length) <= room) return { shown: list.map((_, i) => i), compact, fold: null };
    for (let k = list.length - 1; k >= busy; k--) {
      if (sum(ws, k) + foldW <= room) return { shown: list.map((_, i) => i).slice(0, k), compact, fold: { n: list.length - k, idle: true } };
    }
  }
  for (let k = busy - 1; k >= 1; k--) {
    if (sum(small, k) + foldW <= room) return { shown: list.map((_, i) => i).slice(0, k), compact: true, fold: { n: list.length - k, idle: false } };
  }
  return { shown: list.length ? [0] : [], compact: true, fold: list.length > 1 ? { n: list.length - 1, idle: busy <= 1 } : null };
}
