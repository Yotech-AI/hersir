// The PWA's own device (research 5.8, *The data*, In the PWA; GA-396): its X25519 key pair, its Hersir Cloud token and
// the hosts it is paired with, in IndexedDB `hersir` (`keys`, `token`, `hosts`). The secret is a non-extractable
// `CryptoKey`: IndexedDB keeps the key itself, and no script can read its bytes out.
//
// Card 2 adds signing in and pairing, which make these. Until then a test fixture holds them (`DeviceFixture`): a build
// or dev server started with HERSIR_WEB_FIXTURE=<file.json> carries it (vite.config.ts, web mode), and the PWA stores it
// on its first start, the secret imported as non-extractable. `npm run build:web` never has one.
import { fromBase64, importBoxSecret, type BoxKeys, type Bytes } from "./noise";

/** A host this device is paired with: its Hersir Cloud id, its name and the X25519 key pinned at pairing. */
export type WebHost = { hostId: string; name: string; boxPub: Bytes; pairedAt: number };

/** This device: its Hersir Cloud id and token, its key pair, the server, and its hosts. */
export type WebDevice = { deviceId: string; token: string; server: string; box: BoxKeys; hosts: WebHost[] };

/** A test fixture's device (base64 keys). `server`: Hersir Cloud's address, https://cloud.hersir.dev when left out. */
export type DeviceFixture = {
  deviceId: string;
  token: string;
  server?: string;
  /** Reverb's socket when it isn't the server's own address. */
  socket?: string;
  boxSecret: string;
  boxPub: string;
  hosts: { hostId: string; name: string; boxPub: string }[];
};

export const DEFAULT_SERVER = "https://cloud.hersir.dev";
const DB = "hersir";

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => {
      const db = r.result;
      for (const s of ["keys", "token", "hosts"]) if (!db.objectStoreNames.contains(s)) db.createObjectStore(s);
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

type StoredToken = { deviceId: string; token: string; server: string; socket?: string };
type StoredHost = { hostId: string; name: string; boxPub: ArrayBuffer; pairedAt: number };

/** The device as stored, or null before pairing (or after the browser dropped it). */
export async function loadDevice(): Promise<(WebDevice & { socket?: string }) | null> {
  const db = await open();
  try {
    const t = db.transaction(["keys", "token", "hosts"], "readonly");
    const [box, tok, hosts] = await Promise.all([
      req(t.objectStore("keys").get("box")) as Promise<{ secret: CryptoKey; pub: ArrayBuffer } | undefined>,
      req(t.objectStore("token").get("device")) as Promise<StoredToken | undefined>,
      req(t.objectStore("hosts").getAll()) as Promise<StoredHost[]>,
    ]);
    if (!box || !tok || !(box.secret instanceof CryptoKey)) return null;
    return {
      deviceId: tok.deviceId, token: tok.token, server: tok.server, ...(tok.socket ? { socket: tok.socket } : {}),
      box: { secret: box.secret, pub: new Uint8Array(box.pub.slice(0)) },
      hosts: hosts.map((h) => ({ hostId: h.hostId, name: h.name, boxPub: new Uint8Array(h.boxPub.slice(0)), pairedAt: h.pairedAt })),
    };
  } finally {
    db.close();
  }
}

/** Stores the device, its key pair and its hosts (replacing what was there). */
export async function saveDevice(d: WebDevice & { socket?: string }): Promise<void> {
  if (d.box.secret.extractable) throw new Error("The device's key must not be extractable.");
  const db = await open();
  try {
    const t = db.transaction(["keys", "token", "hosts"], "readwrite");
    t.objectStore("keys").put({ secret: d.box.secret, pub: d.box.pub.slice().buffer }, "box");
    t.objectStore("token").put({ deviceId: d.deviceId, token: d.token, server: d.server, ...(d.socket ? { socket: d.socket } : {}) } satisfies StoredToken, "device");
    const hosts = t.objectStore("hosts");
    hosts.clear();
    for (const h of d.hosts) hosts.put({ hostId: h.hostId, name: h.name, boxPub: h.boxPub.slice().buffer, pairedAt: h.pairedAt } satisfies StoredHost, h.hostId);
    await done(t);
  } finally {
    db.close();
  }
}

function b64(text: string, what: string): Bytes {
  const b = fromBase64(text);
  if (!b || b.length !== 32) throw new Error(`The test fixture's ${what} isn't the base64 of 32 bytes.`);
  return b;
}

/** A test fixture's device, its secret imported as a non-extractable key, and stored. */
export async function installFixture(f: DeviceFixture): Promise<WebDevice & { socket?: string }> {
  const secret = b64(f.boxSecret, "boxSecret");
  const box = await importBoxSecret(secret, b64(f.boxPub, "boxPub"));
  secret.fill(0);
  const d = {
    deviceId: f.deviceId.trim().toLowerCase(), token: f.token, server: (f.server || DEFAULT_SERVER).replace(/\/+$/, ""),
    ...(f.socket ? { socket: f.socket } : {}),
    box, hosts: f.hosts.map((h) => ({ hostId: h.hostId.trim().toLowerCase(), name: h.name, boxPub: b64(h.boxPub, "host's boxPub"), pairedAt: Date.now() })),
  };
  await saveDevice(d);
  return d;
}
