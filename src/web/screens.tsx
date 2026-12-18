// The PWA's own screens (GA-321's S1, S3, S4, S5 and S8, and the computer chip of P3; GA-397, GA-400), word for word as
// design/hersir-phone.md has them; HT-146: Switch computer (design/pwa-2/README.md, C10) in place of P3's switcher. One island under a bar on the page with the Hersir mark and Hersir; HT-145 gives them
// hersir.dev's look (web.css, web-tokens.css): the title in Title (Hero on S1), the text in Body text-2, fields 44 high,
// the main action a 52 px pill full width, numbered steps on 24 px discs, icons from Icon.tsx and states as status dots.
//
// S1 starts signing in: Hersir Cloud asks for the email address, the password and the authenticator's code (S2) on its
// own pages in this tab, as its CORS keeps them off this origin (PROTOCOL.md, *The PWA (Hersir web)*).
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import {
  ArrowLeft, ArrowRight, BellRing, Check, CircleAlert, Columns3, LoaderCircle, LogIn, Monitor, MonitorOff, Plus, RefreshCw, Share, SquarePlus,
  WifiOff, type LucideIcon,
} from "lucide-react";
import markSvg from "../../design/brand/mark-on-dark.svg?raw";
import { initials } from "../lib/remote";
import type { Host } from "../types";
import { BottomSheet } from "../components/phone/PhoneShell";
import { Icon } from "./Icon";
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

/** One of the PWA's own screens: the bar, then one island. `hero`: a sign-in screen, whose title is Hero (HT-145). */
export function OwnScreen({ onBack, children, label, hero = false }: { onBack?: () => void; children: ReactNode; label: string; hero?: boolean }) {
  return (
    <div className={`web-own${hero ? " web-hero" : ""}`}>
      <WebBar onBack={onBack} />
      <main className="web-island" aria-label={label}><div className="web-page">{children}</div></main>
    </div>
  );
}

export function Problem({ text }: { text: string | null | undefined }) {
  if (!text) return null;
  return <p className="web-error" role="alert"><Icon icon={CircleAlert} size={18} /><span>{text}</span></p>;
}

// ---- S1 Sign in ----

export const SIGN_IN_TITLE = "Sign in to Hersir Cloud";

/** S1: what Hersir on this phone does, and Sign in. `problem`: why signing in has to happen (again). */
export function SignIn({ problem, onSignIn, cloudSite }: { problem?: string | null; onSignIn: () => Promise<void>; cloudSite: string }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const go = () => {
    setBusy(true);
    setErr(null);
    // the tab goes to Hersir Cloud; it stays busy until it has gone
    onSignIn().catch((e) => { setErr(e instanceof Error ? e.message : String(e)); setBusy(false); });
  };
  return (
    <OwnScreen label={SIGN_IN_TITLE} hero>
      <h1 className="t-drawer-title">{SIGN_IN_TITLE}</h1>
      <p className="web-text">See and work on your computers' projects from this phone: their boards, cards and chats. Your computers do the work.</p>
      <Problem text={err ?? problem} />
      <button type="button" className="btn primary web-wide" disabled={busy} aria-busy={busy || undefined} onClick={go}>
        {busy ? <Icon icon={LoaderCircle} className="spin" /> : <Icon icon={LogIn} />}Sign in</button>
      <p className="web-text">No account yet? Create one at <a href={cloudSite} rel="noreferrer">cloud.hersir.dev</a>, with Personal: Cloud Backup and Hersir on your other devices.</p>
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

/** S4: the computer's name in the title, this phone's name, Waiting for PC… with Cancel; then Paired with PC. */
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
          <button ref={opened} type="button" className="btn primary web-wide" onClick={onOpen}><Icon icon={Columns3} />Open {host}'s board</button>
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
