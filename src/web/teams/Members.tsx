// HT-137: a workspace's Members page (HT-134's TW06 to TW18; TP01 on a phone): the members, its viewers and (for owners and
// admins) its invites, as the app's `.grid` table; Invite; the role chip's menu, with the role ask and the code; Remove,
// which asks what happens to their cards, with the code; Leave (your own row), which asks no code, and the only owner's
// refusal. `GET …/members`, `GET …/invites`, `POST …/invites`, `DELETE …/invites/{id}`, `PATCH …/members/{member_id}` †,
// `DELETE …/members/{member_id}` †; read again on `members.changed`.
//
// A viewer or a member sees no admin action: no Invite, no role menus, no Remove, no invites.
import { useState } from "react";
import { ChevronDown, Ellipsis, LogOut, Mail, Plus, UserMinus, UserPlus, X } from "lucide-react";
import { Icon } from "../Icon";
import type { WebDevice } from "../device";
import {
  invites as readInvites, leave, members as readMembers, removeMember, sendInvite, setRole, withdrawInvite,
  type Invite, type Member, type Workspace, type WorkspaceRole,
} from "./api";
import { Ask, Avatar, CodeField, Dotw, Menu, andNames, dayOf, message } from "./parts";
import { refreshWorkspaces, useLoad, useMembersEpoch } from "./store";
import { wsHref } from "./route";
import {
  AUDIT_NOTE, CODE_REMOVE, CODE_ROLE, EMAILS_HINT, INVITE_ROLE_TEXT, INVITE_TITLE, LEAVE_TEXT, NO_COMPUTER, ONLY_ADMINS, ONLY_YOU,
  KEEP_ASSIGNED, ROLE_NAMES, ROLE_TEXT, cardsOf, giveText, giveTo, keepAssignedText, leaveTitle, noSeats, onlyOwnerText, onlyOwnerTitle,
  removeButton, removeTitle, removeWhat, roleAsk, roleWhy, seatsUse, viewersLeft,
} from "./words";

/** At most this many viewers, free. */
export const FREE_VIEWERS = 10;

export const mayManage = (w: Workspace) => w.role === "owner" || w.role === "admin";
/** Whether `w`'s role may change `m`'s role or remove them: an owner anyone, an admin anyone but an owner; never yourself. */
export const mayChange = (w: Workspace, m: Member) => m.memberId !== w.memberId && (w.role === "owner" || (w.role === "admin" && m.role !== "owner"));

/** Seats: how many are used (owners, admins and members) and how many viewers there are. */
export function seatsOf(list: Member[]): { used: number; viewers: number } {
  const viewers = list.filter((m) => m.role === "viewer").length;
  return { used: list.length - viewers, viewers };
}

/** The table's foot: "4 of 5 seats used · 1 of 10 free viewers · Hersir Team". */
export function seatsLine(w: Workspace, list: Member[]): string {
  const { used, viewers } = seatsOf(list);
  if (w.status === "read_only" || w.status === "lapsed") return `${used} with a seat · ${viewers} of ${FREE_VIEWERS} free viewers · Its plan ended`;
  const plan = w.status === "none" ? "No plan yet" : "Hersir Team";
  return `${used} of ${w.seats} ${w.seats === 1 ? "seat" : "seats"} used · ${viewers} of ${FREE_VIEWERS} free viewers · ${plan}`;
}

type Open =
  | { kind: "invite" }
  | { kind: "role"; m: Member; role: WorkspaceRole }
  | { kind: "remove"; m: Member }
  | { kind: "leave" }
  | { kind: "onlyOwner" }
  | null;

export function MembersPage({ d, w }: { d: WebDevice; w: Workspace }) {
  const epoch = useMembersEpoch(w.id);
  const admin = mayManage(w);
  const list = useLoad(() => readMembers(d, w.id), [w.id, epoch]);
  const inv = useLoad(() => (admin ? readInvites(d, w.id) : Promise.resolve([] as Invite[])), [w.id, epoch, admin]);
  const [menu, setMenu] = useState<{ kind: "role" | "more"; id: string } | null>(null);
  const [open, setOpen] = useState<Open>(null);
  const [note, setNote] = useState<string | null>(null);
  const again = () => { list.again(); inv.again(); };
  const all = list.data ?? [];
  const people = all.filter((m) => m.role !== "viewer");
  const viewers = all.filter((m) => m.role === "viewer");
  const owners = all.filter((m) => m.role === "owner");
  const admins = all.filter((m) => m.role === "owner" || m.role === "admin");
  const you = all.find((m) => m.memberId === w.memberId) ?? null;
  const onlyYou = all.length === 1 && !!you && (inv.data?.length ?? 0) === 0;

  const leaveAsked = () => {
    setMenu(null);
    setOpen(w.role === "owner" && owners.length <= 1 ? { kind: "onlyOwner" } : { kind: "leave" });
  };
  const row = (m: Member) => {
    const mine = m.memberId === w.memberId;
    const change = admin && mayChange(w, m);
    return (
      <tr key={m.memberId} data-member={m.memberId}>
        <td>
          <span className="mem"><Avatar who={m.name} />
            <span className="two"><b>{m.name}{mine && <span className="you"> (you)</span>}</b><span>{m.email}</span></span></span>
        </td>
        <td className="tm-role-cell">
          {change ? (
            <button type="button" className="role" aria-haspopup="menu" aria-expanded={menu?.kind === "role" && menu.id === m.memberId}
              data-menu-open={menu?.id === m.memberId ? "" : undefined}
              aria-label={`${m.name}'s role: ${ROLE_NAMES[m.role]}. Change`}
              onClick={() => setMenu(menu?.id === m.memberId && menu.kind === "role" ? null : { kind: "role", id: m.memberId })}>
              {ROLE_NAMES[m.role]}<Icon icon={ChevronDown} size={16} />
            </button>
          ) : <span className="role">{ROLE_NAMES[m.role]}</span>}
          {menu?.kind === "role" && menu.id === m.memberId && (
            <Menu label={`${m.name}'s role`} onClose={() => setMenu(null)}>
              <div className="pop-label">Role</div>
              {(["owner", "admin", "member", "viewer"] as WorkspaceRole[]).filter((r) => r !== "owner" || w.role === "owner").map((r) => (
                <button key={r} type="button" role="menuitemradio" aria-checked={m.role === r} className={`opt${m.role === r ? " on" : ""}`}
                  onClick={() => { setMenu(null); if (r !== m.role) setOpen({ kind: "role", m, role: r }); }}>
                  <span className="two">{ROLE_NAMES[r]}<small>{ROLE_TEXT(w.name)[r]}</small></span>
                </button>
              ))}
              <div className="sep" />
              <button type="button" role="menuitem" className="opt danger" onClick={() => { setMenu(null); setOpen({ kind: "remove", m }); }}>
                <Icon icon={UserMinus} size={16} /><span>Remove from {w.name}</span></button>
            </Menu>
          )}
        </td>
        <td className="tm-computers">{m.devices.length ? m.devices.map((x) => x.name).join(", ") : <span className="faint">{NO_COMPUTER}</span>}</td>
        <td className="tm-joined"><span className="muted">{dayOf(m.joinedAt)}</span></td>
        <td className="num tm-more">
          {(mine || change) && (
            <button type="button" className="btn ghost sm icon-only" aria-label={mine ? `More for you` : `More for ${m.name}`} title="More"
              aria-haspopup="menu" data-menu-open={menu?.kind === "more" && menu.id === m.memberId ? "" : undefined}
              onClick={() => setMenu(menu?.kind === "more" && menu.id === m.memberId ? null : { kind: "more", id: m.memberId })}>
              <Icon icon={Ellipsis} size={16} /></button>
          )}
          {menu?.kind === "more" && menu.id === m.memberId && (
            <Menu label={mine ? "You" : m.name} onClose={() => setMenu(null)} className="tm-menu-end">
              {mine ? (
                <button type="button" role="menuitem" className="opt danger" onClick={leaveAsked}><Icon icon={LogOut} size={16} /><span>Leave {w.name}</span></button>
              ) : (
                <button type="button" role="menuitem" className="opt danger" onClick={() => { setMenu(null); setOpen({ kind: "remove", m }); }}>
                  <Icon icon={UserMinus} size={16} /><span>Remove from {w.name}</span></button>
              )}
            </Menu>
          )}
        </td>
      </tr>
    );
  };

  const now = Date.now();
  // Hersir Cloud lists the invites that wait; one that ran out while the page stayed open leaves at the next read
  const waiting = (inv.data ?? []).filter((i) => i.expiresAt > now);
  const inviteRow = (i: Invite) => (
      <tr key={i.id} data-invite={i.id}>
        <td><span className="mem"><span className="avatar lg" aria-hidden="true"><Icon icon={Mail} size={16} /></span>
          <span className="two"><b>{i.email}</b><span>{i.invitedBy ? `Sent by ${i.invitedBy}${i.createdAt ? ` on ${dayOf(i.createdAt)}` : ""}` : i.createdAt ? `Sent on ${dayOf(i.createdAt)}` : ""}</span></span></span></td>
        <td><span className="role">{ROLE_NAMES[i.role]}</span></td>
        <td><Dotw kind="off"><span className="muted">Waits, until {dayOf(i.expiresAt)}</span></Dotw></td>
        <td />
        <td className="num">
          <button type="button" className="btn ghost sm" onClick={() => {
            setNote(null);
            withdrawInvite(d, w.id, i.id).then(again, (e) => setNote(message(e)));
          }}>Withdraw</button>
        </td>
      </tr>
  );

  const group = (label: string, n: number) => <tr className="group"><td colSpan={5}>{label} <span className="n">{n}</span></td></tr>;
  const done = () => { setOpen(null); again(); void refreshWorkspaces(); };
  return (
    <>
      <div className="topbar">
        <div className="crumbs"><b>Members</b>{list.data && <span className="faint">{all.length}</span>}</div>
        {admin && <div className="actions"><button type="button" className="btn primary" onClick={() => setOpen({ kind: "invite" })}>
          <Icon icon={UserPlus} size={16} />Invite</button></div>}
      </div>
      {note && <div className="error-banner" role="alert"><span>{note}</span>
        <button type="button" className="btn ghost sm icon-only" aria-label="Close" onClick={() => setNote(null)}><Icon icon={X} size={16} /></button></div>}
      <div className="content tm-members">
        {list.error && !list.data ? <p className="tm-note" role="alert">{list.error}</p> : !list.data ? <p className="tm-note">Reading the members…</p> : (
          <table className="grid tall">
            <thead><tr><th className="tm-name-col">Name</th><th>Role</th><th className="tm-computers">Computers</th><th className="tm-joined">Joined</th><th className="num" aria-label="Actions" /></tr></thead>
            <tbody>
              {group("Members", people.length)}
              {people.map(row)}
              {viewers.length > 0 && group("Viewers", viewers.length)}
              {viewers.map(row)}
              {admin && waiting.length > 0 && group("Invites", waiting.length)}
              {admin && waiting.map(inviteRow)}
            </tbody>
          </table>
        )}
        {onlyYou && admin && (
          <div className="tm-pad"><p className="muted">{ONLY_YOU}</p>
            <button type="button" className="btn primary" onClick={() => setOpen({ kind: "invite" })}><Icon icon={UserPlus} size={16} />Invite</button></div>
        )}
      </div>
      {list.data && (
        <div className="tablefoot">
          {admin ? <span>{seatsLine(w, all)}</span> : <span>{ONLY_ADMINS(andNames(admins.map((m) => m.name)))}</span>}
          {w.role === "owner" && <a className="link" href={wsHref(w.id, "plan")}>Plan and seats</a>}
        </div>
      )}
      {open?.kind === "invite" && list.data && (
        <InviteAsk d={d} w={w} list={all} onCancel={() => setOpen(null)} onSent={done} />
      )}
      {open?.kind === "role" && (
        <RoleAsk d={d} w={w} m={open.m} role={open.role} onCancel={() => setOpen(null)} onDone={done} />
      )}
      {open?.kind === "remove" && (
        <RemoveAsk d={d} w={w} m={open.m} others={people.filter((x) => x.memberId !== open.m.memberId)} onCancel={() => setOpen(null)} onDone={done} />
      )}
      {open?.kind === "leave" && you && (
        <LeaveAsk d={d} w={w} onCancel={() => setOpen(null)} onOnlyOwner={() => setOpen({ kind: "onlyOwner" })} />
      )}
      {open?.kind === "onlyOwner" && <OnlyOwnerAsk w={w} onClose={() => setOpen(null)} />}
    </>
  );
}

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

/** Invite people (TW10 to TW12): emails as chips, a role, what it costs in seats, the audit log's line; one invite per
 *  email, and each refusal in the server's words. */
export function InviteAsk({ d, w, list, onCancel, onSent }: { d: WebDevice; w: Workspace; list: Member[]; onCancel: () => void; onSent: () => void }) {
  const [emails, setEmails] = useState<string[]>([]);
  const [text, setText] = useState("");
  const [role, setRoleOf] = useState<"member" | "admin" | "viewer">("member");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [fieldErr, setFieldErr] = useState<string | null>(null);
  const { used, viewers } = seatsOf(list);
  const left = Math.max(0, w.seats - used);
  const all = text.trim() ? [...emails, text.trim()] : emails;
  const n = all.length;
  const short = role !== "viewer" ? n > left : n > FREE_VIEWERS - viewers;
  const add = (raw: string) => {
    const parts = raw.split(/[\s,;]+/).map((s) => s.trim()).filter(Boolean);
    const bad = parts.find((p) => !EMAIL.test(p));
    if (bad) { setFieldErr(`${bad} isn't an email address.`); return false; }
    setFieldErr(null);
    setEmails((e) => [...e, ...parts.filter((p) => !e.includes(p))]);
    setText("");
    return true;
  };
  const send = async () => {
    if (text.trim() && !add(text)) return;
    const to = text.trim() ? [...emails, ...text.split(/[\s,;]+/).filter(Boolean)] : emails;
    if (to.length === 0) { setFieldErr("Add an email."); return; }
    setBusy(true);
    setErr(null);
    const failed: string[] = [];
    const sent: string[] = [];
    for (const email of to) {
      try { await sendInvite(d, w.id, email, role); sent.push(email); } catch (e) { failed.push(message(e)); }
    }
    setBusy(false);
    setEmails(to.filter((e) => !sent.includes(e)));
    if (failed.length === 0) { onSent(); return; }
    setErr(failed.join(" "));
  };
  const seatsNote = role === "viewer" ? viewersLeft(Math.max(0, FREE_VIEWERS - viewers)) : seatsUse(n || 1, left);
  return (
    <Ask title={INVITE_TITLE(w.name)} onCancel={onCancel} wide first=".tm-emails input">
      <div className="fld">
        <label htmlFor="tm-emails">Emails</label>
        <div className={`input tm-emails${fieldErr ? " bad" : ""}`} onClick={(e) => (e.currentTarget.querySelector("input") as HTMLInputElement | null)?.focus()}>
          {emails.map((e) => (
            <span key={e} className="label-pill">{e}
              <button type="button" className="tm-chip-x" aria-label={`Take out ${e}`} onClick={() => setEmails((l) => l.filter((x) => x !== e))}><Icon icon={X} size={16} /></button>
            </span>
          ))}
          <input id="tm-emails" type="email" value={text} placeholder={emails.length ? "" : "Add an email"} autoComplete="off" aria-describedby="tm-emails-n"
            aria-invalid={fieldErr ? true : undefined}
            onChange={(e) => { setText(e.target.value); setFieldErr(null); }}
            onBlur={() => { if (text.trim()) add(text); }}
            onKeyDown={(e) => {
              if ((e.key === "Enter" || e.key === "," || e.key === " ") && text.trim()) { e.preventDefault(); add(text); }
              else if (e.key === "Backspace" && !text && emails.length) setEmails((l) => l.slice(0, -1));
            }} />
        </div>
        {fieldErr ? <span id="tm-emails-n" className="error" role="alert">{fieldErr}</span> : <span id="tm-emails-n" className="hint">{EMAILS_HINT}</span>}
      </div>
      <div className="fld" role="radiogroup" aria-labelledby="tm-role-l">
        <span id="tm-role-l" className="lab">Role</span>
        <div className="role-opts">
          {(["member", "admin", "viewer"] as const).map((r) => (
            <label key={r} className={`role-opt${role === r ? " on" : ""}`}>
              <input type="radio" name="tm-role" value={r} checked={role === r} onChange={() => setRoleOf(r)} />
              <span><b>{ROLE_NAMES[r]}</b><span>{INVITE_ROLE_TEXT[r]}</span></span>
            </label>
          ))}
        </div>
      </div>
      {short && role !== "viewer" ? <p className="error-line" role="alert">{noSeats(Math.max(n, 1), left)}</p> : <p className="note">{seatsNote}</p>}
      <p className="note">{AUDIT_NOTE(w.name)}</p>
      {err && <p className="error-line" role="alert">{err}</p>}
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        {short && role !== "viewer" && w.role === "owner" && <a className="btn" href={wsHref(w.id, "plan")} onClick={onCancel}>Plan and seats</a>}
        <button type="button" className="btn primary" disabled={busy || short || !!fieldErr} aria-busy={busy || undefined} onClick={() => { void send(); }}>
          <Icon icon={Plus} size={16} />{n > 1 ? `Send ${n} invites` : "Send invite"}</button>
      </div>
    </Ask>
  );
}

/** The server's refusal of a code: shown under the code. Other refusals show under the dialog's text. */
const codeRefused = (e: unknown) => (e as { code?: string | null })?.code === "code_required";

/** Change a role, with the code (TW13, TW14). */
function RoleAsk({ d, w, m, role, onCancel, onDone }: { d: WebDevice; w: Workspace; m: Member; role: WorkspaceRole; onCancel: () => void; onDone: () => void }) {
  const [code, setCode] = useState("");
  const [bad, setBad] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const go = () => {
    if (code.length !== 6 || busy) return;
    setBusy(true);
    setBad(null);
    setErr(null);
    setRole(d, w.id, m.memberId, role, code).then(onDone, (e) => { if (codeRefused(e)) { setBad(message(e)); setCode(""); } else setErr(message(e)); })
      .finally(() => setBusy(false));
  };
  return (
    <Ask title={roleAsk(m.name, role)} onCancel={onCancel}>
      <p>{roleWhy(m.name, role, m.role)}</p>
      <CodeField value={code} onChange={(v) => { setCode(v); if (v) setBad(null); }} hint={CODE_ROLE} bad={bad} onDone={go} />
      {err && <p className="error-line" role="alert">{err}</p>}
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        <button type="button" className="btn primary" disabled={code.length !== 6 || busy} aria-busy={busy || undefined} onClick={go}>Change role</button>
      </div>
    </Ask>
  );
}

/** Remove a member, with what happens to their cards and the code (TW15, TW16). */
function RemoveAsk({ d, w, m, others, onCancel, onDone }: { d: WebDevice; w: Workspace; m: Member; others: Member[]; onCancel: () => void; onDone: () => void }) {
  const [give, setGive] = useState(others.length > 0);
  const [to, setTo] = useState(others.find((x) => x.memberId === w.memberId)?.memberId ?? others[0]?.memberId ?? "");
  const [code, setCode] = useState("");
  const [bad, setBad] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const toName = others.find((x) => x.memberId === to)?.name ?? "";
  const go = () => {
    if (code.length !== 6 || busy) return;
    setBusy(true);
    setBad(null);
    setErr(null);
    removeMember(d, w.id, m.memberId, code, give ? to : null).then(onDone, (e) => { if (codeRefused(e)) { setBad(message(e)); setCode(""); } else setErr(message(e)); })
      .finally(() => setBusy(false));
  };
  return (
    <Ask title={removeTitle(m.name, w.name)} onCancel={onCancel} wide danger>
      <ul className="what">{removeWhat(m.name, w.name).map((t) => <li key={t}>{t}</li>)}</ul>
      <div className="fld" role="radiogroup" aria-labelledby="tm-cards-l">
        <span id="tm-cards-l" className="lab">{cardsOf(m.name)}</span>
        <div className="role-opts">
          {others.length > 0 && (
            <label className={`role-opt${give ? " on" : ""}`}>
              <input type="radio" name="tm-cards" checked={give} onChange={() => setGive(true)} />
              <span><b>{giveTo}{" "}
                <select className="select tm-to" aria-label="Give them to" value={to} onChange={(e) => { setTo(e.target.value); setGive(true); }}>
                  {others.map((x) => <option key={x.memberId} value={x.memberId}>{x.name}</option>)}
                </select></b>
                <span>{giveText(toName)}</span></span>
            </label>
          )}
          <label className={`role-opt${!give ? " on" : ""}`}>
            <input type="radio" name="tm-cards" checked={!give} onChange={() => setGive(false)} />
            <span><b>{KEEP_ASSIGNED}</b><span>{keepAssignedText(m.name)}</span></span>
          </label>
        </div>
      </div>
      <CodeField value={code} onChange={(v) => { setCode(v); if (v) setBad(null); }} hint={CODE_REMOVE} bad={bad} onDone={go} />
      {err && <p className="error-line" role="alert">{err}</p>}
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        <button type="button" className="btn danger" disabled={code.length !== 6 || busy} aria-busy={busy || undefined} onClick={go}>{removeButton(m.name)}</button>
      </div>
    </Ask>
  );
}

/** Leave the workspace (TW17): no code. Its one refusal here, `422 invalid`, is for the last owner: the only owner's ask. */
export function LeaveAsk({ d, w, onCancel, onOnlyOwner, onLeft }: { d: WebDevice; w: Workspace; onCancel: () => void; onOnlyOwner: () => void; onLeft?: () => void }) {
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const go = () => {
    setBusy(true);
    setErr(null);
    leave(d, w.id, w.memberId).then(() => {
      void refreshWorkspaces();
      if (onLeft) onLeft(); else location.hash = "#/account";
    }, (e) => {
      if ((e as { code?: string }).code === "invalid") onOnlyOwner(); else setErr(message(e));
    }).finally(() => setBusy(false));
  };
  return (
    <Ask title={leaveTitle(w.name)} onCancel={onCancel} danger>
      <p>{LEAVE_TEXT}</p>
      {err && <p className="error-line" role="alert">{err}</p>}
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        <button type="button" className="btn danger" disabled={busy} aria-busy={busy || undefined} onClick={go}>Leave {w.name}</button>
      </div>
    </Ask>
  );
}

/** You're the only owner (TW18): leave refused, and the two ways out. */
export function OnlyOwnerAsk({ w, onClose }: { w: Workspace; onClose: () => void }) {
  return (
    <Ask title={onlyOwnerTitle(w.name)} onCancel={onClose}>
      <p>{onlyOwnerText(w.name)}</p>
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onClose}>Close</button>
        <a className="btn" href={wsHref(w.id, "members")} onClick={onClose}>Members</a>
      </div>
    </Ask>
  );
}
