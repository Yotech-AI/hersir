// HT-142 (HT-f): what the desktop's screens know of Teams, read once and kept current: the account's workspaces, the
// projects shared from or opened on this computer, the outbox, each open workspace's members and the projects it shares,
// and each shared card's claim. One store for the sidebar, the card page, the board and Settings, so a change is read
// once: `workspaces-changed` reads the workspaces, the shared projects and the workspaces' projects again, `outbox-changed`
// brings the outbox, `claims-changed` reads that card's claim again, `rows-changed` on actors reads the members again.
// Nothing is read while TEAMS_ON is off, and on app.hersir.dev (the web board has its own, src/web/teams/cloud.ts).
//
// HT-171: the notices of HT-134's TC06 and TC07, kept until you close them: you were removed from a workspace
// (`workspace-removed`), or your role in one became Viewer (seen as the workspaces are read again).
import { useEffect, useMemo, useState } from "react";
import {
  cardClaim, listTasks, members as readMembers, youId as readYouId, onClaimsChanged, onOutboxChanged, onRowsChanged, onWorkspaceRemoved, onWorkspacesChanged,
  outbox, sharedProjects, workspaceProjects, workspaces,
} from "../api";
import type { CardClaim, OutboxEntry, SharedProject, Task, Workspace, WorkspaceMember, WorkspaceProject } from "../types";
import type { TeamTag } from "../components/Board";
import { mayWrite, takenTag, TEAMS_ON } from "./teams";
import { useData } from "./useData";
import { isWebApp } from "./webApp";

/** Signed out, Hersir Cloud out of reach, or fine. */
export type CloudState = "ok" | "signed_out" | "offline";

/** HT-171: a notice Hersir tells you once (TC06: removed; TC07: you're a viewer now), until you close it. */
export type TeamsNotice = { id: string; kind: "removed" | "viewer"; workspace: string; workspaceId: string | null };

type State = {
  /** null until first read. */
  workspaces: Workspace[] | null;
  shared: SharedProject[];
  outbox: OutboxEntry[];
  cloud: CloudState;
  error: string | null;
  members: Map<string, WorkspaceMember[]>;
  /** The projects each open workspace shares (Open on this computer). */
  projects: Map<string, WorkspaceProject[]>;
  claims: Map<string, CardClaim | null>;
  /** You on this computer (`youId`), for a card assigned to you here before its change went up. */
  you: string | null;
  /** HT-171: what Hersir tells you once, oldest first. */
  notices: TeamsNotice[];
};

let state: State = { workspaces: null, shared: [], outbox: [], cloud: "ok", error: null, members: new Map(), projects: new Map(), claims: new Map(), you: null,
  notices: [] };
let noticeSeq = 0;
const listeners = new Set<() => void>();
let started = false;
let version = 0;

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
const set = (next: Partial<State>) => { state = { ...state, ...next }; version++; listeners.forEach((f) => f()); };
/** Whether Teams shows here at all: the switch is on and this is the desktop. */
export const teamsHere = () => TEAMS_ON && !isWebApp();

/** HT-171: a notice once; the same one again isn't added while it shows. */
function tell(kind: TeamsNotice["kind"], workspace: string, workspaceId: string | null) {
  if (state.notices.some((n) => n.kind === kind && n.workspace === workspace)) return;
  set({ notices: [...state.notices, { id: `n${++noticeSeq}`, kind, workspace, workspaceId }] });
}
/** Closes a notice (its OK, or its button). */
export function dismissNotice(id: string) {
  if (state.notices.some((n) => n.id === id)) set({ notices: state.notices.filter((n) => n.id !== id) });
}

function readWorkspaces() {
  quiet(() => workspaces().then((w) => {
    const list = w ?? [];
    // HT-171 (TC07): a role that wrote and now only reads
    for (const x of list) {
      const was = state.workspaces?.find((y) => y.id === x.id);
      if (was && mayWrite(was.role) && x.role === "viewer") tell("viewer", x.name, x.id);
    }
    set({ workspaces: list, cloud: "ok", error: null });
    // the open workspaces' members and projects
    for (const x of list.filter((x) => x.openHere)) { readMembersOf(x.id); readProjectsOf(x.id); }
  }).catch((e) => {
    const m = why(e);
    set({ cloud: /sign in/i.test(m) ? "signed_out" : "offline", error: m, workspaces: state.workspaces ?? [] });
  }));
  quiet(() => sharedProjects().then((shared) => set({ shared: shared ?? [] })));
}
function readOutbox() { quiet(() => outbox().then((items) => set({ outbox: items ?? [] }))); }
function readMembersOf(ws: string) {
  quiet(() => readMembers(ws).then((list) => { const m = new Map(state.members); m.set(ws, list ?? []); set({ members: m }); }));
}
function readProjectsOf(ws: string) {
  quiet(() => workspaceProjects(ws).then((list) => { const p = new Map(state.projects); p.set(ws, list ?? []); set({ projects: p }); }));
}
function readClaim(taskId: string) {
  quiet(() => cardClaim(taskId).then((c) => { const m = new Map(state.claims); m.set(taskId, c ?? null); set({ claims: m }); }));
}

/** A call that may throw before it gives its promise (a screen's test that mocks only some of api.ts). */
const quiet = (f: () => Promise<unknown> | undefined) => { try { f()?.catch(() => {}); } catch { /* not there */ } };

function start() {
  if (started || !teamsHere()) return;
  started = true;
  quiet(() => readYouId().then((you) => set({ you })));
  readWorkspaces();
  readOutbox();
  quiet(() => onWorkspacesChanged(readWorkspaces));
  // HT-171 (TC06): you were removed from a workspace
  quiet(() => onWorkspaceRemoved((name) => { if (name) tell("removed", name, null); }));
  quiet(() => onOutboxChanged((items) => set({ outbox: items })));
  quiet(() => onClaimsChanged((taskId) => {
    if (taskId) { if (state.claims.has(taskId)) readClaim(taskId); return; }
    for (const id of state.claims.keys()) readClaim(id);
  }));
  // a member joined, left or changed role: the open workspaces' members again
  quiet(() => onRowsChanged((table) => {
    if (table !== "actors") return;
    for (const w of state.workspaces ?? []) if (w.openHere) readMembersOf(w.id);
  }));
}

/** Reads again now (Settings' Try again, and after a command that changed something). */
export function refreshTeams() {
  if (!teamsHere()) return;
  readWorkspaces();
  readOutbox();
}
/** Reads one card's claim again (after Take or Release). */
export const refreshClaim = (taskId: string) => { if (teamsHere()) readClaim(taskId); };

/** The store, current. A screen draws again after each change: useState and useEffect rather than useSyncExternalStore,
 *  so the screens' tests that stand in for React's hooks (CloudSettings.test.tsx's) draw it as well. */
export function useTeams(): State {
  const [, setSeen] = useState(version);
  useEffect(() => {
    start();
    const f = () => setSeen(version);
    listeners.add(f);
    // a change between the draw and now
    f();
    return () => { listeners.delete(f); };
  }, []);
  return state;
}

/** HT-142: the ids of the projects that sit under a workspace in the sidebar instead of under Projects. Here, not in
 *  components/teams/SidebarTeams (which loads with import()), as the sidebar is in the start files. */
export function useWorkspaceProjectIds(): Set<string> {
  const t = useTeams();
  return new Set(teamsHere() ? t.shared.map((s) => s.projectId) : []);
}

/** What a project is in Teams here: its workspace (with your role) and whether it is shared from here or a copy; null for
 *  a project of this computer only, and always with TEAMS_ON off. */
export type SharedOf = { workspace: Workspace; mode: "host" | "copy" };
export function useSharedOf(projectId: string | null | undefined): SharedOf | null {
  const t = useTeams();
  return useMemo(() => {
    if (!teamsHere() || !projectId) return null;
    const p = t.shared.find((s) => s.projectId === projectId);
    const w = p && t.workspaces?.find((x) => x.id === p.workspaceId);
    return p && w ? { workspace: w, mode: p.mode } : null;
  }, [t, projectId]);
}

/** HT-171: the changes of this card Hersir Cloud or the secret check refused, oldest first (TC02's deleted card, TC05's
 *  comment that looks like a secret): empty with TEAMS_ON off. */
export function useCardRefusals(taskId: string | null | undefined): OutboxEntry[] {
  const t = useTeams();
  return useMemo(() => (teamsHere() && taskId ? t.outbox.filter((i) => i.refused !== null && i.taskId === taskId) : []), [t.outbox, taskId]);
}

/** The workspace's members (null while they're read). */
export function useMembers(workspaceId: string | null | undefined): WorkspaceMember[] | null {
  const t = useTeams();
  useEffect(() => { if (workspaceId && !state.members.has(workspaceId)) readMembersOf(workspaceId); }, [workspaceId]);
  return workspaceId ? t.members.get(workspaceId) ?? null : null;
}

/** A shared card's claim: undefined while it's read, null when nobody holds it. Read only for a shared card (`shared`). */
export function useClaim(taskId: string, shared: boolean): CardClaim | null | undefined {
  const t = useTeams();
  useEffect(() => { if (shared && teamsHere()) readClaim(taskId); }, [taskId, shared]);
  return shared ? t.claims.get(taskId) : null;
}

/** Reads the claims of these cards once (a board's shared cards), so their tags show. */
export function useClaims(taskIds: string[], on: boolean): Map<string, CardClaim | null> {
  const t = useTeams();
  const key = taskIds.join(",");
  useEffect(() => {
    if (!on || !teamsHere()) return;
    for (const id of taskIds) if (!state.claims.has(id)) readClaim(id);
  }, [key, on]); // eslint-disable-line react-hooks/exhaustive-deps
  return t.claims;
}

/** Your actor ids in a workspace: your member's, and you on this computer. */
export function youIn(t: State, workspaceId: string): Set<string> {
  const ids = new Set<string>();
  if (t.you) ids.add(t.you);
  const w = t.workspaces?.find((x) => x.id === workspaceId);
  if (w?.memberId) ids.add(w.memberId);
  for (const m of t.members.get(workspaceId) ?? []) if (m.isYou) ids.add(m.actorId);
  return ids;
}

const OPEN = (t: Task) => t.stateCategory !== "done" && t.stateCategory !== "cancelled";

/** HT-142: the board's Teams tags for the shared cards among `tasks` (TD18): "Waits for your Take" on an open card
 *  assigned to you that nobody holds (only when your role writes), "Taken by Ana on PC" on one another computer holds.
 *  Their claims are read once each. Empty with TEAMS_ON off. */
export function useTeamTags(tasks: Task[]): Map<string, TeamTag> {
  const t = useTeams();
  const sharedIds = useMemo(() => {
    if (!teamsHere()) return [];
    const projects = new Set(t.shared.map((s) => s.projectId));
    return tasks.filter((x) => x.projectId && projects.has(x.projectId) && OPEN(x)).map((x) => x.id);
  }, [tasks, t.shared]);
  const claims = useClaims(sharedIds, sharedIds.length > 0);
  return useMemo(() => {
    const out = new Map<string, TeamTag>();
    for (const x of tasks) {
      const s = x.projectId ? t.shared.find((p) => p.projectId === x.projectId) : undefined;
      if (!s || !OPEN(x)) continue;
      // made here, not numbered yet (HT-139's KEY-?)
      if (/-\?\d*$/.test(x.identifier)) { out.set(x.id, { kind: "unsent", text: "Numbered once sent" }); continue; }
      const c = claims.get(x.id);
      if (c) { out.set(x.id, { kind: "taken", text: takenTag(c) }); continue; }
      const w = t.workspaces?.find((y) => y.id === s.workspaceId);
      if (c === null && mayWrite(w?.role) && x.assigneeId && youIn(t, s.workspaceId).has(x.assigneeId)) out.set(x.id, { kind: "take", text: "Waits for your Take" });
    }
    return out;
  }, [tasks, t, claims]);
}

/** HT-142: the cards among `tasks` of projects shared in a workspace where your role is Viewer: a viewer changes nothing,
 *  so the board doesn't drag them. Empty with TEAMS_ON off. */
export function useViewOnly(tasks: Task[]): ReadonlySet<string> {
  const t = useTeams();
  return useMemo(() => {
    if (!teamsHere()) return new Set<string>();
    const viewing = new Set(t.shared.filter((s) => t.workspaces?.find((w) => w.id === s.workspaceId)?.role === "viewer").map((s) => s.projectId));
    return new Set(viewing.size === 0 ? [] : tasks.filter((x) => x.projectId && viewing.has(x.projectId)).map((x) => x.id));
  }, [tasks, t]);
}

/** HT-142 (TD30): the shared cards someone assigned to you that nobody holds yet, by workspace, for Waiting for you
 *  (components/teams/AssignedToYou draws them, loaded with import()). Only open cards, only where your role writes; a card
 *  shows once its claim is read and nobody holds it. Empty with TEAMS_ON off and while nothing is shared. */
export type WaitingTakes = { workspace: string; cards: Task[] }[];
export function useWaitingTakes(): WaitingTakes {
  const t = useTeams();
  const on = teamsHere() && t.shared.length > 0;
  const tasks = useData(() => (on ? listTasks({ openOnly: true }) : Promise.resolve([] as Task[])), [on]);
  const mine = useMemo(() => (on ? tasks.data ?? [] : []).filter((x) => {
    const s = x.projectId ? t.shared.find((p) => p.projectId === x.projectId) : undefined;
    const w = s && t.workspaces?.find((y) => y.id === s.workspaceId);
    return !!w && mayWrite(w.role) && !!x.assigneeId && youIn(t, w.id).has(x.assigneeId) && OPEN(x);
  }), [on, tasks.data, t]);
  const claims = useClaims(mine.map((x) => x.id), mine.length > 0);
  return useMemo(() => {
    const out = new Map<string, Task[]>();
    for (const x of mine) {
      if (claims.get(x.id) !== null) continue; // unknown yet, or someone holds it
      const ws = t.workspaces?.find((y) => y.id === t.shared.find((p) => p.projectId === x.projectId)?.workspaceId)?.name ?? "";
      out.set(ws, [...(out.get(ws) ?? []), x]);
    }
    return [...out].map(([workspace, cards]) => ({ workspace, cards }));
  }, [mine, claims, t]);
}
