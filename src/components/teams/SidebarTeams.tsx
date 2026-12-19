// HT-142 (HT-f; HT-134's TD18–TD20): Teams in the desktop's sidebar, only when TEAMS_ON.
//
// - A section per workspace open on this computer, named after it (YOTECH, in the sidebar's capitals), with its shared
//   projects here: the ones shared from here and the ones opened here, each with its colour, opening its page as any
//   project does. No "shared" marker: the section says it. Your own projects stay under Projects.
// - A project the workspace shares that isn't on this computer yet is a dim row with Open, which opens Open on this
//   computer (OpenSharedProject).
// - The outbox's line in the foot: "2 changes wait to be sent", "Offline: 3 changes wait to be sent", or "1 change not
//   sent" with a red dot; it opens the list, where a refused change has Try again and Drop.
import { useEffect, useRef, useState } from "react";
import { CircleAlert, CloudOff, CloudUpload, RotateCcw, Trash2 } from "lucide-react";
import { outboxDrop, outboxRetry } from "../../api";
import { href, type Route } from "../../router";
import { OUTBOX_TITLE, WAITS, waitingLine } from "../../lib/teams";
import { teamsHere, useTeams } from "../../lib/useTeams";
import type { Project, WorkspaceProject } from "../../types";
import { ProjectMark } from "../ProjectMark";
import { Notice } from "./Notice";
import { OpenSharedProject } from "./OpenSharedProject";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** The ids of the projects that sit under a workspace instead of under Projects. */
export function useWorkspaceProjectIds(): Set<string> {
  const t = useTeams();
  return new Set(teamsHere() ? t.shared.map((s) => s.projectId) : []);
}

/** The sections, after Projects. `projects`: the window's projects (listProjects). `remote`: the window shows another
 *  computer, where Open on this computer isn't offered (it is HOST_ONLY). */
export function WorkspaceSections({ route, projects, remote }: { route: Route; projects: Project[]; remote?: boolean }) {
  const t = useTeams();
  const [opening, setOpening] = useState<WorkspaceProject | null>(null);
  if (!teamsHere()) return null;
  const open = (t.workspaces ?? []).filter((w) => w.openHere || t.shared.some((s) => s.workspaceId === w.id));
  return (
    <>
      {open.map((w) => {
        const here = t.shared.filter((s) => s.workspaceId === w.id)
          .map((s) => projects.find((p) => p.id === s.projectId)).filter((p): p is Project => !!p)
          .sort((a, b) => a.name.localeCompare(b.name));
        const notHere = remote ? [] : (t.projects.get(w.id) ?? []).filter((p) => !p.here && !here.some((h) => h.id === p.projectId));
        if (here.length === 0 && notHere.length === 0) return null;
        return (
          <div className="nav-section" key={w.id} aria-label={w.name} data-workspace={w.id}>
            <div className="nav-label">{w.name}</div>
            {here.map((p) => (
              <a key={p.id} className={`nav-item${route.page === "project" && route.id === p.id ? " on" : ""}`} href={href({ page: "project", id: p.id })}>
                <ProjectMark icon={p.siteIcon} color={p.color ?? "var(--text-3)"} /><span>{p.name}</span>
              </a>
            ))}
            {notHere.map((p) => (
              <button key={p.projectId} type="button" className="nav-item dim" title={`Open ${p.name} on this computer`} onClick={() => setOpening(p)}>
                <ProjectMark icon={null} color={p.color ?? "var(--text-3)"} /><span>{p.name}</span><span className="meta">Open</span>
              </button>
            ))}
          </div>
        );
      })}
      {opening && <OpenSharedProject project={opening} workspace={(t.workspaces ?? []).find((w) => w.id === opening.workspaceId) ?? null}
        onClose={() => setOpening(null)} />}
    </>
  );
}

/** The outbox's line in the sidebar's foot, and its list. Nothing while nothing waits. */
export function OutboxLine() {
  const t = useTeams();
  // where the list opens: above the line, fixed, as the sidebar clips what leaves it
  const [open, setOpen] = useState<{ left: number; bottom: number } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const wrap = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => { if (!wrap.current?.contains(e.target as Node)) setOpen(null); };
    window.addEventListener("mousedown", down);
    return () => window.removeEventListener("mousedown", down);
  }, [open]);
  if (!teamsHere()) return null;
  const items = t.outbox;
  const line = waitingLine(items, t.cloud === "offline");
  if (!line) return null;
  const refused = items.some((i) => i.refused !== null);
  const act = (id: string, f: (id: string) => Promise<void>) => {
    setBusy(id);
    setErr(null);
    f(id).catch((e) => setErr(why(e))).finally(() => setBusy(null));
  };
  return (
    <div className="pop-wrap outbox-wrap" ref={wrap}>
      <button type="button" className={`side-line${refused ? " fail" : ""}`} aria-haspopup="dialog" aria-expanded={!!open} onClick={(e) => {
        const r = e.currentTarget.getBoundingClientRect();
        setOpen((o) => (o ? null : { left: Math.max(8, r.left), bottom: window.innerHeight - r.top + 6 }));
      }}>
        {refused ? <span className="d" style={{ background: "var(--danger)" }} aria-hidden="true" />
          : t.cloud === "offline" ? <CloudOff className="icon" aria-hidden="true" /> : <CloudUpload className="icon" aria-hidden="true" />}
        <span>{line}</span>
      </button>
      {open && (
        <div className="pop outbox-pop" role="dialog" aria-label={OUTBOX_TITLE} style={{ position: "fixed", left: open.left, bottom: open.bottom, top: "auto" }}
          onKeyDown={(e) => { if (e.key === "Escape") { e.preventDefault(); setOpen(null); } }}>
          <div className="pop-label">{OUTBOX_TITLE}</div>
          {items.map((i) => i.refused !== null ? (
            <div className="outbox-refused" key={i.id}>
              <Notice icon={CircleAlert} fail title={i.refused} text={i.what} />
              <div className="row-acts">
                <button type="button" className="btn sm ghost" disabled={busy === i.id} onClick={() => act(i.id, outboxDrop)}><Trash2 className="icon" />Drop</button>
                <button type="button" className="btn sm" disabled={busy === i.id} onClick={() => act(i.id, outboxRetry)}><RotateCcw className="icon" />Try again</button>
              </div>
            </div>
          ) : (
            <div className="outbox-wait" key={i.id}>{i.what}<small>{WAITS}</small></div>
          ))}
          {err && <p className="error" role="alert">{err}</p>}
        </div>
      )}
    </div>
  );
}
