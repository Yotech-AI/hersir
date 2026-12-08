// Signing the PWA in to Hersir Cloud (PROTOCOL.md, *The PWA (Hersir web)*; research 3.4; GA-397): OAuth 2.0's
// authorization code with PKCE (S256) for the public client *Hersir web*, in the PWA's own tab.
//
// 1. `startSignIn`: a verifier and a state, kept in this tab's sessionStorage, and the tab goes to Hersir Cloud's
//    `/oauth/authorize`. Hersir Cloud asks for the email address, the password and the authenticator's code on its own
//    pages (its CORS keeps them off this origin), then asks *Sign in Hersir web?*.
// 2. Hersir Cloud sends the tab back to `<this origin>/callback?code=…&state=…` (https://app.hersir.dev/callback).
//    `finishSignIn` checks the state, trades the code and the verifier for the browser's token (`POST /oauth/token`,
//    allowed by CORS), and registers this device with it (`POST /api/v1/devices`, `kind: "web"`): its own id, name and
//    two key pairs, X25519 and Ed25519, made here as non-extractable `CryptoKey`s. Its answer, the device's own token,
//    is what the PWA uses from then on; the browser's token is spent.
//
// The client id is a build-time setting, VITE_HERSIR_WEB_CLIENT_ID (Hersir Cloud's RUNBOOK, step 8).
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

/** A sign-in on its way, as this tab keeps it. `after`: where to go once signed in (a pairing link's path, never its
 *  secret). */
type Pending = { verifier: string; state: string; server: string; redirect: string; at: number; after?: string };

/** A sentence for a sign-in that went wrong, to show on S1. */
export class SignInError extends Error {}

const subtle = () => globalThis.crypto.subtle;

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

/** Starts signing in: the tab goes to Hersir Cloud's sign-in. `after`: a path to open once signed in. */
export async function startSignIn(server: string, after?: string): Promise<void> {
  if (!CLIENT_ID) throw new SignInError("This build of Hersir has no Hersir Cloud client id (VITE_HERSIR_WEB_CLIENT_ID).");
  const verifier = base64url(random(32));
  const state = base64url(random(16));
  const pending: Pending = { verifier, state, server, redirect: redirectUri(), at: Date.now(), ...(after ? { after } : {}) };
  sessionStorage.setItem(KEY, JSON.stringify(pending));
  const q = new URLSearchParams({
    response_type: "code",
    client_id: CLIENT_ID,
    redirect_uri: pending.redirect,
    scope: SCOPE,
    state,
    code_challenge: await challenge(verifier),
    code_challenge_method: "S256",
  });
  location.assign(`${server}/oauth/authorize?${q}`);
}

function takePending(): Pending | null {
  const raw = sessionStorage.getItem(KEY);
  sessionStorage.removeItem(KEY);
  if (!raw) return null;
  try {
    const p = JSON.parse(raw) as Pending;
    return typeof p.verifier === "string" && typeof p.state === "string" && typeof p.server === "string" ? p : null;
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

/** A device just registered: what device.ts keeps. */
export type Registered = {
  deviceId: string; name: string; token: string; expiresAt: number; server: string;
  account: { id: string; email: string }; box: BoxKeys; sign: SignKeys; after?: string;
};

/** Registers this device with the browser's token: `POST /api/v1/devices` with `kind: "web"` and its new keys. */
export async function register(server: string, browserToken: string, appVersion: string, name = deviceName()): Promise<Registered> {
  const [box, sign] = await Promise.all([generateBoxKeys(), generateSignKeys()]);
  const deviceId = uuid7();
  const r = await fetch(`${server}/api/v1/devices`, {
    method: "POST",
    headers: { Authorization: `Bearer ${browserToken}`, "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify({ device_id: deviceId, name, platform: "web", app_version: appVersion, kind: "web", box_pub: toBase64(box.pub), sign_pub: toBase64(sign.pub) }),
    credentials: "omit",
    cache: "no-store",
  }).catch(() => null);
  if (!r) throw new SignInError("Hersir Cloud can't be reached. Check this phone's connection and sign in again.");
  const doc = await r.json().catch(() => null) as { device_token?: unknown; expires_at?: unknown; account?: { id?: unknown; email?: unknown }; message?: unknown } | null;
  if (!r.ok || typeof doc?.device_token !== "string") {
    throw new SignInError(typeof doc?.message === "string" && doc.message ? doc.message : "Hersir Cloud didn't add this phone. Sign in again.");
  }
  return {
    deviceId, name, token: doc.device_token, expiresAt: typeof doc.expires_at === "number" ? doc.expires_at : 0, server,
    account: { id: String(doc.account?.id ?? ""), email: String(doc.account?.email ?? "") }, box, sign,
  };
}

/** Finishes signing in at /callback: the state checked, the code traded, this device registered. Throws a SignInError
 *  with the sentence for S1. */
export async function finishSignIn(params: URLSearchParams, appVersion: string): Promise<Registered> {
  const p = takePending();
  const error = params.get("error");
  if (!p || Date.now() - p.at > SIGN_IN_MS || params.get("state") !== p.state) {
    throw new SignInError("That sign-in was started elsewhere or too long ago. Sign in again.");
  }
  if (error) throw new SignInError(error === "access_denied" ? "You didn't let Hersir on this phone sign in." : "Hersir Cloud didn't sign you in. Sign in again.");
  const code = params.get("code");
  if (!code) throw new SignInError("Hersir Cloud didn't sign you in. Sign in again.");
  const browserToken = await token(p, code);
  const reg = await register(p.server, browserToken, appVersion);
  return { ...reg, ...(p.after ? { after: p.after } : {}) };
}
