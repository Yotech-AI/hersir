// Another computer's workspace when it can't be used (GA-328; GA-317's sheet C, C2 to C4 and C7; research 3.11 and 3.12):
// - HostOffline: the page island's page for a host that is offline, connecting, has remote use off, runs an older Hersir,
//   removed this device, or whose Hersir Cloud plan ended. It shows the host's projects from its directory (the clicked
//   one marked), never its data, with Check again and Tell me when it is back.
// - HostBand: the band over a page left open when its host went offline; the page under it is grayed and takes no clicks.
// - HostSign: the line at the top of the sidebar that says which computer the window works on.
// - HostOnly and ChangeOnHost: the notes of the host-only places (the Editor and Terminal pages; Settings and the agent form).
import { useEffect, useRef, useState } from "react";
import { CircleArrowUp, ExternalLink, Link2Off, LoaderCircle, Lock, Monitor, MonitorOff, MonitorSmartphone, RefreshCw, Unplug, type LucideIcon } from "lucide-react";
import { cloudOpenAccount, hostCheckAgain, hostNotifyWhenBack, remoteStatus } from "../api";
import type { Host, HostState, RemoteStatus } from "../types";
import { putHost } from "../lib/hosts";
import { ADD_COMPUTER, bandText, changeOn, hostSign, isReachable, pageOf, PLAN_ENDED_TITLE } from "../lib/remote";

const ICON: Record<HostState, LucideIcon> = {
  this: Monitor, connected: MonitorSmartphone, connecting: LoaderCircle, offline: MonitorOff, remote_off: Unplug, old_version: CircleArrowUp, removed: Link2Off,
};

/** `bar`: its own top bar with the host's name; the web app's phone layout (GA-397) draws the phone's top bar instead. */
export function HostOffline({ host, marked, onAddComputer, bar = true }: { host: Host; marked?: string; onAddComputer?: () => void; bar?: boolean }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [tell, setTell] = useState(false);
  const [problem, setProblem] = useState<RemoteStatus["problem"]>(null);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  // this computer's own Hersir Cloud: a plan that ended stops every host's workspace
  useEffect(() => {
    let live = true;
    try { remoteStatus().then((s) => { if (live) setProblem(s?.problem ?? null); }).catch(() => {}); } catch { /* none */ }
    return () => { live = false; };
  }, [host.id]);
  const now = Date.now();
  const plan = problem?.kind === "plan";
  const { title, text } = plan ? { title: PLAN_ENDED_TITLE, text: problem.message } : pageOf(host, now);
  const Icon = plan ? MonitorOff : ICON[host.state];
  const check = () => {
    setBusy(true);
    setErr(null);
    hostCheckAgain(host.id).then((h) => { if (alive.current) putHost(h); })
      .catch((e) => { if (alive.current) setErr(String(e)); })
      .finally(() => { if (alive.current) setBusy(false); });
  };
  const notify = (on: boolean) => {
    setTell(on);
    setErr(null);
    hostNotifyWhenBack(host.id, on).catch((e) => { if (alive.current) { setTell(!on); setErr(String(e)); } });
  };
  const renew = () => { setErr(null); cloudOpenAccount().catch((e) => { if (alive.current) setErr(String(e)); }); };
  return (
    <>
      {bar && <div className="topbar"><div className="crumbs"><b>{host.name}</b></div></div>}
      <div className="content"><section className="host-off" aria-labelledby="host-off-title" data-state={plan ? "plan" : host.state}>
        <div className="host-off-head">
          <Icon className={`icon${host.state === "connecting" && !plan ? " spin" : ""}${host.state === "old_version" && !plan ? " needs" : ""}`} />
          <h2 id="host-off-title">{title}</h2>
        </div>
        <p className="host-off-text">{text}</p>
        {host.projects.length > 0 && (
          <ul className="host-projects" aria-label={`${host.name}'s projects`}>
            {host.projects.map((p) => (
              <li key={p.id} className={p.id === marked ? "on" : undefined} title={p.name} aria-current={p.id === marked ? "true" : undefined}>
                <MonitorOff className="icon" /><span className="id">{p.key}</span></li>
            ))}
          </ul>
        )}
        <div className="host-off-actions">
          {plan ? <button type="button" className="btn" onClick={renew}><ExternalLink className="icon" />Renew on the account page</button>
            : host.state === "removed" ? <button type="button" className="btn" onClick={onAddComputer}>{ADD_COMPUTER}</button>
            : host.state === "connecting" ? null
            : (
              <>
                <button type="button" className="btn" disabled={busy} onClick={check}>
                  {busy ? <LoaderCircle className="icon spin" /> : <RefreshCw className="icon" />}Check again</button>
                {host.state === "offline" && (
                  <label className="check"><input type="checkbox" checked={tell} onChange={(e) => notify(e.target.checked)} />Tell me when {host.name} is back</label>
                )}
              </>
            )}
        </div>
        {err && <div className="error" role="alert">{err}</div>}
      </section></div>
    </>
  );
}

/** The band of a host that went offline while its page was open (3.11, C4), over the page island's top. */
export function HostBand({ host, at }: { host: Host; at: number }) {
  return <div className="host-band" role="status"><MonitorOff className="icon" /><span>{bandText(host.name, at)}</span></div>;
}

/** Which computer the window works on, at the sidebar's top: "On PC · connected" (GA-328: always in sight on another
 *  computer's workspace). */
export function HostSign({ host, compact = false }: { host: Host; compact?: boolean }) {
  const now = Date.now();
  const words = hostSign(host, now);
  const Icon = isReachable(host.state) ? MonitorSmartphone : ICON[host.state];
  return (
    <div className={`host-sign${compact ? " compact" : ""}`} data-state={host.state} role="status" title={words} aria-label={words}>
      <Icon className={`icon${host.state === "connecting" ? " spin" : ""}`} />
      {compact ? <span>{host.name}</span> : <span><b>On {host.name}</b><span className="muted">{words.slice(`On ${host.name}`.length)}</span></span>}
    </div>
  );
}

/** A host-only page (the Editor, the Terminal) on another computer's workspace: the line, centred in the page island. */
export function HostOnly({ title, text }: { title: string; text: string }) {
  return (
    <>
      <div className="topbar"><div className="crumbs"><b>{title}</b></div></div>
      <div className="content host-only"><Monitor className="icon" /><p>{text}</p></div>
    </>
  );
}

/** At the top of a read-only Settings tab or agent form on another computer's workspace. */
export function ChangeOnHost({ host }: { host: string }) {
  return <div className="host-lock" role="note"><Lock className="icon" /><span>{changeOn(host)}</span></div>;
}
