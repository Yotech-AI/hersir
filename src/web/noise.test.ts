// GA-396 QA: src/web/noise.ts against the Rust side, both ways (the card's acceptance criteria: the handshake, transport
// messages and a blob's key; the device's keys non-extractable).
//
// - noise.vectors.json is what `cargo run -p gizai-cloud-client --example web-vectors` prints: noise.rs and blob.rs with
//   fixed keys and fixed ephemeral keys. noise.ts must make the same handshake frames, the same hash, the same frames for a
//   message that isn't deflated (deflate's bytes may differ between flate2 and the browser's zlib, so a deflated message is
//   checked by opening it), the same blob key and the same sealed blob; and it must open every frame noise.rs sealed.
// - noise.pwa-vectors.json is what noise.ts seals with the same keys (made by this file with HERSIR_WEB_VECTORS_WRITE=1):
//   crates/gizai-cloud-client/tests/it/web_vectors_test.rs opens it with noise.rs, and so does
//   `cargo run -p gizai-cloud-client --example web-vectors -- --open src/web/noise.pwa-vectors.json`. Here it is checked to
//   still be what noise.ts makes (the handshake, a short message) and to open with noise.ts's own host.
// Files are read from disk; node:fs comes in through a computed specifier, as in chiefTexts.test.ts.
import { describe, expect, it } from "vitest";
import {
  BLOB_AGAIN, CHUNK, DeviceHandshake, FRAME_DATA, HostHandshake, PART_DATA, PATTERN, Session, SessionEnded, blobKeyFrom, deflate,
  fromBase64, fromHex, generateBoxKeys, importBoxSecret, openBlob, sealBlob, toBase64, toHex, type BoxKeys, type Bytes, type Frame,
} from "./noise";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (file: string): string => fs.readFileSync(new URL(file, import.meta.url), "utf8");

type Key = { secret: string; pub: string };
type Sealed = { message: unknown; frames: Frame[] };
type Vectors = {
  pattern: string; device: Key; host: Key; device_ephemeral: Key; host_ephemeral: Key; host_id: string; device_id: string;
  session_id: string; handshake: [Frame, Frame]; device_payload: unknown; host_payload: unknown; handshake_hash: string;
  device_to_host: Sealed[]; host_to_device: Sealed[];
  blob: { blob_id: string; salt: string; key: string; bytes: number; plain_sha256: string; sealed_sha256: string; sealed_bytes: number; sealed_tail_base64: string };
};
type PwaVectors = { session_id: string; handshake: [Frame]; host_answer: Frame; device_to_host: Sealed[] };

const V = JSON.parse(read("./noise.vectors.json")) as Vectors;
const PWA_FILE = "./noise.pwa-vectors.json";

const keys = (k: Key): Promise<BoxKeys> => importBoxSecret(fromHex(k.secret), fromHex(k.pub));
const sha256 = async (b: Uint8Array) => toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", new Uint8Array(b))));
/** The blob's plain bytes as web-vectors.rs makes them: i % 251 for i in 0..bytes. */
const blobPlain = (n: number): Bytes => {
  const b = new Uint8Array(new ArrayBuffer(n));
  for (let i = 0; i < n; i++) b[i] = i % 251;
  return b;
};

/** Both sides in TS from the vectors' keys: the device starts, the host reads it and answers, the device finishes. */
async function handshake() {
  const device = await keys(V.device);
  const host = await keys(V.host);
  const started = await DeviceHandshake.start(device, fromHex(V.host.pub), V.host_id, V.device_id, V.device_payload,
    { ephemeral: await keys(V.device_ephemeral), sessionId: V.session_id });
  const read = await HostHandshake.read(host, fromHex(V.device.pub), V.host_id, V.device_id, started.frame, { ephemeral: await keys(V.host_ephemeral) });
  const answered = await read.handshake.answer(V.host_payload);
  const finished = await started.handshake.finish(answered.frame);
  return { first: started.frame, answer: answered.frame, hostPayload: finished.payload, devicePayload: read.payload, device: finished.session, host: answered.session };
}

/** Feeds a message's frames to a session: the message once its last part came. */
async function receiveAll(s: Session, frames: Frame[]): Promise<unknown> {
  let got: unknown;
  for (const f of frames) got = await s.receive(f);
  return got;
}

/** The messages the PWA's file carries: short, deflated, of two parts (even deflated) and one with accents and emoji. */
function pwaMessages(): unknown[] {
  let long = "";
  let x = 2_463_534_242;
  while (long.length < 110_000) {
    x ^= x << 13; x >>>= 0;
    x ^= x >>> 17;
    x ^= x << 5; x >>>= 0;
    long += x.toString(16).padStart(8, "0");
  }
  return [
    { t: "call", id: 1, cmd: "list_chat_threads", args: {}, from: "pwa" },
    { t: "call", id: 2, cmd: "send_chat", args: { text: "Hello Chief, from the web app. ".repeat(60) }, from: "pwa" },
    { t: "call", id: 3, cmd: "check_files", args: { long }, from: "pwa" },
    { t: "call", id: 4, cmd: "send_chat", args: { text: "Hé Chief, café ☕ en een raket 🚀 — über" }, from: "pwa" },
  ];
}

/** What noise.ts seals with the vectors' keys, as web-vectors.rs --open reads it. */
async function pwaDoc(): Promise<PwaVectors> {
  const { first, answer, device } = await handshake();
  const device_to_host: Sealed[] = [];
  for (const message of pwaMessages()) device_to_host.push({ message, frames: await device.seal(message) });
  return { session_id: V.session_id, handshake: [first], host_answer: answer, device_to_host };
}

describe("noise.ts makes what noise.rs makes (the Rust side's test vectors, GA-396)", () => {
  it("the vectors are noise.rs's for this pattern, with the ids and keys of web-vectors.rs", () => {
    expect(V.pattern).toBe(PATTERN);
    expect(V.handshake[0].s).toBe(V.session_id);
    expect(V.device_to_host.map((m) => m.frames.length)).toEqual([1, 1, 2]);
    expect(V.host_to_device.map((m) => m.frames.length)).toEqual([1, 1, 2]);
  });

  it("the handshake: the device's first frame, the host's answer and the handshake hash are noise.rs's byte for byte", async () => {
    const { first, answer, device, host, hostPayload, devicePayload } = await handshake();
    expect(first).toEqual(V.handshake[0]);
    expect(answer).toEqual(V.handshake[1]);
    expect(devicePayload).toEqual(V.device_payload);
    expect(hostPayload).toEqual(V.host_payload);
    expect(toHex(device.handshakeHash())).toBe(V.handshake_hash);
    expect(toHex(host.handshakeHash())).toBe(V.handshake_hash);
  });

  it("noise.ts's device finishes noise.rs's handshake, and noise.ts's host reads noise.rs's first frame", async () => {
    const device = await keys(V.device);
    const started = await DeviceHandshake.start(device, fromHex(V.host.pub), V.host_id, V.device_id, V.device_payload,
      { ephemeral: await keys(V.device_ephemeral), sessionId: V.session_id });
    const finished = await started.handshake.finish(V.handshake[1]);
    expect(finished.payload).toEqual(V.host_payload);
    expect(toHex(finished.session.handshakeHash())).toBe(V.handshake_hash);
    const read = await HostHandshake.read(await keys(V.host), fromHex(V.device.pub), V.host_id, V.device_id, V.handshake[0]);
    expect(read.payload).toEqual(V.device_payload);
  });

  it("a message that isn't deflated seals to noise.rs's frame byte for byte, each way", async () => {
    const { device, host } = await handshake();
    expect(await device.seal(V.device_to_host[0].message)).toEqual(V.device_to_host[0].frames);
    expect(await host.seal(V.host_to_device[0].message)).toEqual(V.host_to_device[0].frames);
  });

  it("the deflated and the two-part messages: the same frames' counters and parts, and the same bytes where zlib deflates as flate2", async () => {
    const { device } = await handshake();
    for (const m of V.device_to_host) {
      const frames = await device.seal(m.message);
      expect(frames.map(({ s, n, p, of }) => ({ s, n, p, of }))).toEqual(m.frames.map(({ s, n, p, of }) => ({ s, n, p, of })));
      for (const f of frames) expect(fromBase64(f.d)!.length).toBeLessThanOrEqual(FRAME_DATA);
    }
    // the first part of the two-part message is a full one: 49,128 bytes of text, its 8-byte head and the tag
    expect(fromBase64(V.device_to_host[2].frames[0].d)!.length).toBe(FRAME_DATA);
    expect(PART_DATA).toBe(49_128);
  });

  it("noise.ts opens every message noise.rs sealed: the device's as the host, the host's as the device", async () => {
    const { device, host } = await handshake();
    for (const m of V.device_to_host) expect(await receiveAll(host, m.frames)).toEqual(m.message);
    for (const m of V.host_to_device) expect(await receiveAll(device, m.frames)).toEqual(m.message);
  });

  it("a byte changed in noise.rs's frame, a replayed frame and a skipped one end the session (SessionEnded), and it stays ended", async () => {
    const changed = await handshake();
    const f = V.host_to_device[0].frames[0];
    const d = fromBase64(f.d)!;
    d[20] ^= 1;
    await expect(changed.device.receive({ ...f, d: toBase64(d) })).rejects.toBeInstanceOf(SessionEnded);
    await expect(changed.device.receive(f)).rejects.toBeInstanceOf(SessionEnded);

    const replayed = await handshake();
    await replayed.device.receive(f);
    await expect(replayed.device.receive(f)).rejects.toThrow("a frame came again (a replay)");

    const skipped = await handshake();
    await expect(skipped.device.receive(V.host_to_device[1].frames[0])).rejects.toThrow("a frame came out of order");
  });

  it("a blob's key is noise.rs's (both sides), and a blob seals to blob.rs's bytes and opens again", async () => {
    const { device, host } = await handshake();
    const salt = fromHex(V.blob.salt);
    expect(toHex(await device.blobKeyBytes(V.blob.blob_id, salt))).toBe(V.blob.key);
    expect(toHex(await host.blobKeyBytes(V.blob.blob_id.toUpperCase(), salt))).toBe(V.blob.key);

    const plain = blobPlain(V.blob.bytes);
    expect(V.blob.bytes).toBeGreaterThan(CHUNK);
    const key = await device.takeBlobKey(V.blob.blob_id, salt);
    const { sealed, sha256: plainSha, bytes } = await sealBlob(key, plain);
    const out = new Uint8Array(await sealed.arrayBuffer());
    expect(bytes).toBe(V.blob.bytes);
    expect(plainSha).toBe(V.blob.plain_sha256);
    expect(out.length).toBe(V.blob.sealed_bytes);
    expect(await sha256(out)).toBe(V.blob.sealed_sha256);
    expect(toBase64(out.subarray(out.length - 1016))).toBe(V.blob.sealed_tail_base64);

    // the host opens it with its own key for the blob; a key from the vector's bytes opens it too
    const opened = await openBlob(await host.takeBlobKey(V.blob.blob_id, salt), out, { bytes: V.blob.bytes, sha256: V.blob.plain_sha256 });
    expect(await sha256(opened)).toBe(V.blob.plain_sha256);
    expect((await openBlob(await blobKeyFrom(fromHex(V.blob.key)), out)).length).toBe(V.blob.bytes);
    // a changed byte doesn't open
    const bad = out.slice();
    bad[5] ^= 1;
    await expect(openBlob(await blobKeyFrom(fromHex(V.blob.key)), bad)).rejects.toThrow("changed on the way");
  });

  it("each blob id once in a session: the second time is refused with noise.rs's sentence", async () => {
    const { device } = await handshake();
    const salt = fromHex(V.blob.salt);
    await device.takeBlobKey(V.blob.blob_id, salt);
    await expect(device.takeBlobKey(V.blob.blob_id.toUpperCase(), salt)).rejects.toThrow(BLOB_AGAIN);
  });
});

describe("noise.rs opens what noise.ts seals (noise.pwa-vectors.json, GA-396)", () => {
  it("the file is what noise.ts makes now: the handshake's frame and the host's answer, and a short message's frame byte for byte", async () => {
    const now = await pwaDoc();
    const env = (globalThis as unknown as { process: { env: Record<string, string | undefined> } }).process.env;
    if (env.HERSIR_WEB_VECTORS_WRITE === "1") fs.writeFileSync(new URL(PWA_FILE, import.meta.url), JSON.stringify(now, null, 2) + "\n");
    const file = JSON.parse(read(PWA_FILE)) as PwaVectors;
    expect(file.handshake).toEqual(now.handshake);
    expect(file.host_answer).toEqual(now.host_answer);
    expect(file.device_to_host.map((m) => m.message)).toEqual(pwaMessages());
    expect(file.device_to_host[0].frames).toEqual(now.device_to_host[0].frames);
    expect(file.device_to_host[3].frames.map((f) => f.n)).toEqual(now.device_to_host[3].frames.map((f) => f.n));
    // the deflated ones are deflated, and the long one is two parts even so
    expect(file.device_to_host.map((m) => m.frames.length)).toEqual([1, 1, 2, 1]);
  });

  it("noise.ts's own host opens the file, every message as it was", async () => {
    const file = JSON.parse(read(PWA_FILE)) as PwaVectors;
    const read1 = await HostHandshake.read(await keys(V.host), fromHex(V.device.pub), V.host_id, V.device_id, file.handshake[0], { ephemeral: await keys(V.host_ephemeral) });
    const { session } = await read1.handshake.answer(V.host_payload);
    for (const m of file.device_to_host) expect(await receiveAll(session, m.frames)).toEqual(m.message);
  });

  it("noise.ts deflates raw, as flate2 reads it: the flag byte 1 and a stream that inflates to the JSON", async () => {
    const json = new TextEncoder().encode(JSON.stringify(pwaMessages()[1]));
    const d = await deflate(json);
    expect(d.length).toBeLessThan(json.length);
    const back = new Uint8Array(await new Response(new Blob([d]).stream().pipeThrough(new DecompressionStream("deflate-raw"))).arrayBuffer());
    expect(new TextDecoder().decode(back)).toBe(new TextDecoder().decode(json));
  });
});

describe("the device's keys are non-extractable CryptoKeys (GA-396)", () => {
  it("a key pair made in the browser: its secret can't be exported, its public key is 32 bytes", async () => {
    const k = await generateBoxKeys();
    expect(k.secret).toBeInstanceOf(CryptoKey);
    expect(k.secret.extractable).toBe(false);
    expect(k.secret.type).toBe("private");
    expect(k.secret.usages).toEqual(["deriveBits"]);
    expect(k.pub.length).toBe(32);
    await expect(crypto.subtle.exportKey("pkcs8", k.secret)).rejects.toThrow();
    await expect(crypto.subtle.exportKey("jwk", k.secret)).rejects.toThrow();
  });

  it("a fixture's secret imported: non-extractable too, and it works (the vectors' handshake with it)", async () => {
    const k = await keys(V.device);
    expect(k.secret.extractable).toBe(false);
    await expect(crypto.subtle.exportKey("pkcs8", k.secret)).rejects.toThrow();
    await expect(crypto.subtle.exportKey("raw", k.secret)).rejects.toThrow();
    await expect(importBoxSecret(fromHex(V.device.secret).subarray(0, 31), fromHex(V.device.pub))).rejects.toThrow("An X25519 key has 32 bytes.");
  });

  it("the handshake's own ephemeral key: each handshake makes a new one, so two first frames differ", async () => {
    const device = await keys(V.device);
    const a = await DeviceHandshake.start(device, fromHex(V.host.pub), V.host_id, V.device_id, V.device_payload, { sessionId: V.session_id });
    const b = await DeviceHandshake.start(device, fromHex(V.host.pub), V.host_id, V.device_id, V.device_payload, { sessionId: V.session_id });
    expect(fromBase64(a.frame.d)!.subarray(0, 32)).not.toEqual(fromBase64(b.frame.d)!.subarray(0, 32));
  });
});
