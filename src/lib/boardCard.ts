// HT-42 (Figma hersir-slim, frame 23 Board): what a board card and a column head show, in words. The column's dot by its
// kind, the two-letter badge of the agent on a card, a running card's CLI, model and minutes, and the quiet line's pull
// request words. Pure, so it is tested.
import type { Member, Task } from "../types";
import { initials } from "./format";
import { pullNumber } from "./pulls";
import { cliLetter, modelLabel, runningFor } from "./statusBar";

/** The dot in a column head: a ring in text-3 (Backlog, To do), accent (In progress), violet (Testing), success (Review), a
 *  ring in needs (Deploy), filled text-3 (Done, Cancelled). Its class is `col-dot <kind>`. */
export function dotKind(category: string): string {
  switch (category) {
    case "backlog": case "ready": return "ring";
    case "in_progress": return "work";
    case "testing": return "testing";
    case "review": return "review";
    case "deploy": return "deploy";
    case "done": case "cancelled": return "done";
    default: return "ring";
  }
}

const ROLE_BADGES: Record<string, string> = { frontend: "FE", backend: "BE", qa: "QA", design: "DE", devops: "DO", lead: "CH" };

/** The two letters on a card's top line: the role of the agent working on it now, else of its assignee (FE, BE, QA);
 *  a person, or an agent with a role of its own, by the initials of the name. Null with nobody on it. */
export function agentBadge(task: Pick<Task, "assigneeId" | "assigneeName">, members: readonly Member[] | undefined, workingAgentId?: string): string | null {
  const id = workingAgentId ?? task.assigneeId ?? null;
  const m = id ? members?.find((x) => x.actorId === id) : undefined;
  if (m) return (m.kind === "agent" && ROLE_BADGES[m.roleKey]) || initials(m.name);
  if (!workingAgentId && task.assigneeName) return initials(task.assigneeName);
  return null;
}

/** A running card's run, as the board shows it. */
export type CardRun = { agentId?: string | null; cliKind?: string | null; cliName?: string | null; model?: string | null; sinceMs?: number | null };

/** The CLI's letter for its badge ("C" for Claude Code), and the rest of the line: "Opus 5.5 · 10 min", either part left out
 *  when unknown. */
export function runWords(run: CardRun, now: number): { cli: string | null; text: string } {
  const cli = run.cliKind || run.cliName ? cliLetter(run.cliKind, run.cliName) : null;
  const text = [modelLabel(run.model), run.sinceMs != null ? runningFor(run.sinceMs, now) : ""].filter(Boolean).join(" · ");
  return { cli, text };
}

/** "#212" for a card's pull request, "" without one or without a number in its link. */
export function pullRef(prUrl: string | null | undefined): string {
  const n = prUrl ? pullNumber(prUrl) : null;
  return n == null ? "" : `#${n}`;
}

/** A label shown as a chip in the needs colours: Must have. */
export const isMustHave = (name: string) => name.trim().toLowerCase() === "must have";

/** HT-74: the dot after a card's id on the board and in the List view. Green (`live`) while an agent works on the card,
 *  orange (`hold`) while it is on hold (green when both), none otherwise. Its label is its tooltip: "<agent> is working",
 *  or "On hold: <reason>", the hold's kind in words without a reason (as StatusIcon writes it). A hold whose question is
 *  with the Chief (`withLead`) doesn't wait for you, so it gets no orange dot: its teal Chief badge says it (GA-70). */
export type WorkDot = { kind: "live" | "hold"; label: string };

export function workDot(task: Pick<Task, "hold" | "holdReason" | "withLead">, working: string | null | undefined): WorkDot | null {
  if (working) return { kind: "live", label: `${working} is working` };
  if (!task.hold || task.withLead) return null;
  const why = task.holdReason?.trim() || task.hold.replaceAll("_", " ");
  return { kind: "hold", label: `On hold: ${why}` };
}
