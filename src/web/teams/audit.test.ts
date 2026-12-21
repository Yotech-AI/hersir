// HT-137 QA: the audit log's check in this browser (teams/audit.ts, research 3.5): every event's hash from the one before,
// the daily heads' Ed25519 signatures over { workspace, day, seq, hash }, and the heads this browser kept (localStorage
// `hersir-audit-heads`). A changed event, a head signed with another key or not signed at all, and a history rewritten
// after this browser saw it: each fails the check. Real keys, made with WebCrypto as the browser has it.
import { beforeEach, describe, expect, it, vi } from "vitest";

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});

const { GENESIS, HEADS_KEY, canonical, checkChain, eventHash, headSigned, keptOf } = await import("./audit");
type AuditEvent = import("./api").AuditEvent;
type AuditHead = import("./api").AuditHead;

const b64 = (b: ArrayBuffer | Uint8Array) => btoa(String.fromCharCode(...new Uint8Array(b)));
const utf8 = (s: string) => new TextEncoder().encode(s);

async function keyPair() {
  const k = await crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"]) as CryptoKeyPair;
  return { priv: k.privateKey, pub: b64(await crypto.subtle.exportKey("raw", k.publicKey)) };
}

async function sign(priv: CryptoKey, ws: string, day: string, seq: number, hash: string, key: string): Promise<AuditHead> {
  const sig = await crypto.subtle.sign({ name: "Ed25519" }, priv, utf8(canonical({ workspace: ws, day, seq, hash })));
  return { day, seq, hash, sig: b64(sig), key };
}

const T0 = Date.UTC(2026, 11, 1, 9);
const raw = (seq: number, kind: string, details: Record<string, unknown> | null = null) => ({
  seq, at: T0 + seq * 60_000, member: { member_id: "m1", name: "Sam" }, device: "PC", kind, target_type: "member",
  target_id: `m${seq}`, details,
});

/** A chain of `n` events, each with its hash, as Hersir Cloud sends them (`at` as it sent it, `when` the page's ms). */
async function chain(n: number): Promise<AuditEvent[]> {
  const out: AuditEvent[] = [];
  let prev = GENESIS;
  for (let i = 1; i <= n; i++) {
    const e = { ...raw(i, i === 1 ? "workspace.created" : "invite.sent", { email: `p${i}@example.com` }), hash: "", when: 0 } as AuditEvent;
    e.when = e.at as number;
    e.hash = await eventHash(prev, e);
    prev = e.hash;
    out.push(e);
  }
  return out;
}

beforeEach(() => { store.clear(); });

describe("the audit chain's hashes", () => {
  it("canonical JSON sorts keys and leaves no spaces, as the fake Hersir Cloud's (fake_workspaces.rs canonical)", () => {
    expect(canonical({ b: 1, a: [null, "x", { d: true, c: 2 }] })).toBe('{"a":[null,"x",{"c":2,"d":true}],"b":1}');
  });

  it("an event's hash is SHA-256 of the hash before it and its canonical part, ip and hash left out (a vector made outside)", async () => {
    const e = {
      seq: 1, at: 1765000000000, member: { member_id: "m1", name: "Sam" }, device: null, kind: "workspace.created",
      target_type: "workspace", target_id: "w1", details: { name: "Yotech" }, hash: "x", ip: "10.0.0.1", when: 1765000000000,
    } as AuditEvent;
    // python3: sha256("0"*64 + '{"at":1765000000000,"details":{"name":"Yotech"},"device":null,"kind":"workspace.created",
    //   "member":{"member_id":"m1","name":"Sam"},"seq":1,"target_id":"w1","target_type":"workspace"}')
    expect(await eventHash(GENESIS, e)).toBe("927bd2917c8cbfc845f04716c4029e98c743aa12e5ca79c1e598041ad0684996");
  });
});

describe("checkChain", () => {
  it("holds when every event leads to a head signed for this workspace, and keeps the head and its key", async () => {
    const k = await keyPair();
    const events = await chain(4);
    const head = await sign(k.priv, "w1", "2026-12-01", 4, events[3].hash, k.pub);
    const r = await checkChain("w1", events.reverse(), [head], 1000);
    expect(r).toEqual({ ok: true, upTo: { seq: 4, at: T0 + 4 * 60_000 } });
    expect(keptOf("w1")).toEqual({ key: k.pub, heads: [{ day: "2026-12-01", seq: 4, hash: head.hash, seen: 1000 }] });
    expect(Object.keys(JSON.parse(store.get(HEADS_KEY)!))).toEqual(["w1"]);
    expect(await headSigned("w1", head, k.pub)).toBe(true);
    // the same head isn't one for another workspace
    expect(await headSigned("w2", head, k.pub)).toBe(false);
  });

  it("a changed event (its details rewritten, its hash left) fails, naming the event", async () => {
    const k = await keyPair();
    const events = await chain(4);
    const head = await sign(k.priv, "w1", "2026-12-01", 4, events[3].hash, k.pub);
    expect((await checkChain("w1", events, [head])).ok).toBe(true);
    events[1] = { ...events[1], details: { email: "p2@example.com", tampered: true } };
    const r = await checkChain("w1", events, [head]);
    expect(r.ok).toBe(false);
    // the chain recomputed from event 2 on no longer reaches the signed head (the head is checked before the events)
    if (!r.ok) expect(r.why).toBe("Event 4 doesn't lead to the head of 2026-12-01.");
    // with no head kept or sent, the event itself is named
    store.clear();
    const r2 = await checkChain("w1", events, []);
    expect(r2.ok).toBe(false);
    if (!r2.ok) expect(r2.why).toBe("Event 2 isn't what its hash says.");
  });

  it("a head that isn't signed by the key, or comes with another key than the one kept, fails", async () => {
    const k = await keyPair();
    const other = await keyPair();
    const events = await chain(3);
    // a signature by another key, sent with the right key
    const forged = { ...(await sign(other.priv, "w1", "2026-12-01", 3, events[2].hash, k.pub)) };
    let r = await checkChain("w1", events, [forged]);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.why).toBe("The head of 2026-12-01 isn't signed by Hersir Cloud.");
    // the browser keeps the first key; a later head with another key is refused
    expect((await checkChain("w1", events, [await sign(k.priv, "w1", "2026-12-01", 3, events[2].hash, k.pub)])).ok).toBe(true);
    r = await checkChain("w1", events, [await sign(other.priv, "w1", "2026-12-02", 3, events[2].hash, other.pub)]);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.why).toBe("The head of 2026-12-02 is signed with another key.");
    // a head with no key at all and none kept
    store.clear();
    const bare: AuditHead = { ...(await sign(k.priv, "w1", "2026-12-01", 3, events[2].hash, k.pub)) };
    delete bare.key;
    r = await checkChain("w1", events, [bare]);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.why).toBe("The audit log's heads came without their key.");
  });

  it("a history rewritten after this browser saw it (every hash made again, a new head signed) no longer leads to the head kept here", async () => {
    const k = await keyPair();
    const events = await chain(3);
    const seen = Date.UTC(2026, 11, 12, 18);
    expect((await checkChain("w1", events, [await sign(k.priv, "w1", "2026-12-01", 3, events[2].hash, k.pub)], seen)).ok).toBe(true);
    // Hersir Cloud rewrites event 2 and makes every hash after it again, then signs a new head for its new end
    const rewritten: AuditEvent[] = [];
    let prev = GENESIS;
    for (const e of events) {
      const x = { ...e, details: e.seq === 2 ? { email: "someone-else@example.com" } : e.details } as AuditEvent;
      x.hash = await eventHash(prev, x);
      prev = x.hash;
      rewritten.push(x);
    }
    const r = await checkChain("w1", rewritten, [await sign(k.priv, "w1", "2026-12-13", 3, rewritten[2].hash, k.pub)], seen + 86_400_000);
    expect(r.ok).toBe(false);
    if (!r.ok) {
      expect(r.why).toBe("Event 3 doesn't lead to the head of 2026-12-01.");
      // since when: the head this browser kept on 12 Dec
      expect(r.brokenSince).toBe(seen);
    }
  });

  it("a head that names an event past the log's end fails", async () => {
    const k = await keyPair();
    const events = await chain(2);
    const r = await checkChain("w1", events, [await sign(k.priv, "w1", "2026-12-01", 5, "f".repeat(64), k.pub)]);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.why).toBe("The head of 2026-12-01 names event 5, which isn't in the log.");
  });
});
