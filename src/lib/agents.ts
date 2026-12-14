import type { AgentFolder, AgentInput, CliTools, Member, Wakeup } from "../types";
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

/** No wake-up or heartbeat: the columns an agent is on decide when it works (GA-49). The Team Lead's board check stays.
 *  HT-21: no permission mode and no allowed commands: Hersir has no tool rules of its own, your CLI's settings have them. */
export type AgentDraft = { name: string; role: string; model: string; instructions: string;
  budget: string; chat: boolean; effort: string; maxRuns: string;
  /** The Team Lead's board check (with Chat on), every `boardMinutes` minutes. */
  boardCheck: boolean; boardMinutes: string;
  /** The id of the coding CLI it runs on. */
  cli: string;
  /** Folders besides its worktree, as typed (rows with an empty path are dropped on save). */
  folders: AgentFolder[];
  /** Its CLI's own tools as saved (saved apart from the rest). HT-20: the form has no Tools section; it changes only the
   *  Chief's Auto for tools from outside Hersir (GA-418). */
  cliTools: CliTools;
  /** Use memory: its runs get a Memory section and its learned lines are kept. */
  memory: boolean;
  /** Shares memory with (GA-96): the id of the agent whose memory folder it shares, "" for its own folder. */
  memoryWith: string;
  /** HT-22: Runs on, Model and Effort on "Default" (Settings → Defaults), which new agents start with; `cli`, `model` and
   *  `effort` are then its own line, kept for later. */
  runsOnDefault: boolean };

export function draftFrom(m?: Member | null, preset?: AgentPreset): AgentDraft {
  return {
    name: m?.name ?? preset?.name ?? "", role: m?.roleKey ?? preset?.role ?? "frontend", model: m?.model ?? "",
    instructions: m?.instructionsMd ?? "",
    budget: microsToDollars(m?.budgetUsdMicros), chat: m ? !!m.chatEnabled : !!preset?.chat,
    effort: m?.effort ?? "", maxRuns: String(m?.maxRuns ?? 1), cli: m?.adapter || "claude_code",
    boardCheck: !!m?.boardCheckMinutes, boardMinutes: String(m?.boardCheckMinutes ?? 15),
    folders: (m?.folders ?? []).map((f) => ({ path: f.path, access: f.access })),
    cliTools: cliToolsFrom(m?.cliTools),
    memory: m?.useMemory !== false,
    memoryWith: m?.sharesMemoryWith ?? "",
    runsOnDefault: m ? !!m.runsOnDefault : true,
  };
}

/** The folders to save: trimmed, without empty rows. */
export function foldersFrom(list: AgentFolder[]): AgentFolder[] {
  return list.map((f) => ({ path: f.path.trim(), access: f.access })).filter((f) => f.path);
}

export function inputFrom(d: AgentDraft): AgentInput {
  return {
    name: d.name, roleKey: d.role, model: d.model.trim() || null, instructionsMd: d.instructions.trim() ? d.instructions : null,
    // No wake-up and no heartbeat: an old setting goes on save (it changed nothing since GA-49). HT-21: no permission mode
    // and no allowed commands either.
    budgetUsdMicros: dollarsToMicros(d.budget), adapter: d.cli || "claude_code", chatEnabled: d.chat, effort: d.effort || null,
    maxRuns: /^\d+$/.test(d.maxRuns.trim()) ? Number(d.maxRuns) : null,
    // The board check belongs to the agent with Chat on: off with Chat.
    boardCheckMinutes: d.chat && d.boardCheck ? Number(d.boardMinutes) || 0 : 0,
    folders: foldersFrom(d.folders),
    useMemory: d.memory,
    // The Team Lead (the lead role or Chat) keeps its own notes: it shares no folder.
    sharesMemoryWith: isLeadDraft(d) ? "" : d.memoryWith,
    runsOnDefault: d.runsOnDefault,
  };
}

/** The draft is the Team Lead's: the lead role, or Chat on. */
export const isLeadDraft = (d: Pick<AgentDraft, "role" | "chat">) => d.role === "lead" || d.chat;

type Sharing = Pick<Member, "actorId" | "name" | "isLead" | "chatEnabled" | "status" | "sharesMemoryWith">;

/** Shares memory with (GA-96): the agents agent `selfId` may share a folder with, by name: every other agent but the Team
 *  Lead (the lead role or Chat), each with the agent whose folder it shares itself (`owner`, null when it has its own). */
export function shareChoices<M extends Sharing>(selfId: string | null | undefined, agents: readonly M[]): { agent: M; owner: M | null }[] {
  return agents.filter((a) => a.actorId !== selfId && !a.isLead && !a.chatEnabled && a.status !== "archived")
    .sort((a, b) => a.name.localeCompare(b.name))
    .map((a) => ({ agent: a, owner: a.sharesMemoryWith && a.sharesMemoryWith !== a.actorId ? agents.find((o) => o.actorId === a.sharesMemoryWith) ?? null : null }));
}

/** What picking agent `id` under Shares memory with stores: that agent, or when it shares a folder itself that folder's
 *  owner (no chains); "" (its own folder) when that owner is agent `selfId` itself. */
export function shareTarget(id: string, selfId: string | null | undefined, agents: readonly Pick<Member, "actorId" | "sharesMemoryWith">[]): string {
  if (!id) return "";
  const owner = agents.find((a) => a.actorId === id)?.sharesMemoryWith || id;
  return owner === selfId ? "" : owner;
}
