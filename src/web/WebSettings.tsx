// The PWA's Settings (GA-400; GA-321's S6 and S7, design/hersir-phone.md), #/settings: Notifications, with Allow
// notifications (asked from the tap itself), or, once on, Notifications are on for this phone, Send a test notification
// and Turn off notifications; and This phone, with Pair with a computer and Sign out. HT-146: their headings in sentence case.
// HT-147: Sign out asks in a sheet from the bottom (S2), which names the computers this phone forgets; after it, A6.
//
// HT-154 (design/pwa-2/README.md, N1): a switch for each kind of notification, on each computer for this phone
// (`remote_push_kinds`). Once notifications are on, Settings has a row that opens N1, Settings → Notifications
// (#/settings/notifications, with Back): Tell me on this phone when, The Chief asks something, An agent asks to run
// something, A card is ready for review (on), A run failed (off), and a footnote naming the computer the chip shows, whose
// switches they are. A switch changes on that computer at once, for this phone only. Turn off notifications stays the one
// switch that stops them all. In Safari on an iPhone outside the Home Screen, Allow notifications opens I1 (was S5).
import { useEffect, useRef, useState } from "react";
import { BellOff, BellRing, ChevronRight, LoaderCircle, LogOut, Plus } from "lucide-react";
import { BottomSheet } from "../components/phone/PhoneShell";
import { Icon } from "./Icon";
import { BLOCKED, UNSUPPORTED, type PushKinds, type PushState } from "./notify";
import { AddToHomeScreen, PAIR_TITLE, Problem, andList, orList } from "./screens";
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
  /** HT-154 (N1): the switches per kind the computer `hostId` has for this phone; with `set`, it changes those it names
   *  there first. */
  kinds: (hostId: string, set?: Partial<PushKinds>) => Promise<PushKinds>;
  pair: () => void;
  /** Forgets this phone's sign-in and its computers, then shows A6. */
  signOut: () => Promise<void>;
};

export { andList };

/** This phone's line: its name · paired with PC and MacBook · signed in as its account. */
export function phoneLine(phone: string, hosts: string[], account: string | null): string {
  return [phone, hosts.length ? `paired with ${andList(hosts)}` : null, account ? `signed in as ${account}` : null].filter(Boolean).join(" · ");
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const SIGN_OUT_TITLE = "Sign out of this phone?";

/** S2's text: the computers this phone forgets, by name, and what it takes to use them here again. */
export function signOutText(names: string[]): string {
  if (names.length === 0) return "To use Hersir here again, sign in.";
  if (names.length === 1) return `This phone forgets ${names[0]}. To use it here again, sign in and pair it.`;
  return `This phone forgets ${andList(names)}. To use them here again, sign in and pair each one.`;
}

/** Cancel takes the focus when S2 opens: Sign out is one tap further. */
const CANCEL_FIRST = [".web-signout-cancel"];

/** S2, Sign out asks first: a sheet from the bottom with its grabber, the question, what this phone forgets, Sign out (the
 *  one destructive button, danger-fill) and Cancel. A tap beside it, Escape or a drag down cancels. */
function SignOutSheet({ hosts, onCancel, onSignOut }: { hosts: string[]; onCancel: () => void; onSignOut: () => void }) {
  return (
    <BottomSheet title={SIGN_OUT_TITLE} onClose={onCancel} first={CANCEL_FIRST} role="alertdialog" describedBy="web-signout-why">
      <div className="web-signout">
        <p id="web-signout-why">{signOutText(hosts)}</p>
        <button type="button" className="btn danger web-wide" onClick={onSignOut}>Sign out</button>
        <button type="button" className="btn web-wide web-signout-cancel" onClick={onCancel}>Cancel</button>
      </div>
    </BottomSheet>
  );
}

/** HT-154: N1's address, Settings → Notifications. */
export const NOTIFICATIONS_HREF = "#/settings/notifications";
/** Settings' row that opens N1, once notifications are on: what `host` (the chip's computer) sends this phone. */
export const kindsRow = (host: string) => `Choose what ${host} sends this phone`;
export const KINDS_LABEL = "Tell me on this phone when";
/** N1's switches, in their order. */
export const KIND_ROWS: [keyof PushKinds, string][] = [
  ["chief", "The Chief asks something"],
  ["agentAsks", "An agent asks to run something"],
  ["review", "A card is ready for review"],
  ["runFailed", "A run failed"],
];
/** N1's footnote: whose switches these are. */
export const kindsFoot = (host: string) => `${host} sends these. Each computer has its own switches.`;

/** S6 and S7. `hosts`: the paired computers' names; `host`: the one the chip shows (N1's row names it). */
export function WebSettings({ model, hosts, host = null }: { model: SettingsModel; hosts: string[]; host?: string | null }) {
  const [state, setState] = useState<PushState | null>(null);
  const [busy, setBusy] = useState<"allow" | "off" | "test" | "out" | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  /** HT-154: I1, from Allow notifications in Safari on an iPhone outside the Home Screen. */
  const [install, setInstall] = useState(false);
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
            {host && <a className="web-nav-row" href={NOTIFICATIONS_HREF}><span>{kindsRow(host)}</span><Icon icon={ChevronRight} /></a>}
            <button type="button" className="btn web-wide" disabled={!!busy} aria-busy={busy === "test" || undefined} onClick={() => run("test", model.test)}>
              {spin("test", BellRing)}Send a test notification</button>
            <button type="button" className="btn ghost web-wide" disabled={!!busy} aria-busy={busy === "off" || undefined} onClick={() => run("off", model.turnOff)}>
              {spin("off", BellOff)}Turn off notifications</button>
          </>
        ) : state === "blocked" ? <p className="web-text web-blocked">{BLOCKED}</p>
          : state === "unsupported" ? <p className="web-text web-blocked">{UNSUPPORTED}</p>
          : (
            <button type="button" className="btn primary web-wide" disabled={state === null || !!busy} aria-busy={busy === "allow" || undefined}
              onClick={() => (state === "install" ? setInstall(true) : run("allow", model.allow))}>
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
      {asking && <SignOutSheet hosts={hosts} onCancel={() => setAsking(false)} onSignOut={() => { setAsking(false); run("out", model.signOut); }} />}
      {install && <AddToHomeScreen onClose={() => setInstall(false)} />}
    </div>
  );
}

/** HT-154, N1: the switches per kind `host` (the computer the chip shows; `hostId`, its id) has for this phone. They are
 *  read from it when the page opens and again for another computer; a switch changes there at once, and goes back with
 *  the computer's sentence when it can't (offline, or a Hersir from before HT-154). One change at a time. */
export function NotificationKinds({ kinds: ask, host, hostId }: { kinds: SettingsModel["kinds"]; host: string; hostId: string }) {
  const [kinds, setKinds] = useState<PushKinds | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    setKinds(null);
    setErr(null);
    ask(hostId).then((k) => { if (live.current) setKinds(k); }, (e) => { if (live.current) setErr(message(e)); });
    return () => { live.current = false; };
    // read again for another computer; `ask` is the model's and doesn't change what it reads
  }, [hostId]);
  const flip = (name: keyof PushKinds, on: boolean) => {
    if (!kinds || busy) return;
    const before = kinds;
    setKinds({ ...kinds, [name]: on });
    setBusy(true);
    setErr(null);
    ask(hostId, { [name]: on }).then((k) => { if (live.current) setKinds(k); }, (e) => { if (live.current) { setKinds(before); setErr(message(e)); } })
      .finally(() => { if (live.current) setBusy(false); });
  };
  return (
    <div className="web-settings">
      <section className="web-section" aria-labelledby="web-kinds">
        <h2 id="web-kinds" className="web-group">{KINDS_LABEL}</h2>
        {kinds ? (
          <ul className="web-switches" aria-busy={busy || undefined}>
            {KIND_ROWS.map(([name, label]) => (
              <li key={name}>
                <label className="web-switch-row"><span>{label}</span>
                  <input type="checkbox" role="switch" className="web-switch" checked={kinds[name]} onChange={(e) => flip(name, e.target.checked)} /></label>
              </li>
            ))}
          </ul>
        ) : !err && <p className="web-kinds-wait" role="status"><Icon icon={LoaderCircle} className="spin" />Asking {host}…</p>}
        <Problem text={err} />
        <p className="web-kinds-foot">{kindsFoot(host)}</p>
      </section>
    </div>
  );
}

