// HT-137, HT-186: the check of a workspace's audit log in this browser, as hersir-cloud's PROTOCOL.md has it (*The audit
// log*, *The chain* and *Checking it*):
//
// 1. Each event's hash is SHA-256 over the hash before it and the event's canonical JSON, one chain per workspace:
//    hash_n = hex(SHA-256(UTF-8(hash_{n-1} + canonical(E_n)))), hash_0 = 64 zeros, where E_n has exactly the keys at,
//    details, device_id, id, kind, member_id, seq, target_id, target_type and workspace_id: ids, never the names, nor the IP
//    address. Canonical JSON: every object's keys sorted, no white space.
// 2. After a year the oldest events go. The log then comes with a `checkpoint { seq, hash }`: the last event deleted, which
//    the first one left (seq + 1) chains on from.
// 3. A head `{ day, seq, hash, sig }` is the chain's end at the end of a day (UTC), signed the night after: `sig` is Ed25519
//    over the canonical JSON of `{ workspace, day, seq, hash }`. Hersir Cloud never sends its public key: a build has it
//    (`VITE_HERSIR_AUDIT_KEY`, the base64 that `php artisan hersir:audit-key` prints). A build without it checks the events
//    and the heads kept here, and says that it can't check the signatures.
// 4. This browser keeps the heads it checked (localStorage `hersir-audit-heads`, per workspace). A history Hersir Cloud
//    changed no longer leads to a head kept here, or a head's signature doesn't hold: the check fails, and says since
//    when ("Yotech's audit log changed after this browser saw it on 12 Dec: events before 12 Dec 18:00 aren't what they
//    were").
import type { AuditCheckpoint, AuditEvent, AuditHead } from "./api";

/** Where this browser keeps the heads it checked, per workspace: { [workspace]: { heads: [{ day, seq, hash, seen }] } }. */
export const HEADS_KEY = "hersir-audit-heads";
/** The hash before the first event. */
export const GENESIS = "0".repeat(64);
/** Hersir Cloud's public key for the heads (base64 of 32 bytes), when this build has it. */
export const AUDIT_PUBLIC_KEY: string = (import.meta.env?.VITE_HERSIR_AUDIT_KEY ?? "").trim();
/** Hersir Cloud deletes an event once it is a year old (365 days). A day less, for a head's day against its event's time. */
const YEAR = 364 * 24 * 60 * 60 * 1000;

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
export function hashed(workspace: string, e: AuditEvent): Record<string, unknown> {
  return {
    at: e.at, details: e.details ?? {}, device_id: e.device?.device_id ?? null, id: e.id, kind: e.kind, member_id: e.member?.member_id ?? null,
    seq: e.seq, target_id: e.target_id ?? null, target_type: e.target_type ?? null, workspace_id: workspace,
  };
}

const hex = (b: ArrayBuffer) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
const utf8 = (s: string) => new TextEncoder().encode(s);

export async function sha256hex(s: string): Promise<string> {
  return hex(await crypto.subtle.digest("SHA-256", utf8(s)));
}

/** An event's hash, from the hash before it. */
export const eventHash = (prev: string, workspace: string, e: AuditEvent): Promise<string> => sha256hex(prev + canonical(hashed(workspace, e)));

function unbase64(s: string): Uint8Array | null {
  try {
    const t = s.replace(/-/g, "+").replace(/_/g, "/");
    const bin = atob(t + "=".repeat((4 - (t.length % 4)) % 4));
    return Uint8Array.from(bin, (c) => c.charCodeAt(0));
  } catch {
    return null;
  }
}

/** The key as WebCrypto takes it; null for none, one that isn't 32 bytes, or a browser without Ed25519. */
async function verifyKey(key: string): Promise<CryptoKey | null> {
  const pub = unbase64(key);
  if (!pub || pub.length !== 32) return null;
  return crypto.subtle.importKey("raw", pub as BufferSource, { name: "Ed25519" }, false, ["verify"]).catch(() => null);
}

async function signedWith(k: CryptoKey, workspace: string, head: AuditHead): Promise<boolean> {
  const sig = unbase64(head.sig);
  if (!sig || sig.length !== 64) return false;
  const msg = canonical({ workspace, day: head.day, seq: head.seq, hash: head.hash });
  return crypto.subtle.verify({ name: "Ed25519" }, k, sig as BufferSource, utf8(msg) as BufferSource).catch(() => false);
}

/** Whether `head` is signed for `workspace` with `key` (base64 of the 32-byte Ed25519 public key). */
export async function headSigned(workspace: string, head: AuditHead, key: string): Promise<boolean> {
  const k = await verifyKey(key);
  return !!k && signedWith(k, workspace, head);
}

/** A head this browser checked: and when it first saw it (ms). */
export type KeptHead = { day: string; seq: number; hash: string; seen: number };
type Kept = { heads: KeptHead[] };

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
  return { heads: Array.isArray(k?.heads) ? k.heads : [] };
}

function keep(workspace: string, kept: Kept) {
  try {
    const all = readAll();
    all[workspace] = kept;
    localStorage.setItem(HEADS_KEY, JSON.stringify(all));
  } catch { /* storage full or off: the check runs again next time */ }
}

/** What the check found. `ok`: every event leads to every head. `signed`: each head's signature was checked too (not when
 *  this build has no key, or the browser can't check Ed25519). `upTo`: the newest head checked (its seq, and the time of its
 *  event). `brokenSince`: when this browser first saw the head that no longer holds, and `before` the time of the event at
 *  that head; `why` says it for the details. */
export type Check =
  | { ok: true; signed: boolean; upTo: { seq: number; at: number | null } | null }
  | { ok: false; brokenSince: number | null; before: number | null; why: string };

/** Checks the chain of `events` (every event left, any order) from `checkpoint` (null: from the first event) against `heads`
 *  and the heads kept here, and keeps the new ones once it holds. `now`: when this browser sees them. */
export async function checkChain(
  workspace: string, events: AuditEvent[], heads: AuditHead[], checkpoint: AuditCheckpoint | null = null,
  { now = Date.now(), key = AUDIT_PUBLIC_KEY }: { now?: number; key?: string } = {},
): Promise<Check> {
  const kept = keptOf(workspace);
  const start = checkpoint ?? { seq: 0, hash: GENESIS };
  // an event the server deleted while the pages were read is before the checkpoint: no longer part of the chain
  const sorted = events.filter((e) => e.seq > start.seq).sort((a, b) => a.seq - b.seq);
  const last = sorted[sorted.length - 1]?.seq ?? start.seq;
  const at = new Map<number, number>(events.map((e) => [e.seq, e.at]));
  // the chain from the start: each event's own hash recomputed
  const chain = new Map<number, string>([[start.seq, start.hash]]);
  let prev = start.hash;
  let brokenAt: AuditEvent | null = null;
  for (let i = 0; i < sorted.length; i++) {
    const e = sorted[i];
    if (e.seq !== start.seq + i + 1) { brokenAt ??= e; break; }
    const h = await eventHash(prev, workspace, e);
    chain.set(e.seq, h);
    if (h !== e.hash) brokenAt ??= e;
    prev = h;
  }
  const failed = (head: { seq: number } | null, why: string): Check => {
    const firstKept = kept.heads.filter((k) => !head || k.seq >= head.seq).sort((a, b) => a.seen - b.seen)[0] ?? kept.heads[0];
    return { ok: false, brokenSince: firstKept?.seen ?? null, before: head ? at.get(head.seq) ?? null : brokenAt?.at ?? null, why };
  };
  const k = key ? await verifyKey(key) : null;
  if (k) {
    for (const h of heads) if (!(await signedWith(k, workspace, h))) return failed(h, `The head of ${h.day} isn't signed by Hersir Cloud.`);
  }
  // every head, kept or new, must be where the chain leads
  const all: { day: string; seq: number; hash: string }[] = [...kept.heads, ...heads];
  for (const h of all.sort((a, b) => a.seq - b.seq)) {
    if (h.seq < start.seq) {
      // deleted with the events before it, which only events over a year old are
      if (Date.parse(h.day) > now - YEAR) return failed(h, `The log starts after event ${start.seq}, but the head of ${h.day} is less than a year old.`);
      continue;
    }
    const mine = chain.get(h.seq);
    if (mine === undefined) {
      // after a gap: the gap is what's wrong (below); past the newest event: the log lost its end
      if (h.seq > last) return failed(h, `The head of ${h.day} names event ${h.seq}, which isn't in the log.`);
      continue;
    }
    if (mine !== h.hash) return failed(h, `Event ${h.seq} doesn't lead to the head of ${h.day}.`);
  }
  if (brokenAt) {
    const e = brokenAt;
    return failed(kept.heads.find((x) => x.seq >= e.seq) ?? { seq: e.seq }, `Event ${e.seq} isn't what its hash says.`);
  }
  // it holds: the new heads are kept
  const known = new Set(kept.heads.map((x) => `${x.day}:${x.seq}:${x.hash}`));
  const added = heads.filter((h) => !known.has(`${h.day}:${h.seq}:${h.hash}`)).map((h) => ({ day: h.day, seq: h.seq, hash: h.hash, seen: now }));
  const next = [...kept.heads, ...added].sort((a, b) => a.seq - b.seq).slice(-60);
  if (added.length) keep(workspace, { heads: next });
  const newest = next[next.length - 1];
  return { ok: true, signed: !!k, upTo: newest ? { seq: newest.seq, at: at.get(newest.seq) ?? null } : null };
}
