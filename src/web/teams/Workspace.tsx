// HT-137: a workspace's places on app.hersir.dev (HT-134; HT-132's F2): its sidebar's Workspace section (Overview, Members,
// Audit log for owners and admins, Plan and seats for owners), the Overview (TW03 to TW05, with Rename), Plan and seats
// (TW25 to TW30, with Delete the workspace), and Make a workspace (TW02), which the switcher opens.
//
// HT-138 (phase 2, HT-d): its shared projects, in the side and on the Overview, each opening its board, read-only
// (SharedBoard.tsx).
import { useState } from "react";
import { Check, CreditCard, ExternalLink, LayoutDashboard, Lock, Minus, Plus, ScrollText, Settings, Trash2, User, Users } from "lucide-react";
import { Icon } from "../Icon";
import type { WebDevice } from "../device";
import { checkout, deleteWorkspace, makeWorkspace, members as readMembers, portal, renameWorkspace, teamPastDue, type Interval, type Workspace } from "./api";
import { Ask, CodeField, Dotw, andNames, goTo, initials, message } from "./parts";
import { refreshWorkspaces, useLoad, useMembersEpoch, usePlanEpoch } from "./store";
import { accountHref, wsHref, type WsPlace } from "./route";
import { FREE_VIEWERS, InviteAsk, MembersPage, mayManage, seatsOf } from "./Members";
import { AuditPage } from "./AuditLog";
import { SharedBoardPage, SharedCardPage, SharedProjectsNav, SharedProjectsSection } from "./SharedBoard";
import {
  BILLING_TEXT, CODE_DELETE, DELETE_TEXT, DELETE_WHAT, HOW_OFTEN, LEAD, MAKE_NOTE, MAKE_TEXT, MAKE_WORKSPACE, NEW_LEAD, PAYMENT_FAILED_TEXT,
  PLAN_ENDED_TEXT, PLAN_LEAD, PLAN_OVER_TEXT, PLAN_SOON, SEATS_TEXT, SEAT_INCLUDES, STEPS, STRIPE_AFTER, TEAM_ON, TOTAL_TEXT, VIEWER_LEAD, paymentFailed,
  planEnded,
} from "./words";

/** Hersir Team's prices (decision 0005): € a seat a month, yearly or monthly, at least 2 seats, without VAT. */
export const PRICE = { year: 10, month: 12 } as const;
export const MIN_SEATS = 2;
/** What Hersir Cloud takes at most: seats in a Checkout, and characters in a workspace's name. */
const MAX_SEATS = 1000;
const MAX_NAME = 100;
export const total = (seats: number, interval: Interval) => (interval === "year" ? `€${seats * PRICE.year * 12} a year` : `€${seats * PRICE.month} a month`);

/** The places a role sees. */
export function placesOf(w: Workspace): { place: WsPlace; label: string; icon: typeof Users }[] {
  return [
    { place: "overview", label: "Overview", icon: LayoutDashboard },
    { place: "members", label: "Members", icon: Users },
    ...(mayManage(w) ? [{ place: "audit" as const, label: "Audit log", icon: ScrollText }] : []),
    ...(w.role === "owner" ? [{ place: "plan" as const, label: "Plan and seats", icon: CreditCard }] : []),
  ];
}

/** Whether its plan ended: read-only for everyone, for 60 days with its shared projects and then without. */
export const planOver = (w: Workspace) => w.status === "read_only" || w.status === "lapsed";

/** The workspace's letter in a square (the switcher, the invite's page). */
export const WsMark = ({ name }: { name: string }) => <span className="ws-mark" aria-hidden="true">{initials(name).slice(0, 1)}</span>;

/** The sidebar at a computer's width for a workspace (HT-132's F2): the switcher, its shared projects (HT-138), its places,
 *  and the foot. `item`: on a board, its project's id (none: the first). */
export function WorkspaceSide({ w, place, item, switcher }: { w: Workspace; place: WsPlace; item?: string; switcher: React.ReactNode }) {
  return (
    <aside className="side tm-side" aria-label={w.name}>
      <div className="side-main">
        <div className="side-top">{switcher}</div>
        <SharedProjectsNav w={w} current={place === "board" ? item ?? "" : null} />
        <div className="nav-section">
          <div className="nav-label">Workspace</div>
          {placesOf(w).map((p) => (
            <a key={p.place} className={`nav-item${p.place === place ? " on" : ""}`} href={wsHref(w.id, p.place)} aria-current={p.place === place ? "page" : undefined}>
              <Icon icon={p.icon} size={16} /><span>{p.label}</span></a>
          ))}
        </div>
      </div>
      <div className="side-foot"><div className="side-foot-rows">
        <a className="nav-item" href={accountHref()}><Icon icon={User} size={16} /><span>Account</span></a>
        <a className="nav-item" href="#/settings"><Icon icon={Settings} size={16} /><span>Settings</span></a>
      </div></div>
    </aside>
  );
}

/** A workspace's place: its page, or a sentence where the role doesn't see it. `item` (HT-138): on the board, its project's
 *  id; on a card, its identifier. */
export function WorkspacePage({ d, w, place, item }: { d: WebDevice; w: Workspace; place: WsPlace; item?: string }) {
  if (place === "board") return <SharedBoardPage w={w} project={item} />;
  if (place === "card" && item) return <SharedCardPage w={w} id={item} />;
  if (place === "members") return <MembersPage d={d} w={w} />;
  if (place === "audit") return <AuditPage d={d} w={w} />;
  if (place === "plan") return <PlanPage d={d} w={w} />;
  return <Overview d={d} w={w} />;
}

function Overview({ d, w }: { d: WebDevice; w: Workspace }) {
  const epoch = useMembersEpoch(w.id);
  const list = useLoad(() => readMembers(d, w.id), [w.id, epoch]);
  const [renaming, setRenaming] = useState(false);
  const [inviting, setInviting] = useState(false);
  const admin = mayManage(w);
  const all = list.data ?? [];
  const people = all.filter((m) => m.role !== "viewer");
  const viewers = all.filter((m) => m.role === "viewer");
  const isNew = w.role === "owner" && (w.status === "none" || all.length === 1);
  const youView = w.role === "viewer";
  const names = people.map((m) => (m.memberId === w.memberId ? `${m.name} (you)` : m.name));
  const viewersLine = viewers.length === 0 ? "" : youView
    ? `and ${viewers.length === 1 ? "1 viewer, you" : `${viewers.length} viewers, you among them`}`
    : `and ${viewers.length === 1 ? "1 viewer" : `${viewers.length} viewers`}`;
  const { used } = seatsOf(all);
  const seatsPart = w.status === "none" ? "No plan yet" : planOver(w) ? "Its plan ended" : `Hersir Team, ${used} of ${w.seats} seats used`;
  return (
    <>
      <div className="topbar">
        <div className="crumbs"><b>Overview</b></div>
        {admin && <div className="actions"><button type="button" className="btn primary" onClick={() => setInviting(true)}><Icon icon={Plus} size={16} />Invite</button></div>}
      </div>
      <div className="ws-page"><div className={`ws-col${isNew ? "" : " wide"}`}>
        <h1>{w.name}{admin && <button type="button" className="link tm-rename" onClick={() => setRenaming(true)}>Rename</button>}</h1>
        <p className="lead">{isNew ? NEW_LEAD(w.name) : youView ? VIEWER_LEAD : LEAD}</p>
        {isNew && (
          <ol className="ws-steps">
            <li><span className="num done" aria-label="Done"><Icon icon={Check} size={16} /></span><div className="body"><b>{STEPS.made[0]}</b><span>{STEPS.made[1]}</span></div></li>
            <li><span className={`num${w.status !== "none" ? " done" : ""}`}>{w.status !== "none" ? <Icon icon={Check} size={16} /> : 2}</span>
              <div className="body"><b>{STEPS.plan[0]}</b><span>{STEPS.plan[1]}</span></div>
              <a className="btn sm" href={wsHref(w.id, "plan")}>Plan and seats</a></li>
            <li><span className="num">3</span><div className="body"><b>{STEPS.invite[0]}</b><span>{STEPS.invite[1]}</span></div>
              <button type="button" className="btn sm" onClick={() => setInviting(true)}><Icon icon={Plus} size={16} />Invite</button></li>
            <li><span className="num">4</span><div className="body"><b>{STEPS.share[0]}</b><span>{STEPS.share[1]}</span></div></li>
          </ol>
        )}
        <SharedProjectsSection w={w} />
        {!isNew && (
          <div className="ws-sec"><h2>Members <a className="link" href={wsHref(w.id, "members")}>Members</a></h2>
            <div className="ws-rows">
              {list.error && !list.data ? <p className="tm-note" role="alert">{list.error}</p> : (
                <div className="ws-row">
                  <span className="facepile">{all.slice(0, 6).map((m) => <span key={m.memberId} className="avatar lg" title={m.name}>{initials(m.name)}</span>)}</span>
                  <div className="grow"><b>{andNames(names)}</b><span>{[viewersLine, seatsPart].filter(Boolean).join(" · ")}</span></div>
                </div>
              )}
            </div>
          </div>
        )}
      </div></div>
      {renaming && <RenameAsk d={d} w={w} onCancel={() => setRenaming(false)} />}
      {inviting && list.data && <InviteAsk d={d} w={w} list={all} onCancel={() => setInviting(false)} onSent={() => { setInviting(false); list.again(); }} />}
    </>
  );
}

function RenameAsk({ d, w, onCancel }: { d: WebDevice; w: Workspace; onCancel: () => void }) {
  const [name, setName] = useState(w.name);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const go = () => {
    const n = name.trim();
    if (!n || busy) return;
    setBusy(true);
    renameWorkspace(d, w.id, n).then(() => { void refreshWorkspaces(); onCancel(); }, (e) => setErr(message(e))).finally(() => setBusy(false));
  };
  return (
    <Ask title={`Rename ${w.name}`} onCancel={onCancel}>
      <form onSubmit={(e) => { e.preventDefault(); go(); }}>
        <div className="fld"><label htmlFor="tm-rename">Name</label><input id="tm-rename" className="input" value={name} maxLength={MAX_NAME} onChange={(e) => setName(e.target.value)} /></div>
        {err && <p className="error-line" role="alert">{err}</p>}
        <div className="ask-actions">
          <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
          <button type="submit" className="btn primary" disabled={!name.trim() || name.trim() === w.name || busy} aria-busy={busy || undefined}>Rename</button>
        </div>
      </form>
    </Ask>
  );
}

/** Make a workspace (TW02): its name; you're its owner, and its Overview opens. */
export function MakeAsk({ d, onCancel }: { d: WebDevice; onCancel: () => void }) {
  const [name, setName] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const go = () => {
    const n = name.trim();
    if (!n || busy) return;
    setBusy(true);
    setErr(null);
    makeWorkspace(d, n).then((w) => {
      void refreshWorkspaces();
      onCancel();
      location.hash = wsHref(w.id);
    }, (e) => setErr(message(e))).finally(() => setBusy(false));
  };
  return (
    <Ask title={MAKE_WORKSPACE} onCancel={onCancel}>
      <p>{MAKE_TEXT}</p>
      <form onSubmit={(e) => { e.preventDefault(); go(); }}>
        <div className="fld"><label htmlFor="tm-make">Name</label><input id="tm-make" className="input" value={name} maxLength={MAX_NAME} autoComplete="organization" onChange={(e) => setName(e.target.value)} /></div>
        <p className="note">{MAKE_NOTE}</p>
        {err && <p className="error-line" role="alert">{err}</p>}
        <div className="ask-actions">
          <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
          <button type="submit" className="btn primary" disabled={!name.trim() || busy} aria-busy={busy || undefined}>Make workspace</button>
        </div>
      </form>
    </Ask>
  );
}

const planRow = (k: React.ReactNode, sub: React.ReactNode, end?: React.ReactNode) => (
  <div className="ws-row"><div className="grow"><b>{k}</b><span>{sub}</span></div>{end && <div className="end">{end}</div>}</div>
);

/** Plan and seats (TW25 to TW30), for owners. */
function PlanPage({ d, w }: { d: WebDevice; w: Workspace }) {
  const epoch = useMembersEpoch(w.id);
  const list = useLoad(() => readMembers(d, w.id), [w.id, epoch]);
  const [interval, setInterval] = useState<Interval>("year");
  const { used, viewers } = seatsOf(list.data ?? []);
  const [seats, setSeats] = useState<number | null>(null);
  const n = Math.max(seats ?? Math.max(MIN_SEATS, used), MIN_SEATS, w.status === "none" ? MIN_SEATS : used);
  const [busy, setBusy] = useState<"checkout" | "portal" | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const back = new URLSearchParams(location.hash.split("?")[1] ?? "").get("back");
  // `GET /workspaces` says active while Stripe retries a failed payment; the entitlement tells it
  const planEpoch = usePlanEpoch();
  const retry = useLoad(() => (w.role === "owner" && w.status === "active" ? teamPastDue(d) : Promise.resolve(false)), [w.id, w.role, w.status, planEpoch]);
  const pastDue = w.status === "active" && retry.data === true;
  if (w.role !== "owner") {
    return (
      <>
        <div className="topbar"><div className="crumbs"><b>Plan and seats</b></div></div>
        <div className="content host-only"><Icon icon={CreditCard} /><p>Only {w.name}'s owners see its plan and seats.</p></div>
      </>
    );
  }
  const pay = () => {
    setBusy("checkout");
    setErr(null);
    checkout(d, { workspace_id: w.id, seats: n, interval }).then(goTo, (e) => { setErr(message(e)); setBusy(null); });
  };
  const manage = () => {
    setBusy("portal");
    setErr(null);
    portal(d, w.id).then(goTo, (e) => { setErr(message(e)); setBusy(null); });
  };
  const manageBtn = (small = true) => (
    <button type="button" className={`btn${small ? " sm" : ""}`} disabled={!!busy} aria-busy={busy === "portal" || undefined} onClick={manage}>
      Manage billing<Icon icon={ExternalLink} size={16} /></button>
  );
  const stepper = (
    <div className="stepper" role="group" aria-label="Seats">
      <button type="button" aria-label="One seat less" disabled={n <= Math.max(MIN_SEATS, used)} onClick={() => setSeats(n - 1)}><Icon icon={Minus} size={16} /></button>
      <b aria-live="polite">{n}</b>
      <button type="button" aria-label="One seat more" disabled={n >= MAX_SEATS} onClick={() => setSeats(n + 1)}><Icon icon={Plus} size={16} /></button>
    </div>
  );
  const none = w.status === "none";
  const ended = planOver(w);
  return (
    <>
      <div className="topbar"><div className="crumbs"><b>Plan and seats</b></div></div>
      <div className="ws-page"><div className="ws-col">
        <h1>Plan and seats</h1>
        <p className="lead">{PLAN_LEAD}</p>
        {back === "checkout" && w.status === "active" && <div className="notice tm-ok" role="status"><Dotw kind="ok">{TEAM_ON(w.name)}</Dotw></div>}
        {back === "checkout" && none && <div className="notice tm-ok" role="status"><Dotw kind="off">{PLAN_SOON}</Dotw></div>}
        {pastDue && (
          <div className="notice fail" role="alert"><div className="grow"><b>{paymentFailed}</b><span>{PAYMENT_FAILED_TEXT(w.name)}</span></div>
            <div className="acts">{manageBtn()}</div></div>
        )}
        {ended && (
          <div className="notice" role="status"><Icon icon={Lock} size={16} /><div className="grow"><b>{planEnded(w.name)}</b><span>{w.status === "lapsed" ? PLAN_OVER_TEXT : PLAN_ENDED_TEXT}</span></div></div>
        )}
        {none || ended ? (
          <div className="ws-sec"><h2>Hersir Team</h2><div className="ws-rows">
            {planRow("How often", HOW_OFTEN, (
              <div className="seg view-seg" role="group" aria-label="How often">
                <button type="button" aria-pressed={interval === "year"} onClick={() => setInterval("year")}>Yearly</button>
                <button type="button" aria-pressed={interval === "month"} onClick={() => setInterval("month")}>Monthly</button>
              </div>
            ))}
            {planRow("Seats", SEATS_TEXT, stepper)}
            {planRow("A seat includes", SEAT_INCLUDES)}
            {planRow("Total", TOTAL_TEXT, <b className="tm-total">{total(n, interval)}</b>)}
          </div>
          <div className="tm-pay">
            <button type="button" className="btn primary" disabled={!!busy} aria-busy={busy === "checkout" || undefined} onClick={pay}>
              {ended ? "Pick a plan" : "Continue to payment"}</button>
            <span className="faint">{STRIPE_AFTER}</span>
          </div></div>
        ) : (
          <div className="ws-sec"><h2>Plan</h2><div className="ws-rows">
            {planRow("Hersir Team", `€${PRICE.year} a seat a month billed yearly, or €${PRICE.month} monthly, without VAT.`,
              pastDue ? <Dotw kind="fail">Payment failed</Dotw> : <Dotw kind="ok">Active</Dotw>)}
            {planRow("Seats", `${w.seats} ${w.seats === 1 ? "seat" : "seats"}, ${used} used. Viewers: ${viewers} of ${FREE_VIEWERS} free.`, (
              <button type="button" className="btn sm" disabled={!!busy} onClick={manage}>Change seats</button>
            ))}
            {planRow("Billing", BILLING_TEXT, manageBtn())}
          </div></div>
        )}
        {err && <p className="error-line" role="alert">{err}</p>}
        <div className="ws-sec"><h2>Delete {w.name}</h2><div className="ws-rows">
          {planRow("Delete the workspace", DELETE_TEXT, <button type="button" className="btn danger sm" onClick={() => setDeleting(true)}><Icon icon={Trash2} size={16} />Delete {w.name}</button>)}
        </div></div>
      </div></div>
      {deleting && <DeleteAsk d={d} w={w} others={Math.max(0, (list.data?.length ?? 1) - 1)} onCancel={() => setDeleting(false)} />}
    </>
  );
}

/** Delete the workspace (TW30): its name typed, and the code. When Stripe can't cancel its plan nothing is deleted
 *  (`503 unavailable`) and the code is used up: the next try needs the next one. */
function DeleteAsk({ d, w, others, onCancel }: { d: WebDevice; w: Workspace; others: number; onCancel: () => void }) {
  const [typed, setTyped] = useState("");
  const [code, setCode] = useState("");
  const [bad, setBad] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const ready = typed.trim() === w.name && code.length === 6 && !busy;
  const go = () => {
    if (!ready) return;
    setBusy(true);
    setBad(null);
    setErr(null);
    deleteWorkspace(d, w.id, code).then(() => { void refreshWorkspaces(); onCancel(); location.hash = accountHref(); },
      (e) => { setCode(""); if ((e as { code?: string }).code === "code_required") setBad(message(e)); else setErr(message(e)); })
      .finally(() => setBusy(false));
  };
  return (
    <Ask title={`Delete ${w.name}?`} onCancel={onCancel} wide danger>
      <ul className="what">{DELETE_WHAT(others).map((t) => <li key={t}>{t}</li>)}</ul>
      <div className="fld"><label htmlFor="tm-type">Type {w.name} to go on</label>
        <input id="tm-type" className="input" value={typed} autoComplete="off" onChange={(e) => setTyped(e.target.value)} /></div>
      <CodeField value={code} onChange={(v) => { setCode(v); if (v) setBad(null); }} hint={CODE_DELETE} bad={bad} onDone={go} />
      {err && <p className="error-line" role="alert">{err}</p>}
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        <button type="button" className="btn danger" disabled={!ready} aria-busy={busy || undefined} onClick={go}>Delete {w.name}</button>
      </div>
    </Ask>
  );
}
