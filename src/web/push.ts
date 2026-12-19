// A computer's sealed push, opened on the phone (GA-400; GA-399 seals it: crates/gizai-cloud-client/src/push.rs,
// docs/remote.md, *Pushes to the phone*). The service worker (sw.ts) runs this for every push; it imports nothing else
// but the device's storage, so the worker stays small.
//
// - **The push key**: `HKDF-SHA256(salt = none, ikm = X25519(this device's box secret, the computer's box key), info =
//   "hersir-push-1" ‖ host id ‖ device id)`, 32 bytes; the ids in lowercase with nothing between them. WebCrypto's
//   HKDF takes an empty salt as RFC 5869's 32 zero bytes, as the computer's `Hkdf::new(None, …)` does.
// - **The sealed body**: `"HP1"` ‖ nonce (12) ‖ AES-256-GCM(push key, nonce, JSON) with the tag at the end, no associated
//   data. The JSON is `{ kind, title, body, url, host }`.
//
// The service worker tries each paired computer's key: AES-GCM opens with only the right one. A push it can't open (a
// computer this phone was paired with again, a damaged body) still shows a notification, GA-321's fallback: iOS takes the
// subscription away from a web app whose push shows none.

/** What a sealed body starts with. */
export const MAGIC = "HP1";
/** The push key's HKDF info starts with this; the computer's and this device's ids follow. */
export const INFO = "hersir-push-1";
export const NONCE = 12;
export const TAG = 16;
/** What sealing adds to the JSON. */
export const OVERHEAD = MAGIC.length + NONCE + TAG;
/** The query parameter that picks the computer at the PWA's start (lib/hosts.ts's HOST_PARAM). */
export const HOST_PARAM = "hersir.host";

/** What a push says. */
export type Push = { kind: string; title: string; body: string; url: string; host: string };
/** A computer the device is paired with, as the device keeps it. */
export type PushHost = { hostId: string; name: string; boxPub: Uint8Array };
/** What the service worker shows, and what a tap opens. */
export type Shown = { title: string; options: { body?: string; tag: string; data: { url: string; host: string | null } } };

type Bytes = Uint8Array<ArrayBuffer>;
const subtle = () => globalThis.crypto.subtle;
const copy = (b: Uint8Array): Bytes => { const out = new Uint8Array(new ArrayBuffer(b.length)); out.set(b); return out; };

/** The push key's HKDF info: `"hersir-push-1" ‖ host id ‖ device id`, the ids trimmed and in lowercase. */
export function info(hostId: string, deviceId: string): Bytes {
  return copy(new TextEncoder().encode(INFO + hostId.trim().toLowerCase() + deviceId.trim().toLowerCase()));
}

/** The push key's 32 bytes from the X25519 shared secret (the test vector's `push_key_hex`). */
export async function pushKeyFrom(shared: Uint8Array, hostId: string, deviceId: string): Promise<Bytes> {
  const ikm = await subtle().importKey("raw", copy(shared), "HKDF", false, ["deriveBits"]);
  const bits = await subtle().deriveBits({ name: "HKDF", hash: "SHA-256", salt: new Uint8Array(0), info: info(hostId, deviceId) }, ikm, 256);
  return new Uint8Array(bits);
}

/** The push key between this device (its non-extractable X25519 secret) and a computer (its box key pinned at pairing),
 *  as an AES-GCM key that only decrypts. Refuses a computer's key that gives the all-zero secret. */
export async function pushKey(secret: CryptoKey, hostBoxPub: Uint8Array, hostId: string, deviceId: string): Promise<CryptoKey> {
  const them = await subtle().importKey("raw", copy(hostBoxPub), { name: "X25519" }, true, []);
  const shared = new Uint8Array(await subtle().deriveBits({ name: "X25519", public: them } as EcdhKeyDeriveParams, secret, 256));
  try {
    if (shared.every((b) => b === 0)) throw new Error("That computer's key can't make a push key.");
    const raw = await pushKeyFrom(shared, hostId, deviceId);
    try {
      return await subtle().importKey("raw", raw, { name: "AES-GCM" }, false, ["decrypt"]);
    } finally {
      raw.fill(0);
    }
  } finally {
    shared.fill(0);
  }
}

const startsWithMagic = (b: Uint8Array) => b.length >= MAGIC.length && [...MAGIC].every((c, i) => b[i] === c.charCodeAt(0));

/** The sealed body in a push's data: its bytes as they came, or the base64 text of them (a push service or a test tool
 *  that carries text only, such as Chrome DevTools' Push button); null when it is neither. */
export function sealedOf(data: ArrayBuffer | Uint8Array | null | undefined): Uint8Array | null {
  if (!data) return null;
  const b = data instanceof Uint8Array ? data : new Uint8Array(data);
  if (startsWithMagic(b)) return b;
  try {
    const text = new TextDecoder("utf-8", { fatal: true }).decode(b).trim();
    const s = atob(text);
    const out = Uint8Array.from(s, (c) => c.charCodeAt(0));
    return startsWithMagic(out) ? out : null;
  } catch {
    return null;
  }
}

/** Opens a sealed body with a push key: the push, or null when it isn't one, was changed or is another key's. */
export async function openPush(key: CryptoKey, sealed: Uint8Array): Promise<Push | null> {
  if (sealed.length < OVERHEAD || !startsWithMagic(sealed)) return null;
  const nonce = copy(sealed.subarray(MAGIC.length, MAGIC.length + NONCE));
  const data = copy(sealed.subarray(MAGIC.length + NONCE));
  let plain: Uint8Array;
  try {
    plain = new Uint8Array(await subtle().decrypt({ name: "AES-GCM", iv: nonce }, key, data));
  } catch {
    return null;
  }
  try {
    const p = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(plain)) as Record<string, unknown>;
    const s = (k: string) => (typeof p[k] === "string" ? (p[k] as string) : "");
    if (!s("title")) return null;
    return { kind: s("kind"), title: s("title"), body: s("body"), url: s("url"), host: s("host").toLowerCase() };
  } catch {
    return null;
  } finally {
    plain.fill(0);
  }
}

/** Opens a sealed body with each paired computer's key in turn: the push and the computer that sealed it, or null. */
export async function openFrom(device: { deviceId: string; box: { secret: CryptoKey }; hosts: PushHost[] }, sealed: Uint8Array):
  Promise<{ push: Push; host: PushHost } | null> {
  for (const host of device.hosts) {
    try {
      const push = await openPush(await pushKey(device.box.secret, host.boxPub, host.hostId, device.deviceId), sealed);
      if (push) return { push, host };
    } catch {
      // that computer's key can't make a push key: try the next
    }
  }
  return null;
}

/** "PC", "PC or MacBook", "PC, MacBook or Mini"; "your computer" with none. */
function orList(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "your computer";
  return `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}`;
}

/** GA-321's notification for a push the phone can't open: "Hersir: something on PC needs you". It can't say which
 *  computer sent it, so with several it names them all. */
export const fallbackTitle = (names: string[]) => `Hersir: something on ${orList(names)} needs you`;

/** What a tap may open: the chat, a chat, the Archive, a card, Settings or (HT-154) one thing under Waiting for you; else the
 *  chat. */
export function safeUrl(url: string | null | undefined): string {
  return url && (/^#\/(chat|chats|task|settings|waiting)(\/[\w.:-]+)?$/.test(url) || /^#\/chat\?item=[\w.:-]+$/.test(url)) ? url : "#/chat";
}

/** The notification for a push: its computer's title and body (GA-321's frame N), or the fallback. A newer push for the
 *  same chat replaces the one before. */
export function shownOf(opened: { push: Push; host: PushHost } | null, hosts: { name: string }[]): Shown {
  if (!opened) return { title: fallbackTitle(hosts.map((h) => h.name)), options: { tag: "hersir", data: { url: "#/chat", host: null } } };
  const { push, host } = opened;
  const url = safeUrl(push.url);
  return {
    title: push.title,
    options: { ...(push.body ? { body: push.body } : {}), tag: `${host.hostId}:${url}`, data: { url, host: host.hostId } },
  };
}

/** The address a tap opens in a new window: the PWA on that computer (`?hersir.host=<id>`) at `url`. */
export function openAddress(scope: string, data: { url?: unknown; host?: unknown } | null | undefined): string {
  const url = safeUrl(typeof data?.url === "string" ? data.url : null);
  const host = typeof data?.host === "string" && /^[A-Za-z0-9-]+$/.test(data.host) ? data.host.toLowerCase() : null;
  const base = new URL(scope);
  base.search = host ? `?${HOST_PARAM}=${encodeURIComponent(host)}` : "";
  base.hash = url;
  return base.href;
}
