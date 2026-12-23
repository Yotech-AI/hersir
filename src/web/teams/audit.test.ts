// HT-137, HT-186 QA: the audit log's check in this browser (teams/audit.ts), as hersir-cloud's PROTOCOL.md has it: every
// event's hash over ids from the one before (or the checkpoint a year-old log was cut at), the daily heads' Ed25519
// signatures over { workspace, day, seq, hash } with the public key this build has, and the heads this browser kept
// (localStorage `hersir-audit-heads`). A changed event, a head signed with another key, and a history rewritten after this
// browser saw it: each fails the check. Without a key the chain is checked and the signatures aren't (`signed: false`).
// `audit.server.json` is a log that a real hersir-cloud wrote and signed (a local one with a test key, HC-29's branch): what
// the server hashes is checked, not only what the fake does. Other keys are made with WebCrypto, as the browser has it.
import { beforeEach, describe, expect, it, vi } from "vitest";
import server from "./audit.server.json";

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});

const { GENESIS, HEADS_KEY, canonical, checkChain, eventHash, hashed, headSigned, keptOf } = await import("./audit");
type AuditEvent = import("./api").AuditEvent;
type AuditHead = import("./api").AuditHead;

const b64 = (b: ArrayBuffer | Uint8Array) => btoa(String.fromCharCode(...new Uint8Array(b)));
const utf8 = (s: string) => new TextEncoder().encode(s);

async function keyPair() {
  const k = await crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"]) as CryptoKeyPair;
  return { priv: k.privateKey, pub: b64(await crypto.subtle.exportKey("raw", k.publicKey)) };
}

async function sign(priv: CryptoKey, ws: string, day: string, seq: number, hash: string): Promise<AuditHead> {
  const sig = await crypto.subtle.sign({ name: "Ed25519" }, priv, utf8(canonical({ workspace: ws, day, seq, hash })));
  return { day, seq, hash, sig: b64(sig) };
}

const T0 = Date.UTC(2026, 11, 1, 9);
const NOW = Date.UTC(2026, 11, 2);
const DAY = 24 * 60 * 60 * 1000;

/** A chain of `n` events of workspace w1, each with its hash, as Hersir Cloud sends them. */
async function chain(n: number, ws = "w1"): Promise<AuditEvent[]> {
  const out: AuditEvent[] = [];
  let prev = GENESIS;
  for (let i = 1; i <= n; i++) {
    const e: AuditEvent = { seq: i, id: `e${i}`, at: T0 + i * 60_000, member: { member_id: "m1", name: "Sam" }, device: { device_id: "d1", name: "PC" },
      kind: i === 1 ? "workspace.created" : "invite.sent", target_type: "invite", target_id: `i${i}`, details: { email: `p${i}@example.com` }, hash: "" };
    e.hash = await eventHash(prev, ws, e);
    prev = e.hash;
    out.push(e);
  }
  return out;
}

/** What failed, or "ok". */
const why = (r: Awaited<ReturnType<typeof checkChain>>) => (r.ok ? "ok" : r.why);

beforeEach(() => { store.clear(); });

describe("the audit chain's hashes", () => {
  it("canonical JSON sorts keys and leaves no spaces, as the fake Hersir Cloud's (fake_workspaces.rs canonical)", () => {
    expect(canonical({ b: 1, a: [null, "x", { d: true, c: 2 }] })).toBe('{"a":[null,"x",{"c":2,"d":true}],"b":1}');
  });

  it("an event's hash is over ids and its workspace, never the names or its own hash (a vector made outside)", async () => {
    const e: AuditEvent = { seq: 1, id: "e1", at: 1765000000000, member: { member_id: "m1", name: "Sam" }, device: { device_id: "d1", name: "PC" },
      kind: "workspace.created", target_type: "workspace", target_id: "w1", details: { name: "Yotech" }, hash: "x" };
    // python3: sha256("0"*64 + '{"at":1765000000000,"details":{"name":"Yotech"},"device_id":"d1","id":"e1","kind":"workspace.created",
    //   "member_id":"m1","seq":1,"target_id":"w1","target_type":"workspace","workspace_id":"w1"}')
    expect(await eventHash(GENESIS, "w1", e)).toBe("8b210d36301287fd158ad8e1e79ffee206608cb8f4a6dcd7b998e4c8bb5abf41");
    const renamed = { ...e, member: { member_id: "m1", name: "Sam Bos" }, device: { device_id: "d1", name: "Laptop" } };
    expect(await eventHash(GENESIS, "w1", renamed)).toBe(await eventHash(GENESIS, "w1", e));
  });

  it("Hersir Cloud itself and an event without a computer are null in it", () => {
    expect(hashed("w1", { seq: 2, id: "e2", at: 5, member: null, device: null, kind: "claim.expired", target_type: null, target_id: null, details: {}, hash: "" }))
      .toEqual({ at: 5, details: {}, device_id: null, id: "e2", kind: "claim.expired", member_id: null, seq: 2, target_id: null, target_type: null, workspace_id: "w1" });
  });
});

describe("a log from the real Hersir Cloud", () => {
  const events = server.events as AuditEvent[];
  const heads = server.heads as AuditHead[];
  const at = events[0]!.at + DAY;
  const run = (e = events, h = heads, key = server.key, ws = server.workspace) => checkChain(ws, e, h, null, { now: at, key });

  it("holds and is signed up to its head", async () => {
    expect(await run()).toEqual({ ok: true, signed: true, upTo: { seq: 9, at: events[0]!.at } });
  });

  it("fails once any event is changed, removed, or read as another workspace's", async () => {
    for (const seq of events.map((e) => e.seq)) {
      store.clear();
      expect(why(await run(events.map((e) => (e.seq === seq ? { ...e, at: e.at + 1 } : e)))), `event ${seq}`).toBe("Event 9 doesn't lead to the head of 2026-12-23.");
    }
    store.clear();
    expect((await run(events.filter((e) => e.seq !== 5))).ok).toBe(false);
    store.clear();
    expect((await run(events, heads, server.key, "another")).ok).toBe(false);
  });

  it("fails with another public key; without one the chain holds and it says the signature wasn't checked", async () => {
    expect(why(await run(events, heads, (await keyPair()).pub))).toBe("The head of 2026-12-23 isn't signed by Hersir Cloud.");
    expect(keptOf(server.workspace)).toEqual({ heads: [] });
    expect(await run(events, heads, "")).toEqual({ ok: true, signed: false, upTo: { seq: 9, at: events[0]!.at } });
    store.clear();
    expect((await run(events.map((e) => (e.seq === 2 ? { ...e, kind: "x" } : e)), heads, "")).ok).toBe(false);
  });

  it("cut after a year, it goes on from the checkpoint; from another hash it fails", async () => {
    const cut = events.find((e) => e.seq === 4)!;
    const left = events.filter((e) => e.seq > 4);
    const opts = { now: at + 365 * DAY, key: server.key };
    expect(await checkChain(server.workspace, left, heads, { seq: 4, hash: cut.hash }, opts)).toMatchObject({ ok: true, signed: true, upTo: { seq: 9 } });
    store.clear();
    expect((await checkChain(server.workspace, left, heads, { seq: 4, hash: GENESIS }, opts)).ok).toBe(false);
    store.clear();
    // events gone and no checkpoint that says so
    expect((await checkChain(server.workspace, left, heads, null, opts)).ok).toBe(false);
  });
});

describe("checkChain", () => {
  it("holds when every event leads to a head signed for this workspace, and keeps the head", async () => {
    const k = await keyPair();
    const events = await chain(4);
    const head = await sign(k.priv, "w1", "2026-12-01", 4, events[3]!.hash);
    const r = await checkChain("w1", events.reverse(), [head], null, { now: 1000, key: k.pub });
    expect(r).toEqual({ ok: true, signed: true, upTo: { seq: 4, at: T0 + 4 * 60_000 } });
    expect(keptOf("w1")).toEqual({ heads: [{ day: "2026-12-01", seq: 4, hash: head.hash, seen: 1000 }] });
    expect(Object.keys(JSON.parse(store.get(HEADS_KEY)!))).toEqual(["w1"]);
    expect(await headSigned("w1", head, k.pub)).toBe(true);
    // the same head isn't one for another workspace
    expect(await headSigned("w2", head, k.pub)).toBe(false);
  });

  it("a log without a signed head yet (its first day) holds, checked up to nothing", async () => {
    expect(await checkChain("w1", await chain(2), [], null, { key: (await keyPair()).pub })).toMatchObject({ ok: true, upTo: null });
  });

  it("a changed event fails: by the head, or by its own hash without one", async () => {
    const k = await keyPair();
    const events = await chain(4);
    const head = await sign(k.priv, "w1", "2026-12-01", 4, events[3]!.hash);
    const opts = { now: NOW, key: k.pub };
    expect((await checkChain("w1", events, [head], null, opts)).ok).toBe(true);
    events[1] = { ...events[1]!, details: { email: "p2@example.com", tampered: true } };
    // the chain recomputed from event 2 on no longer reaches the signed head (the head is checked before the events)
    expect(why(await checkChain("w1", events, [head], null, opts))).toBe("Event 4 doesn't lead to the head of 2026-12-01.");
    store.clear();
    expect(why(await checkChain("w1", events, [], null, opts))).toBe("Event 2 isn't what its hash says.");
  });

  it("a history rewritten after this browser saw it (every hash made again, a new head signed) no longer leads to the head kept here", async () => {
    const k = await keyPair();
    const events = await chain(3);
    const seen = Date.UTC(2026, 11, 12, 18);
    expect((await checkChain("w1", events, [await sign(k.priv, "w1", "2026-12-01", 3, events[2]!.hash)], null, { now: seen, key: k.pub })).ok).toBe(true);
    // Hersir Cloud rewrites event 2 and makes every hash after it again, then signs a new head for its new end
    const rewritten: AuditEvent[] = [];
    let prev = GENESIS;
    for (const e of events) {
      const x: AuditEvent = { ...e, details: e.seq === 2 ? { email: "someone-else@example.com" } : e.details };
      x.hash = await eventHash(prev, "w1", x);
      prev = x.hash;
      rewritten.push(x);
    }
    const again = [await sign(k.priv, "w1", "2026-12-13", 3, rewritten[2]!.hash)];
    const r = await checkChain("w1", rewritten, again, null, { now: seen + DAY, key: k.pub });
    expect(why(r)).toBe("Event 3 doesn't lead to the head of 2026-12-01.");
    // since when: the head this browser kept on 12 Dec
    expect(r.ok ? null : r.brokenSince).toBe(seen);
  });

  it("a log that lost its end (a head past its newest event) fails", async () => {
    const k = await keyPair();
    const r = await checkChain("w1", await chain(2), [await sign(k.priv, "w1", "2026-12-01", 5, "f".repeat(64))], null, { now: NOW, key: k.pub });
    expect(why(r)).toBe("The head of 2026-12-01 names event 5, which isn't in the log.");
  });

  it("a checkpoint can't hide events less than a year old: a head this browser kept from before it fails the check", async () => {
    const k = await keyPair();
    const events = await chain(5);
    const head = await sign(k.priv, "w1", "2026-12-01", 2, events[1]!.hash);
    expect((await checkChain("w1", events, [head], null, { now: NOW, key: k.pub })).ok).toBe(true);
    const cut = { seq: 3, hash: events[2]!.hash };
    expect(why(await checkChain("w1", events.slice(3), [], cut, { now: NOW + 30 * DAY, key: k.pub })))
      .toBe("The log starts after event 3, but the head of 2026-12-01 is less than a year old.");
    // a year on, that is what the server does each night
    expect((await checkChain("w1", events.slice(3), [], cut, { now: NOW + 366 * DAY, key: k.pub })).ok).toBe(true);
  });

  it("events the server deleted while the pages were read don't count: they are before the checkpoint", async () => {
    const events = await chain(5);
    expect((await checkChain("w1", events, [], { seq: 3, hash: events[2]!.hash }, { now: NOW, key: "" })).ok).toBe(true);
  });
});
