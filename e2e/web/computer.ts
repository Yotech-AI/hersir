// HT-178: a second computer of the fake Hersir Cloud's account, played by a spec (not a test file: Playwright runs only
// *.spec.ts). It does what a computer's Hersir does that the web app can see, and nothing more:
// - it signs in with the desktop's client (which the fake signs in at once) and registers as a desktop of the account with
//   its own X25519 key (made here with the PWA's own noise.ts) and Use from other devices on;
// - `online()`: its Reverb connection, as Hersir keeps one: the account's private channel (device.added), the session
//   channel of every web device of the account (`private-remote.<its id>.<device id>`), then the account's presence
//   channel, so Hersir Cloud lists it as online and tells the account (`device.online`). It answers a web device's
//   handshake (Noise KK with the key that device registered, as `GET /devices` lists it) and its calls:
//   `remote_ping` and `remote_directory` (its name and projects) as Hersir does, `remote_push_set` quietly, and anything
//   else with its own sentence (it has no chats). `asleep()` closes the connection, as a computer that sleeps;
// - `remove()` removes it on the account (it is listed with `revoked_at`: signed out), and `forget()` takes it off the
//   account as if it had never been on it (web_host's `POST /forget`), which a spec does after each test.
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, type APIRequestContext } from "@playwright/test";
import { CLOUD, CONTROL } from "../../playwright.config";
import { HostHandshake, fromBase64, generateBoxKeys, type BoxKeys, type Frame, type Session } from "../../src/web/noise";
import type { HostProject } from "../../src/types";

/** The desktop's client id (src-tauri/src/cloud.rs): the fake signs it in at once. */
const DESKTOP_CLIENT = "01a21388-1d0c-7e76-9253-3af81455f4d0";
/** The fake Reverb's app key (crates/gizai-cloud-client/src/pusher.rs `APP_KEY`). */
const APP_KEY = "e99e6509832b832ea4bd";
const VERSION = (JSON.parse(readFileSync(new URL("../../package.json", import.meta.url), "utf8")) as { version: string }).version;

const b64url = (b: Buffer) => b.toString("base64").replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const b64 = (b: Uint8Array) => Buffer.from(b).toString("base64");

/** PC's items that wait are dismissed. The specs share PC's one chat: a question an earlier spec left open would be in the
 *  sheet above a computer's text box, whose hint is then "Type your own answer". */
export async function noQuestions(request: APIRequestContext) {
  const r = await request.post(`${CONTROL}/settle`);
  expect(r.ok(), `POST /settle: ${r.status()} ${await r.text()}`).toBe(true);
}

type Listed = { id: string; name: string; kind: string; box_pub: string; revoked_at: number | null };
type Heard = { event: string; channel?: string; data: unknown };

/** Pusher sends `data` as a JSON text: read it as JSON when it is one. */
function readData(d: unknown): unknown {
  if (typeof d !== "string") return d;
  try { return JSON.parse(d); } catch { return d; }
}

/** A project as a computer's `remote_directory` tells it. */
export const project = (key: string, name: string): HostProject => ({ id: `${key.toLowerCase()}-${randomBytes(3).toString("hex")}`, key, name, color: null, repoUrl: null });

export class Computer {
  readonly id: string;
  readonly name: string;
  readonly token: string;
  readonly account: string;
  projects: HostProject[];
  /** The commands web devices sent it, in order. */
  readonly calls: { device: string; cmd: string }[] = [];
  private keys: BoxKeys;
  private ws: WebSocket | null = null;
  private heard: Heard[] = [];
  private devices = new Map<string, Uint8Array>();
  private joined = new Set<string>();
  private sessions = new Map<string, Session>();
  private chains = new Map<string, Promise<unknown>>();

  private constructor(id: string, name: string, token: string, account: string, keys: BoxKeys, projects: HostProject[]) {
    this.id = id; this.name = name; this.token = token; this.account = account; this.keys = keys; this.projects = projects;
  }

  /** `name` signs in and registers as a desktop of the account, with Use from other devices on (`remoteOn`). Not online
   *  until `online()`. */
  static async make(request: APIRequestContext, name: string, projects: HostProject[], { remoteOn = true } = {}): Promise<Computer> {
    const id = randomUUID();
    const verifier = b64url(randomBytes(32));
    const redirect = "http://127.0.0.1:9/callback";
    const q = new URLSearchParams({
      response_type: "code", client_id: DESKTOP_CLIENT, redirect_uri: redirect, scope: "device:register", state: "s",
      code_challenge: b64url(createHash("sha256").update(verifier).digest()), code_challenge_method: "S256",
    });
    const back = await request.get(`${CLOUD}/oauth/authorize?${q}`, { maxRedirects: 0 });
    const code = new URL(back.headers().location).searchParams.get("code")!;
    const tokenAnswer = await request.post(`${CLOUD}/oauth/token`, {
      form: { grant_type: "authorization_code", client_id: DESKTOP_CLIENT, redirect_uri: redirect, code_verifier: verifier, code },
    });
    expect(tokenAnswer.ok(), await tokenAnswer.text()).toBe(true);
    const browser = ((await tokenAnswer.json()) as { access_token: string }).access_token;
    const keys = await generateBoxKeys();
    const r = await request.post(`${CLOUD}/api/v1/devices`, {
      headers: { Authorization: `Bearer ${browser}`, Accept: "application/json" },
      data: { device_id: id, name, platform: "macos", app_version: VERSION, kind: "desktop", box_pub: b64(keys.pub), sign_pub: randomBytes(32).toString("base64") },
    });
    expect(r.ok(), await r.text()).toBe(true);
    const registered = (await r.json()) as { device_token: string; account: { id: string } };
    const c = new Computer(id, name, registered.device_token, registered.account.id, keys, projects);
    if (remoteOn) await c.api("PUT", "/devices/me", { remote_on: true });
    return c;
  }

  /** A call to the fake's API with this computer's token. */
  async api<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
    const r = await fetch(`${CLOUD}/api/v1${path}`, {
      method,
      headers: { Authorization: `Bearer ${this.token}`, Accept: "application/json", ...(body !== undefined ? { "Content-Type": "application/json" } : {}) },
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    const text = await r.text();
    expect(r.ok, `${this.name}: ${method} ${path}: ${r.status} ${text}`).toBe(true);
    return (text ? JSON.parse(text) : null) as T;
  }

  /** Online, as Hersir with Use from other devices on: see the top of this file. */
  async online() {
    this.heard = [];
    const ws = new WebSocket(`${CLOUD.replace(/^http/, "ws")}/app/${APP_KEY}?protocol=7&client=hersir-test&version=${VERSION}&flash=false`);
    this.ws = ws;
    ws.addEventListener("message", (m: MessageEvent) => {
      const e = JSON.parse(String(m.data)) as { event: string; channel?: string; data?: unknown };
      const heard = { event: e.event, channel: e.channel, data: readData(e.data) };
      this.heard.push(heard);
      if (e.event === "pusher:ping") ws.send(JSON.stringify({ event: "pusher:pong", data: {} }));
      else if (e.event === "device.added" && e.channel === `private-account.${this.account}`) void this.joinDevices();
      else if (e.event === "client-m" && e.channel?.startsWith(`private-remote.${this.id}.`)) this.got(e.channel.split(".")[2], heard.data as Frame);
    });
    await expect.poll(() => this.socketId() ?? "", { timeout: 10_000, message: `${this.name} connects to the fake Reverb` }).not.toBe("");
    await this.join(`private-account.${this.account}`);
    await this.joinDevices();
    await this.join(`presence-account.${this.account}`);
  }

  /** Asleep: its connection closes (Hersir Cloud lists it offline and tells the account `device.offline`). */
  async asleep() {
    const ws = this.ws;
    this.ws = null;
    this.joined.clear();
    this.sessions.clear();
    if (!ws) return;
    ws.close();
    await expect.poll(() => ws.readyState, { timeout: 10_000, message: `${this.name}'s connection closes` }).toBe(WebSocket.CLOSED);
  }

  /** Removed on the account (`DELETE /devices/me`): Hersir Cloud lists it with `revoked_at`, so the web app has it signed out. */
  async remove() {
    await this.api("DELETE", "/devices/me", {});
    await this.asleep();
  }

  /** Off the account as if it had never been on it (after each test). */
  async forget(request: APIRequestContext) {
    await this.asleep();
    const r = await request.post(`${CONTROL}/forget?device=${this.id}`);
    expect(r.ok(), `POST /forget: ${r.status()}`).toBe(true);
  }

  /** The commands `device` sent it so far. */
  cmds(device?: string): string[] {
    return this.calls.filter((c) => !device || c.device === device).map((c) => c.cmd);
  }

  private socketId(): string | undefined {
    return (this.heard.find((h) => h.event === "pusher:connection_established")?.data as { socket_id?: string } | undefined)?.socket_id;
  }

  private async join(channel: string) {
    const ws = this.ws;
    if (!ws || this.joined.has(channel)) return;
    this.joined.add(channel);
    const r = await fetch(`${CLOUD}/broadcasting/auth`, {
      method: "POST",
      headers: { Authorization: `Bearer ${this.token}`, Accept: "application/json", "Content-Type": "application/json" },
      body: JSON.stringify({ socket_id: this.socketId(), channel_name: channel }),
    });
    expect(r.ok, `${this.name}'s signature for ${channel}: ${r.status}`).toBe(true);
    const a = (await r.json()) as { auth: string; channel_data?: string };
    ws.send(JSON.stringify({ event: "pusher:subscribe", data: { channel, auth: a.auth, ...(a.channel_data ? { channel_data: a.channel_data } : {}) } }));
    await expect.poll(() => this.heard.some((h) => h.event === "pusher_internal:subscription_succeeded" && h.channel === channel),
      { timeout: 10_000, message: `${this.name} joins ${channel}` }).toBe(true);
  }

  /** The session channel of every web device of the account, with the key each registered. */
  private async joinDevices() {
    const list = await this.api<Listed[]>("GET", "/devices");
    for (const d of list) {
      if (d.kind !== "web" || d.revoked_at) continue;
      const id = d.id.toLowerCase();
      const key = fromBase64(d.box_pub);
      if (key) this.devices.set(id, key);
      await this.join(`private-remote.${this.id}.${id}`);
    }
  }

  /** A frame from `device`, in the order they came. */
  private got(device: string, frame: Frame) {
    const before = this.chains.get(device) ?? Promise.resolve();
    this.chains.set(device, before.then(() => this.frame(device, frame)).catch(() => {}));
  }

  private send(device: string, frame: Frame) {
    this.ws?.send(JSON.stringify({ event: "client-m", channel: `private-remote.${this.id}.${device}`, data: frame }));
  }

  private async frame(device: string, frame: Frame) {
    if (frame.n === 0) {
      const key = this.devices.get(device);
      if (!key) return;
      const { handshake } = await HostHandshake.read(this.keys, key, this.id, device, frame);
      const { session, frame: answer } = await handshake.answer({
        v: 1, app: `hersir-desktop ${VERSION}`, name: this.name, scope: "full", min_device: "0.22.0",
      });
      this.sessions.set(device, session);
      this.send(device, answer);
      return;
    }
    const session = this.sessions.get(device);
    if (!session || session.id !== frame.s) return;
    const m = await session.receive(frame) as { t?: string; id?: number; cmd?: string } | undefined;
    if (!m || m.t !== "call" || typeof m.id !== "number") return;
    const cmd = String(m.cmd);
    const reply = async (msg: unknown) => { for (const f of await session.seal(msg)) this.send(device, f); };
    // a quiet session's probe (client.ts PROBE_EVERY), answered at once as noise.rs does
    if (cmd === "remote_ping") { await reply({ t: "ok", id: m.id, v: {} }); return; }
    this.calls.push({ device, cmd });
    // as src-tauri/src/remote/directory.rs `of_this`
    if (cmd === "remote_directory") {
      await reply({ t: "ok", id: m.id, v: { host: { id: this.id, name: this.name, app_version: VERSION }, projects: this.projects } });
    }
    else if (cmd === "remote_push_set") await reply({ t: "ok", id: m.id, v: null });
    else await reply({ t: "err", id: m.id, message: `${this.name} has no chats here.` });
  }
}
