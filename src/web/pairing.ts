// Pairing the PWA with a computer (research 3.13 and 5.8; GA-397), as crates/gizai-cloud-client/src/pairing.rs has it:
//
// - **The QR link** the computer's Add a device shows: `https://app.hersir.dev/pair#p=<pairing id>&h=<host id>&s=<secret,
//   base64url>` (`readLink`). The part after `#` never goes into a request: main.ts takes it out of the address at once.
// - **The code** to type instead: `HP-` and 40 characters in groups of four (`readCode`): the pairing id's 16 bytes, the
//   secret's 8 and a 3-bit hint of the host, 5 bits each, then a check character (Luhn mod 32).
// - **The MACs**: HMAC-SHA256 under HKDF-SHA256(salt "hersir-pair-1", the secret, info the pairing id), over fields each
//   written as its length (2 bytes, big-endian) and its bytes: the device's (`deviceMac`, sent with the join) and the
//   host's (`hostMac`, checked before the host is kept). The key is a non-extractable `CryptoKey`.
import { concat, fromBase64, toHex, utf8, type Bytes } from "./noise";

/** The code's alphabet: the recovery code's (keys.rs `CODE_ALPHABET`). */
export const CODE_ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
export const CODE_PREFIX = "HP";
/** The characters after `HP-`: 39 for its 195 bits, and the check character. */
export const CODE_CHARS = 40;
export const SECRET_LEN = 8;
/** How long a pairing can be joined and confirmed: 5 minutes. */
export const PAIRING_MS = 5 * 60 * 1000;

/** A pairing as the link or the code gives it. `hostId` from the link; `hostHint` from the code. */
export type PairingOffer = { pairingId: string; secret: Bytes; hostId?: string; hostHint?: number };

const subtle = () => globalThis.crypto.subtle;
const DASHES = /[-‐-―−]/g;

/** An id as the MACs take it: trimmed, in lowercase. */
const id = (s: string) => s.trim().toLowerCase();

/** The check character's value: Luhn mod 32 over the values, from the right, every second one doubled. */
export function checkValue(values: number[]): number {
  let sum = 0;
  for (let i = 0; i < values.length; i++) {
    let add = values[values.length - 1 - i];
    if (i % 2 === 0) {
      add *= 2;
      add = Math.floor(add / 32) + (add % 32);
    }
    sum += add;
  }
  return (32 - (sum % 32)) % 32;
}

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

/** Reads a typed code: any case, spaces and dashes ignored, with or without `HP` in front; O is read as 0, I and L as 1.
 *  Throws pairing.rs's sentences for a code that can't be one. */
export function readCode(typed: string): PairingOffer {
  let chars = [...typed.replace(/\s/g, "").replace(DASHES, "").toUpperCase()];
  if (chars.length === CODE_CHARS + CODE_PREFIX.length && chars[0] === "H" && chars[1] === "P") chars = chars.slice(2);
  if (chars.length !== CODE_CHARS) throw new Error(`A pairing code has ${CODE_CHARS} characters after ${CODE_PREFIX}-: check it and type it again.`);
  const values: number[] = [];
  for (const raw of chars) {
    const c = raw === "O" ? "0" : raw === "I" || raw === "L" ? "1" : raw;
    const v = CODE_ALPHABET.indexOf(c);
    if (v < 0) throw new Error(`A pairing code has only the letters and digits it was shown with, not ${c}.`);
    values.push(v);
  }
  const check = values.pop() as number;
  if (checkValue(values) !== check) throw new Error("That pairing code has a typing mistake: check each character and try again.");
  const last = values[values.length - 1];
  const bytes: number[] = [];
  let acc = 0;
  let bits = 0;
  for (const v of values.slice(0, -1)) {
    acc = (acc << 5) | v;
    bits += 5;
    if (bits >= 8) {
      bits -= 8;
      bytes.push((acc >> bits) & 0xff);
    }
    acc &= (1 << bits) - 1;
  }
  // 38 characters: 23 bytes and 6 bits; the last character's 2 high bits end the 24th byte, its 3 low ones are the hint
  acc = (acc << 2) | (last >> 3);
  bytes.push(acc & 0xff);
  if (bytes.length !== 16 + SECRET_LEN) throw new Error("That isn't a pairing code.");
  return { pairingId: uuidText(new Uint8Array(bytes.slice(0, 16))), secret: new Uint8Array(bytes.slice(16)), hostHint: last & 7 };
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

/** The 3 bits that tell which of the account's computers showed a code: SHA-256 of its id's first byte, 3 lowest bits. */
export async function hostHint(hostId: string): Promise<number> {
  const d = new Uint8Array(await subtle().digest("SHA-256", utf8(id(hostId))));
  return d[0] & 7;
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
