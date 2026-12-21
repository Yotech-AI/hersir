import { useEffect, useState } from "react";
import { cancelWorktreeRemoval, listOldWorktrees, sccacheHint, startWorktreeRemoval, worktreeRemoval } from "../api";
import type { OldWorktree, WorktreeRemoval } from "../types";
import { formatBytes } from "../lib/format";
import { REMOVE_NOTE, SCCACHE_HINT, anywayLine, byProject, overCapLine, progressLine, projectLine, rowFacts, staysLine } from "../lib/worktrees";

/** How many of a worktree's uncommitted files show under its row. */
const SHOWN = 10;
/** How often the page asks how far a removal got while it runs. */
const POLL_MS = 1000;

/** Settings → Data (HT-116): every card's worktree by project, with the disk use per project and in total, and whether a
 *  project has more than `cap` (Worktrees per project). Remove asks first, then runs in the background: the progress shows
 *  here ("Removed 12 of 95 · 34 GB freed"), you can leave the page meanwhile, and it ends with a result per worktree.
 *  HT-168: a row lists the files that keep its worktree (agents' scratch files and mode changes don't). For one with such
 *  files and every commit pushed, Remove asks to Remove anyway, naming the files, which go into git's stash first; one
 *  with commits that aren't pushed says it stays, with no Remove anyway. HT-162: Stop, while it runs, ends it after the
 *  worktree it is on.
 *  HT-166: above the list, a line to install sccache when a project has Rust code and sccache is missing. */
export function OldWorktrees({ cap }: { cap?: number } = {}) {
  const [list, setList] = useState<OldWorktree[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  /** The cards whose worktrees wait for your confirmation. */
  const [asking, setAsking] = useState<string[] | null>(null);
  /** The card whose worktree with uncommitted changes waits for Remove anyway, or (HT-168) with unpushed commits says
   *  why it stays. */
  const [anyway, setAnyway] = useState<string | null>(null);
  /** The removal running now, or the last one that ended since Hersir started. */
  const [job, setJob] = useState<WorktreeRemoval | null>(null);
  /** HT-166: a project has Rust code and sccache isn't on the PATH the runs use. */
  const [rust, setRust] = useState(false);
  const load = () => listOldWorktrees().then((l) => { setList(l); setErr(null); }).catch((e) => setErr(String(e)));
  useEffect(() => {
    load();
    worktreeRemoval().then((j) => setJob(j ?? null)).catch(() => {});
    sccacheHint().then((on) => setRust(on === true)).catch(() => {});
  }, []);
  const running = !!job?.running;
  // while it runs: ask how far it got, and read the list again once it ended
  useEffect(() => {
    if (!running) return;
    const t = setInterval(() => {
      worktreeRemoval().then((j) => { setJob(j ?? null); if (!j?.running) load(); }).catch(() => {});
    }, POLL_MS);
    return () => clearInterval(t);
  }, [running]);
  const remove = async (ids: string[], stash: boolean) => {
    setAsking(null);
    setAnyway(null);
    setMsg(null);
    try { setJob(await startWorktreeRemoval(ids, stash)); } catch (e) { setMsg(String(e)); }
  };
  const stop = async () => {
    try { const j = await cancelWorktreeRemoval(); if (j) setJob(j); } catch (e) { setMsg(String(e)); }
  };
  const ask = (w: OldWorktree) => {
    if (w.uncommitted > 0 || (w.unpushed ?? 0) > 0) { setAsking(null); setAnyway(w.taskId); } else { setAnyway(null); setAsking([w.taskId]); }
  };
  const hint = rust ? <span className="faint" role="note">{SCCACHE_HINT}</span> : null;
  if (err) return <>{hint}<span className="warn">{err}</span></>;
  if (!list) return <>{hint}<span className="faint">Counting disk use…</span></>;
  const finished = list.filter((w) => w.finished && !w.live);
  const size = (ws: OldWorktree[]) => formatBytes(ws.reduce((n, w) => n + w.bytes, 0));
  const askingFor = list.filter((w) => asking?.includes(w.taskId));
  const anywayFor = list.find((w) => w.taskId === anyway && !w.live);
  const projects = byProject(list, cap);
  const kept = (job && !job.running ? job.results.filter((r) => !r.removed) : []);
  return (
    <div className="old-worktrees">
      {hint}
      {list.length === 0 ? <span className="faint">No card has a worktree.</span> : (
        <>
          <span className="ow-total">All projects: <span className="mono">{projectLine(list.length, list.reduce((n, w) => n + w.bytes, 0))}</span></span>
          {projects.map((p) => (
            <section key={p.key} className="ow-project" aria-label={`${p.name}'s worktrees`}>
              <div className="ow-row ow-head"><b className="ow-card">{p.name}</b><span className="ow-size mono">{projectLine(p.worktrees.length, p.bytes)}</span></div>
              {p.overCap && cap != null && <span className="warn" role="note">{overCapLine(cap)}</span>}
              <ul>
                {p.worktrees.map((w) => {
                  const files = w.changes.slice(0, SHOWN);
                  const facts = rowFacts(w);
                  return (
                    <li key={w.taskId}>
                      <div className="ow-row">
                        <span className="ow-card"><b className="mono">{w.identifier}</b> {w.title}
                          <span className="faint"> · {w.column || w.category}{facts.length > 0 ? ` · ${facts.join(" · ")}` : ""}</span></span>
                        <span className="ow-size mono">{formatBytes(w.bytes)}</span>
                        <button className="btn ghost sm" disabled={running || w.live} title={w.path} onClick={() => ask(w)}>Remove</button>
                      </div>
                      {files.length > 0 && (
                        <ul className="ow-files" aria-label={`${w.identifier}'s uncommitted changes`}>
                          {files.map((f) => (
                            <li key={f.path}><span className={`ow-change ${f.change}`}>{f.change}</span><span className="ow-path mono">{f.path}</span></li>
                          ))}
                          {w.uncommitted > files.length && <li className="faint">and {w.uncommitted - files.length} more</li>}
                        </ul>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </>
      )}
      {job && (
        <div className="ow-progress" role="status" aria-live="polite">
          <span>{progressLine(job)}{job.running ? "" : "."}</span>
          {job.running && <progress max={Math.max(job.total, 1)} value={job.done} />}
          {job.running && (
            <span className="ow-actions"><button className="btn ghost sm" disabled={!!job.stopped} onClick={stop}
              title="Stops after the worktree it is on">Stop</button></span>
          )}
          {kept.length > 0 && (
            <ul className="ow-results" aria-label="Worktrees that stayed">
              {kept.map((r) => <li key={r.taskId}><b className="mono">{r.identifier}</b> <span className="warn">{r.note}.</span></li>)}
            </ul>
          )}
        </div>
      )}
      {anywayFor && (anywayFor.unpushed ?? 0) > 0 ? (
        <div className="ow-confirm" role="alertdialog" aria-label="A worktree that stays">
          <span>{staysLine(anywayFor)}</span>
          <span className="ow-actions"><button className="btn ghost sm" onClick={() => setAnyway(null)}>OK</button></span>
        </div>
      ) : anywayFor ? (
        <div className="ow-confirm" role="alertdialog" aria-label="Remove a worktree with work only here">
          <span>{anywayLine(anywayFor)}</span>
          <span className="ow-actions"><button className="btn ghost sm" onClick={() => setAnyway(null)}>Keep</button>
            <button className="btn danger sm" disabled={running} onClick={() => remove([anywayFor.taskId], true)}>Remove anyway</button></span>
        </div>
      ) : asking && askingFor.length > 0 ? (
        <div className="ow-confirm" role="alertdialog" aria-label="Remove worktrees">
          <span>{askingFor.length === 1 ? `Remove ${askingFor[0].identifier}'s worktree (${size(askingFor)})?` : `Remove ${askingFor.length} worktrees (${size(askingFor)})?`} {REMOVE_NOTE}</span>
          <span className="ow-actions"><button className="btn ghost sm" onClick={() => setAsking(null)}>Keep</button>
            <button className="btn danger sm" disabled={running} onClick={() => remove(asking, false)}>Remove</button></span>
        </div>
      ) : finished.length > 1 && (
        <div><button className="btn sm" disabled={running} onClick={() => { setAnyway(null); setAsking(finished.map((w) => w.taskId)); }}>Remove all finished ({finished.length}, {size(finished)})</button></div>
      )}
      {msg && <span className="hint" role="status">{msg}</span>}
    </div>
  );
}
