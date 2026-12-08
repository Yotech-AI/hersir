// Reverb in the browser (PROTOCOL.md, *Reverb*; research 3.15 and 5.8; GA-396): the Pusher protocol (version 7) over a
// WebSocket at `wss://cloud.hersir.dev/app/<key>`, as crates/gizai-cloud-client/src/pusher.rs talks it. It reads the
// connection's `socket_id`, subscribes to a private channel with the signature `POST /broadcasting/auth` gives for the
// device's token, sends client events, answers Reverb's pings and pings it after `activity_timeout` of silence.
//
// `ws://` only for a server on this computer (the fake Hersir Cloud); anywhere else only `wss://`.
import { CloudError, refusalOf } from "./errors";

/** Reverb's public app key on Hersir Cloud (built in, not a secret): pusher.rs's `APP_KEY`. */
export const APP_KEY = "e99e6509832b832ea4bd";
/** The Pusher protocol's version. */
export const PROTOCOL = 7;
/** How long connecting may take (ms). */
export const CONNECT_LIMIT = 15_000;
/** How long Reverb has to answer a ping, and a subscription (ms). */
export const PONG_LIMIT = 30_000;

/** A message from Reverb: an event, on a channel or on the connection. */
export type ReverbEvent = { event: string; channel?: string; data: unknown };

const LOOPBACK = new Set(["127.0.0.1", "localhost", "[::1]", "::1"]);

/** Reverb's address for a server and key: `wss://<host>/app/<key>?protocol=7&client=hersir-web&version=<version>`, or
 *  `ws://` for an http server on this computer. */
export function socketUrl(server: string, key: string, version: string): string {
  const u = new URL(server.trim());
  const scheme = u.protocol === "https:" || u.protocol === "wss:" ? "wss:" : u.protocol === "http:" || u.protocol === "ws:" ? "ws:" : null;
  if (!scheme) throw new Error(`Hersir can't reach Reverb over ${u.protocol.replace(":", "")}`);
  if (scheme === "ws:" && !LOOPBACK.has(u.hostname)) throw new Error(`${server} isn't secure: Hersir only talks to Reverb over wss`);
  const k = key.replace(/[^A-Za-z0-9_-]/g, "");
  return `${scheme}//${u.host}/app/${k}?protocol=${PROTOCOL}&client=hersir-web&version=${encodeURIComponent(version)}&flash=false`;
}

/** Pusher sends `data` as a JSON text; read it as JSON when it is one. */
function readData(d: unknown): unknown {
  if (typeof d !== "string") return d;
  try { return JSON.parse(d); } catch { return d; }
}

export type ReverbOptions = {
  /** Hersir Cloud's address, such as https://cloud.hersir.dev. */
  server: string;
  /** Reverb's socket when it isn't the server's own (a local Reverb on its own port). */
  socket?: string;
  key?: string;
  version: string;
  /** The device's token, for `POST /broadcasting/auth`. */
  token: () => string;
};

type Waiter = { resolve: () => void; reject: (e: Error) => void; timer: ReturnType<typeof setTimeout> };

/** One connection to Reverb. `onEvent` hears every event on a channel (client events included); `onClose` hears that the
 *  connection is gone, after which this object is done. */
export class Reverb {
  private ws: WebSocket | null = null;
  private socketId = "";
  private activity = 120_000;
  private lastIn = Date.now();
  private pinged: number | null = null;
  private timer: ReturnType<typeof setInterval> | null = null;
  private subscribing = new Map<string, Waiter>();
  private closed = false;
  private opts: ReverbOptions;
  onEvent: (e: ReverbEvent) => void = () => {};
  onClose: (why: string) => void = () => {};

  constructor(opts: ReverbOptions) {
    this.opts = opts;
  }

  get id(): string {
    return this.socketId;
  }

  get open(): boolean {
    return !this.closed && this.ws?.readyState === WebSocket.OPEN && !!this.socketId;
  }

  /** Connects, and waits for the connection's id. */
  connect(): Promise<void> {
    const url = socketUrl(this.opts.socket ?? this.opts.server, this.opts.key ?? APP_KEY, this.opts.version);
    return new Promise((resolve, reject) => {
      let settled = false;
      const fail = (why: string) => {
        if (settled) return;
        settled = true;
        clearTimeout(limit);
        this.close(why);
        reject(new Error(`Hersir Cloud's relay can't be reached: ${why}.`));
      };
      const limit = setTimeout(() => fail("it didn't answer in time"), CONNECT_LIMIT);
      let ws: WebSocket;
      try {
        ws = new WebSocket(url);
      } catch (e) {
        fail(String(e));
        return;
      }
      this.ws = ws;
      ws.onmessage = (m) => {
        this.lastIn = Date.now();
        this.pinged = null;
        const e = this.parse(m.data);
        if (!e) return;
        if (!settled) {
          if (e.event === "pusher:error") return fail(errorText(e.data));
          if (e.event !== "pusher:connection_established") return fail(`it sent ${e.event} before the connection's id`);
          const d = e.data as { socket_id?: string; activity_timeout?: number };
          if (!d?.socket_id) return fail("it sent no connection id");
          this.socketId = d.socket_id;
          if (typeof d.activity_timeout === "number" && d.activity_timeout > 0) this.activity = Math.min(d.activity_timeout * 1000, 120_000);
          settled = true;
          clearTimeout(limit);
          this.timer = setInterval(() => this.tick(), 1000);
          resolve();
          return;
        }
        this.event(e);
      };
      ws.onerror = () => fail("the connection failed");
      ws.onclose = (c) => {
        if (!settled) fail(`it closed the connection (${c.code})`);
        else this.close(`the relay closed the connection (${c.code})`);
      };
    });
  }

  private parse(raw: unknown): ReverbEvent | null {
    if (typeof raw !== "string" || raw.length > 128 * 1024) return null;
    try {
      const v = JSON.parse(raw) as { event?: unknown; channel?: unknown; data?: unknown };
      if (typeof v.event !== "string") return null;
      return { event: v.event, channel: typeof v.channel === "string" ? v.channel : undefined, data: readData(v.data) };
    } catch {
      return null;
    }
  }

  private event(e: ReverbEvent) {
    switch (e.event) {
      case "pusher:ping":
        this.send({ event: "pusher:pong", data: {} });
        return;
      case "pusher:pong":
        return;
      case "pusher_internal:subscription_succeeded": {
        const w = e.channel ? this.subscribing.get(e.channel) : undefined;
        if (w && e.channel) { clearTimeout(w.timer); this.subscribing.delete(e.channel); w.resolve(); }
        return;
      }
      case "pusher:subscription_error":
      case "pusher:error": {
        const w = e.channel ? this.subscribing.get(e.channel) : undefined;
        if (w && e.channel) {
          clearTimeout(w.timer);
          this.subscribing.delete(e.channel);
          w.reject(new Error(`Hersir Cloud refused the connection to the other computer: ${errorText(e.data)}.`));
          return;
        }
        break;
      }
    }
    this.onEvent(e);
  }

  private tick() {
    if (this.closed) return;
    const now = Date.now();
    if (this.pinged !== null && now - this.pinged > PONG_LIMIT) {
      this.close("the relay stopped answering");
      return;
    }
    if (this.pinged === null && now - this.lastIn > this.activity) {
      this.pinged = now;
      this.send({ event: "pusher:ping", data: {} });
    }
  }

  private send(v: unknown): boolean {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) return false;
    this.ws.send(JSON.stringify(v));
    return true;
  }

  /** The signature for this connection to subscribe to a private channel: `POST /broadcasting/auth` with the device's
   *  token. */
  private async auth(channel: string): Promise<string> {
    const r = await fetch(`${this.opts.server.replace(/\/+$/, "")}/broadcasting/auth`, {
      method: "POST",
      headers: { Authorization: `Bearer ${this.opts.token()}`, Accept: "application/json", "Content-Type": "application/json" },
      body: JSON.stringify({ socket_id: this.socketId, channel_name: channel }),
      credentials: "omit",
      cache: "no-store",
    });
    const body = await r.json().catch(() => null) as { auth?: string } | null;
    if (!r.ok || !body?.auth) {
      // Hersir Cloud's `error` is the code itself ("removed", "signed_out"); refusalOf reads that and the nested shape
      const { code, message } = refusalOf(body);
      throw new CloudError(r.status === 401 ? "This device was removed or signed out of Hersir Cloud."
        : message || `Hersir Cloud refused the connection to the other computer (${r.status}).`, r.status, code);
    }
    return body.auth;
  }

  /** Subscribes to a private channel, and waits until Reverb says it did. */
  async subscribe(channel: string): Promise<void> {
    const auth = await this.auth(channel);
    await new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => { this.subscribing.delete(channel); reject(new Error("Hersir Cloud's relay didn't answer in time.")); }, PONG_LIMIT);
      this.subscribing.set(channel, { resolve, reject, timer });
      if (!this.send({ event: "pusher:subscribe", data: { channel, auth } })) {
        clearTimeout(timer);
        this.subscribing.delete(channel);
        reject(new Error("Hersir Cloud's relay isn't connected."));
      }
    });
  }

  unsubscribe(channel: string) {
    this.send({ event: "pusher:unsubscribe", data: { channel } });
  }

  /** A client event (`client-…`) on a channel this connection subscribed to; `data` is a JSON object. */
  trigger(channel: string, event: string, data: unknown): boolean {
    return this.send({ event, channel, data });
  }

  close(why = "closed") {
    if (this.closed) return;
    this.closed = true;
    if (this.timer) clearInterval(this.timer);
    for (const [ch, w] of this.subscribing) { clearTimeout(w.timer); w.reject(new Error(`Hersir Cloud's relay closed: ${why}.`)); this.subscribing.delete(ch); }
    try { this.ws?.close(); } catch { /* already closed */ }
    this.ws = null;
    this.onClose(why);
  }
}

function errorText(d: unknown): string {
  const m = (d as { message?: unknown } | null)?.message;
  return typeof m === "string" && m ? m : typeof d === "string" && d ? d : "no reason given";
}
