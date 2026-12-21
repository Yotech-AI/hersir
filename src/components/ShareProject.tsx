// HT-136: Share with a workspace (research 5.1), on the project's page, only when TEAMS_ON and on this computer's own
// window (the commands are HOST_ONLY). Not shared: Share with a workspace opens the ask: the workspace (the ones where your
// role may share), what goes up and what stays here, Cancel and Share. Shared from here: Shared with Yotech, which asks
// Stop sharing. A refusal shows its sentence in the ask, as it is.
// HT-142: in HT-a's final look (HT-134's TD09–TD14): the line on what members see, "Goes up" and "Stays here" as two
// headed boxes, the note on secrets, Sharing… while the board goes up, and the stop's words.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { CloudUpload, LoaderCircle, Lock, Share2, ShieldCheck, Users } from "lucide-react";
import { onWorkspacesChanged, shareProject, sharedProjects, unshareProject, workspaces } from "../api";
import {
  mayShare, NO_WORKSPACES, SHARE_GOES, SHARE_LEAD, SHARE_NO_ROLE, SHARE_SECRET, SHARE_STAYS, SHARE_TITLE, STOP_ASK, STOP_TEXT, TEAMS_ON,
} from "../lib/teams";
import { refreshTeams } from "../lib/useTeams";
import { isWebApp } from "../lib/webApp";
import type { SharedProject, Workspace } from "../types";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

export function ShareProjectButton({ projectId, projectKey }: { projectId: string; projectKey: string }) {
  const [shared, setShared] = useState<SharedProject | null>(null);
  const [name, setName] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);

  useEffect(() => {
    if (!TEAMS_ON || isWebApp()) return;
    const read = () => sharedProjects().then((all) => {
      const s = all.find((p) => p.projectId === projectId) ?? null;
      setShared(s);
      if (s) workspaces().then((w) => setName(w.find((x) => x.id === s.workspaceId)?.name ?? null)).catch(() => setName(null));
    }).catch(() => {});
    read();
    const off = onWorkspacesChanged(read);
    return () => { off.then((f) => f()).catch(() => {}); };
  }, [projectId]);

  if (!TEAMS_ON || isWebApp()) return null;
  return (
    <>
      <button type="button" className="btn" onClick={() => setAsking(true)}>
        {shared ? <><Users className="icon" />{name ? `Shared with ${name}` : "Shared"}</> : <><Share2 className="icon" />Share with a workspace</>}
      </button>
      {asking && <ShareAsk projectId={projectId} projectKey={projectKey} shared={shared}
        onDone={(s) => { setShared(s); setAsking(false); refreshTeams(); }} onCancel={() => setAsking(false)} />}
    </>
  );
}

/** The ask: share with a workspace, or stop sharing. */
function ShareAsk({ projectId, projectKey, shared, onDone, onCancel }: {
  projectId: string; projectKey: string; shared: SharedProject | null; onDone: (s: SharedProject | null) => void; onCancel: () => void;
}) {
  const [list, setList] = useState<Workspace[] | null>(null);
  const [pick, setPick] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);

  useEffect(() => { cancel.current?.focus(); }, []);
  useEffect(() => {
    workspaces().then((all) => {
      setList(all);
      const first = all.find(mayShare);
      if (first) setPick((p) => p || first.id);
    }).catch((e) => { setList([]); setErr(why(e)); });
  }, []);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onCancel(); }
  };
  const writable = (list ?? []).filter(mayShare);
  const name = shared ? (list?.find((w) => w.id === shared.workspaceId)?.name ?? "the workspace") : "";

  const share = () => {
    if (!pick) return;
    setBusy(true);
    setErr(null);
    shareProject(projectId, pick)
      .then(() => onDone({ projectId, workspaceId: pick, mode: "host" }))
      .catch((e) => setErr(why(e)))
      .finally(() => setBusy(false));
  };
  const stop = () => {
    setBusy(true);
    setErr(null);
    unshareProject(projectId).then(() => onDone(null)).catch((e) => setErr(why(e))).finally(() => setBusy(false));
  };

  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onCancel(); }}>
      <div ref={box} className={`ask bk-ask share-ask${shared ? "" : " wide"}`} role="alertdialog" aria-modal="true" aria-labelledby="share-ask-q" onKeyDown={onKey}>
        {shared ? (
          <>
            <h2 id="share-ask-q">{STOP_ASK(projectKey, name)}</h2>
            <p>{shared.mode === "host" ? STOP_TEXT : "It was shared from another computer: stop sharing it there."}</p>
            {err && <p className="error" role="alert">{err}</p>}
            <div className="ask-actions">
              <button ref={cancel} type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
              {shared.mode === "host" && <button type="button" className="btn danger" disabled={busy} onClick={stop}>Stop sharing</button>}
            </div>
          </>
        ) : (
          <>
            <h2 id="share-ask-q">{SHARE_TITLE(projectKey)}</h2>
            <label className="field-inline">
              <span>Workspace</span>
              {list === null ? <span className="faint">Looking for your workspaces…</span>
                : writable.length === 0 ? <span className="faint">{list.length === 0 ? NO_WORKSPACES : SHARE_NO_ROLE}</span>
                : (
                  <select className="input" value={pick} aria-label="Workspace" onChange={(e) => setPick(e.target.value)}>
                    {writable.map((w) => <option key={w.id} value={w.id}>{w.name}</option>)}
                  </select>
                )}
            </label>
            <p style={{ marginTop: 10 }}>{SHARE_LEAD}</p>
            <div className="two-cols">
              <div><h4><CloudUpload className="icon" />Goes up</h4><p>{SHARE_GOES}</p></div>
              <div><h4><Lock className="icon" />Stays here</h4><p>{SHARE_STAYS}</p></div>
            </div>
            <div className="note"><ShieldCheck className="icon" /><span>{SHARE_SECRET}</span></div>
            {err && <p className="error" role="alert">{err}</p>}
            <div className="ask-actions">
              <button ref={cancel} type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
              <button type="button" className="btn primary" disabled={busy || !pick} onClick={share}>
                {busy ? <><LoaderCircle className="icon spin" />Sharing…</> : "Share"}</button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
