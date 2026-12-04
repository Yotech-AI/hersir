// Remote's session between the PWA and a host (PROTOCOL.md, *The session*; research 3.13 and 5.8; GA-396), on WebCrypto:
// `Noise_KK_25519_AESGCM_SHA256`, byte for byte as crates/gizai-cloud-client/src/noise.rs, and the blobs of blob.rs.
//
// - **Keys**: the device's X25519 secret is a non-extractable `CryptoKey` (`generateBoxKeys`, `importBoxSecret`); so is
//   each handshake's ephemeral key. The symmetric keys are non-extractable AES-GCM `CryptoKey`s. The chaining key and the
//   handshake hash are bytes, as Noise's HKDF needs them.
// - **The handshake**: the prologue is `"hersir-remote/1" ‖ host id ‖ device id` (the ids in lowercase); the device starts
//   (`DeviceHandshake.start`), the host answers (`HostHandshake`, here for the test vectors and the tests' own host).
// - **Messages**: JSON, at most 1 MiB, with one flag byte in front of it: 0 as it is, 1 deflated (raw DEFLATE, for a
//   message over 1 KiB). That text is cut into parts of at most 49,128 bytes (`PART_DATA`), each sealed as one Noise
//   transport message of at most 49,152 bytes (`FRAME_DATA`) whose plaintext is the part's `p` and `of` (4 bytes each,
//   big-endian) and the part's bytes, and sent as one `client-m` frame `{ s, n, p, of, d }`.
// - **Counters**: `n` counts a side's frames from 0 (the handshake's message is 0). A frame that isn't the next one, whose
//   part isn't the next one, that doesn't open, or whose `p` or `of` isn't the one sealed in it ends the session
//   (`SessionEnded`): the caller drops it and starts a new one.
// - **12 hours** at most; then `seal` and `receive` refuse.
// - **Blob keys**: `HKDF-SHA256(ikm = the handshake hash, info = "hersir-blob" ‖ blob id ‖ salt)`, the salt 32 random bytes
//   the blob's sender picks for each file; each blob id once in a session (`takeBlobKey`).
// - **Blobs**: the file in 4 MiB chunks, each sealed whole with AES-256-GCM (its tag after it), chunk `i` with the nonce
//   `last ‖ 0 0 0 ‖ i` (8 bytes, big-endian), no associated data.
//
// WebCrypto is asynchronous, so a session seals and opens one message at a time (`queue`): Noise's nonces and the frames'
// counters stay in order whatever the callers do.

export type Bytes = Uint8Array<ArrayBuffer>;

/** The Noise protocol name. */
export const PATTERN = "Noise_KK_25519_AESGCM_SHA256";
/** The prologue's start; the host's and the device's ids follow. */
export const PROLOGUE = "hersir-remote/1";
/** The session's version, the payloads' `v`. */
export const VERSION = 1;
/** A session lasts at most this long (ms). */
export const MAX_AGE = 12 * 60 * 60 * 1000;
/** A message's JSON is at most 1 MiB; a larger answer comes as a blob. */
export const MAX_MESSAGE = 1 << 20;
/** A message over 1 KiB is deflated. */
export const DEFLATE_OVER = 1024;
/** A frame's `d` is at most this many bytes before base64. */
export const FRAME_DATA = 49_152;
/** AES-GCM's tag. */
export const TAG = 16;
const PART = FRAME_DATA - TAG;
/** What a part's plaintext starts with: its `p` and `of`, 4 bytes each, big-endian. */
export const PART_HEAD = 8;
/** A message's text in one part: at most 49,128 bytes. */
export const PART_DATA = PART - PART_HEAD;
const MAX_PARTS = Math.ceil(MAX_MESSAGE / PART_DATA) + 1;
/** A blob's salt: 32 random bytes its sender picks for each file. */
export const BLOB_SALT = 32;
/** A blob's chunk before sealing: 4 MiB. */
export const CHUNK = 4 * 1024 * 1024;
/** The most a file from another device may be: 100 MB. */
export const MAX_FILE = 104_857_600;
/** What a file over `MAX_FILE` is refused with, word for word. */
export const TOO_LARGE = "Files from another device can be up to 100 MB.";
/** A blob id that came again in one session, word for word as noise.rs. */
export const BLOB_AGAIN = "That file has the id of an earlier file in this session, so Hersir didn't use it. Try again.";

/** One `client-m` frame's `data`. */
export type Frame = { s: string; n: number; p: number; of: number; d: string };

/** A session that ended: a changed, replayed or reordered frame, or a handshake that failed. */
export class SessionEnded extends Error {
  constructor(why: string) {
    super(`The remote session ended: ${why}.`);
    this.name = "SessionEnded";
  }
}

const ended = (why: string) => new SessionEnded(why);
const subtle = () => globalThis.crypto.subtle;
const enc = new TextEncoder();
const dec = new TextDecoder("utf-8", { fatal: true });

// ---- bytes ----

export function bytes(n: number): Bytes {
  return new Uint8Array(new ArrayBuffer(n));
}

export function concat(...parts: Uint8Array[]): Bytes {
  const out = bytes(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) { out.set(p, at); at += p.length; }
  return out;
}

export function utf8(s: string): Bytes {
  return concat(enc.encode(s));
}

export function toBase64(b: Uint8Array): string {
  let s = "";
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(s);
}

/** Standard base64 (padding optional, spaces around it ignored); null when it isn't base64. */
export function fromBase64(text: string): Bytes | null {
  try {
    const s = atob(text.trim());
    const out = bytes(s.length);
    for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
    return out;
  } catch {
    return null;
  }
}

export function toHex(b: Uint8Array): string {
  return Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
}

export function fromHex(hex: string): Bytes {
  const out = bytes(hex.length >> 1);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  return out;
}

export function random(n: number): Bytes {
  return globalThis.crypto.getRandomValues(bytes(n));
}

function equal(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  let d = 0;
  for (let i = 0; i < a.length; i++) d |= a[i] ^ b[i];
  return d === 0;
}

function be32(n: number): Bytes {
  const b = bytes(4);
  new DataView(b.buffer).setUint32(0, n);
  return b;
}

/** A new session id: 16 random bytes in hex. */
export function newSessionId(): string {
  return toHex(random(16));
}

/** The prologue for a host and a device. */
export function prologue(hostId: string, deviceId: string): Bytes {
  return utf8(PROLOGUE + hostId.trim().toLowerCase() + deviceId.trim().toLowerCase());
}

// ---- X25519 ----

/** An X25519 key pair: the secret a non-extractable `CryptoKey`, the public key its 32 bytes. */
export type BoxKeys = { secret: CryptoKey; pub: Bytes };

/** A new key pair, made in the browser; its secret can't be read out. */
export async function generateBoxKeys(): Promise<BoxKeys> {
  const pair = await subtle().generateKey({ name: "X25519" }, false, ["deriveBits"]) as CryptoKeyPair;
  return { secret: pair.privateKey, pub: new Uint8Array(await subtle().exportKey("raw", pair.publicKey)) };
}

// PKCS #8 of an X25519 secret: this prefix (RFC 8410), then its 32 bytes.
const PKCS8_X25519 = fromHex("302e020100300506032b656e04220420");

/** A key pair from a secret's 32 bytes and its public key (a test fixture's, or a test vector's ephemeral key), as a
 *  non-extractable `CryptoKey`. */
export async function importBoxSecret(secret: Uint8Array, pub: Uint8Array): Promise<BoxKeys> {
  if (secret.length !== 32 || pub.length !== 32) throw new Error("An X25519 key has 32 bytes.");
  const der = concat(PKCS8_X25519, secret);
  try {
    return { secret: await subtle().importKey("pkcs8", der, { name: "X25519" }, false, ["deriveBits"]), pub: concat(pub) };
  } finally {
    der.fill(0);
  }
}

async function dh(secret: CryptoKey, pub: Uint8Array): Promise<Bytes> {
  const them = await subtle().importKey("raw", concat(pub), { name: "X25519" }, true, []);
  return new Uint8Array(await subtle().deriveBits({ name: "X25519", public: them } as EcdhKeyDeriveParams, secret, 256));
}

// ---- Noise's symmetric state (SHA-256, AES-256-GCM) ----

async function sha256(...parts: Uint8Array[]): Promise<Bytes> {
  return new Uint8Array(await subtle().digest("SHA-256", concat(...parts)));
}

async function hmac(key: Uint8Array, ...data: Uint8Array[]): Promise<Bytes> {
  const k = await subtle().importKey("raw", concat(key), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return new Uint8Array(await subtle().sign("HMAC", k, concat(...data)));
}

/** Noise's HKDF with two outputs. */
async function hkdf2(ck: Uint8Array, ikm: Uint8Array): Promise<[Bytes, Bytes]> {
  const temp = await hmac(ck, ikm);
  const one = await hmac(temp, Uint8Array.of(1));
  const two = await hmac(temp, one, Uint8Array.of(2));
  temp.fill(0);
  return [one, two];
}

function aesKey(raw: Uint8Array): Promise<CryptoKey> {
  return subtle().importKey("raw", concat(raw.subarray(0, 32)), { name: "AES-GCM" }, false, ["encrypt", "decrypt"]);
}

/** AESGCM's nonce for counter `n`: 4 zero bytes, then `n` as 8 bytes, big-endian. */
function noiseNonce(n: number): Bytes {
  const b = bytes(12);
  new DataView(b.buffer).setBigUint64(4, BigInt(n));
  return b;
}

/** One direction's key and nonce counter. */
class CipherState {
  n = 0;
  private key: CryptoKey;
  constructor(key: CryptoKey) { this.key = key; }
  async encrypt(ad: Uint8Array, plain: Uint8Array): Promise<Bytes> {
    const iv = noiseNonce(this.n);
    const out = new Uint8Array(await subtle().encrypt({ name: "AES-GCM", iv, additionalData: concat(ad), tagLength: 128 }, this.key, concat(plain)));
    this.n++;
    return out;
  }
  async decrypt(ad: Uint8Array, cipher: Uint8Array): Promise<Bytes> {
    const iv = noiseNonce(this.n);
    const out = new Uint8Array(await subtle().decrypt({ name: "AES-GCM", iv, additionalData: concat(ad), tagLength: 128 }, this.key, concat(cipher)));
    this.n++;
    return out;
  }
}

class SymmetricState {
  ck: Bytes;
  h: Bytes;
  cipher: CipherState | null = null;
  constructor() {
    // the name is 28 bytes, at most HASHLEN: padded with zeros
    const name = utf8(PATTERN);
    this.h = bytes(32);
    this.h.set(name);
    this.ck = concat(this.h);
  }
  async mixHash(data: Uint8Array) {
    this.h = await sha256(this.h, data);
  }
  async mixKey(ikm: Uint8Array) {
    const [ck, k] = await hkdf2(this.ck, ikm);
    this.ck.fill(0);
    this.ck = ck;
    this.cipher = new CipherState(await aesKey(k));
    k.fill(0);
    ikm.fill(0);
  }
  async encryptAndHash(plain: Uint8Array): Promise<Bytes> {
    if (!this.cipher) throw ended("the handshake has no key yet");
    const out = await this.cipher.encrypt(this.h, plain);
    await this.mixHash(out);
    return out;
  }
  async decryptAndHash(cipher: Uint8Array): Promise<Bytes> {
    if (!this.cipher) throw ended("the handshake has no key yet");
    const out = await this.cipher.decrypt(this.h, cipher);
    await this.mixHash(cipher);
    return out;
  }
  async split(): Promise<[CipherState, CipherState]> {
    const [a, b] = await hkdf2(this.ck, bytes(0));
    const out: [CipherState, CipherState] = [new CipherState(await aesKey(a)), new CipherState(await aesKey(b))];
    a.fill(0);
    b.fill(0);
    this.ck.fill(0);
    return out;
  }
}

/** The state after the pre-messages of KK (`-> s`, `<- s`): the device's static key, then the host's. */
async function kkStart(hostId: string, deviceId: string, devicePub: Uint8Array, hostPub: Uint8Array, fixed: Fixed): Promise<SymmetricState> {
  const sym = new SymmetricState();
  await sym.mixHash(fixed.prologue ?? prologue(hostId, deviceId));
  await sym.mixHash(devicePub);
  await sym.mixHash(hostPub);
  return sym;
}

function frameData(frame: Frame): Bytes {
  const d = typeof frame.d === "string" ? fromBase64(frame.d) : null;
  if (!d) throw ended("a frame's data isn't base64");
  if (d.length > FRAME_DATA) throw ended("a frame is larger than the protocol allows");
  return d;
}

const isFrame = (f: unknown): f is Frame => !!f && typeof f === "object"
  && typeof (f as Frame).s === "string" && Number.isSafeInteger((f as Frame).n) && Number.isSafeInteger((f as Frame).p)
  && Number.isSafeInteger((f as Frame).of) && typeof (f as Frame).d === "string";

/** A payload as JSON, or (Noise's published vectors) bytes as they are. */
function payloadBytes(payload: unknown): Bytes {
  const body = payload instanceof Uint8Array ? concat(payload) : utf8(JSON.stringify(payload));
  if (body.length > PART - 64) throw new Error("The session's first payload is too large");
  return body;
}

function readJson(body: Uint8Array, why: string): unknown {
  try {
    return JSON.parse(dec.decode(body));
  } catch {
    throw ended(why);
  }
}

/** Options for test vectors only: a fixed ephemeral key and session id; a prologue of its own for Noise's published
 *  vectors, whose payloads are bytes (`raw`: read as bytes, not JSON). */
export type Fixed = { ephemeral?: BoxKeys; sessionId?: string; prologue?: Uint8Array; raw?: boolean };

/** The device's side of a handshake, between its first message and the host's answer. */
export class DeviceHandshake {
  private sym: SymmetricState;
  private s: BoxKeys;
  private e: BoxKeys;
  readonly sessionId: string;
  private constructor(sym: SymmetricState, s: BoxKeys, e: BoxKeys, sessionId: string) {
    this.sym = sym; this.s = s; this.e = e; this.sessionId = sessionId;
  }

  /** Starts a session with a host: the first frame (`n` 0) carrying the device's payload. */
  static async start(device: BoxKeys, hostBoxPub: Uint8Array, hostId: string, deviceId: string, payload: unknown, fixed: Fixed = {})
    : Promise<{ handshake: DeviceHandshake; frame: Frame }> {
    if (hostBoxPub.length !== 32) throw ended("the host's key isn't an X25519 key");
    const body = payloadBytes(payload);
    const sym = await kkStart(hostId, deviceId, device.pub, hostBoxPub, fixed);
    const e = fixed.ephemeral ?? await generateBoxKeys();
    // -> e, es, ss
    await sym.mixHash(e.pub);
    await sym.mixKey(await dh(e.secret, hostBoxPub));
    await sym.mixKey(await dh(device.secret, hostBoxPub));
    const sealed = await sym.encryptAndHash(body);
    const sessionId = fixed.sessionId ?? newSessionId();
    const frame: Frame = { s: sessionId, n: 0, p: 0, of: 1, d: toBase64(concat(e.pub, sealed)) };
    return { handshake: new DeviceHandshake(sym, device, e, sessionId), frame };
  }

  /** Reads the host's answer (`n` 0 of the host): the session, and the host's payload. */
  async finish(frame: Frame, fixed: Fixed = {}): Promise<{ session: Session; payload: unknown }> {
    if (!isFrame(frame) || frame.s !== this.sessionId || frame.n !== 0 || frame.p !== 0 || frame.of !== 1) {
      throw ended("the host's answer isn't the next frame");
    }
    const d = frameData(frame);
    if (d.length < 32 + TAG) throw ended("the handshake failed (the host's answer is too short)");
    const re = d.subarray(0, 32);
    const sym = this.sym;
    // <- e, ee, se
    let body: Bytes;
    try {
      await sym.mixHash(re);
      await sym.mixKey(await dh(this.e.secret, re));
      await sym.mixKey(await dh(this.s.secret, re));
      body = await sym.decryptAndHash(d.subarray(32));
    } catch (e) {
      if (e instanceof SessionEnded) throw e;
      throw ended("the handshake failed (the host's answer doesn't open)");
    }
    const payload = fixed.raw ? body : readJson(body, "the host's first payload isn't JSON");
    const hash = concat(sym.h);
    const [send, recv] = await sym.split();
    return { session: new Session(send, recv, this.sessionId, hash), payload };
  }
}

/** The host's side of a handshake (test vectors, and a test's own host), between the device's first message and its
 *  answer. */
export class HostHandshake {
  private sym: SymmetricState;
  private re: Bytes;
  private rs: Bytes;
  readonly sessionId: string;
  private fixed: Fixed;
  private constructor(sym: SymmetricState, re: Bytes, rs: Bytes, sessionId: string, fixed: Fixed) {
    this.sym = sym; this.re = re; this.rs = rs; this.sessionId = sessionId; this.fixed = fixed;
  }

  /** Reads a device's first frame: the handshake, and the device's payload. */
  static async read(host: BoxKeys, deviceBoxPub: Uint8Array, hostId: string, deviceId: string, frame: Frame, fixed: Fixed = {})
    : Promise<{ handshake: HostHandshake; payload: unknown }> {
    if (!isFrame(frame) || frame.n !== 0 || frame.p !== 0 || frame.of !== 1 || !/^[0-9a-fA-F]{32}$/.test(frame.s)) {
      throw ended("a session must start with its first frame");
    }
    const d = frameData(frame);
    if (d.length < 32 + TAG) throw ended("the handshake failed (the first frame is too short)");
    const sym = await kkStart(hostId, deviceId, deviceBoxPub, host.pub, fixed);
    const re = concat(d.subarray(0, 32));
    let body: Bytes;
    try {
      await sym.mixHash(re);
      await sym.mixKey(await dh(host.secret, re));
      await sym.mixKey(await dh(host.secret, deviceBoxPub));
      body = await sym.decryptAndHash(d.subarray(32));
    } catch {
      throw ended("the handshake failed (the device's first frame doesn't open)");
    }
    const payload = fixed.raw ? body : readJson(body, "the device's first payload isn't JSON");
    return { handshake: new HostHandshake(sym, re, concat(deviceBoxPub), frame.s, fixed), payload };
  }

  /** Answers with the host's payload: the session, and the frame to send (`n` 0 of the host). */
  async answer(payload: unknown): Promise<{ session: Session; frame: Frame }> {
    const body = payloadBytes(payload);
    const sym = this.sym;
    const e = this.fixed.ephemeral ?? await generateBoxKeys();
    await sym.mixHash(e.pub);
    await sym.mixKey(await dh(e.secret, this.re));
    await sym.mixKey(await dh(e.secret, this.rs));
    const sealed = await sym.encryptAndHash(body);
    const frame: Frame = { s: this.sessionId, n: 0, p: 0, of: 1, d: toBase64(concat(e.pub, sealed)) };
    const hash = concat(sym.h);
    const [recv, send] = await sym.split();
    return { session: new Session(send, recv, this.sessionId, hash), frame };
  }
}

// ---- messages ----

async function pipeAll(input: Uint8Array, stream: CompressionStream | DecompressionStream, max: number): Promise<Bytes> {
  const writer = stream.writable.getWriter();
  const reader = stream.readable.getReader();
  const wrote = writer.write(concat(input)).then(() => writer.close());
  wrote.catch(() => {});
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    total += value.length;
    if (total > max) {
      await reader.cancel().catch(() => {});
      throw ended("a message is larger than 1 MiB");
    }
    chunks.push(value);
  }
  await wrote;
  return concat(...chunks);
}

/** Raw DEFLATE, as flate2's `DeflateEncoder`. */
export function deflate(b: Uint8Array): Promise<Bytes> {
  return pipeAll(b, new CompressionStream("deflate-raw"), Number.MAX_SAFE_INTEGER);
}

/** A deflated message's text: one whole DEFLATE stream, at most 1 MiB once inflated. A stream cut short, or (where the
 *  browser checks it) one with bytes after its end, ends the session. */
export async function inflate(b: Uint8Array): Promise<Bytes> {
  try {
    return await pipeAll(b, new DecompressionStream("deflate-raw"), MAX_MESSAGE);
  } catch (e) {
    if (e instanceof SessionEnded) throw e;
    throw ended("a message doesn't inflate");
  }
}

/** A message's text: its flag byte and its JSON, deflated when over 1 KiB. */
export async function encode(message: unknown): Promise<Bytes> {
  const json = utf8(JSON.stringify(message));
  if (json.length > MAX_MESSAGE) throw new Error("The message is larger than 1 MiB");
  if (json.length > DEFLATE_OVER) return concat(Uint8Array.of(1), await deflate(json));
  return concat(Uint8Array.of(0), json);
}

/** A message's text (flag byte and JSON, deflated or not) as JSON. */
export async function decode(plain: Uint8Array): Promise<unknown> {
  if (plain.length === 0) throw ended("a message is empty");
  const body = plain.subarray(1);
  let json: Uint8Array;
  if (plain[0] === 0) json = body;
  else if (plain[0] === 1) json = await inflate(body);
  else throw ended("a message has a flag this Hersir doesn't know");
  if (json.length > MAX_MESSAGE) throw ended("a message is larger than 1 MiB");
  return readJson(json, "a message isn't JSON");
}

/** A session after its handshake: seals messages into frames, and opens the other side's frames in order. */
export class Session {
  readonly started = Date.now();
  /** The next `n` this side sends, and expects. */
  private sent = 1;
  private expect = 1;
  private parts: Uint8Array[] = [];
  private of = 0;
  private seen = 0;
  private blobIds = new Set<string>();
  private queue: Promise<unknown> = Promise.resolve();
  /** Set once a frame failed: everything after it is refused. */
  private over: SessionEnded | null = null;

  private send: CipherState;
  private recv: CipherState;
  readonly id: string;
  private hash: Bytes;

  constructor(send: CipherState, recv: CipherState, id: string, hash: Bytes) {
    this.send = send; this.recv = recv; this.id = id; this.hash = hash;
  }

  /** Noise's handshake hash: what the blob keys come from. */
  handshakeHash(): Bytes {
    return concat(this.hash);
  }

  /** Whether it is older than 12 hours (`now` for tests). */
  expired(now = Date.now()): boolean {
    return now - this.started >= MAX_AGE;
  }

  private serial<T>(f: () => Promise<T>): Promise<T> {
    const run = this.queue.then(f, f);
    this.queue = run.catch(() => {});
    return run;
  }

  /** Seals a message into its frames, to send in this order. */
  seal(message: unknown): Promise<Frame[]> {
    return this.serial(async () => {
      if (this.over) throw this.over;
      if (this.expired()) throw ended("it is 12 hours old");
      const plain = await encode(message);
      const of = Math.max(1, Math.ceil(plain.length / PART_DATA));
      const frames: Frame[] = [];
      for (let p = 0; p < of; p++) {
        const part = concat(be32(p), be32(of), plain.subarray(p * PART_DATA, (p + 1) * PART_DATA));
        const sealed = await this.send.encrypt(bytes(0), part);
        part.fill(0);
        frames.push({ s: this.id, n: this.sent, p, of, d: toBase64(sealed) });
        this.sent++;
      }
      plain.fill(0);
      return frames;
    });
  }

  /** Opens the other side's next frame: the message once its last part came, else undefined. Any frame that isn't the
   *  next one, or doesn't open, throws `SessionEnded`: the session is over. */
  receive(frame: Frame): Promise<unknown | undefined> {
    return this.serial(async () => {
      if (this.over) throw this.over;
      try {
        return await this.open(frame);
      } catch (e) {
        this.over = e instanceof SessionEnded ? e : ended("a frame couldn't be read");
        throw this.over;
      }
    });
  }

  private async open(frame: Frame): Promise<unknown | undefined> {
    if (this.expired()) throw ended("it is 12 hours old");
    if (!isFrame(frame)) throw ended("a frame isn't one");
    if (frame.s !== this.id) throw ended("a frame of another session came in");
    if (frame.n !== this.expect) throw ended(frame.n < this.expect ? "a frame came again (a replay)" : "a frame came out of order");
    const nextPart = this.of === 0 ? 0 : this.seen;
    if (frame.of <= 0 || frame.of > MAX_PARTS || frame.p !== nextPart || (this.of !== 0 && frame.of !== this.of)) {
      throw ended("a frame's parts came out of order");
    }
    const d = frameData(frame);
    if (d.length <= TAG + PART_HEAD) throw ended("a frame is empty");
    let out: Bytes;
    try {
      out = await this.recv.decrypt(bytes(0), d);
    } catch {
      throw ended("a frame was changed on the way");
    }
    if (out.length < PART_HEAD || !equal(out.subarray(0, 4), be32(frame.p)) || !equal(out.subarray(4, PART_HEAD), be32(frame.of))) {
      throw ended("a frame's part was changed on the way");
    }
    this.expect++;
    this.parts.push(out.subarray(PART_HEAD));
    this.of = frame.of;
    this.seen++;
    if (this.seen < this.of) return undefined;
    const plain = concat(...this.parts);
    for (const p of this.parts) p.fill(0);
    this.parts = [];
    this.of = 0;
    this.seen = 0;
    try {
      return await decode(plain);
    } finally {
      plain.fill(0);
    }
  }

  /** The bytes of a blob's key: HKDF-SHA256 of the handshake hash, with `"hersir-blob" ‖ blob id ‖ salt` (the blob id in
   *  lowercase). For test vectors; `takeBlobKey` gives the key itself. */
  async blobKeyBytes(blobId: string, salt: Uint8Array): Promise<Bytes> {
    if (salt.length !== BLOB_SALT) throw new Error("A blob's salt has 32 bytes.");
    const ikm = await subtle().importKey("raw", concat(this.hash), "HKDF", false, ["deriveBits"]);
    const info = concat(utf8("hersir-blob" + blobId.trim().toLowerCase()), salt);
    return new Uint8Array(await subtle().deriveBits({ name: "HKDF", hash: "SHA-256", salt: bytes(0), info }, ikm, 256));
  }

  /** A blob's key for a blob this side seals or opens now, as a non-extractable AES-GCM key: each blob id once in a
   *  session; one it had before is refused with `BLOB_AGAIN`. */
  async takeBlobKey(blobId: string, salt: Uint8Array): Promise<CryptoKey> {
    const id = blobId.trim().toLowerCase();
    if (this.blobIds.has(id)) throw new Error(BLOB_AGAIN);
    this.blobIds.add(id);
    const raw = await this.blobKeyBytes(blobId, salt);
    try {
      return await aesKey(raw);
    } finally {
      raw.fill(0);
    }
  }
}

// ---- blobs ----

/** How many chunks a file of `len` bytes is sealed in: at least one. */
export function blobChunks(len: number): number {
  return Math.max(1, Math.ceil(len / CHUNK));
}

/** The sealed size of a file of `len` bytes. */
export function sealedLen(len: number): number {
  return len + blobChunks(len) * TAG;
}

/** The file's size for a sealed size, when it is one `sealedLen` can make. */
export function openedLen(sealed: number): number | null {
  const n = Math.max(1, Math.ceil(sealed / (CHUNK + TAG)));
  const len = sealed - n * TAG;
  return len >= 0 && sealedLen(len) === sealed ? len : null;
}

function blobNonce(index: number, last: boolean): Bytes {
  const n = bytes(12);
  n[0] = last ? 1 : 0;
  new DataView(n.buffer).setBigUint64(4, BigInt(index));
  return n;
}

/** A key from a blob key's 32 bytes (test vectors). */
export function blobKeyFrom(raw: Uint8Array): Promise<CryptoKey> {
  return aesKey(raw);
}

/** Seals a file (a `Blob` or its bytes) with a blob key: its sealed bytes, and the file's SHA-256 in lowercase hex. */
export async function sealBlob(key: CryptoKey, file: Blob | Uint8Array): Promise<{ sealed: Blob; sha256: string; bytes: number }> {
  const whole = file instanceof Uint8Array ? concat(file) : new Uint8Array(await file.arrayBuffer());
  const n = blobChunks(whole.length);
  const out: BlobPart[] = [];
  for (let i = 0; i < n; i++) {
    const plain = whole.subarray(i * CHUNK, (i + 1) * CHUNK);
    out.push(await subtle().encrypt({ name: "AES-GCM", iv: blobNonce(i, i + 1 === n), tagLength: 128 }, key, plain));
  }
  const sha256 = toHex(await sha256Of(whole));
  return { sealed: new Blob(out), sha256, bytes: whole.length };
}

async function sha256Of(b: Bytes): Promise<Bytes> {
  return new Uint8Array(await subtle().digest("SHA-256", b));
}

/** Opens a sealed blob: the file's bytes, checked against the size and SHA-256 its sender gave when they are given. A
 *  chunk that was changed, moved or left out, or a file cut short or too long, throws. */
export async function openBlob(key: CryptoKey, sealed: Blob | Uint8Array, expect?: { bytes: number; sha256: string }): Promise<Bytes> {
  const all = sealed instanceof Uint8Array ? concat(sealed) : new Uint8Array(await sealed.arrayBuffer());
  const len = openedLen(all.length);
  const damaged = (why: string) => new Error(`The file from the other computer doesn't open: ${why}.`);
  if (len === null) throw damaged("its size isn't one a sealed file has");
  const n = blobChunks(len);
  const out = bytes(len);
  let at = 0;
  for (let i = 0; i < n; i++) {
    const take = Math.min(CHUNK, len - i * CHUNK);
    const part = all.subarray(at, at + take + TAG);
    if (part.length < take + TAG) throw damaged("it ended too soon");
    let plain: ArrayBuffer;
    try {
      plain = await subtle().decrypt({ name: "AES-GCM", iv: blobNonce(i, i + 1 === n), tagLength: 128 }, key, part);
    } catch {
      throw damaged("it was changed on the way, or sealed with another key");
    }
    out.set(new Uint8Array(plain), i * CHUNK);
    at += take + TAG;
  }
  if (at !== all.length) throw damaged("it is longer than its size");
  if (expect && (expect.bytes !== len || toHex(await sha256Of(out)) !== expect.sha256.trim().toLowerCase())) {
    throw damaged("it isn't the file the other computer sent");
  }
  return out;
}
