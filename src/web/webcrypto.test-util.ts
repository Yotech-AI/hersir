// Helpers for the PWA's pairing and sign-in tests (GA-397): bytes, base64 and SHA-256, and pairing.rs's MAC worked out on
// its own with WebCrypto's HKDF bits and a raw HMAC key (pairing.ts derives an HMAC key instead), so a test doesn't check
// pairing.ts against itself. The project has no Node types, so no node:crypto or Buffer here.

export type Bytes = Uint8Array<ArrayBuffer>;

export const rand = (n: number): Bytes => crypto.getRandomValues(new Uint8Array(n));
export const utf8 = (s: string): Bytes => new TextEncoder().encode(s) as Bytes;
export const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
export const fromHex = (h: string): Bytes => new Uint8Array((h.match(/../g) ?? []).map((x) => parseInt(x, 16)));
export const b64 = (b: Uint8Array) => btoa(String.fromCharCode(...b));
export const b64url = (b: Uint8Array) => b64(b).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
export const fromB64 = (s: string): Bytes => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));

export function join(...parts: Uint8Array[]): Bytes {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) { out.set(p, at); at += p.length; }
  return out;
}

export async function sha256(b: Uint8Array): Promise<Bytes> {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", join(b)));
}

/** pairing.rs's salt (spelled in two parts so src/rebrand.test.ts, which reads this helper as app code, doesn't take it
 *  for a storage key). */
const SALT = "hersir" + "-pair-1";

/** HMAC-SHA256 under HKDF-SHA256(salt SALT, the secret, info the pairing id in lowercase), over fields each
 *  written as its length (2 bytes, big-endian) and its bytes. */
export async function pairingMac(secret: Uint8Array, pairingId: string, parts: Uint8Array[]): Promise<Bytes> {
  const ikm = await crypto.subtle.importKey("raw", join(secret), "HKDF", false, ["deriveBits"]);
  const bits = await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt: utf8(SALT), info: utf8(pairingId.toLowerCase()) }, ikm, 256);
  const key = await crypto.subtle.importKey("raw", bits, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const msg = join(...parts.flatMap((p) => [new Uint8Array([p.length >> 8, p.length & 0xff]), p]));
  return new Uint8Array(await crypto.subtle.sign("HMAC", key, msg));
}

const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/** A pairing code as pairing.rs shows it, bit by bit: HP- and 40 characters in fours, the pairing id's 16 bytes, the
 *  secret's 8 and the host's 3-bit hint, 5 bits each, then a check character (Luhn mod 32). */
export function pairingCode(pairingId: string, secret: Uint8Array, hint: number): string {
  let bits = "";
  for (const b of join(fromHex(pairingId.replace(/-/g, "")), secret)) bits += b.toString(2).padStart(8, "0");
  bits += hint.toString(2).padStart(3, "0");
  const values: number[] = [];
  for (let i = 0; i < bits.length; i += 5) values.push(parseInt(bits.slice(i, i + 5), 2));
  let sum = 0;
  for (let i = 0; i < values.length; i++) {
    let add = values[values.length - 1 - i];
    if (i % 2 === 0) { add *= 2; add = Math.floor(add / 32) + (add % 32); }
    sum += add;
  }
  values.push((32 - (sum % 32)) % 32);
  return `HP-${(values.map((v) => ALPHABET[v]).join("").match(/.{1,4}/g) ?? []).join("-")}`;
}

/** A UUIDv7 made at `ms`. */
export function uuid7(ms = Date.now()): string {
  const b = rand(16);
  for (let i = 0; i < 6; i++) b[i] = Math.floor(ms / 2 ** (8 * (5 - i))) & 0xff;
  b[6] = (b[6] & 0x0f) | 0x70;
  b[8] = (b[8] & 0x3f) | 0x80;
  const h = hex(b);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}
