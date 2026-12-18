// Pairing the PWA with a computer (research 3.13 and 5.8; GA-397; HT-148), as crates/gizai-cloud-client/src/pairing.rs has it:
//
// - **The two numbers** (HT-148, `pairingNumbers`): a signed-in phone picks one of the account's computers, and both show
//   the same two numbers, worked out from the four public keys of the pair it makes: SHA-256("hersir-pair-numbers-1" ‖
//   the computer's X25519 key ‖ its Ed25519 key ‖ the phone's X25519 key ‖ its Ed25519 key), its first 4 bytes as a
//   big-endian number modulo 1,000,000, the first number that divided by 1,000 and the second the rest, three digits each.
//   A look-alike request (other keys) shows other numbers.
// - **The QR link** the computer's Add a device shows, for a phone that isn't signed in yet:
//   `https://app.hersir.dev/pair#p=<pairing id>&h=<host id>&s=<secret, base64url>` (`readLink`). The part after `#` never
//   goes into a request: main.ts takes it out of the address at once. HT-148: the code to type went.
// - **The MACs** of the link's pairing: HMAC-SHA256 under HKDF-SHA256(salt "hersir-pair-1", the secret, info the pairing
//   id), over fields each written as its length (2 bytes, big-endian) and its bytes: the device's (`deviceMac`, sent with
//   the join) and the host's (`hostMac`, checked before the host is kept). The key is a non-extractable `CryptoKey`.
import { concat, fromBase64, toHex, utf8, type Bytes } from "./noise";

export const SECRET_LEN = 8;
/** How long a pairing can be joined and confirmed: 5 minutes. */
export const PAIRING_MS = 5 * 60 * 1000;

/** A pairing as the QR link gives it. */
export type PairingOffer = { pairingId: string; secret: Bytes; hostId?: string };

const subtle = () => globalThis.crypto.subtle;

/** An id as the MACs take it: trimmed, in lowercase. */
const id = (s: string) => s.trim().toLowerCase();

/** A UUID's 16 bytes from its text (dashes and case ignored), or null. */
export function uuidBytes(text: string): Bytes | null {
  const hex = text.trim().replace(/-/g, "");
  if (!/^[0-9a-fA-F]{32}$/.test(hex)) return null;
  const out = new Uint8Array(16);
  for (let i = 0; i < 16; i++) out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  return out;
}

/** A UUID's text, lowercase with dashes. */
export function uuidText(b: Uint8Array): string {
  const h = toHex(b);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

/** The pairing in a QR link's part after `#` (`p`, `h`, `s`), or null when it isn't one. */
export function readLink(hash: string): PairingOffer | null {
  const q = new URLSearchParams(hash.replace(/^#/, ""));
  const p = q.get("p") ?? "";
  const h = q.get("h") ?? "";
  const s = q.get("s") ?? "";
  const pid = uuidBytes(p);
  const hid = uuidBytes(h);
  const secret = fromBase64(s.replace(/-/g, "+").replace(/_/g, "/"));
  if (!pid || !hid || !secret || secret.length !== SECRET_LEN) return null;
  return { pairingId: uuidText(pid), hostId: uuidText(hid), secret };
}

/** The device's side of a pairing, as its MAC covers it. */
export type DeviceSide = { deviceId: string; name: string; kind: string; boxPub: Uint8Array; signPub: Uint8Array };
/** The host's side. */
export type HostSide = { hostId: string; boxPub: Uint8Array; signPub: Uint8Array };

async function macKey(secret: Uint8Array, pairingId: string): Promise<CryptoKey> {
  const ikm = await subtle().importKey("raw", concat(secret), "HKDF", false, ["deriveKey"]);
  return subtle().deriveKey(
    { name: "HKDF", hash: "SHA-256", salt: utf8("hersir-pair-1"), info: utf8(id(pairingId)) },
    ikm, { name: "HMAC", hash: "SHA-256", length: 256 }, false, ["sign", "verify"],
  );
}

function fields(parts: Uint8Array[]): Bytes {
  const out: Uint8Array[] = [];
  for (const p of parts) {
    const len = Math.min(p.length, 0xffff);
    out.push(new Uint8Array([len >> 8, len & 0xff]), p.subarray(0, len));
  }
  return concat(...out);
}

function deviceFields(pairingId: string, d: DeviceSide): Bytes {
  return fields([utf8("device"), utf8(id(pairingId)), utf8(id(d.deviceId)), utf8(d.name), utf8(d.kind), d.boxPub, d.signPub]);
}

function hostFields(pairingId: string, h: HostSide, d: DeviceSide, bothWays: boolean): Bytes {
  return fields([utf8("host"), utf8(id(pairingId)), utf8(id(h.hostId)), utf8(id(d.deviceId)), h.boxPub, h.signPub, d.boxPub, d.signPub,
    new Uint8Array([bothWays ? 1 : 0])]);
}

/** The device's MAC (32 bytes), sent with `POST /pairings/{id}/join`. */
export async function deviceMac(secret: Uint8Array, pairingId: string, d: DeviceSide): Promise<Bytes> {
  return new Uint8Array(await subtle().sign("HMAC", await macKey(secret, pairingId), deviceFields(pairingId, d)));
}

/** The host's MAC (32 bytes), as `POST /pairings/{id}/confirm` carries it. */
export async function hostMac(secret: Uint8Array, pairingId: string, h: HostSide, d: DeviceSide, bothWays: boolean): Promise<Bytes> {
  return new Uint8Array(await subtle().sign("HMAC", await macKey(secret, pairingId), hostFields(pairingId, h, d, bothWays)));
}

/** Whether `mac` is the host's MAC over these sides. A web device is never a host, so the host confirms it one way. */
export async function hostMacMatches(secret: Uint8Array, pairingId: string, h: HostSide, d: DeviceSide, mac: Uint8Array): Promise<boolean> {
  if (mac.length !== 32) return false;
  return subtle().verify("HMAC", await macKey(secret, pairingId), concat(mac), hostFields(pairingId, h, d, false));
}

// ---- HT-148: the two numbers ----

/** What the two numbers' hash starts with (pairing.rs `NUMBERS_LABEL`). */
export const NUMBERS_LABEL = "hersir-pair-numbers-1";

/** The two numbers a phone's request shows on the phone and on the computer, three digits each ("047"): from the
 *  computer's two public keys and the phone's, 32 bytes each. */
export async function pairingNumbers(hostBox: Uint8Array, hostSign: Uint8Array, phoneBox: Uint8Array, phoneSign: Uint8Array): Promise<[string, string]> {
  const d = new Uint8Array(await subtle().digest("SHA-256", concat(utf8(NUMBERS_LABEL), hostBox, hostSign, phoneBox, phoneSign)));
  const n = (((d[0] << 24) >>> 0) + (d[1] << 16) + (d[2] << 8) + d[3]) % 1_000_000;
  const three = (x: number) => String(x).padStart(3, "0");
  return [three(Math.floor(n / 1000)), three(n % 1000)];
}
