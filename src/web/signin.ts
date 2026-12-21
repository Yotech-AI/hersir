// Signing the PWA in to Hersir Cloud (PROTOCOL.md, *The PWA (Hersir web)*; research 3.4; GA-397): OAuth 2.0's
// authorization code with PKCE (S256) for the public client *Hersir web*, in the PWA's own tab.
//
// 1. `startSignIn`: a verifier and a state, kept in this browser's localStorage under a key with the state in it
//    (HT-172), and the tab goes to Hersir Cloud's `/oauth/authorize`. Hersir Cloud asks for the email address, the
//    password and the authenticator's code on its own pages (its CORS keeps them off this origin); HT-172's contract: a
//    first-party client such as Hersir web gets no *Sign in Hersir web?* page, and a session already there answers at once.
// 2. Hersir Cloud sends the tab back to `<this origin>/callback?code=…&state=…` (https://app.hersir.dev/callback).
//    `finishSignIn` finds the sign-in by the state, trades the code and the verifier for the browser's token
//    (`POST /oauth/token`, allowed by CORS), and registers this device with it (`POST /api/v1/devices`, `kind: "web"`):
//    its own id, name and two key pairs, X25519 and Ed25519, made here as non-extractable `CryptoKey`s. Its answer, the
//    device's own token, is what the PWA uses from then on; the browser's token is spent.
//
// The client id is a build-time setting, VITE_HERSIR_WEB_CLIENT_ID (Hersir Cloud's RUNBOOK, step 8).
//
// HT-147: A1 has two ways in. Continue with email is the sign-in above; Continue with Google is the same sign-in with one
// more query parameter, `via=google`, so Hersir Cloud's sign-in page goes straight on to Google (the contract with HC's
// Google card: `GET /oauth/authorize?…&via=google` sends the browser on to Google, and after Google and the
// authenticator's code it comes back to `/callback` as with email; Google's errors show on Hersir Cloud's pages). A Hersir
// Cloud that doesn't know `via` ignores it and shows its own sign-in page.
// HT-172 (the contract with HC, word for word on both cards): Continue with email sends `via=email` too, for Hersir Cloud's
// email step only. A refusal comes back to `/callback?error=…&error_description=…&state=…`: `finishSignIn` throws a
// SignInError with one sentence of the PWA's own (never Hersir Cloud's description) and the way it started, so the screen
// offers that one way again. The sign-in on its way is in localStorage, not sessionStorage: Brave and Safari can come back
// from cloud.hersir.dev in another tab or context, whose sessionStorage is empty. Each has a key of its own, KEY with its
// state after a colon, so two tabs don't overwrite each other's; it goes once used, or after SIGN_IN_MS. The state
// starts with `g.` or `e.`, the way it started, so a refusal whose sign-in is gone still knows which way to offer.
// Coming back (A5): a device whose token ran out signs in again as itself, with its own id and keys (`Kept`), so the
// computers that pinned them at pairing take it back without pairing again.
// HT-173: `authorizeUrl` builds the one authorize request the PWA sends (A1's two ways, A5, A6, a pairing link or an
// invite signed in first, and each Try again all start here), always with `code_challenge` and
// `code_challenge_method=S256`; there is no `plain`. A browser without `crypto.subtle` (not a secure context, or an old
// WebKit) can't make the challenge, nor the device's X25519 and Ed25519 keys, so the tab doesn't leave: UNSAFE_BROWSER.
// A sign-in that comes back to no sign-in on its way here, or after SIGN_IN_MS, is STALE with the way it started, so the
// screen is HT-172's sentence and its one button, not A1 with nothing said.
import { generateBoxKeys, random, toBase64, utf8, type BoxKeys, type Bytes } from "./noise";

/** Hersir web's client id, built in (a public client's id isn't a secret). */
export const CLIENT_ID: string = (import.meta.env?.VITE_HERSIR_WEB_CLIENT_ID as string | undefined)?.trim() ?? "";
/** The only scope the browser's token gets. */
export const SCOPE = "device:register";
const KEY = "hersir-sign-in";
/** How long a sign-in may take on Hersir Cloud's pages before its state is stale: Passport's code lasts 10 minutes. */
const SIGN_IN_MS = 30 * 60 * 1000;

/** An Ed25519 key pair: the secret a non-extractable `CryptoKey`, the public key its 32 bytes. */
export type SignKeys = { secret: CryptoKey; pub: Bytes };

/** How the sign-in starts on Hersir Cloud: its email step (`via=email`), or straight on to Google (`via=google`). */
export type SignInVia = "email" | "google";

/** A sign-in on its way, as this browser keeps it. `after`: where to go once signed in (a pairing link's path, never its
 *  secret). `via`: the way it started. */
type Pending = { verifier: string; state: string; server: string; redirect: string; at: number; after?: string; via?: SignInVia };

/** A sentence for a sign-in that went wrong, to show on A1 or A5. `code`: Hersir Cloud's code for it, when it gave one.
 *  `via`: Hersir Cloud refused the sign-in (`/callback?error=…`), which started this way: the screen offers it again, alone. */
export class SignInError extends Error {
  constructor(message: string, readonly code: string | null = null, readonly via: SignInVia | null = null) {
    super(message);
  }
}

/** The sentences for a refusal at `/callback?error=…`, one each, by its OAuth error. */
export const DENIED = "You didn't let Hersir on this phone sign in.";
export const NOT_NOW = "Hersir Cloud couldn't sign you in just now.";
export const NOT_SIGNED_IN = "Hersir Cloud didn't sign you in.";
export const STALE = "That sign-in was started elsewhere or too long ago. Sign in again.";
/** HT-173: this browser has no `crypto.subtle`, so it can't make the S256 challenge or the device's keys. */
export const UNSAFE_BROWSER = "This browser can't sign in to Hersir safely. Open app.hersir.dev in Safari.";

/** A refusal's sentence: Hersir Cloud's `error_description` isn't shown, as anyone can make a link with one. */
export function refusalText(error: string): string {
  if (error === "access_denied") return DENIED;
  if (error === "temporarily_unavailable" || error === "server_error") return NOT_NOW;
  return NOT_SIGNED_IN;
}

/** The way a state was made for: its `g.` or `e.`. */
export function viaOfState(state: string | null): SignInVia | null {
  return state?.startsWith("g.") ? "google" : state?.startsWith("e.") ? "email" : null;
}

const pendingKey = (state: string) => `${KEY}:${state}`;

/** This browser's localStorage, or null where the browser refuses it. */
function store(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

function readPending(raw: string | null): Pending | null {
  if (!raw) return null;
  try {
    const p = JSON.parse(raw) as Pending;
    return p && typeof p.verifier === "string" && typeof p.state === "string" && typeof p.server === "string" && typeof p.at === "number" ? p : null;
  } catch {
    return null;
  }
}

/** Removes the sign-ins on their way that are older than SIGN_IN_MS, or can't be read. HT-173: answers the way the latest
 *  stale one started, when it removed one that could be read (a sign-in that never came back to this browser), else null. */
export function dropStaleSignIns(now = Date.now()): SignInVia | null {
  const s = store();
  if (!s) return null;
  let latest: Pending | null = null;
  try {
    const keys: string[] = [];
    for (let i = 0; i < s.length; i++) {
      const k = s.key(i);
      if (k?.startsWith(`${KEY}:`)) keys.push(k);
    }
    for (const k of keys) {
      const p = readPending(s.getItem(k));
      if (!p || now - p.at > SIGN_IN_MS) s.removeItem(k);
      if (p && now - p.at > SIGN_IN_MS && (!latest || p.at > latest.at)) latest = p;
    }
  } catch { /* the browser's storage: nothing to tidy */ }
  return latest ? latest.via ?? viaOfState(latest.state) ?? "email" : null;
}

const subtle = () => globalThis.crypto.subtle;

/** HT-173: whether this browser has what signing in needs: `crypto.subtle` (only in a secure context, and missing in an
 *  old WebKit) and `crypto.getRandomValues`. Without it there is no S256 challenge and no device keys, and no `plain`. */
export function canSignInSafely(): boolean {
  try {
    const c = globalThis.crypto;
    return typeof c?.getRandomValues === "function" && typeof c?.subtle?.digest === "function"
      && typeof c.subtle.generateKey === "function";
  } catch {
    return false;
  }
}

/** base64url without padding. */
export function base64url(b: Uint8Array): string {
  return toBase64(b).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** The PKCE challenge for a verifier: base64url(SHA-256(verifier)). */
export async function challenge(verifier: string): Promise<string> {
  return base64url(new Uint8Array(await subtle().digest("SHA-256", utf8(verifier))));
}

/** Where Hersir Cloud sends the tab back: this origin's /callback (https://app.hersir.dev/callback). */
export const redirectUri = (): string => `${location.origin}/callback`;

/** A PKCE S256 challenge: 43 characters of base64url (32 bytes of SHA-256). */
const S256_CHALLENGE = /^[A-Za-z0-9_-]{43}$/;

/** HT-173: Hersir Cloud's authorize request, the only one the PWA sends: always with `code_challenge` (S256 of the
 *  verifier, made by the caller) and `code_challenge_method=S256`. A challenge that isn't one throws: there is no `plain`. */
export function authorizeUrl(server: string, o: { clientId: string; redirectUri: string; state: string; challenge: string; via: SignInVia }): string {
  if (!S256_CHALLENGE.test(o.challenge)) throw new SignInError(UNSAFE_BROWSER);
  const q = new URLSearchParams({
    response_type: "code",
    client_id: o.clientId,
    redirect_uri: o.redirectUri,
    scope: SCOPE,
    state: o.state,
    code_challenge: o.challenge,
    code_challenge_method: "S256",
  });
  q.set("via", o.via);
  return `${server.replace(/\/+$/, "")}/oauth/authorize?${q}`;
}

/** Starts signing in: the tab goes to Hersir Cloud's sign-in. `after`: a path to open once signed in. `via`: `via=google`
 *  goes straight on to Google, `via=email` to Hersir Cloud's email step; everything else is the same. HT-173: the challenge
 *  is made before anything is kept; a browser that can't make it (no `crypto.subtle`) stays here with UNSAFE_BROWSER. */
export async function startSignIn(server: string, after?: string, via: SignInVia = "email"): Promise<void> {
  if (!CLIENT_ID) throw new SignInError("This build of Hersir has no Hersir Cloud client id (VITE_HERSIR_WEB_CLIENT_ID).");
  if (!canSignInSafely()) throw new SignInError(UNSAFE_BROWSER);
  let verifier: string, state: string, url: string;
  try {
    verifier = base64url(random(32));
    state = `${via === "google" ? "g" : "e"}.${base64url(random(16))}`;
    url = authorizeUrl(server, { clientId: CLIENT_ID, redirectUri: redirectUri(), state, challenge: await challenge(verifier), via });
  } catch {
    throw new SignInError(UNSAFE_BROWSER);
  }
  const pending: Pending = { verifier, state, server, redirect: redirectUri(), at: Date.now(), via, ...(after ? { after } : {}) };
  dropStaleSignIns();
  try {
    const s = store();
    if (!s) throw new Error("no localStorage");
    s.setItem(pendingKey(state), JSON.stringify(pending));
  } catch {
    throw new SignInError("This browser doesn't let Hersir keep the sign-in. Allow site data for this site, then sign in again.");
  }
  location.assign(url);
}

/** The sign-in on its way that `state` names, taken out of the storage: it is used once. */
function takePending(state: string | null): Pending | null {
  const s = store();
  if (!s || !state) return null;
  try {
    const p = readPending(s.getItem(pendingKey(state)));
    s.removeItem(pendingKey(state));
    return p && p.state === state ? p : null;
  } catch {
    return null;
  }
}

/** The browser's token for the callback's code: `POST /oauth/token` with the verifier. */
async function token(p: Pending, code: string): Promise<string> {
  const r = await fetch(`${p.server}/oauth/token`, {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded", Accept: "application/json" },
    body: new URLSearchParams({ grant_type: "authorization_code", client_id: CLIENT_ID, redirect_uri: p.redirect, code_verifier: p.verifier, code }),
    credentials: "omit",
    cache: "no-store",
  }).catch(() => null);
  if (!r) throw new SignInError("Hersir Cloud can't be reached. Check this phone's connection and sign in again.");
  const doc = await r.json().catch(() => null) as { access_token?: unknown } | null;
  if (!r.ok || typeof doc?.access_token !== "string") throw new SignInError("Hersir Cloud didn't finish signing in. Sign in again.");
  return doc.access_token;
}

/** A UUIDv7: the time in ms, then random bits (as Hersir Cloud's ids). */
export function uuid7(): string {
  const b = random(16);
  const ms = Date.now();
  for (let i = 0; i < 6; i++) b[i] = Math.floor(ms / 2 ** (8 * (5 - i))) & 0xff;
  b[6] = (b[6] & 0x0f) | 0x70;
  b[8] = (b[8] & 0x3f) | 0x80;
  const h = Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

/** This phone's name as Hersir shows it: "iPhone (Safari)", "Android (Chrome)", "Mac (Firefox)". */
export function deviceName(ua: string = navigator.userAgent, touch: number = navigator.maxTouchPoints ?? 0): string {
  const what = /iPhone/.test(ua) ? "iPhone"
    : /iPad/.test(ua) || (/Macintosh/.test(ua) && touch > 1) ? "iPad"
    : /Android/.test(ua) ? "Android"
    : /CrOS/.test(ua) ? "Chromebook"
    : /Macintosh|Mac OS X/.test(ua) ? "Mac"
    : /Windows/.test(ua) ? "Windows"
    : /Linux/.test(ua) ? "Linux"
    : "Browser";
  const browser = /EdgA?\//.test(ua) ? "Edge"
    : /FxiOS|Firefox\//.test(ua) ? "Firefox"
    : /CriOS|Chrome\/|Chromium\//.test(ua) ? "Chrome"
    : /Safari\//.test(ua) ? "Safari"
    : "";
  return browser ? `${what} (${browser})` : what;
}

/** A new Ed25519 key pair, made here; its secret can't be read out. */
export async function generateSignKeys(): Promise<SignKeys> {
  const pair = await subtle().generateKey({ name: "Ed25519" }, false, ["sign", "verify"]) as CryptoKeyPair;
  return { secret: pair.privateKey, pub: new Uint8Array(await subtle().exportKey("raw", pair.publicKey)) };
}

/** A device just registered: what device.ts keeps. `again`: it is the device that signed in before (`Kept`), with its own
 *  id and keys, so its computers are still paired with it. */
export type Registered = {
  deviceId: string; name: string; token: string; expiresAt: number; server: string;
  account: { id: string; email: string }; box: BoxKeys; sign: SignKeys; after?: string; again?: boolean;
};

/** The device signing in again (A5): its id, its name and its keys, as its computers pinned them at pairing. A test
 *  fixture's device has no Ed25519 pair: it gets a new one. */
export type Kept = { deviceId: string; name?: string; box: BoxKeys; sign?: SignKeys };

/** Registers this device with the browser's token: `POST /api/v1/devices` with `kind: "web"` and its keys: new ones, or
 *  `kept`'s, so the same device signs in again. */
export async function register(server: string, browserToken: string, appVersion: string, name = deviceName(), kept?: Kept): Promise<Registered> {
  const [box, sign] = kept
    ? [kept.box, kept.sign ?? await generateSignKeys()]
    : await Promise.all([generateBoxKeys(), generateSignKeys()]);
  const deviceId = kept?.deviceId ?? uuid7();
  const r = await fetch(`${server}/api/v1/devices`, {
    method: "POST",
    headers: { Authorization: `Bearer ${browserToken}`, "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify({ device_id: deviceId, name, platform: "web", app_version: appVersion, kind: "web", box_pub: toBase64(box.pub), sign_pub: toBase64(sign.pub) }),
    credentials: "omit",
    cache: "no-store",
  }).catch(() => null);
  if (!r) throw new SignInError("Hersir Cloud can't be reached. Check this phone's connection and sign in again.");
  const doc = await r.json().catch(() => null) as {
    device_token?: unknown; expires_at?: unknown; account?: { id?: unknown; email?: unknown }; message?: unknown; error?: unknown;
  } | null;
  if (!r.ok || typeof doc?.device_token !== "string") {
    throw new SignInError(typeof doc?.message === "string" && doc.message ? doc.message : "Hersir Cloud didn't add this phone. Sign in again.",
      typeof doc?.error === "string" ? doc.error : null);
  }
  return {
    deviceId, name, token: doc.device_token, expiresAt: typeof doc.expires_at === "number" ? doc.expires_at : 0, server,
    account: { id: String(doc.account?.id ?? ""), email: String(doc.account?.email ?? "") }, box, sign, ...(kept ? { again: true } : {}),
  };
}

/** Finishes signing in at /callback: the sign-in found by its state, the code traded, this device registered. Throws a
 *  SignInError with the sentence for A1 or A5; for Hersir Cloud's refusal (`?error=…`), with the way it started.
 *  `kept`: the device on this phone whose sign-in ran out (A5), which signs in again as itself; when Hersir Cloud has it
 *  on another account (409 `exists`: the person signed in as someone else), this phone registers as a new device
 *  instead, and its computers, which that account doesn't reach, go. */
export async function finishSignIn(params: URLSearchParams, appVersion: string, kept?: Kept): Promise<Registered> {
  const state = params.get("state");
  const p = takePending(state);
  dropStaleSignIns();
  const error = params.get("error");
  const via = p?.via ?? viaOfState(state) ?? "email";
  if (error) throw new SignInError(refusalText(error), error, via);
  // HT-173: no sign-in on its way for this state, or one too old: HT-172's sentence and the way it started, not A1
  if (!p || Date.now() - p.at > SIGN_IN_MS) throw new SignInError(STALE, null, via);
  const code = params.get("code");
  if (!code) throw new SignInError("Hersir Cloud didn't sign you in. Sign in again.");
  const browserToken = await token(p, code);
  const reg = kept
    ? await register(p.server, browserToken, appVersion, kept.name || deviceName(), kept).catch((e: unknown) => {
      if (e instanceof SignInError && e.code === "exists") return register(p.server, browserToken, appVersion);
      throw e;
    })
    : await register(p.server, browserToken, appVersion);
  return { ...reg, ...(p.after ? { after: p.after } : {}) };
}
