// HT-137 (HT-b): Hersir Cloud's calls for the account page and a workspace's pages on app.hersir.dev, with the web app's own
// token. The contract is hersir-cloud's PROTOCOL.md (*Workspaces*, *Billing*, *The entitlement*); HT-186 made these calls
// read what it says:
//
// - GET /workspaces, POST /workspaces { name }, PATCH /workspaces/{ws} { name }, DELETE /workspaces/{ws} † { code };
// - GET …/members, PATCH …/members/{member_id} † { role, code }, DELETE …/members/{member_id} † { code, reassign_to? } (your
//   own member id: Leave, no code);
// - POST …/invites { email, role }, GET …/invites, DELETE …/invites/{id}, POST /invites/accept { token };
// - GET …/audit?before=<seq>&limit=100, POST …/audit/export † { from, to, code } → CSV, GET …/audit/heads?since=<day>;
// - POST /billing/checkout and /billing/portal → { url }: the account's own plan, or a workspace's with { workspace_id, seats };
// - and the account's own: GET /me/entitlements (the plan), GET /devices, PUT /devices/me { name }, DELETE /devices/{id}.
//
// † needs the authenticator's code: a wrong or missing one is `403 code_required`, and its sentence shows as the server
// wrote it; a code works once, also when the call then fails. Every refusal is a CloudError with the server's code and
// sentence (errors.ts): `404 not_found` for an invite that doesn't work (never which way), `402 plan_required` without a
// free seat, with 10 viewers or while the workspace is read-only, `422 invalid` for the last owner.
import { CloudError, refusalOf } from "../errors";
import type { WebDevice } from "../device";

export type WorkspaceRole = "owner" | "admin" | "member" | "viewer";
/** The account's own plan's state: none yet, active, Stripe retrying a failed payment, or ended. */
export type PlanStatus = "none" | "active" | "past_due" | "lapsed";
/** A workspace's plan's state. Hersir Cloud says `active` without any plan too, with 0 seats: that is `none` here. `read_only`:
 *  the plan ended less than 60 days ago; `lapsed`: longer ago, so its shared projects are deleted there. A failed payment
 *  isn't in it (still `active`): the entitlement tells it (`teamPastDue`). */
export type WorkspaceStatus = "none" | "active" | "read_only" | "lapsed";

/** One of the account's workspaces (`GET /workspaces`). */
export type Workspace = { id: string; name: string; role: WorkspaceRole; memberId: string; seats: number; status: WorkspaceStatus };
export type MemberDevice = { name: string; lastSeenAt: number | null };
export type Member = { memberId: string; name: string; email: string; role: WorkspaceRole; joinedAt: number | null; devices: MemberDevice[] };
/** An invite that waits (`GET …/invites` lists no other). */
export type Invite = { id: string; email: string; role: WorkspaceRole; expiresAt: number; createdAt: number | null; invitedBy: string | null };
/** One event of the audit log, as Hersir Cloud sends it: `member` null is Hersir Cloud itself, `device` the computer or
 *  browser it came from. The names aren't part of its hash, nor is the IP address, which only the export has. */
export type AuditEvent = {
  seq: number; id: string; at: number; member: { member_id: string; name: string | null } | null;
  device: { device_id: string; name: string | null } | null; kind: string; target_type: string | null; target_id: string | null;
  details: Record<string, unknown>; hash: string;
};
/** The audit log's end of a day (UTC), signed by Hersir Cloud the night after. */
export type AuditHead = { day: string; seq: number; hash: string; sig: string };
/** Where the log was cut once events were over a year old: the last deleted event, which the first one left chains on from. */
export type AuditCheckpoint = { seq: number; hash: string };
/** The account's own plan, from its entitlement. `validUntil`: when a cancelled plan ends, or when an ended one ended. */
export type Personal = { plan: string; status: PlanStatus; validUntil: number | null; readOnlyUntil: number | null };
/** One of the account's devices (`GET /devices`). */
export type AccountDevice = { id: string; name: string; kind: string; online: boolean; lastSeenAt: number | null; removed: boolean };

const ROLES: readonly WorkspaceRole[] = ["owner", "admin", "member", "viewer"];
const role = (r: unknown): WorkspaceRole => (ROLES.includes(r as WorkspaceRole) ? r as WorkspaceRole : "viewer");
const PLAN_STATUS: readonly PlanStatus[] = ["none", "active", "past_due", "lapsed"];
const planStatus = (s: unknown): PlanStatus => (PLAN_STATUS.includes(s as PlanStatus) ? s as PlanStatus : "none");
const workspaceStatus = (s: unknown, seats: number): WorkspaceStatus =>
  (s === "read_only" || s === "lapsed" ? s : s === "active" && seats > 0 ? "active" : "none");
const str = (v: unknown): string => (typeof v === "string" ? v : "");
/** A time as Unix ms: a number, or an ISO 8601 string. */
export const ms = (v: unknown): number | null => {
  if (typeof v === "number" && Number.isFinite(v)) return v;
  if (typeof v === "string" && v) { const t = Date.parse(v); return Number.isNaN(t) ? null : t; }
  return null;
};

/** A call to Hersir Cloud with this device's token: the answer's JSON (null when empty), or its text with `text`. */
export async function request(d: WebDevice, method: string, path: string, body?: unknown, text = false): Promise<unknown> {
  const r = await fetch(`${d.server}/api/v1${path}`, {
    method,
    headers: { Authorization: `Bearer ${d.token}`, Accept: text ? "text/csv, application/json" : "application/json",
      ...(body !== undefined ? { "Content-Type": "application/json" } : {}) },
    body: body !== undefined ? JSON.stringify(body) : undefined,
    credentials: "omit",
    cache: "no-store",
  }).catch(() => null);
  if (!r) throw new CloudError("Hersir Cloud can't be reached. Check this browser's connection.", 0, "offline");
  const raw = await r.text();
  let doc: unknown = null;
  try { doc = raw.trim() ? JSON.parse(raw) : null; } catch { /* not JSON */ }
  if (!r.ok) {
    const { code, message } = refusalOf(doc);
    throw new CloudError(message || `Hersir Cloud answered ${r.status} to ${method} ${path}.`, r.status, code);
  }
  return text ? raw : doc;
}

const ws = (id: string) => `/workspaces/${encodeURIComponent(id)}`;

export function toWorkspace(x: unknown): Workspace | null {
  const o = (x ?? {}) as Record<string, unknown>;
  if (typeof o.id !== "string" || !o.id) return null;
  const seats = Number(o.seats) || 0;
  return { id: o.id, name: str(o.name) || "Workspace", role: role(o.role), memberId: str(o.member_id), seats, status: workspaceStatus(o.status, seats) };
}

export async function workspaces(d: WebDevice): Promise<Workspace[]> {
  const list = await request(d, "GET", "/workspaces");
  return Array.isArray(list) ? list.map(toWorkspace).filter((w): w is Workspace => !!w) : [];
}

export async function makeWorkspace(d: WebDevice, name: string): Promise<Workspace> {
  const w = toWorkspace(await request(d, "POST", "/workspaces", { name }));
  if (!w) throw new Error("Hersir Cloud didn't answer with the workspace.");
  return w;
}

export const renameWorkspace = (d: WebDevice, id: string, name: string) => request(d, "PATCH", ws(id), { name });
export const deleteWorkspace = (d: WebDevice, id: string, code: string) => request(d, "DELETE", ws(id), { code });

export async function members(d: WebDevice, id: string): Promise<Member[]> {
  const list = await request(d, "GET", `${ws(id)}/members`);
  if (!Array.isArray(list)) return [];
  return list.map((x) => {
    const o = (x ?? {}) as Record<string, unknown>;
    const devices = Array.isArray(o.devices) ? o.devices.map((v) => {
      const dv = (v ?? {}) as Record<string, unknown>;
      return { name: str(dv.name), lastSeenAt: ms(dv.last_seen_at) };
    }).filter((v) => v.name) : [];
    return { memberId: str(o.member_id), name: str(o.name) || str(o.email), email: str(o.email), role: role(o.role), joinedAt: ms(o.joined_at), devices };
  }).filter((m) => m.memberId);
}

export const setRole = (d: WebDevice, id: string, memberId: string, r: WorkspaceRole, code: string) =>
  request(d, "PATCH", `${ws(id)}/members/${encodeURIComponent(memberId)}`, { role: r, code });
export const removeMember = (d: WebDevice, id: string, memberId: string, code: string, reassignTo: string | null) =>
  request(d, "DELETE", `${ws(id)}/members/${encodeURIComponent(memberId)}`, { code, ...(reassignTo ? { reassign_to: reassignTo } : {}) });
/** Leave: your own member id, no code (5.3). */
export const leave = (d: WebDevice, id: string, memberId: string) => request(d, "DELETE", `${ws(id)}/members/${encodeURIComponent(memberId)}`, {});

function toInvite(x: unknown): Invite | null {
  const o = (x ?? {}) as Record<string, unknown>;
  if (typeof o.id !== "string") return null;
  const by = o.invited_by as { name?: unknown } | null | undefined;
  return { id: o.id, email: str(o.email), role: role(o.role), expiresAt: ms(o.expires_at) ?? 0, createdAt: ms(o.created_at), invitedBy: str(by?.name) || null };
}

export async function invites(d: WebDevice, id: string): Promise<Invite[]> {
  const list = await request(d, "GET", `${ws(id)}/invites`);
  return Array.isArray(list) ? list.map(toInvite).filter((i): i is Invite => !!i) : [];
}

export async function sendInvite(d: WebDevice, id: string, email: string, r: WorkspaceRole): Promise<Invite | null> {
  return toInvite(await request(d, "POST", `${ws(id)}/invites`, { email, role: r }));
}
export const withdrawInvite = (d: WebDevice, id: string, inviteId: string) => request(d, "DELETE", `${ws(id)}/invites/${encodeURIComponent(inviteId)}`);

export async function acceptInvite(d: WebDevice, token: string): Promise<Workspace> {
  const w = toWorkspace(await request(d, "POST", "/invites/accept", { token }));
  if (!w) throw new Error("Hersir Cloud didn't answer with the workspace.");
  return w;
}

/** A page of the audit log, newest first: the events before `before` (all, from the newest, without). `head`: the latest
 *  signed one; `checkpoint`: where a log older than a year was cut. */
export async function audit(d: WebDevice, id: string, before?: number): Promise<{ events: AuditEvent[]; head: AuditHead | null; checkpoint: AuditCheckpoint | null }> {
  const q = new URLSearchParams({ limit: "100", ...(before ? { before: String(before) } : {}) });
  const r = (await request(d, "GET", `${ws(id)}/audit?${q}`) ?? {}) as { events?: unknown; head?: unknown; checkpoint?: unknown };
  const events = Array.isArray(r.events) ? r.events.filter((e): e is AuditEvent => !!e && typeof (e as AuditEvent).seq === "number") : [];
  return { events, head: toHead(r.head), checkpoint: toCheckpoint(r.checkpoint) };
}

function toCheckpoint(x: unknown): AuditCheckpoint | null {
  const o = (x ?? {}) as Record<string, unknown>;
  return typeof o.seq === "number" && typeof o.hash === "string" ? { seq: o.seq, hash: o.hash } : null;
}

export function toHead(x: unknown): AuditHead | null {
  const o = (x ?? {}) as Record<string, unknown>;
  if (typeof o.day !== "string" || typeof o.seq !== "number" || typeof o.hash !== "string" || typeof o.sig !== "string") return null;
  return { day: o.day, seq: o.seq, hash: o.hash, sig: o.sig };
}

export async function auditHeads(d: WebDevice, id: string, since?: string): Promise<AuditHead[]> {
  const list = await request(d, "GET", `${ws(id)}/audit/heads${since ? `?since=${encodeURIComponent(since)}` : ""}`);
  return Array.isArray(list) ? list.map(toHead).filter((h): h is AuditHead => !!h) : [];
}

/** The audit log from `from` to `to` (YYYY-MM-DD) as CSV. */
export async function exportAudit(d: WebDevice, id: string, from: string, to: string, code: string): Promise<string> {
  return String(await request(d, "POST", `${ws(id)}/audit/export`, { from, to, code }, true) ?? "");
}

/** How often a plan is paid. */
export type Interval = "year" | "month";

/** Stripe Checkout's address: the account's own Hersir Personal, or a workspace's Hersir Team with its seats. How often,
 *  the billing address's country and a business with a VAT number go along, for Checkout to start with. */
export async function checkout(d: WebDevice, body: { workspace_id?: string; seats?: number; interval: Interval; country?: string; business?: boolean }): Promise<string> {
  const r = (await request(d, "POST", "/billing/checkout", body) ?? {}) as { url?: unknown };
  if (typeof r.url !== "string" || !/^https?:\/\//.test(r.url)) throw new Error("Hersir Cloud didn't give Stripe's page.");
  return r.url;
}

/** Stripe's portal: the account's own billing, or a workspace's (the owner whose account pays for it). */
export async function portal(d: WebDevice, workspaceId?: string): Promise<string> {
  const r = (await request(d, "POST", "/billing/portal", workspaceId ? { workspace_id: workspaceId } : undefined) ?? {}) as { url?: unknown };
  if (typeof r.url !== "string" || !/^https?:\/\//.test(r.url)) throw new Error("Hersir Cloud didn't give Stripe's page.");
  return r.url;
}

/** The account's entitlement, from its payload (the signature is the computers' to check): its own plan (`personal`), or
 *  the `team` plan of a workspace it has a seat in, whatever its own is. */
async function entitlement(d: WebDevice): Promise<Personal> {
  const r = (await request(d, "GET", "/me/entitlements") ?? {}) as { payload?: unknown };
  let p: Record<string, unknown> = {};
  try { p = (typeof r.payload === "string" ? JSON.parse(r.payload) ?? {} : {}) as Record<string, unknown>; } catch { /* none */ }
  return { plan: str(p.plan), status: planStatus(p.status), validUntil: ms(p.valid_until), readOnlyUntil: ms(p.read_only_until) };
}

/** What the account has of Hersir Personal. While a seat gives it the Team plan, Hersir Cloud tells that one and not
 *  whether the account pays for a plan of its own as well: `none` here, and Plan and billing says the seat includes it. A
 *  seat that ended ends as Hersir Personal does (`lapsed`, its backups kept 60 days). */
export async function personal(d: WebDevice): Promise<Personal> {
  const e = await entitlement(d);
  if (e.plan !== "team" || e.status === "lapsed") return e;
  return { ...e, status: "none", validUntil: null, readOnlyUntil: null };
}

/** Whether Stripe is retrying a failed payment of the account's workspaces. `GET /workspaces` says `active` meanwhile; the
 *  entitlement gives the best plan of all the account has, so a `team` plan that is `past_due` means every one of them is. */
export async function teamPastDue(d: WebDevice): Promise<boolean> {
  const e = await entitlement(d);
  return e.plan === "team" && e.status === "past_due";
}

export async function accountDevices(d: WebDevice): Promise<AccountDevice[]> {
  const list = await request(d, "GET", "/devices");
  if (!Array.isArray(list)) return [];
  return list.map((x) => {
    const o = (x ?? {}) as Record<string, unknown>;
    return { id: str(o.id).toLowerCase(), name: str(o.name), kind: str(o.kind), online: o.online === true, lastSeenAt: ms(o.last_seen_at),
      removed: !!o.revoked_at };
  }).filter((x) => x.id && !x.removed);
}

export const renameDevice = (d: WebDevice, name: string) => request(d, "PUT", "/devices/me", { name });
export const removeDevice = (d: WebDevice, id: string) => request(d, "DELETE", `/devices/${encodeURIComponent(id)}`, {});
