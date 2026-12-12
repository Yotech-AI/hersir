// Tasks (and the Inbox): Paperclip-style list grouped by column, or the board. The Inbox is always the list. View options are remembered on this device.
// HT-31: under the board and the list, the chat's text box (components/BoardAsk.tsx).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowUpDown, Check, Columns3, Layers, List, ListFilter, LoaderCircle, Plus, StepForward, Trash2, X } from "lucide-react";
import { continueAfterRunForMe, dismissChat, dismissItem, getTeam, listChatThreads, listProjects, listTasks, listTeams, listUsers, moveTask, restoreTask, archiveTask,
  moveTasks, archiveTasks, restoreTasks } from "../api";
import { archivedText, movedText, skippedIds, skippedNote, toBottom } from "../lib/bulk";
import { go, href } from "../router";
import { useData } from "../lib/useData";
import { cardsOfTeam, shownTeam, teamOfProject, useCurrentTeam } from "../lib/team";
import { useLiveRuns } from "../lib/useLiveRuns";
import { PENDING_MS } from "../lib/usePending";
import { askLabel, asksToRun, chatLabel, chatLabelTitle, hasPending, needsYou, waitingChats } from "../lib/inbox";
import { useWaitingItems } from "../lib/waiting";
import { relTime } from "../lib/format";
import { modKey } from "../lib/keys";
import { useFold } from "../lib/useFold";
import type { ChatItem, ChatThread, Team } from "../types";
import { filterCount, filterTasks, groupTasks, sortTasks, type Filter, type GroupBy, type SortBy } from "../lib/taskView";
import type { Task } from "../types";
import { Board } from "../components/Board";
import { TaskList } from "../components/TaskList";
import { useReviewShots } from "../components/screenshots/ShotSign";
import { Popover } from "../components/Popover";
import { ArchivedCards } from "../components/ArchivedCards";
import { RunForMe } from "../components/RunForMe";
import { BoardAsk } from "../components/BoardAsk";

/** A message at the bottom right; with `undo`, an Undo button (after archiving a card). */
type Toast = { text: string; undo?: () => void };

type View = "list" | "board";
function readPref<T>(k: string, fallback: T): T { try { const v = localStorage.getItem(k); return v === null ? fallback : (JSON.parse(v) as T); } catch { return fallback; } }
function writePref(k: string, v: unknown) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* private mode */ } }
function usePref<T>(k: string, fallback: T): [T, (v: T) => void] {
  const [v, setV] = useState<T>(() => readPref(k, fallback));
  return [v, (n: T) => { setV(n); writePref(k, n); }];
}

/** How long typing in the search pauses before the filter is written on this device. */
export const KEEP_AFTER_MS = 400;

function writeFilter(f: Filter) {
  writePref("gizai-task-filter", { ...f, projectId: undefined, text: undefined });
}

/** Where the project filter was kept until GA-372. The project is in the address now (#/tasks/project/<id>), so a value
 *  kept there by an older Hersir is cleared, once, and never written again. */
const OLD_PROJECT_KEY = "gizai-task-project";
function forgetOldProject() {
  try { if (localStorage.getItem(OLD_PROJECT_KEY) !== null) localStorage.removeItem(OLD_PROJECT_KEY); } catch { /* private mode */ }
}

/** The filter, kept on this device (its search text only while the page shows), without the project: that is the
 *  page's address (GA-372). Typing in the search writes it once the typing pauses, not per keystroke (GA-190); a pick in
 *  Filters writes it at once, and leaving the page writes what still waits. */
function useKeptFilter(): [Filter, (f: Filter) => void] {
  const [filter, setFilterState] = useState<Filter>(() => { forgetOldProject(); return { ...readPref<Filter>("gizai-task-filter", {}), projectId: undefined }; });
  const shown = useRef(filter);
  const waiting = useRef<{ f: Filter; timer: ReturnType<typeof setTimeout> } | null>(null);
  const flush = useCallback(() => {
    const w = waiting.current;
    if (!w) return;
    clearTimeout(w.timer);
    waiting.current = null;
    writeFilter(w.f);
  }, []);
  useEffect(() => flush, [flush]);
  const setFilter = useCallback((f: Filter) => {
    const typed = JSON.stringify({ ...f, text: undefined }) === JSON.stringify({ ...shown.current, text: undefined });
    shown.current = f;
    setFilterState(f);
    if (waiting.current) clearTimeout(waiting.current.timer);
    waiting.current = { f, timer: setTimeout(flush, KEEP_AFTER_MS) };
    if (!typed) flush();
  }, [flush]);
  return [filter, setFilter];
}

/** The top of the Inbox: what the Chief asks in the main chat that waits for you (`items`, HT-7), and the chats that wait for you
 *  (those with calls of the Chief's that wait for your approval; on a computer with an older Hersir also the chats the Chief
 *  started). A click opens the chat, at what was asked; × dismisses it. A chat with calls that wait stays until you approved or
 *  discarded each, in the chat. */
function LeadChats({ items, chats, onDismissItem, onDismiss }: { items: ChatItem[]; chats: ChatThread[]; onDismissItem: (id: string) => void; onDismiss: (id: string) => void }) {
  return (
    <section className="lead-chats" aria-label="From the Chief">
      <div className="section-head"><h3>From the Chief</h3><span className="faint">{items.length + chats.length}</span></div>
      <div className="panel">
        {items.map((i) => (
          <div key={i.id} className="panel-row lead-chat">
            <a className="grow ellipsis" href={href({ page: "chat", item: i.id })}><span className="badge needs" title="The Chief asks you this">{askLabel(i)}</span> {i.title}</a>
            {i.tasks.map((t) => <span key={t} className="id">{t}</span>)}
            <span className="faint">{relTime(i.createdAt)}</span>
            <button className="btn ghost sm icon-only" aria-label={`Dismiss ${i.title}`} title="Dismiss" onClick={() => onDismissItem(i.id)}><X className="icon" /></button>
          </div>
        ))}
        {chats.map((c) => (
          <div key={c.id} className="panel-row lead-chat">
            <a className="grow ellipsis" href={href({ page: "chat", id: c.id })}><span className="badge needs" title={chatLabelTitle(c)}>{chatLabel(c)}</span> {c.title}</a>
            {hasPending(c) && <span className="faint">{c.pendingActions === 1 ? "1 to approve" : `${c.pendingActions} to approve`}</span>}
            {(c.tasks ?? []).map((t) => <span key={t} className="id">{t}</span>)}
            <span className="faint">{relTime(c.updatedAt)}</span>
            {c.kind && c.waiting && <button className="btn ghost sm icon-only" aria-label={`Dismiss ${c.title}`} title="Dismiss" onClick={() => onDismiss(c.id)}><X className="icon" /></button>}
          </div>
        ))}
      </div>
    </section>
  );
}

/** One card of Run this for me: what its agent asks you to run, and Done, continue, which continues its run. Once that
 *  starts, the hold is gone and the card leaves the Inbox. */
function RunForMeCard({ task, agent }: { task: Task; agent?: string | null }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  // Busy until the card leaves the Inbox (its hold is cleared as the run starts); a missed reload never leaves it spinning.
  const done = () => {
    setBusy(true);
    setErr(null);
    continueAfterRunForMe(task.id).then(() => setTimeout(() => setBusy(false), PENDING_MS), (e) => { setBusy(false); setErr(String(e)); });
  };
  return (
    <div className="panel-row run-for-me-card">
      <a className="ellipsis" href={href({ page: "task", id: task.id })}><span className="id">{task.identifier}</span> {task.title}</a>
      <RunForMe commands={task.runForMe ?? []} agent={agent}
        action={<button className="btn sm primary" disabled={busy} aria-busy={busy || undefined} onClick={done}>
          {busy ? <><LoaderCircle className="icon spin" />Continuing…</> : <><StepForward className="icon" />Done, continue</>}</button>} />
      {err && <div role="alert" style={{ color: "var(--danger)" }}>{err}</div>}
    </div>
  );
}

/** The top of the Inbox, after the Team Lead's chats: cards on hold whose agent asks you to run commands it may not run. */
function RunForMeCards({ tasks, agentOf }: { tasks: Task[]; agentOf: (t: Task) => string | null }) {
  return (
    <section className="lead-chats" aria-label="Run this for me">
      <div className="section-head"><h3>Run this for me</h3><span className="faint">{tasks.length}</span></div>
      <div className="panel">{tasks.map((t) => <RunForMeCard key={t.id} task={t} agent={agentOf(t)} />)}</div>
    </section>
  );
}

const SORTS: [SortBy, string][] =[["updated", "Last updated"], ["priority", "Priority"], ["title", "Title"], ["id", "ID"], ["manual", "Board order"]];
const GROUPS: [GroupBy, string][] = [["status", "Column"], ["assignee", "Assignee"], ["project", "Project"], ["priority", "Priority"], ["none", "No grouping"]];

/** `project`: the project whose tasks show, from the address (#/tasks/project/<id>, GA-372); none, every project's. */
export function TasksPage({ initialView, onNewTask, inboxFor, project: projectId }: { initialView?: View; onNewTask: (stateId?: string) => void; inboxFor?: string;
  project?: string }) {
  const inbox = inboxFor !== undefined;
  // the page shown, so a project picked in Filters stays on it: the Inbox, the board or the list
  const here = inbox ? "inbox" : initialView === "board" ? "board" : "tasks";
  // The board is the default view (2026-10-07); the key changed so an earlier "list" choice doesn't hide that.
  // The Inbox has no board (GA-2): it lists what needs you, so a board of columns only confuses.
  const [pickedView, setView] = usePref<View>("gizai-tasks-view", initialView ?? "board");
  const view: View = inbox ? "list" : pickedView;
  const [sort, setSort] = usePref<SortBy>("gizai-task-sort", "updated");
  const [group, setGroup] = usePref<GroupBy>("gizai-task-group", "status");
  const [kept, setKept] = useKeptFilter();
  // GA-372: the project is the address's; the rest of the filter is kept on this device. A project picked or cleared in
  // Filters goes to its address (#/tasks/project/<id>) or to #/tasks, so Back returns to it.
  const filter: Filter = useMemo(() => ({ ...kept, projectId: projectId ?? null }), [kept, projectId]);
  const setFilter = (f: Filter) => {
    setKept({ ...f, projectId: undefined });
    const to = f.projectId ?? undefined;
    if (to !== projectId) go(to ? { page: here, project: to } : { page: here });
  };
  // GA-225: with more than one team the board shows one team at a time, the one picked here, on the Team page or in the
  // sidebar (none picked: the first team); the Inbox shows every team's cards. With one team, everything as before.
  const [picked, setPicked] = useCurrentTeam();
  const { data: team, error: teamErr } = useData(() => getTeam(picked), [picked]);
  const { data: projects } = useData(() => listProjects(), [], { counts: false });
  const { data: people } = useData(() => listUsers(), [], { counts: false });
  const { data: fetched, error } = useData(() => listTasks({}));
  const { data: threads, reload: reloadThreads } = useData(() => (inbox ? listChatThreads() : Promise.resolve([] as ChatThread[])), [inbox]);
  const { data: teams } = useData(() => listTeams(), [], { counts: false });
  const several = (teams?.length ?? 0) > 1;
  const { data: allTeams } = useData(() => (inbox && teams && teams.length > 1 ? Promise.all(teams.map((t) => getTeam(t.id))) : Promise.resolve(null)),
    [inbox, (teams ?? []).map((t) => t.id).join(",")]);
  // A pick that isn't one of the teams (another data folder's) goes back to the first team, here, on the Team page and in
  // the sidebar.
  useEffect(() => { if (teams?.length && picked && shownTeam(teams, picked) !== picked) setPicked(null); }, [teams, picked]); // eslint-disable-line react-hooks/exhaustive-deps
  const chats = useMemo(() => (inbox ? waitingChats(threads ?? []) : []), [inbox, threads]);
  const fromChief = useWaitingItems(inbox);
  const items = inbox ? fromChief ?? [] : [];
  const asked = items.length + chats.length;
  const dismiss = (id: string) => dismissChat(id).then(reloadThreads).catch((e) => setToast({ text: `Couldn't dismiss the chat: ${e}` }));
  const dismissAsked = (id: string) => dismissItem(id).catch((e) => setToast({ text: `Couldn't dismiss it: ${e}` }));
  // GA-421: kept cards (useData) show in the first render
  const [tasks, setTasks] = useState<Task[]>(() => fetched ?? []);
  useEffect(() => { if (fetched) setTasks(fetched); }, [fetched]);
  const tasksRef = useRef(tasks);
  tasksRef.current = tasks;
  const [toast, setToast] = useState<Toast | null>(null);
  useEffect(() => { if (!toast) return; const t = setTimeout(() => setToast(null), toast.undo ? 8000 : 5000); return () => clearTimeout(t); }, [toast]);
  const [bin, setBin] = useState(false);
  // An address with a project that isn't there (removed, or another data folder's) shows every project, in its place.
  useEffect(() => { if (projects && projectId && !projects.some((p) => p.id === projectId)) window.location.replace(href({ page: here })); }, [projects, projectId, here]);
  // With more than one team, a project's tasks show on its team's board: arriving at a project's address picks its team,
  // once (Back, a link, the chat's board); picking another team after that goes to every project of that team.
  const synced = useRef<string | null>(null);
  useEffect(() => {
    if (!projectId) { synced.current = null; return; }
    if (inbox || !projects || !teams?.length || synced.current === projectId) return;
    synced.current = projectId;
    const want = teamOfProject(projectId, projects, teams[0].id);
    if (teams.length > 1 && shownTeam(teams, picked) !== want) setPicked(want);
  }, [inbox, projectId, projects, teams]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // not while typing in the Chief's text box at the bottom (HT-31)
      if ((e.target as Element | null)?.closest?.(".cm-editor")) return;
      if (!inbox && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") { e.preventDefault(); setView(view === "list" ? "board" : "list"); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // The boards shown: the picked team's; in the Inbox with more than one team, every team's (their columns in team order,
  // each named with its team).
  const boards: Team[] = useMemo(() => (inbox && allTeams ? allTeams : team ? [team] : []), [inbox, allTeams, team]);
  const states = useMemo(() => boards.flatMap((b) => [...b.states].sort((a, c) => (a.sortKey < c.sortKey ? -1 : 1))
    .map((s) => (boards.length > 1 ? { ...s, name: `${s.name} · ${b.name}` } : s))), [boards]);
  const members = useMemo(() => boards.flatMap((b) => b.members), [boards]);
  const live = useLiveRuns();
  const working = useMemo(() => new Map(live.map((r) => [r.taskId, members.find((m) => m.actorId === r.agentId)?.name ?? "An agent"])), [live, members]);
  // GA-225: the board and the list have the picked team's cards: those of its projects, and with the first team those
  // without a project. Not before the projects are read, so no other team's card flashes by.
  const firstTeam = teams?.[0]?.id;
  const teamTasks = useMemo(() => (inbox || !several ? tasks : team && projects && firstTeam ? cardsOfTeam(tasks, projects, team.id, firstTeam) : []),
    [tasks, inbox, several, team, projects, firstTeam]);
  // Run this for me: in the Inbox these cards show on top with their commands, not in the list as well.
  const asks = useMemo(() => (inbox ? sortTasks(tasks.filter(asksToRun), "updated") : []), [tasks, inbox]);
  const shown = useMemo(() => {
    const base = inbox ? tasks.filter((t) => needsYou(t, inboxFor!) && !asksToRun(t)) : teamTasks;
    return sortTasks(filterTasks(base, filter), sort);
  }, [tasks, teamTasks, filter, sort, inbox, inboxFor]);
  const groups = useMemo(() => groupTasks(shown, group, states), [shown, group, states]);
  // GA-185: a Review card with screenshots has the sign on the board, and says "6 screenshots" in the Inbox.
  const shots = useReviewShots(inbox ? tasks : view === "board" ? teamTasks : null);

  const onMove = useCallback(async (id: string, stateId: string, sortKey: string) => {
    const before = tasksRef.current;
    const st = states.find((s) => s.id === stateId);
    setTasks((ts) => ts.map((t) => t.id === id ? { ...t, stateId, sortKey, stateName: st?.name ?? t.stateName, stateCategory: st?.category ?? t.stateCategory } : t));
    try { await moveTask(id, stateId, sortKey); }
    catch (e) { setTasks(before); setToast({ text: `Couldn't move ${before.find((x) => x.id === id)?.identifier ?? "the task"}: ${e}` }); }
  }, [states]);

  // Archive (a card in Done): it leaves the board at once; Undo in the toast restores it to the bottom of Done.
  const onArchive = useCallback(async (t: Task) => {
    const before = tasksRef.current;
    setTasks((ts) => ts.filter((x) => x.id !== t.id));
    try {
      await archiveTask(t.id);
      const undo = () => {
        setToast(null);
        restoreTask(t.id).catch((e) => setToast({ text: `Couldn't restore ${t.identifier}: ${e}` }));
      };
      setToast({ text: `${t.identifier} archived`, undo });
    } catch (e) { setTasks(before); setToast({ text: `Couldn't archive ${t.identifier}: ${e}` }); }
  }, []);

  // GA-306: several cards of Deploy at once (Move all, a selection's Move to), to the bottom of `toId` in their order. They
  // show there at once; a card the backend skips goes back, and the toast names it. Undo puts the moved ones back at the
  // bottom of the column they came from, in their order.
  const onMoveMany = useCallback(async (list: Task[], fromId: string, toId: string) => {
    const from = states.find((s) => s.id === fromId), to = states.find((s) => s.id === toId);
    if (!to || list.length === 0) return;
    const before = tasksRef.current;
    const ids = list.map((t) => t.id);
    setTasks((ts) => toBottom(ts, ids, to));
    try {
      const r = await moveTasks(ids, toId);
      const back = skippedIds(list, r.skipped);
      if (back.size) setTasks((ts) => ts.map((t) => (back.has(t.id) ? before.find((b) => b.id === t.id) ?? t : t)));
      const moved = list.filter((t) => r.done.includes(t.id));
      const undo = from && moved.length > 0 ? () => {
        setToast(null);
        const prev = tasksRef.current;
        const again = moved.map((t) => t.id);
        setTasks((ts) => toBottom(ts, again, from));
        moveTasks(again, fromId).then(
          (u) => { if (u.skipped.length) setToast({ text: `Couldn't move every card back. ${skippedNote(u.skipped)}` }); },
          (e) => { setTasks(prev); setToast({ text: `Couldn't move the cards back to ${from.name}: ${e}` }); });
      } : undefined;
      setToast({ text: movedText(moved.map((t) => t.identifier), to.name, r.skipped), undo });
    } catch (e) {
      setTasks(before);
      setToast({ text: `Couldn't move ${list.length === 1 ? list[0].identifier : `${list.length} cards`} to ${to.name}: ${e}` });
    }
  }, [states]);

  // GA-306: several cards of a Done column at once (Archive all, a selection's Archive): they leave the board at once; a
  // card the backend skips comes back, and the toast names it. Undo restores the archived ones to the bottom of Done.
  const onArchiveMany = useCallback(async (list: Task[]) => {
    if (list.length === 0) return;
    const before = tasksRef.current;
    const ids = new Set(list.map((t) => t.id));
    setTasks((ts) => ts.filter((t) => !ids.has(t.id)));
    try {
      const r = await archiveTasks(list.map((t) => t.id));
      const back = skippedIds(list, r.skipped);
      if (back.size) setTasks((ts) => [...ts, ...before.filter((t) => back.has(t.id) && !ts.some((x) => x.id === t.id))]);
      const gone = list.filter((t) => r.done.includes(t.id));
      const undo = gone.length > 0 ? () => {
        setToast(null);
        const prev = tasksRef.current;
        const again = gone.map((t) => t.id);
        const col = { id: gone[0].stateId, name: gone[0].stateName, category: gone[0].stateCategory };
        setTasks((ts) => toBottom([...ts, ...gone.filter((t) => !ts.some((x) => x.id === t.id))], again, col));
        restoreTasks(again).then(
          (u) => { if (u.skipped.length) setToast({ text: `Couldn't restore every card. ${skippedNote(u.skipped)}` }); },
          (e) => { setTasks(prev); setToast({ text: `Couldn't restore ${gone.length === 1 ? gone[0].identifier : "the cards"}: ${e}` }); });
      } : undefined;
      setToast({ text: archivedText(gone.map((t) => t.identifier), r.skipped), undo });
    } catch (e) {
      setTasks(before);
      setToast({ text: `Couldn't archive ${list.length === 1 ? list[0].identifier : `${list.length} cards`}: ${e}` });
    }
  }, []);

  // the same function on each render, so the board's memoised cards that didn't change don't draw again (GA-190)
  const openCard = useCallback((id: string) => go({ page: "task", id }), []);

  const project = projects?.find((p) => p.id === filter.projectId);
  const nFilters = filterCount(filter);
  const agents = members.filter((m) => m.kind === "agent");
  const noProjects = projects !== null && projects.length === 0;
  // With more than one team, Filters → Project offers the picked team's projects (the Inbox: every project).
  const teamProjects = (projects ?? []).filter((p) => inbox || !several || !team || !firstTeam || teamOfProject(p.id, projects ?? [], firstTeam) === team.id);
  // Another team: a project filter of the team shown before goes, so the board doesn't stay empty.
  const onTeam = (id: string) => {
    setPicked(id);
    if (filter.projectId && firstTeam && teamOfProject(filter.projectId, projects ?? [], firstTeam) !== id) setFilter({ ...filter, projectId: null });
  };
  // GA-300: in a narrow island (900px wide) the toolbar folds so nothing on it is cut off: first Filters, Sort and Group
  // become icon buttons, their names in their tooltips (Filters keeps its count); then New task too, and the search and
  // the team box give up width. The CSS for each level is under .island-toolbar[data-fold] in app.css.
  const barRef = useRef<HTMLDivElement>(null);
  // what the toolbar holds: the Team box is as wide as its longest team name
  const teamBox = several && !inbox && team ? (teams ?? []).map((t) => t.name).join("/") : "";
  const fold = useFold(barRef, 2, `${inbox}|${view}|${nFilters}|${teamBox}`);

  return (
    <>
      <div className="topbar">
        <div className="crumbs">
          {/* a project's tasks (GA-372): its name, a link to its page, and × back to every project's */}
          {project && <><span className="crumb-project"><a href={href({ page: "project", id: project.id })}>{project.name}</a>
            <a className="btn ghost sm icon-only" href={href({ page: here })} aria-label="All projects" title="All projects"><X className="icon" /></a></span>
            <span className="sep">/</span></>}
          <b>{inbox ? "Inbox" : "Tasks"}</b><span className="faint">{fetched ? shown.length + chats.length + asks.length : ""}</span>
        </div>
      </div>
      {/* the view toolbar is the page island's header (GA-293, design/islands: Tasks as a board; GA-294, design/islands-pages) */}
      <div className="toolbar island-bar island-toolbar" ref={barRef} data-fold={fold || undefined}>
        <button className="btn fold-2" title={fold >= 2 ? "New task (N)" : undefined} onClick={() => onNewTask()}><Plus className="icon" />New task</button>
        <input className="input search-input" type="search" aria-label="Search tasks" placeholder="Search ID or title" value={filter.text ?? ""} onChange={(e) => setFilter({ ...filter, text: e.target.value })} />
        {several && !inbox && team && <select className="chip" aria-label="Team" title="The team whose board shows" value={team.id} onChange={(e) => onTeam(e.target.value)}>
          {(teams ?? []).map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
        </select>}
        <span className="spacer" />
        {!inbox && <div className="seg" role="group" aria-label="View">
          <button aria-pressed={view === "board"} aria-label="Board" title={`Board (${modKey()}+B)`} onClick={() => setView("board")}><Columns3 className="icon" /></button>
          <button aria-pressed={view === "list"} aria-label="List" title={`List (${modKey()}+B)`} onClick={() => setView("list")}><List className="icon" /></button>
        </div>}
        <Popover label="Filters" align="right" button={() => <button className={`btn ghost fold${nFilters ? " on" : ""}`} data-count={nFilters || undefined}
          title={fold ? (nFilters ? `Filters: ${nFilters}` : "Filters") : undefined}><ListFilter className="icon" />{nFilters ? `Filters: ${nFilters}` : "Filters"}</button>}>
          {() => (<>
            <div className="pop-label">Project</div>
            <button className="opt" onClick={() => setFilter({ ...filter, projectId: null })}>All projects{!filter.projectId && <Check className="icon tick" />}</button>
            {teamProjects.map((p) => <button key={p.id} className="opt" onClick={() => setFilter({ ...filter, projectId: p.id })}>
              <span className="dot" style={{ width: 9, height: 9, borderRadius: "50%", background: p.color ?? "var(--text-3)" }} />{p.name}{filter.projectId === p.id && <Check className="icon tick" />}</button>)}
            <div className="sep" /><div className="pop-label">Labels</div>
            {(team?.labels ?? []).map((l) => { const on = filter.labelIds?.includes(l.id); return (
              <button key={l.id} className="opt" onClick={() => setFilter({ ...filter, labelIds: on ? filter.labelIds!.filter((x) => x !== l.id) : [...(filter.labelIds ?? []), l.id] })}>
                <span className="dot" style={{ width: 8, height: 8, borderRadius: "50%", background: l.color ?? "var(--text-3)" }} />{l.name}{on && <Check className="icon tick" />}</button>); })}
            <div className="sep" /><div className="pop-label">Assignee</div>
            <button className="opt" onClick={() => setFilter({ ...filter, assigneeId: null })}>Anyone{!filter.assigneeId && <Check className="icon tick" />}</button>
            <button className="opt" onClick={() => setFilter({ ...filter, assigneeId: "none" })}>Unassigned{filter.assigneeId === "none" && <Check className="icon tick" />}</button>
            {[...(people ?? []).map((p) => ({ id: p.id, name: p.name })), ...agents.map((a) => ({ id: a.actorId, name: a.name }))].map((a) =>
              <button key={a.id} className="opt" onClick={() => setFilter({ ...filter, assigneeId: a.id })}>{a.name}{filter.assigneeId === a.id && <Check className="icon tick" />}</button>)}
          </>)}
        </Popover>
        {nFilters > 0 && <button className="btn ghost sm icon-only" aria-label="Clear filters" title="Clear filters" onClick={() => setFilter({})}><X className="icon" /></button>}
        <Popover label="Sort" align="right" button={() => <button className="btn ghost fold" title={fold ? "Sort" : undefined}><ArrowUpDown className="icon" />Sort</button>}>
          {(close) => SORTS.map(([k, l]) => <button key={k} className="opt" onClick={() => { setSort(k); close(); }}>{l}{sort === k && <Check className="icon tick" />}</button>)}
        </Popover>
        {view === "list" && <Popover label="Group" align="right" button={() => <button className="btn ghost fold" title={fold ? "Group" : undefined}><Layers className="icon" />Group</button>}>
          {(close) => GROUPS.map(([k, l]) => <button key={k} className="opt" onClick={() => { setGroup(k); close(); }}>{l}{group === k && <Check className="icon tick" />}</button>)}
        </Popover>}
        {!inbox && <button className="btn ghost sm icon-only" aria-label="Archived cards" title="Archived cards" onClick={() => setBin(true)}><Trash2 className="icon" /></button>}
      </div>
      {(error || teamErr) && <div className="error-banner">{error ?? teamErr}</div>}
      {noProjects ? (
        <div className="content"><div className="page-pad"><div className="empty"><b>No projects yet.</b><span>Tasks live in a project. Create one, then press N to add a task.</span><button className="btn primary" onClick={() => go({ page: "projects" })}>Go to Projects</button></div></div></div>
      ) : !team || !fetched || (inbox && several && !allTeams) ? null : view === "list" ? (
        <div className={`content${inbox ? " inbox-list" : ""}`}>
          {asked > 0 && <div className="page-pad lead-chats-pad"><LeadChats items={items} chats={chats} onDismissItem={dismissAsked} onDismiss={dismiss} /></div>}
          {asks.length > 0 && <div className="page-pad lead-chats-pad"><RunForMeCards tasks={asks} agentOf={(t) => (t.assigneeKind === "agent" ? t.assigneeName ?? null : null)} /></div>}
          <TaskList key={`${group}-${inbox}`} groups={groups} showHeads={group !== "none"} live={working} shots={inbox ? shots : undefined} onAdd={group === "status" && !inbox ? (key) => onNewTask(key) : undefined}
            empty={inbox ? (asked + asks.length > 0 ? null : <div className="empty"><b>Nothing needs you.</b><span>Cards on hold, cards waiting for your review or deploy, the Chief's questions and the calls it waits for your OK on show up here.</span></div>)
              : <div className="empty"><b>No tasks here.</b><span>{nFilters ? "Nothing matches these filters." : "Press N to add one."}</span></div>} />
        </div>
      ) : (
        <div className={`board-wrap${inbox ? "" : " with-ask"}`}>
          {asked > 0 && <LeadChats items={items} chats={chats} onDismissItem={dismissAsked} onDismiss={dismiss} />}
          {states.length > 0 && <Board tasks={shown} states={states} onMove={onMove} onOpen={openCard} onAdd={(sid) => onNewTask(sid)}
            onArchive={onArchive} onMoveMany={onMoveMany} onArchiveMany={onArchiveMany} working={working} members={members} shots={shots} />}
        </div>
      )}
      {/* HT-31: the chat's text box, under the board or the list; sending opens the chat with this project's board beside it */}
      {!inbox && !noProjects && team && fetched && <BoardAsk projectId={filter.projectId ?? null} />}
      {bin && <ArchivedCards projectId={filter.projectId} projectName={project?.name} onClose={() => setBin(false)} />}
      {toast && <div className="toast" role="status">{toast.text}{toast.undo && <button className="btn sm" onClick={toast.undo}>Undo</button>}</div>}
    </>
  );
}
