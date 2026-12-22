// The PWA's own device (research 5.8, *The data*, In the PWA; GA-396, GA-397): IndexedDB `hersir` with
// - `keys`: its two key pairs, `box` (X25519, for the sessions) and `sign` (Ed25519), each secret a non-extractable
//   `CryptoKey`: IndexedDB keeps the key itself, and no script can read its bytes out;
// - `token`: its Hersir Cloud id, name, token and account, once signed in (`device`);
// - `hosts`: the account's computers as Hersir Cloud last listed them (HT-178), each with its keys, its state then and its
//   projects as it last told them, so a reload, a tab opened again or a browser started again is connected at once.
//
// Signing in (signin.ts) makes the keys and the token; `GET /devices` (pair.ts `computers`) gives the computers, at each
// start and whenever the account's devices change (HT-178: signed in means connected, nothing pairs). HT-147: a token
// that ran out or was refused goes on its own (`dropToken`): the keys and the computers stay, and signing in again as the
// same device gives it a new one (`saveSignedInAgain`, A5). Only Sign out, or a device removed on the account page,
// forgets them all. A test build or dev server started with HERSIR_WEB_FIXTURE=<file.json> carries a device that is
// already signed in (`DeviceFixture`, vite.config.ts, web mode), which the PWA stores on its first start, its secret
// imported as non-extractable. `npm run build:web` never has one.
import { fromBase64, importBoxSecret, type BoxKeys, type Bytes } from "./noise";
import type { Registered, SignKeys } from "./signin";
import type { HostProject } from "../types";

/** One of the account's computers: its Hersir Cloud id, its name and the keys it registered (`boxPub` is empty for one
 *  that has none), when this browser first knew it (`pairedAt`, the name it had before HT-178), and as Hersir Cloud last
 *  listed it: online, Use from other devices on, last seen, signed out. `projects`: as it last told them. */
export type WebHost = {
  hostId: string; name: string; boxPub: Bytes; signPub?: Bytes; pairedAt: number;
  online?: boolean; remoteOn?: boolean; lastSeenAt?: number | null; signedOut?: boolean; projects?: HostProject[];
};

/** This device: its Hersir Cloud id and token, its key pairs, the server, and its hosts. Its token is "" once it ran out
 *  or was refused (A5): it signs in again. */
export type WebDevice = {
  deviceId: string; token: string; server: string; box: BoxKeys; hosts: WebHost[];
  /** Its Ed25519 pair (a test fixture's device has none). */
  sign?: SignKeys;
  /** Its name, as its computers and the account page show it. */
  name?: string;
  account?: { id: string; email: string };
  /** When its token ends (ms); 0 when not known. */
  expiresAt?: number;
  /** Reverb's socket when it isn't the server's own address. */
  socket?: string;
};

/** A test fixture's device (base64 keys). `server`: Hersir Cloud's address, https://cloud.hersir.dev when left out. */
export type DeviceFixture = {
  deviceId: string;
  token: string;
  server?: string;
  /** Reverb's socket when it isn't the server's own address. */
  socket?: string;
  boxSecret: string;
  boxPub: string;
  hosts: { hostId: string; name: string; boxPub: string; signPub?: string }[];
  name?: string;
  account?: { id: string; email: string };
};

export const DEFAULT_SERVER = "https://cloud.hersir.dev";
const DB = "hersir";
const STORES = ["keys", "token", "hosts"] as const;

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => {
      const db = r.result;
      for (const s of STORES) if (!db.objectStoreNames.contains(s)) db.createObjectStore(s);
    };
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error ?? new Error("The browser's storage can't be opened."));
  });
}

function req<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    // a stored CryptoKey this WebKit can't read back (Playwright's WebKit on Linux): `result` throws DataCloneError
    r.onsuccess = () => { try { resolve(r.result); } catch (e) { reject(e); } };
    r.onerror = () => reject(r.error);
  });
}

function done(t: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => { t.oncomplete = () => resolve(); t.onerror = () => reject(t.error); t.onabort = () => reject(t.error); });
}

/** One write transaction over the stores. */
async function write(f: (s: { keys: IDBObjectStore; token: IDBObjectStore; hosts: IDBObjectStore }) => void): Promise<void> {
  const db = await open();
  try {
    const t = db.transaction([...STORES], "readwrite");
    f({ keys: t.objectStore("keys"), token: t.objectStore("token"), hosts: t.objectStore("hosts") });
    await done(t);
  } finally {
    db.close();
  }
}

type StoredToken = {
  deviceId: string; token: string; server: string; socket?: string; name?: string;
  account?: { id: string; email: string }; expiresAt?: number;
};
type StoredKeys = { secret: CryptoKey; pub: ArrayBuffer };
type StoredHost = {
  hostId: string; name: string; boxPub: ArrayBuffer; signPub?: ArrayBuffer; pairedAt: number;
  online?: boolean; remoteOn?: boolean; lastSeenAt?: number | null; signedOut?: boolean; projects?: HostProject[];
};

const buf = (b: Uint8Array): ArrayBuffer => b.slice().buffer as ArrayBuffer;
const bytesOf = (b: ArrayBuffer): Bytes => new Uint8Array(b.slice(0));

/** What a host keeps besides its keys: its state as last listed, and its projects. */
function stateOf(h: StoredHost | WebHost) {
  return {
    ...(typeof h.online === "boolean" ? { online: h.online } : {}), ...(typeof h.remoteOn === "boolean" ? { remoteOn: h.remoteOn } : {}),
    ...(h.lastSeenAt !== undefined ? { lastSeenAt: h.lastSeenAt } : {}), ...(h.signedOut ? { signedOut: true } : {}),
    ...(Array.isArray(h.projects) ? { projects: h.projects } : {}),
  };
}

function hostOf(h: StoredHost): WebHost {
  return {
    hostId: h.hostId, name: h.name, boxPub: bytesOf(h.boxPub), ...(h.signPub ? { signPub: bytesOf(h.signPub) } : {}), pairedAt: h.pairedAt,
    ...stateOf(h),
  };
}

function storedHost(h: WebHost): StoredHost {
  return {
    hostId: h.hostId, name: h.name, boxPub: buf(h.boxPub), ...(h.signPub ? { signPub: buf(h.signPub) } : {}), pairedAt: h.pairedAt,
    ...stateOf(h),
  };
}

/** The device as stored, or null before signing in (or after the browser dropped it). Its hosts may be none yet. */
export async function loadDevice(): Promise<WebDevice | null> {
  const db = await open();
  try {
    const t = db.transaction([...STORES], "readonly");
    const [box, sign, tok, hosts] = await Promise.all([
      req(t.objectStore("keys").get("box")) as Promise<StoredKeys | undefined>,
      req(t.objectStore("keys").get("sign")) as Promise<StoredKeys | undefined>,
      req(t.objectStore("token").get("device")) as Promise<StoredToken | undefined>,
      req(t.objectStore("hosts").getAll()) as Promise<StoredHost[]>,
    ]);
    if (!box || !tok || !(box.secret instanceof CryptoKey)) return null;
    return {
      deviceId: tok.deviceId, token: tok.token, server: tok.server, ...(tok.socket ? { socket: tok.socket } : {}),
      ...(tok.name ? { name: tok.name } : {}), ...(tok.account ? { account: tok.account } : {}), expiresAt: tok.expiresAt ?? 0,
      box: { secret: box.secret, pub: bytesOf(box.pub) },
      ...(sign && sign.secret instanceof CryptoKey ? { sign: { secret: sign.secret, pub: bytesOf(sign.pub) } } : {}),
      // as Hersir Cloud's list has them (pair.ts `computers`): signed out last, online first, then by name
      hosts: hosts.map(hostOf).sort((a, b) => Number(!!a.signedOut) - Number(!!b.signedOut) || Number(!!b.online) - Number(!!a.online)
        || a.name.localeCompare(b.name)),
    };
  } finally {
    db.close();
  }
}

function tokenOf(d: WebDevice): StoredToken {
  return {
    deviceId: d.deviceId, token: d.token, server: d.server, ...(d.socket ? { socket: d.socket } : {}), ...(d.name ? { name: d.name } : {}),
    ...(d.account ? { account: d.account } : {}), ...(d.expiresAt ? { expiresAt: d.expiresAt } : {}),
  };
}

/** Stores the device, its key pairs and its hosts (replacing what was there). */
export async function saveDevice(d: WebDevice): Promise<void> {
  if (d.box.secret.extractable || d.sign?.secret.extractable) throw new Error("The device's keys must not be extractable.");
  await write((s) => {
    s.keys.clear();
    s.keys.put({ secret: d.box.secret, pub: buf(d.box.pub) } satisfies StoredKeys, "box");
    if (d.sign) s.keys.put({ secret: d.sign.secret, pub: buf(d.sign.pub) } satisfies StoredKeys, "sign");
    s.token.clear();
    s.token.put(tokenOf(d), "device");
    s.hosts.clear();
    for (const h of d.hosts) s.hosts.put(storedHost(h), h.hostId);
  });
}

/** A device just signed in and registered: stored with no hosts yet. */
export async function saveRegistered(r: Registered, socket?: string): Promise<WebDevice> {
  const d: WebDevice = {
    deviceId: r.deviceId, token: r.token, server: r.server, ...(socket ? { socket } : {}), name: r.name, account: r.account,
    expiresAt: r.expiresAt, box: r.box, sign: r.sign, hosts: [],
  };
  await saveDevice(d);
  return d;
}

/** Keeps one of the account's computers (replacing one with the same id): its projects changed. */
export async function saveHost(h: WebHost): Promise<void> {
  await write((s) => { s.hosts.put(storedHost(h), h.hostId); });
}

/** Keeps the account's computers as Hersir Cloud lists them now, in place of those kept before (HT-178). */
export async function saveHosts(hosts: WebHost[]): Promise<void> {
  await write((s) => {
    s.hosts.clear();
    for (const h of hosts) s.hosts.put(storedHost(h), h.hostId);
  });
}

/** The device's new token (renewed in its last 30 days). */
export async function saveToken(d: WebDevice): Promise<void> {
  await write((s) => { s.token.put(tokenOf(d), "device"); });
}

/** Whether the device's sign-in ran out (A5): its token was refused, or its end has passed. */
export function lapsed(d: WebDevice, now = Date.now()): boolean {
  return !d.token || (!!d.expiresAt && d.expiresAt <= now);
}

/** The device's token ran out or was refused: it goes, and the keys and the computers stay for signing in again (A5). */
export async function dropToken(d: WebDevice): Promise<void> {
  d.token = "";
  d.expiresAt = 0;
  await saveToken(d);
}

/** The same device signed in again (A5): its new token and account, with its id, its keys and its computers as they were.
 *  `r.sign` is its own pair, or a new one for a test fixture's device, which had none. */
export async function saveSignedInAgain(d: WebDevice, r: Registered): Promise<WebDevice> {
  const again: WebDevice = {
    ...d, token: r.token, expiresAt: r.expiresAt, server: r.server, name: r.name, account: r.account, sign: r.sign,
  };
  await saveDevice(again);
  return again;
}

/** Forgets everything: signed out, or removed from Hersir Cloud. The keys go too; signing in makes new ones. */
export async function forgetDevice(): Promise<void> {
  await write((s) => { s.keys.clear(); s.token.clear(); s.hosts.clear(); });
}

function b64(text: string, what: string): Bytes {
  const b = fromBase64(text);
  if (!b || b.length !== 32) throw new Error(`The test fixture's ${what} isn't the base64 of 32 bytes.`);
  return b;
}

/** A test fixture's device, its secret imported as a non-extractable key, and stored. */
export async function installFixture(f: DeviceFixture): Promise<WebDevice> {
  const secret = b64(f.boxSecret, "boxSecret");
  const box = await importBoxSecret(secret, b64(f.boxPub, "boxPub"));
  secret.fill(0);
  const d: WebDevice = {
    deviceId: f.deviceId.trim().toLowerCase(), token: f.token, server: (f.server || DEFAULT_SERVER).replace(/\/+$/, ""),
    ...(f.socket ? { socket: f.socket } : {}), ...(f.name ? { name: f.name } : {}), ...(f.account ? { account: f.account } : {}),
    box, hosts: f.hosts.map((h) => ({
      hostId: h.hostId.trim().toLowerCase(), name: h.name, boxPub: b64(h.boxPub, "host's boxPub"),
      ...(h.signPub ? { signPub: b64(h.signPub, "host's signPub") } : {}), pairedAt: Date.now(),
    })),
  };
  await saveDevice(d);
  return d;
}
