// HT-137: a workspace's Audit log (HT-134's TW19 to TW24), for its owners and admins: the events, newest first, with filters
// for the time, who and what; Export CSV with the dates and the code (`POST …/audit/export` †); and the check of its chain
// against the signed heads (audit.ts): its foot says how far it checked, or a notice says that the log changed after this
// browser saw it. A member or a viewer gets TW22's sentence instead.
import { useEffect, useMemo, useState } from "react";
import { Copy, Download, ScrollText, ShieldAlert } from "lucide-react";
import { Icon } from "../Icon";
import type { WebDevice } from "../device";
import { audit, auditHeads, exportAudit, members as readMembers, type AuditEvent, type AuditHead, type Workspace } from "./api";
import { checkChain, type Check } from "./audit";
import { Ask, Avatar, CodeField, Dotw, dayOf, message, orNames, whenOf } from "./parts";
import { useLoad } from "./store";
import { mayManage } from "./Members";
import { AUDIT_KEPT, AUDIT_NONE, CODE_EXPORT, EXPORT_TEXT, EXPORT_TITLE, KIND_TEXT, ROLE_NAMES, auditBroken, auditChanged, auditNoAccess } from "./words";

/** At most this many pages of 100 are read for the check (and the list). */
const MOST_PAGES = 200;
/** The list shows this many more at a time. */
const SHOW = 200;
const DAY = 24 * 60 * 60 * 1000;

const SPANS = [
  { id: "7", label: "Last 7 days", ms: 7 * DAY },
  { id: "30", label: "Last 30 days", ms: 30 * DAY },
  { id: "365", label: "Last year", ms: 365 * DAY },
] as const;

const text = (v: unknown): string | null => (typeof v === "string" && v ? v : typeof v === "number" ? String(v) : null);
const roleName = (v: unknown): string => (typeof v === "string" && v in ROLE_NAMES ? ROLE_NAMES[v as keyof typeof ROLE_NAMES] : String(v ?? ""));

/** What an event says, after who did it. */
export const whatOf = (e: AuditEvent): string => KIND_TEXT[e.kind] ?? e.kind.replace(/[._]/g, " ");

/** What an event was on: ids and identifiers, never a card's text. */
export function onOf(e: AuditEvent): string {
  const x = e.details ?? {};
  switch (e.kind) {
    case "member.role_changed": return `${text(x.name) ?? ""}: ${roleName(x.from)} to ${roleName(x.to)}`.replace(/^: /, "");
    case "invite.sent": case "invite.accepted": return [text(x.email), x.role ? roleName(x.role) : null].filter(Boolean).join(" · ");
    case "audit.exported": return x.from && x.to ? `${dayOf(Date.parse(String(x.from)))} to ${dayOf(Date.parse(String(x.to)))}` : "";
    case "workspace.renamed": return x.from && x.to ? `${String(x.from)} to ${String(x.to)}` : text(x.to) ?? "";
    case "seats.changed": return x.from !== undefined && x.to !== undefined ? `${String(x.from)} to ${String(x.to)}` : "";
    case "plan.changed": return [x.seats !== undefined ? `${String(x.seats)} seats` : null, x.interval === "month" ? "monthly" : x.interval === "year" ? "yearly" : null].filter(Boolean).join(", ");
    default: return text(x.name) ?? text(x.email) ?? text(x.key) ?? text(x.identifier) ?? e.target_id ?? "";
  }
}

type Loaded = { events: AuditEvent[]; head: AuditHead | null; complete: boolean };

export function AuditPage({ d, w }: { d: WebDevice; w: Workspace }) {
  const admin = mayManage(w);
  const team = useLoad(() => (admin ? Promise.resolve(null) : readMembers(d, w.id)), [w.id, admin]);
  if (!admin) {
    const names = (team.data ?? []).filter((m) => m.role === "owner" || m.role === "admin").map((m) => m.name);
    return (
      <>
        <div className="topbar"><div className="crumbs"><b>Audit log</b></div></div>
        <div className="content host-only"><Icon icon={ScrollText} /><p>{auditNoAccess(w.name, names.length ? orNames(names) : "an owner or an admin")}</p></div>
      </>
    );
  }
  return <AuditLog d={d} w={w} />;
}

function AuditLog({ d, w }: { d: WebDevice; w: Workspace }) {
  const [n, setN] = useState(0);
  const [log, setLog] = useState<Loaded | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [check, setCheck] = useState<(Check & { at: number }) | null>(null);
  const [span, setSpan] = useState<string>("30");
  const [who, setWho] = useState("");
  const [what, setWhat] = useState("");
  const [shown, setShown] = useState(SHOW);
  const [exporting, setExporting] = useState(false);
  const [copied, setCopied] = useState(false);
  // the newest page first, then the older ones, then the check against the heads
  useEffect(() => {
    let live = true;
    setError(null);
    (async () => {
      let page = await audit(d, w.id);
      if (!live) return;
      let events = page.events;
      const head = page.head;
      setLog({ events, head, complete: false });
      for (let i = 1; i < MOST_PAGES && page.events.length > 0; i++) {
        const lowest = Math.min(...page.events.map((e) => e.seq));
        if (lowest <= 1) break;
        page = await audit(d, w.id, lowest);
        if (!live) return;
        events = [...events, ...page.events];
      }
      setLog({ events, head, complete: true });
      const heads = await auditHeads(d, w.id).catch(() => [] as AuditHead[]);
      const all = [...heads, ...(head && !heads.some((h) => h.seq === head.seq && h.hash === head.hash) ? [head] : [])];
      const c = await checkChain(w.id, events, all);
      if (live) setCheck({ ...c, at: Date.now() });
    })().catch((e) => { if (live) setError(message(e)); });
    return () => { live = false; };
  }, [w.id, n]);

  const events = log?.events ?? [];
  const people = useMemo(() => [...new Map(events.filter((e) => e.member).map((e) => [e.member!.member_id, e.member!.name])).entries()], [events]);
  const kinds = useMemo(() => [...new Set(events.map((e) => e.kind))].sort(), [events]);
  const now = Date.now();
  const since = SPANS.find((s) => s.id === span)?.ms;
  const list = events.filter((e) => (!since || e.when >= now - since) && (!who || (who === "cloud" ? !e.member : e.member?.member_id === who)) && (!what || e.kind === what));
  const total = events.length;

  const failed = check && !check.ok ? check : null;
  const details = failed ? JSON.stringify({ workspace: w.id, why: failed.why, checked: new Date(failed.at).toISOString(), head: log?.head ?? null }, null, 2) : "";
  return (
    <>
      <div className="topbar board-top tm-audit-top">
        <div className="crumbs"><b>Audit log</b></div>
        <select className="select tm-filter" aria-label="Time" value={span} onChange={(e) => { setSpan(e.target.value); setShown(SHOW); }}>
          {SPANS.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
          <option value="all">Everything</option>
        </select>
        <select className="select tm-filter" aria-label="Who" value={who} onChange={(e) => { setWho(e.target.value); setShown(SHOW); }}>
          <option value="">Everyone</option>
          {people.map(([id, name]) => <option key={id} value={id}>{name}</option>)}
          <option value="cloud">Hersir Cloud</option>
        </select>
        <select className="select tm-filter" aria-label="What" value={what} onChange={(e) => { setWhat(e.target.value); setShown(SHOW); }}>
          <option value="">All events</option>
          {kinds.map((k) => <option key={k} value={k}>{KIND_TEXT[k] ? KIND_TEXT[k][0].toUpperCase() + KIND_TEXT[k].slice(1) : k}</option>)}
        </select>
        <div className="actions"><button type="button" className="btn" onClick={() => setExporting(true)}><Icon icon={Download} size={16} />Export CSV</button></div>
      </div>
      {failed && (
        <div className="error-banner tm-audit-failed" role="alert">
          <Icon icon={ShieldAlert} size={16} />
          <span>{failed.brokenSince
            ? auditChanged(w.name, dayOf(failed.brokenSince), whenOf(failed.before ?? failed.brokenSince))
            : auditBroken(w.name, whenOf(failed.before))}</span>
          <button type="button" className="btn sm" onClick={() => { void navigator.clipboard?.writeText(details).then(() => setCopied(true), () => {}); }}>
            <Icon icon={Copy} size={16} />{copied ? "Copied" : "Copy the details"}</button>
        </div>
      )}
      <div className="content tm-audit">
        {error && !log ? <p className="tm-note" role="alert">{error}</p> : !log ? <p className="tm-note">Reading the audit log…</p> : (
          <>
            <table className="grid">
              <thead><tr><th className="tm-when">When</th><th>Who</th><th>What</th><th>On</th><th className="tm-ip">IP address</th></tr></thead>
              <tbody>
                {list.slice(0, shown).map((e) => (
                  <tr key={e.seq} data-seq={e.seq}>
                    <td className="tm-when"><span className="muted">{whenOf(e.when)}</span></td>
                    <td>{e.member ? <span className="who"><Avatar who={e.member.name} size="sm" />{e.member.name}{e.device && <span className="faint"> · {e.device}</span>}</span>
                      : <span className="faint">Hersir Cloud</span>}</td>
                    <td>{whatOf(e)}</td>
                    <td>{onOf(e)}</td>
                    <td className="tm-ip"><span className="mono faint">{e.ip ?? ""}</span></td>
                  </tr>
                ))}
              </tbody>
            </table>
            {list.length === 0 && <p className="tm-pad muted">{AUDIT_NONE}</p>}
            {list.length > shown && <div className="tm-pad"><button type="button" className="btn" onClick={() => setShown((s) => s + SHOW)}>Show {Math.min(SHOW, list.length - shown)} more</button></div>}
            {error && <p className="tm-pad error-line" role="alert">{error}</p>}
          </>
        )}
      </div>
      {log && (
        <div className="tablefoot" role="status">
          {failed ? <Dotw kind="fail">The check failed on {whenOf(failed.at)}</Dotw>
            : list.length === 0 && total > 0 ? <span>0 events</span>
            : check?.ok ? <Dotw kind="ok">{`${total.toLocaleString("en-GB")} ${total === 1 ? "event" : "events"}${check.upTo ? `, checked up to ${whenOf(check.upTo.at ?? check.at)}` : ""}`}</Dotw>
            : <span>{`${total.toLocaleString("en-GB")} ${total === 1 ? "event" : "events"}`}{log.complete ? " · checking…" : ""}</span>}
          <span>{AUDIT_KEPT}</span>
        </div>
      )}
      {exporting && <ExportAsk d={d} w={w} events={log?.complete ? events : null} onCancel={() => setExporting(false)} onDone={() => { setExporting(false); setN((x) => x + 1); }} />}
    </>
  );
}

const iso = (t: number) => new Date(t).toISOString().slice(0, 10);

/** Export the audit log (TW23, TW24): the dates and the code; the CSV downloads. */
function ExportAsk({ d, w, events, onCancel, onDone }: { d: WebDevice; w: Workspace; events: AuditEvent[] | null; onCancel: () => void; onDone: () => void }) {
  const [from, setFrom] = useState(() => iso(Date.now() - 30 * DAY));
  const [to, setTo] = useState(() => iso(Date.now()));
  const [code, setCode] = useState("");
  const [bad, setBad] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const inRange = events?.filter((e) => { const day = iso(e.when); return day >= from && day <= to; }).length ?? null;
  const go = () => {
    if (code.length !== 6 || busy) return;
    if (from > to) { setErr("From is after To."); return; }
    setBusy(true);
    setBad(null);
    setErr(null);
    exportAudit(d, w.id, from, to, code).then((csv) => {
      const url = URL.createObjectURL(new Blob([csv], { type: "text/csv" }));
      const a = Object.assign(document.createElement("a"), { href: url, download: `${w.name.replace(/[^\w-]+/g, "-")}-audit-${from}-to-${to}.csv` });
      document.body.append(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 60_000);
      onDone();
    }, (e) => { if ((e as { code?: string }).code === "code_required") { setBad(message(e)); setCode(""); } else setErr(message(e)); })
      .finally(() => setBusy(false));
  };
  return (
    <Ask title={EXPORT_TITLE} onCancel={onCancel}>
      <p>{EXPORT_TEXT}</p>
      <div className="two-cols">
        <div className="fld"><label htmlFor="tm-from">From</label><input id="tm-from" className="input" type="date" value={from} max={to} onChange={(e) => setFrom(e.target.value)} /></div>
        <div className="fld"><label htmlFor="tm-to">To</label><input id="tm-to" className="input" type="date" value={to} min={from} onChange={(e) => setTo(e.target.value)} /></div>
      </div>
      {inRange !== null && <p className="faint tm-count">{inRange.toLocaleString("en-GB")} {inRange === 1 ? "event" : "events"}.</p>}
      <CodeField value={code} onChange={(v) => { setCode(v); if (v) setBad(null); }} hint={CODE_EXPORT} bad={bad} onDone={go} />
      {err && <p className="error-line" role="alert">{err}</p>}
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        <button type="button" className="btn primary" disabled={code.length !== 6 || busy} aria-busy={busy || undefined} onClick={go}><Icon icon={Download} size={16} />Export CSV</button>
      </div>
    </Ask>
  );
}
