// Pairing the phone with a computer (GA-397), with Hersir Cloud's calls answered here (fetch) and IndexedDB's saveHost a
// spy: the join carries the device's MAC and never the secret; the host's MAC over both sides' keys is checked before the
// computer is kept; a wrong MAC, an expired code or a computer that doesn't add the phone in time is refused with
// GA-321's sentence and nothing is kept; navigator.storage.persist() is asked once it is kept.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { b64, b64url, hex, pairingMac, rand, sha256, utf8, uuid7 } from "./webcrypto.test-util";

const saved: unknown[] = [];
vi.mock("./device", () => ({ saveHost: async (h: unknown) => { saved.push(h); } }));

const { pair, whoShowed, pairingEnds, Cancelled, ASK_EVERY } = await import("./pair");
const { generateBoxKeys } = await import("./noise");
const { generateSignKeys } = await import("./signin");
import type { WebDevice } from "./device";

type Call = { method: string; url: string; headers: Record<string, string>; body: string };
type Answer = { status: number; body?: unknown };

const SERVER = "https://cloud.example";
const g = globalThis as unknown as { fetch: typeof fetch };
const realFetch = g.fetch;
let calls: Call[];
let persisted = 0;

function cloud(answer: (method: string, path: string, body: unknown) => Answer) {
  calls = [];
  g.fetch = (async (url: string, init: RequestInit) => {
    const method = init.method ?? "GET";
    const body = typeof init.body === "string" ? init.body : "";
    calls.push({ method, url, headers: init.headers as Record<string, string>, body });
    const a = answer(method, url.replace(`${SERVER}/api/v1`, ""), body ? JSON.parse(body) : null);
    return new Response(a.body === undefined ? "" : JSON.stringify(a.body), { status: a.status });
  }) as typeof fetch;
}

beforeEach(() => {
  saved.length = 0;
  persisted = 0;
  Object.defineProperty(globalThis.navigator, "storage", { value: { persist: async () => { persisted++; return true; } }, configurable: true });
});
afterEach(() => { g.fetch = realFetch; });

const randomUUID = () => crypto.randomUUID();
const mac = async (secret: Uint8Array, pairingId: string, parts: Uint8Array[]) => b64(await pairingMac(secret, pairingId, parts));

async function phone(): Promise<WebDevice> {
  const [box, sign] = await Promise.all([generateBoxKeys(), generateSignKeys()]);
  return { deviceId: randomUUID(), token: "device-token", server: SERVER, box, sign, hosts: [], name: "iPhone (Safari)" };
}

/** PC's side: its id and keys, and its confirmation of `d`'s join for this pairing (`hostBox`: the key Hersir Cloud hands on). */
async function pc(d: WebDevice, pairingId: string, secret: Uint8Array, name = "iPhone (Safari)") {
  const host = { id: randomUUID(), box: rand(32), sign: rand(32) };
  const hostMac = (both: boolean) => mac(secret, pairingId, [utf8("host"), utf8(pairingId), utf8(host.id), utf8(d.deviceId), host.box, host.sign, d.box.pub, d.sign!.pub,
    new Uint8Array([both ? 1 : 0])]);
  const macs = { oneWay: await hostMac(false), bothWays: await hostMac(true) };
  const confirmation = (hostBox: Uint8Array = host.box, both = false) => ({
    host_id: host.id, host_box_pub: b64(hostBox), host_sign_pub: b64(host.sign), mac: both ? macs.bothWays : macs.oneWay,
  });
  const deviceMac = await mac(secret, pairingId, [utf8("device"), utf8(pairingId), utf8(d.deviceId), utf8(name), utf8("web"), d.box.pub, d.sign!.pub]);
  return { host, confirmation, deviceMac };
}

/** Whether a request carries the secret in any form. */
function leaks(secret: Uint8Array): Call[] {
  const forms = [b64(secret), b64url(secret), hex(secret)];
  return calls.filter((c) => forms.some((f) => `${c.url} ${JSON.stringify(c.headers)} ${c.body}`.includes(f)));
}

describe("pair (S4)", () => {
  it("joins with the device's MAC, waits for PC's Add, checks PC's MAC and keeps PC; the secret is in no request", async () => {
    const d = await phone();
    const pairingId = uuid7();
    const secret = rand(8);
    const p = await pc(d, pairingId, secret);
    let asked = 0;
    cloud((method, path) => {
      if (method === "POST" && path === `/pairings/${pairingId}/join`) return { status: 202, body: {} };
      if (method === "GET" && path === `/pairings/${pairingId}/confirmation`) return ++asked === 1 ? { status: 404, body: { message: "The host hasn't confirmed this pairing." } } : { status: 200, body: p.confirmation() };
      if (method === "GET" && path === "/devices") return { status: 200, body: [{ id: p.host.id, name: "PC", kind: "desktop" }] };
      return { status: 404, body: {} };
    });
    const kept = await pair(d, { pairingId, secret, hostId: p.host.id }, "iPhone (Safari)", { hostId: p.host.id, name: "PC" }, "0.22.2", new AbortController().signal);

    const join = calls.find((c) => c.method === "POST" && c.url.endsWith("/join"))!;
    expect(join.headers.Authorization).toBe("Bearer device-token");
    expect(JSON.parse(join.body)).toEqual({
      device_id: d.deviceId, name: "iPhone (Safari)", kind: "web", box_pub: b64(d.box.pub), sign_pub: b64(d.sign!.pub), mac: p.deviceMac,
    });
    expect(asked).toBe(2);
    expect(kept).toMatchObject({ hostId: p.host.id, name: "PC", boxPub: p.host.box, signPub: p.host.sign });
    expect(saved).toEqual([kept]);
    expect(persisted).toBe(1);
    expect(leaks(secret)).toEqual([]);
  }, 10_000 + ASK_EVERY);

  it("someone else's key in PC's confirmation: PC didn't add this phone, the pair goes again, and nothing is kept", async () => {
    const d = await phone();
    const pairingId = uuid7();
    const secret = rand(8);
    const p = await pc(d, pairingId, secret);
    cloud((method, path) => {
      if (path.endsWith("/join")) return { status: 202, body: {} };
      if (path.endsWith("/confirmation")) return { status: 200, body: p.confirmation(rand(32)) };
      if (method === "DELETE") return { status: 204 };
      return { status: 404, body: {} };
    });
    await expect(pair(d, { pairingId, secret, hostId: p.host.id }, "iPhone (Safari)", { hostId: p.host.id, name: "PC" }, "1", new AbortController().signal))
      .rejects.toThrow("PC didn't add this phone.");
    await vi.waitFor(() => expect(calls.some((c) => c.method === "DELETE" && c.url === `${SERVER}/api/v1/pairs/${p.host.id}/${d.deviceId}`)).toBe(true));
    expect(saved).toEqual([]);
    expect(persisted).toBe(0);
  });

  it("refuses a confirmation from another computer than the link's, or a both-ways MAC", async () => {
    const d = await phone();
    const pairingId = uuid7();
    const secret = rand(8);
    const p = await pc(d, pairingId, secret);
    for (const confirmation of [p.confirmation(p.host.box, true), { ...p.confirmation(), host_id: randomUUID() }]) {
      cloud((_method, path) => path.endsWith("/join") ? { status: 202, body: {} } : path.endsWith("/confirmation") ? { status: 200, body: confirmation } : { status: 204 });
      await expect(pair(d, { pairingId, secret, hostId: p.host.id }, "iPhone (Safari)", { hostId: p.host.id, name: "PC" }, "1", new AbortController().signal))
        .rejects.toThrow("PC didn't add this phone.");
    }
    expect(saved).toEqual([]);
  });

  it("an expired code: That code has expired: show a new one on PC, before any wait, and nothing is kept", async () => {
    const d = await phone();
    for (const status of [404, 410]) {
      cloud(() => ({ status, body: { message: "There is no such pairing, or it expired." } }));
      await expect(pair(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostHint: 2 }, "iPhone (Safari)", { hostId: null, name: "PC" }, "1", new AbortController().signal))
        .rejects.toThrow("That code has expired: show a new one on PC.");
      expect(calls.map((c) => c.method)).toEqual(["POST"]);
    }
    expect(saved).toEqual([]);
  });

  it("PC that doesn't add the phone within the pairing's 5 minutes: PC didn't add this phone, and the pairing is cancelled", async () => {
    const d = await phone();
    const pairingId = uuid7(Date.now() - 5 * 60_000 - 10_000);
    cloud((method, path) => path.endsWith("/join") ? { status: 202, body: {} } : method === "DELETE" ? { status: 204 } : { status: 404, body: {} });
    await expect(pair(d, { pairingId, secret: new Uint8Array(8), hostId: randomUUID() }, "iPhone (Safari)", { hostId: null, name: "PC" }, "1", new AbortController().signal))
      .rejects.toThrow("PC didn't add this phone.");
    await vi.waitFor(() => expect(calls.some((c) => c.method === "DELETE" && c.url === `${SERVER}/api/v1/pairings/${pairingId}`)).toBe(true));
    expect(saved).toEqual([]);
  });

  it("Cancel on the phone cancels the pairing on Hersir Cloud", async () => {
    const d = await phone();
    const pairingId = uuid7();
    const stop = new AbortController();
    cloud((method, path) => {
      if (path.endsWith("/confirmation")) stop.abort();
      return path.endsWith("/join") ? { status: 202, body: {} } : method === "DELETE" ? { status: 204 } : { status: 404, body: {} };
    });
    await expect(pair(d, { pairingId, secret: new Uint8Array(8), hostId: randomUUID() }, "iPhone (Safari)", { hostId: null, name: "PC" }, "1", stop.signal))
      .rejects.toBeInstanceOf(Cancelled);
    await vi.waitFor(() => expect(calls.some((c) => c.method === "DELETE" && c.url === `${SERVER}/api/v1/pairings/${pairingId}`)).toBe(true));
    expect(saved).toEqual([]);
  });
});

describe("which computer showed it", () => {
  const withHint = async (hint: number) => {
    for (;;) {
      const id = randomUUID();
      if (((await sha256(utf8(id)))[0] & 7) === hint) return id;
    }
  };

  it("the link names it; the code's hint points at the account's desktop with that hint, one that is on first", async () => {
    const d = await phone();
    const [off, on, other, old, tablet] = [await withHint(4), await withHint(4), await withHint(1), await withHint(4), await withHint(4)];
    cloud(() => ({ status: 200, body: [
      { id: off, name: "Mini", kind: "desktop", online: false, remote_on: true },
      { id: old, name: "Old", kind: "desktop", online: true, remote_on: true, revoked_at: 1 },
      { id: tablet, name: "Tablet", kind: "web", online: true },
      { id: on, name: "PC", kind: "desktop", online: true, remote_on: true },
      { id: other, name: "MacBook", kind: "desktop", online: true, remote_on: true },
    ] }));
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostId: other })).toEqual({ hostId: other, name: "MacBook" });
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostHint: 4 })).toEqual({ hostId: on, name: "PC" });
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostHint: 1 })).toEqual({ hostId: other, name: "MacBook" });
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostHint: 7 }))
      .toMatchObject({ hostId: null });
  });

  it("the code works until the pairing's 5 minutes end, from its UUIDv7's time", () => {
    const now = Date.now();
    expect(pairingEnds(uuid7(now - 60_000), now)).toBe(now - 60_000 + 5 * 60_000);
    expect(pairingEnds(randomUUID(), now)).toBe(now + 5 * 60_000);
    expect(pairingEnds(uuid7(now - 60 * 60_000), now)).toBe(now + 5 * 60_000);
  });
});
