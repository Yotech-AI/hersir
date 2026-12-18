// HT-136: Settings → Hersir Cloud → Workspaces (research 5.1; HT-a's design, HT-134, brings it to its final look): the
// account's workspaces with your role, Open on this computer or Close on this computer, a link to app.hersir.dev for the
// rest, and what hasn't gone to Hersir Cloud yet, with Try again and Drop for a change it refused. Only when TEAMS_ON
// (CloudSettings shows it signed in). Read once the tab is shown, then again on `workspaces-changed`; the outbox follows
// `outbox-changed`. A refusal shows its sentence under its field, as it is.
import { useCallback, useEffect, useState } from "react";
import { ExternalLink, RotateCcw, Trash2, Users } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { onOutboxChanged, onWorkspacesChanged, outbox, outboxDrop, outboxRetry, sharedProjects, workspaceClose, workspaceOpen, workspaces } from "../api";
import { APP_URL, NO_WORKSPACES, OUTBOX_HINT, roleLabel, TEAMS_ON, WORKSPACES_HINT, WORKSPACES_TEXT } from "../lib/teams";
import type { OutboxItem, SharedProject, Workspace } from "../types";
import { Field, FormSection } from "./Form";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** `shown`: the tab is open; nothing is read before. */
export function WorkspacesSettings({ shown = true }: { shown?: boolean }) {
  const [list, setList] = useState<Workspace[] | null>(null);
  const [shared, setShared] = useState<SharedProject[]>([]);
  const [items, setItems] = useState<OutboxItem[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [itemErr, setItemErr] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(() => {
    workspaces().then((w) => { setList(w); setErr(null); }).catch((e) => setErr(why(e)));
    sharedProjects().then(setShared).catch(() => {});
    outbox().then(setItems).catch(() => {});
  }, []);

  useEffect(() => {
    if (!TEAMS_ON || !shown) return;
    load();
    const offs = [onWorkspacesChanged(load), onOutboxChanged(setItems)];
    return () => { offs.forEach((p) => p.then((off) => off()).catch(() => {})); };
  }, [shown, load]);

  if (!TEAMS_ON) return null;

  const toggle = (w: Workspace) => {
    setBusy(w.id);
    setErr(null);
    (w.openHere ? workspaceClose(w.id) : workspaceOpen(w.id)).then(load).catch((e) => setErr(why(e))).finally(() => setBusy(null));
  };
  const act = (id: string, f: (id: string) => Promise<void>) => {
    setBusy(`item-${id}`);
    setItemErr(null);
    f(id).then(() => outbox().then(setItems)).catch((e) => setItemErr(why(e))).finally(() => setBusy(null));
  };
  const sharedHere = (w: Workspace) => shared.filter((p) => p.workspaceId === w.id && p.mode === "host").length;

  return (
    <FormSection id="cloud-workspaces" title="Workspaces" text={WORKSPACES_TEXT}>
      <Field label="Workspaces" wide error={err} hint={list && list.length > 0 ? WORKSPACES_HINT : undefined}>
        {!list ? (err ? null : <span className="faint">Looking for your workspaces…</span>)
          : list.length === 0 ? <span className="faint">{NO_WORKSPACES}</span>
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
                        <button type="button" className="btn sm" disabled={busy === w.id} onClick={() => toggle(w)}>
                          {w.openHere ? "Close on this computer" : "Open on this computer"}
                        </button>
                      </span>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        <div className="bk-actions">
          <button type="button" className="btn sm ghost" onClick={() => { openUrl(APP_URL).catch(() => {}); }}>
            <ExternalLink className="icon" />Open app.hersir.dev
          </button>
        </div>
      </Field>
      {items.length > 0 && (
        <Field label="Waiting to be sent" wide error={itemErr} hint={OUTBOX_HINT}>
          <ul className="backup-list cloud-outbox" aria-label="Waiting to be sent">
            {items.map((i) => (
              <li key={i.id}>
                <div className="bk-row">
                  <span className="bk-when">{i.what}</span>
                  <span className={i.refused ? "bk-what warn" : "bk-what muted"}>{i.refused ?? "Waits to be sent"}</span>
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
    </FormSection>
  );
}
