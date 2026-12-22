// The sidebar (design system: Sidebar): quick actions, work areas, projects and the team's agents scroll;
// your name stays at the bottom (GA-391, YouMenu: its menu has Usage, Team, Users and Settings), with the update notice
// above it when a newer release is out, and the restore's (GA-219) when one runs, is ready or has just been done. A Gizai
// on other data than the usual folder says so there. Team, the Team page, is the first row under Agents (GA-391).
// HT-52: under Team, Agents lists only the agents and Coordinators that work now or wait for you (lib/sidebar's agentRows),
// and the one whose page is open; the Team page lists them all.
// Terminal (GA-136), Editor (GA-113), Agents and Docs fold with the caret at the end of their heading (GA-90). HT-67: Memory
// has no section in the list any more; it is a row in the foot, below Usage.
// Docs, below Agents, lists the projects whose Docs is on (project form → Docs), each linking to its Docs page.
// HT-24 (Figma hersir-slim frame 20): its head is the mark, "Hersir" and Close sidebar (GA-291) at the right; closed, App.tsx
// shows the toolbar (SidebarToolbar) instead. Search has no row (Ctrl/Cmd K stays); HT-14: no New task. HT-13: no Inbox row;
// what waits for you is in the chat (Waiting for you).
// GA-328, HT-43: on another computer's workspace the sidebar's head says which (HostChip: "On PC", beside Close sidebar;
// a click opens Settings → Hersir Cloud at Computers); its Terminal and
// Editor are links to their pages, which say they work on that computer itself. A host that can't be used shows only its
// projects from its directory, grayed with the offline icon; each opens its offline page. On this computer, while devices
// use it, the sidebar's foot says which, with Disconnect.
// HT-41 (Figma hersir-slim frame 20): the head 52 high; rows 30 high, a 16px icon in text-2 and the name in text, the shown
// page's row in hover; "working" beside Chat and "3 working" beside Agents in accent (no pulse); the foot is Usage, Memory
// (HT-67), Users and Settings under a line, in place of your name's menu (Team is the first row under Agents).
// HT-79: under Projects, a project whose Coordinator waits for you comes first, then one whose Coordinator works, then the
// rest (lib/sidebar's projectRows), with HT-74's dot at the row's right end (orange or green); the project's own colour dot
// stays on the left. HT-156: a project with a website icon (HT-155 keeps it) shows that icon, 16 × 16, in the dot's place
// (ProjectMark), here and under Docs; the name stays where it was. Another computer's projects that can't be reached keep
// their dot: its directory has no icons.
// HT-91: the foot's Memory row says how many characters the Chief's notes use, like "3,114" (memory_size).
// HT-177: Projects lists every computer's projects, this computer's first (RailProjects): another computer's with its small
// label ("linux pc", ComputerLabel), opening on that computer at once, without switching computers first.
import {
  Brain, Building2, ChartColumn, ChevronDown, ChevronUp, FlaskConical, FolderCode, FolderKanban, Keyboard, ListTodo, LoaderCircle, MessagesSquare,
  MonitorOff, Network, PanelLeft, Plus, Settings, Terminal as TerminalIcon, Unplug, Users, type LucideIcon,
} from "lucide-react";
import { remoteDisconnectAll } from "../api";
import { openOn, useWorkspace } from "../lib/hosts";
import { connectedLine, isReachable, railTip } from "../lib/remote";
import { useRemote } from "../lib/useRemote";
import type { Host, HostProject } from "../types";
import { ComputerLabel } from "./ComputerLabel";
import { HostChip } from "./HostChip";
import { ProjectMark } from "./ProjectMark";
import mark from "../assets/hersir-mark.svg?raw";
import { Fragment, lazy, Suspense, useEffect, useState } from "react";
import { editorFolders, editorGit, editorMain, getTeam, listProjects, listTasks, memorySize, onEditorUpdated } from "../api";
import { go, href, type Route } from "../router";
import type { EditorFolder, FolderGit, FolderMain, Task, TerminalSession } from "../types";
import { useData } from "../lib/useData";
import { useCurrentTeam } from "../lib/team";
import { useLiveRuns } from "../lib/useLiveRuns";
import { useDrawer } from "../lib/drawers";
import { modKey } from "../lib/keys";
import { settingsKeyLabel } from "../lib/youMenu";
import { agentRows, liveTotal, projectRows, sidebarKeyName, useFolded, type Fold } from "../lib/sidebar";
import { useCoordinators } from "../lib/coordinators";
import { forgetFolder, useOpenedFolders } from "../lib/editor";
import { askGit, askMain, foldedBehind, onTold, rowTip, rowWord } from "../lib/behind";
import { asksToClose, closeQuestion, folderNameOf, openTip, openWord, rowTitle, showsCardId, useTerminals } from "../lib/terminals";
import { FOCUS_GAP, onWindowFocus } from "../lib/windowFocus";
import { roleIcon } from "./Avatar";
import { FolderPicker, workingWho } from "./editor/FolderPicker";
import { ContextMenu, openInItems, useEditorApps, type MenuItem } from "./editor/Menus";
import { useChatLive } from "./chat/useChat";
import { RestoreNotice } from "./RestoreNotice";
import { UpdateNotice } from "./UpdateNotice";
import { closeTerminal, NameInput, NewTerminalPicker, RowCloseAsk, showInEditor } from "./terminal/TerminalParts";
import { teamsHere, useWorkspaceProjectIds } from "../lib/useTeams";

// HT-142: the workspaces' sections and the outbox's line, with TEAMS_ON only, in a file of their own (outside the start)
const WorkspaceSections = lazy(() => import("./teams/SidebarTeams").then((m) => ({ default: m.WorkspaceSections })));
const OutboxLine = lazy(() => import("./teams/SidebarTeams").then((m) => ({ default: m.OutboxLine })));

type Props = {
  route: Route; youId: string; dataLabel?: string | null; dataDir?: string;
  /** Close sidebar (GA-291): the button at the top right, and Ctrl+\ (App.tsx). */
  onClose?: () => void;
};

function Item({ to, icon: I, label, active, meta, title }: { to: Route; icon: LucideIcon; label: string; active: boolean; meta?: React.ReactNode; title?: string }) {
  return (
    <a className={`nav-item${active ? " on" : ""}`} aria-current={active ? "page" : undefined} href={href(to)} title={title}>
      <I className="icon" /><span>{label}</span>{meta && <span className="meta">{meta}</span>}
    </a>
  );
}

export function Sidebar({ route, youId, dataLabel, dataDir, onClose }: Props) {
  const projects = useData(() => listProjects(), [], { counts: false });
  const allTasks = useData(() => listTasks());
  const [teamId] = useCurrentTeam();
  const team = useData(() => getTeam(teamId), [teamId]);
  const open = useDrawer();
  const live = useLiveRuns();
  const chatLive = useChatLive();
  const agents = (team.data?.members ?? []).filter((m) => m.kind === "agent");
  const [folded, fold] = useFolded();
  const is = (...pages: Route["page"][]) => pages.includes(route.page);
  const coordinators = useCoordinators();
  const shown = agentRows(agents, live, allTasks.data ?? [], coordinators, route.page === "agent" ? route.id : null);
  const allLive = liveTotal(live, agents, coordinators);
  const docs = (projects.data ?? []).filter((p) => p.devDocs);
  const ws = useWorkspace();
  const host = ws.remote ? ws.shown : null;
  // HT-142: a project shared with a workspace sits under that workspace's name, not under Projects (only with TEAMS_ON)
  const inWorkspace = useWorkspaceProjectIds();
  if (host && !isReachable(host.state)) return <HostCutSidebar host={host} route={route} onClose={onClose} />;
  return (
    <aside className="side" id="sidebar" aria-label="Navigation">
      <div className="side-main">
      <SideHead onClose={onClose} />
      <div className="nav-section">
        <div className="nav-label">Work</div>
        <Item to={{ page: "chat" }} icon={MessagesSquare} label="Chat" active={is("chat", "chats")}
          meta={chatLive.length > 0 ? <span className="side-working">working</span> : undefined} />
        <Item to={{ page: "tasks" }} icon={ListTodo} label="Tasks" active={is("tasks", "board", "task")} />
        <Item to={{ page: "clients" }} icon={Building2} label="Clients" active={is("clients", "client")} />
        <Item to={{ page: "projects" }} icon={FolderKanban} label="Projects" active={is("projects")} />
      </div>

      <div className="nav-section">
        <div className="nav-label">Projects<button aria-label="New project" title="New project" onClick={() => open({ kind: "project" })}><Plus className="icon sm" /></button></div>
        {/* HT-177: every computer's projects, this computer's first; the workspace the window shows with its own rows */}
        <RailProjects>
          {/* HT-79: a project whose Coordinator waits for you or works comes first, with a dot of its state at the right end */}
          {projectRows((projects.data ?? []).filter((p) => !inWorkspace.has(p.id)), coordinators).map(({ project: p, dot }) => (
            <a key={p.id} className={`nav-item${route.page === "project" && route.id === p.id ? " on" : ""}`} href={href({ page: "project", id: p.id })}
              title={host ? railTip(p.name, host) : undefined}>
              <ProjectMark icon={p.siteIcon} color={p.color ?? "var(--text-3)"} /><span>{p.name}</span>
              {(dot || host) && (
                <span className="meta">
                  {host && <ComputerLabel name={host.name} title={railTip(p.name, host)} />}
                  {dot && <span className={`work-dot ${dot.kind}`} role="img" aria-label={dot.label} title={dot.label} />}
                </span>
              )}
            </a>
          ))}
        </RailProjects>
      </div>

      {teamsHere() && <Suspense fallback={null}><WorkspaceSections route={route} projects={projects.data ?? []} remote={!!host} /></Suspense>}

      {host ? (
        // the terminal and the editor work on the host itself (3.12): their pages say so
        <div className="nav-section">
          <Item to={{ page: "terminal" }} icon={TerminalIcon} label="Terminal" active={is("terminal")} />
          <Item to={{ page: "editor" }} icon={FolderCode} label="Editor" active={is("editor")} />
        </div>
      ) : (
        <>
          <TerminalSection route={route} tasks={allTasks.data ?? []} youId={youId} folded={folded("terminal")} onFold={() => fold("terminal")} />
          <EditorSection route={route} tasks={allTasks.data ?? []} folded={folded("editor")} onFold={() => fold("editor")} />
        </>
      )}

      <FoldSection section="agents" name="Agents" folded={folded("agents")} onFold={() => fold("agents")} note={allLive > 0 ? working(allLive) : null}>
        {/* GA-391: the Team page (its organisation chart and workflow) first, above the agents */}
        <Item to={{ page: "team" }} icon={Network} label="Team" active={is("team")} />
        {agents.length === 0 && <a className="nav-item" href={href({ page: "team" })}><span className="faint">No agents yet</span></a>}
        {/* HT-52: only who works now or waits for you, and the agent whose page is open; the Team page lists them all */}
        {shown.map(({ agent: a, working: n, waits }) => {
          const Role = roleIcon(a.roleKey);
          return (
            <a key={a.actorId} className={`nav-item${route.page === "agent" && route.id === a.actorId ? " on" : ""}`} href={href({ page: "agent", id: a.actorId })}>
              <Role className="icon" /><span>{a.name}</span>
              <span className="meta">{waits ? <span className="side-waits">waits for you</span> : n > 0 ? working(n, true) : null}</span>
            </a>
          );
        })}
      </FoldSection>

      <FoldSection section="docs" name="Docs" label="Docs" folded={folded("docs")} onFold={() => fold("docs")}>
        {docs.length === 0 && <a className="nav-item" href={href({ page: "projects" })}><span className="faint">No project has Docs on</span></a>}
        {docs.map((p) => (
          <a key={p.id} className={`nav-item${route.page === "devdocs" && route.id === p.id ? " on" : ""}`} href={href({ page: "devdocs", id: p.id })}>
            <ProjectMark icon={p.siteIcon} color={p.color ?? "var(--text-3)"} /><span>{p.name}</span>
          </a>
        ))}
      </FoldSection>

      </div>

      <div className="side-foot">
        <UpdateNotice />
        <RestoreNotice />
        {dataLabel && <div className="data-tag" title={dataDir}><FlaskConical className="icon sm" />Test data: {dataLabel}</div>}
        {!host && <ConnectedLine />}
        {!host && teamsHere() && <Suspense fallback={null}><OutboxLine /></Suspense>}
        <SideFootRows route={route} />
      </div>
    </aside>
  );
}

/** The foot's rows (HT-41, Figma frame 20; HT-67): Usage, Memory, Users and Settings. Usage, Users and Settings open the
 *  Settings window at that page over the page you were on (GA-389); Settings' tooltip has its shortcut. Memory isn't a
 *  Settings page: it opens the Memory page with every note in the window itself, and is marked on any Memory page. HT-91:
 *  Memory's row has the characters the Chief's notes use at its right end, and their limit in its tooltip. */
function SideFootRows({ route }: { route: Route }) {
  const is = (page: Route["page"]) => route.page === page;
  const size = useData(() => memorySize()).data;
  const used = size ? size.chars.toLocaleString("en-US") : null;
  return (
    <div className="side-foot-rows">
      <Item to={{ page: "usage" }} icon={ChartColumn} label="Usage" active={is("usage")} />
      <Item to={{ page: "memory" }} icon={Brain} label="Memory" active={is("memory")}
        meta={used !== null ? <span className="side-count">{used}</span> : undefined}
        title={size ? `Memory: ${used} of ${size.limit.toLocaleString("en-US")} characters` : undefined} />
      <Item to={{ page: "users" }} icon={Users} label="Users" active={is("users")} />
      <Item to={{ page: "settings" }} icon={Settings} label="Settings" active={is("settings")} title={`Settings (${settingsKeyLabel()})`} />
    </div>
  );
}

/** The sidebar's head (HT-24): the mark and "Hersir", and Close sidebar at the right (32px, panel-left since HT-41, its
 *  tooltip, aria-expanded, aria-controls #sidebar). On another computer's workspace the chip "On PC" sits beside Close
 *  sidebar (HT-43). */
function SideHead({ onClose }: { onClose?: () => void }) {
  return (
    <div className="side-top">
      <span className="side-name"><span className="side-mark" aria-hidden="true" dangerouslySetInnerHTML={{ __html: mark }} />Hersir</span>
      <HostChip />
      <button type="button" className="tool" data-side-toggle aria-label="Close sidebar" aria-expanded="true" aria-controls="sidebar"
        title={`Close sidebar (${sidebarKeyName(modKey())})`} onClick={onClose}><PanelLeft className="icon" /></button>
    </div>
  );
}

/** On this computer, while devices use it (GA-328, B5): "MacBook is connected", and Disconnect, which ends their sessions
 *  until they connect again. Remove is in Settings → Hersir Cloud. */
function ConnectedLine() {
  const { status } = useRemote();
  const [err, setErr] = useState<string | null>(null);
  const on = (status?.devices ?? []).filter((d) => d.connected);
  if (!status?.on || on.length === 0) return null;
  const words = connectedLine(on.map((d) => d.name));
  return (
    <div className="host-connected" role="status" title={err ?? words}>
      <span className="remote-dot" aria-hidden="true" /><span className="ellipsis">{words}</span>
      <button type="button" className="btn ghost sm" onClick={() => { setErr(null); remoteDisconnectAll().catch((e) => setErr(String(e))); }}>
        <Unplug className="icon" />Disconnect</button>
    </div>
  );
}

/** The sidebar of another computer that can't be used now (A2): which computer, and its projects from its directory,
 *  grayed with the offline icon; every page shows the offline page (App.tsx), never data. */
function HostCutSidebar({ host, route, onClose }: { host: Host; route: Route; onClose?: () => void }) {
  const is = (...pages: Route["page"][]) => pages.includes(route.page);
  return (
    <aside className="side host-cut" id="sidebar" aria-label="Navigation">
      <div className="side-main">
        <SideHead onClose={onClose} />
        <div className="nav-section">
          <div className="nav-label">Work</div>
          <Item to={{ page: "chat" }} icon={MessagesSquare} label="Chat" active={is("chat", "chats")} />
          <Item to={{ page: "tasks" }} icon={ListTodo} label="Tasks" active={is("tasks", "board", "task")} />
          <Item to={{ page: "projects" }} icon={FolderKanban} label="Projects" active={is("projects")} />
        </div>
        <div className="nav-section">
          <div className="nav-label">Projects</div>
          {/* HT-177: this computer's projects and every other computer's stay in the rail, each opening on its computer */}
          <RailProjects>
            {host.projects.map((p) => (
              <a key={p.id} className={`nav-item host-off-project${route.page === "project" && route.id === p.id ? " on" : ""}`} href={href({ page: "project", id: p.id })}
                title={railTip(p.name, host)}>
                <span className="dot" style={{ background: p.color ?? "var(--text-3)" }} /><span>{p.name}</span>
                <span className="meta"><ComputerLabel name={host.name} title={railTip(p.name, host)} /><MonitorOff className="icon sm" /></span>
              </a>
            ))}
          </RailProjects>
        </div>
      </div>
    </aside>
  );
}

/** HT-177: the rail's projects of every computer of your account, in the hosts' order (this computer first, then the others as
 *  Hersir Cloud lists them): the computer the window shows with its own rows (`children`), every other one with its projects
 *  from its directory, each with that computer's small label (none on this computer's own). A click opens the project on its
 *  computer at once (lib/hosts' openOn): no Switch computer step first. Another computer that can't be used now keeps its
 *  projects here, grayed with the offline icon; each opens its offline page. Without hosts (no Remote) only `children`. */
function RailProjects({ children }: { children: React.ReactNode }) {
  const ws = useWorkspace();
  const at = ws.shown?.id ?? null;
  if (ws.hosts.length === 0 || !at) return <>{children}</>;
  return (
    <>
      {ws.hosts.map((h) => h.id === at ? <Fragment key={h.id}>{children}</Fragment>
        : <Fragment key={h.id}>{h.projects.map((p) => <ElsewhereRow key={p.id} host={h} project={p} />)}</Fragment>)}
    </>
  );
}

/** HT-177: a project of a computer the window doesn't show now, from that computer's directory (no icon, no Coordinator's
 *  dot): its colour dot, its name, and the computer's label at the right end unless it is this computer's own. */
function ElsewhereRow({ host, project: p }: { host: Host; project: HostProject }) {
  const own = host.state === "this";
  const cut = !isReachable(host.state);
  const to: Route = { page: "project", id: p.id };
  const tip = own ? p.name : railTip(p.name, host);
  return (
    <a className={`nav-item elsewhere${cut ? " host-off-project" : ""}`} href={href(to)} title={tip} data-host={host.id}
      onClick={(e) => { e.preventDefault(); openOn(host.id, to); }}>
      <span className="dot" style={{ background: p.color ?? "var(--text-3)" }} /><span>{p.name}</span>
      {!own && <span className="meta"><ComputerLabel name={host.name} title={tip} />{cut && <MonitorOff className="icon sm" />}</span>}
    </a>
  );
}

/** Agents at work (HT-41, Figma frame 20): "working" on an agent's row ("2 working" with two runs; a Coordinator's own turn
 *  counts as one, HT-52), and "3 working" on Agents' heading for them all, folded or not; in accent, 12. A row says "waits
 *  for you" instead, in --needs, while something of it waits for you (HT-52). */
const working = (n: number, row = false) => <span className="side-working">{row && n === 1 ? "working" : `${n} working`}</span>;

/** A section that folds (GA-90): a click on its heading's text or on the caret at the heading's end leaves only the
 *  heading, another shows its list again. `tag` shows on the heading while it is folded. */
function FoldSection({ section, name, label, folded, onFold, tag, note, add, children }: {
  section: Fold; name: string; label?: string; folded: boolean; onFold: () => void; tag?: React.ReactNode;
  /** Beside the heading's name, folded or not (Agents' "3 working"). */
  note?: React.ReactNode;
  /** A + on the heading, before the caret (Terminal's New terminal, Editor's Open a folder). */
  add?: { label: string; onClick: (e: React.MouseEvent<HTMLButtonElement>) => void };
  children: React.ReactNode;
}) {
  const does = `${folded ? "Show" : "Fold"} ${name}`;
  const Caret = folded ? ChevronUp : ChevronDown;
  return (
    <div className="nav-section" aria-label={label}>
      <div className="nav-label">
        <span className="fold" onClick={onFold}>{name}{note}{folded && tag}</span>
        {add && <button aria-label={add.label} title={add.label} onClick={add.onClick}><Plus className="icon sm" /></button>}
        <button aria-expanded={!folded} aria-controls={`side-${section}`} aria-label={does} title={does} onClick={onFold}><Caret className="icon sm" /></button>
      </div>
      <div className="nav-list" id={`side-${section}`} hidden={folded}>{!folded && children}</div>
    </div>
  );
}

/** Terminal (GA-136, TF1; design/terminal §1), between Projects and Editor: the open terminals, oldest first (a new one
 *  comes at the bottom, so rows don't move under the pointer), any number. A row: the terminal icon, the name (a card's
 *  worktree: its identifier in mono and its title faint) and on the right what runs in it, the program in mono or "ended";
 *  never teal or a pulse, which mean an agent at work. A click opens it on its page. F2 renames it in place; a right click
 *  (the context menu key, Shift+F10) has Rename, Show in Editor, Copy folder path and Close; a middle click closes it. Close
 *  asks under the row while a program runs in it. Folded, the heading says how many are open; with none, one row: New
 *  terminal. + (and that row) opens the folder picker titled "New terminal in". */
function TerminalSection({ route, tasks, youId, folded, onFold }: { route: Route; tasks: Task[]; youId: string; folded: boolean; onFold: () => void }) {
  const list = useTerminals();
  const [picker, setPicker] = useState<{ x: number; y: number } | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [asking, setAsking] = useState<{ id: string; name: string; question: string } | null>(null);
  const openPicker = (e: React.MouseEvent<HTMLElement>) => {
    const side = e.currentTarget.closest(".side")?.getBoundingClientRect();
    const r = e.currentTarget.getBoundingClientRect();
    setPicker({ x: (side?.right ?? r.right) + 6, y: r.top });
  };
  // the folder the page shows: a terminal's, or the Editor's
  const current = route.page === "terminal" ? list.find((s) => s.id === route.id)?.folder : route.page === "editor" ? route.id : undefined;
  const rowEl = (id: string) => document.querySelector<HTMLElement>(`.side a[data-term="${CSS.escape(id)}"]`);
  const close = (s: TerminalSession) => {
    if (asksToClose(s)) setAsking({ id: s.id, name: s.name, question: closeQuestion(s) });
    else closeTerminal(s.id);
  };
  const items = (s: TerminalSession): MenuItem[] => [
    { label: "Rename", kbd: "F2", run: () => setRenaming(s.id) },
    { label: "Show in Editor", run: () => showInEditor(s) },
    { label: "Copy folder path", run: () => { navigator.clipboard?.writeText(s.folder).catch(() => {}); } },
    { sep: true },
    { label: "Close", run: () => close(s) },
  ];
  const menuFor = menu ? list.find((s) => s.id === menu.id) : undefined;
  // the picker and the menu sit outside the list, so + opens the picker while the section is folded too
  return (
    <>
    <FoldSection section="terminal" name="Terminal" label="Terminal" folded={folded} onFold={onFold} add={{ label: "New terminal", onClick: openPicker }}
      tag={list.length > 0 ? <span className="fold-tag" title={openTip(list.length)}>{openWord(list.length)}</span> : null}>
      {list.length === 0 && <button className="nav-item" onClick={openPicker}><TerminalIcon className="icon" /><span>New terminal</span></button>}
      {list.map((s) => {
        const task = s.taskId ? tasks.find((t) => t.id === s.taskId) : undefined;
        const card = s.taskId ? task?.identifier ?? folderNameOf(s) : null;
        const stand = s.ended ? <span className="stand">ended</span> : s.busy ? <span className="stand"><span className="prog">{s.busy}</span></span> : null;
        const name = card ? (
          <><span className={showsCardId(s.name, card) ? "card-id" : "ellipsis"}>{s.name}</span>{task && <span className="faint ellipsis">{task.title}</span>}</>
        ) : <span className="ellipsis">{s.name}</span>;
        return (
          <Fragment key={s.id}>
            {renaming === s.id ? (
              <div className="nav-item on">
                <TerminalIcon className="icon" />
                <NameInput session={s} onDone={() => { setRenaming(null); requestAnimationFrame(() => rowEl(s.id)?.focus()); }} />
                {stand && <span className="meta">{stand}</span>}
              </div>
            ) : (
              <a className={`nav-item${route.page === "terminal" && route.id === s.id ? " on" : ""}`} href={href({ page: "terminal", id: s.id })} data-term={s.id}
                title={rowTitle(s, card)} aria-label={`${s.name}${task && card && showsCardId(s.name, card) ? ` ${task.title}` : ""}${s.ended ? ", ended" : s.busy ? `, running ${s.busy}` : ""}`}
                onContextMenu={(e) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY, id: s.id }); }}
                onMouseDown={(e) => { if (e.button === 1) e.preventDefault(); }}
                onAuxClick={(e) => { if (e.button === 1) { e.preventDefault(); close(s); } }}
                onKeyDown={(e) => {
                  if (e.key === "F2") { e.preventDefault(); setRenaming(s.id); }
                  else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) { e.preventDefault(); const r = e.currentTarget.getBoundingClientRect(); setMenu({ x: r.left + 24, y: r.bottom, id: s.id }); }
                }}>
                <TerminalIcon className="icon" />
                {name}
                {stand && <span className="meta">{stand}</span>}
              </a>
            )}
            {asking?.id === s.id && (
              <RowCloseAsk name={asking.name} question={asking.question}
                onCancel={() => { setAsking(null); rowEl(s.id)?.focus(); }} onClose={() => { setAsking(null); closeTerminal(s.id); }} />
            )}
          </Fragment>
        );
      })}
    </FoldSection>
    {picker && <NewTerminalPicker at={picker} current={current} you={youId} onClose={() => setPicker(null)} />}
    {menu && menuFor && <ContextMenu at={menu} label="Terminal" items={items(menuFor)} onClose={() => setMenu(null)} />}
    </>
  );
}

/** Editor (GA-113), between Terminal and Agents: the folders you opened (at most 8), each where it joined the list, a new
 *  one at the bottom like a new terminal (GA-157). Each says how it stands on the right: "read-only" with the pulse while an agent works on a card's worktree, "by hand" on a card pinned
 *  to a person, "updating" while Update runs, else behind main ("3 behind", GA-114), else how many files changed, else
 *  ahead. A card's row is its identifier and its title, on one line (cut short, the tooltip starts with it whole; GA-151).
 *  Folded, the heading says how many folders are behind. + opens the folder picker; a right click has Open in,
 *  Copy path, Remove from the list and, on a card's row, Open card. How a folder stands against main is as last fetched
 *  (the Editor page fetches); the row follows the page at once (Update started, a fetch) and an update's end. The rows'
 *  uncommitted marks are asked again every 30 seconds while the window is in use; how they stand against main when a
 *  folder opens and on the window's focus, unless that was 5 seconds ago or less (GA-177, GA-190). */
function EditorSection({ route, tasks, folded, onFold }: { route: Route; tasks: Task[]; folded: boolean; onFold: () => void }) {
  const opened = useOpenedFolders();
  const [folders, setFolders] = useState<EditorFolder[] | null>(null);
  const [gits, setGits] = useState<Record<string, FolderGit>>({});
  const [mains, setMains] = useState<Record<string, FolderMain>>({});
  const [picker, setPicker] = useState<{ x: number; y: number } | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null);
  const apps = useEditorApps();
  const key = opened.join("\n");
  useEffect(() => {
    if (!opened.length) return;
    let alive = true;
    // every 30 seconds while the window is in use: the folders and their uncommitted marks (editor_git)
    const marks = () => {
      editorFolders().then((f) => { if (alive) setFolders(f); }).catch(() => {});
      for (const id of opened) askGit(id, editorGit).then((g) => { if (alive) setGits((m) => ({ ...m, [id]: g })); }).catch(() => {});
    };
    // when a folder opens and on the focus, also how each stands against main, one answer with the Editor page's (GA-190)
    const all = () => {
      marks();
      for (const id of opened) askMain(id, editorMain).then((s) => { if (alive) setMains((m) => ({ ...m, [id]: s })); }).catch(() => {});
    };
    all();
    const stop = onWindowFocus(all, FOCUS_GAP, 30_000, marks);
    return () => { alive = false; stop(); };
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | null = null;
    const untell = onTold((id, s) => setMains((m) => ({ ...m, [id]: s })));
    onEditorUpdated((e) => {
      editorMain(e.folder).then((s) => { if (alive) setMains((m) => ({ ...m, [e.folder]: s })); }).catch(() => {});
      editorGit(e.folder).then((g) => { if (alive) setGits((m) => ({ ...m, [e.folder]: g })); }).catch(() => {});
    }).then((u) => { if (alive) stop = u; else u(); }).catch(() => {});
    return () => { alive = false; untell(); stop?.(); };
  }, []);
  const behind = foldedBehind(opened.map((id) => ({ main: mains[id] ?? null, card: folders?.find((x) => x.id === id)?.kind === "card" })));
  const openPicker = (e: React.MouseEvent<HTMLElement>) => {
    const side = e.currentTarget.closest(".side")?.getBoundingClientRect();
    const r = e.currentTarget.getBoundingClientRect();
    setPicker({ x: (side?.right ?? r.right) + 6, y: r.top });
  };
  const items = (id: string): MenuItem[] => {
    const f = folders?.find((x) => x.id === id);
    return [
      ...openInItems(apps, id, null, null, () => {}),
      { sep: true },
      { label: "Copy path", run: () => { navigator.clipboard?.writeText(f?.path ?? id).catch(() => {}); } },
      { label: "Remove from the list", run: () => forgetFolder(id) },
      ...(f?.taskId ? [{ label: "Open card", run: () => go({ page: "task", id: f.taskId! }) }] : []),
    ];
  };
  return (
    <FoldSection section="editor" name="Editor" label="Editor" folded={folded} onFold={onFold} add={{ label: "Open a folder", onClick: openPicker }}
      tag={behind ? <span className="fold-tag" title={behind.tip}>{behind.word}</span> : null}>
      {opened.length === 0 && <button className="nav-item" onClick={openPicker}><FolderCode className="icon" /><span>Open a folder</span></button>}
      {opened.map((id) => {
        const f = folders?.find((x) => x.id === id);
        const task = f?.taskId ? tasks.find((t) => t.id === f.taskId) : undefined;
        const git = gits[id] ?? null;
        const main = mains[id] ?? null;
        const name = f?.name ?? id.split(/[\\/]/).filter(Boolean).pop() ?? id;
        const word = rowWord(main, git, f?.kind === "card");
        const stand = f?.readOnly ? <span className="stand"><span className="pulse" />read-only</span>
          : task?.byHand ? <span className="stand"><Keyboard className="icon sm" />by hand</span>
          : main?.updating ? <span className="stand"><LoaderCircle className="icon sm spin" />updating</span>
          : word ? <span className="stand">{word}</span> : null;
        const says = f?.readOnly ? `${workingWho(f.readOnlyWhy)} on ${f.name}: read-only until its run ends`
          : task?.byHand ? `${task.identifier} ${task.title}. Pinned to you: agents leave it alone`
          : rowTip(f?.path ?? id, main, git);
        // a card's row starts with its full title, which the row may cut short (GA-151); by hand, it already does
        const tip = f?.kind === "card" && task?.title && (f.readOnly || !task.byHand) ? `${task.title}\n${says}` : says;
        return (
          <a key={id} className={`nav-item${route.page === "editor" && route.id === id ? " on" : ""}`} href={href({ page: "editor", id })} title={tip}
            onContextMenu={(e) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY, id }); }}
            onKeyDown={(e) => { if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) { e.preventDefault(); const r = e.currentTarget.getBoundingClientRect(); setMenu({ x: r.left + 24, y: r.bottom, id }); } }}>
            <FolderCode className="icon" />
            {f?.kind === "card" ? <><span className="card-id">{f.name}</span>{task && <span className="faint ellipsis">{task.title}</span>}</> : <span>{name}</span>}
            {stand && <span className="meta">{stand}</span>}
          </a>
        );
      })}
      {picker && <FolderPicker at={picker} onClose={() => setPicker(null)} />}
      {menu && <ContextMenu at={menu} label="Folder" items={items(menu.id)} onClose={() => setMenu(null)} />}
    </FoldSection>
  );
}
