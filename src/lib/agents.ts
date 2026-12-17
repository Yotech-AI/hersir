import type { AgentInput, CliTools, Member, Wakeup } from "../types";
import { cliToolsFrom } from "./cliTools";

export function wakeupLabel(wakeup: Wakeup | string | null | undefined, minutes: number | null | undefined): string {
  if (wakeup === "on_assign") return "When assigned";
  if (wakeup === "heartbeat") return minutes === 60 ? "Every hour" : `Every ${minutes ?? "?"} min`;
  return "Manual";
}

/** "2.5" → 2_500_000; empty or not a number → null. */
export function dollarsToMicros(s: string): number | null {
  if (!s.trim()) return null;
  const n = Number(s.replace(",", "."));
  return Number.isFinite(n) && n >= 0 ? Math.round(n * 1_000_000) : null;
}

export function microsToDollars(m: number | null | undefined): string {
  return m == null ? "" : (m / 1_000_000).toFixed(2);
}

type RuleLike = { kind: string; matchLabelId?: string | null; matchStateId?: string | null; targetRole?: string | null };
type TeamLike = { labels: { id: string; name: string }[]; states: { id: string; name: string }[] };

export function ruleSentence(r: RuleLike, team: TeamLike): string {
  const to = `goes to a ${r.targetRole ?? "?"} agent`;
  if (r.kind === "label") return `A card labelled ${team.labels.find((l) => l.id === r.matchLabelId)?.name ?? "(deleted label)"} ${to}`;
  return `A card that enters ${team.states.find((s) => s.id === r.matchStateId)?.name ?? "(deleted column)"} ${to}`;
}

/** The roles the agent form offers (any other key is allowed via "Other"). */
export const ROLES = ["lead", "frontend", "backend", "design", "qa", "devops"];

const ROLE_LABELS: Record<string, string> = { lead: "Chief", qa: "QA", devops: "DevOps" };
export function roleLabel(role: string): string {
  return ROLE_LABELS[role] ?? (role ? role[0].toUpperCase() + role.slice(1) : role);
}

/** How the agent form opens for a new agent from elsewhere (the Chat page's Team Lead, an empty place on the org chart). */
export type AgentPreset = { name?: string; role?: string; chat?: boolean };

/** No wake-up or heartbeat: the columns an agent is on decide when it works (GA-49).
 *  HT-21: no permission mode and no allowed commands: Hersir has no tool rules of its own, your CLI's settings have them.
 *  HT-49: no Chat, Use memory, Shares memory with, Folders, monthly budget or board check in the form any more: the Chief is
 *  fixed, memory follows Settings → Runs, and the Chief's heartbeat is set there too. What is saved of those stays. */
export type AgentDraft = { name: string; role: string; model: string; instructions: string;
  /** The monthly budget as saved, sent back unchanged: it no longer counts (HT-49). */
  budget: string;
  /** Has Chat (the Chief), as saved or as its preset makes it; the form doesn't change it. */
  chat: boolean; effort: string; maxRuns: string;
  /** The id of the coding CLI it runs on. */
  cli: string;
  /** Its CLI's own tools as saved (saved apart from the rest). HT-20: the form has no Tools section; it changes only the
   *  Chief's Auto for tools from outside Hersir (GA-418). */
  cliTools: CliTools;
  /** HT-22: Runs on, Model and Effort on "Default" (Settings → Defaults), which new agents start with; `cli`, `model` and
   *  `effort` are then its own line, kept for later. */
  runsOnDefault: boolean };

export function draftFrom(m?: Member | null, preset?: AgentPreset): AgentDraft {
  return {
    name: m?.name ?? preset?.name ?? "", role: m?.roleKey ?? preset?.role ?? "frontend", model: m?.model ?? "",
    instructions: m?.instructionsMd ?? "",
    budget: microsToDollars(m?.budgetUsdMicros), chat: m ? !!m.chatEnabled : !!preset?.chat,
    effort: m?.effort ?? "", maxRuns: String(m?.maxRuns ?? 1), cli: m?.adapter || "claude_code",
    cliTools: cliToolsFrom(m?.cliTools),
    runsOnDefault: m ? !!m.runsOnDefault : true,
  };
}

export function inputFrom(d: AgentDraft): AgentInput {
  return {
    name: d.name, roleKey: d.role, model: d.model.trim() || null, instructionsMd: d.instructions.trim() ? d.instructions : null,
    // No wake-up and no heartbeat: an old setting goes on save (it changed nothing since GA-49). HT-21: no permission mode
    // and no allowed commands either.
    budgetUsdMicros: dollarsToMicros(d.budget), adapter: d.cli || "claude_code", effort: d.effort || null,
    // HT-49: Chat stays as it is (a new Chief gets it from its preset)
    chatEnabled: d.chat || null,
    maxRuns: /^\d+$/.test(d.maxRuns.trim()) ? Number(d.maxRuns) : null,
    // HT-49: the board check, the folders, Use memory and the memory folder it shares stay as saved; a new agent gets none,
    // memory as Settings → Runs has it, and its own memory folder
    boardCheckMinutes: null, folders: null, useMemory: null, sharesMemoryWith: null,
    runsOnDefault: d.runsOnDefault,
  };
}

/** The draft is the Team Lead's: the lead role, or Chat on. */
export const isLeadDraft = (d: Pick<AgentDraft, "role" | "chat">) => d.role === "lead" || d.chat;
