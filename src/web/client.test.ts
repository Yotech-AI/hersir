// GA-396 QA: the web app's client (client.ts over reverb.ts) against a stand-in relay: a WebSocket that speaks Reverb's
// Pusher protocol as fake_relay.rs does (connection_established, a private channel after POST /broadcasting/auth,
// client-m passed to the other member with its data as a JSON text) and, on the channel's other end, a host made of
// noise.ts's HostHandshake. fetch is a stand-in for Hersir Cloud's API and R2.
//
// What it checks: the handshake on private-remote.<host id>.<device id>, authorised with the device's token; a call and
// its answer; the host's events; an upload (POST /relay/blobs, the sealed PUT, sent, then remote_take_upload with the
// salt, giving the host's remote: path, the host opening the file with its own blob key); a host's bye; and that
// nothing readable reached the relay or R2: every frame the relay got and every byte PUT are sealed.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { APP_KEY } from "./reverb";
import { HostHandshake, fromBase64, generateBoxKeys, openBlob, type BoxKeys, type Frame, type Session } from "./noise";
import type { WebDevice } from "./device";

// the web mode of vite.config.ts defines the app's version; vitest doesn't (0.0.0 would be older than the host's min_device)
(globalThis as unknown as { __APP_VERSION__: string }).__APP_VERSION__ = "0.22.1";
const { ANSWER_GRACE, APP_VERSION, Client, HANDSHAKE_LIMIT, RESEND_EVERY, removed } = await import("./client");
type Client = InstanceType<typeof Client>;

const HOST_ID = "0193a5b0-7c1e-7d2a-9f00-00000000a001";
const DEVICE_ID = "0193a5b0-7c1e-7d2a-9f00-00000000d001";
const SERVER = "http://127.0.0.1:41234";
const TOKEN = "device-token-7f3a";
const CHANNEL = `private-remote.${HOST_ID}.${DEVICE_ID}`;
const SECRET_TEXT = "The quarterly numbers are in the blue folder";
const PHOTO_MARK = "PNG-PHOTO-BYTES-THE-RELAY-MUST-NOT-SEE";

type Sent = { event: string; channel?: string; data?: unknown };
type G = { WebSocket?: unknown; fetch?: unknown };
const g = globalThis as unknown as G;
const saved = { WebSocket: g.WebSocket, fetch: g.fetch };

/** What the stand-in relay and Hersir Cloud saw. */
let relay: { sent: Sent[]; auths: { auth: string | null; body: string }[]; urls: string[]; put: Uint8Array | null; socketUrl: string };
let host: {
  keys: BoxKeys; session: Session | null; calls: { cmd: string; args: Record<string, unknown> }[]; ws: FakeSocket | null; bye: string | null;
  /** GA-397 QA: handshakes the host never gets (it is not listening on the channel yet), and how long it takes to answer one. */
  missed: number; answerAfter: number;
  /** GA-397 QA round 3: the handshakes sent so far (each one's number, 0 for the first, is its index here); the ones that
   *  never reach the host; how long the answer to one takes to come back, by its number; and the sessions the host ended
   *  as PC does (noise.rs host_frame: a message from another session than the one it keeps, or its first frame again). */
  handshakes: number; sentAt: number[]; lost: number[]; backAfter: Record<number, number>; ended: string[];
};
let devicePub: Uint8Array;

/** The host's side of the channel: answers the handshake and the calls, sends one event after send_chat. */
async function hostGot(frame: Frame) {
  const ws = host.ws!;
  const deliver = (f: Frame) => ws.receive({ event: "client-m", channel: CHANNEL, data: JSON.stringify(f) });
  if (frame.n === 0) {
    const k = host.handshakes++;
    host.sentAt[k] = Date.now();
    if (host.missed > 0) { host.missed--; return; }
    if (host.lost.includes(k)) return;
    if (host.answerAfter) await new Promise((r) => setTimeout(r, host.answerAfter));
    // as PC: the first frame of the session it keeps, again, is a replay, which ends it
    if (host.session?.id === frame.s) { host.ended.push(`replay of ${frame.s}`); host.session = null; return; }
    const { handshake, payload } = await HostHandshake.read(host.keys, devicePub, HOST_ID, DEVICE_ID, frame);
    expect(payload).toEqual({ v: 1, app: `hersir-web ${APP_VERSION}`, scope_seen: "full" });
    const { session, frame: answer } = await handshake.answer({ v: 1, app: "hersir-desktop 0.22.1", name: "PC", scope: "full", min_device: "0.22.0" });
    // as PC: the session of the newest handshake it got replaces the one before
    host.session = session;
    const back = host.backAfter[k] ?? 0;
    if (back < 0) return; // its answer never comes back
    if (back) setTimeout(() => deliver(answer), back);
    else deliver(answer);
    return;
  }
  // as PC: a message from another session than the one it keeps ends that one, and the device hears a bye
  const kept = host.session;
  if (!kept) return;
  let got: unknown;
  try {
    got = await kept.receive(frame);
  } catch (e) {
    host.ended.push(`${kept.id}: ${String(e)}`);
    if (host.session === kept) host.session = null;
    try { for (const f of await kept.seal({ t: "bye", why: "quit" })) deliver(f); } catch { /* no bye then */ }
    return;
  }
  const m = got as Record<string, unknown> | undefined;
  if (!m || m.t !== "call") return;
  const id = m.id as number;
  const cmd = m.cmd as string;
  const args = (m.args ?? {}) as Record<string, unknown>;
  host.calls.push({ cmd, args });
  const reply = async (msg: unknown) => { for (const f of await host.session!.seal(msg)) deliver(f); };
  if (cmd === "send_chat") {
    await reply({ t: "event", name: "chat-events", payload: { thread: "t1", text: "The Chief's answer" } });
    await reply({ t: "ok", id, v: { sent: true } });
  } else if (cmd === "remote_take_upload") {
    // the host opens the file it was sent with its own key for the blob
    const key = await host.session!.takeBlobKey(String(args.blobId), fromBase64(String(args.salt))!);
    const plain = await openBlob(key, relay.put!, { bytes: Number(args.bytes), sha256: String(args.sha256) });
    expect(new TextDecoder().decode(plain)).toContain(PHOTO_MARK);
    await reply({ t: "ok", id, v: { path: `remote:${args.blobId}/${args.name}` } });
  } else if (cmd === "say_bye") {
    await reply({ t: "bye", why: host.bye ?? "quit" });
  } else {
    await reply({ t: "err", id, message: "PC doesn't know that." });
  }
}

/** A WebSocket that speaks Reverb as fake_relay.rs does. */
class FakeSocket {
  static OPEN = 1;
  readyState = 0;
  onmessage: ((m: { data: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  onclose: ((c: { code: number }) => void) | null = null;
  onopen: (() => void) | null = null;
  constructor(url: string) {
    relay.socketUrl = url;
    host.ws = this;
    setTimeout(() => {
      this.readyState = 1;
      this.receive({ event: "pusher:connection_established", data: JSON.stringify({ socket_id: "123.456", activity_timeout: 30 }) });
    }, 0);
  }
  receive(v: unknown) { setTimeout(() => this.onmessage?.({ data: JSON.stringify(v) }), 0); }
  send(text: string) {
    const v = JSON.parse(text) as Sent;
    relay.sent.push(v);
    if (v.event === "pusher:subscribe") {
      const d = v.data as { channel: string };
      this.receive({ event: "pusher_internal:subscription_succeeded", channel: d.channel, data: "{}" });
    } else if (v.event === "client-m") {
      expect(v.channel).toBe(CHANNEL);
      void hostGot(v.data as Frame);
    }
  }
  close() { this.readyState = 3; }
}

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

async function fakeFetch(input: string | URL, init?: RequestInit): Promise<Response> {
  const url = String(input);
  relay.urls.push(`${init?.method ?? "GET"} ${url}`);
  const auth = new Headers(init?.headers).get("Authorization");
  if (url === `${SERVER}/broadcasting/auth`) {
    relay.auths.push({ auth, body: String(init?.body) });
    // GA-397 QA: Hersir Cloud's refusal of a device removed on the account page, its code as `error` itself (and nested)
    if (auth === "Bearer removed-on-account-page") return json(401, { error: "removed", message: "This device was removed." });
    if (auth === "Bearer removed-nested") return json(401, { error: { code: "removed", message: "This device was removed." } });
    return auth === `Bearer ${TOKEN}` ? json(200, { auth: `${APP_KEY}:signature` }) : json(401, { message: "Unauthenticated." });
  }
  if (url === `${SERVER}/api/v1/relay/blobs`) return json(201, { blob_id: "0193a5b0-7c1e-7d2a-9f00-00000000b001", url: "https://acct.eu.r2.cloudflarestorage.com/put?sig=1", headers: { "Content-Type": "application/octet-stream" } });
  if (url.startsWith("https://acct.eu.r2.cloudflarestorage.com/put")) {
    relay.put = new Uint8Array(await (init!.body as Blob).arrayBuffer());
    return new Response(null, { status: 200 });
  }
  if (url.endsWith("/sent")) return json(200, {});
  return json(404, { message: "Not found." });
}

async function device(token = TOKEN): Promise<WebDevice> {
  const box = await generateBoxKeys();
  devicePub = box.pub;
  return { deviceId: DEVICE_ID, token, server: SERVER, box, hosts: [{ hostId: HOST_ID, name: "PC", boxPub: host.keys.pub, pairedAt: 0 }] };
}

let clients: Client[] = [];
beforeEach(async () => {
  relay = { sent: [], auths: [], urls: [], put: null, socketUrl: "" };
  host = {
    keys: await generateBoxKeys(), session: null, calls: [], ws: null, bye: null, missed: 0, answerAfter: 0,
    handshakes: 0, sentAt: [], lost: [], backAfter: {}, ended: [],
  };
  g.WebSocket = FakeSocket;
  g.fetch = fakeFetch;
});
afterEach(() => {
  for (const c of clients) c.close();
  clients = [];
  g.WebSocket = saved.WebSocket;
  g.fetch = saved.fetch;
});
const client = async (token?: string) => { const c = new Client(await device(token)); clients.push(c); return c; };

/** Every frame the relay got, and everything else it got, as text. */
const relayText = () => JSON.stringify(relay.sent);

describe("the web app's client through the relay (GA-396)", () => {
  it("connect: Reverb at /app/<key> on the fake's own ws://, the channel authorised with the device's token, the handshake, then watch", async () => {
    const c = await client();
    await c.connect(HOST_ID);
    expect(relay.socketUrl).toMatch(new RegExp(`^ws://127\\.0\\.0\\.1:41234/app/${APP_KEY}\\?protocol=7`));
    expect(relay.auths).toEqual([{ auth: `Bearer ${TOKEN}`, body: JSON.stringify({ socket_id: "123.456", channel_name: CHANNEL }) }]);
    expect(relay.sent.find((s) => s.event === "pusher:subscribe")?.data).toEqual({ channel: CHANNEL, auth: `${APP_KEY}:signature` });
    expect(c.hosts()).toEqual([{ id: HOST_ID, name: "PC", state: "connected", message: null, scope: "full" }]);
    // the client asked for the chat's events (a sealed watch message after the handshake)
    await expect.poll(() => relay.sent.filter((s) => s.event === "client-m").length).toBe(2);
  });

  it("call: the host's answer comes back, its event reaches on(), and nothing readable reached the relay", async () => {
    const c = await client();
    const heard: unknown[] = [];
    c.on(HOST_ID, "chat-events", (p) => heard.push(p));
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: SECRET_TEXT })).toEqual({ sent: true });
    expect(heard).toEqual([{ thread: "t1", text: "The Chief's answer" }]);
    expect(host.calls).toEqual([{ cmd: "send_chat", args: { threadId: "t1", text: SECRET_TEXT } }]);
    const text = relayText();
    for (const readable of [SECRET_TEXT, "send_chat", "threadId", "chat-events", "watch", "hersir-web", "scope_seen"]) expect(text).not.toContain(readable);
    for (const s of relay.sent.filter((x) => x.event === "client-m")) expect(Object.keys(s.data as object).sort()).toEqual(["d", "n", "of", "p", "s"]);
  });

  it("a host's refusal comes back as its sentence", async () => {
    const c = await client();
    await expect(c.call(HOST_ID, "delete_everything", {})).rejects.toThrow("PC doesn't know that.");
  });

  it("upload: the file goes to R2 sealed, the host opens it with its own blob key and answers with its remote: path", async () => {
    const c = await client();
    const photo = new File([`\x89PNG\r\n${PHOTO_MARK}`.repeat(50)], "photo.png", { type: "image/png" });
    const path = await c.upload(HOST_ID, photo);
    expect(path).toBe("remote:0193a5b0-7c1e-7d2a-9f00-00000000b001/photo.png");
    expect(relay.urls.map((u) => u.replace(/\?.*/, ""))).toEqual(expect.arrayContaining([
      `POST ${SERVER}/api/v1/relay/blobs`, "PUT https://acct.eu.r2.cloudflarestorage.com/put", `POST ${SERVER}/api/v1/relay/blobs/0193a5b0-7c1e-7d2a-9f00-00000000b001/sent`,
    ]));
    const take = host.calls.find((x) => x.cmd === "remote_take_upload")!;
    expect(take.args).toMatchObject({ blobId: "0193a5b0-7c1e-7d2a-9f00-00000000b001", name: "photo.png", bytes: photo.size });
    // R2 and the relay got nothing readable: not the photo's bytes, not its name
    expect(relay.put!.length).toBe(photo.size + 16);
    expect(new TextDecoder("latin1").decode(relay.put!)).not.toContain(PHOTO_MARK);
    expect(relayText()).not.toContain("photo.png");
    expect(relayText()).not.toContain(PHOTO_MARK);
  });

  it("a file over 100 MB is refused before anything is sent", async () => {
    const c = await client();
    const big = { size: 104_857_601, name: "big.mov" } as unknown as File;
    await expect(c.upload(HOST_ID, big)).rejects.toThrow("Files from another device can be up to 100 MB.");
    expect(relay.urls).toEqual([]);
  });

  it("a host's bye 'removed' ends the session with its sentence, and calls after it are refused at once", async () => {
    const c = await client();
    host.bye = "removed";
    await c.call(HOST_ID, "say_bye", {}).catch(() => {});
    await expect.poll(() => c.hosts()[0].state).toBe("removed");
    expect(c.hosts()[0].message).toBe(removed("PC"));
    const before = relay.sent.length;
    await expect(c.call(HOST_ID, "list_chat_threads", {})).rejects.toThrow("This device was removed from PC.");
    expect(relay.sent.length).toBe(before);
  });

  it("a token Hersir Cloud doesn't take: the host shows the relay's own reason, not only that it is offline", async () => {
    const c = await client("stale-token");
    await expect(c.connect(HOST_ID)).rejects.toThrow("This device was removed or signed out of Hersir Cloud.");
    expect(c.hosts()[0]).toMatchObject({ state: "offline", message: "This device was removed or signed out of Hersir Cloud." });
  });
});

describe("GA-397 QA: a handshake without an answer, and Hersir Cloud's code for a removed device", () => {
  /** The handshakes the relay got: each one's session id. */
  const handshakes = () => relay.sent.filter((s) => s.event === "client-m" && (s.data as Frame).n === 0).map((s) => (s.data as Frame).s);

  it("a computer that misses the first handshake (it listens a moment after it added the phone) gets a new one, and the session starts on its answer", async () => {
    host.missed = 1;
    const c = await client();
    const t0 = Date.now();
    await c.connect(HOST_ID);
    expect(Date.now() - t0).toBeGreaterThanOrEqual(RESEND_EVERY - 50);
    expect(c.hosts()[0]).toMatchObject({ state: "connected", message: null });
    // a new handshake, never the same frame again (a host ends a session whose first frame comes twice)
    const sent = handshakes();
    expect(sent).toHaveLength(2);
    expect(new Set(sent).size).toBe(2);
    expect(host.session).not.toBeNull();
    // the session works, and no handshake follows once it is up
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: "hi" })).toEqual({ sent: true });
    await new Promise((r) => setTimeout(r, RESEND_EVERY + 300));
    expect(handshakes()).toHaveLength(2);
  }, 15_000);

  it("a computer that answers at once gets one handshake only", async () => {
    const c = await client();
    await c.connect(HOST_ID);
    await new Promise((r) => setTimeout(r, RESEND_EVERY + 300));
    expect(handshakes()).toHaveLength(1);
  }, 10_000);

  it("a computer whose answer takes longer than the resend (a slow phone network: 2.5 s there and back) still connects within the 10 s", async () => {
    // before the resend (GA-396), any answer within HANDSHAKE_LIMIT started the session
    host.answerAfter = RESEND_EVERY + 500;
    const c = await client();
    await expect(c.connect(HOST_ID)).resolves.toBeUndefined();
    expect(c.hosts()[0].state).toBe("connected");
    // QA round 3: the phone's session is the one the host kept (the newest handshake's), so a call works
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: "hi" })).toEqual({ sent: true });
    expect(host.ended).toEqual([]);
  }, 15_000);

  it("Hersir Cloud's refusal { error: 'removed' } on the channel's sign-in comes back with its code, which main.ts turns into the account page's sentence", async () => {
    for (const token of ["removed-on-account-page", "removed-nested"]) {
      const c = await client(token);
      const err = await c.connect(HOST_ID).then(() => null, (e: unknown) => e as { status?: number; code?: string | null });
      expect(err, token).toMatchObject({ status: 401, code: "removed" });
    }
  });
});

// GA-397 QA round 3: the resend keeps every handshake it sent (sent at 0, 2 and 6 s, within HANDSHAKE_LIMIT), takes the
// session of the newest one answered, the one the host (PC) keeps, and waits ANSWER_GRACE past an older one's answer for
// the newest one's. The fake host plays PC: it keeps the session of the newest handshake it got, and ends it on a message
// from another session or on its first frame again (host.ended).
describe("GA-397 QA round 3: slow answers to the resent handshakes", () => {
  const handshakes = () => relay.sent.filter((s) => s.event === "client-m" && (s.data as Frame).n === 0).map((s) => (s.data as Frame).s);
  /** When each handshake was sent, from the first. */
  const sentAfter = () => host.sentAt.map((t) => t - host.sentAt[0]);
  const sleepUntil = (t: number) => new Promise((r) => setTimeout(r, Math.max(0, t - Date.now())));
  /** Every state the host went through, in order. */
  const states = (c: Client) => {
    const seen: string[] = [];
    c.onChange(() => { const s = c.hosts()[0]?.state; if (s && seen[seen.length - 1] !== s) seen.push(s); });
    return seen;
  };

  it("2.5 s there and back: the newest handshake's answer starts the session at about 4.5 s, two handshakes only, the host keeps that session and a call works", async () => {
    host.answerAfter = 2_500;
    const c = await client();
    const seen = states(c);
    const t0 = Date.now();
    await c.connect(HOST_ID);
    const took = Date.now() - t0;
    expect(took).toBeGreaterThanOrEqual(RESEND_EVERY + 2_500 - 100);
    // on the newest one's answer at once, not after waiting past the first answer (that would be about 5.5 s)
    expect(took).toBeLessThan(RESEND_EVERY + 2_500 + ANSWER_GRACE - 300);
    expect(seen).toEqual(["connecting", "connected"]);
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: "hi" })).toEqual({ sent: true });
    // no third handshake (it would go at 6 s): the first answer stopped the resends
    await sleepUntil(t0 + 3 * RESEND_EVERY + 700);
    expect(handshakes()).toHaveLength(2);
    expect(new Set(handshakes()).size).toBe(2);
    expect(sentAfter()[1]).toBeGreaterThanOrEqual(RESEND_EVERY - 50);
    expect(host.ended).toEqual([]);
    expect(c.hosts()[0]).toMatchObject({ state: "connected", message: null });
  }, 20_000);

  it("7 s there and back: handshakes at 0, 2 and 6 s, Connecting… past the 10 s instead of offline, the session of the newest one at about 13 s, and a call works", async () => {
    host.answerAfter = 7_000;
    const c = await client();
    const seen = states(c);
    const t0 = Date.now();
    const done = c.connect(HOST_ID);
    await sleepUntil(t0 + HANDSHAKE_LIMIT + 500);
    expect(c.hosts()[0]).toMatchObject({ state: "connecting", message: null });
    await done;
    const took = Date.now() - t0;
    expect(took).toBeGreaterThanOrEqual(6_000 + 7_000 - 100);
    expect(took).toBeLessThan(6_000 + 7_000 + ANSWER_GRACE - 300);
    expect(seen).toEqual(["connecting", "connected"]);
    expect(handshakes()).toHaveLength(3);
    expect(new Set(handshakes()).size).toBe(3);
    const at = sentAfter();
    expect(at[1]).toBeGreaterThanOrEqual(RESEND_EVERY - 50);
    expect(at[1]).toBeLessThan(RESEND_EVERY + 500);
    expect(at[2]).toBeGreaterThanOrEqual(3 * RESEND_EVERY - 50);
    expect(at[2]).toBeLessThan(3 * RESEND_EVERY + 500);
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: "hi" })).toEqual({ sent: true });
    expect(host.ended).toEqual([]);
  }, 30_000);

  it("the newest handshake never reaches the host (3 s to answer): the older one's session is taken once its grace is over, at about 6 s, and a call works", async () => {
    host.answerAfter = 3_000;
    host.lost = [1];
    const c = await client();
    const t0 = Date.now();
    await c.connect(HOST_ID);
    const took = Date.now() - t0;
    // the first answer at 3 s; the newest was sent 2 s after the first, so its answer was due at 5 s, plus the grace
    expect(took).toBeGreaterThanOrEqual(RESEND_EVERY + 3_000 + ANSWER_GRACE - 100);
    expect(took).toBeLessThan(RESEND_EVERY + 3_000 + ANSWER_GRACE + 800);
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: "hi" })).toEqual({ sent: true });
    await sleepUntil(t0 + 3 * RESEND_EVERY + 700);
    expect(handshakes()).toHaveLength(2);
    expect(host.ended).toEqual([]);
    expect(c.hosts()[0].state).toBe("connected");
  }, 20_000);

  it("a late answer to a handshake whose session wasn't taken is let go, and the session that runs goes on", async () => {
    // the host gets both at once; the first one's answer takes 4 s to come back, the second one's (sent at 2 s) none
    host.backAfter = { 0: 4_000 };
    host.missed = 0;
    const c = await client();
    const seen = states(c);
    const t0 = Date.now();
    await c.connect(HOST_ID);
    expect(Date.now() - t0).toBeLessThan(RESEND_EVERY + 800);
    expect(handshakes()).toHaveLength(2);
    // the first handshake's answer comes at 4 s, after the session started
    await sleepUntil(t0 + 4_000 + 500);
    expect(c.hosts()[0]).toMatchObject({ state: "connected", message: null });
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: "hi" })).toEqual({ sent: true });
    expect(seen).toEqual(["connecting", "connected"]);
    expect(host.ended).toEqual([]);
  }, 15_000);

  it("a computer that answers none: three handshakes, all new, at 0, 2 and 6 s, then offline at 10 s with its sentence", async () => {
    host.missed = 99;
    const c = await client();
    const seen = states(c);
    const t0 = Date.now();
    await expect(c.connect(HOST_ID)).rejects.toThrow("PC is offline.");
    const took = Date.now() - t0;
    expect(took).toBeGreaterThanOrEqual(HANDSHAKE_LIMIT - 100);
    expect(took).toBeLessThan(HANDSHAKE_LIMIT + 800);
    expect(handshakes()).toHaveLength(3);
    expect(new Set(handshakes()).size).toBe(3);
    expect(sentAfter()[2]).toBeGreaterThanOrEqual(3 * RESEND_EVERY - 50);
    expect(seen).toEqual(["connecting", "offline"]);
    expect(c.hosts()[0]).toMatchObject({ state: "offline", message: "PC is offline." });
    // and no handshake after it
    await new Promise((r) => setTimeout(r, 1_000));
    expect(handshakes()).toHaveLength(3);
  }, 20_000);
});

// HT-150 QA (C7): the phone asks a computer that sleeps again now and then (main.ts, every 30 s and when the PWA shows
// again) with connect(hostId, true): the host stays offline while it is asked, so the chat's band doesn't come and go,
// and goes to connected once it answers. A host that isn't offline still shows Connecting… as before.
describe("HT-150 QA: asking a computer asleep again, quietly", () => {
  const states = (c: Client) => {
    const seen: string[] = [];
    c.onChange(() => { const s = c.hosts()[0]?.state; if (s && seen[seen.length - 1] !== s) seen.push(s); });
    return seen;
  };

  it("a computer that is offline stays offline while it is asked again, and while it still doesn't answer; once it answers, connected, and a call works", async () => {
    host.missed = 99;
    const c = await client();
    const seen = states(c);
    await expect(c.connect(HOST_ID)).rejects.toThrow("PC is offline.");
    expect(seen).toEqual(["connecting", "offline"]);
    // still asleep: asked quietly, it stays offline the whole time
    const asked = c.connect(HOST_ID, true);
    expect(c.hosts()[0].state).toBe("offline");
    await expect(asked).rejects.toThrow("PC is offline.");
    expect(seen).toEqual(["connecting", "offline"]);
    // it woke: asked quietly again, offline until the session is up, then connected
    host.missed = 0;
    const woke = c.connect(HOST_ID, true);
    expect(c.hosts()[0].state).toBe("offline");
    await woke;
    expect(seen).toEqual(["connecting", "offline", "connected"]);
    expect(await c.call(HOST_ID, "send_chat", { threadId: "t1", text: "Waited for PC" })).toEqual({ sent: true });
  }, 30_000);

  it("a host that isn't offline shows Connecting… even when asked quietly", async () => {
    const c = await client();
    const seen = states(c);
    await c.connect(HOST_ID, true);
    expect(seen).toEqual(["connecting", "connected"]);
  }, 10_000);
});
