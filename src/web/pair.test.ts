// Pairing the phone with a computer (GA-397), with Hersir Cloud's calls answered here (fetch) and IndexedDB's saveHost a
// spy: the join carries the device's MAC and never the secret; the host's MAC over both sides' keys is checked before the
// computer is kept; a wrong MAC, an expired code or a computer that doesn't add the phone in time is refused with
// GA-321's sentence and nothing is kept; navigator.storage.persist() is asked once it is kept.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { b64, b64url, hex, pairingMac, rand, utf8, uuid7 } from "./webcrypto.test-util";

const saved: unknown[] = [];
vi.mock("./device", () => ({ saveHost: async (h: unknown) => { saved.push(h); } }));
// HT-148: Reverb as the phone hears `pairing.answered` on the account's channel; a test plays the event (`reverbs`)
type FakeReverb = { onEvent: (e: { event: string; data: unknown }) => void; channel: string | null; closed: boolean };
const reverbs: FakeReverb[] = [];
vi.mock("./reverb", () => ({
  Reverb: class {
    onEvent: (e: { event: string; data: unknown }) => void = () => {};
    channel: string | null = null;
    closed = false;
    constructor() { reverbs.push(this as unknown as FakeReverb); }
    async connect() {}
    async subscribe(ch: string) { this.channel = ch; }
    close() { this.closed = true; }
  },
}));

const { pair, whoShowed, pairingEnds, Cancelled, ASK_EVERY, askComputer, computers, NotPaired, notPairedText, notListed, REQUEST_MS, OTHER_COMPUTER } =
  await import("./pair");
const { pairingNumbers } = await import("./pairing");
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
  reverbs.length = 0;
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

  it("an expired link: That code has expired: show a new one on PC, before any wait, and nothing is kept", async () => {
    const d = await phone();
    for (const status of [404, 410]) {
      cloud(() => ({ status, body: { message: "There is no such pairing, or it expired." } }));
      await expect(pair(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostId: randomUUID() }, "iPhone (Safari)", { hostId: null, name: "PC" }, "1", new AbortController().signal))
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
  it("the link names it, by the name the account knows; HT-148: without the link's computer (no typed code any more) it is the other computer", async () => {
    const d = await phone();
    const [pcId, macId] = [randomUUID(), randomUUID()];
    cloud(() => ({ status: 200, body: [
      { id: pcId, name: "PC", kind: "desktop", online: true, remote_on: true },
      { id: macId, name: "MacBook", kind: "desktop", online: true, remote_on: true },
    ] }));
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostId: macId })).toEqual({ hostId: macId, name: "MacBook" });
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostId: macId.toUpperCase() })).toEqual({ hostId: macId, name: "MacBook" });
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8) })).toEqual({ hostId: null, name: OTHER_COMPUTER });
    const gone = randomUUID();
    expect(await whoShowed(d, { pairingId: uuid7(), secret: new Uint8Array(8), hostId: gone })).toEqual({ hostId: gone, name: OTHER_COMPUTER });
  });

  it("the code works until the pairing's 5 minutes end, from its UUIDv7's time", () => {
    const now = Date.now();
    expect(pairingEnds(uuid7(now - 60_000), now)).toBe(now - 60_000 + 5 * 60_000);
    expect(pairingEnds(randomUUID(), now)).toBe(now + 5 * 60_000);
    expect(pairingEnds(uuid7(now - 60 * 60_000), now)).toBe(now + 5 * 60_000);
  });
});

// ---- HT-148: a signed-in phone picks a computer and checks two numbers ----

/** One of the account's computers as `GET /devices` lists it, with its keys. */
const computerRow = (over: Record<string, unknown> = {}) => {
  const box = rand(32);
  const sign = rand(32);
  return { row: { id: randomUUID(), name: "PC", kind: "desktop", online: true, remote_on: true, last_seen_at: 1, box_pub: b64(box), sign_pub: b64(sign), ...over }, box, sign };
};

describe("computers (P1): the account's computers this phone can ask", () => {
  it("only desktops that aren't removed and aren't this phone, online first then by name, with their keys, Use from other devices and when last seen", async () => {
    const d = await phone();
    const pc = computerRow({ name: "PC" });
    const mini = computerRow({ name: "Mini", online: false, remote_on: true, last_seen_at: 1_700_000_000_000 });
    const mac = computerRow({ name: "MacBook", online: true, remote_on: false });
    const old = computerRow({ name: "Old", revoked_at: 5 });
    cloud(() => ({ status: 200, body: [
      mini.row, old.row, pc.row, mac.row, { id: randomUUID(), name: "iPad", kind: "web", online: true }, { id: d.deviceId, name: "Me", kind: "desktop", online: true },
      { id: randomUUID(), name: "No keys", kind: "desktop", online: true, remote_on: true },
    ] }));
    const list = await computers(d);
    expect(list.map((c) => c.name)).toEqual(["MacBook", "No keys", "PC", "Mini"]);
    expect(list[0]).toEqual({ id: mac.row.id, name: "MacBook", online: true, remoteOn: false, lastSeenAt: 1, boxPub: mac.box, signPub: mac.sign });
    expect(list[1]).toMatchObject({ boxPub: null, signPub: null, lastSeenAt: null, remoteOn: true });
    expect(list[3]).toMatchObject({ online: false, lastSeenAt: 1_700_000_000_000 });
    expect(calls.map((c) => [c.method, c.url])).toEqual([["GET", `${SERVER}/api/v1/devices`]]);
  });
});

describe("askComputer (P2 to P6)", () => {
  const asComputer = (r: ReturnType<typeof computerRow>) => ({
    id: r.row.id as string, name: r.row.name as string, online: !!r.row.online, remoteOn: r.row.remote_on !== false, lastSeenAt: null,
    boxPub: r.box, signPub: r.sign,
  });

  it("sends the phone's two keys to the computer picked, shows the numbers the computer shows too, and keeps it once the pair is there (Add)", async () => {
    const d = await phone();
    const c = computerRow();
    const id = randomUUID();
    const expires = Date.now() + REQUEST_MS;
    let polls = 0;
    cloud((method, path) => {
      if (method === "POST" && path === "/pairings/requests") return { status: 201, body: { id, expires_at: expires } };
      if (method === "GET" && path === "/pairs") {
        polls++;
        // a pair it has already isn't this answer; the new one comes on the third look
        return { status: 200, body: polls >= 3 ? [{ host_id: c.row.id, device_id: d.deviceId }] : [] };
      }
      return { status: 404, body: {} };
    });
    const asked: unknown[] = [];
    const kept = await askComputer(d, asComputer(c), "1", new AbortController().signal, (a) => asked.push(a));
    const post = calls.find((x) => x.method === "POST")!;
    expect(post.url).toBe(`${SERVER}/api/v1/pairings/requests`);
    expect(post.headers.Authorization).toBe("Bearer device-token");
    expect(JSON.parse(post.body)).toEqual({ host_device_id: c.row.id, phone_x25519_pub: b64(d.box.pub), phone_ed25519_pub: b64(d.sign!.pub) });
    // the numbers: the computer's keys first, then the phone's, as pairing.rs works them out on the computer
    expect(asked).toEqual([{ id, numbers: await pairingNumbers(c.box, c.sign, d.box.pub, d.sign!.pub), expiresAt: expires }]);
    expect(kept).toMatchObject({ hostId: c.row.id, name: "PC", boxPub: c.box, signPub: c.sign });
    expect(saved).toEqual([kept]);
    expect(persisted).toBe(1);
  }, 10_000 + 3 * ASK_EVERY);

  it("Add heard on Reverb (pairing.answered, accepted) keeps the computer at once; another request's answer is not it", async () => {
    const d = { ...(await phone()), account: { id: "acct-1", email: "you@example.com" } };
    const c = computerRow();
    const id = randomUUID();
    cloud((method, path) => {
      if (method === "POST" && path === "/pairings/requests") return { status: 201, body: { id, expires_at: Date.now() + REQUEST_MS } };
      if (method === "GET" && path === "/pairs") return { status: 200, body: [] };
      return { status: 404, body: {} };
    });
    const started = Date.now();
    const p = askComputer(d, asComputer(c), "1", new AbortController().signal, () => {});
    await vi.waitFor(() => expect(reverbs[0]?.channel).toBe("private-account.acct-1"));
    reverbs[0].onEvent({ event: "pairing.answered", data: { id: randomUUID(), accepted: false } });
    reverbs[0].onEvent({ event: "pairing.answered", data: { id: id.toUpperCase(), accepted: true } });
    const kept = await p;
    expect(kept.hostId).toBe(c.row.id);
    expect(Date.now() - started).toBeLessThan(ASK_EVERY);
    expect(reverbs[0].closed).toBe(true);
  });

  it("Not this phone on the computer (pairing.answered, not accepted): P4, and nothing is kept", async () => {
    const d = { ...(await phone()), account: { id: "acct-1", email: "you@example.com" } };
    const c = computerRow();
    const id = randomUUID();
    cloud((method, path) => {
      if (method === "POST" && path === "/pairings/requests") return { status: 201, body: { id, expires_at: Date.now() + REQUEST_MS } };
      if (method === "GET" && path === "/pairs") return { status: 200, body: [] };
      return { status: 404, body: {} };
    });
    const p = askComputer(d, asComputer(c), "1", new AbortController().signal, () => {});
    await vi.waitFor(() => expect(reverbs[0]?.channel).toBe("private-account.acct-1"));
    reverbs[0].onEvent({ event: "pairing.answered", data: { id, accepted: false } });
    const e = await p.catch((x) => x);
    expect(e).toBeInstanceOf(NotPaired);
    expect(e.why).toBe("refused");
    expect(e.message).toBe("Someone clicked Not this phone on PC. Nothing was paired.");
    expect(saved).toEqual([]);
  });

  it("no answer within the request's 2 minutes: P5, and nothing is kept", async () => {
    const d = await phone();
    const c = computerRow();
    cloud((method, path) => {
      if (method === "POST" && path === "/pairings/requests") return { status: 201, body: { id: randomUUID(), expires_at: Date.now() + 200 } };
      if (method === "GET" && path === "/pairs") return { status: 200, body: [] };
      return { status: 404, body: {} };
    });
    const e = await askComputer(d, asComputer(c), "1", new AbortController().signal, () => {}).catch((x) => x);
    expect(e).toBeInstanceOf(NotPaired);
    expect(e.why).toBe("expired");
    expect(e.message).toBe("Nobody clicked Add on PC within 2 minutes. Nothing was paired.");
    expect(saved).toEqual([]);
  }, 20_000);

  it("a computer that isn't online (409 offline): P6; one that isn't the account's (404): Pick another computer", async () => {
    const d = await phone();
    const c = computerRow({ online: false });
    cloud(() => ({ status: 409, body: { error: "offline", message: "That computer isn't online." } }));
    const asleep = await askComputer(d, asComputer(c), "1", new AbortController().signal, () => {}).catch((x) => x);
    expect(asleep).toBeInstanceOf(NotPaired);
    expect(asleep.why).toBe("asleep");
    expect(asleep.message).toBe("PC is asleep, or Hersir is closed there. Wake it and open Hersir, then ask again.");
    cloud(() => ({ status: 404, body: { error: "no_such_device", message: "That isn't one of this account's computers." } }));
    const gone = await askComputer(d, asComputer(c), "1", new AbortController().signal, () => {}).catch((x) => x);
    expect(gone).not.toBeInstanceOf(NotPaired);
    expect(gone.message).toBe(notListed("PC"));
    expect(saved).toEqual([]);
  });

  it("a computer that is online with Use from other devices off isn't asked", async () => {
    const d = await phone();
    const c = computerRow({ remote_on: false });
    cloud(() => ({ status: 500, body: {} }));
    const e = await askComputer(d, asComputer(c), "1", new AbortController().signal, () => {}).catch((x) => x);
    expect(e).toBeInstanceOf(NotPaired);
    expect(e.why).toBe("remote_off");
    expect(e.message).toBe(notPairedText("remote_off", "PC"));
    expect(calls).toEqual([]);
  });

  it("Cancel on P2: Cancelled, and nothing is kept", async () => {
    const d = await phone();
    const c = computerRow();
    const stop = new AbortController();
    cloud((method, path) => {
      if (method === "POST" && path === "/pairings/requests") return { status: 201, body: { id: randomUUID(), expires_at: Date.now() + REQUEST_MS } };
      return { status: 200, body: [] };
    });
    const p = askComputer(d, asComputer(c), "1", stop.signal, () => stop.abort());
    await expect(p).rejects.toBeInstanceOf(Cancelled);
    expect(saved).toEqual([]);
  });

  it("a phone's clock that is off: P2 still waits the request's 2 minutes", async () => {
    const d = await phone();
    const c = computerRow();
    for (const expires of [Date.now() - 60 * 60_000, Date.now() + 60 * 60_000, "soon"]) {
      const stop = new AbortController();
      cloud((method, path) => {
        if (method === "POST" && path === "/pairings/requests") return { status: 201, body: { id: randomUUID(), expires_at: expires } };
        return { status: 200, body: [] };
      });
      let at = 0;
      const before = Date.now();
      await askComputer(d, asComputer(c), "1", stop.signal, (a) => { at = a.expiresAt; stop.abort(); }).catch(() => {});
      expect(at - before).toBeGreaterThanOrEqual(REQUEST_MS - 50);
      expect(at - Date.now()).toBeLessThanOrEqual(REQUEST_MS);
    }
  });
});
