// Settings → Hersir Cloud → Use from other devices (GA-328; GA-317's sheet B, B1 to B4 and B6 to B9, and frame 1; research
// 3.13 and 5.8), after Cloud Backup: the switch, Keep this computer awake, the devices paired with it (connected now or when
// last seen, what each may do) with Last actions and Remove…, and Connect a phone (PairDialog, HT-174). The controls save at once
// (remote_set). The switch can't be turned on while signed out or without a plan: the reason is its hint; an unreachable
// Hersir Cloud is a warning line. Then Add a computer, the other way round: this computer working on another's projects.
import { useEffect, useRef, useState } from "react";
import { History, Laptop, MonitorSmartphone, Smartphone, Trash2, TriangleAlert } from "lucide-react";
import { remoteDeviceLog, remoteRemoveDevice, remoteSet } from "../api";
import type { RemoteAction, RemoteDevice } from "../types";
import { useWorkspace } from "../lib/hosts";
import { useRemote } from "../lib/useRemote";
import { actionWords, ADD_COMPUTER, AWAKE_HINT, awakeLabel, CONNECT_PHONE, deviceLine, lastActionsText, lastActionsTitle, noDevices, remoteText, removeDeviceAsk,
  removeDeviceText, useHint, useLabel } from "../lib/remote";
import { backupWhen } from "../lib/backups";
import { CloudAsk } from "./CloudRestore";
import { Field, FieldControls, FormSection } from "./Form";
import { AddComputer } from "./AddComputer";
import { AskBox, PairDialog } from "./PairDialog";

type Asking = { kind: "pair" } | { kind: "log"; device: RemoteDevice } | { kind: "remove"; device: RemoteDevice } | { kind: "add-computer" };

export function RemoteSettings({ shown = true }: { shown?: boolean }) {
  const ws = useWorkspace();
  const { status: s, error: loadErr, take } = useRemote(shown);
  const [err, setErr] = useState<Partial<Record<"on" | "devices", string | null>>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [asking, setAsking] = useState<Asking | null>(null);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  // a Hersir without Remote: nothing to show
  if (!s) return loadErr && !/not found|unknown command/i.test(loadErr) ? (
    <FormSection title="Use from other devices" text={remoteText(ws.own?.name ?? "this computer")}>
      <Field label="Use from other devices" wide error={loadErr}><span className="faint">It can't be shown now.</span></Field>
    </FormSection>
  ) : null;

  const host = ws.own?.name ?? "this computer";
  const now = Date.now();
  const run = (what: string, field: "on" | "devices", f: () => Promise<unknown>, then?: () => void) => {
    setErr((e) => ({ ...e, [field]: null }));
    setBusy(what);
    f().then(() => { if (alive.current) then?.(); })
      .catch((e) => { if (alive.current) setErr((x) => ({ ...x, [field]: String(e) })); })
      .finally(() => { if (alive.current) setBusy((b) => (b === what ? null : b)); });
  };
  const set = (change: { on?: boolean; keepAwake?: boolean }) => run("set", "on", async () => take(await remoteSet(change)));
  const remove = (d: RemoteDevice) => { setAsking(null); run(`remove-${d.id}`, "devices", async () => take(await remoteRemoveDevice(d.id))); };
  const blocked = !s.on && (s.problem?.kind === "signed_out" || s.problem?.kind === "plan");
  const warning = s.problem && !blocked && s.problem.kind !== "signed_out" && s.problem.kind !== "plan" ? s.problem.message : null;

  return (
    <>
      <FormSection title="Use from other devices" text={remoteText(host)}>
        <Field label="Use from other devices" error={err.on} hint={blocked ? s.problem?.message : useHint(host)}><FieldControls>
          <label className="check"><input type="checkbox" checked={s.on} disabled={blocked || busy === "set"} onChange={(e) => set({ on: e.target.checked })} />{useLabel(host)}</label>
          {warning && <div className="gh-line warning" role="status"><TriangleAlert className="icon" /><span>{warning}</span></div>}
        </FieldControls></Field>
        <Field label="Keep awake" hint={AWAKE_HINT}>
          <label className="check"><input type="checkbox" checked={s.keepAwake} disabled={!s.on || busy === "set"} onChange={(e) => set({ keepAwake: e.target.checked })} />{awakeLabel(host)}</label>
        </Field>
        <Field label="Your devices" wide error={err.devices}>
          {s.devices.length === 0 ? <span className="faint">{noDevices(host)}</span> : (
            <ul className="backup-list remote-list" aria-label="Your devices">
              {s.devices.map((d) => {
                const Kind = d.kind === "web" ? Smartphone : Laptop;
                const line = deviceLine(d, now);
                return (
                  <li key={d.id}><div className="bk-row">
                    <span className="bk-when"><Kind className="icon" />{d.name}
                      {d.connected && <span className="remote-dot" aria-hidden="true" />}
                      <span className="muted">{line}</span></span>
                    <span className="bk-do">
                      <button type="button" className="btn sm ghost" aria-label={`${d.name}'s last actions`} onClick={() => setAsking({ kind: "log", device: d })}>
                        <History className="icon" />Last actions</button>
                      <button type="button" className="btn sm ghost" aria-label={`Remove ${d.name}…`} disabled={busy === `remove-${d.id}`}
                        onClick={() => setAsking({ kind: "remove", device: d })}><Trash2 className="icon" />Remove…</button>
                    </span>
                  </div></li>
                );
              })}
            </ul>
          )}
          <div className="bk-actions">
            <button type="button" className="btn sm" disabled={!s.on} onClick={() => setAsking({ kind: "pair" })}><Smartphone className="icon" />{CONNECT_PHONE}</button>
          </div>
        </Field>
        {s.signedIn && (
          <Field label="Your other computers" hint="Work on another computer's projects from here: pair with the code it shows.">
            <div className="bk-actions">
              <button type="button" className="btn sm" onClick={() => setAsking({ kind: "add-computer" })}><MonitorSmartphone className="icon" />{ADD_COMPUTER}</button>
            </div>
          </Field>
        )}
      </FormSection>
      {asking?.kind === "pair" && <PairDialog host={host} onDone={(next) => { take(next); setAsking(null); }} />}
      {asking?.kind === "log" && <LastActions device={asking.device} host={host} onClose={() => setAsking(null)} />}
      {asking?.kind === "remove" && (
        <CloudAsk id="remote-remove" title={removeDeviceAsk(asking.device.name)} text={removeDeviceText(host)} action="Remove" danger
          onAction={() => remove(asking.device)} onCancel={() => setAsking(null)} />
      )}
      {asking?.kind === "add-computer" && <AddComputer onClose={() => setAsking(null)} />}
    </>
  );
}

/** A device's writes on this computer in the last 30 days, newest first (B8). */
function LastActions({ device, host, onClose }: { device: RemoteDevice; host: string; onClose: () => void }) {
  const [list, setList] = useState<RemoteAction[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    remoteDeviceLog(device.id).then((l) => { if (live) setList([...(l ?? [])].sort((a, b) => b.at - a.at)); }).catch((e) => { if (live) setErr(String(e)); });
    return () => { live = false; };
  }, [device.id]);
  const now = Date.now();
  return (
    <AskBox id="remote-log" title={lastActionsTitle(device.name)} wide onClose={onClose} actions={
      <button type="button" className="btn ghost" onClick={onClose}>Close</button>
    }>
      <p>{lastActionsText(device.name, host)}</p>
      {err ? <div className="error" role="alert">{err}</div>
        : !list ? <span className="faint">Reading…</span>
        : list.length === 0 ? <span className="faint">Nothing yet.</span>
        : (
          <ul className="remote-log" aria-label={lastActionsTitle(device.name)}>
            {list.map((a, i) => {
              const words = actionWords(a);
              return (
                <li key={`${a.at}-${i}`}>
                  <span className="when">{backupWhen(a.at, now)}</span>
                  <span>{words ?? <span className="id">{a.cmd}</span>}{a.target && <> <span className="id">{a.target}</span></>}</span>
                </li>
              );
            })}
          </ul>
        )}
    </AskBox>
  );
}
