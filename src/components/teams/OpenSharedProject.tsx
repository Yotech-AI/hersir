// HT-142 (HT-f; HT-134's TD15–TD17; research 5.1 and phase 3): Open on this computer: a workspace's shared project opens
// here as a copy (`openSharedProject`) with your clone of its repository and which of your agents work its columns.
//
// - Folder, with Browse…: under it "A clone of github.com/groene-fiets/webshop, on main." once the folder is that clone
//   (`checkRepo`), or "~/Herd/webshop is a clone of github.com/sam/webshop-old, not of github.com/groene-fiets/webshop."
//   (TD16), and Open waits for the right folder.
// - Its columns here: each column with one of your agents, or Nobody; a column whose name one of your own columns has starts
//   with that column's agent. "These are this computer's own: the workspace doesn't see them."
// - HT-171: and on each, "Starts cards by itself" (a column's Auto, this computer's own: `openSharedProject`'s `auto`). It
//   can be ticked only where it would work, as Auto asks: a column that takes agents (not Backlog or Review), with one of
//   your agents picked and a next column for a finished card; elsewhere it shows faded. It starts as your own same-named
//   column has it, and picking an agent on a column from Nobody ticks it.
// - Its key taken here (TD17): "You have a project GFW on this computer already" with Rename mine, which opens that
//   project's Edit; Open waits.
// A refusal of Hersir Cloud or of Hersir shows its sentence in the dialog, as it is.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { CircleAlert, FolderOpen } from "lucide-react";
import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { checkRepo, getTeam, listProjects, openSharedProject } from "../../api";
import { useDrawer } from "../../lib/drawers";
import {
  cloneOf, keyTakenText, keyTakenTitle, notItsClone, OPEN_PROJECT_COLUMNS_HINT, OPEN_PROJECT_LEAD, OPEN_PROJECT_TITLE, STARTS_BY_ITSELF,
} from "../../lib/teams";
import { refreshTeams } from "../../lib/useTeams";
import { useData } from "../../lib/useData";
import type { Workspace, WorkspaceColumn, WorkspaceProject } from "../../types";
import { Notice } from "./Notice";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** "https://github.com/Org/Repo.git", "git@github.com:org/repo" → "github.com/org/repo". */
export function repoPlace(url: string | null | undefined): string | null {
  if (!url) return null;
  let s = url.trim().replace(/\.git$/i, "").replace(/\/+$/, "");
  s = s.replace(/^[a-z+]+:\/\//i, "").replace(/^[^@/]+@/, "").replace(/^([^/:]+):(?!\d)/, "$1/");
  return s.toLowerCase() || null;
}

/** Done and cancelled columns start nothing: they aren't offered. */
const WORKS = (category: string) => category !== "done" && category !== "cancelled";
/** HT-171: a column whose agents may start its cards by themselves (a column's Auto): one that takes agents, with a next
 *  column for a finished card. Backlog and Review take no agents (gizai-core's columns::NO_AGENTS). */
export const mayStartItself = (c: WorkspaceColumn) => !["backlog", "review", "done", "cancelled"].includes(c.category) && !!c.nextStateId;

export function OpenSharedProject({ project: p, workspace, onClose }: {
  project: WorkspaceProject; workspace: Workspace | null; onClose: () => void;
}) {
  const team = useData(() => getTeam(null), []);
  const mine = useData(() => listProjects(), [], { counts: false });
  const agents = useMemo(() => (team.data?.members ?? []).filter((m) => m.kind === "agent" && m.status === "active"), [team.data]);
  const columns = useMemo(() => p.columns.filter((c) => WORKS(c.category)), [p.columns]);
  const [folder, setFolder] = useState("");
  const [clone, setClone] = useState<{ ok: boolean; line: string } | null>(null);
  const [picks, setPicks] = useState<Record<string, string>>({});
  const [auto, setAuto] = useState<Record<string, boolean>>({});
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const drawer = useDrawer();
  useEffect(() => { cancel.current?.focus(); }, []);

  // a column named as one of your own starts with its first agent, and starts cards by itself as that column does
  useEffect(() => {
    if (!team.data) return;
    const same = (c: WorkspaceColumn) => team.data!.states.find((s) => s.name.trim().toLowerCase() === c.name.trim().toLowerCase());
    const firstAgent = (c: WorkspaceColumn) => same(c)?.agentIds?.find((id) => agents.some((x) => x.actorId === id)) ?? "";
    setPicks((now) => {
      const next = { ...now };
      for (const c of columns) if (next[c.id] === undefined) next[c.id] = firstAgent(c);
      return next;
    });
    setAuto((now) => {
      const next = { ...now };
      for (const c of columns) if (next[c.id] === undefined) next[c.id] = !!same(c)?.auto && !!firstAgent(c) && mayStartItself(c);
      return next;
    });
  }, [team.data, columns, agents]);
  const pickAgent = (c: WorkspaceColumn, agent: string) => {
    const was = picks[c.id] ?? "";
    setPicks((x) => ({ ...x, [c.id]: agent }));
    // Nobody starts nothing; an agent picked from Nobody starts the column's cards, where it can
    if (!agent) setAuto((x) => ({ ...x, [c.id]: false }));
    else if (!was && mayStartItself(c)) setAuto((x) => ({ ...x, [c.id]: true }));
  };

  const repo = repoPlace(p.repoUrl);
  const check = (path: string) => {
    const f = path.trim();
    setClone(null);
    if (!f || !repo) return;
    checkRepo(f).then((r) => {
      const theirs = repoPlace(r.github ?? r.bitbucket ?? null);
      // a remote Hersir can't read (not GitHub or Bitbucket) isn't held against the folder; one that differs is
      if (!r.isGit || (theirs !== null && theirs !== repo)) setClone({ ok: false, line: notItsClone(f, theirs, repo) });
      else setClone({ ok: true, line: theirs ? cloneOf(repo, r.branch ?? p.defaultBranch) : `A git repository${r.branch ? `, on ${r.branch}` : ""}.` });
    }).catch((e) => setClone({ ok: false, line: why(e) }));
  };
  const browse = async () => {
    try {
      const dir = await pickFolder({ directory: true, multiple: false, title: OPEN_PROJECT_TITLE(p.name) });
      if (typeof dir === "string" && dir) { setFolder(dir); check(dir); }
    } catch (e) { setErr(why(e)); }
  };
  const taken = p.keyTaken ? (mine.data ?? []).find((x) => x.key.toLowerCase() === p.key.toLowerCase()) ?? null : null;
  const go = () => {
    setBusy(true);
    setErr(null);
    const map: Record<string, string[]> = {};
    for (const c of columns) map[c.id] = picks[c.id] ? [picks[c.id]!] : [];
    const starts = columns.filter((c) => auto[c.id] && picks[c.id] && mayStartItself(c)).map((c) => c.id);
    openSharedProject(p.workspaceId, p.projectId, folder.trim(), map, starts)
      .then(() => { refreshTeams(); onClose(); })
      .catch((e) => setErr(why(e)))
      .finally(() => setBusy(false));
  };
  const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); } };
  const ready = !!folder.trim() && !p.keyTaken && (!repo || clone?.ok === true);

  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="ask wide open-shared-ask" role="dialog" aria-modal="true" aria-labelledby="open-shared-q" onKeyDown={onKey}>
        <h2 id="open-shared-q">{OPEN_PROJECT_TITLE(p.name)}</h2>
        <p>{OPEN_PROJECT_LEAD}</p>
        {p.keyTaken && (
          <Notice icon={CircleAlert} fail role="alert" title={keyTakenTitle(p.key)} text={keyTakenText(workspace?.name ?? "the workspace", p.key)}
            actions={taken && <button type="button" className="btn sm" onClick={() => { drawer({ kind: "project", id: taken.id }); onClose(); }}>Rename mine</button>} />
        )}
        <div className="fld">
          <label htmlFor="open-shared-folder">Folder</label>
          <div className="row">
            <input id="open-shared-folder" className="input mono" value={folder} placeholder="Your clone of its repository"
              onChange={(e) => { setFolder(e.target.value); setClone(null); }} onBlur={() => check(folder)} />
            <button type="button" className="btn" onClick={browse}><FolderOpen className="icon" />Browse…</button>
          </div>
          {clone && !clone.ok ? <span className="error" role="alert">{clone.line}</span>
            : clone?.ok ? <span className="hint"><span className="dotw ok"><span className="d ok" aria-hidden="true" />{clone.line}</span></span>
            : repo ? <span className="hint">{`Your clone of ${repo}.`}</span> : null}
        </div>
        {columns.length > 0 && (
          <div className="fld">
            <span className="lab">Its columns here</span>
            <div className="ws-rows">
              {columns.map((c) => {
                const can = mayStartItself(c) && !!picks[c.id];
                return (
                  <div className="ws-row" key={c.id}>
                    <div className="grow"><b>{c.name}</b></div>
                    <select className="select" aria-label={`Agent on ${c.name}`} value={picks[c.id] ?? ""}
                      onChange={(e) => pickAgent(c, e.target.value)}>
                      <option value="">Nobody</option>
                      {agents.map((a) => <option key={a.actorId} value={a.actorId}>{a.name}</option>)}
                    </select>
                    <label className={`check${can ? "" : " off"}`}>
                      <input type="checkbox" checked={can && !!auto[c.id]} disabled={!can} aria-label={`${c.name}: ${STARTS_BY_ITSELF}`}
                        onChange={(e) => setAuto((x) => ({ ...x, [c.id]: e.target.checked }))} />{STARTS_BY_ITSELF}
                    </label>
                  </div>
                );
              })}
            </div>
            <span className="hint">{OPEN_PROJECT_COLUMNS_HINT}</span>
          </div>
        )}
        {err && <p className="error" role="alert" style={{ color: "var(--danger)", marginTop: 12 }}>{err}</p>}
        <div className="ask-actions">
          <button ref={cancel} type="button" className="btn ghost" onClick={onClose}>Cancel</button>
          <button type="button" className="btn primary" disabled={busy || !ready} onClick={go}>{busy ? "Opening…" : "Open"}</button>
        </div>
      </div>
    </div>
  );
}
