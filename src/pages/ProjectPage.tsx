import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { FileText, LayoutDashboard, ListTodo, MessagesSquare, Pencil, Plus, Timer } from "lucide-react";
import { checkRepo, getProject, listDocs, listTeams, type RepoCheck } from "../api";
import { go, href } from "../router";
import { useData } from "../lib/useData";
import { pickTeam } from "../lib/team";
import { linkLabel } from "../lib/provider";
import { relTime } from "../lib/format";
import { useDrawer } from "../lib/drawers";
import { ASK_CHIEF_FOR_CARD, askChiefForCard } from "../lib/askChief";
import { useCoordinators } from "../lib/coordinators";
import { isWebApp } from "../lib/webApp";
import { useWorkspace } from "../lib/hosts";
import { ProjectHostTop } from "../components/ComputerLabel";
import { CoordinatorChatBody } from "../components/chat/CoordinatorChat";
import { FileDrop } from "../components/FileDrop";
import { MarkdownView } from "../components/MarkdownView";
import { ProjectTime } from "../components/ProjectTime";
import { ProjectWebsite } from "../components/ProjectWebsite";
import { ShareProjectButton } from "../components/ShareProject";
import { TimePeriodChips, useTimePeriod } from "../components/TimePeriod";
import { Tabs, type TabDef } from "../components/Tabs";

export type ProjectView = "coordinator" | "overview" | "time";

// GA-331: Overview is the page as it was; Time tracking, each card's agent time and tokens. HT-80: before them, Coordinator,
// the project's Coordinator's conversation (the side panel's CoordinatorChatBody). #/project/<id> is the first tab,
// #/project/<id>/overview and #/project/<id>/time the others, so Back and Forward go between them. A project without a
// Coordinator (done or archived), and the web app, have Overview and Time tracking only, and #/project/<id> is Overview.
// HT-177: a project that runs on another computer says so at its top, after its name: "Runs on linux pc" (ProjectHostTop).
const OVERVIEW: TabDef<ProjectView> = ["overview", LayoutDashboard, "Overview"];
const TIME: TabDef<ProjectView> = ["time", Timer, "Time tracking"];
const TABS: readonly TabDef<ProjectView>[] = [["coordinator", MessagesSquare, "Coordinator"], OVERVIEW, TIME];
const NO_COORDINATOR_TABS: readonly TabDef<ProjectView>[] = [OVERVIEW, TIME];

/** `view`: the tab in the address; none is #/project/<id>, the project's first tab. */
export function ProjectPage({ id, view }: { id: string; view?: "overview" | "time" }) {
  const { data: p, error, setData } = useData(() => getProject(id), [id]);
  const { data: docs } = useData(() => listDocs(id), [id]);
  // GA-225: with more than one team, the project's team shows here.
  const { data: teams } = useData(() => listTeams(), [], { counts: false });
  const ws = useWorkspace();
  const open = useDrawer();
  const [repo, setRepo] = useState<RepoCheck | null>(null);
  // GA-354: the Time tracking tab's period; kept while you go to Overview and back
  const period = useTimePeriod();
  // which projects have a Coordinator; null until known (the web app has none of its own)
  const web = isWebApp();
  const coordinators = useCoordinators(!web);
  useEffect(() => { if (p?.repoPath) checkRepo(p.repoPath).then(setRepo).catch(() => setRepo(null)); else setRepo(null); }, [p?.repoPath]);
  if (error) return <div className="error-banner">{error}</div>;
  if (!p) return null;
  const total = p.openTasks + p.doneTasks;
  const known = web || !!coordinators;
  const hasCoordinator = !web && !!coordinators?.some((c) => c.projectId === p.id);
  // until the Coordinators are known, #/project/<id> shows the tabs' row and nothing under it, not a flash of Overview
  const shown: ProjectView | null = view ?? (!known ? null : hasCoordinator ? "coordinator" : "overview");
  const several = (teams?.length ?? 0) > 1;
  // Open tasks: the project's own tasks, #/tasks/project/<id> (GA-372); nothing is kept, so Tasks in the sidebar still
  // shows every project's. Its cards are on its team's board: the board shows that team.
  const tasksOf = href({ page: "tasks", project: p.id });
  const showTasks = () => {
    if (several && p.teamId) pickTeam(p.teamId);
  };
  return (
    <>
      <div className="topbar"><div className="crumbs"><a href={href({ page: "projects" })}>Projects</a><span className="sep">/</span><b>{p.name}</b>
        {/* HT-177: a project on another computer says so at its top: "Runs on linux pc", or offline since when */}
        <ProjectHostTop host={ws.remote ? ws.shown : null} /></div></div>
      {/* the island's header holds the tabs as Island tabs, as on Usage and Settings, and on Time tracking its period's chips
          right of them (GA-354), as the Usage page's */}
      <div className="island-head project-head">
        <Tabs island tabs={known && !hasCoordinator ? NO_COORDINATOR_TABS : TABS} open={shown} label="Project"
          onOpen={(t) => go({ page: "project", id: p.id, view: t === "coordinator" ? undefined : t })} />
        {shown === "time" && <TimePeriodChips period={period} />}
      </div>
      {shown === null ? <div className="content" />
        : shown === "coordinator" ? <div className="content project-coord"><CoordinatorChatBody key={p.key} projectKey={p.key} /></div>
        : shown === "time" ? <ProjectTime projectId={p.id} period={period} /> : <div className="content">
        <div className="page">
          <div className="entity-head">
            <span className="avatar xl" style={{ borderRadius: "var(--radius-l)", background: p.color ?? "var(--selected)", color: "var(--bg)", fontWeight: 800 }}>{p.key.slice(0, 2)}</span>
            <div className="names"><h1>{p.name}</h1>
              <p><span className="mono">{p.number}</span> · tasks {p.key}-… · {p.clientId ? <a href={href({ page: "client", id: p.clientId })} style={{ color: "inherit" }}>{p.clientName}</a> : "Internal"} · {p.status}
                {several && p.teamName && <> · <a href={href({ page: "team" })} title="Its cards are on this team's board" style={{ color: "inherit" }}
                  onClick={() => { if (p.teamId) pickTeam(p.teamId); }}>{p.teamName}</a></>}</p></div>
            <div className="actions">
              {/* HT-14: no New task; the Chief makes the card, with this project named in the chat's text box */}
              <button type="button" className="link" onClick={() => askChiefForCard(p.key)}>{ASK_CHIEF_FOR_CARD}</button>
              <a className="btn" href={tasksOf} onClick={showTasks}><ListTodo className="icon" />Open tasks</a>
              {/* HT-136: Share with a workspace, only with TEAMS_ON and in this computer's own window */}
              <ShareProjectButton projectId={p.id} projectKey={p.key} />
              <button className="btn" onClick={() => open({ kind: "project", id: p.id })}><Pencil className="icon" />Edit</button>
            </div>
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "minmax(0, 1.4fr) minmax(320px, 1fr)", gap: 20, alignItems: "start" }}>
            <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
              <section><div className="section-head"><h3>Goal</h3><button className="link" onClick={() => open({ kind: "project", id: p.id })}>Edit</button></div>
                <div className="panel" style={{ padding: "14px 16px" }}>{p.goalMd?.trim() ? <MarkdownView md={p.goalMd} /> : <span className="faint">No goal written yet. Agents read it with every task.</span>}</div></section>
              <section><div className="section-head"><h3>Docs</h3><button className="link" onClick={() => open({ kind: "doc", projectId: p.id })}><Plus className="icon sm" />New doc</button></div>
                <div className="panel">
                  {docs?.length ? docs.map((d) => (
                    <a key={d.id} className="doc-row" href={href({ page: "doc", id: d.id })}><FileText className="icon" style={{ color: "var(--text-3)" }} /><span className="grow">{d.title}</span>
                      <span className="faint">v{d.currentVersion} · {relTime(d.updatedAt)}</span></a>
                  )) : <div className="doc-row faint">Requirements, meeting notes, decisions: write them here in Markdown. Agents can read them.</div>}
                </div></section>
              <section><div className="section-head"><h3>Files</h3></div><FileDrop ownerType="project" ownerId={p.id} /></section>
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
              <section><div className="section-head"><h3>Tasks</h3><a className="link" href={tasksOf} onClick={showTasks}>Open tasks</a></div>
                <div className="panel" style={{ padding: 16 }}>
                  {total === 0 ? <span className="faint">No tasks yet.</span> : <>
                    <div className="t-metric">{p.doneTasks} / {total}</div><div className="faint" style={{ fontSize: "var(--fs-sm)" }}>tasks done · {p.openTasks} open</div>
                    <div style={{ height: 6, borderRadius: 3, background: "var(--line)", marginTop: 10, overflow: "hidden" }}><div style={{ height: "100%", width: `${(100 * p.doneTasks) / total}%`, background: "var(--success)" }} /></div></>}
                </div></section>
              {/* HT-156: with a website, its icon, name and description, and Refresh */}
              <ProjectWebsite project={p} onRead={setData} />
              <section><div className="section-head"><h3>Repository</h3></div>
                <div className="panel kv">
                  <span className="k">Local path</span><span className="mono" style={{ wordBreak: "break-all" }}>{p.repoPath ?? <span className="faint">Not linked</span>}</span>
                  <span className="k">{linkLabel(p.repoUrl)}</span><span className="mono" style={{ wordBreak: "break-all" }}>{p.repoUrl
                    ? <a href={p.repoUrl} onClick={(e) => { e.preventDefault(); openUrl(p.repoUrl!).catch(() => {}); }}>{p.repoUrl.replace(/^https:\/\//, "")}</a>
                    : <span className="faint">Not linked: cards start from the local branch</span>}</span>
                  <span className="k">Main branch</span><span className="mono">{p.defaultBranch}</span>
                  <span className="k">Merging</span><span>{p.leadMayMerge ? "Chief may merge" : <span className="faint">You merge</span>}</span>
                  {p.repoPath && <><span className="k">Status</span><span>{repo == null ? "Checking…" : !repo.isGit ? <span style={{ color: "var(--danger)" }}>Not a git repository</span> : <>On <span className="mono">{repo.branch ?? "?"}</span>{repo.dirty ? <span style={{ color: "var(--warning)" }}> · uncommitted changes</span> : " · clean"}</>}</span></>}
                </div></section>
              <section><div className="section-head"><h3>Budget</h3></div>
                <div className="panel kv">
                  <span className="k">Amount</span><span>{p.budgetAmountMinor != null ? `€${(p.budgetAmountMinor / 100).toLocaleString("en-GB")}` : <span className="faint">—</span>}</span>
                  <span className="k">Hours</span><span>{p.budgetHours ?? <span className="faint">—</span>}</span>
                </div></section>
            </div>
          </div>
        </div>
      </div>}
    </>
  );
}
