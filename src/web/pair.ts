// Pairing this phone with a computer.
//
// HT-148, a signed-in phone (design/pwa-2/README.md, *Sign-in and pairing, as one flow*): no code to type.
// 1. `computers`: the account's computers (`GET /devices`, kind `desktop`), with whether each is online, for P1.
// 2. `askComputer`: asks the one picked to add this phone (`POST /pairings/requests`, with this phone's two public keys)
//    and shows the two numbers it works out from the computer's keys and its own (pairing.ts `pairingNumbers`), which the
//    computer shows too. Then it waits up to the request's 2 minutes for the answer: Reverb's `pairing.answered` on the
//    account's channel, and `GET /pairs` every few seconds for a new pair (the event is only a hint, GA-383). Add keeps the
//    computer with the keys the numbers came from (`saveHost`); Not this phone is P4, no answer P5, a computer that isn't
//    online (`409 offline`) P6 (`NotPaired`).
// HT-172: only `404 no_such_device` says the computer isn't one of the account's any more (`notListed`). Any other 404, or
//    a 405, is a Hersir Cloud without the request's route yet (Laravel's answer to an unknown route): `CantAskYet`, whose
//    sentence sends the person to the computer's QR code, which still pairs.
//
// The QR link, for a phone that wasn't signed in when it scanned it (GA-397), as the desktop's `host_pair` does
// (src-tauri/src/remote/pairing.rs, *on the device*):
// 1. `whoShowed`: the computer the link names (`GET /devices`), for its name.
// 2. `pair`: joins the pairing with this device's MAC (`POST /pairings/{id}/join`), then waits for the host's Add: Reverb's
//    `pairing.confirmed` on the account's channel, and `GET /pairings/{id}/confirmation` every few seconds, until the
//    pairing's 5 minutes end. It checks the host's MAC over both sides' keys, then keeps the computer (`saveHost`) and asks
//    the browser to keep this site's storage (`navigator.storage.persist()`).
//
// Refused: a link whose pairing ended is "That code has expired: show a new one on PC."; a host that didn't add this
// phone in time, or whose answer fails its MAC (someone else's keys), is "PC didn't add this phone." Nothing is kept then.
import { saveHost, type WebDevice, type WebHost } from "./device";
import { CloudError, refusalOf, signedOut } from "./errors";
import { fromBase64, toBase64, type Bytes } from "./noise";
import { PAIRING_MS, deviceMac, hostMacMatches, pairingNumbers, uuidBytes, type DeviceSide, type PairingOffer } from "./pairing";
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
    const { code, message: m } = refusalOf(doc);
    throw new CloudError(m || `Hersir Cloud answered ${r.status} to ${method} ${path}.`, r.status, code);
  }
  return doc;
}

/** One of the account's devices, as `GET /devices` lists it. */
export type AccountDevice = {
  id: string; name: string; kind: string; online?: boolean; remote_on?: boolean; revoked_at?: number | null; last_seen_at?: number | null;
  box_pub?: string; sign_pub?: string;
};

/** The account's devices. */
export async function accountDevices(d: WebDevice): Promise<AccountDevice[]> {
  const list = await cloud(d, "GET", "/devices");
  return Array.isArray(list) ? list.filter((x): x is AccountDevice => !!x && typeof x.id === "string" && typeof x.name === "string") : [];
}

/** Which computer showed the link: its id and its name, as the account knows it. */
export async function whoShowed(d: WebDevice, offer: PairingOffer): Promise<{ hostId: string | null; name: string }> {
  const devices = await accountDevices(d).catch(() => [] as AccountDevice[]);
  const hostId = offer.hostId?.toLowerCase() ?? null;
  const named = hostId ? devices.find((x) => x.id.toLowerCase() === hostId) : undefined;
  return { hostId, name: named?.name ?? OTHER_COMPUTER };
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

/** Waits for an event on the account's channel that `heard` takes, while it can: resolves at it, never rejects. */
function listen(d: WebDevice, appVersion: string, signal: AbortSignal, heard: (event: string, data: Record<string, unknown>) => boolean):
  { came: Promise<void>; stop: () => void } {
  let rv: Reverb | null = null;
  let resolve: () => void = () => {};
  const came = new Promise<void>((r) => { resolve = r; });
  const stop = () => { rv?.close("pairing done"); rv = null; };
  if (d.account?.id) {
    rv = new Reverb({ server: d.server, socket: d.socket, version: appVersion, token: () => d.token });
    rv.onEvent = (e) => {
      const data = e.data && typeof e.data === "object" ? e.data as Record<string, unknown> : {};
      if (heard(e.event, data)) resolve();
    };
    const me = rv;
    me.connect().then(() => me.subscribe(`private-account.${d.account!.id}`)).catch(() => { /* the asking covers it */ });
  }
  signal.addEventListener("abort", () => { stop(); resolve(); }, { once: true });
  return { came, stop };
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

/** Pairs with the computer that showed the link's `offer`: joins with `name` (this phone's, made from the browser), waits
 *  for its Add, checks its MAC and keeps it. `host` is `whoShowed`'s. The computer as kept. `signal` cancels it (and the
 *  pairing on Hersir Cloud). */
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
  const { came: heard, stop } = listen(d, appVersion, signal, (event, data) =>
    event === "pairing.confirmed" && typeof data.pairing_id === "string" && data.pairing_id.toLowerCase() === offer.pairingId);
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
  const linked = !offer.hostId || hostId === offer.hostId.toLowerCase();
  const ok = !!hostId && !!hbox && !!hsign && !!hmac && linked
    && await hostMacMatches(offer.secret, offer.pairingId, { hostId, boxPub: hbox, signPub: hsign }, side, hmac);
  if (!ok || !hbox || !hsign) {
    // someone else's keys: the pair Hersir Cloud made goes again, and nothing is kept
    if (hostId) cloud(d, "DELETE", `/pairs/${encodeURIComponent(hostId)}/${encodeURIComponent(d.deviceId)}`).catch(() => {});
    throw new Error(notAdded(host.name));
  }
  // its name as the account knows it now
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

// ---- HT-148: pick a computer, check two numbers ----

/** How long a request waits for the computer's answer (pairing.rs `REQUEST_MS`): 2 minutes. */
export const REQUEST_MS = 2 * 60_000;

/** One of the account's computers, as P1 lists it: its keys as the account has them (32 bytes each), whether it is online
 *  now and has Use from other devices on, and when it was last seen. */
export type Computer = {
  id: string; name: string; online: boolean; remoteOn: boolean; lastSeenAt: number | null; boxPub: Bytes | null; signPub: Bytes | null;
};

/** The account's computers this phone can ask (`GET /devices`: kind `desktop`, not removed, not this phone), online ones
 *  first, then by name. */
export async function computers(d: WebDevice): Promise<Computer[]> {
  const all = await accountDevices(d);
  const out: Computer[] = all
    .filter((x) => (x.kind === "desktop" || x.kind === "computer") && !x.revoked_at && x.id.toLowerCase() !== d.deviceId)
    .map((x) => ({
      id: x.id.toLowerCase(), name: x.name, online: !!x.online, remoteOn: x.remote_on !== false,
      lastSeenAt: typeof x.last_seen_at === "number" ? x.last_seen_at : null, boxPub: key32(x.box_pub), signPub: key32(x.sign_pub),
    }));
  return out.sort((a, b) => Number(b.online) - Number(a.online) || a.name.localeCompare(b.name));
}

/** Why a request didn't pair: Not this phone on the computer (P4), no answer in its 2 minutes (P5), the computer isn't
 *  online (P6), or it is online with Use from other devices off. */
export type NotPairedWhy = "refused" | "expired" | "asleep" | "remote_off";

/** A request that didn't pair, and why. */
export class NotPaired extends Error {
  constructor(readonly why: NotPairedWhy, host: string) { super(notPairedText(why, host)); }
}

/** P4's to P6's text, and the one for a computer whose Use from other devices is off. Word for word. */
export function notPairedText(why: NotPairedWhy, host: string): string {
  switch (why) {
    case "refused": return `Someone clicked Not this phone on ${host}. Nothing was paired.`;
    case "expired": return `Nobody clicked Add on ${host} within 2 minutes. Nothing was paired.`;
    case "asleep": return `${host} is asleep, or Hersir is closed there. Wake it and open Hersir, then ask again.`;
    case "remote_off": return `Use from other devices is off on ${host}. Turn it on in Hersir's Settings there, then ask again.`;
  }
}

/** What Hersir Cloud says when the computer picked isn't one of the account's any more (`404 no_such_device`). */
export const notListed = (host: string) => `${host} isn't signed in to your account any more. Pick another computer.`;

/** HT-172: Hersir Cloud has no route for a phone's request yet (a 404 without `no_such_device`, or a 405), and the
 *  computer's QR code is the way: Settings, Hersir Cloud, Use from other devices, Add a device on it. */
export const cantAskYet = (host: string) =>
  `Hersir Cloud can't add this phone this way yet. On ${host}, open Settings, Hersir Cloud, Use from other devices, Add a device, and scan its QR code.`;

/** A request Hersir Cloud can't take yet (`cantAskYet`). */
export class CantAskYet extends Error {
  constructor(readonly host: string) { super(cantAskYet(host)); }
}

/** The phone's request, once sent: its two numbers and when it ends. */
export type Asked = { id: string; numbers: [string, string]; expiresAt: number };

/** Asks `c` to add this phone (`POST /pairings/requests`) and waits for its answer, until the request's 2 minutes end.
 *  `onAsked` hears the two numbers as soon as the request is sent. Add: the computer is kept, with the keys the numbers
 *  came from, and returned. Else `NotPaired`; `CantAskYet` when Hersir Cloud has no route for the request; `Cancelled`
 *  when `signal` aborts. */
export async function askComputer(d: WebDevice, c: Computer, appVersion: string, signal: AbortSignal, onAsked: (a: Asked) => void): Promise<WebHost> {
  if (!d.sign) throw new Error("Sign in again on this phone to pair it: it has no signing key yet.");
  if (!c.boxPub || !c.signPub) throw new Error(`${c.name} can't be asked from here yet: open Hersir on it and sign in again.`);
  if (c.online && !c.remoteOn) throw new NotPaired("remote_off", c.name);
  const numbers = await pairingNumbers(c.boxPub, c.signPub, d.box.pub, d.sign.pub);
  // a pair with it that is there already (this phone forgot it) isn't the answer: only a new one is
  const before = await pairedHosts(d).catch(() => new Set<string>());
  let slot: { id?: unknown; expires_at?: unknown };
  try {
    slot = await cloud(d, "POST", "/pairings/requests", {
      host_device_id: c.id, phone_x25519_pub: toBase64(d.box.pub), phone_ed25519_pub: toBase64(d.sign.pub),
    }) as { id?: unknown; expires_at?: unknown };
  } catch (e) {
    if (e instanceof CloudError && (e.status === 409 || e.code === "offline")) throw new NotPaired("asleep", c.name);
    if (e instanceof CloudError && e.status === 404 && e.code === "no_such_device") throw new Error(notListed(c.name));
    if (e instanceof CloudError && (e.status === 404 || e.status === 405)) throw new CantAskYet(c.name);
    throw e;
  }
  const id = typeof slot?.id === "string" ? slot.id.toLowerCase() : "";
  if (!id) throw new Error("Hersir Cloud's answer to the request can't be read. Try again.");
  // its end on this phone's clock: Hersir Cloud's, unless this phone's clock is off by more than that
  const now = Date.now();
  const end = typeof slot.expires_at === "number" ? slot.expires_at : 0;
  const expiresAt = end > now && end <= now + REQUEST_MS + 60_000 ? end : now + REQUEST_MS;
  onAsked({ id, numbers, expiresAt });
  // the computer's answer, as `pairing.answered` says it
  const heard: { accepted: boolean | null } = { accepted: null };
  const { came, stop } = listen(d, appVersion, signal, (event, data) => {
    if (event !== "pairing.answered" || typeof data.id !== "string" || data.id.toLowerCase() !== id) return false;
    heard.accepted = data.accepted === true;
    return true;
  });
  try {
    for (;;) {
      if (signal.aborted) throw new Cancelled();
      if (heard.accepted === false) throw new NotPaired("refused", c.name);
      if (heard.accepted === true) break;
      const paired = await pairedHosts(d).catch((e) => { if (signedOut(e)) throw e; return null; });
      if (paired?.has(c.id) && !before.has(c.id)) break;
      if (Date.now() > expiresAt + 5_000) throw new NotPaired("expired", c.name);
      await sleep(ASK_EVERY, signal, came);
    }
  } finally {
    stop();
  }
  const kept: WebHost = { hostId: c.id, name: c.name, boxPub: c.boxPub, signPub: c.signPub, pairedAt: Date.now() };
  await saveHost(kept);
  // a Home Screen app usually gets it; a Safari tab may lose unused keys after 7 days, and then pairs again (3.14)
  try { await navigator.storage?.persist?.(); } catch { /* the browser's choice */ }
  return kept;
}
