// The PWA's pairing (GA-397, HT-148), against pairing.rs's rules worked out on their own here (webcrypto.test-util.ts):
// the two numbers of a signed-in phone's request (HT-148; the typed code went), the QR link's part after # and the two
// MACs (HMAC-SHA256 under HKDF-SHA256, salt "hersir-pair-1", info the pairing id, over length-prefixed fields).
import { describe, expect, it } from "vitest";
import { NUMBERS_LABEL, deviceMac, hostMac, hostMacMatches, pairingNumbers, readLink, type DeviceSide, type HostSide } from "./pairing";
import { b64url, pairingMac as mac, rand, sha256, utf8 } from "./webcrypto.test-util";

// HT-148: the same four keys give these numbers in pairing.rs too (crates/gizai-cloud-client/tests/it/ht148_pair_request_test.rs)
const key = (b: number) => new Uint8Array(32).fill(b);

describe("the two numbers (HT-148): a signed-in phone's request, as the computer shows them too", () => {
  it("are SHA-256 of the label and the four keys: the first 4 bytes, big-endian, mod 1,000,000, split in two of three digits", async () => {
    for (let n = 0; n < 30; n++) {
      const [hb, hs, pb, ps] = [rand(32), rand(32), rand(32), rand(32)];
      const d = await sha256(new Uint8Array([...utf8(NUMBERS_LABEL), ...hb, ...hs, ...pb, ...ps]));
      const v = new DataView(d.buffer, d.byteOffset).getUint32(0) % 1_000_000;
      const want = [String(Math.floor(v / 1000)).padStart(3, "0"), String(v % 1000).padStart(3, "0")];
      const got = await pairingNumbers(hb, hs, pb, ps);
      expect(got).toEqual(want);
      expect(got.every((x) => /^\d{3}$/.test(x))).toBe(true);
    }
    expect(NUMBERS_LABEL).toBe("hersir-pair-numbers-1");
  });

  it("are the same as pairing.rs's for the same keys (fixed vectors)", async () => {
    expect(await pairingNumbers(key(1), key(2), key(3), key(4))).toEqual(["819", "509"]);
    expect(await pairingNumbers(key(0), key(0), key(0), key(0))).toEqual(["853", "564"]);
    // the computer's keys first: the other way round is other numbers
    expect(await pairingNumbers(key(3), key(4), key(1), key(2))).toEqual(["609", "635"]);
  });

  it("a look-alike request (another X25519 or Ed25519 key, on either side) shows other numbers", async () => {
    const [hb, hs, pb, ps] = [rand(32), rand(32), rand(32), rand(32)];
    const real = (await pairingNumbers(hb, hs, pb, ps)).join(" ");
    const others = new Set<string>();
    for (let n = 0; n < 10; n++) {
      for (const k of [[rand(32), hs, pb, ps], [hb, rand(32), pb, ps], [hb, hs, rand(32), ps], [hb, hs, pb, rand(32)]] as Uint8Array[][]) {
        const got = (await pairingNumbers(k[0], k[1], k[2], k[3])).join(" ");
        expect(got).not.toBe(real);
        others.add(got);
      }
    }
    expect(others.size).toBe(40);
    // one bit of the phone's key is enough
    const flipped = pb.slice();
    flipped[0] ^= 1;
    expect((await pairingNumbers(hb, hs, flipped, ps)).join(" ")).not.toBe(real);
  });
});

describe("the typed code went (HT-148)", () => {
  it("pairing.ts no longer reads a typed code or a host's hint", async () => {
    const m = await import("./pairing");
    for (const gone of ["readCode", "hostHint", "checkValue", "CODE_ALPHABET", "CODE_PREFIX", "CODE_CHARS"]) expect(gone in m, gone).toBe(false);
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
});
