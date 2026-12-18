// The PWA's own screens (GA-321's S1, S3, S4, S5 and S8, and the computer chip of P3; GA-397, GA-400), word for word as
// design/hersir-phone.md has them; HT-146: Switch computer (design/pwa-2/README.md, C10) in place of P3's switcher. One island under a bar on the page with the Hersir mark and Hersir; HT-145 gives them
// hersir.dev's look (web.css, web-tokens.css): the title in Title (Hero on S1), the text in Body text-2, fields 44 high,
// the main action a 52 px pill full width, numbered steps on 24 px discs, icons from Icon.tsx and states as status dots.
//
// HT-147 (design/pwa-2/README.md, *Sign-in and pairing, as one flow*): A1 Sign in, A5 Coming back (the sign-in ran out,
// the computers stay paired) and A6 Signed out, each with Continue with Google first and Continue with email second, low
// on the screen. Both start signing in on Hersir Cloud's own pages in this tab, as its CORS keeps them off this origin
// (PROTOCOL.md, *The PWA (Hersir web)*); Google's goes straight on to Google (signin.ts, `via=google`).
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import {
  ArrowLeft, ArrowRight, BellRing, Check, CircleAlert, LoaderCircle, MessageCircle, Monitor, MonitorOff, Plus, RefreshCw, Share, SquarePlus,
  WifiOff, type LucideIcon,
} from "lucide-react";
import markSvg from "../../design/brand/mark-on-dark.svg?raw";
import { initials } from "../lib/remote";
import type { Host } from "../types";
import { BottomSheet } from "../components/phone/PhoneShell";
import { Icon } from "./Icon";
import type { SignInVia } from "./signin";
import { StatusDot, type Status } from "./StatusDot";

/** The Hersir mark, in the accent's blue (HT-145: the longboat H in yt/blue). */
const MARK = markSvg.replace(/<title>[^<]*<\/title>/, "").replace(/fill="#[0-9a-fA-F]{6}"/g, 'fill="currentColor"')
  .replace('role="img" aria-label="Hersir"', 'aria-hidden="true"');

export function Mark() {
  return <span className="web-mark" dangerouslySetInnerHTML={{ __html: MARK }} />;
}

/** The bar on the background: back (when there is somewhere to go back to), the mark and Hersir, and what goes right. */
export function WebBar({ onBack, right }: { onBack?: () => void; right?: ReactNode }) {
  return (
    <header className="web-bar">
      {onBack && <button type="button" className="web-icon-btn" aria-label="Back" title="Back" onClick={onBack}><Icon icon={ArrowLeft} size={22} /></button>}
      <Mark /><b className="web-name type-logo">Hersir</b>
      {right && <span className="web-bar-right">{right}</span>}
    </header>
  );
}

/** One of the PWA's own screens: the bar, then one island. `hero`: A1, whose title is Hero (HT-145). `low`: what it holds
 *  sits low on the screen, in reach of a thumb (A1, A5, A6). */
export function OwnScreen({ onBack, children, label, hero = false, low = false }: {
  onBack?: () => void; children: ReactNode; label: string; hero?: boolean; low?: boolean;
}) {
  return (
    <div className={`web-own${hero ? " web-hero" : ""}${low ? " web-low" : ""}`}>
      <WebBar onBack={onBack} />
      <main className="web-island" aria-label={label}><div className="web-page">{children}</div></main>
    </div>
  );
}

export function Problem({ text }: { text: string | null | undefined }) {
  if (!text) return null;
  return <p className="web-error" role="alert"><Icon icon={CircleAlert} size={18} /><span>{text}</span></p>;
}

// ---- A1 Sign in, A5 Coming back, A6 Signed out ----

/** "PC", "PC and MacBook", "PC, MacBook and Mini". */
export function andList(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export const SIGN_IN_TITLE = "Hersir on your phone";
export const SIGN_IN_TEXT = "Chat with the Chief on your computer and answer what waits for you, from anywhere.";
export const CONTINUE_GOOGLE = "Continue with Google";
export const CONTINUE_EMAIL = "Continue with email";
/** Under the two ways in, when the phone doesn't know the account yet. */
export const SAME_ACCOUNT = "Use the account your computer signs in with.";
export const AGAIN_TITLE = "Sign in again";
export const SIGNED_OUT_TITLE = "You signed out";
/** A5's and Settings' line under a computer that stays paired. */
export const STAYS_PAIRED = "Paired with this phone";

/** A5's text: the sign-in ran out, and the computers that stay paired, by name. */
export function againText(names: string[]): string {
  const ran = "Your sign-in on this phone ran out.";
  if (names.length === 0) return ran;
  if (names.length === 1) return `${ran} ${names[0]} stays paired: sign in and it's back.`;
  return `${ran} ${andList(names)} stay paired: sign in and they're back.`;
}

/** A6's text: the computers Sign out forgot, by name. */
export function signedOutText(names: string[]): string {
  const then = "Sign in, then pair a computer to use it here again.";
  return names.length ? `This phone forgot ${andList(names)}. ${then}` : then;
}

/** Google's own G, in its four colours, on Continue with Google (Google's sign-in button rules); the one mark here with
 *  colours of its own. */
function GoogleMark() {
  return (
    <svg className="web-google" width="20" height="20" viewBox="0 0 48 48" aria-hidden="true" focusable="false">
      <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z" />
      <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z" />
      <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z" />
      <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z" />
    </svg>
  );
}

/** The two ways in, Google first; each sends the tab to Hersir Cloud and spins until it has gone. `foot`: the line under
 *  them. Back from Hersir Cloud with the browser's Back, the page may come back as it was: the buttons work again. */
function WaysIn({ onSignIn, problem, foot }: { onSignIn: (via: SignInVia) => Promise<void>; problem?: string | null; foot: string }) {
  const [busy, setBusy] = useState<SignInVia | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    const back = (e: PageTransitionEvent) => { if (e.persisted) setBusy(null); };
    window.addEventListener("pageshow", back);
    return () => window.removeEventListener("pageshow", back);
  }, []);
  const go = (via: SignInVia) => {
    if (busy) return;
    setBusy(via);
    setErr(null);
    onSignIn(via).catch((e) => { setErr(e instanceof Error ? e.message : String(e)); setBusy(null); });
  };
  const way = (via: SignInVia, label: string, mark: ReactNode) => (
    <button type="button" className="btn web-wide" disabled={!!busy} aria-busy={busy === via || undefined} onClick={() => go(via)}>
      {busy === via ? <Icon icon={LoaderCircle} className="spin" /> : mark}{label}</button>
  );
  return (
    <>
      <Problem text={err ?? problem} />
      <div className="web-ways">
        {way("google", CONTINUE_GOOGLE, <GoogleMark />)}
        {way("email", CONTINUE_EMAIL, null)}
      </div>
      <p className="web-foot">{foot}</p>
    </>
  );
}

type SignInProps = { problem?: string | null; onSignIn: (via: SignInVia) => Promise<void> };

/** A1: what Hersir on this phone is for, and the two ways in. `problem`: why signing in has to happen (again). */
export function SignIn({ problem, onSignIn }: SignInProps) {
  return (
    <OwnScreen label={SIGN_IN_TITLE} hero low>
      <h1 className="t-drawer-title">{SIGN_IN_TITLE}</h1>
      <p className="web-text">{SIGN_IN_TEXT}</p>
      <WaysIn onSignIn={onSignIn} problem={problem} foot={SAME_ACCOUNT} />
    </OwnScreen>
  );
}

/** A5, coming back: the sign-in on this phone ran out, and its computers stay paired; signing in brings them back.
 *  `hosts`: their names; `account`: the email address it signed in with, when known. */
export function SignInAgain({ hosts, account, problem, onSignIn }: SignInProps & { hosts: string[]; account: string | null }) {
  return (
    <OwnScreen label={AGAIN_TITLE} low>
      <h1 className="t-drawer-title">{AGAIN_TITLE}</h1>
      <p className="web-text">{againText(hosts)}</p>
      {hosts.length > 0 && (
        <ul className="web-kept" aria-label={COMPUTERS_TITLE}>
          {hosts.map((name, i) => (
            <li key={`${i}:${name}`}>
              <Icon icon={Monitor} />
              <span className="web-kept-text"><span className="web-kept-name">{name}</span><span className="web-kept-line">{STAYS_PAIRED}</span></span>
            </li>
          ))}
        </ul>
      )}
      <WaysIn onSignIn={onSignIn} problem={problem} foot={account ? `You signed in as ${account}.` : SAME_ACCOUNT} />
    </OwnScreen>
  );
}

/** A6, after Sign out: this phone forgot its computers (`hosts`, their names), and the two ways in. */
export function SignedOut({ hosts, problem, onSignIn }: SignInProps & { hosts: string[] }) {
  return (
    <OwnScreen label={SIGNED_OUT_TITLE} low>
      <h1 className="t-drawer-title">{SIGNED_OUT_TITLE}</h1>
      <p className="web-text">{signedOutText(hosts)}</p>
      <WaysIn onSignIn={onSignIn} problem={problem} foot={SAME_ACCOUNT} />
    </OwnScreen>
  );
}

// ---- S3 Pair with a computer ----

export const PAIR_TITLE = "Pair with a computer";
export const CODE_PLACEHOLDER = "HP-____-____-____-____-____-__";

const Step = ({ n, children }: { n: number; children: ReactNode }) => (
  <li><span className="web-step" aria-hidden="true">{n}</span><span>{children}</span></li>
);
const Arrow = () => <Icon icon={ArrowRight} size={16} className="web-arrow" label="then" />;

/** S3: how to pair, and the code to type. `note`: why it shows (this device was removed from a computer). */
export function PairStart({ onPair, onBack, note }: { onPair: (code: string) => Promise<void>; onBack?: () => void; note?: string | null }) {
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!code.trim() || busy) return;
    setBusy(true);
    setErr(null);
    onPair(code).catch((x) => setErr(x instanceof Error ? x.message : String(x))).finally(() => setBusy(false));
  };
  return (
    <OwnScreen label={PAIR_TITLE} onBack={onBack}>
      <h1 className="t-drawer-title">{PAIR_TITLE}</h1>
      <Problem text={note} />
      <p className="web-text">Hersir on your phone works with the computers that hold your projects. Pair each one once; nothing is copied to this phone.</p>
      <ol className="web-steps">
        <Step n={1}>On the computer, open Hersir: Settings <Arrow /> Hersir Cloud <Arrow /> Use from other devices <Arrow /> Add a device.</Step>
        <Step n={2}>Scan the code it shows with your phone's camera. The link opens Hersir here.</Step>
        <Step n={3}>Or type the code it shows:</Step>
      </ol>
      <form className="web-form" onSubmit={submit} noValidate>
        <label className="web-label" htmlFor="web-code">Code</label>
        <input id="web-code" className="input mono web-field" value={code} placeholder={CODE_PLACEHOLDER} autoComplete="off" autoCapitalize="characters"
          autoCorrect="off" spellCheck={false} inputMode="text" aria-invalid={err ? true : undefined} aria-describedby="web-code-hint"
          onChange={(e) => { setCode(e.target.value); setErr(null); }} />
        <p className="web-hint" id="web-code-hint">It works for 5 minutes after the computer shows it.</p>
        <Problem text={err} />
        <button type="submit" className="btn primary web-wide" disabled={busy || !code.trim()} aria-busy={busy || undefined}>
          {busy && <Icon icon={LoaderCircle} className="spin" />}Pair</button>
      </form>
    </OwnScreen>
  );
}

// ---- S4 Pairing: waiting, then paired ----

export type PairingView =
  | { kind: "waiting"; until: number }
  | { kind: "paired" }
  | { kind: "refused"; message: string };

const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });

/** S4: the computer's name in the title, this phone's name, Waiting for PC… with Cancel; then Paired with PC, and Open the
 *  chat (HT-147: the PWA has no board to open yet; card 4 changes the pairing's words). */
export function PairWait({ host, phone, onPhone, view, onCancel, onOpen }: {
  host: string; phone: string; onPhone: (name: string) => void; view: PairingView; onCancel: () => void; onOpen: () => void;
}) {
  const [name, setName] = useState(phone);
  const opened = useRef<HTMLButtonElement>(null);
  useEffect(() => { if (view.kind === "paired") opened.current?.focus(); }, [view.kind]);
  const done = () => { const n = name.trim(); if (n && n !== phone) onPhone(n); else setName(phone); };
  return (
    <OwnScreen label={`Pair with ${host}`}>
      <h1 className="t-drawer-title">Pair with {host}</h1>
      <p className="web-text">Accept this phone on {host}: it asks 'Add {phone} to {host}?' and what it may do.</p>
      <label className="web-label" htmlFor="web-phone">This phone's name</label>
      <input id="web-phone" className="input web-field" value={name} maxLength={255} autoComplete="off" disabled={view.kind === "paired"}
        aria-describedby="web-phone-hint" onChange={(e) => setName(e.target.value)} onBlur={done}
        onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />
      <p className="web-hint" id="web-phone-hint">{host} and your account page show this name.</p>
      {view.kind === "refused" && <Problem text={view.message} />}
      {view.kind === "waiting" && (
        <div className="web-status" role="status"><Icon icon={LoaderCircle} className="spin" /><span>Waiting for {host}… The code works until {clock(view.until)}.</span></div>
      )}
      {view.kind !== "paired" && <button type="button" className="btn web-wide" onClick={onCancel}>Cancel</button>}
      {view.kind === "paired" && (
        <div className="web-paired" role="status">
          <p><StatusDot status="success" /><b>Paired with {host}</b></p>
          <button ref={opened} type="button" className="btn primary web-wide" onClick={onOpen}><Icon icon={MessageCircle} />Open the chat</button>
        </div>
      )}
    </OwnScreen>
  );
}

// ---- S5 Add to Home Screen ----

export const HOME_SCREEN_TITLE = "Add Hersir to your Home Screen";

const IconStep = ({ icon: Shape, children }: { icon: LucideIcon; children: ReactNode }) => (
  <li><span className="web-step" aria-hidden="true"><Icon icon={Shape} size={16} /></span><span>{children}</span></li>
);

/** S5: in Safari on an iPhone, outside the Home Screen, where no web app gets notifications; three taps, and Not now. */
export function AddToHomeScreen({ onNotNow }: { onNotNow: () => void }) {
  return (
    <OwnScreen label={HOME_SCREEN_TITLE}>
      <h1 className="t-drawer-title">{HOME_SCREEN_TITLE}</h1>
      <p className="web-text">On iPhone, Hersir can notify you only when it opens from your Home Screen. It takes three taps.</p>
      <ol className="web-steps web-icon-steps">
        <IconStep icon={Share}>Tap Share in Safari's toolbar.</IconStep>
        <IconStep icon={SquarePlus}>Choose Add to Home Screen, then Add.</IconStep>
        <IconStep icon={BellRing}>Open Hersir from your Home Screen, then allow notifications in its Settings.</IconStep>
      </ol>
      <button type="button" className="btn ghost web-wide web-later" onClick={onNotNow}>Not now</button>
    </OwnScreen>
  );
}

// ---- S8 No connection ----

/** "PC", "PC or MacBook", "PC, MacBook or Mini". */
export function orList(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "your computers";
  return `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}`;
}

/** S8: the phone has no network. */
export function NoConnection({ hosts, onRetry }: { hosts: string[]; onRetry: () => void }) {
  return (
    <div className="content web-center" role="status">
      <Icon icon={WifiOff} className="web-big-icon" />
      <h2 className="web-center-title">No connection</h2>
      <p className="web-text">This phone is offline, so Hersir can't reach {orList(hosts)}. It tries again as soon as the phone is back online.</p>
      <button type="button" className="btn web-wide" onClick={onRetry}><Icon icon={RefreshCw} />Try again</button>
    </div>
  );
}

// ---- P3 The computer chip; C10 Switch computer ----

const clockOf = (ms: number) => clock(ms);

/** A host's line in the switcher. */
export function hostLine(h: Host, selected: boolean): string {
  switch (h.state) {
    case "connected":
    case "this": return selected ? `Connected · you work on ${h.name} now` : "Connected";
    case "connecting": return "Connecting…";
    case "offline": return h.offlineSince ? `Offline since ${clockOf(h.offlineSince)}` : "Offline";
    case "remote_off": return `Remote use is off on ${h.name}`;
    case "old_version": return `Update Hersir on ${h.name}`;
    case "removed": return `This device was removed from ${h.name}`;
  }
}

const up = (h: Host) => h.state === "connected" || h.state === "this";

/** The host's initials in a mark: a dot while connected, dashed with monitor-off while it is off. */
export function HostMark({ host, size = "chip" }: { host: Host; size?: "chip" | "row" }) {
  const off = !up(host) && host.state !== "connecting";
  return (
    <span className={`web-host-mark ${size}${off ? " off" : ""}`} data-state={host.state} aria-hidden="true">
      {off && size === "chip" ? <Icon icon={MonitorOff} size={16} /> : <span>{initials(host.name)}</span>}
      {up(host) && <StatusDot status="success" className="web-dot" />}
      {host.state === "connecting" && size === "row" && <Icon icon={LoaderCircle} size={16} className="spin web-mark-spin" />}
    </span>
  );
}

/** The computer chip, at 600 px and wider: which computer the chat works on; it opens Switch computer (C10). */
export function HostChip({ host, onOpen }: { host: Host; onOpen: () => void }) {
  return (
    <button type="button" className="web-chip" onClick={onOpen} aria-haspopup="dialog" title={`${host.name}: ${hostLine(host, true)}`}
      aria-label={`${host.name}: ${hostLine(host, true)}. Switch computer`}>
      <HostMark host={host} /><span className="web-chip-name">{host.name}</span>
    </button>
  );
}

/** C10's line under a computer's name in Switch computer: its state, after its dot (`status`; none while it connects, which
 *  shows a spinner). On: success; asleep (offline), remote use off or an old Hersir: the hollow ring; removed: danger. */
export function computerState(h: Host): { status: Status | null; text: string } {
  switch (h.state) {
    case "connected":
    case "this": return { status: "success", text: "On" };
    case "connecting": return { status: null, text: "Connecting…" };
    case "offline": return { status: "off", text: h.offlineSince ? `Asleep since ${clockOf(h.offlineSince)}` : "Asleep" };
    case "remote_off": return { status: "off", text: `Remote use is off on ${h.name}` };
    case "old_version": return { status: "off", text: `Update Hersir on ${h.name}` };
    case "removed": return { status: "danger", text: `This device was removed from ${h.name}` };
  }
}

/** The title of Switch computer, and of the list in Devices (design/pwa-2, *Words that change*). */
export const COMPUTERS_TITLE = "Computers";
/** Switch computer's last row: pair one more computer with this phone (S3). */
export const ADD_COMPUTER = "Add a computer";

/** Switch computer's focus when it opens: the computer the chat works on, else the first. */
const CURRENT_FIRST = [".computer-row[aria-current='true']", ".computer-row"];

/** C10, Switch computer: a sheet from the bottom with Computers, a row per computer of the account that this phone paired
 *  with (its name, its state as a dot and a few words, a check on the one the chat works on; a tap switches the chat to
 *  it), and Add a computer. */
export function SwitchComputer({ hosts, selected, onPick, onPair, onClose }: {
  hosts: Host[]; selected: string | null; onPick: (id: string) => void; onPair: () => void; onClose: () => void;
}) {
  return (
    <BottomSheet title={COMPUTERS_TITLE} onClose={onClose} first={CURRENT_FIRST}>
      <ul className="computers" aria-label={COMPUTERS_TITLE}>
        {hosts.map((h) => {
          const on = h.id === selected;
          const st = computerState(h);
          return (
            <li key={h.id}>
              <button type="button" className={`computer-row${on ? " on" : ""}`} data-state={h.state} aria-current={on ? "true" : undefined}
                onClick={() => { onPick(h.id); onClose(); }}>
                <Icon icon={Monitor} />
                <span className="computer-text">
                  <span className="computer-name">{h.name}</span>
                  <span className="computer-state">
                    {st.status ? <StatusDot status={st.status} /> : <Icon icon={LoaderCircle} size={16} className="spin" />}{st.text}</span>
                </span>
                {on && <Icon icon={Check} className="computer-check" />}
              </button>
            </li>
          );
        })}
      </ul>
      <button type="button" className="computer-add" onClick={() => { onClose(); onPair(); }}><Icon icon={Plus} />{ADD_COMPUTER}</button>
    </BottomSheet>
  );
}
