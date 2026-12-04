// Pairing this phone with a computer (research 3.13, 5.8's relay API; GA-397), as the desktop's `host_pair` does
// (src-tauri/src/remote/pairing.rs, *on the device*):
//
// 1. `whoShowed`: which of the account's computers showed the link or the code (`GET /devices`): the link names it, the
//    code's 3-bit hint points at it. Its name is the screen's (S4: Pair with PC).
// 2. `pair`: joins the pairing with this device's MAC (`POST /pairings/{id}/join`), then waits for the host's Add: Reverb's
//    `pairing.confirmed` on the account's channel, and `GET /pairings/{id}/confirmation` every few seconds, until the
//    pairing's 5 minutes end. It checks the host's MAC over both sides' keys, then keeps the computer (`saveHost`) and asks
//    the browser to keep this site's storage (`navigator.storage.persist()`).
//
// Refused: a code whose pairing ended is "That code has expired: show a new one on PC."; a host that didn't add this
// phone in time, or whose answer fails its MAC (someone else's keys), is "PC didn't add this phone." Nothing is kept then.
import { saveHost, type WebDevice, type WebHost } from "./device";
import { CloudError } from "./errors";
import { fromBase64, toBase64, type Bytes } from "./noise";
import { PAIRING_MS, deviceMac, hostHint, hostMacMatches, uuidBytes, type DeviceSide, type PairingOffer } from "./pairing";
import { Reverb } from "./reverb";

/** How often the device asks whether the host added it (pairing.rs `ASK_EVERY`). */
export const ASK_EVERY = 3_000;
/** What a host is called before its name is known. */
export const OTHER_COMPUTER = "the other computer";

export { CloudError, signedOut } from "./errors";

// ---- GA-321's sentences (S4), word for word ----
export const expired = (host: string) => `That code has expired: show a new one on ${host}.`;
export const notAdded = (host: string) => `${host} didn't add this phone.`;

/** One call to Hersir Cloud's API (`/api/v1`) with the device's token: its JSON answer, or a CloudError. */
export async function cloud(d: WebDevice, method: string, path: string, body?: unknown): Promise<unknown> {
  const r = await fetch(`${d.server}/api/v1${path}`, {
    method,
    headers: { Authorization: `Bearer ${d.token}`, Accept: "application/json", ...(body !== undefined ? { "Content-Type": "application/json" } : {}) },
    body: body !== undefined ? JSON.stringify(body) : undefined,
    credentials: "omit",
    cache: "no-store",
  }).catch(() => null);
  if (!r) throw new CloudError("Hersir Cloud can't be reached. Check this phone's connection.", 0, "offline");
  const text = await r.text();
  let doc: unknown = null;
  try { doc = text.trim() ? JSON.parse(text) : null; } catch { /* not JSON */ }
  if (!r.ok) {
    const o = (doc ?? {}) as { message?: unknown; error?: unknown; code?: unknown };
    const err = (typeof o.error === "object" && o.error ? o.error : o) as { message?: unknown; code?: unknown };
    const m = typeof err.message === "string" && err.message ? err.message : typeof o.message === "string" ? o.message : "";
    const code = typeof err.code === "string" ? err.code : typeof o.error === "string" ? o.error : null;
    throw new CloudError(m || `Hersir Cloud answered ${r.status} to ${method} ${path}.`, r.status, code);
  }
  return doc;
}

/** One of the account's devices, as `GET /devices` lists it. */
export type AccountDevice = { id: string; name: string; kind: string; online?: boolean; remote_on?: boolean; revoked_at?: number | null };

/** The account's devices. */
export async function accountDevices(d: WebDevice): Promise<AccountDevice[]> {
  const list = await cloud(d, "GET", "/devices");
  return Array.isArray(list) ? list.filter((x): x is AccountDevice => !!x && typeof x.id === "string" && typeof x.name === "string") : [];
}

/** Which computer showed the link or the code: its id (when it can be told) and its name. */
export async function whoShowed(d: WebDevice, offer: PairingOffer): Promise<{ hostId: string | null; name: string }> {
  const devices = await accountDevices(d).catch(() => [] as AccountDevice[]);
  if (offer.hostId) {
    const named = devices.find((x) => x.id.toLowerCase() === offer.hostId);
    return { hostId: offer.hostId, name: named?.name ?? OTHER_COMPUTER };
  }
  const fits: AccountDevice[] = [];
  for (const x of devices) {
    if (x.kind !== "desktop" || x.revoked_at || x.id.toLowerCase() === d.deviceId) continue;
    if (await hostHint(x.id) === offer.hostHint) fits.push(x);
  }
  fits.sort((a, b) => Number(!(a.online && a.remote_on)) - Number(!(b.online && b.remote_on)) || Number(!a.online) - Number(!b.online));
  return fits[0] ? { hostId: fits[0].id.toLowerCase(), name: fits[0].name } : { hostId: null, name: OTHER_COMPUTER };
}

/** When a pairing's 5 minutes end, from its id (a UUIDv7's first 48 bits are when it was made, in ms); 5 minutes from
 *  now for a clock far off or an id that isn't a UUIDv7. */
export function pairingEnds(pairingId: string, now = Date.now()): number {
  const b = uuidBytes(pairingId);
  if (b) {
    let made = 0;
    for (let i = 0; i < 6; i++) made = made * 256 + b[i];
    if (made >= now - 10 * 60_000 && made <= now + 60_000) return made + PAIRING_MS;
  }
  return now + PAIRING_MS;
}

type Confirmation = { host_id?: unknown; host_box_pub?: unknown; host_sign_pub?: unknown; mac?: unknown };

function key32(text: unknown): Bytes | null {
  const b = typeof text === "string" ? fromBase64(text) : null;
  return b && b.length === 32 ? b : null;
}

/** Waits for `pairing.confirmed` on the account's channel, while it can: resolves at the event, never rejects. */
function listen(d: WebDevice, pairingId: string, appVersion: string, signal: AbortSignal): { heard: Promise<void>; stop: () => void } {
  let rv: Reverb | null = null;
  let resolve: () => void = () => {};
  const heard = new Promise<void>((r) => { resolve = r; });
  const stop = () => { rv?.close("pairing done"); rv = null; };
  if (d.account?.id) {
    rv = new Reverb({ server: d.server, socket: d.socket, version: appVersion, token: () => d.token });
    rv.onEvent = (e) => {
      const data = e.data as { pairing_id?: unknown } | null;
      if (e.event === "pairing.confirmed" && typeof data?.pairing_id === "string" && data.pairing_id.toLowerCase() === pairingId) resolve();
    };
    const me = rv;
    me.connect().then(() => me.subscribe(`private-account.${d.account!.id}`)).catch(() => { /* the asking covers it */ });
  }
  signal.addEventListener("abort", () => { stop(); resolve(); }, { once: true });
  return { heard, stop };
}

const sleep = (ms: number, signal: AbortSignal, wake: Promise<void>) => new Promise<void>((resolve) => {
  const t = setTimeout(resolve, ms);
  void wake.then(() => { clearTimeout(t); resolve(); });
  signal.addEventListener("abort", () => { clearTimeout(t); resolve(); }, { once: true });
});

/** The pairing was cancelled on this phone. */
export class Cancelled extends Error {
  constructor() { super("The pairing was cancelled."); }
}

/** Pairs with the computer that showed `offer`: joins with `name`, waits for its Add, checks its MAC and keeps it. `host`
 *  is `whoShowed`'s. The computer as kept. `signal` cancels it (and the pairing on Hersir Cloud). */
export async function pair(d: WebDevice, offer: PairingOffer, name: string, host: { hostId: string | null; name: string }, appVersion: string,
  signal: AbortSignal): Promise<WebHost> {
  if (!d.sign) throw new Error("Sign in again on this phone to pair it: it has no signing key yet.");
  const side: DeviceSide = { deviceId: d.deviceId, name, kind: "web", boxPub: d.box.pub, signPub: d.sign.pub };
  const mac = await deviceMac(offer.secret, offer.pairingId, side);
  const path = `/pairings/${encodeURIComponent(offer.pairingId)}`;
  try {
    await cloud(d, "POST", `${path}/join`, {
      device_id: d.deviceId, name, kind: "web", box_pub: toBase64(d.box.pub), sign_pub: toBase64(d.sign.pub), mac: toBase64(mac),
    });
  } catch (e) {
    if (e instanceof CloudError && (e.status === 404 || e.status === 410)) throw new Error(expired(host.name));
    throw e;
  }
  const cancel = () => { cloud(d, "DELETE", path).catch(() => {}); };
  const ends = pairingEnds(offer.pairingId);
  const { heard, stop } = listen(d, offer.pairingId, appVersion, signal);
  let c: Confirmation | null = null;
  try {
    for (;;) {
      if (signal.aborted) { cancel(); throw new Cancelled(); }
      try {
        c = await cloud(d, "GET", `${path}/confirmation`) as Confirmation;
        break;
      } catch (e) {
        if (!(e instanceof CloudError) || e.status !== 404) throw e;
      }
      if (Date.now() > ends + 5_000) { cancel(); throw new Error(notAdded(host.name)); }
      await sleep(ASK_EVERY, signal, heard);
    }
  } finally {
    stop();
  }
  const hostId = typeof c.host_id === "string" ? c.host_id.trim().toLowerCase() : "";
  const hbox = key32(c.host_box_pub);
  const hsign = key32(c.host_sign_pub);
  const hmac = typeof c.mac === "string" ? fromBase64(c.mac) : null;
  const linked = offer.hostId ? hostId === offer.hostId : offer.hostHint === undefined || (hostId && await hostHint(hostId) === offer.hostHint);
  const ok = !!hostId && !!hbox && !!hsign && !!hmac && linked
    && await hostMacMatches(offer.secret, offer.pairingId, { hostId, boxPub: hbox, signPub: hsign }, side, hmac);
  if (!ok || !hbox || !hsign) {
    // someone else's keys: the pair Hersir Cloud made goes again, and nothing is kept
    if (hostId) cloud(d, "DELETE", `/pairs/${encodeURIComponent(hostId)}/${encodeURIComponent(d.deviceId)}`).catch(() => {});
    throw new Error(notAdded(host.name));
  }
  // its name as the account knows it now (a code's guess may have been another computer)
  const known = await accountDevices(d).then((l) => l.find((x) => x.id.toLowerCase() === hostId)?.name).catch(() => undefined);
  const kept: WebHost = { hostId, name: known ?? (host.hostId === hostId ? host.name : OTHER_COMPUTER), boxPub: hbox, signPub: hsign, pairedAt: Date.now() };
  await saveHost(kept);
  // a Home Screen app usually gets it; a Safari tab may lose unused keys after 7 days, and then pairs again (3.14)
  try { await navigator.storage?.persist?.(); } catch { /* the browser's choice */ }
  return kept;
}

/** This device's pairs on Hersir Cloud: the hosts it is still paired with (`GET /pairs`). */
export async function pairedHosts(d: WebDevice): Promise<Set<string>> {
  const list = await cloud(d, "GET", "/pairs");
  const out = new Set<string>();
  if (Array.isArray(list)) {
    for (const p of list as { host_id?: unknown; device_id?: unknown }[]) {
      if (typeof p.host_id === "string" && typeof p.device_id === "string" && p.device_id.toLowerCase() === d.deviceId) out.add(p.host_id.toLowerCase());
    }
  }
  return out;
}

/** This device's name on Hersir Cloud (`PUT /devices/me`). */
export async function rename(d: WebDevice, name: string): Promise<void> {
  await cloud(d, "PUT", "/devices/me", { name });
}
