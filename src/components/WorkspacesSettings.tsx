// HT-136: Settings → Hersir Cloud → Workspaces (research 5.1): the account's workspaces with your role, Open on this
// computer or Close on this computer, a link to app.hersir.dev for the rest, and what hasn't gone to Hersir Cloud yet, with
// Try again and Drop for a change it refused. Only when TEAMS_ON (CloudSettings shows it signed in).
//
// HT-142: in HT-a's final look (HT-134's TD01–TD08): its states (looking, none yet, signed out, Hersir Cloud out of reach),
// the line under the list, and Open and Close asking first: Open says what shows where, and that a viewer reads and changes
// nothing; Close says which copies go and which projects are shared from here. It reads the desktop's Teams store
// (lib/useTeams), again once the tab shows. A refusal shows its sentence under its field, as it is.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { ExternalLink, RotateCcw, Trash2, Users } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { listProjects, outboxDrop, outboxRetry, workspaceClose, workspaceOpen } from "../api";
import {
  APP_URL, CLOSE_WS_ASK, closeWsText, NO_WORKSPACES, OPEN_WS_ASK, openWsText, OUTBOX_HINT, OUTBOX_TITLE, roleLabel, TEAMS_ON, WAITS,
  WORKSPACES_HINT, WORKSPACES_LOOKING, WORKSPACES_OFFLINE, WORKSPACES_SIGNED_OUT, WORKSPACES_TEXT,
} from "../lib/teams";
import { refreshTeams, useTeams } from "../lib/useTeams";
import type { Project, Workspace } from "../types";
import { Field, FormSection } from "./Form";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** `shown`: the tab is open; it reads again then. */
export function WorkspacesSettings({ shown = true }: { shown?: boolean }) {
  const t = useTeams();
  const [err, setErr] = useState<string | null>(null);
  const [itemErr, setItemErr] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [asking, setAsking] = useState<Workspace | null>(null);

  useEffect(() => { if (TEAMS_ON && shown) refreshTeams(); }, [shown]);

  if (!TEAMS_ON) return null;

  const list = t.workspaces;
  const act = (id: string, f: (id: string) => Promise<void>) => {
    setBusy(`item-${id}`);
    setItemErr(null);
    f(id).catch((e) => setItemErr(why(e))).finally(() => setBusy(null));
  };
  const sharedHere = (w: Workspace) => t.shared.filter((p) => p.workspaceId === w.id && p.mode === "host").length;
  const none = list !== null && list.length === 0;
  const body = list === null ? <span className="faint">{WORKSPACES_LOOKING}</span>
    : t.cloud === "signed_out" ? <span className="faint">{WORKSPACES_SIGNED_OUT}</span>
    : t.cloud === "offline" && none ? <span className="faint" role="status">{WORKSPACES_OFFLINE}</span>
    : none ? <span className="faint">{NO_WORKSPACES}</span>
    : (
      <ul className="backup-list cloud-workspaces" aria-label="Workspaces">
        {list.map((w) => {
          const n = sharedHere(w);
          return (
            <li key={w.id}>
              <div className="bk-row">
                <span className="bk-when"><Users className="icon" />{w.name}</span>
                <span className="bk-what muted">
                  <span className="chip-id" aria-label={`Your role: ${roleLabel(w.role)}`}>{roleLabel(w.role)}</span>
                  {w.openHere && <> · open here</>}
                  {n > 0 && <> · {n === 1 ? "1 project shared from here" : `${n} projects shared from here`}</>}
                </span>
                <span className="bk-do">
                  <button type="button" className="btn sm" disabled={busy === w.id} onClick={() => { setErr(null); setAsking(w); }}>
                    {w.openHere ? "Close on this computer" : "Open on this computer"}
                  </button>
                </span>
              </div>
            </li>
          );
        })}
      </ul>
    );

  return (
    <FormSection id="cloud-workspaces" title="Workspaces" text={WORKSPACES_TEXT}>
      <Field label="Workspaces" wide error={err} hint={list && list.length > 0 && t.cloud === "ok" ? WORKSPACES_HINT : undefined}>
        {body}
        {t.cloud !== "signed_out" && (
          <div className="bk-actions">
            <button type="button" className="btn sm ghost" onClick={() => { openUrl(APP_URL).catch(() => {}); }}>
              <ExternalLink className="icon" />Open app.hersir.dev
            </button>
          </div>
        )}
      </Field>
      {t.outbox.length > 0 && (
        <Field label={OUTBOX_TITLE} wide error={itemErr} hint={OUTBOX_HINT}>
          <ul className="backup-list cloud-outbox" aria-label={OUTBOX_TITLE}>
            {t.outbox.map((i) => (
              <li key={i.id}>
                <div className="bk-row">
                  <span className="bk-when">{i.what}</span>
                  <span className="bk-what" style={{ color: i.refused ? "var(--danger)" : "var(--text-2)" }}>{i.refused ?? WAITS}</span>
                  <span className="bk-do">
                    {i.refused && <>
                      <button type="button" className="btn sm" disabled={busy === `item-${i.id}`} onClick={() => act(i.id, outboxRetry)}>
                        <RotateCcw className="icon" />Try again</button>
                      <button type="button" className="btn sm ghost" disabled={busy === `item-${i.id}`} onClick={() => act(i.id, outboxDrop)}>
                        <Trash2 className="icon" />Drop</button>
                    </>}
                  </span>
                </div>
              </li>
            ))}
          </ul>
        </Field>
      )}
      {asking && <WorkspaceAsk w={asking} onCancel={() => setAsking(null)} onDone={(e) => {
        setAsking(null);
        if (e) setErr(e);
      }} busy={busy === asking.id} setBusy={(b) => setBusy(b ? asking.id : null)} />}
    </FormSection>
  );
}

/** Open (TD07) or Close (TD08) a workspace on this computer: the ask, then the command. */
function WorkspaceAsk({ w, onCancel, onDone, busy, setBusy }: {
  w: Workspace; onCancel: () => void; onDone: (err: string | null) => void; busy: boolean; setBusy: (b: boolean) => void;
}) {
  const t = useTeams();
  const [projects, setProjects] = useState<Project[] | null>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => { cancel.current?.focus(); }, []);
  useEffect(() => { if (w.openHere) listProjects().then(setProjects).catch(() => setProjects([])); }, [w.openHere]);
  const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onCancel(); } };
  const names = (mode: "host" | "copy") => t.shared.filter((s) => s.workspaceId === w.id && s.mode === mode)
    .map((s) => projects?.find((p) => p.id === s.projectId)?.name).filter((n): n is string => !!n);
  const go = () => {
    setBusy(true);
    (w.openHere ? workspaceClose(w.id) : workspaceOpen(w.id))
      .then(() => { refreshTeams(); onDone(null); })
      .catch((e) => onDone(why(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onCancel(); }}>
      <div className="ask" role="alertdialog" aria-modal="true" aria-labelledby="ws-ask-q" onKeyDown={onKey}>
        <h2 id="ws-ask-q">{w.openHere ? CLOSE_WS_ASK(w.name) : OPEN_WS_ASK(w.name)}</h2>
        <p>{w.openHere ? closeWsText(names("copy"), names("host"), w.name) : openWsText(w.name, w.role === "viewer")}</p>
        <div className="ask-actions">
          <button ref={cancel} type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
          <button type="button" className={`btn ${w.openHere ? "danger" : "primary"}`} disabled={busy || (w.openHere && projects === null)} onClick={go}>
            {w.openHere ? "Close here" : "Open here"}</button>
        </div>
      </div>
    </div>
  );
}
