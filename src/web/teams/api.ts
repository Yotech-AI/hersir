// HT-137 (HT-b): Hersir Cloud's calls for the account page and a workspace's pages on app.hersir.dev, with the web app's own
// token (research 5.3, the contract with HC-a and HC-b, word for word):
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
// wrote it. Every refusal is a CloudError with the server's code and sentence (errors.ts).
import { CloudError, refusalOf } from "../errors";
import type { WebDevice } from "../device";

export type WorkspaceRole = "owner" | "admin" | "member" | "viewer";
/** A plan's state: none yet, active, Stripe retrying a failed payment, or ended. */
export type PlanStatus = "none" | "active" | "past_due" | "lapsed";

/** One of the account's workspaces (`GET /workspaces`). */
export type Workspace = { id: string; name: string; role: WorkspaceRole; memberId: string; seats: number; status: PlanStatus };
export type MemberDevice = { name: string; lastSeenAt: number | null };
export type Member = { memberId: string; name: string; email: string; role: WorkspaceRole; joinedAt: number | null; devices: MemberDevice[] };
export type Invite = { id: string; email: string; role: WorkspaceRole; expiresAt: number; sentAt: number | null; invitedBy: string | null };
/** One event of the audit log: `member` null is Hersir Cloud itself. `ip` isn't part of its hash (cleared after 30 days). */
export type AuditEvent = {
  seq: number; at: number | string; member: { member_id: string; name: string } | null; device: string | null; kind: string;
  target_type: string | null; target_id: string | null; details: Record<string, unknown> | null; hash: string; ip?: string | null;
  /** `at` as Unix ms, for the page; the hash covers `at` as Hersir Cloud sent it. */
  when: number;
};
/** A signed daily head of the audit log: `key` is the public key it is signed with (base64). */
export type AuditHead = { day: string; seq: number; hash: string; sig: string; key?: string };
/** The account's own plan, from its entitlement. `validUntil`: when a cancelled plan ends, or when an ended one ended. */
export type Personal = { plan: string; status: PlanStatus; validUntil: number | null; readOnlyUntil: number | null };
/** One of the account's devices (`GET /devices`). */
export type AccountDevice = { id: string; name: string; kind: string; online: boolean; lastSeenAt: number | null; removed: boolean };

const ROLES: readonly WorkspaceRole[] = ["owner", "admin", "member", "viewer"];
const role = (r: unknown): WorkspaceRole => (ROLES.includes(r as WorkspaceRole) ? r as WorkspaceRole : "viewer");
const status = (s: unknown): PlanStatus => {
  if (s === "active" || s === "trialing") return "active";
  if (s === "past_due") return "past_due";
  if (s === "lapsed" || s === "ended" || s === "canceled" || s === "cancelled" || s === "read_only") return "lapsed";
  return "none";
};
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
    const e = new CloudError(message || `Hersir Cloud answered ${r.status} to ${method} ${path}.`, r.status, code);
    (e as CloudError & { body?: unknown }).body = doc;
    throw e;
  }
  return text ? raw : doc;
}

/** The refusal's own body (`workspace_name`, `inviter` on an invite's), when there is one. */
export const refusalBody = (e: unknown): Record<string, unknown> => {
  const b = (e as { body?: unknown } | null)?.body;
  return b && typeof b === "object" ? b as Record<string, unknown> : {};
};

const ws = (id: string) => `/workspaces/${encodeURIComponent(id)}`;

export function toWorkspace(x: unknown): Workspace | null {
  const o = (x ?? {}) as Record<string, unknown>;
  if (typeof o.id !== "string" || !o.id) return null;
  return { id: o.id, name: str(o.name) || "Workspace", role: role(o.role), memberId: str(o.member_id), seats: Number(o.seats) || 0, status: status(o.status) };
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
  const by = o.invited_by;
  const invitedBy = typeof by === "string" ? by : by && typeof by === "object" ? str((by as Record<string, unknown>).name) || null : null;
  return { id: o.id, email: str(o.email), role: role(o.role), expiresAt: ms(o.expires_at) ?? 0, sentAt: ms(o.sent_at), invitedBy };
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

/** A page of the audit log, newest first: the events before `before` (all, from the newest, without). */
export async function audit(d: WebDevice, id: string, before?: number): Promise<{ events: AuditEvent[]; head: AuditHead | null }> {
  const q = new URLSearchParams({ limit: "100", ...(before ? { before: String(before) } : {}) });
  const r = (await request(d, "GET", `${ws(id)}/audit?${q}`) ?? {}) as { events?: unknown; head?: unknown };
  const events = Array.isArray(r.events) ? r.events.filter((e): e is AuditEvent => !!e && typeof (e as AuditEvent).seq === "number") : [];
  return { events: events.map((e) => ({ ...e, when: ms(e.at) ?? 0 })), head: toHead(r.head) };
}

export function toHead(x: unknown): AuditHead | null {
  const o = (x ?? {}) as Record<string, unknown>;
  if (typeof o.day !== "string" || typeof o.seq !== "number" || typeof o.hash !== "string" || typeof o.sig !== "string") return null;
  return { day: o.day, seq: o.seq, hash: o.hash, sig: o.sig, ...(typeof o.key === "string" ? { key: o.key } : {}) };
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

/** Stripe's portal: the account's own billing, or a workspace's (its owner). */
export async function portal(d: WebDevice, workspaceId?: string): Promise<string> {
  const r = (await request(d, "POST", "/billing/portal", workspaceId ? { workspace_id: workspaceId } : {}) ?? {}) as { url?: unknown };
  if (typeof r.url !== "string" || !/^https?:\/\//.test(r.url)) throw new Error("Hersir Cloud didn't give Stripe's page.");
  return r.url;
}

/** The account's own plan, from its entitlement's payload (the signature is the computers' to check). */
export async function personal(d: WebDevice): Promise<Personal> {
  const r = (await request(d, "GET", "/me/entitlements") ?? {}) as { payload?: unknown };
  let p: Record<string, unknown> = {};
  try { p = typeof r.payload === "string" ? JSON.parse(r.payload) as Record<string, unknown> : (r.payload ?? r) as Record<string, unknown>; } catch { /* none */ }
  return { plan: str(p.plan), status: status(p.status), validUntil: ms(p.valid_until), readOnlyUntil: ms(p.read_only_until) };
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
