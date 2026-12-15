// HT-73: what moved on the boards while the main chat was quiet. At a beat of the Chief's heartbeat Hersir posts one message
// of the Chief's by itself, with no model turn: "What moved on the boards since 14:05.", and in its meta the cards per project
// as they were then (gizai_core::board_summary): `{"kind": "board_summary", "since": <ms>, "projects": [{"id", "key", "name",
// "color", "rows": [{"taskId", "identifier", "title", "group", "column", "agent"}]}], "more"?: ["<KEY>", …]}`. Pure, so it is
// tested; the block is components/chat/BoardSummaryBlock.tsx.
import type { ChatMessage, ChatNoteMeta } from "../types";

/** The meta `kind` of a summary. */
export const BOARD_SUMMARY = "board_summary";

/** A row's group: a card with a run working, one that waits for you (a review, a question, an OK), one on hold, one that
 *  reached Deploy or Done. */
export type SummaryGroup = "running" | "waiting" | "held" | "finished";
export type SummaryRow = { taskId: string; identifier: string; title: string; group: SummaryGroup; column: string; agent: string | null };
export type SummaryProject = { id: string; key: string; name: string; color: string | null; rows: SummaryRow[] };
/** `since`: the time the text names. `more`: the keys of the projects past the first five, which the summary leaves out. */
export type BoardSummary = { since: number; projects: SummaryProject[]; more: string[] };

/** The rows a project's block shows before Show all. */
export const SUMMARY_SHOWN = 6;

const GROUPS: readonly SummaryGroup[] = ["running", "waiting", "held", "finished"];

/** Whether a message's meta says it is a summary of the boards. */
export const isBoardSummary = (meta?: ChatNoteMeta | null): boolean => meta?.kind === BOARD_SUMMARY;

const str = (v: unknown): string => (typeof v === "string" ? v : "");

function rowOf(v: unknown): SummaryRow | null {
  if (!v || typeof v !== "object") return null;
  const r = v as Record<string, unknown>;
  const group = GROUPS.find((g) => g === r.group);
  if (!group || !str(r.identifier)) return null;
  return { taskId: str(r.taskId), identifier: str(r.identifier), title: str(r.title), group, column: str(r.column),
    agent: typeof r.agent === "string" && r.agent ? r.agent : null };
}

function projectOf(v: unknown): SummaryProject | null {
  if (!v || typeof v !== "object") return null;
  const p = v as Record<string, unknown>;
  const rows = Array.isArray(p.rows) ? p.rows.map(rowOf).filter((r): r is SummaryRow => !!r) : [];
  if (!rows.length) return null;
  return { id: str(p.id), key: str(p.key), name: str(p.name) || str(p.key), color: typeof p.color === "string" && p.color ? p.color : null, rows };
}

/** The summary a message holds, from its meta; null for any other message, or one whose meta has no rows. */
export function summaryOf(m: Pick<ChatMessage, "meta">): BoardSummary | null {
  const meta = m.meta as Record<string, unknown> | null | undefined;
  if (!meta || meta.kind !== BOARD_SUMMARY) return null;
  const projects = Array.isArray(meta.projects) ? meta.projects.map(projectOf).filter((p): p is SummaryProject => !!p) : [];
  if (!projects.length) return null;
  const more = Array.isArray(meta.more) ? meta.more.filter((k): k is string => typeof k === "string" && !!k) : [];
  return { since: typeof meta.since === "number" ? meta.since : 0, projects, more };
}

/** The head's quieter part: "2 running · 1 waits for you · 1 on hold · 3 finished", leaving out the parts that are 0. */
export function summaryCounts(rows: readonly Pick<SummaryRow, "group">[]): string {
  const n = (g: SummaryGroup) => rows.filter((r) => r.group === g).length;
  const waits = n("waiting");
  return [
    n("running") ? `${n("running")} running` : "",
    waits ? `${waits} ${waits === 1 ? "waits" : "wait"} for you` : "",
    n("held") ? `${n("held")} on hold` : "",
    n("finished") ? `${n("finished")} finished` : "",
  ].filter(Boolean).join(" · ");
}

/** A row's chip: the column for a running or finished card, else "Waits for you" or "On hold"; `cls`, the badge's colour. */
export function rowChip(r: Pick<SummaryRow, "group" | "column">): { text: string; cls: string } {
  switch (r.group) {
    case "running": return { text: r.column, cls: "info" };
    case "waiting": return { text: "Waits for you", cls: "needs" };
    case "held": return { text: "On hold", cls: "warn" };
    default: return { text: r.column, cls: "" };
  }
}

/** Under the blocks, the projects the summary left out: "and 2 more projects: AB, CD"; empty with none. */
export function moreProjects(keys: readonly string[]): string {
  if (!keys.length) return "";
  return `and ${keys.length} more ${keys.length === 1 ? "project" : "projects"}: ${keys.join(", ")}`;
}
