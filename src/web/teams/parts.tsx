// HT-137: the few parts the account and workspace pages share, in HT-134's look (its TEAMS_CSS, src/web/teams/teams.css):
// a dialog (the app's ask), the authenticator's six digits, a status with its dot, a role chip, initials, and a menu.
import { useEffect, useId, useRef, type KeyboardEvent, type ReactNode } from "react";
import { CODE_LABEL } from "./words";

const FOCUSABLE = "button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex='-1'])";

/** A dialog over the page (the app's `.ask`): Escape or a click beside it cancels; the focus stays inside; `first` takes
 *  it when it opens (else the first field, else Cancel). */
export function Ask({ title, onCancel, children, wide = false, first, danger = false }: {
  title: string; onCancel: () => void; children: ReactNode; wide?: boolean; first?: string; danger?: boolean;
}) {
  const box = useRef<HTMLDivElement>(null);
  const id = useId();
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const pick = (first && el.querySelector<HTMLElement>(first)) || el.querySelector<HTMLElement>("input:not([disabled]), select")
      || el.querySelector<HTMLElement>(".ask-actions .btn");
    pick?.focus();
    // once, as it opens
  }, []);
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.stopPropagation(); onCancel(); return; }
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>(FOCUSABLE)];
    if (all.length === 0) return;
    const [a, z] = [all[0], all[all.length - 1]];
    if (e.shiftKey && document.activeElement === a) { e.preventDefault(); z.focus(); }
    else if (!e.shiftKey && document.activeElement === z) { e.preventDefault(); a.focus(); }
  };
  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onCancel(); }}>
      <div ref={box} className={`ask tm-ask${wide ? " wide" : ""}`} role={danger ? "alertdialog" : "dialog"} aria-modal="true" aria-labelledby={id} onKeyDown={onKey}>
        <h2 id={id}>{title}</h2>
        {children}
      </div>
    </div>
  );
}

/** The authenticator's code: one field for its 6 digits, drawn as six boxes (TW13). `bad`: the server's sentence for a
 *  wrong one, shown under it instead of `hint`. */
export function CodeField({ value, onChange, hint, bad, onDone }: {
  value: string; onChange: (v: string) => void; hint?: string; bad?: string | null; onDone?: () => void;
}) {
  const id = useId();
  const digits = value.padEnd(6, " ").slice(0, 6).split("");
  return (
    <div className="fld">
      <label htmlFor={id}>{CODE_LABEL}</label>
      <div className={`code6${bad ? " bad" : ""}`}>
        <input id={id} className="code6-input" inputMode="numeric" autoComplete="one-time-code" maxLength={6} value={value}
          aria-invalid={bad ? true : undefined} aria-describedby={`${id}-n`}
          onChange={(e) => onChange(e.target.value.replace(/\D/g, "").slice(0, 6))}
          onKeyDown={(e) => { if (e.key === "Enter" && value.length === 6) { e.preventDefault(); onDone?.(); } }} />
        {digits.map((c, i) => <span key={i} aria-hidden="true" className={i === value.length ? "on" : undefined}>{c.trim()}</span>)}
      </div>
      {bad ? <span id={`${id}-n`} className="error" role="alert">{bad}</span> : hint ? <span id={`${id}-n`} className="hint">{hint}</span> : null}
    </div>
  );
}

export type DotKind = "ok" | "fail" | "off" | "live";

/** A status shown by colour, with its dot (HT-134: Active green, Payment failed red, Ended and an invite that waits hollow). */
export function Dotw({ kind, children }: { kind: DotKind; children: ReactNode }) {
  return <span className={`dotw ${kind}`}><span className={`d ${kind}`} aria-hidden="true" />{children}</span>;
}

/** Initials for a name or an email: "Sam Jansen" SJ, "cas@kade.example" CA. */
export function initials(who: string): string {
  const base = who.includes("@") ? who.split("@")[0].replace(/[._-]+/g, " ") : who;
  const words = base.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return "?";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return (words[0][0] + words[words.length - 1][0]).toUpperCase();
}

export function Avatar({ who, size = "lg" }: { who: string; size?: "sm" | "lg" }) {
  return <span className={`avatar ${size}`} aria-hidden="true">{initials(who)}</span>;
}

/** A menu that opens under its button (the app's `.pop`): Escape or a click outside closes it. */
export function Menu({ onClose, children, label, className = "" }: { onClose: () => void; children: ReactNode; label: string; className?: string }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = box.current;
    el?.querySelector<HTMLElement>(".opt[aria-checked='true'], .opt")?.focus();
    const out = (e: MouseEvent) => { if (el && !el.contains(e.target as Node) && !(e.target as HTMLElement)?.closest?.("[data-menu-open]")) onClose(); };
    document.addEventListener("mousedown", out);
    return () => document.removeEventListener("mousedown", out);
    // once, as it opens
  }, []);
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.stopPropagation(); onClose(); return; }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...(box.current?.querySelectorAll<HTMLElement>(".opt:not(:disabled)") ?? [])];
    const i = all.indexOf(document.activeElement as HTMLElement);
    all[(i + (e.key === "ArrowDown" ? 1 : all.length - 1)) % all.length]?.focus();
  };
  return <div ref={box} className={`pop tm-menu ${className}`} role="menu" aria-label={label} onKeyDown={onKey}>{children}</div>;
}

/** A day as the pages say it: 18 Dec (this year), or 18 Dec 2025. */
export function dayOf(t: number | null, long = false): string {
  if (!t) return "";
  const d = new Date(t);
  const year = d.getFullYear() !== new Date().getFullYear();
  return d.toLocaleDateString("en-GB", { day: "numeric", month: long ? "long" : "short", ...(year || long ? { year: "numeric" } : {}) });
}

/** A time as the audit log says it: 18 Dec 14:02. */
export function whenOf(t: number | null): string {
  if (!t) return "";
  const d = new Date(t);
  return `${dayOf(t)} ${d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}`;
}

/** "Sam Jansen, Ana Ruiz and Ben Smit". */
export function andNames(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}
export function orNames(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}`;
}

/** A refusal's sentence. */
export const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Opens Stripe's page (Checkout or the portal) in this tab: you come back here after. */
export function goTo(url: string) {
  window.location.assign(url);
}
