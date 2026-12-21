// The PWA's client (research 5.8, *The PWA's client*; GA-396): the device's sessions with its hosts, through Hersir Cloud's
// relay (Reverb, reverb.ts), end to end encrypted (noise.ts). Card 3 and later screens rely on it:
//
// - `sync(hosts)` (HT-178): the account's computers as Hersir Cloud lists them now (pair.ts `computers`): a new one gets a
//   link, one whose keys changed (it signed in again) a new session, one gone from the list is dropped. One listed as
//   signed out is `signed_out` and never tried; one listed as offline, or with Use from other devices off, shows so until
//   a session with it is up;
// - `connect(hostId)`: a session with that host (the handshake through `private-remote.<host id>.<device id>`); HT-150:
//   `connect(hostId, true)` asks a host that is offline again without showing it as connecting meanwhile (the phone's
//   check whether a computer asleep woke, main.ts), so the chat's band doesn't come and go;
// - `call(hostId, cmd, args)`: one of the host's commands, as the app's `invoke` sends it; its answer, or the host's
//   sentence as an Error. An answer over the session's 1 MiB comes as a blob and is read here;
// - `on(hostId, event, f)`: the host's events (`watch`);
// - `upload(hostId, file)`: a file of up to 100 MB to the host, sealed with the session's blob key: its `remote:` path,
//   which `check_files` and `send_chat` take;
// - `blob(hostId, answer)`: a file the host answered with (`open_file`, `remote_file`, `screenshot_bytes`).
//
// Like the desktop as a device (src-tauri/src/remote/noise.rs): a handshake that gets no answer in 10 seconds shows the
// host as offline; a quiet session asks the host whether it is there every 20 seconds, and one that doesn't answer in 15
// counts as offline; a call to a host that is off is refused with that host's sentence, and nothing is queued.
import {
  BLOB_SALT, DeviceHandshake, MAX_FILE, Session, SessionEnded, TOO_LARGE, VERSION, fromBase64, openBlob, random, sealBlob, sealedLen,
  toBase64, type Frame,
} from "./noise";
import { CloudError } from "./errors";
import { Reverb } from "./reverb";
import type { WebDevice, WebHost } from "./device";

/** This web app's version, as its session says it: the app's own. */
export const APP_VERSION: string = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "0.0.0";
/** The oldest host this web app talks to (the app's `remote::MIN_VERSION`). */
export const MIN_VERSION = "0.22.0";
/** The host's events the web app watches: what the Chief's chat listens to. */
export const WATCH = ["rows-changed", "runs-changed", "chat-changed", "chat-events"] as const;
/** The commands a host answers with a file. */
export const FILES_OUT = ["open_file", "remote_file", "screenshot_bytes"];
/** A host that answers none of the handshakes within this time is offline. */
export const HANDSHAKE_LIMIT = 10_000;
/** A handshake without an answer is sent again, as a new one, after this time, and each next one after twice the wait
 *  before (2 s, then 4 s) within `HANDSHAKE_LIMIT` (GA-397): a computer that just added this phone listens on its channel
 *  only a moment after Hersir Cloud says it was added, so the first may reach nobody. Never the same frame twice: a host
 *  ends a session whose first frame comes again (a replay).
 *
 *  Every handshake's answer counts, so a slow network whose answer takes longer than this still connects. A host keeps
 *  the session of the newest handshake it got, though, so once an older one is answered no new one is sent, and the
 *  phone waits for the answer to the newest one it sent (`ANSWER_GRACE`) and takes that session. */
export const RESEND_EVERY = 2_000;
/** After the answer to an older handshake: how long the phone waits for the newest one's answer, on top of the time
 *  the first answer took to come back. If it doesn't come, the newest answer that came is taken. */
export const ANSWER_GRACE = 1_000;
export const CALL_LIMIT = 60_000;
export const TAKE_LIMIT = 30 * 60_000;
export const PROBE_EVERY = 20_000;
export const PROBE_LIMIT = 15_000;

export type HostState = "connecting" | "connected" | "offline" | "remote_off" | "old_version" | "removed" | "signed_out";
/** A host as the web app shows it. */
export type HostInfo = { id: string; name: string; state: HostState; message: string | null; scope: string | null };
/** A host's answer that is a file. */
export type BlobAnswer = { blob_id: string; bytes: number; sha256: string; mime: string; name?: string; salt: string };

// ---- the hosts' sentences, word for word as src-tauri/src/remote/mod.rs ----
export const removed = (host: string) => `This device was removed from ${host}.`;
export const offline = (host: string) => `${host} is offline.`;
export const remoteOff = (host: string) => `Remote use is off on ${host}.`;
export const oldVersion = (host: string) => `Update Hersir on ${host} to use it from here.`;
export const wentOffline = (host: string) => `${host} went offline before it answered. Check on ${host} whether it was done.`;
/** HT-178: a computer the account lists as signed out or removed (pair.ts `SIGNED_OUT_LINE`). */
export const signedOutHost = (host: string) => `${host} is signed out. Sign in on that computer.`;
/** A computer the account doesn't list (it was never one of its own, or it was removed a moment ago). */
export const NOT_LISTED = "That computer isn't signed in to your Hersir Cloud account.";

/** How a computer shows before a session with it is up, from how the account lists it. */
function listedState(h: WebHost): { state: HostState; message: string | null } {
  if (h.signedOut || h.boxPub.length !== 32) return { state: "signed_out", message: signedOutHost(h.name) };
  if (h.online === false) return { state: "offline", message: offline(h.name) };
  if (h.online && h.remoteOn === false) return { state: "remote_off", message: remoteOff(h.name) };
  return { state: "connecting", message: null };
}

/** Whether two computers' keys are the same. */
function sameKey(a: Uint8Array | undefined, b: Uint8Array | undefined): boolean {
  if (!a || !b) return a === b;
  return a.length === b.length && a.every((x, i) => x === b[i]);
}

/** A version's numbers: "hersir-desktop 0.22.1" → [0, 22, 1]. */
export function version(v: string): number[] {
  const last = v.trim().split(" ").pop() ?? "";
  return last.replace(/^[^0-9]*/, "").split(/[.+-]/).slice(0, 3).map((p) => parseInt(p, 10) || 0);
}

export function older(a: string, b: string): boolean {
  const x = version(a), y = version(b);
  for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) < (y[i] ?? 0);
  return false;
}

type Waiting = { resolve: (v: unknown) => void; reject: (e: Error) => void; timer: ReturnType<typeof setTimeout>; cmd: string };

/** A session that is starting: the handshakes sent for it, and the newest answer so far (see `RESEND_EVERY`). */
type Pending = {
  /** Every handshake sent, oldest first, with when it was sent. */
  sent: { hs: DeviceHandshake; at: number }[];
  /** The answer to the newest handshake answered so far, while the phone waits for the newest one sent. */
  got: { i: number; frame: Frame } | null;
  timers: Set<ReturnType<typeof setTimeout>>;
  resolve: () => void;
  reject: (e: Error) => void;
};

/** Runs `f` after `ms`, unless the pending handshake's timers are stopped first. */
function later(p: Pending, f: () => void, ms: number) {
  const t = setTimeout(() => { p.timers.delete(t); f(); }, ms);
  p.timers.add(t);
}

function stopTimers(p: Pending) {
  for (const t of p.timers) clearTimeout(t);
  p.timers.clear();
}

class Link {
  host: WebHost;
  state: HostState = "connecting";
  message: string | null = null;
  scope: string | null = null;
  session: Session | null = null;
  /** The handshakes on their way (see `RESEND_EVERY`). */
  pending: Pending | null = null;
  connecting: Promise<void> | null = null;
  nextId = 0;
  waiting = new Map<number, Waiting>();
  listeners = new Map<string, Set<(payload: unknown) => void>>();
  lastIn = 0;
  probe: { id: number; at: number } | null = null;
  /** Messages are handled one at a time, in the order their frames came. */
  chain: Promise<unknown> = Promise.resolve();
  constructor(host: WebHost) {
    this.host = host;
    const { state, message } = listedState(host);
    this.state = state;
    this.message = message;
  }
}

/** The device's sessions with its hosts. */
export class Client {
  private device: WebDevice & { socket?: string };
  private links = new Map<string, Link>();
  private reverb: Reverb | null = null;
  private reverbing: Promise<Reverb> | null = null;
  private subscribed = new Set<string>();
  private changed = new Set<() => void>();
  private ticker: ReturnType<typeof setInterval> | null = null;
  /** The key each blob answer was sealed with, taken from its session when it came. */
  private blobKeys = new WeakMap<object, CryptoKey>();

  constructor(device: WebDevice & { socket?: string }) {
    this.device = device;
    for (const h of device.hosts) this.links.set(h.hostId, new Link(h));
  }

  get deviceId(): string {
    return this.device.deviceId;
  }

  /** The hosts, and how each is now. */
  hosts(): HostInfo[] {
    return [...this.links.values()].map((l) => ({ id: l.host.hostId, name: l.host.name, state: l.state, message: l.message, scope: l.scope }));
  }

  /** One more computer of the account (GA-397): its session starts with the next `connect`. One with the same id is
   *  replaced, and its session ends. */
  addHost(host: WebHost) {
    const id = host.hostId.trim().toLowerCase();
    const old = this.links.get(id);
    if (old) this.end(old, offline(old.host.name), "offline");
    this.links.set(id, new Link({ ...host, hostId: id }));
    this.moved();
  }

  /** HT-178: the account's computers as Hersir Cloud lists them now. A new one is added; one whose keys changed, or that
   *  was signed out and is back (or the other way), starts again; one gone from the list is dropped (`gone`). The others
   *  keep their sessions and take their new name; while no session is up, how the list has them shows. */
  sync(hosts: WebHost[], gone = NOT_LISTED) {
    const ids = new Set<string>();
    for (const h of hosts) {
      const id = h.hostId.trim().toLowerCase();
      ids.add(id);
      const host = { ...h, hostId: id };
      const l = this.links.get(id);
      const out = (x: WebHost) => !!x.signedOut || x.boxPub.length !== 32;
      if (!l) { this.links.set(id, new Link(host)); continue; }
      if (!sameKey(l.host.boxPub, host.boxPub) || out(l.host) !== out(host)) {
        this.end(l, offline(l.host.name), "offline");
        const ch = this.channel(id);
        if (this.subscribed.delete(ch)) this.reverb?.unsubscribe(ch);
        const next = new Link(host);
        // the events the screens listen to stay theirs
        next.listeners = l.listeners;
        this.links.set(id, next);
        continue;
      }
      l.host = host;
      if (!l.session && !l.connecting && !l.pending) {
        const { state, message } = listedState(host);
        // a host that ended the session itself (an older Hersir; one that took this device for removed) stays so until it
        // is tried again (Check again), so it isn't asked again and again
        const kept = (l.state === "old_version" || l.state === "removed") && state !== "signed_out";
        // one this page found asleep stays so while it is asked again quietly (HT-150: the chat's band doesn't come and go)
        const quietly = l.state === "offline" && state === "connecting";
        if (!kept && !quietly) { l.state = state; l.message = message; }
      }
    }
    for (const id of [...this.links.keys()]) if (!ids.has(id)) this.dropHost(id, gone, false);
    this.moved();
  }

  /** Forgets a host (it left the account): its session ends, its calls get `why`. */
  dropHost(hostId: string, why = NOT_LISTED, tell = true) {
    const id = hostId.trim().toLowerCase();
    const l = this.links.get(id);
    if (!l) return;
    this.end(l, why, "removed");
    this.links.delete(id);
    const ch = this.channel(id);
    if (this.subscribed.delete(ch)) this.reverb?.unsubscribe(ch);
    if (tell) this.moved();
  }

  /** Hears Hersir Cloud refusing a host's channel (GA-397): 401 when this device's token no longer works, 403 when the
   *  host and this device aren't paired any more (or the host's Remote is off). */
  onRefused: (hostId: string, e: CloudError) => void = () => {};

  /** Hears Hersir Cloud's events on the account's channel (GA-397), such as `device.removed { id }`: a computer removed
   *  this device, or the account page did. Only a device that signed in knows its account. */
  onAccount: (event: string, data: unknown) => void = () => {};

  /** HT-137: Hersir Cloud's events on the other channels this device listens on (a workspace's, `private-workspace.<ws>`). */
  onChannel: (channel: string, event: string, data: unknown) => void = () => {};

  /** HT-138: the connection to Reverb came up (true) or went (false). */
  onRelay: (up: boolean) => void = () => {};

  /** HT-138: whether the connection to Reverb is up now. */
  relayUp(): boolean {
    return !!this.reverb?.open;
  }

  /** HT-138: tries to reach Reverb when nothing else does (a workspace's board with no computer to talk to). */
  relay() {
    this.connectRelay().catch(() => {});
  }
  private watched = new Set<string>();

  /** HT-137: listens on `channel` too (a workspace's), now and on each new relay connection. A refused one is left. */
  watch(channel: string) {
    if (this.watched.has(channel)) return;
    this.watched.add(channel);
    if (this.reverb?.open) this.join(this.reverb, channel);
  }

  private join(rv: Reverb, channel: string) {
    if (this.subscribed.has(channel)) return;
    this.subscribed.add(channel);
    rv.subscribe(channel).catch(() => { this.subscribed.delete(channel); });
  }

  private accountChannel(): string | null {
    return this.device.account?.id ? `private-account.${this.device.account.id}` : null;
  }

  /** Joins the account's channel on a new relay connection. */
  private watchAccount(rv: Reverb) {
    for (const w of this.watched) this.join(rv, w);
    const ch = this.accountChannel();
    if (!ch || this.subscribed.has(ch)) return;
    this.subscribed.add(ch);
    rv.subscribe(ch).catch((e) => {
      this.subscribed.delete(ch);
      if (e instanceof CloudError && e.status === 401) { try { this.onRefused("", e); } catch { /* the listener's own */ } }
    });
  }

  /** Hears every change of a host's state; returns the way to stop. */
  onChange(f: () => void): () => void {
    this.changed.add(f);
    return () => this.changed.delete(f);
  }

  private moved() {
    for (const f of [...this.changed]) { try { f(); } catch { /* a listener's own error */ } }
  }

  private link(hostId: string): Link {
    const l = this.links.get(hostId.trim().toLowerCase());
    if (!l) throw new Error(NOT_LISTED);
    return l;
  }

  private channel(hostId: string): string {
    return `private-remote.${hostId}.${this.device.deviceId}`;
  }

  // ---- Hersir Cloud ----

  /** One call to Hersir Cloud's API (`/api/v1`) with the device's token: its JSON answer, or its sentence as an Error. */
  async api(method: string, path: string, body?: unknown): Promise<unknown> {
    const r = await fetch(`${this.device.server}/api/v1${path}`, {
      method,
      headers: { Authorization: `Bearer ${this.device.token}`, Accept: "application/json", ...(body !== undefined ? { "Content-Type": "application/json" } : {}) },
      body: body !== undefined ? JSON.stringify(body) : undefined,
      credentials: "omit",
      cache: "no-store",
    });
    const text = await r.text();
    let doc: unknown = null;
    try { doc = text.trim() ? JSON.parse(text) : null; } catch { /* not JSON */ }
    if (!r.ok) {
      const m = (doc as { message?: unknown } | null)?.message;
      if (r.status === 413) throw new Error(TOO_LARGE);
      throw new Error(typeof m === "string" && m ? m : `Hersir Cloud answered ${r.status} to ${method} ${path}.`);
    }
    return doc;
  }

  private connectRelay(): Promise<Reverb> {
    if (this.reverb?.open) return Promise.resolve(this.reverb);
    if (this.reverbing) return this.reverbing;
    const rv = new Reverb({ server: this.device.server, socket: this.device.socket, version: APP_VERSION, token: () => this.device.token });
    rv.onEvent = (e) => {
      const account = this.accountChannel();
      if (account && e.channel === account) {
        try { this.onAccount(e.event, e.data); } catch { /* the listener's own */ }
        return;
      }
      if (e.channel && this.watched.has(e.channel)) {
        try { this.onChannel(e.channel, e.event, e.data); } catch { /* the listener's own */ }
        return;
      }
      if (e.event !== "client-m" || !e.channel) return;
      const prefix = "private-remote.";
      const suffix = `.${this.device.deviceId}`;
      if (!e.channel.startsWith(prefix) || !e.channel.endsWith(suffix)) return;
      const hostId = e.channel.slice(prefix.length, e.channel.length - suffix.length);
      const l = this.links.get(hostId);
      if (l) this.frame(l, e.data as Frame);
    };
    rv.onClose = () => {
      if (this.reverb === rv) this.reverb = null;
      this.subscribed.clear();
      for (const l of this.links.values()) if (l.state !== "signed_out") this.end(l, wentOffline(l.host.name), "offline");
      this.moved();
      try { this.onRelay(false); } catch { /* the listener's own */ }
    };
    this.reverbing = rv.connect().then(() => {
      this.reverb = rv;
      this.watchAccount(rv);
      try { this.onRelay(true); } catch { /* the listener's own */ }
      return rv;
    }).finally(() => { this.reverbing = null; });
    if (!this.ticker) this.ticker = setInterval(() => this.tick(), 1000);
    return this.reverbing;
  }

  // ---- sessions ----

  /** A session with a host: started unless one runs, or waits for the one starting. `quiet` (HT-150): a host that is
   *  offline stays so until its session is up, instead of connecting meanwhile. */
  connect(hostId: string, quiet = false): Promise<void> {
    const l = this.link(hostId);
    if (l.session) return Promise.resolve();
    if (l.connecting) return l.connecting;
    // HT-178: signed out or removed on the account: nothing to try until it signs in again (`sync`)
    if (l.state === "signed_out") return Promise.reject(new Error(l.message ?? signedOutHost(l.host.name)));
    if (!quiet || l.state !== "offline") {
      l.state = "connecting";
      l.message = null;
      this.moved();
    }
    l.connecting = this.start(l).finally(() => { l.connecting = null; });
    return l.connecting;
  }

  private async start(l: Link): Promise<void> {
    const name = l.host.name;
    let rv: Reverb;
    try {
      rv = await this.connectRelay();
      const ch = this.channel(l.host.hostId);
      if (!this.subscribed.has(ch)) {
        await rv.subscribe(ch);
        this.subscribed.add(ch);
      }
    } catch (e) {
      const why = String((e as Error).message ?? e);
      this.end(l, why, "offline");
      // the relay's own reason (signed out, removed, not reachable), not just "offline"
      l.message = why;
      this.moved();
      if (e instanceof CloudError) { try { this.onRefused(l.host.hostId, e); } catch { /* the listener's own */ } }
      throw e;
    }
    const payload = { v: VERSION, app: `hersir-web ${APP_VERSION}`, scope_seen: l.scope ?? "full" };
    const ch = this.channel(l.host.hostId);
    const handshake = () => DeviceHandshake.start(this.device.box, l.host.boxPub, l.host.hostId, this.device.deviceId, payload);
    const { handshake: hs, frame } = await handshake();
    await new Promise<void>((resolve, reject) => {
      const p: Pending = { sent: [{ hs, at: Date.now() }], got: null, timers: new Set(), resolve, reject };
      l.pending = p;
      // none of the handshakes answered: offline (once one is answered, `answered` decides when the session starts)
      later(p, () => {
        if (l.pending !== p || p.got) return;
        l.pending = null;
        stopTimers(p);
        l.state = "offline";
        l.message = offline(name);
        this.moved();
        reject(new Error(offline(name)));
      }, HANDSHAKE_LIMIT);
      if (!rv.trigger(ch, "client-m", frame)) {
        stopTimers(p);
        l.pending = null;
        reject(new Error(offline(name)));
        return;
      }
      // no answer yet: a new handshake (never the same frame) after 2 s, then after 4 s, within the limit
      const again = (wait: number) => {
        if (Date.now() + wait - p.sent[0].at >= HANDSHAKE_LIMIT) return;
        later(p, () => {
          if (l.pending !== p || p.got) return;
          handshake().then((next) => {
            if (l.pending !== p || p.got) return;
            p.sent.push({ hs: next.handshake, at: Date.now() });
            rv.trigger(ch, "client-m", next.frame);
            again(wait * 2);
          }).catch(() => { /* the limit says offline */ });
        }, wait);
      };
      again(RESEND_EVERY);
    });
  }

  /** An answer to the `i`th handshake sent. The host keeps the session of the newest handshake it got: the answer to
   *  the newest one sent starts the session at once; an older one's stops the resends and waits for the newest one's,
   *  as long as the first answer took plus `ANSWER_GRACE`, then takes the newest answer that came. */
  private async answered(l: Link, p: Pending, i: number, frame: Frame) {
    if (p.got && p.got.i >= i) return;
    const first = !p.got;
    p.got = { i, frame };
    const newest = p.sent.length - 1;
    if (i === newest) {
      await this.take(l, p);
      return;
    }
    if (!first) return;
    // no new handshake from here on: the limit and the resends are over, the host is there
    stopTimers(p);
    const took = Date.now() - p.sent[i].at;
    const wait = Math.max(0, p.sent[newest].at + took + ANSWER_GRACE - Date.now());
    // in line with the host's frames, as an answer read in `read` is
    later(p, () => { l.chain = l.chain.then(() => this.take(l, p)).catch(() => {}); }, wait);
  }

  /** Starts the session of the newest handshake answered. */
  private async take(l: Link, p: Pending) {
    const name = l.host.name;
    const got = p.got;
    if (l.pending !== p || !got) return;
    l.pending = null;
    stopTimers(p);
    try {
      const { session, payload } = await p.sent[got.i].hs.finish(got.frame);
      const pl = (payload ?? {}) as { v?: unknown; app?: unknown; scope?: unknown; min_device?: unknown };
      const hostApp = typeof pl.app === "string" ? pl.app : "";
      const minDevice = typeof pl.min_device === "string" ? pl.min_device : MIN_VERSION;
      if (pl.v !== VERSION || older(hostApp, MIN_VERSION) || older(APP_VERSION, minDevice)) {
        l.state = "old_version";
        l.message = oldVersion(name);
        this.moved();
        p.reject(new Error(oldVersion(name)));
        return;
      }
      l.session = session;
      l.scope = typeof pl.scope === "string" ? pl.scope : null;
      l.state = "connected";
      l.message = null;
      l.probe = null;
      this.moved();
      await this.send(l, { t: "watch", events: [...WATCH] });
      p.resolve();
    } catch (e) {
      l.state = "offline";
      l.message = offline(name);
      this.moved();
      p.reject(e instanceof Error ? e : new Error(String(e)));
    }
  }

  /** A frame from a host. */
  private frame(l: Link, frame: Frame) {
    l.chain = l.chain.then(() => this.read(l, frame)).catch(() => {});
  }

  private async read(l: Link, frame: Frame) {
    l.lastIn = Date.now();
    const p = l.pending;
    if (p) {
      const i = frame ? p.sent.findIndex((x) => x.hs.sessionId === frame.s) : -1;
      if (i >= 0) await this.answered(l, p, i, frame);
      return;
    }
    const s = l.session;
    if (!s) return;
    // a late answer to a handshake whose session wasn't taken (an older one, or one of an earlier try): not this
    // session's, and no reason to end it (this session's own frames are numbered from 1)
    if (frame && frame.n === 0 && frame.s !== s.id) return;
    let m: unknown;
    try {
      m = await s.receive(frame);
    } catch (e) {
      if (l.session === s) this.end(l, e instanceof SessionEnded ? e.message : String(e), "offline");
      this.moved();
      return;
    }
    if (m === undefined || l.session !== s) return;
    await this.message(l, s, m as Record<string, unknown>);
  }

  private async message(l: Link, s: Session, m: Record<string, unknown>) {
    const name = l.host.name;
    const id = typeof m.id === "number" ? m.id : -1;
    switch (m.t) {
      case "ok":
      case "err": {
        if (l.probe && l.probe.id === id) { l.probe = null; return; }
        const w = l.waiting.get(id);
        if (!w) return;
        l.waiting.delete(id);
        clearTimeout(w.timer);
        if (m.t === "ok") w.resolve(m.v ?? null);
        else w.reject(new Error(typeof m.message === "string" && m.message ? m.message : `${name} refused it.`));
        return;
      }
      case "blob": {
        const w = l.waiting.get(id);
        if (!w) return;
        l.waiting.delete(id);
        clearTimeout(w.timer);
        const a = readBlobAnswer(m);
        if (!a) { w.reject(new Error(`${name}'s answer was a file this Hersir can't read.`)); return; }
        try {
          // the key of this session, which may end before the file is fetched
          const key = await s.takeBlobKey(a.blob_id, fromBase64(a.salt) ?? new Uint8Array());
          this.blobKeys.set(a, key);
        } catch (e) {
          w.reject(e instanceof Error ? e : new Error(String(e)));
          return;
        }
        // an answer over 1 MiB: read here, so the caller gets the answer itself
        if (a.mime === "application/json" && !FILES_OUT.includes(w.cmd)) {
          try {
            const b = await this.fetchBlob(a);
            w.resolve(JSON.parse(await b.text()));
          } catch (e) {
            w.reject(e instanceof Error ? e : new Error(String(e)));
          }
          return;
        }
        w.resolve(a);
        return;
      }
      case "event": {
        if (typeof m.name !== "string") return;
        for (const f of [...(l.listeners.get(m.name) ?? [])]) { try { f(m.payload ?? null); } catch { /* a listener's own error */ } }
        return;
      }
      case "bye": {
        const why = typeof m.why === "string" ? m.why : "quit";
        if (why === "removed") this.end(l, removed(name), "removed");
        else if (why === "remote_off") this.end(l, remoteOff(name), "remote_off");
        else this.end(l, wentOffline(name), "offline");
        this.moved();
        return;
      }
    }
  }

  /** Ends a host's session: the calls on their way get `why`. */
  private end(l: Link, why: string, state: HostState) {
    l.session = null;
    l.probe = null;
    if (l.pending) {
      stopTimers(l.pending);
      l.pending.reject(new Error(why));
      l.pending = null;
    }
    for (const [id, w] of l.waiting) { clearTimeout(w.timer); w.reject(new Error(why)); l.waiting.delete(id); }
    l.state = state;
    l.message = state === "offline" ? offline(l.host.name) : why;
  }

  private async send(l: Link, message: unknown): Promise<void> {
    const s = l.session;
    const rv = this.reverb;
    if (!s || !rv?.open) throw new Error(offline(l.host.name));
    const frames = await s.seal(message);
    const ch = this.channel(l.host.hostId);
    for (const f of frames) if (!rv.trigger(ch, "client-m", f)) throw new Error(offline(l.host.name));
  }

  /** Every second: probes for quiet sessions, and hosts that didn't answer one. */
  private tick() {
    const now = Date.now();
    for (const l of this.links.values()) {
      if (!l.session) continue;
      if (l.probe && now - l.probe.at > PROBE_LIMIT) {
        this.end(l, wentOffline(l.host.name), "offline");
        this.moved();
      } else if (!l.probe && now - l.lastIn > PROBE_EVERY) {
        const id = ++l.nextId;
        l.probe = { id, at: now };
        this.send(l, { t: "call", id, cmd: "remote_ping", args: {} }).catch(() => {});
      }
    }
  }

  /** One of the host's commands: its answer, or its sentence as an Error. A file answer is a `BlobAnswer` (`blob`). */
  async call(hostId: string, cmd: string, args: unknown = {}, timeout = cmd === "remote_take_upload" ? TAKE_LIMIT : CALL_LIMIT): Promise<unknown> {
    const l = this.link(hostId);
    if (l.state === "removed" || l.state === "signed_out" || l.state === "remote_off" || l.state === "old_version") {
      throw new Error(l.message ?? offline(l.host.name));
    }
    await this.connect(hostId);
    const id = ++l.nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        if (l.waiting.delete(id)) reject(new Error(wentOffline(l.host.name)));
      }, timeout);
      l.waiting.set(id, { resolve, reject, timer, cmd });
      this.send(l, { t: "call", id, cmd, args: args ?? {} }).catch((e) => {
        if (l.waiting.delete(id)) { clearTimeout(timer); reject(e instanceof Error ? e : new Error(String(e))); }
      });
    });
  }

  /** Hears one of the host's events (one of `WATCH`); returns the way to stop. */
  on(hostId: string, event: string, f: (payload: unknown) => void): () => void {
    const l = this.link(hostId);
    let set = l.listeners.get(event);
    if (!set) l.listeners.set(event, (set = new Set()));
    set.add(f);
    return () => { set.delete(f); };
  }

  // ---- files ----

  /** Sends a file of up to 100 MB to the host, sealed with the session's blob key: its `remote:` path there. */
  async upload(hostId: string, file: Blob, name = (file as File).name || "file"): Promise<string> {
    if (file.size > MAX_FILE) throw new Error(TOO_LARGE);
    const l = this.link(hostId);
    await this.connect(hostId);
    const s = l.session;
    if (!s) throw new Error(offline(l.host.name));
    const slot = await this.api("POST", "/relay/blobs", { to: l.host.hostId, bytes: sealedLen(file.size) }) as
      { blob_id?: string; url?: string; headers?: Record<string, string> };
    if (!slot?.blob_id || !slot.url) throw new Error("Hersir Cloud's answer to an upload wasn't one Hersir knows.");
    const salt = random(BLOB_SALT);
    const key = await s.takeBlobKey(slot.blob_id, salt);
    const { sealed, sha256, bytes } = await sealBlob(key, file);
    const put = await fetch(slot.url, { method: "PUT", headers: slot.headers ?? {}, body: sealed, credentials: "omit", cache: "no-store" });
    if (!put.ok) throw new Error(put.status === 413 ? TOO_LARGE : `The file couldn't be sent to Hersir Cloud (${put.status}).`);
    await this.api("POST", `/relay/blobs/${encodeURIComponent(slot.blob_id)}/sent`, {});
    const answer = await this.call(hostId, "remote_take_upload", { blobId: slot.blob_id, name, bytes, sha256, salt: toBase64(salt) }) as { path?: unknown };
    if (typeof answer?.path !== "string") throw new Error(`${l.host.name} didn't take the file.`);
    return answer.path;
  }

  private async fetchBlob(a: BlobAnswer): Promise<Blob> {
    const key = this.blobKeys.get(a);
    if (!key) throw new Error("The session with the other computer ended: try again.");
    const at = await this.api("POST", `/relay/blobs/${encodeURIComponent(a.blob_id)}/download`, {}) as { url?: string; bytes?: number };
    if (!at?.url || at.bytes !== sealedLen(a.bytes)) throw new Error("The file from the other computer doesn't open: its size isn't the one the other computer gave.");
    const r = await fetch(at.url, { credentials: "omit", cache: "no-store" });
    if (!r.ok) throw new Error(`Couldn't download a file from the other computer (${r.status}).`);
    const plain = await openBlob(key, new Uint8Array(await r.arrayBuffer()), { bytes: a.bytes, sha256: a.sha256 });
    // the server deletes it after 24 hours anyway
    this.api("DELETE", `/relay/blobs/${encodeURIComponent(a.blob_id)}`).catch(() => {});
    return new Blob([plain], { type: a.mime || "application/octet-stream" });
  }

  /** A file the host answered with, opened and checked. */
  blob(hostId: string, answer: BlobAnswer): Promise<Blob> {
    this.link(hostId);
    return this.fetchBlob(answer);
  }

  /** Ends every session (`bye`) and the relay's connection. */
  close() {
    for (const l of this.links.values()) {
      if (l.session) this.send(l, { t: "bye" }).catch(() => {});
    }
    if (this.ticker) clearInterval(this.ticker);
    this.ticker = null;
    setTimeout(() => this.reverb?.close("the web app closed"), 200);
  }
}

function readBlobAnswer(m: Record<string, unknown>): BlobAnswer | null {
  const { blob_id, bytes, sha256, mime, name, salt } = m;
  if (typeof blob_id !== "string" || typeof bytes !== "number" || typeof sha256 !== "string" || typeof salt !== "string") return null;
  const s = fromBase64(salt);
  if (!s || s.length !== BLOB_SALT) return null;
  return { blob_id, bytes, sha256, mime: typeof mime === "string" ? mime : "application/octet-stream", ...(typeof name === "string" ? { name } : {}), salt };
}
