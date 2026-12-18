// Signing the PWA in to Hersir Cloud (GA-397): PKCE (S256) for the public client Hersir web, its client id a build-time
// setting (VITE_HERSIR_WEB_CLIENT_ID), and the device's registration as `kind: "web"` with an X25519 and an Ed25519 key pair
// made here as non-extractable CryptoKeys. The tab's sessionStorage, its address and fetch are stand-ins.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { b64url, fromB64, sha256, utf8 } from "./webcrypto.test-util";

type Call = { url: string; init: RequestInit };

const g = globalThis as unknown as { sessionStorage?: unknown; location?: unknown; fetch: typeof fetch };
const realFetch = g.fetch;
let store: Map<string, string>;
let assigned: string[];
let calls: Call[];

/** A tab at https://app.hersir.dev with its sessionStorage, and fetch answering `answer`. */
function tab(answer: (url: string, init: RequestInit) => { status: number; body: unknown }) {
  store = new Map();
  assigned = [];
  calls = [];
  g.sessionStorage = {
    getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); }, removeItem: (k: string) => { store.delete(k); },
  };
  g.location = { origin: "https://app.hersir.dev", assign: (u: string) => { assigned.push(u); } };
  g.fetch = (async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    const a = answer(url, init);
    return new Response(JSON.stringify(a.body), { status: a.status, headers: { "Content-Type": "application/json" } });
  }) as typeof fetch;
}

async function load(clientId = "hersir-web-test") {
  vi.resetModules();
  vi.stubEnv("VITE_HERSIR_WEB_CLIENT_ID", clientId);
  return import("./signin");
}

beforeEach(() => tab(() => ({ status: 500, body: null })));
afterEach(() => {
  g.fetch = realFetch;
  delete g.sessionStorage;
  delete g.location;
  vi.unstubAllEnvs();
});


describe("PKCE (S256)", () => {
  it("the challenge is base64url(SHA-256(verifier)): RFC 7636's own example", async () => {
    const { challenge } = await load();
    expect(await challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")).toBe("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
  });

  it("Sign in sends the tab to Hersir Cloud's /oauth/authorize as Hersir web, back to /callback, with a challenge for a verifier only this tab keeps", async () => {
    const { startSignIn } = await load();
    await startSignIn("https://cloud.example");
    expect(assigned).toHaveLength(1);
    const u = new URL(assigned[0]);
    expect(`${u.origin}${u.pathname}`).toBe("https://cloud.example/oauth/authorize");
    const q = Object.fromEntries(u.searchParams);
    expect(q).toMatchObject({
      response_type: "code", client_id: "hersir-web-test", redirect_uri: "https://app.hersir.dev/callback", scope: "device:register", code_challenge_method: "S256",
    });
    const pending = JSON.parse(store.get("hersir-sign-in")!) as { verifier: string; state: string };
    expect(pending.verifier).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(q.code_challenge).toBe(b64url(await sha256(utf8(pending.verifier))));
    expect(q.state).toBe(pending.state);
    expect(assigned[0]).not.toContain(pending.verifier);
    expect(calls).toEqual([]);
  });

  it("HT-147: Continue with Google is the same sign-in with one more query parameter, via=google; Continue with email has no via", async () => {
    const { startSignIn } = await load();
    await startSignIn("https://cloud.example", undefined, "email");
    await startSignIn("https://cloud.example", undefined, "google");
    await startSignIn("https://cloud.example");
    expect(assigned).toHaveLength(3);
    const [email, google, plain] = assigned.map((a) => new URL(a));
    for (const u of [email, google, plain]) expect(`${u.origin}${u.pathname}`).toBe("https://cloud.example/oauth/authorize");
    expect(email.searchParams.has("via")).toBe(false);
    expect(plain.searchParams.has("via")).toBe(false);
    expect(google.searchParams.getAll("via")).toEqual(["google"]);
    // everything else as with email: the same keys and fixed values; state and challenge are this sign-in's own
    const rest = (u: URL) => Object.fromEntries([...u.searchParams].filter(([k]) => k !== "via"));
    expect(Object.keys(rest(google)).sort()).toEqual(Object.keys(rest(email)).sort());
    for (const k of ["response_type", "client_id", "redirect_uri", "scope", "code_challenge_method"]) expect(google.searchParams.get(k), k).toBe(email.searchParams.get(k));
    // the last sign-in started (Google's) is the one this tab waits for
    const pending = JSON.parse(store.get("hersir-sign-in")!) as { verifier: string; state: string };
    expect(plain.searchParams.get("state")).toBe(pending.state);
    expect(calls).toEqual([]);
  });

  it("a build without VITE_HERSIR_WEB_CLIENT_ID says so instead of signing in", async () => {
    const { startSignIn } = await load("");
    await expect(startSignIn("https://cloud.example")).rejects.toThrow("This build of Hersir has no Hersir Cloud client id (VITE_HERSIR_WEB_CLIENT_ID).");
    expect(assigned).toEqual([]);
  });
});

describe("back at /callback", () => {
  const ACCOUNT = { id: "01a0000-acc", email: "you@example.com" };
  const cloud = (url: string, init: RequestInit) => {
    if (url === "https://cloud.example/oauth/token") return { status: 200, body: { access_token: "browser-token", token_type: "Bearer" } };
    if (url === "https://cloud.example/api/v1/devices" && init.method === "POST") {
      return { status: 201, body: { device_token: "device-token", expires_at: 1_900_000_000_000, account: ACCOUNT } };
    }
    return { status: 404, body: { message: "no" } };
  };

  async function signedIn() {
    const m = await load();
    tab(cloud);
    await m.startSignIn("https://cloud.example");
    const state = new URL(assigned[0]).searchParams.get("state")!;
    return { m, state, verifier: (JSON.parse(store.get("hersir-sign-in")!) as { verifier: string }).verifier };
  }

  it("trades the code with its verifier, then registers this device as kind web with its own X25519 and Ed25519 keys, non-extractable", async () => {
    const { m, state, verifier } = await signedIn();
    const r = await m.finishSignIn(new URLSearchParams({ code: "the-code", state }), "0.22.2");
    expect(store.has("hersir-sign-in")).toBe(false);

    const [tok, reg] = calls;
    expect(tok.url).toBe("https://cloud.example/oauth/token");
    expect(Object.fromEntries(new URLSearchParams(String(tok.init.body)))).toEqual({
      grant_type: "authorization_code", client_id: "hersir-web-test", redirect_uri: "https://app.hersir.dev/callback", code_verifier: verifier, code: "the-code",
    });
    expect(tok.init.credentials).toBe("omit");
    expect(reg.url).toBe("https://cloud.example/api/v1/devices");
    expect((reg.init.headers as Record<string, string>).Authorization).toBe("Bearer browser-token");
    const body = JSON.parse(String(reg.init.body)) as Record<string, string>;
    expect(body).toMatchObject({ device_id: r.deviceId, kind: "web", platform: "web", app_version: "0.22.2", name: r.name });
    expect(r.deviceId).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    expect(fromB64(body.box_pub)).toEqual(new Uint8Array(r.box.pub));
    expect(fromB64(body.sign_pub)).toEqual(new Uint8Array(r.sign.pub));
    expect(r.box.pub).toHaveLength(32);
    expect(r.sign.pub).toHaveLength(32);

    for (const [key, alg] of [[r.box.secret, "X25519"], [r.sign.secret, "Ed25519"]] as const) {
      expect(key).toBeInstanceOf(CryptoKey);
      expect(key.extractable).toBe(false);
      expect(key.type).toBe("private");
      expect(key.algorithm.name).toBe(alg);
      await expect(crypto.subtle.exportKey("pkcs8", key)).rejects.toThrow();
    }
    // the Ed25519 key signs, and its public key checks it
    const sig = await crypto.subtle.sign("Ed25519", r.sign.secret, new Uint8Array([1, 2, 3]));
    const pub = await crypto.subtle.importKey("raw", r.sign.pub, "Ed25519", false, ["verify"]);
    expect(await crypto.subtle.verify("Ed25519", pub, sig, new Uint8Array([1, 2, 3]))).toBe(true);
    expect(r).toMatchObject({ token: "device-token", expiresAt: 1_900_000_000_000, server: "https://cloud.example", account: ACCOUNT });
  });

  it("refuses a callback whose state isn't this tab's, or with no sign-in started, before any call", async () => {
    const { m } = await signedIn();
    await expect(m.finishSignIn(new URLSearchParams({ code: "c", state: "someone-else" }), "1")).rejects.toThrow("That sign-in was started elsewhere or too long ago. Sign in again.");
    await expect(m.finishSignIn(new URLSearchParams({ code: "c", state: "x" }), "1")).rejects.toThrow("That sign-in was started elsewhere or too long ago. Sign in again.");
    expect(calls).toEqual([]);
  });

  it("says why when Hersir Cloud said no, didn't trade the code, or didn't add the device", async () => {
    let s = await signedIn();
    await expect(s.m.finishSignIn(new URLSearchParams({ error: "access_denied", state: s.state }), "1")).rejects.toThrow("You didn't let Hersir on this phone sign in.");
    s = await signedIn();
    tab(() => ({ status: 400, body: { error: "invalid_grant" } }));
    store.set("hersir-sign-in", JSON.stringify({ verifier: s.verifier, state: s.state, server: "https://cloud.example", redirect: "https://app.hersir.dev/callback", at: Date.now() }));
    await expect(s.m.finishSignIn(new URLSearchParams({ code: "c", state: s.state }), "1")).rejects.toThrow("Hersir Cloud didn't finish signing in. Sign in again.");
    tab((url) => (url.endsWith("/oauth/token") ? { status: 200, body: { access_token: "t" } } : { status: 402, body: { message: "Hersir on your other devices needs a Hersir Cloud plan." } }));
    store.set("hersir-sign-in", JSON.stringify({ verifier: s.verifier, state: s.state, server: "https://cloud.example", redirect: "https://app.hersir.dev/callback", at: Date.now() }));
    await expect(s.m.finishSignIn(new URLSearchParams({ code: "c", state: s.state }), "1")).rejects.toThrow("Hersir on your other devices needs a Hersir Cloud plan.");
  });
});

describe("HT-147: signing in again as the device whose sign-in ran out (A5)", () => {
  const ACCOUNT = { id: "01a0000-acc", email: "you@example.com" };

  async function startedWith(answer: (url: string, init: RequestInit) => { status: number; body: unknown }) {
    const m = await load();
    tab(answer);
    await m.startSignIn("https://cloud.example");
    const state = new URL(assigned[0]).searchParams.get("state")!;
    return { m, state };
  }

  it("registers with its own id, name and keys, so its computers still know it, and says it is the same device", async () => {
    const { m, state } = await startedWith((url, init) => {
      if (url.endsWith("/oauth/token")) return { status: 200, body: { access_token: "browser-token" } };
      if (url.endsWith("/api/v1/devices") && init.method === "POST") return { status: 201, body: { device_token: "new-token", expires_at: 1_900_000_000_000, account: ACCOUNT } };
      return { status: 404, body: null };
    });
    const old = await m.register("https://cloud.example", "t0", "1", "iPhone (Safari)");
    calls.length = 0;
    const kept = { deviceId: old.deviceId, name: old.name, box: old.box, sign: old.sign };
    const r = await m.finishSignIn(new URLSearchParams({ code: "c", state }), "0.30.0", kept);
    expect(r).toMatchObject({ deviceId: old.deviceId, name: "iPhone (Safari)", token: "new-token", again: true });
    expect(r.box).toBe(old.box);
    expect(r.sign).toBe(old.sign);
    const reg = calls.find((c) => c.url.endsWith("/api/v1/devices"))!;
    const body = JSON.parse(String(reg.init.body)) as Record<string, string>;
    expect(body).toMatchObject({ device_id: old.deviceId, name: "iPhone (Safari)", kind: "web" });
    expect(fromB64(body.box_pub)).toEqual(new Uint8Array(old.box.pub));
    expect(fromB64(body.sign_pub)).toEqual(new Uint8Array(old.sign.pub));
  });

  it("a device of another account (409 exists): registers as a new device, with new keys, not as the same one", async () => {
    let posts = 0;
    const { m, state } = await startedWith((url, init) => {
      if (url.endsWith("/oauth/token")) return { status: 200, body: { access_token: "browser-token" } };
      if (url.endsWith("/api/v1/devices") && init.method === "POST") {
        posts += 1;
        return posts === 2
          ? { status: 409, body: { error: "exists", message: "This computer is on another Hersir Cloud account." } }
          : { status: 201, body: { device_token: `token-${posts}`, expires_at: 1, account: ACCOUNT } };
      }
      return { status: 404, body: null };
    });
    const old = await m.register("https://cloud.example", "t0", "1", "iPhone (Safari)");
    const r = await m.finishSignIn(new URLSearchParams({ code: "c", state }), "1", { deviceId: old.deviceId, name: old.name, box: old.box, sign: old.sign });
    expect(posts).toBe(3);
    expect(r.again).toBeUndefined();
    expect(r.deviceId).not.toBe(old.deviceId);
    expect(r.box).not.toBe(old.box);
    expect(r.token).toBe("token-3");
  });

  it("another refusal is no reason for a new device: it says why", async () => {
    const { m, state } = await startedWith((url) => (url.endsWith("/oauth/token")
      ? { status: 200, body: { access_token: "t" } }
      : { status: 402, body: { error: "plan_required", message: "Hersir on your other devices needs a Hersir Cloud plan." } }));
    const box = { secret: {} as CryptoKey, pub: new Uint8Array(32) };
    await expect(m.finishSignIn(new URLSearchParams({ code: "c", state }), "1", { deviceId: "0190a0a0-0000-7000-8000-000000000000", box }))
      .rejects.toThrow("Hersir on your other devices needs a Hersir Cloud plan.");
    expect(calls.filter((c) => c.url.endsWith("/api/v1/devices"))).toHaveLength(1);
  });
});

describe("this phone's name", () => {
  it("is the device and the browser, as GA-321 writes it: iPhone (Safari)", async () => {
    const { deviceName } = await load();
    const cases: [string, number, string][] = [
      ["Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1", 5, "iPhone (Safari)"],
      ["Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/126.0 Mobile/15E148 Safari/604.1", 5, "iPhone (Chrome)"],
      ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15", 5, "iPad (Safari)"],
      ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15", 0, "Mac (Safari)"],
      ["Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Mobile Safari/537.36", 5, "Android (Chrome)"],
      ["Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:128.0) Gecko/20100101 Firefox/128.0", 0, "Windows (Firefox)"],
      ["Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36 Edg/126.0", 0, "Windows (Edge)"],
    ];
    for (const [ua, touch, name] of cases) expect(deviceName(ua, touch), ua).toBe(name);
  });
});
