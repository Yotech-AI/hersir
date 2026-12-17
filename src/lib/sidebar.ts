// The sidebar's Terminal (GA-136), Editor (GA-113), Agents, Docs and Memory sections fold (GA-90). Which are folded is kept on this computer in
// localStorage as a comma list ("agents,memory"), the way the Memory page keeps its panel's closed sections; all start
// open.
import { useCallback, useState } from "react";

export const FOLDED_KEY = "gizai.sidebar.folded";
/** The sections that fold. */
export type Fold = "terminal" | "editor" | "agents" | "docs" | "memory";

/** The folded sections in what localStorage keeps (null: nothing kept, so none). */
export function foldedOf(kept: string | null): string[] {
  return (kept ?? "").split(",").map((x) => x.trim()).filter(Boolean);
}

/** What to keep after a click on a section's caret: that section folded if it was open and open if it was folded, the
 *  others as they were. */
export function toggleFold(kept: string | null, section: Fold): string {
  const list = foldedOf(kept);
  return (list.includes(section) ? list.filter((x) => x !== section) : [...list, section]).join(",");
}

/** What Agents' heading counts, folded or not: the live card runs of the team's agents, plus one for each of their
 *  Coordinators whose own turn runs now (HT-52), so it matches the rows. */
export function liveTotal(live: { agentId: string }[], agents: SideAgent[], coordinators?: SideCoordinator[] | null): number {
  const runs = live.filter((r) => agents.some((a) => a.actorId === r.agentId)).length;
  return runs + agents.filter((a) => coordinatorOf(a, coordinators)?.working).length;
}

/** An agent of the team as Agents needs it: its id, and its project's id when it is a Coordinator (HT-44). */
export type SideAgent = { actorId: string; coordinatorOf?: string | null };
/** What a project's Coordinator does now (lib/coordinators' useCoordinators). */
export type SideCoordinator = { projectId: string; working: boolean; state: string };
/** A card as Agents reads it: who it is assigned to, its hold and where it is. */
export type SideCard = { assigneeId?: string | null; hold?: string | null; withLead?: boolean; stateCategory: string };
/** A row under Agents: the agent, how many things it works on now (its live card runs, and a Coordinator's own turn), and
 *  whether something of it waits for you. */
export type AgentRow<A extends SideAgent = SideAgent> = { agent: A; working: number; waits: boolean };

const coordinatorOf = (a: SideAgent, coordinators?: SideCoordinator[] | null) =>
  a.coordinatorOf ? (coordinators ?? []).find((c) => c.projectId === a.coordinatorOf) : undefined;

/** A held card that waits for you, as Waiting for you shows it (tasks::needs_you): a hold, not with the Team Lead, not in
 *  Done or Cancelled. */
export const cardWaits = (t: SideCard) =>
  !!t.hold && !t.withLead && t.stateCategory !== "done" && t.stateCategory !== "cancelled";

/** HT-52: the agents Agents lists under Team, in the team's order: only the ones that work now or wait for you, and the
 *  one whose page is open (`shownId`). Works now: a live card run of its own, or, for a Coordinator, a turn in its own
 *  thread. Waits for you: a card assigned to it waits for you (cardWaits), or, for a Coordinator, its thread waits
 *  (state `waits`). The Chief counts like any agent: its chat answers show on Chat. */
export function agentRows<A extends SideAgent>(agents: A[], live: { agentId: string }[], cards: SideCard[],
  coordinators: SideCoordinator[] | null | undefined, shownId?: string | null): AgentRow<A>[] {
  return agents.flatMap((agent) => {
    const c = coordinatorOf(agent, coordinators);
    const working = live.filter((r) => r.agentId === agent.actorId).length + (c?.working ? 1 : 0);
    const waits = c?.state === "waits" || cards.some((t) => t.assigneeId === agent.actorId && cardWaits(t));
    return working > 0 || waits || agent.actorId === shownId ? [{ agent, working, waits }] : [];
  });
}

/** A project as Projects needs it: its id and status. */
export type SideProject = { id: string; status: string };
/** What Projects reads of a project's Coordinator (lib/coordinators' useCoordinators): its name ("HT Coordinator") and
 *  what it does now. */
export type ProjectCoordinator = { projectId: string; name: string; state: string };
/** The state dot at a project row's right end (HT-79): `live` (green) while its Coordinator works, `hold` (orange) while it
 *  waits for you. Its words are the dot's title and label. */
export type ProjectDot = { kind: "live" | "hold"; label: string };
/** A row under Projects: the project, and its Coordinator's dot (null while it is idle or not known yet). */
export type ProjectRow<P extends SideProject = SideProject> = { project: P; dot: ProjectDot | null };

/** HT-79: the dot for a project's Coordinator: orange "HT Coordinator waits for you" while something of it waits for you,
 *  green "HT Coordinator is working" while it works, none while it is idle. */
export function coordinatorDot(c: ProjectCoordinator | undefined | null): ProjectDot | null {
  if (c?.state === "waits") return { kind: "hold", label: `${c.name} waits for you` };
  if (c?.state === "working") return { kind: "live", label: `${c.name} is working` };
  return null;
}

/** HT-79: the rows under Projects: the active projects, those whose Coordinator waits for you first, then those whose
 *  Coordinator works, then the rest, each group in the list's own order; then the first `limit` (12). Sorted before the
 *  cut, so a project whose Coordinator works or waits always shows. With no states yet (null), the list's own order. */
export function projectRows<P extends SideProject>(projects: P[], coordinators: ProjectCoordinator[] | null | undefined,
  limit = 12): ProjectRow<P>[] {
  const rows = projects.filter((p) => p.status === "active").map((project) => ({
    project, dot: coordinatorDot((coordinators ?? []).find((c) => c.projectId === project.id)),
  }));
  const rank = (r: ProjectRow<P>) => (r.dot?.kind === "hold" ? 0 : r.dot?.kind === "live" ? 1 : 2);
  // Array.prototype.sort is stable, so each group keeps the list's order
  return rows.sort((a, b) => rank(a) - rank(b)).slice(0, limit);
}

function read(): string | null { try { return localStorage.getItem(FOLDED_KEY); } catch { return null; } }

/** Whether a section is folded, and the caret's click: it folds or opens the section and keeps that. */
export function useFolded(): [(section: Fold) => boolean, (section: Fold) => void] {
  const [kept, setKept] = useState<string | null>(read);
  const toggle = (section: Fold) => {
    const next = toggleFold(kept, section);
    setKept(next);
    try { localStorage.setItem(FOLDED_KEY, next); } catch { /* private mode */ }
  };
  return [(section) => foldedOf(kept).includes(section), toggle];
}

// ---------- the sidebar closes (GA-291; design/islands/README.md → A sidebar that closes) ----------

/** Kept on this computer like the folded sections: "1" while the sidebar is open; nothing kept means closed (HT-24, A9). */
export const OPEN_KEY = "hersir.sidebar.open";
/** What kept it before HT-24 ("1" while closed, nothing kept meant open). It is deleted, so a profile from before starts
 *  closed too. */
export const OLD_CLOSED_KEY = "gizai.sidebar.closed";

/** Whether what localStorage keeps says the sidebar is open (null: nothing kept, so closed). */
export function openOf(kept: string | null): boolean {
  return kept === "1";
}

/** The key that closes and opens the sidebar: Ctrl+\ (Cmd+\ on macOS), with no Shift or Alt. Read by the key's place
 *  (Backslash) or by what it types, so it works on layouts where \ sits elsewhere. */
export function isSidebarKey(e: { key: string; code: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }): boolean {
  return (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && (e.code === "Backslash" || e.key === "\\");
}

/** The key as a tooltip names it: "Ctrl+\" (or "Cmd+\" on macOS, `mod` from lib/keys' modKey). */
export const sidebarKeyName = (mod: "Cmd" | "Ctrl") => `${mod}+\\`;

/** The menu button's tooltip and its name for screen readers, with the sidebar closed (HT-24): "Show sidebar (Ctrl+\)"
 *  and "Show sidebar". HT-13: no count; what waits for you is in the chat. */
export function menuTip(mod: "Cmd" | "Ctrl"): { title: string; label: string } {
  return { title: `Show sidebar (${sidebarKeyName(mod)})`, label: "Show sidebar" };
}

function readClosed(): boolean {
  try {
    localStorage.removeItem(OLD_CLOSED_KEY);
    return !openOf(localStorage.getItem(OPEN_KEY));
  } catch { return true; }
}

function keepClosed(closed: boolean) {
  try { if (closed) localStorage.removeItem(OPEN_KEY); else localStorage.setItem(OPEN_KEY, "1"); } catch { /* private mode */ }
}

/** Whether the sidebar is closed, and how to close or open it (a value, or a function of the last one): kept at once, so
 *  it stays so after a restart. */
export function useSidebarClosed(): [boolean, (next: boolean | ((was: boolean) => boolean)) => void] {
  const [closed, setClosed] = useState<boolean>(readClosed);
  const set = useCallback((next: boolean | ((was: boolean) => boolean)) => {
    setClosed((was) => {
      const now = typeof next === "function" ? next(was) : next;
      keepClosed(now);
      return now;
    });
  }, []);
  return [closed, set];
}
