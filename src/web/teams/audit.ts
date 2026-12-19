// HT-137: the check of a workspace's audit log in this browser (research 3.5, *Tamper evidence*; HC-a's chain):
//
// 1. Each event's hash is SHA-256 over the hash before it and the event's canonical JSON, one chain per workspace:
//    hash_n = hex(SHA-256(UTF-8(hash_{n-1} + canonical(E_n)))), hash_0 = 64 zeros, where E_n has exactly the keys seq, at,
//    member, device, kind, target_type, target_id and details (null when missing); `ip` isn't part of it, as IP addresses
//    are cleared after 30 days. Canonical JSON: every object's keys sorted, no white space.
// 2. A daily head `{ day, seq, hash, sig, key }` is signed with Hersir Cloud's `hersir:audit-key` (Ed25519): `sig` over the
//    canonical JSON of `{ workspace, day, seq, hash }`, `key` its public key (base64). The key comes with the heads; this
//    browser keeps the first one it saw for a workspace, and a build that knows HC-a's key (`VITE_HERSIR_AUDIT_KEY`)
//    takes no other.
// 3. This browser keeps the heads it checked (localStorage `hersir-audit-heads`, per workspace). A history Hersir Cloud
//    changed no longer leads to a head kept here, or a head's signature doesn't hold: the check fails, and says since
//    when ("Yotech's audit log changed after this browser saw it on 12 Dec: events before 12 Dec 18:00 aren't what they
//    were").
import type { AuditEvent, AuditHead } from "./api";

/** Where this browser keeps the heads it checked, per workspace: { [workspace]: { key, heads: [{ day, seq, hash, seen }] } }. */
export const HEADS_KEY = "hersir-audit-heads";
/** The hash before the first event. */
export const GENESIS = "0".repeat(64);
/** HC-a's public key, once a build knows it (base64); until then the first key a workspace's heads came with. */
const BUILT_IN: string = (import.meta.env?.VITE_HERSIR_AUDIT_KEY ?? "").trim();

/** JSON with every object's keys sorted and no white space. */
export function canonical(v: unknown): string {
  if (v === null || v === undefined) return "null";
  if (Array.isArray(v)) return `[${v.map(canonical).join(",")}]`;
  if (typeof v === "object") {
    const o = v as Record<string, unknown>;
    return `{${Object.keys(o).filter((k) => o[k] !== undefined).sort().map((k) => `${JSON.stringify(k)}:${canonical(o[k])}`).join(",")}}`;
  }
  return JSON.stringify(v);
}

/** The part of an event its hash covers. */
export function hashed(e: AuditEvent): Record<string, unknown> {
  return {
    seq: e.seq, at: e.at, member: e.member ?? null, device: e.device ?? null, kind: e.kind,
    target_type: e.target_type ?? null, target_id: e.target_id ?? null, details: e.details ?? null,
  };
}

const hex = (b: ArrayBuffer) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
const utf8 = (s: string) => new TextEncoder().encode(s);

export async function sha256hex(s: string): Promise<string> {
  return hex(await crypto.subtle.digest("SHA-256", utf8(s)));
}

/** An event's hash, from the hash before it. */
export const eventHash = (prev: string, e: AuditEvent): Promise<string> => sha256hex(prev + canonical(hashed(e)));

function unbase64(s: string): Uint8Array | null {
  try {
    const t = s.replace(/-/g, "+").replace(/_/g, "/");
    const bin = atob(t + "=".repeat((4 - (t.length % 4)) % 4));
    return Uint8Array.from(bin, (c) => c.charCodeAt(0));
  } catch {
    return null;
  }
}

/** Whether `head` is signed for `workspace` with `key` (base64 of the 32-byte Ed25519 public key). */
export async function headSigned(workspace: string, head: AuditHead, key: string): Promise<boolean> {
  const pub = unbase64(key);
  const sig = unbase64(head.sig);
  if (!pub || pub.length !== 32 || !sig || sig.length !== 64) return false;
  try {
    const k = await crypto.subtle.importKey("raw", pub as BufferSource, { name: "Ed25519" }, false, ["verify"]);
    const msg = canonical({ workspace, day: head.day, seq: head.seq, hash: head.hash });
    return await crypto.subtle.verify({ name: "Ed25519" }, k, sig as BufferSource, utf8(msg) as BufferSource);
  } catch {
    return false;
  }
}

/** A head this browser checked: and when it first saw it (ms). */
export type KeptHead = { day: string; seq: number; hash: string; seen: number };
type Kept = { key: string | null; heads: KeptHead[] };

function readAll(): Record<string, Kept> {
  try {
    const all = JSON.parse(localStorage.getItem(HEADS_KEY) ?? "{}") as Record<string, Kept>;
    return all && typeof all === "object" ? all : {};
  } catch {
    return {};
  }
}

export function keptOf(workspace: string): Kept {
  const k = readAll()[workspace];
  return { key: typeof k?.key === "string" ? k.key : null, heads: Array.isArray(k?.heads) ? k.heads : [] };
}

function keep(workspace: string, kept: Kept) {
  try {
    const all = readAll();
    all[workspace] = kept;
    localStorage.setItem(HEADS_KEY, JSON.stringify(all));
  } catch { /* storage full or off: the check runs again next time */ }
}

/** What the check found. `ok`: every event leads to every head, each signed. `upTo`: the newest head checked (its seq, and
 *  the time of its event). `brokenSince`: when this browser first saw the head that no longer holds, and `before` the time of
 *  the event at that head; `why` says it for the details. */
export type Check =
  | { ok: true; upTo: { seq: number; at: number | null } | null }
  | { ok: false; brokenSince: number | null; before: number | null; why: string };

/** Checks the chain of `events` (every event from seq 1, any order) against `heads` (signed) and the heads kept here, and
 *  keeps the new ones once it holds. `now`: when this browser sees them. */
export async function checkChain(workspace: string, events: AuditEvent[], heads: AuditHead[], now = Date.now()): Promise<Check> {
  const sorted = [...events].sort((a, b) => a.seq - b.seq);
  const kept = keptOf(workspace);
  const at = new Map<number, AuditEvent>();
  // the chain from the start: each event's own hash recomputed
  const chain = new Map<number, string>();
  let prev = GENESIS;
  let brokenAt: AuditEvent | null = null;
  for (let i = 0; i < sorted.length; i++) {
    const e = sorted[i];
    at.set(e.seq, e);
    if (e.seq !== i + 1) { brokenAt ??= e; break; }
    const h = await eventHash(prev, e);
    chain.set(e.seq, h);
    if (h !== e.hash) brokenAt ??= e;
    prev = h;
  }
  const failed = (head: { seq: number; seen?: number } | null, why: string): Check => {
    const firstKept = kept.heads.filter((k) => !head || k.seq >= head.seq).sort((a, b) => a.seen - b.seen)[0] ?? kept.heads[0];
    return { ok: false, brokenSince: firstKept?.seen ?? null, before: head ? at.get(head.seq)?.when ?? null : brokenAt?.when ?? null, why };
  };
  // the key: HC-a's built in, else the first this browser saw for the workspace
  const key = BUILT_IN || kept.key || heads.find((h) => h.key)?.key || null;
  for (const h of heads) {
    if (!key) return failed(h, "The audit log's heads came without their key.");
    if (h.key && h.key !== key) return failed(h, `The head of ${h.day} is signed with another key.`);
    if (!(await headSigned(workspace, h, key))) return failed(h, `The head of ${h.day} isn't signed by Hersir Cloud.`);
  }
  // every head, kept or new, must be where the chain leads
  const all: { day: string; seq: number; hash: string; seen?: number }[] = [...kept.heads, ...heads];
  for (const h of all.sort((a, b) => a.seq - b.seq)) {
    const mine = chain.get(h.seq);
    if (mine === undefined) {
      // events the page didn't load yet; a head past the newest event is the server's mistake
      if (h.seq > (sorted[sorted.length - 1]?.seq ?? 0)) return failed(h, `The head of ${h.day} names event ${h.seq}, which isn't in the log.`);
      continue;
    }
    if (mine !== h.hash) return failed(h, `Event ${h.seq} doesn't lead to the head of ${h.day}.`);
  }
  if (brokenAt) {
    const e = brokenAt;
    return failed(kept.heads.find((k) => k.seq >= e.seq) ?? { seq: e.seq }, `Event ${e.seq} isn't what its hash says.`);
  }
  // it holds: the new heads are kept, with the key
  const known = new Set(kept.heads.map((k) => `${k.day}:${k.seq}:${k.hash}`));
  const added = heads.filter((h) => !known.has(`${h.day}:${h.seq}:${h.hash}`)).map((h) => ({ day: h.day, seq: h.seq, hash: h.hash, seen: now }));
  const next = [...kept.heads, ...added].sort((a, b) => a.seq - b.seq).slice(-60);
  if (added.length || (key && key !== kept.key)) keep(workspace, { key, heads: next });
  const newest = next[next.length - 1];
  return { ok: true, upTo: newest ? { seq: newest.seq, at: at.get(newest.seq)?.when ?? null } : null };
}
