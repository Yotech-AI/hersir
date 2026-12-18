// The PWA's Settings (GA-400; GA-321's S6 and S7, design/hersir-phone.md), #/settings: Notifications, with Allow
// notifications (asked from the tap itself), or, once on, Notifications are on for this phone, Send a test notification
// and Turn off notifications; and This phone, with Pair with a computer and Sign out. HT-146: their headings in sentence case.
//
// GA-321 also draws a switch for each kind of notification. A computer has one switch per phone for now
// (`remote_push_set`, GA-399) and sends only the Chief's (asks, answered, waits for your OK), so they aren't drawn.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { BellOff, BellRing, LoaderCircle, LogOut, Plus } from "lucide-react";
import { Icon } from "./Icon";
import { BLOCKED, UNSUPPORTED, type PushState } from "./notify";
import { PAIR_TITLE, Problem, orList } from "./screens";
import { StatusDot } from "./StatusDot";

/** What Settings works with (main.ts). */
export type SettingsModel = {
  /** This phone's name, as its computers show it. */
  phone: string;
  /** The account's email address, when known. */
  account: string | null;
  pushState: () => Promise<PushState>;
  /** Allow notifications: called from the tap itself. */
  allow: () => Promise<PushState>;
  turnOff: () => Promise<PushState>;
  test: () => Promise<void>;
  /** S5, for Safari on an iPhone outside the Home Screen. */
  install: () => void;
  pair: () => void;
  signOut: () => Promise<void>;
};

/** "PC", "PC and MacBook", "PC, MacBook and Mini". */
export function andList(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** This phone's line: its name · paired with PC and MacBook · signed in as its account. */
export function phoneLine(phone: string, hosts: string[], account: string | null): string {
  return [phone, hosts.length ? `paired with ${andList(hosts)}` : null, account ? `signed in as ${account}` : null].filter(Boolean).join(" · ");
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Sign out asks first. */
function SignOutAsk({ onCancel, onSignOut }: { onCancel: () => void; onSignOut: () => void }) {
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => { cancel.current?.focus(); }, []);
  const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); onCancel(); } };
  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onCancel(); }}>
      <div className="ask" role="alertdialog" aria-modal="true" aria-labelledby="web-signout-q" aria-describedby="web-signout-why" onKeyDown={key}>
        <h2 id="web-signout-q">Sign out of Hersir Cloud on this phone?</h2>
        <p id="web-signout-why">You pair it again with each computer after you sign in.</p>
        <div className="ask-actions">
          <button ref={cancel} type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
          <button type="button" className="btn danger" onClick={onSignOut}>Sign out</button>
        </div>
      </div>
    </div>
  );
}

/** S6 and S7. `hosts`: the paired computers' names. */
export function WebSettings({ model, hosts }: { model: SettingsModel; hosts: string[] }) {
  const [state, setState] = useState<PushState | null>(null);
  const [busy, setBusy] = useState<"allow" | "off" | "test" | "out" | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const live = useRef(true);
  const read = () => model.pushState().then((s) => { if (live.current) setState(s); }, () => {});
  useEffect(() => {
    live.current = true;
    void read();
    // permission changed in the browser's settings, or the app came back from them
    const back = () => { if (document.visibilityState === "visible") void read(); };
    document.addEventListener("visibilitychange", back);
    return () => { live.current = false; document.removeEventListener("visibilitychange", back); };
    // once: the model's functions don't change what they read
  }, []);
  // the work starts in the tap itself (the browser asks only from one); its error shows under the buttons, and the state
  // is read again after it, as part of it may have gone through
  const run = (what: NonNullable<typeof busy>, f: () => Promise<PushState | void>) => {
    if (busy) return;
    setBusy(what);
    setErr(null);
    f().then((s) => { if (s && live.current) setState(s); }, (e) => { if (live.current) setErr(message(e)); void read(); })
      .finally(() => { if (live.current) setBusy(null); });
  };
  const spin = (what: typeof busy, shape: typeof BellRing) => (busy === what ? <Icon icon={LoaderCircle} className="spin" /> : <Icon icon={shape} />);
  return (
    <div className="web-settings">
      <section className="web-section" aria-labelledby="web-notifications">
        <h2 id="web-notifications" className="web-group">Notifications</h2>
        <p className="web-text">Hersir tells you when something needs you on {orList(hosts)}, also while this app is closed. Each computer sends its own, sealed so only this phone can read them.</p>
        {state === "on" ? (
          <>
            <p className="web-on" role="status"><StatusDot status="success" />Notifications are on for this phone.</p>
            <button type="button" className="btn web-wide" disabled={!!busy} aria-busy={busy === "test" || undefined} onClick={() => run("test", model.test)}>
              {spin("test", BellRing)}Send a test notification</button>
            <button type="button" className="btn ghost web-wide" disabled={!!busy} aria-busy={busy === "off" || undefined} onClick={() => run("off", model.turnOff)}>
              {spin("off", BellOff)}Turn off notifications</button>
          </>
        ) : state === "blocked" ? <p className="web-text web-blocked">{BLOCKED}</p>
          : state === "unsupported" ? <p className="web-text web-blocked">{UNSUPPORTED}</p>
          : (
            <button type="button" className="btn primary web-wide" disabled={state === null || !!busy} aria-busy={busy === "allow" || undefined}
              onClick={() => (state === "install" ? model.install() : run("allow", model.allow))}>
              {spin("allow", BellRing)}Allow notifications</button>
          )}
        <Problem text={err} />
      </section>
      <section className="web-section" aria-labelledby="web-this-phone">
        <h2 id="web-this-phone" className="web-group">This phone</h2>
        <p className="web-text">{phoneLine(model.phone, hosts, model.account)}</p>
        <div className="web-two">
          <button type="button" className="btn web-wide" onClick={model.pair}><Icon icon={Plus} />{PAIR_TITLE}</button>
          <button type="button" className="btn web-wide" disabled={busy === "out"} aria-busy={busy === "out" || undefined} onClick={() => setAsking(true)}>
            {spin("out", LogOut)}Sign out</button>
        </div>
      </section>
      {asking && <SignOutAsk onCancel={() => setAsking(false)} onSignOut={() => { setAsking(false); run("out", model.signOut); }} />}
    </div>
  );
}
