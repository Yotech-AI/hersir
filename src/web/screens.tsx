// The PWA's own screens (GA-321's S1, S3, S4, S5 and S8, and the computer chip of P3; GA-397, GA-400), word for word as
// design/hersir-phone.md has them; HT-146: Switch computer (design/pwa-2/README.md, C10) in place of P3's switcher. One island under a bar on the page with the Hersir mark and Hersir; HT-145 gives them
// hersir.dev's look (web.css, web-tokens.css): the title in Title (Hero on S1), the text in Body text-2, fields 44 high,
// the main action a 52 px pill full width, numbered steps on 24 px discs, icons from Icon.tsx and states as status dots.
//
// HT-147 (design/pwa-2/README.md, *Sign-in and pairing, as one flow*): A1 Sign in, A5 Coming back (the sign-in ran out;
// signing in brings the account's computers back) and A6 Signed out, each with Continue with Google first and Continue with email second, low
// on the screen. Both start signing in on Hersir Cloud's own pages in this tab, as its CORS keeps them off this origin
// (PROTOCOL.md, *The PWA (Hersir web)*); Google's goes straight on to Google (signin.ts, `via=google`).
//
// HT-154 (design/pwa-2/README.md, *Sign-in and pairing* 7; I1, A1): in Safari on an iPhone outside the Home Screen, A1's
// last line, On iPhone, add Hersir to your Home Screen first, with Show me how, opens I1 (Add Hersir to your Home Screen,
// a sheet from the bottom) before anything is stored. Android and a computer's browser have their own Install: no line
// there. HT-178: nothing pairs; signed in, the account's computers are there (Looking, NoComputer).
//
// HT-172: there, adding to the Home Screen is A1's first step, as the Home Screen app keeps its own storage apart from
// Safari's and a sign-in in Safari doesn't carry over: Add Hersir to your Home Screen first, with Show me how (I1), and
// under it Sign in here anyway with the two ways in, as the second choice. A sign-in Hersir Cloud refused
// (`/callback?error=…`) shows one sentence and one button, the way it started (SignInFailed), never A1 again.
import { useEffect, useState, type ReactNode } from "react";
import {
  ArrowLeft, Check, CircleAlert, LoaderCircle, Monitor, MonitorOff, Plus, RefreshCw, Share, Smartphone, SquarePlus, WifiOff, type LucideIcon,
} from "lucide-react";
import markSvg from "../../design/brand/mark-on-dark.svg?raw";
import { initials } from "../lib/remote";
import type { Host } from "../types";
import { BottomSheet } from "../components/phone/PhoneShell";
import { Icon } from "./Icon";
import { NO_COMPUTER, SIGNED_OUT_LINE } from "./pair";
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

/** HT-178: a plain line that isn't a problem, such as what an old pairing link says (`PAIRING_GONE`). */
export function Note({ text }: { text: string | null | undefined }) {
  if (!text) return null;
  return <p className="web-text web-note" role="status">{text}</p>;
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

/** A5's text: the sign-in ran out, and the account's computers it brings back, by name (HT-178: nothing to pair again). */
export function againText(names: string[]): string {
  const ran = "Your sign-in on this phone ran out.";
  if (names.length === 0) return ran;
  if (names.length === 1) return `${ran} Sign in and ${names[0]} is back.`;
  return `${ran} Sign in and ${andList(names)} are back.`;
}

/** A6's text: signing in brings the account's computers back (HT-178), by name when it knew them. */
export function signedOutText(names: string[]): string {
  return names.length ? `Sign in and ${andList(names)} ${names.length === 1 ? "is" : "are"} back.` : "Sign in to use your computers here.";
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

/** The two ways in, Google first (`only`: that one way alone); each sends the tab to Hersir Cloud and spins until it has
 *  gone. `foot`: the line under them. Back from Hersir Cloud with the browser's Back, the page may come back as it was: the
 *  buttons work again. */
function WaysIn({ onSignIn, problem, foot, only }: {
  onSignIn: (via: SignInVia) => Promise<void>; problem?: string | null; foot?: string; only?: SignInVia;
}) {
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
        {only !== "email" && way("google", CONTINUE_GOOGLE, <GoogleMark />)}
        {only !== "google" && way("email", CONTINUE_EMAIL, null)}
      </div>
      {foot && <p className="web-foot">{foot}</p>}
    </>
  );
}

type SignInProps = { problem?: string | null; onSignIn: (via: SignInVia) => Promise<void> };

/** A1's first step in Safari on an iPhone outside the Home Screen (HT-172; HT-154 had it as the last line), its button,
 *  which opens I1, and the line over the two ways in, the second choice there. */
export const HOME_SCREEN_FIRST = "Add Hersir to your Home Screen first. Signing in here doesn't carry over to it.";
export const SHOW_ME_HOW = "Show me how";
export const SIGN_IN_ANYWAY = "Sign in here anyway";

/** A1: what Hersir on this phone is for, and the two ways in. `problem`: why signing in has to happen (again). `install`:
 *  Safari on an iPhone outside the Home Screen (`notify.ts` `inIosTab`), where adding to the Home Screen comes first, with
 *  Show me how (I1), and the two ways in come second, under Sign in here anyway (HT-172). */
export function SignIn({ problem, onSignIn, install = false, note = null }: SignInProps & { install?: boolean; note?: string | null }) {
  const [how, setHow] = useState(false);
  return (
    <OwnScreen label={SIGN_IN_TITLE} hero low>
      <h1 className="t-drawer-title">{SIGN_IN_TITLE}</h1>
      <p className="web-text">{SIGN_IN_TEXT}</p>
      <Note text={note} />
      {install ? (
        <>
          <div className="web-first">
            <p className="web-first-text">{HOME_SCREEN_FIRST}</p>
            <button type="button" className="btn primary web-wide" aria-haspopup="dialog" onClick={() => setHow(true)}>{SHOW_ME_HOW}</button>
          </div>
          <p className="web-anyway">{SIGN_IN_ANYWAY}</p>
          <WaysIn onSignIn={onSignIn} problem={problem} foot={SAME_ACCOUNT} />
        </>
      ) : <WaysIn onSignIn={onSignIn} problem={problem} foot={SAME_ACCOUNT} />}
      {how && <AddToHomeScreen onClose={() => setHow(false)} />}
    </OwnScreen>
  );
}

/** HT-172: Hersir Cloud refused the sign-in (`/callback?error=…`): its one sentence (`problem`), and one button, the way
 *  it started (`via`), which starts the same sign-in again. */
export function SignInFailed({ problem, via, onSignIn }: { problem: string; via: SignInVia; onSignIn: (via: SignInVia) => Promise<void> }) {
  return (
    <OwnScreen label={problem} low>
      <div className="web-outcome" role="alert">
        <Icon icon={CircleAlert} size={22} className="web-outcome-icon" />
        <h1 className="t-drawer-title">{problem}</h1>
      </div>
      <WaysIn onSignIn={onSignIn} only={via} />
    </OwnScreen>
  );
}

/** A5, coming back: the sign-in on this phone ran out; signing in brings the account's computers back. `hosts`: their
 *  names as it knew them; `account`: the email address it signed in with, when known. */
export function SignInAgain({ hosts, account, problem, onSignIn }: SignInProps & { hosts: string[]; account: string | null }) {
  return (
    <OwnScreen label={AGAIN_TITLE} low>
      <h1 className="t-drawer-title">{AGAIN_TITLE}</h1>
      <p className="web-text">{againText(hosts)}</p>
      <WaysIn onSignIn={onSignIn} problem={problem} foot={account ? `You signed in as ${account}.` : SAME_ACCOUNT} />
    </OwnScreen>
  );
}

/** A6, after Sign out: what signing in brings back (`hosts`, the computers' names), and the two ways in. */
export function SignedOut({ hosts, problem, onSignIn }: SignInProps & { hosts: string[] }) {
  return (
    <OwnScreen label={SIGNED_OUT_TITLE} low>
      <h1 className="t-drawer-title">{SIGNED_OUT_TITLE}</h1>
      <p className="web-text">{signedOutText(hosts)}</p>
      <WaysIn onSignIn={onSignIn} problem={problem} foot={SAME_ACCOUNT} />
    </OwnScreen>
  );
}

// ---- HT-178: signed in means connected ----
// Nothing pairs: the account's computers show by themselves once this browser is signed in (main.ts). P1 to P6 and the
// QR link's screen went; what stays is the first look at the account's computers, and the one sentence without them.

const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });

/** A moment as the switcher and the chat's band say it: its time today, else its day ("08:12", "3 Dec"). */
export function sinceText(ms: number, now = Date.now()): string {
  const d = new Date(ms);
  if (d.toDateString() === new Date(now).toDateString()) return clock(ms);
  return d.toLocaleDateString([], { day: "numeric", month: "short" });
}

/** The first look at the account's computers, before anything is kept: a spinner, or why it couldn't, with Try again. */
export const LOOKING = "Looking for your computers…";
export function Looking({ problem, onRetry }: { problem: string | null; onRetry: () => void }) {
  return (
    <OwnScreen label={LOOKING}>
      {problem ? (
        <>
          <Problem text={problem} />
          <button type="button" className="btn web-wide" onClick={onRetry}><Icon icon={RefreshCw} />Try again</button>
        </>
      ) : <div className="web-status" role="status"><Icon icon={LoaderCircle} className="spin" /><span>{LOOKING}</span></div>}
    </OwnScreen>
  );
}

/** No computer on the account yet: the one sentence, and no button. A computer that signs in shows up by itself. `note`:
 *  what an old pairing link says, over it. */
export function NoComputer({ note = null }: { note?: string | null }) {
  return (
    <OwnScreen label="No computer yet">
      <Note text={note} />
      <p className="web-none" role="status"><Icon icon={Monitor} size={22} /><span>{NO_COMPUTER}</span></p>
    </OwnScreen>
  );
}

// ---- I1 Add to Home Screen (HT-154; was S5) ----

export const HOME_SCREEN_TITLE = "Add Hersir to your Home Screen";
export const HOME_SCREEN_TEXT = "On iPhone, notifications only come to Hersir on the Home Screen.";
/** I1's three steps, each with Safari's icon for it. */
export const HOME_SCREEN_STEPS: [LucideIcon, string][] = [
  [Share, "Tap Share in Safari's bar"],
  [SquarePlus, "Tap Add to Home Screen"],
  [Smartphone, "Open Hersir there and sign in"],
];
export const GOT_IT = "Got it";

/** Got it takes the focus when I1 opens. */
const GOT_IT_FIRST = [".web-home-ok"];

/** I1: in Safari on an iPhone, outside the Home Screen, where no web app gets notifications: a sheet from the bottom with
 *  its grabber, the title, why, three steps and Got it. A tap beside it, Escape or a drag down closes it too. From A1's
 *  last line, and from Allow notifications in Settings there. */
export function AddToHomeScreen({ onClose }: { onClose: () => void }) {
  return (
    <BottomSheet title={HOME_SCREEN_TITLE} onClose={onClose} first={GOT_IT_FIRST} describedBy="web-home-why">
      <div className="web-home">
        <p id="web-home-why">{HOME_SCREEN_TEXT}</p>
        <ol className="web-home-steps">
          {HOME_SCREEN_STEPS.map(([shape, text]) => <li key={text}><Icon icon={shape} />{text}</li>)}
        </ol>
        <button type="button" className="btn web-wide web-home-ok" onClick={onClose}>{GOT_IT}</button>
      </div>
    </BottomSheet>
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

// ---- C6 and C7: the chat's band (HT-150) ----

/** C6: the band over the chat while the phone has no network. */
export const OFFLINE_BAND = "No connection. What is here stays, and a new message waits on this phone.";
/** C7: the band over the chat while the computer sleeps: since when it was last seen ("14:05" today, else its day), when
 *  that is known. */
export const asleepBand = (host: string, since: string | null) =>
  `${host} is asleep${since ? ` since ${since}` : ""}. The Chief answers when it wakes.`;
/** C7's link to Switch computer. */
export const SWITCH = "Switch";

/** C6 (design/pwa-2/README.md, *The chat* 5): over the chat while the phone is offline. The chat stays under it, and a
 *  message written meanwhile waits on the phone. */
export function OfflineBand() {
  return (
    <div className="chat-band" role="status">
      <span className="chat-band-mark"><Icon icon={WifiOff} size={18} /></span>
      <p className="chat-band-text">{OFFLINE_BAND}</p>
    </div>
  );
}

/** C7: over the chat while its computer sleeps (`since`: when it was last seen). Switch opens Switch computer (C10). */
export function AsleepBand({ host, since, onSwitch }: { host: string; since: number | null; onSwitch: () => void }) {
  return (
    <div className="chat-band" role="status">
      <span className="chat-band-mark dot"><StatusDot status="off" /></span>
      <p className="chat-band-text">{asleepBand(host, since ? sinceText(since) : null)}{" "}
        <button type="button" className="chat-band-link" aria-haspopup="dialog" onClick={onSwitch}>{SWITCH}</button></p>
    </div>
  );
}

// ---- P3 The computer chip; C10 Switch computer ----

/** A host's line in the switcher. */
export function hostLine(h: Host, selected: boolean): string {
  switch (h.state) {
    case "connected":
    case "this": return selected ? `Connected · you work on ${h.name} now` : "Connected";
    case "connecting": return "Connecting…";
    case "offline": return h.offlineSince ? `Offline since ${sinceText(h.offlineSince)}` : "Offline";
    case "remote_off": return `Remote use is off on ${h.name}`;
    case "old_version": return `Update Hersir on ${h.name}`;
    case "removed": return `This device was removed from ${h.name}`;
    case "signed_out": return SIGNED_OUT_LINE;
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
 *  shows a spinner). On: success; asleep (offline, since it was last seen), remote use off, an old Hersir or signed out
 *  (HT-178): the hollow ring; removed: danger. */
export function computerState(h: Host): { status: Status | null; text: string } {
  switch (h.state) {
    case "connected":
    case "this": return { status: "success", text: "On" };
    case "connecting": return { status: null, text: "Connecting…" };
    case "offline": return { status: "off", text: h.offlineSince ? `Asleep since ${sinceText(h.offlineSince)}` : "Asleep" };
    case "remote_off": return { status: "off", text: `Remote use is off on ${h.name}` };
    case "old_version": return { status: "off", text: `Update Hersir on ${h.name}` };
    case "removed": return { status: "danger", text: `This device was removed from ${h.name}` };
    // HT-178: a clear state in the list, not an error after picking it
    case "signed_out": return { status: "off", text: SIGNED_OUT_LINE };
  }
}

/** The title of Switch computer, and of the list in Devices (design/pwa-2, *Words that change*). */
export const COMPUTERS_TITLE = "Computers";

/** HT-137: the switcher's title and headings with Teams (HT-134's TW01). */
export const SWITCHER_TITLE = "Switch to";
export const YOUR_COMPUTERS = "Your computers";
export const WORKSPACES_HEAD = "Workspaces";
export const MAKE_A_WORKSPACE = "Make a workspace";
/** The switcher's workspaces: each with its role's name and a line, the one open, and what picking and Make do. */
export type SwitcherWorkspaces = {
  list: { id: string; name: string; role: string; line?: string }[]; current: string | null; onPick: (id: string) => void; onMake: () => void;
};

/** Switch computer's focus when it opens: the computer the chat works on, else the first. */
const CURRENT_FIRST = [".computer-row[aria-current='true']", ".computer-row"];

/** C10, Switch computer: a sheet from the bottom with Computers, a row per computer of the account (its name, its state as
 *  a dot and a few words, a check on the one the chat works on; a tap switches the chat to it). HT-178: only a switcher:
 *  every computer of the account is there by itself, so nothing is added here. */
export function SwitchComputer({ hosts, selected, onPick, onClose, workspaces = null }: {
  hosts: Host[]; selected: string | null; onPick: (id: string) => void; onClose: () => void;
  /** HT-137: with Teams, the switcher's workspaces (HT-134's TW01), and Make a workspace. A workspace open, no computer is. */
  workspaces?: SwitcherWorkspaces | null;
}) {
  const inWorkspace = !!workspaces?.current;
  return (
    <BottomSheet title={workspaces ? SWITCHER_TITLE : COMPUTERS_TITLE} onClose={onClose} first={CURRENT_FIRST}>
      {workspaces && <h3 className="switch-head">{YOUR_COMPUTERS}</h3>}
      <ul className="computers" aria-label={workspaces ? YOUR_COMPUTERS : COMPUTERS_TITLE}>
        {hosts.map((h) => {
          const on = h.id === selected && !inWorkspace;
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
      {workspaces && (
        <>
          <h3 className="switch-head">{WORKSPACES_HEAD}</h3>
          <ul className="computers" aria-label={WORKSPACES_HEAD}>
            {workspaces.list.map((w) => {
              const on = w.id === workspaces.current;
              return (
                <li key={w.id}>
                  <button type="button" className={`computer-row${on ? " on" : ""}`} aria-current={on ? "true" : undefined} data-workspace={w.id}
                    onClick={() => { onClose(); workspaces.onPick(w.id); }}>
                    <span className="ws-mark" aria-hidden="true">{initials(w.name).slice(0, 1)}</span>
                    <span className="computer-text">
                      <span className="computer-name">{w.name}</span>
                      {w.line && <span className="computer-state">{w.line}</span>}
                    </span>
                    <span className="role">{w.role}</span>
                    {on && <Icon icon={Check} className="computer-check" />}
                  </button>
                </li>
              );
            })}
          </ul>
          <button type="button" className="computer-add" onClick={() => { onClose(); workspaces.onMake(); }}><Icon icon={Plus} />{MAKE_A_WORKSPACE}</button>
        </>
      )}
    </BottomSheet>
  );
}
