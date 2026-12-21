// Signing the PWA in to Hersir Cloud (GA-397): PKCE (S256) for the public client Hersir web, its client id a build-time
// setting (VITE_HERSIR_WEB_CLIENT_ID), and the device's registration as `kind: "web"` with an X25519 and an Ed25519 key pair
// made here as non-extractable CryptoKeys. The browser's localStorage (HT-172: the sign-in on its way, by its state), the
// tab's sessionStorage, its address and fetch are stand-ins. A new tab is a new load of the module over the same
// localStorage and an empty sessionStorage.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { b64url, fromB64, sha256, utf8 } from "./webcrypto.test-util";

type Call = { url: string; init: RequestInit };

const g = globalThis as unknown as { localStorage?: unknown; sessionStorage?: unknown; location?: unknown; fetch: typeof fetch };
const realFetch = g.fetch;
/** The browser's localStorage, shared by its tabs. */
let store: Map<string, string>;
/** This tab's sessionStorage: HT-172 keeps nothing there. */
let session: Map<string, string>;
let assigned: string[];
let calls: Call[];

/** A Storage over `m`. */
function storage(m: Map<string, string>) {
  return {
    get length() { return m.size; },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => { m.set(k, v); }, removeItem: (k: string) => { m.delete(k); },
  };
}

function put(name: "localStorage" | "sessionStorage", value: unknown) {
  Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
}

/** A tab at https://app.hersir.dev with the browser's localStorage and its own sessionStorage, and fetch answering
 *  `answer`. `keep`: the same browser, so its localStorage stays. */
function tab(answer: (url: string, init: RequestInit) => { status: number; body: unknown }, keep = false) {
  if (!keep || !store) store = new Map();
  session = new Map();
  assigned = [];
  calls = [];
  put("localStorage", storage(store));
  put("sessionStorage", storage(session));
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
  delete g.localStorage;
  delete g.sessionStorage;
  delete g.location;
  vi.useRealTimers();
  vi.unstubAllEnvs();
});


describe("PKCE (S256)", () => {
  it("the challenge is base64url(SHA-256(verifier)): RFC 7636's own example", async () => {
    const { challenge } = await load();
    expect(await challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")).toBe("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
  });

  it("Sign in sends the tab to Hersir Cloud's /oauth/authorize as Hersir web, back to /callback, with a challenge for a verifier only this browser keeps, under its state", async () => {
    const { startSignIn } = await load();
    await startSignIn("https://cloud.example");
    expect(assigned).toHaveLength(1);
    const u = new URL(assigned[0]);
    expect(`${u.origin}${u.pathname}`).toBe("https://cloud.example/oauth/authorize");
    const q = Object.fromEntries(u.searchParams);
    expect(q).toMatchObject({
      response_type: "code", client_id: "hersir-web-test", redirect_uri: "https://app.hersir.dev/callback", scope: "device:register", code_challenge_method: "S256",
    });
    // HT-172: in localStorage under hersir-sign-in:<state>, nothing in this tab's sessionStorage
    expect([...store.keys()]).toEqual([`hersir-sign-in:${q.state}`]);
    expect(session.size).toBe(0);
    const pending = JSON.parse(store.get(`hersir-sign-in:${q.state}`)!) as { verifier: string; state: string; via: string; at: number; server: string };
    expect(pending.verifier).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(q.code_challenge).toBe(b64url(await sha256(utf8(pending.verifier))));
    expect(q.state).toBe(pending.state);
    expect(pending).toMatchObject({ server: "https://cloud.example", via: "email" });
    expect(Math.abs(Date.now() - pending.at)).toBeLessThan(5_000);
    expect(assigned[0]).not.toContain(pending.verifier);
    expect(calls).toEqual([]);
  });

  it("HT-172: Continue with email sends via=email, Continue with Google via=google, everything else the same; each sign-in is kept under its own state", async () => {
    const { startSignIn } = await load();
    await startSignIn("https://cloud.example", undefined, "email");
    await startSignIn("https://cloud.example", undefined, "google");
    await startSignIn("https://cloud.example");
    expect(assigned).toHaveLength(3);
    const [email, google, plain] = assigned.map((a) => new URL(a));
    for (const u of [email, google, plain]) expect(`${u.origin}${u.pathname}`).toBe("https://cloud.example/oauth/authorize");
    expect(email.searchParams.getAll("via")).toEqual(["email"]);
    expect(google.searchParams.getAll("via")).toEqual(["google"]);
    expect(plain.searchParams.getAll("via"), "email is the default").toEqual(["email"]);
    // everything else as with email: the same keys and fixed values; state and challenge are this sign-in's own
    const rest = (u: URL) => Object.fromEntries([...u.searchParams].filter(([k]) => k !== "via"));
    expect(Object.keys(rest(google)).sort()).toEqual(Object.keys(rest(email)).sort());
    for (const k of ["response_type", "client_id", "redirect_uri", "scope", "code_challenge_method"]) expect(google.searchParams.get(k), k).toBe(email.searchParams.get(k));
    // the state starts with the way it started: g. for Google, e. for email
    expect(email.searchParams.get("state")).toMatch(/^e\.[A-Za-z0-9_-]{22}$/);
    expect(google.searchParams.get("state")).toMatch(/^g\.[A-Za-z0-9_-]{22}$/);
    expect(plain.searchParams.get("state")).toMatch(/^e\./);
    // three sign-ins, three keys: none overwrites another
    const states = [email, google, plain].map((u) => u.searchParams.get("state")!);
    expect(new Set(states).size).toBe(3);
    expect([...store.keys()].sort()).toEqual(states.map((st) => `hersir-sign-in:${st}`).sort());
    expect((JSON.parse(store.get(`hersir-sign-in:${states[1]}`)!) as { via: string }).via).toBe("google");
    expect(calls).toEqual([]);
  });

  it("HT-172: a browser that refuses localStorage says so, and the tab stays", async () => {
    const { startSignIn } = await load();
    put("localStorage", { ...storage(new Map()), setItem: () => { throw new DOMException("quota", "QuotaExceededError"); } });
    await expect(startSignIn("https://cloud.example", undefined, "google"))
      .rejects.toThrow("This browser doesn't let Hersir keep the sign-in. Allow site data for this site, then sign in again.");
    put("localStorage", undefined);
    await expect(startSignIn("https://cloud.example")).rejects.toThrow("This browser doesn't let Hersir keep the sign-in.");
    expect(assigned).toEqual([]);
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
    return { m, state, verifier: (JSON.parse(store.get(`hersir-sign-in:${state}`)!) as { verifier: string }).verifier };
  }

  it("trades the code with its verifier, then registers this device as kind web with its own X25519 and Ed25519 keys, non-extractable", async () => {
    const { m, state, verifier } = await signedIn();
    const r = await m.finishSignIn(new URLSearchParams({ code: "the-code", state }), "0.22.2");
    expect(store.size, "the sign-in on its way goes once used").toBe(0);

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

  it("refuses a callback whose state this browser has no sign-in for, or with no state, before any call; its own stays", async () => {
    const { m, state } = await signedIn();
    for (const q of [{ code: "c", state: "someone-else" }, { code: "c", state: "e.x" }, { code: "c" }] as Record<string, string>[]) {
      await expect(m.finishSignIn(new URLSearchParams(q), "1")).rejects.toThrow("That sign-in was started elsewhere or too long ago. Sign in again.");
    }
    expect(calls).toEqual([]);
    expect(store.has(`hersir-sign-in:${state}`), "the sign-in that state names is still there").toBe(true);
  });

  it("says why when Hersir Cloud said no, didn't trade the code, or didn't add the device", async () => {
    let s = await signedIn();
    await expect(s.m.finishSignIn(new URLSearchParams({ error: "access_denied", state: s.state }), "1")).rejects.toThrow("You didn't let Hersir on this phone sign in.");
    s = await signedIn();
    tab(() => ({ status: 400, body: { error: "invalid_grant" } }));
    store.set(`hersir-sign-in:${s.state}`, JSON.stringify({ verifier: s.verifier, state: s.state, server: "https://cloud.example", redirect: "https://app.hersir.dev/callback", at: Date.now() }));
    await expect(s.m.finishSignIn(new URLSearchParams({ code: "c", state: s.state }), "1")).rejects.toThrow("Hersir Cloud didn't finish signing in. Sign in again.");
    tab((url) => (url.endsWith("/oauth/token") ? { status: 200, body: { access_token: "t" } } : { status: 402, body: { message: "Hersir on your other devices needs a Hersir Cloud plan." } }));
    store.set(`hersir-sign-in:${s.state}`, JSON.stringify({ verifier: s.verifier, state: s.state, server: "https://cloud.example", redirect: "https://app.hersir.dev/callback", at: Date.now() }));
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

describe("HT-172: the sign-in on its way, in localStorage by its state", () => {
  const ACCOUNT = { id: "01a0000-acc", email: "you@example.com" };
  const cloud = (url: string, init: RequestInit) => {
    if (url === "https://cloud.example/oauth/token") return { status: 200, body: { access_token: "browser-token", token_type: "Bearer" } };
    if (url === "https://cloud.example/api/v1/devices" && init.method === "POST") {
      return { status: 201, body: { device_token: "device-token", expires_at: 1_900_000_000_000, account: ACCOUNT } };
    }
    return { status: 404, body: null };
  };
  const verifierOf = (state: string) => (JSON.parse(store.get(`hersir-sign-in:${state}`)!) as { verifier: string }).verifier;
  const sentVerifier = () => new URLSearchParams(String(calls.find((c) => c.url.endsWith("/oauth/token"))!.init.body)).get("code_verifier");

  it("Hersir Cloud's answer in another tab of the same browser (an empty sessionStorage) finishes the sign-in, found by its state", async () => {
    const a = await load();
    tab(cloud);
    await a.startSignIn("https://cloud.example", undefined, "google");
    const state = new URL(assigned[0]).searchParams.get("state")!;
    const verifier = verifierOf(state);
    // another tab: the same localStorage, its own sessionStorage, the module loaded afresh
    tab(cloud, true);
    expect(session.size).toBe(0);
    const b = await load();
    const r = await b.finishSignIn(new URLSearchParams({ code: "the-code", state }), "0.31.1");
    expect(r).toMatchObject({ token: "device-token", server: "https://cloud.example", account: ACCOUNT });
    expect(sentVerifier()).toBe(verifier);
    expect(store.size, "used once: it goes").toBe(0);
    // the same answer again (Back, or a second tab) finds nothing and calls nothing
    calls.length = 0;
    await expect(b.finishSignIn(new URLSearchParams({ code: "the-code", state }), "0.31.1")).rejects.toThrow(b.STALE);
    expect(calls).toEqual([]);
  });

  it("two sign-ins started in two tabs: each answer uses its own verifier, and the other one stays until its own answer", async () => {
    const m = await load();
    tab(cloud);
    await m.startSignIn("https://cloud.example", undefined, "email");
    tab(cloud, true);
    await (await load()).startSignIn("https://cloud.example", undefined, "google");
    expect(store.size).toBe(2);
    const [first, second] = [...store.values()].map((v) => JSON.parse(v) as { state: string; verifier: string });
    // the first tab's answer comes back last-started-last: it still finds its own
    tab(cloud, true);
    await (await load()).finishSignIn(new URLSearchParams({ code: "c1", state: first.state }), "1");
    expect(sentVerifier()).toBe(first.verifier);
    expect([...store.keys()]).toEqual([`hersir-sign-in:${second.state}`]);
    tab(cloud, true);
    await (await load()).finishSignIn(new URLSearchParams({ code: "c2", state: second.state }), "1");
    expect(sentVerifier()).toBe(second.verifier);
    expect(store.size).toBe(0);
  });

  it("goes after SIGN_IN_MS (30 minutes): an answer after that is refused before any call, and the next start drops the old ones", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const t0 = new Date("2026-12-21T10:00:00Z").getTime();
    vi.setSystemTime(t0);
    const m = await load();
    tab(cloud);
    await m.startSignIn("https://cloud.example", undefined, "email");
    const old = new URL(assigned[0]).searchParams.get("state")!;
    await m.startSignIn("https://cloud.example", undefined, "email");
    const late = new URL(assigned[1]).searchParams.get("state")!;
    // 29 minutes on: both still there
    vi.setSystemTime(t0 + 29 * 60_000);
    m.dropStaleSignIns();
    expect(store.size).toBe(2);
    // 31 minutes on: the answer is too late, and nothing is called
    vi.setSystemTime(t0 + 31 * 60_000);
    await expect(m.finishSignIn(new URLSearchParams({ code: "c", state: late }), "1")).rejects.toThrow("That sign-in was started elsewhere or too long ago. Sign in again.");
    expect(calls).toEqual([]);
    expect(store.size, "the late one used, the other one dropped as stale").toBe(0);
    // a new start drops what is older than 30 minutes, and whatever can't be read; other keys stay
    store.set(`hersir-sign-in:${old}`, JSON.stringify({ verifier: "v", state: old, server: "s", redirect: "r", at: t0 }));
    store.set("hersir-sign-in:broken", "{not json");
    store.set("hersir-sign-in:half", JSON.stringify({ state: "half" }));
    store.set("gizai-theme", "light");
    await m.startSignIn("https://cloud.example", undefined, "google");
    const now = new URL(assigned[2]).searchParams.get("state")!;
    expect([...store.keys()].sort()).toEqual(["gizai-theme", `hersir-sign-in:${now}`]);
  });

  it("dropStaleSignIns keeps the fresh ones and does nothing where the browser refuses its storage", async () => {
    const m = await load();
    store.set("hersir-sign-in:e.fresh", JSON.stringify({ verifier: "v", state: "e.fresh", server: "s", redirect: "r", at: Date.now() - 60_000 }));
    store.set("hersir-sign-in:e.old", JSON.stringify({ verifier: "v", state: "e.old", server: "s", redirect: "r", at: Date.now() - 31 * 60_000 }));
    m.dropStaleSignIns();
    expect([...store.keys()]).toEqual(["hersir-sign-in:e.fresh"]);
    Object.defineProperty(globalThis, "localStorage", { configurable: true, get: () => { throw new DOMException("denied", "SecurityError"); } });
    expect(() => m.dropStaleSignIns()).not.toThrow();
  });
});

describe("HT-172: Hersir Cloud's refusal at /callback?error=…", () => {
  async function started(via: "email" | "google") {
    const m = await load();
    tab(() => ({ status: 500, body: null }));
    await m.startSignIn("https://cloud.example", undefined, via);
    return { m, state: new URL(assigned[0]).searchParams.get("state")! };
  }

  it("one sentence of the PWA's own per error, never error_description, with the way it started; nothing is called and the sign-in goes", async () => {
    const cases: [string, string][] = [
      ["access_denied", "You didn't let Hersir on this phone sign in."],
      ["server_error", "Hersir Cloud couldn't sign you in just now."],
      ["temporarily_unavailable", "Hersir Cloud couldn't sign you in just now."],
      ["invalid_request", "Hersir Cloud didn't sign you in."],
      ["unauthorized_client", "Hersir Cloud didn't sign you in."],
    ];
    for (const via of ["email", "google"] as const) {
      for (const [error, sentence] of cases) {
        const { m, state } = await started(via);
        const q = new URLSearchParams({ error, error_description: "Call +31 555 to unlock your account", state });
        const e = await m.finishSignIn(q, "1").then(() => null, (x: unknown) => x);
        expect(e, `${via} ${error}`).toBeInstanceOf(m.SignInError);
        const err = e as InstanceType<typeof m.SignInError>;
        expect(err.message, `${via} ${error}`).toBe(sentence);
        expect(err.message).not.toContain("+31");
        expect(err.code).toBe(error);
        expect(err.via, `${via} ${error}`).toBe(via);
        expect(calls).toEqual([]);
        expect(store.size, "the refused sign-in goes").toBe(0);
      }
    }
    const { m } = await started("email");
    expect([m.DENIED, m.NOT_NOW, m.NOT_SIGNED_IN]).toEqual(["You didn't let Hersir on this phone sign in.", "Hersir Cloud couldn't sign you in just now.", "Hersir Cloud didn't sign you in."]);
    expect(m.refusalText("anything")).toBe(m.NOT_SIGNED_IN);
  });

  it("a refusal whose sign-in is gone (another browser, or too long ago) still gets its sentence, the way taken from the state's g. or e., else email", async () => {
    const m = await load();
    const way = async (q: Record<string, string>) => {
      const e = (await m.finishSignIn(new URLSearchParams(q), "1").then(() => null, (x: unknown) => x)) as InstanceType<typeof m.SignInError>;
      return [e.message, e.via];
    };
    expect(await way({ error: "access_denied", state: "g.unknown" })).toEqual([m.DENIED, "google"]);
    expect(await way({ error: "server_error", state: "e.unknown" })).toEqual([m.NOT_NOW, "email"]);
    expect(await way({ error: "access_denied", state: "no-prefix" })).toEqual([m.DENIED, "email"]);
    expect(await way({ error: "access_denied" })).toEqual([m.DENIED, "email"]);
    expect(m.viaOfState("g.x")).toBe("google");
    expect(m.viaOfState("e.x")).toBe("email");
    expect(m.viaOfState("x")).toBeNull();
    expect(m.viaOfState(null)).toBeNull();
    expect(calls).toEqual([]);
  });

  it("another sign-in's state with an error removes only that one", async () => {
    const m = await load();
    tab(() => ({ status: 500, body: null }));
    await m.startSignIn("https://cloud.example", undefined, "google");
    await m.startSignIn("https://cloud.example", undefined, "email");
    const [g1, e1] = assigned.map((a) => new URL(a).searchParams.get("state")!);
    await expect(m.finishSignIn(new URLSearchParams({ error: "access_denied", state: g1 }), "1")).rejects.toMatchObject({ via: "google" });
    expect([...store.keys()]).toEqual([`hersir-sign-in:${e1}`]);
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

// HT-173 QA: Brave on an iPhone ended on Hersir Cloud's raw JSON for an authorize without code_challenge_method=S256.
// Every authorize the PWA builds goes through a fake of Hersir Cloud's RequirePkceS256, which refuses otherwise word for
// word; a browser without crypto.subtle stays and says so; a return that matches no sign-in says so with its one way.
describe("HT-173: one authorize request, always S256", () => {
  /** Hersir Cloud's middleware RequirePkceS256, as the fake in crates/gizai-cloud-client/src/fake.rs answers it. */
  const HC_REFUSAL = {
    error: "invalid_request",
    error_description: "The request is missing a required parameter, includes an invalid parameter value, includes a parameter more than once, or is otherwise malformed.",
    hint: "Hersir Cloud only accepts PKCE with code_challenge_method=S256.",
  };
  function hcAuthorize(url: string): { status: number; body: unknown } {
    const u = new URL(url);
    if (u.pathname !== "/oauth/authorize") return { status: 404, body: null };
    if (u.searchParams.get("code_challenge_method") !== "S256" || !u.searchParams.get("code_challenge")) return { status: 400, body: HC_REFUSAL };
    return { status: 302, body: null };
  }
  const UNSAFE = "This browser can't sign in to Hersir safely. Open app.hersir.dev in Safari.";
  const realCrypto = globalThis.crypto;

  afterEach(() => { vi.unstubAllGlobals(); });

  it("the fake refuses a bare authorize, a plain one and one without a challenge, as Hersir Cloud does", () => {
    expect(hcAuthorize("https://cloud.example/oauth/authorize")).toEqual({ status: 400, body: HC_REFUSAL });
    expect(hcAuthorize("https://cloud.example/oauth/authorize?code_challenge=abc&code_challenge_method=plain").status).toBe(400);
    expect(hcAuthorize("https://cloud.example/oauth/authorize?code_challenge_method=S256").status).toBe(400);
    expect(hcAuthorize("https://cloud.example/oauth/authorize?code_challenge=abc&code_challenge_method=S256").status).toBe(302);
  });

  it("A1's two ways, A5 and A6 (the same start), with an after path, and each Try again: every authorize passes the fake, with the challenge of its own verifier", async () => {
    const m = await load();
    await m.startSignIn("https://cloud.example", undefined, "google");
    await m.startSignIn("https://cloud.example", undefined, "email");
    await m.startSignIn("https://cloud.example");
    await m.startSignIn("https://cloud.example/", "/pair?code=secret", "email");
    const kept = new Map(store);
    // Try again after a refusal: SignInFailed starts the way it started
    await expect(m.finishSignIn(new URLSearchParams({ error: "access_denied", state: new URL(assigned[0]).searchParams.get("state")! }), "1")).rejects.toMatchObject({ via: "google" });
    await m.startSignIn("https://cloud.example", undefined, "google");
    for (const [k, v] of store) kept.set(k, v);
    expect(assigned).toHaveLength(5);
    for (const a of assigned) {
      expect(hcAuthorize(a), a).toEqual({ status: 302, body: null });
      const u = new URL(a);
      expect(`${u.origin}${u.pathname}`, "one slash, never a bare or doubled path").toBe("https://cloud.example/oauth/authorize");
      expect(u.searchParams.getAll("code_challenge_method")).toEqual(["S256"]);
      expect(u.searchParams.getAll("code_challenge")).toHaveLength(1);
      const p = JSON.parse(kept.get(`hersir-sign-in:${u.searchParams.get("state")}`)!) as { verifier: string };
      expect(u.searchParams.get("code_challenge")).toBe(b64url(await sha256(utf8(p.verifier))));
      expect(u.searchParams.get("code_challenge")).not.toBe(p.verifier);
    }
    // the after path is kept here, never in the address
    expect(assigned[3]).not.toContain("secret");
    expect(assigned[3]).not.toContain("pair");
  });

  it("authorizeUrl puts S256 on every request and refuses what isn't an S256 challenge: there is no plain", async () => {
    const m = await load();
    const o = { clientId: "c", redirectUri: "https://app.hersir.dev/callback", state: "e.s", via: "email" as const };
    const good = b64url(await sha256(utf8("v")));
    const u = new URL(m.authorizeUrl("https://cloud.example//", { ...o, challenge: good }));
    expect(`${u.origin}${u.pathname}`).toBe("https://cloud.example/oauth/authorize");
    expect(Object.fromEntries(u.searchParams)).toEqual({
      response_type: "code", client_id: "c", redirect_uri: "https://app.hersir.dev/callback", scope: "device:register", state: "e.s",
      code_challenge: good, code_challenge_method: "S256", via: "email",
    });
    for (const bad of ["", "plain", "abc", `${good}=`, `${good}x`, good.replace(/.$/, "+")]) {
      expect(() => m.authorizeUrl("https://cloud.example", { ...o, challenge: bad }), JSON.stringify(bad)).toThrow(UNSAFE);
    }
    expect(m.UNSAFE_BROWSER).toBe(UNSAFE);
  });

  for (const [name, c] of [
    ["no crypto.subtle (not a secure context)", () => ({ getRandomValues: realCrypto.getRandomValues.bind(realCrypto) })],
    ["no digest (an old WebKit)", () => ({ getRandomValues: realCrypto.getRandomValues.bind(realCrypto), subtle: {} })],
    ["no getRandomValues", () => ({ subtle: realCrypto.subtle })],
    ["no crypto at all", () => undefined],
    ["a digest that fails", () => ({
      getRandomValues: realCrypto.getRandomValues.bind(realCrypto),
      subtle: { digest: () => Promise.reject(new DOMException("no", "NotSupportedError")), generateKey: () => Promise.reject(new Error("no")) },
    })],
  ] as const) {
    it(`${name}: says "${UNSAFE}", keeps nothing and the tab stays`, async () => {
      const m = await load();
      vi.stubGlobal("crypto", c());
      expect(m.canSignInSafely()).toBe(name === "a digest that fails");
      for (const via of ["google", "email"] as const) {
        const e = await m.startSignIn("https://cloud.example", undefined, via).catch((x: unknown) => x);
        expect(e).toBeInstanceOf(m.SignInError);
        expect((e as Error).message).toBe(UNSAFE);
      }
      expect(assigned, "the tab doesn't leave").toEqual([]);
      expect(store.size, "nothing is kept").toBe(0);
      expect(calls).toEqual([]);
    });
  }

  it("with crypto.subtle the same browser signs in as before", async () => {
    const m = await load();
    expect(m.canSignInSafely()).toBe(true);
    await m.startSignIn("https://cloud.example");
    expect(assigned).toHaveLength(1);
  });
});

describe("HT-173: a return that matches no sign-in, or one too old, says so with its way, not A1", () => {
  const STALE = "That sign-in was started elsewhere or too long ago. Sign in again.";

  it("/callback with a code for a state this browser has no sign-in for: STALE, the way from the state, else email; nothing called", async () => {
    const m = await load();
    for (const [q, via] of [
      [{ code: "c", state: "g.unknown" }, "google"],
      [{ code: "c", state: "e.unknown" }, "email"],
      [{ code: "c", state: "someone-else" }, "email"],
      [{ code: "c" }, "email"],
      [{}, "email"],
    ] as [Record<string, string>, string][]) {
      const e = await m.finishSignIn(new URLSearchParams(q), "1").catch((x: unknown) => x);
      expect(e, JSON.stringify(q)).toBeInstanceOf(m.SignInError);
      expect(e, JSON.stringify(q)).toMatchObject({ message: STALE, via, code: null });
    }
    expect(calls).toEqual([]);
  });

  it("/callback after SIGN_IN_MS: STALE with the way that sign-in started", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const t0 = new Date("2026-12-21T10:00:00Z").getTime();
    vi.setSystemTime(t0);
    const m = await load();
    await m.startSignIn("https://cloud.example", undefined, "google");
    const state = new URL(assigned[0]).searchParams.get("state")!;
    vi.setSystemTime(t0 + 31 * 60_000);
    await expect(m.finishSignIn(new URLSearchParams({ code: "c", state }), "1")).rejects.toMatchObject({ message: STALE, via: "google" });
    expect(calls).toEqual([]);
    expect(store.size).toBe(0);
  });

  it("dropStaleSignIns answers the way the latest stale sign-in started, once; none stale, nothing kept or storage refused: null", async () => {
    const m = await load();
    const at = (min: number) => Date.now() - min * 60_000;
    const put1 = (state: string, min: number, via?: string) =>
      store.set(`hersir-sign-in:${state}`, JSON.stringify({ verifier: "v", state, server: "s", redirect: "r", at: at(min), ...(via ? { via } : {}) }));
    expect(m.dropStaleSignIns(), "nothing kept").toBeNull();
    put1("e.fresh", 1, "email");
    expect(m.dropStaleSignIns(), "only a fresh one").toBeNull();
    put1("e.older", 90, "email");
    put1("g.newer", 40, "google");
    store.set("hersir-sign-in:broken", "{not json");
    expect(m.dropStaleSignIns()).toBe("google");
    expect([...store.keys()]).toEqual(["hersir-sign-in:e.fresh"]);
    expect(m.dropStaleSignIns(), "once: they are gone").toBeNull();
    // an older sign-in without via (before HT-172): the way from its state
    put1("g.noVia", 45);
    expect(m.dropStaleSignIns()).toBe("google");
    put1("x.noVia", 45);
    expect(m.dropStaleSignIns()).toBe("email");
    // only one that can't be read: tidied, but nothing to say
    store.set("hersir-sign-in:broken", "{not json");
    expect(m.dropStaleSignIns()).toBeNull();
    Object.defineProperty(globalThis, "localStorage", { configurable: true, get: () => { throw new DOMException("denied", "SecurityError"); } });
    expect(m.dropStaleSignIns()).toBeNull();
  });
});
