// HT-137: a workspace's Audit log (HT-134's TW19 to TW24), for its owners and admins: the events, newest first, with filters
// for the time, who and what; Export CSV with the dates and the code (`POST …/audit/export` †); and the check of its chain
// against the signed heads (audit.ts): its foot says how far it checked, or a notice says that the log changed after this
// browser saw it. A member or a viewer gets TW22's sentence instead.
//
// HT-186: the events are as Hersir Cloud sends them: ids with names beside them, the computer as `{ device_id, name }`, and
// no IP address, which only the export has. An event about a member has their id: the name comes from the members and from
// who did what in the log.
import { useEffect, useMemo, useState } from "react";
import { Copy, Download, ScrollText, ShieldAlert } from "lucide-react";
import { Icon } from "../Icon";
import type { WebDevice } from "../device";
import { CloudError } from "../errors";
import { audit, auditHeads, exportAudit, members as readMembers, type AuditEvent, type AuditHead, type Workspace } from "./api";
import { checkChain, type Check } from "./audit";
import { Ask, Avatar, CodeField, Dotw, dayOf, message, orNames, whenOf } from "./parts";
import { useLoad } from "./store";
import { mayManage } from "./Members";
import { AUDIT_KEPT, AUDIT_NONE, AUDIT_UNSIGNED, CODE_EXPORT, EXPORT_TEXT, EXPORT_TITLE, KIND_TEXT, ROLE_NAMES, auditBroken, auditChanged, auditNoAccess } from "./words";

/** Hersir Cloud takes 120 calls a minute from a browser: a long log waits this long when it says to slow down. */
const SLOW_DOWN = 15_000;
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

/** What an event was on: names, emails and identifiers (HT-12), never a card's text; nothing where the log has only an id (a
 *  column) or the workspace itself. `nameOf`: a member's name by their id. */
export function onOf(e: AuditEvent, nameOf: (memberId: string) => string | null = () => null): string {
  const x = e.details ?? {};
  const list = (...parts: (string | null)[]) => parts.filter(Boolean).join(" · ");
  const person = (id: unknown) => { const s = text(id); return s ? nameOf(s) ?? "Someone who left" : null; };
  const cardsTo = person(x.reassign_to);
  switch (e.kind) {
    case "member.role_changed": return `${person(e.target_id)}: ${roleName(x.from)} to ${roleName(x.to)}`;
    case "workspace.ownership_given": return `${person(e.target_id)}: ${roleName(x.from)} to ${ROLE_NAMES.owner}`;
    case "member.removed": return list(person(e.target_id), cardsTo && `cards to ${cardsTo}`);
    case "member.left": return x.account_deleted === true ? "Deleted their account" : cardsTo ? `Cards to ${cardsTo}` : "";
    case "audit.exported": return x.from && x.to ? `${dayOf(Date.parse(String(x.from)))} to ${dayOf(Date.parse(String(x.to)))}` : "";
    case "run.started": case "run.ended": return list(text(x.task), text(x.agent));
    // whose claim it was, when someone else (or Hersir Cloud) ended it
    case "claim.taken": case "claim.released": case "claim.expired": return list(text(x.task), x.member_id === e.member?.member_id ? null : person(x.member_id));
    case "plan.ended": return typeof x.ends_at === "number" ? `Paid until ${dayOf(x.ends_at)}` : "";
    default: return list(text(x.name) ?? text(x.email) ?? text(x.key) ?? text(x.task), x.role ? roleName(x.role) : null);
  }
}

type Loaded = { events: AuditEvent[]; head: AuditHead | null; complete: boolean };

const wait = (t: number) => new Promise<void>((done) => { setTimeout(done, t); });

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
  // the signed heads first, so none names an event newer than the ones read after them; then the newest page, then the older
  // ones down to the log's first event (or its checkpoint), then the check
  useEffect(() => {
    let live = true;
    setError(null);
    const patient = async <T,>(call: () => Promise<T>): Promise<T> => {
      for (;;) {
        try { return await call(); } catch (e) {
          if (!live || !(e instanceof CloudError) || e.status !== 429) throw e;
          await wait(SLOW_DOWN);
        }
      }
    };
    (async () => {
      const heads = await patient(() => auditHeads(d, w.id));
      let page = await patient(() => audit(d, w.id));
      if (!live) return;
      const events = [...page.events];
      const head = page.head;
      setLog({ events: [...events], head, complete: false });
      for (let lowest = Infinity; page.events.length > 0;) {
        const next = Math.min(...page.events.map((e) => e.seq));
        if (next <= (page.checkpoint?.seq ?? 0) + 1 || next >= lowest) break;
        lowest = next;
        page = await patient(() => audit(d, w.id, lowest));
        if (!live) return;
        events.push(...page.events);
      }
      setLog({ events, head, complete: true });
      const c = await checkChain(w.id, events, heads, page.checkpoint);
      if (live) setCheck({ ...c, at: Date.now() });
    })().catch((e) => { if (live) setError(message(e)); });
    return () => { live = false; };
  }, [w.id, n]);

  const team = useLoad(() => readMembers(d, w.id), [w.id, n]);
  const events = log?.events ?? [];
  const people = useMemo(() => [...new Map(events.filter((e) => e.member).map((e) => [e.member!.member_id, e.member!.name ?? "Someone"])).entries()], [events]);
  const names = useMemo(() => new Map([...people, ...(team.data ?? []).map((m) => [m.memberId, m.name] as const)]), [people, team.data]);
  const nameOf = (id: string) => names.get(id) ?? null;
  const kinds = useMemo(() => [...new Set(events.map((e) => e.kind))].sort(), [events]);
  const now = Date.now();
  const since = SPANS.find((s) => s.id === span)?.ms;
  const list = events.filter((e) => (!since || e.at >= now - since) && (!who || (who === "cloud" ? !e.member : e.member?.member_id === who)) && (!what || e.kind === what));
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
              <thead><tr><th className="tm-when">When</th><th>Who</th><th>What</th><th>On</th></tr></thead>
              <tbody>
                {list.slice(0, shown).map((e) => (
                  <tr key={e.seq} data-seq={e.seq}>
                    <td className="tm-when"><span className="muted">{whenOf(e.at)}</span></td>
                    <td>{e.member ? <span className="who"><Avatar who={nameOf(e.member.member_id) ?? "?"} size="sm" />{nameOf(e.member.member_id)}{e.device?.name && <span className="faint"> · {e.device.name}</span>}</span>
                      : <span className="faint">Hersir Cloud</span>}</td>
                    <td>{whatOf(e)}</td>
                    <td>{onOf(e, nameOf)}</td>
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
            : check?.ok ? <Dotw kind={check.signed ? "ok" : "off"}>{`${total.toLocaleString("en-GB")} ${total === 1 ? "event" : "events"}${check.upTo ? `, checked up to ${whenOf(check.upTo.at ?? check.at)}` : ""}`}</Dotw>
            : <span>{`${total.toLocaleString("en-GB")} ${total === 1 ? "event" : "events"}`}{log.complete ? " · checking…" : ""}</span>}
          <span>{check?.ok && !check.signed ? `${AUDIT_UNSIGNED} ` : ""}{AUDIT_KEPT}</span>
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
  const inRange = events?.filter((e) => { const day = iso(e.at); return day >= from && day <= to; }).length ?? null;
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
