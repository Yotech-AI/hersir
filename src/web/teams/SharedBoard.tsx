// HT-138 (Teams, HT-d; research 3.7 and 5.1, design/app-web F2): a workspace's shared projects on app.hersir.dev, read-only
// for every role (a viewer and a member see the same board): the desktop's own board (components/Board.tsx, readOnly: no
// drag, no Archive, no Move all) and card page (pages/TaskPage.tsx, `shared`: no edit, no Run, no comment box), their reads
// answered by the workspace's rows (cloud.ts) while they show. A teammate's agent at work is the teal dot with "Frontend for
// Ben"; a card's assignee is a member. Under the board one line says why nothing moves here.
//
// On a phone, HT-153's screens (components/phone/PhoneBoard, PhoneCardPage) with the workspace's addresses.
import { useEffect, useLayoutEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import { Lock } from "lucide-react";
import { getTeam, itemId, listTasks } from "../../api";
import { Board } from "../../components/Board";
import { PhoneBoard, type InWorkspace } from "../../components/phone/PhoneBoard";
import { PhoneCardPage } from "../../components/phone/PhoneCardPage";
import { useCardRuns } from "../../lib/useCardRuns";
import { useData } from "../../lib/useData";
import { useLiveRuns } from "../../lib/useLiveRuns";
import { TaskPage } from "../../pages/TaskPage";
import { Icon } from "../Icon";
import type { Workspace } from "./api";
import { READ_ONLY, cloudScope, cloudVersion, setCloudScope, sharedProjects, subscribeCloud, watchShared, type SharedProject } from "./cloud";
import { boardHref, cardHref, wsHref } from "./route";
import { SHARED_NONE } from "./words";

/** The workspace's shared projects (null while they're first read), read once its pages show. */
export function useShared(ws: string): { list: SharedProject[] | null; error: string | null } {
  useEffect(() => { watchShared(ws); }, [ws]);
  // the third: the same version when the page is drawn to text (a test's renderToStaticMarkup), which React requires
  const v = useSyncExternalStore(subscribeCloud, cloudVersion, cloudVersion);
  return useMemo(() => sharedProjects(ws), [ws, v]);
}

/** Draws `children` once the cloud adapter answers for `ws`, and lets go when they leave, so their first reads already go
 *  to Hersir Cloud's rows and none of them reaches the computer. */
export function InCloud({ ws, children }: { ws: string; children: ReactNode }) {
  const [on, setOn] = useState(() => cloudScope() === ws);
  useLayoutEffect(() => {
    setCloudScope(ws);
    setOn(true);
    return () => setCloudScope(null);
  }, [ws]);
  return on ? <>{children}</> : null;
}

const noop = () => {};

/** The line under the board, where the desktop has its text box. */
const ReadOnlyLine = () => <p className="tm-board-line"><Icon icon={Lock} size={16} /><span>{READ_ONLY}</span></p>;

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
  return <InCloud ws={w.id}><BoardOf key={p.id} w={w} p={p} /></InCloud>;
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
  const open = (id: string) => {
    const t = list.find((x) => x.id === id);
    if (t) location.hash = cardHref(w.id, t.identifier);
  };
  const error = tasks.error ?? team.error;
  return (
    <>
      <div className="topbar"><div className="crumbs"><a href={wsHref(w.id)}>{w.name}</a><span className="sep">/</span><b>{p.name}</b></div></div>
      {error && <div className="error-banner" role="alert">{error}</div>}
      <div className="board-wrap tm-board" data-project={p.id}>
        {team.data && tasks.data && <Board readOnly tasks={list} states={team.data.states} onMove={noop} onOpen={open} working={working} members={members}
          runs={runs} now={now} />}
      </div>
      <ReadOnlyLine />
    </>
  );
}

/** #/ws/<id>/card/<KEY-n> at a computer's width: the desktop's card page, read-only. */
export function SharedCardPage({ w, id }: { w: Workspace; id: string }) {
  const shared = useShared(w.id);
  return (
    <InCloud ws={w.id}>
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
  return <TaskPage key={card.data} id={card.data} shared={{ crumbs, projectHref: boardHref(w.id, p?.id) }} />;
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
