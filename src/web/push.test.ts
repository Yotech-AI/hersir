// GA-400 QA: a computer's sealed push opened on the phone (push.ts), against GA-399's test vector
// (crates/gizai-cloud-client/tests/push-vector.json, made by the computer's own Rust code): the HKDF info, the push key from
// the X25519 secret, and the sealed bytes opened with the device's non-extractable secret and the computer's box key, to
// GA-321's title and body. A body it can't open (changed, another computer's, not HP1, no title) gives GA-321's fallback.
// Bodies for the other cases are sealed here with WebCrypto's AES-GCM, not with push.ts.
import { describe, expect, it } from "vitest";
import vector from "../../crates/gizai-cloud-client/tests/push-vector.json";
import { importBoxSecret, generateBoxKeys } from "./noise";
import {
  HOST_PARAM, INFO, MAGIC, OVERHEAD, fallbackTitle, info, openAddress, openFrom, openPush, pushKey, pushKeyFrom, safeUrl, sealedOf, shownOf,
  type PushHost,
} from "./push";
import { fromB64, fromHex, hex, join, utf8 } from "./webcrypto.test-util";

const SEALED = fromHex(vector.sealed_hex);
const JSON_PUSH = JSON.parse(vector.json) as { kind: string; title: string; body: string; url: string; host: string };

/** The vector's device: its secret imported non-extractable, as the PWA keeps it. */
async function device(hosts: PushHost[]) {
  const box = await importBoxSecret(fromHex(vector.device_box_secret), fromHex(vector.device_box_pub));
  return { deviceId: vector.device_id, box, hosts };
}
const PC: PushHost = { hostId: vector.host_id, name: "PC", boxPub: fromHex(vector.host_box_pub) };

/** The vector's push key as an AES-GCM key, to seal other bodies with. */
async function sealer(): Promise<CryptoKey> {
  return crypto.subtle.importKey("raw", fromHex(vector.push_key_hex), { name: "AES-GCM" }, false, ["encrypt"]);
}
async function seal(json: string, nonce = crypto.getRandomValues(new Uint8Array(12))): Promise<Uint8Array> {
  const ct = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce }, await sealer(), utf8(json)));
  return join(utf8("HP1"), nonce, ct);
}

describe("the push key (GA-399's test vector)", () => {
  it("the HKDF info is hersir-push-1, the host id and the device id, in lowercase with nothing between them", () => {
    expect(INFO).toBe("hersir-push-1");
    expect(hex(info(vector.host_id, vector.device_id))).toBe(vector.info);
    // ids in capitals or with spaces around give the same info
    expect(hex(info(` ${vector.host_id.toUpperCase()} `, vector.device_id.toUpperCase()))).toBe(vector.info);
  });

  it("HKDF-SHA256 with no salt of the shared secret gives the vector's push key", async () => {
    expect(hex(await pushKeyFrom(fromHex(vector.shared_secret), vector.host_id, vector.device_id))).toBe(vector.push_key_hex);
  });

  it("the device's non-extractable X25519 secret and the computer's box key open the vector's sealed bytes", async () => {
    const d = await device([PC]);
    expect(d.box.secret.extractable).toBe(false);
    const key = await pushKey(d.box.secret, PC.boxPub, PC.hostId, d.deviceId);
    expect(key.usages).toEqual(["decrypt"]);
    expect(key.extractable).toBe(false);
    expect(SEALED.length).toBe(vector.sealed_bytes);
    expect(await openPush(key, SEALED)).toEqual(JSON_PUSH);
  });

  it("a computer's key that gives the all-zero secret is refused", async () => {
    const d = await device([]);
    // the all-zero point is of low order: X25519 with it gives 32 zero bytes (or the browser refuses it outright)
    await expect(pushKey(d.box.secret, new Uint8Array(32), PC.hostId, d.deviceId)).rejects.toThrow();
  });
});

describe("sealedOf: the push's data, as bytes or as base64 text", () => {
  it("bytes that start with HP1 as they are", () => {
    expect(sealedOf(SEALED.buffer as ArrayBuffer)).toEqual(SEALED);
    expect(sealedOf(SEALED)).toEqual(SEALED);
  });

  it("the base64 text of them, as Chrome DevTools' Push button and CDP carry it, also with a newline", () => {
    expect(sealedOf(utf8(vector.sealed_base64))).toEqual(SEALED);
    expect(sealedOf(utf8(`${vector.sealed_base64}\n`))).toEqual(SEALED);
    expect(fromB64(vector.post_push.body)).toEqual(SEALED);
  });

  it("nothing, other bytes, or base64 of something else: null", () => {
    expect(sealedOf(null)).toBeNull();
    expect(sealedOf(undefined)).toBeNull();
    expect(sealedOf(new Uint8Array(0))).toBeNull();
    expect(sealedOf(utf8("{\"title\":\"hello\"}"))).toBeNull();
    expect(sealedOf(utf8(btoa("HQ1 not a push")))).toBeNull();
    expect(sealedOf(new Uint8Array([0xff, 0xfe, 0x00]))).toBeNull();
  });
});

describe("openPush and openFrom", () => {
  it("each paired computer's key in turn: the right one opens it, and says which computer sent it", async () => {
    const other = await generateBoxKeys();
    const mac: PushHost = { hostId: "0193a5b0-0000-7000-8000-00000000abcd", name: "MacBook", boxPub: other.pub };
    const opened = await openFrom(await device([mac, PC]), SEALED);
    expect(opened?.host).toBe(PC);
    expect(opened?.push.title).toBe("PC: The Chief waits for your OK: Café opening hours");
  });

  it("another computer's key, or a computer that gives no key, skips to the next and opens nothing at the end", async () => {
    const other = await generateBoxKeys();
    const mac: PushHost = { hostId: "0193a5b0-0000-7000-8000-00000000abcd", name: "MacBook", boxPub: other.pub };
    const broken: PushHost = { hostId: "0193a5b0-0000-7000-8000-00000000dead", name: "Old", boxPub: new Uint8Array(32) };
    expect(await openFrom(await device([broken, mac]), SEALED)).toBeNull();
    expect((await openFrom(await device([broken, PC]), SEALED))?.host).toBe(PC);
    expect(await openFrom(await device([]), SEALED)).toBeNull();
  });

  it("a changed byte anywhere (nonce, text or tag), a cut body or no HP1 at the start: null", async () => {
    const d = await device([PC]);
    const key = await pushKey(d.box.secret, PC.boxPub, PC.hostId, d.deviceId);
    for (const at of [3, 10, 40, SEALED.length - 1]) {
      const bad = SEALED.slice();
      bad[at] ^= 1;
      expect(await openPush(key, bad), `byte ${at}`).toBeNull();
    }
    expect(await openPush(key, SEALED.subarray(0, SEALED.length - 1))).toBeNull();
    expect(await openPush(key, SEALED.subarray(0, OVERHEAD - 1))).toBeNull();
    const hp2 = SEALED.slice();
    hp2[2] = "2".charCodeAt(0);
    expect(await openPush(key, hp2)).toBeNull();
    expect(MAGIC).toBe("HP1");
  });

  it("JSON with no title, or no JSON, opens to null; fields that aren't text become empty, the host lowercase", async () => {
    const d = await device([PC]);
    const key = await pushKey(d.box.secret, PC.boxPub, PC.hostId, d.deviceId);
    expect(await openPush(key, await seal(JSON.stringify({ kind: "approval", body: "b", url: "#/chat/1", host: PC.hostId })))).toBeNull();
    expect(await openPush(key, await seal("not json"))).toBeNull();
    expect(await openPush(key, await seal(JSON.stringify({ title: "PC: hi", body: 3, url: null, host: PC.hostId.toUpperCase() }))))
      .toEqual({ kind: "", title: "PC: hi", body: "", url: "", host: PC.hostId });
  });
});

describe("what a push shows (GA-321's frame N) and what a tap opens", () => {
  it("an opened push: the computer's title and body, its chat's url and computer, tagged per computer and chat", async () => {
    const opened = await openFrom(await device([PC]), SEALED);
    expect(shownOf(opened, [PC])).toEqual({
      title: "PC: The Chief waits for your OK: Café opening hours",
      options: {
        body: "2 actions to approve or discard",
        tag: `${PC.hostId}:#/chat/0193a5c2-4d5e-7f60-8172-93a4b5c6d7e8`,
        data: { url: "#/chat/0193a5c2-4d5e-7f60-8172-93a4b5c6d7e8", host: PC.hostId },
      },
    });
  });

  it("a push it can't open: GA-321's fallback, Hersir: something on PC needs you, no body, opening the app's chat", () => {
    expect(shownOf(null, [PC])).toEqual({ title: "Hersir: something on PC needs you", options: { tag: "hersir", data: { url: "#/chat", host: null } } });
    expect(fallbackTitle(["PC", "MacBook"])).toBe("Hersir: something on PC or MacBook needs you");
    expect(fallbackTitle(["PC", "MacBook", "Mini"])).toBe("Hersir: something on PC, MacBook or Mini needs you");
    expect(fallbackTitle([])).toBe("Hersir: something on your computer needs you");
  });

  it("a push with an empty body shows no body; a url that isn't the PWA's own opens the chat instead", async () => {
    const d = await device([PC]);
    const opened = await openFrom(d, await seal(JSON.stringify({ kind: "leadAsks", title: "PC: The Chief asks: x", body: "", url: "javascript:alert(1)", host: PC.hostId })));
    const shown = shownOf(opened, [PC]);
    expect(shown.title).toBe("PC: The Chief asks: x");
    expect(shown.options).not.toHaveProperty("body");
    expect(shown.options.data.url).toBe("#/chat");
  });

  it("safeUrl keeps the chat, a chat, the Archive, a card and Settings; anything else is the chat", () => {
    for (const u of ["#/chat", "#/chat/0193a5c2-4d5e-7f60-8172-93a4b5c6d7e8", "#/chats", "#/task/GA-12", "#/settings",
      // HT-7: the chat at what the Chief asked
      "#/chat?item=0193a5c2-4d5e-7f60-8172-93a4b5c6d7e8"]) expect(safeUrl(u)).toBe(u);
    for (const u of [null, undefined, "", "https://evil.example/", "//evil.example", "#/chat/a b", "#/board", "#/chat/1/2", "javascript:void(0)",
      "#/chat?item=", "#/chat?item=a b", "#/chat?item=a&x=1", "#/chat/c1?item=a", "#/task/GA-12?item=a"])
      expect(safeUrl(u)).toBe("#/chat");
  });

  it("a tap with no PWA open opens /?hersir.host=<id>#<url> in the worker's scope", () => {
    expect(HOST_PARAM).toBe("hersir.host");
    expect(openAddress("https://app.hersir.dev/", { url: "#/chat/abc", host: PC.hostId.toUpperCase() }))
      .toBe(`https://app.hersir.dev/?hersir.host=${PC.hostId}#/chat/abc`);
    expect(openAddress("https://app.hersir.dev/", { url: "#/chat?item=m1", host: PC.hostId })).toBe(`https://app.hersir.dev/?hersir.host=${PC.hostId}#/chat?item=m1`);
    // the fallback has no computer: the PWA opens as it would
    expect(openAddress("https://app.hersir.dev/", { url: "#/chat", host: null })).toBe("https://app.hersir.dev/#/chat");
    // a host that isn't an id, or a url that isn't the PWA's, is left out
    expect(openAddress("https://app.hersir.dev/", { url: "https://evil.example", host: "x&y=1" })).toBe("https://app.hersir.dev/#/chat");
    expect(openAddress("https://app.hersir.dev/", null)).toBe("https://app.hersir.dev/#/chat");
  });
});
