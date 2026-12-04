// The PWA's pairing code, link and MACs (GA-397), against pairing.rs's rules worked out on their own here
// (webcrypto.test-util.ts): the code (HP- and 40 characters: the pairing id, the secret and the host's hint, 5 bits each,
// then Luhn mod 32), the QR link's part after # and the two MACs (HMAC-SHA256 under HKDF-SHA256, salt "hersir-pair-1",
// info the pairing id, over length-prefixed fields). e2e/web/signin.spec.ts checks them against PC's own Rust too.
import { describe, expect, it } from "vitest";
import { CODE_ALPHABET, deviceMac, hostHint, hostMac, hostMacMatches, readCode, readLink, type DeviceSide, type HostSide } from "./pairing";
import { b64url, pairingCode as code, pairingMac as mac, rand, sha256, utf8 } from "./webcrypto.test-util";

const TYPO = "That pairing code has a typing mistake: check each character and try again.";
const LENGTH = "A pairing code has 40 characters after HP-: check it and type it again.";

describe("the typed code (S3)", () => {
  it("reads the pairing id, the secret and the host's hint back from any code, as typed in any case, with spaces or dashes", () => {
    for (let n = 0; n < 50; n++) {
      const id = crypto.randomUUID();
      const secret = rand(8);
      const hint = n % 8;
      const c = code(id, secret, hint);
      expect(c).toMatch(/^HP-([0-9A-Z]{4}-){9}[0-9A-Z]{4}$/);
      for (const typed of [c, c.toLowerCase(), c.replace(/-/g, " "), c.slice(3), c.replace(/-/g, ""), c.replace(/-/g, "‐")]) {
        expect(readCode(typed)).toEqual({ pairingId: id, secret, hostHint: hint });
      }
    }
  });

  it("reads O as 0 and I or L as 1", () => {
    let c = "";
    let id = "";
    do {
      id = crypto.randomUUID();
      c = code(id, new Uint8Array(8), 3);
    } while (!/[01]/.test(c.slice(3)));
    expect(readCode("HP-" + c.slice(3).replace(/0/g, "O").replace(/1/g, "l")).pairingId).toBe(id);
    expect(readCode("HP-" + c.slice(3).replace(/1/g, "I")).pairingId).toBe(id);
  });

  it("finds every single typing mistake (Luhn mod 32), and says what is wrong with a code that can't be one", () => {
    const c = code(crypto.randomUUID(), rand(8), 5);
    const chars = [...c.slice(3).replace(/-/g, "")];
    for (let i = 0; i < chars.length; i++) {
      for (const other of CODE_ALPHABET) {
        if (other === chars[i]) continue;
        const wrong = [...chars];
        wrong[i] = other;
        expect(() => readCode(wrong.join("")), `${i}: ${other}`).toThrow(TYPO);
      }
    }
    expect(() => readCode("HP-1234")).toThrow(LENGTH);
    expect(() => readCode(`${c}A`)).toThrow(LENGTH);
    expect(() => readCode(c.slice(0, -1) + "U")).toThrow("A pairing code has only the letters and digits it was shown with, not U.");
  });
});

describe("the QR link (https://app.hersir.dev/pair#p=…&h=…&s=…)", () => {
  it("reads the pairing, the computer and the secret, ids in lowercase", () => {
    const [p, h] = [crypto.randomUUID(), crypto.randomUUID()];
    const secret = rand(8);
    expect(readLink(`#p=${p.toUpperCase()}&h=${h}&s=${b64url(secret)}`)).toEqual({ pairingId: p, hostId: h, secret });
    expect(readLink(`p=${p}&h=${h}&s=${b64url(secret)}`)?.pairingId).toBe(p);
  });

  it("is no link without each part, or with a secret that isn't 8 bytes", () => {
    const [p, h] = [crypto.randomUUID(), crypto.randomUUID()];
    const s = (n: number) => b64url(rand(n));
    expect(readLink(`#p=${p}&h=${h}`)).toBeNull();
    expect(readLink(`#p=${p}&s=${s(8)}`)).toBeNull();
    expect(readLink(`#h=${h}&s=${s(8)}`)).toBeNull();
    expect(readLink(`#p=nope&h=${h}&s=${s(8)}`)).toBeNull();
    expect(readLink(`#p=${p}&h=${h}&s=${s(7)}`)).toBeNull();
    expect(readLink(`#p=${p}&h=${h}&s=${s(16)}`)).toBeNull();
    expect(readLink("")).toBeNull();
  });
});

describe("the MACs", () => {
  const pairingId = crypto.randomUUID().toUpperCase();
  const secret = rand(8);
  const device: DeviceSide = { deviceId: crypto.randomUUID(), name: "iPhone (Safari)", kind: "web", boxPub: rand(32), signPub: rand(32) };
  const host: HostSide = { hostId: crypto.randomUUID(), boxPub: rand(32), signPub: rand(32) };
  const hostParts = (both: boolean) => [utf8("host"), utf8(pairingId.toLowerCase()), utf8(host.hostId), utf8(device.deviceId), host.boxPub, host.signPub,
    device.boxPub, device.signPub, new Uint8Array([both ? 1 : 0])];

  it("the device's MAC is HMAC-SHA256 under the secret's HKDF key over its id, name, kind and keys", async () => {
    const want = await mac(secret, pairingId, [utf8("device"), utf8(pairingId.toLowerCase()), utf8(device.deviceId), utf8(device.name), utf8("web"), device.boxPub, device.signPub]);
    expect(await deviceMac(secret, pairingId, device)).toEqual(want);
    // another name, another MAC: the name is covered
    expect(await deviceMac(secret, pairingId, { ...device, name: "Pixel (Chrome)" })).not.toEqual(want);
  });

  it("the host's MAC covers both sides' keys; the phone takes only the one-way MAC over the keys it was given", async () => {
    const want = await mac(secret, pairingId, hostParts(false));
    expect(await hostMac(secret, pairingId, host, device, false)).toEqual(want);
    expect(await hostMacMatches(secret, pairingId, host, device, want)).toBe(true);
    // someone else's key in between
    expect(await hostMacMatches(secret, pairingId, { ...host, boxPub: rand(32) }, device, want)).toBe(false);
    // another secret (a wrong code), a changed byte, both ways, a short MAC
    expect(await hostMacMatches(new Uint8Array(8), pairingId, host, device, want)).toBe(false);
    const changed = want.slice();
    changed[31] ^= 1;
    expect(await hostMacMatches(secret, pairingId, host, device, changed)).toBe(false);
    expect(await hostMacMatches(secret, pairingId, host, device, await mac(secret, pairingId, hostParts(true)))).toBe(false);
    expect(await hostMacMatches(secret, pairingId, host, device, want.slice(0, 16))).toBe(false);
  });

  it("the host's hint is SHA-256 of its id's first byte, 3 lowest bits", async () => {
    for (let n = 0; n < 20; n++) {
      const id = crypto.randomUUID();
      expect(await hostHint(id.toUpperCase())).toBe((await sha256(utf8(id)))[0] & 7);
    }
  });
});
