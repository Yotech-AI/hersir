// HT-138 (Teams, HT-d; research 3.7 and 5.1, design/app-web F2): a workspace's shared projects on app.hersir.dev, read-only
// for every role (a viewer and a member see the same board): the desktop's own board (components/Board.tsx, readOnly: no
// drag, no Archive, no Move all) and card page (pages/TaskPage.tsx, `shared`: no edit, no Run, no comment box), their reads
// answered by the workspace's rows (cloud.ts) while they show. A teammate's agent at work is the teal dot with "Frontend for
// Ben"; a card's assignee is a member. Under the board one line says why nothing moves here.
//
// On a phone, HT-153's screens (components/phone/PhoneBoard, PhoneCardPage) with the workspace's addresses.
//
// HT-171: whose each card is, from Hersir Cloud's claims (cloud.ts, `GET …/claims`), as on the desktop: a held card that
// no agent works on now says "Taken by Ana on PC" on the board (one an agent works on keeps "Frontend for Ben", teal); the
// card has Taken by in its properties and, in its Agent run, "Frontend Agent for Ben Smit is working · 12 min" and "Taken by
// Ben Smit on MacBook · Claude Code, Opus 5.5" while the holder's run goes.
//
// HT-142 (HT-f): writable for members and up (HC-d): cards drag between columns, Add a card makes one at the bottom of a
// column (Hersir Cloud numbers it), and the card page edits its title, texts, priority and assignee (the workspace's members,
// and Assign to me) and takes comments; each goes up as a change (cloud.ts) and shows on every computer from the feed. A
// viewer's board and card stay as HT-138 drew them, with "You can only view Yotech's projects." under the board, and
// nothing that writes.
import { useEffect, useLayoutEffect, useMemo, useState, useSyncExternalStore, type FormEvent, type ReactNode } from "react";
import { Eye, Lock, Plus } from "lucide-react";
import { getTeam, itemId, listTasks, moveTask } from "../../api";
import { takenTag, viewerLine } from "../../lib/teams";
import { Board, type TeamTag } from "../../components/Board";
import { PhoneBoard, type InWorkspace } from "../../components/phone/PhoneBoard";
import { PhoneCardPage } from "../../components/phone/PhoneCardPage";
import { useCardRuns } from "../../lib/useCardRuns";
import { useData } from "../../lib/useData";
import { useLiveRuns } from "../../lib/useLiveRuns";
import { TaskPage } from "../../pages/TaskPage";
import { Icon } from "../Icon";
import type { Workspace } from "./api";
import {
  READ_ONLY, addCard, cloudClaim, cloudClaims, cloudRunSummaries, cloudScope, cloudVersion, cloudWrites, setCloudRole, setCloudScope, sharedProjects,
  subscribeCloud, watchShared, workspaceMembers, type SharedProject,
} from "./cloud";
import { boardHref, cardHref, wsHref } from "./route";
import { SHARED_NONE, planEndedLine } from "./words";

/** The workspace's shared projects (null while they're first read), read once its pages show. */
export function useShared(ws: string): { list: SharedProject[] | null; error: string | null } {
  useEffect(() => { watchShared(ws); }, [ws]);
  // the third: the same version when the page is drawn to text (a test's renderToStaticMarkup), which React requires
  const v = useSyncExternalStore(subscribeCloud, cloudVersion, cloudVersion);
  return useMemo(() => sharedProjects(ws), [ws, v]);
}

/** Draws `children` once the cloud adapter answers for `ws`, and lets go when they leave, so their first reads already go
 *  to Hersir Cloud's rows and none of them reaches the computer. HT-142: `w`, the workspace with your role, so the adapter
 *  knows whether you write. */
export function InCloud({ ws, w, children }: { ws: string; w?: Workspace; children: ReactNode }) {
  const [on, setOn] = useState(() => cloudScope() === ws);
  useLayoutEffect(() => {
    if (w) setCloudRole(w.id, w.role, w.memberId, over(w));
    setCloudScope(ws);
    setOn(true);
    return () => setCloudScope(null);
  }, [ws, w?.role, w?.memberId, w?.status]); // eslint-disable-line react-hooks/exhaustive-deps
  return on ? <>{children}</> : null;
}

const noop = () => {};

/** HT-186: the workspace's plan ended: Hersir Cloud takes no change of its boards from anyone (`402 plan_required`). */
const over = (w: Workspace) => w.status === "read_only" || w.status === "lapsed";

/** The line under the board, where the desktop has its text box: a viewer's (HT-142), or why nobody writes. */
const ReadOnlyLine = ({ w }: { w: Workspace }) => (
  <p className="tm-board-line"><Icon icon={over(w) || w.role !== "viewer" ? Lock : Eye} size={16} />
    <span>{over(w) ? planEndedLine(w.name) : w.role === "viewer" ? viewerLine(w.name) : READ_ONLY}</span></p>
);

/** A sentence in the page's middle: reading, an error, or no shared project yet. */
const Note = ({ children, alert }: { children: ReactNode; alert?: boolean }) =>
  <div className="content host-only" role={alert ? "alert" : "status"}><p>{children}</p></div>;

/** The project a board address names: its own, else the first. */
const pick = (list: SharedProject[], id?: string) => list.find((p) => p.id === id) ?? list[0] ?? null;

/** #/ws/<id>/board[/<project id>] at a computer's width: the project's columns and cards. */
export function SharedBoardPage({ w, project }: { w: Workspace; project?: string }) {
  const shared = useShared(w.id);
  if (!shared.list) return <Note alert={!!shared.error}>{shared.error ?? "Reading the shared projects…"}</Note>;
  const p = pick(shared.list, project);
  if (!p) {
    return (
      <>
        <div className="topbar"><div className="crumbs"><a href={wsHref(w.id)}>{w.name}</a><span className="sep">/</span><b>Board</b></div></div>
        <Note>{SHARED_NONE}</Note>
      </>
    );
  }
  return <InCloud ws={w.id} w={w}><BoardOf key={p.id} w={w} p={p} /></InCloud>;
}

function BoardOf({ w, p }: { w: Workspace; p: SharedProject }) {
  const tasks = useData(() => listTasks({ projectId: p.id }), [p.id]);
  const team = useData(() => getTeam(p.teamId), [p.teamId ?? ""]);
  const live = useLiveRuns();
  const members = useMemo(() => team.data?.members ?? [], [team.data]);
  // a teammate's agent at work: "Frontend for Ben", with the teal dot
  const working = useMemo(() => new Map(live.map((r) => [r.taskId, members.find((m) => m.actorId === r.agentId)?.name ?? "An agent"])), [live, members]);
  const { runs, now } = useCardRuns(live);
  const list = tasks.data ?? [];
  // HT-171: "Taken by Ana on PC" on a held card no agent works on now
  const v = useSyncExternalStore(subscribeCloud, cloudVersion, cloudVersion);
  const tags = useMemo(() => {
    const out = new Map<string, TeamTag>();
    for (const [id, c] of cloudClaims(w.id)) if (!working.has(id)) out.set(id, { kind: "taken", text: takenTag(c) });
    return out;
  }, [w.id, v, working]); // eslint-disable-line react-hooks/exhaustive-deps
  const open = (id: string) => {
    const t = list.find((x) => x.id === id);
    if (t) location.hash = cardHref(w.id, t.identifier);
  };
  const [moveErr, setMoveErr] = useState<string | null>(null);
  const writes = cloudWrites(w.id);
  const move = (id: string, stateId: string, sortKey: string) => { setMoveErr(null); moveTask(id, stateId, sortKey).catch((e) => setMoveErr(String(e instanceof Error ? e.message : e))); };
  const error = moveErr ?? tasks.error ?? team.error;
  return (
    <>
      <div className="topbar"><div className="crumbs"><a href={wsHref(w.id)}>{w.name}</a><span className="sep">/</span><b>{p.name}</b></div></div>
      {error && <div className="error-banner" role="alert">{error}</div>}
      {writes && team.data && <AddCard w={w} p={p} states={team.data.states} />}
      <div className="board-wrap tm-board" data-project={p.id}>
        {team.data && tasks.data && <Board readOnly={!writes} tasks={list} states={team.data.states} onMove={writes ? move : noop} onOpen={open} working={working}
          members={members} runs={runs} now={now} teamTags={tags} />}
      </div>
      {!writes && <ReadOnlyLine w={w} />}
    </>
  );
}

/** Add a card (HT-142): its title and its column (the first open one first); Hersir Cloud gives it its number. */
function AddCard({ w, p, states }: { w: Workspace; p: SharedProject; states: { id: string; name: string; category: string; sortKey: string }[] }) {
  const cols = useMemo(() => [...states].filter((s) => s.category !== "done" && s.category !== "cancelled")
    .sort((a, b) => (a.sortKey < b.sortKey ? -1 : 1)), [states]);
  const first = cols.find((s) => s.category !== "backlog") ?? cols[0];
  const [title, setTitle] = useState("");
  const [col, setCol] = useState(first?.id ?? "");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { if (!col && first) setCol(first.id); }, [first, col]);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!title.trim() || !col) return;
    setBusy(true);
    setErr(null);
    addCard(w.id, p.id, col, title).then(() => setTitle("")).catch((x) => setErr(String(x instanceof Error ? x.message : x))).finally(() => setBusy(false));
  };
  return (
    <form className="tm-add" onSubmit={submit} aria-label="Add a card">
      <input className="input" aria-label="Title of the new card" placeholder="Add a card: its title" value={title} disabled={busy}
        onChange={(e) => setTitle(e.target.value)} maxLength={300} />
      <select className="select" aria-label="Column" value={col} onChange={(e) => setCol(e.target.value)} disabled={busy}>
        {cols.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
      </select>
      <button type="submit" className="btn sm primary" disabled={busy || !title.trim() || !col}><Plus className="icon" />Add a card</button>
      {err && <span className="error" role="alert" style={{ color: "var(--danger)", fontSize: "var(--fs-sm)" }}>{err}</span>}
    </form>
  );
}

/** #/ws/<id>/card/<KEY-n> at a computer's width: the desktop's card page, read-only. */
export function SharedCardPage({ w, id }: { w: Workspace; id: string }) {
  const shared = useShared(w.id);
  return (
    <InCloud ws={w.id} w={w}>
      <SharedCard w={w} id={id} projects={shared.list ?? []} />
    </InCloud>
  );
}

function SharedCard({ w, id, projects }: { w: Workspace; id: string; projects: SharedProject[] }) {
  // the card's project, from its key (HT-12 is HT's)
  const key = id.includes("-") ? id.slice(0, id.lastIndexOf("-")) : "";
  const p = projects.find((x) => x.key.toUpperCase() === key.toUpperCase()) ?? null;
  // the card's own id, as the card page compares it with the runs going now
  const card = useData(() => itemId("task", id), [id]);
  const crumbs = <><a href={wsHref(w.id)}>{w.name}</a><span className="sep">/</span>
    {p && <><a href={boardHref(w.id, p.id)}>{p.name}</a><span className="sep">/</span></>}</>;
  if (card.error && !card.data) return <Note alert>{card.error}</Note>;
  if (!card.data) return null;
  const writes = cloudWrites(w.id);
  // HT-171: whose it is, and the holder's run (read again as the workspace's rows and claims change: useShared draws this)
  return <TaskPage key={card.data} id={card.data} shared={{ crumbs, projectHref: boardHref(w.id, p?.id), writable: writes, workspace: w.name,
    members: workspaceMembers(w.id), you: writes ? w.memberId : null, claim: cloudClaim(w.id, card.data), runs: cloudRunSummaries(w.id, card.data) }} />;
}

/** On a phone: HT-153's board with the workspace's addresses. */
export function SharedPhoneBoard({ w, project, menu }: { w: Workspace; project?: string; menu: ReactNode }) {
  const links: InWorkspace = useMemo(() => ({
    card: (identifier: string) => cardHref(w.id, identifier), project: (id: string) => boardHref(w.id, id), none: SHARED_NONE, line: READ_ONLY,
  }), [w.id]);
  return <InCloud ws={w.id}><PhoneBoard project={project} ask host={null} menu={menu} places={null} shared={links} /></InCloud>;
}

/** On a phone: HT-153's card page, Back to its project's board, without the text box. */
export function SharedPhoneCard({ w, id }: { w: Workspace; id: string }) {
  return <InCloud ws={w.id}><PhoneCardPage id={id} board={(projectId) => boardHref(w.id, projectId)} /></InCloud>;
}

/** The workspace's side at a computer's width: its shared projects, each opening its board. `current`: the board's project
 *  ("" for the first; null: no board shows). */
export function SharedProjectsNav({ w, current }: { w: Workspace; current: string | null }) {
  const { list } = useShared(w.id);
  if (!list || list.length === 0) return null;
  return (
    <div className="nav-section">
      <div className="nav-label">Projects</div>
      {list.map((p, i) => {
        const on = current !== null && (p.id === current || (current === "" && i === 0));
        return (
          <a key={p.id} className={`nav-item${on ? " on" : ""}`} href={boardHref(w.id, p.id)} aria-current={on ? "page" : undefined} data-project={p.id}>
            <span className="dot" style={{ background: p.color ?? "var(--text-3)" }} aria-hidden="true" /><span>{p.name}</span></a>
        );
      })}
    </div>
  );
}

/** The Overview's Shared projects: each with its key, opening its board; or the sentence while none is shared. */
export function SharedProjectsSection({ w }: { w: Workspace }) {
  const { list, error } = useShared(w.id);
  const none = list !== null && list.length === 0;
  return (
    <div className="ws-sec">
      <h2>Shared projects{none && <> <span className="faint">none yet</span></>}</h2>
      {error && !list ? <p className="tm-note" role="alert">{error}</p>
        : none || !list ? <p className="faint tm-flat">{list ? SHARED_NONE : "Reading the shared projects…"}</p> : (
          <div className="ws-rows">
            {list.map((p) => (
              <a key={p.id} className="ws-row tm-project" href={boardHref(w.id, p.id)} data-project={p.id}>
                <span className="dot" style={{ background: p.color ?? "var(--text-3)" }} aria-hidden="true" />
                <div className="grow"><b>{p.name}</b><span className="mono faint">{p.key}</span></div>
              </a>
            ))}
          </div>
        )}
    </div>
  );
}
