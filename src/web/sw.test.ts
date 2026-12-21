// GA-400 QA: the PWA's service worker (sw.ts), loaded into a fake worker scope (self, caches, clients, its registration)
// with the device's storage mocked, and its events dispatched by hand:
// - a push always shows one notification, inside waitUntil: GA-399's test vector with GA-321's title and body (as bytes and
//   as base64 text), and GA-321's fallback for a body it can't open, no data, no device or storage that can't be read;
// - a tap reaches an open PWA (a message, then focus) or opens the PWA on that computer's chat;
// - the app shell: kept at install (one file that doesn't come costs only that file), old shells dropped at activate, the
//   page from the network first and from the shell without one, the build's files from the shell, nothing else touched;
//   the dev server's worker keeps no shell;
// - a new subscription from the push service goes to PUT /devices/me/push with the device's token.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import vector from "../../crates/gizai-cloud-client/tests/push-vector.json";
import { importBoxSecret } from "./noise";
import { b64url, fromHex, utf8 } from "./webcrypto.test-util";

type Handler = (e: Record<string, unknown>) => void;
const ORIGIN = "https://app.hersir.test";
const SCOPE = `${ORIGIN}/`;
const SEALED = fromHex(vector.sealed_hex);
const CHAT = "#/chat/0193a5c2-4d5e-7f60-8172-93a4b5c6d7e8";
const TITLE = "PC: The Chief waits for your OK: Café opening hours";
const VAPID = b64url(new Uint8Array(65).fill(4));

// ---- the device (device.ts's loadDevice) ----

let loadDevice: () => Promise<unknown> = async () => null;
vi.mock("./device", () => ({ loadDevice: () => loadDevice() }));

async function theDevice(hosts = [{ hostId: vector.host_id, name: "PC", boxPub: fromHex(vector.host_box_pub), pairedAt: 1 }]) {
  const box = await importBoxSecret(fromHex(vector.device_box_secret), fromHex(vector.device_box_pub));
  return { deviceId: vector.device_id, token: "device-token", server: "https://cloud.hersir.test", box, hosts };
}

// ---- the worker's scope ----

type Win = { url: string; focus: ReturnType<typeof vi.fn>; postMessage: ReturnType<typeof vi.fn> };
let handlers: Record<string, Handler>;
let shown: { title: string; options: Record<string, unknown> }[];
let windows: Win[];
let opened: string[];
let skipped: number;
let claimed: number;
let subscribed: unknown[];
/** The caches: name → path → body. */
let stores: Map<string, Map<string, string>>;
let fetched: { url: string; init?: RequestInit }[];
let network: (url: string) => Promise<Response>;

const g = globalThis as unknown as Record<string, unknown>;
const saved = { self: g.self, caches: g.caches, fetch: g.fetch, Request: g.Request };

function scope() {
  handlers = {};
  shown = [];
  windows = [];
  opened = [];
  skipped = 0;
  claimed = 0;
  subscribed = [];
  stores = new Map();
  fetched = [];
  network = async (url) => new Response(`network ${new URL(url).pathname}`);
  g.self = {
    location: new URL(SCOPE),
    registration: {
      scope: SCOPE,
      showNotification: async (title: string, options: Record<string, unknown>) => { shown.push({ title, options }); },
      pushManager: {
        subscribe: async (o: { applicationServerKey: Uint8Array }) => {
          subscribed.push(o);
          return { toJSON: () => ({ endpoint: "https://push.example/new", keys: { p256dh: "p", auth: "a" } }) };
        },
      },
    },
    clients: {
      matchAll: async () => windows,
      openWindow: async (url: string) => { opened.push(url); return null; },
      claim: async () => { claimed++; },
    },
    skipWaiting: async () => { skipped++; },
    addEventListener: (type: string, f: Handler) => { handlers[type] = f; },
  };
  g.caches = {
    open: async (name: string) => {
      if (!stores.has(name)) stores.set(name, new Map());
      const store = stores.get(name)!;
      return {
        add: async (req: Request) => {
          const res = await (g.fetch as typeof fetch)(req);
          if (!res.ok) throw new TypeError("not ok");
          store.set(new URL(req.url).pathname, await res.text());
        },
      };
    },
    keys: async () => [...stores.keys()],
    delete: async (name: string) => stores.delete(name),
    match: async (path: string, o: { cacheName: string }) => {
      const body = stores.get(o.cacheName)?.get(path);
      return body === undefined ? undefined : new Response(body);
    },
  };
  g.fetch = async (req: Request | string, init?: RequestInit) => {
    const url = typeof req === "string" ? req : req.url;
    fetched.push({ url, init: init ?? (typeof req === "string" ? undefined : { cache: req.cache }) });
    return network(url);
  };
  // the worker resolves "/assets/…" against its own address, as a worker's Request does
  const Base = saved.Request as typeof Request;
  g.Request = class extends Base { constructor(u: string, init?: RequestInit) { super(new URL(u, SCOPE), init); } };
}

/** Loads sw.ts afresh: with `shell` the build's worker, without it the dev server's. */
async function load(shell?: string[]) {
  vi.resetModules();
  scope();
  if (shell) { g.__HERSIR_SHELL__ = shell; g.__HERSIR_SHELL_VERSION__ = "v2"; } else { delete g.__HERSIR_SHELL__; delete g.__HERSIR_SHELL_VERSION__; }
  g.__HERSIR_VAPID__ = VAPID;
  await import("./sw");
}

/** Dispatches an event; waitUntil must be called during the dispatch, as a browser asks. */
async function dispatch(type: string, fields: Record<string, unknown> = {}) {
  const waits: Promise<unknown>[] = [];
  const responses: (Response | Promise<Response>)[] = [];
  handlers[type]({ ...fields, waitUntil: (p: Promise<unknown>) => { waits.push(p); }, respondWith: (r: Response | Promise<Response>) => { responses.push(r); } });
  const during = waits.length;
  await Promise.all(waits);
  return { during, response: responses.length ? await responses[0] : null, responded: responses.length };
}

const pushOf = (bytes: Uint8Array | null) => ({ data: bytes ? { arrayBuffer: () => bytes.slice().buffer } : null });

beforeEach(() => { loadDevice = async () => null; });
afterEach(() => {
  g.self = saved.self;
  g.caches = saved.caches;
  g.fetch = saved.fetch;
  g.Request = saved.Request;
  delete g.__HERSIR_SHELL__;
  delete g.__HERSIR_SHELL_VERSION__;
  delete g.__HERSIR_VAPID__;
});

describe("a push always shows a notification (GA-321's frame N)", () => {
  it("GA-399's test vector: the computer's title and body, its chat and computer, with the app's icon", async () => {
    await load();
    const d = await theDevice();
    loadDevice = async () => d;
    const r = await dispatch("push", pushOf(SEALED));
    expect(r.during).toBe(1);
    expect(shown).toEqual([{
      title: TITLE,
      options: { body: "2 actions to approve or discard", tag: `${vector.host_id}:${CHAT}`, data: { url: CHAT, host: vector.host_id }, icon: "/icon-192.png" },
    }]);
  });

  it("the same push as base64 text (CDP's deliverPushMessage and DevTools' Push button carry only text)", async () => {
    await load();
    const d = await theDevice();
    loadDevice = async () => d;
    await dispatch("push", pushOf(utf8(vector.sealed_base64)));
    expect(shown.map((s) => s.title)).toEqual([TITLE]);
  });

  it("a push it can't open shows GA-321's fallback: Hersir: something on PC needs you, no body, the app's chat", async () => {
    await load();
    const d = await theDevice();
    loadDevice = async () => d;
    const bad = SEALED.slice();
    bad[SEALED.length - 5] ^= 0x40;
    await dispatch("push", pushOf(bad));
    expect(shown).toEqual([{ title: "Hersir: something on PC needs you", options: { tag: "hersir", data: { url: "#/chat", host: null }, icon: "/icon-192.png" } }]);
  });

  it("with two computers and a body neither opens, the fallback names both", async () => {
    await load();
    const d = await theDevice();
    d.hosts.push({ hostId: "0193a5b0-0000-7000-8000-00000000abcd", name: "MacBook", boxPub: crypto.getRandomValues(new Uint8Array(32)), pairedAt: 2 });
    d.hosts.shift();
    d.hosts.unshift({ hostId: "0193a5b0-0000-7000-8000-00000000beef", name: "PC", boxPub: crypto.getRandomValues(new Uint8Array(32)), pairedAt: 1 });
    loadDevice = async () => d;
    await dispatch("push", pushOf(SEALED));
    expect(shown.map((s) => s.title)).toEqual(["Hersir: something on PC or MacBook needs you"]);
  });

  it("no data, data that isn't a sealed body, data that can't be read: the fallback, once each", async () => {
    await load();
    const d = await theDevice();
    loadDevice = async () => d;
    await dispatch("push", pushOf(null));
    await dispatch("push", pushOf(utf8("hello")));
    await dispatch("push", { data: { arrayBuffer: () => { throw new Error("gone"); } } });
    expect(shown.map((s) => s.title)).toEqual(Array(3).fill("Hersir: something on PC needs you"));
  });

  it("a device that is signed out, or storage that can't be read: still a notification", async () => {
    await load();
    loadDevice = async () => null;
    await dispatch("push", pushOf(SEALED));
    loadDevice = async () => { throw new Error("IndexedDB can't be opened"); };
    await dispatch("push", pushOf(SEALED));
    expect(shown.map((s) => s.title)).toEqual(Array(2).fill("Hersir: something on your computer needs you"));
  });
});

describe("a tap on a notification", () => {
  const tap = (data: unknown) => {
    const close = vi.fn();
    return { close, fields: { notification: { data, close } } };
  };
  const win = (url: string): Win => ({ url, focus: vi.fn(async () => ({})), postMessage: vi.fn() });

  it("with the PWA open: it is told which computer and chat, and focused; no new window", async () => {
    await load();
    windows = [win("https://other.example/"), win(`${SCOPE}?x#/chat`)];
    const t = tap({ url: CHAT, host: vector.host_id });
    const r = await dispatch("notificationclick", t.fields);
    expect(r.during).toBe(1);
    expect(t.close).toHaveBeenCalled();
    expect(windows[0].postMessage).not.toHaveBeenCalled();
    expect(windows[1].postMessage).toHaveBeenCalledWith({ type: "hersir-open", host: vector.host_id, url: CHAT });
    expect(windows[1].focus).toHaveBeenCalled();
    expect(opened).toEqual([]);
  });

  it("with the PWA closed: it opens the PWA on that computer's chat", async () => {
    await load();
    windows = [win("https://other.example/")];
    await dispatch("notificationclick", tap({ url: CHAT, host: vector.host_id }).fields);
    expect(opened).toEqual([`${SCOPE}?hersir.host=${vector.host_id}${CHAT}`]);
  });

  it("the fallback's and the test notification's taps open the app; a url that isn't the PWA's opens the chat", async () => {
    await load();
    await dispatch("notificationclick", tap({ url: "#/chat", host: null }).fields);
    await dispatch("notificationclick", tap({ url: "#/settings", host: null }).fields);
    await dispatch("notificationclick", tap({ url: "https://evil.example/", host: "../x" }).fields);
    await dispatch("notificationclick", tap(null).fields);
    expect(opened).toEqual([`${SCOPE}#/chat`, `${SCOPE}#/settings`, `${SCOPE}#/chat`, `${SCOPE}#/chat`]);
    windows = [win(SCOPE)];
    await dispatch("notificationclick", tap({ url: "javascript:alert(1)", host: 5 }).fields);
    expect(windows[0].postMessage).toHaveBeenCalledWith({ type: "hersir-open", host: null, url: "#/chat" });
  });
});

describe("the app shell (offline)", () => {
  const SHELL = ["/", "/assets/web-abc.js", "/assets/web-abc.css", "/manifest.webmanifest", "/icon-192.png"];

  it("install keeps the build's page and files, each fresh from the network, and takes over at once", async () => {
    await load(SHELL);
    await dispatch("install");
    expect([...stores.keys()]).toEqual(["hersir-shell-v2"]);
    expect([...stores.get("hersir-shell-v2")!.keys()].sort()).toEqual([...SHELL].sort());
    expect(fetched.every((f) => f.init?.cache === "reload")).toBe(true);
    expect(skipped).toBe(1);
  });

  it("a file that doesn't come costs only that file: install still ends, and pushes still work", async () => {
    await load(SHELL);
    network = async (url) => (url.endsWith(".css") ? new Response("", { status: 500 }) : new Response("ok"));
    await dispatch("install");
    expect(stores.get("hersir-shell-v2")!.has("/assets/web-abc.css")).toBe(false);
    expect(stores.get("hersir-shell-v2")!.has("/")).toBe(true);
    expect(skipped).toBe(1);
  });

  it("activate drops the shells of other builds, keeps other caches and this build's, and claims the open pages", async () => {
    await load(SHELL);
    stores.set("hersir-shell-v1", new Map([["/", "old"]]));
    stores.set("hersir-shell-v2", new Map([["/", "new"]]));
    stores.set("someone-else", new Map());
    await dispatch("activate");
    expect([...stores.keys()].sort()).toEqual(["hersir-shell-v2", "someone-else"]);
    expect(claimed).toBe(1);
  });

  it("a page: the network's first; without network the shell's page, also for /pair", async () => {
    await load(SHELL);
    network = async (url) => new Response(`shell ${new URL(url).pathname}`);
    await dispatch("install");
    network = async (url) => new Response(`network ${new URL(url).pathname}`);
    const nav = (path: string) => dispatch("fetch", { request: { url: `${ORIGIN}${path}`, method: "GET", mode: "navigate" } });
    expect(await (await nav("/")).response!.text()).toBe("network /");
    expect(await (await nav("/pair?code=1")).response!.text()).toBe("network /pair");
    network = async () => { throw new TypeError("Failed to fetch"); };
    expect(await (await nav("/")).response!.text()).toBe("shell /");
    expect(await (await nav("/pair?code=1")).response!.text()).toBe("shell /");
  });

  it("HT-173: /callback, the way back from signing in, is never answered here: not from the network through the worker, not from the shell", async () => {
    await load(SHELL);
    network = async (url) => new Response(`shell ${new URL(url).pathname}`);
    await dispatch("install");
    fetched.length = 0;
    const nav = (path: string) => dispatch("fetch", { request: { url: `${ORIGIN}${path}`, method: "GET", mode: "navigate" } });
    for (const path of ["/callback?code=c&state=e.s", "/callback?error=access_denied&state=g.s", "/callback", "/callback/?code=c&state=e.s"]) {
      network = async (url) => new Response(`network ${new URL(url).pathname}`);
      expect((await nav(path)).responded, path).toBe(0);
      network = async () => { throw new TypeError("Failed to fetch"); };
      expect((await nav(path)).responded, `${path} offline`).toBe(0);
    }
    // the browser asks the network itself: the worker fetched nothing for it
    expect(fetched).toEqual([]);
    // only /callback: a page that merely starts with it is still the app's
    network = async () => { throw new TypeError("Failed to fetch"); };
    expect(await (await nav("/callbacks")).response!.text()).toBe("shell /");
  });

  it("HT-173: a navigation to another origin is never answered from the cache, also offline: Hersir Cloud's authorize and Google", async () => {
    await load(SHELL);
    network = async (url) => new Response(`shell ${new URL(url).pathname}`);
    await dispatch("install");
    fetched.length = 0;
    network = async () => { throw new TypeError("Failed to fetch"); };
    const nav = (url: string) => dispatch("fetch", { request: { url, method: "GET", mode: "navigate" } });
    for (const url of [
      "https://cloud.hersir.dev/oauth/authorize?response_type=code&client_id=x&code_challenge=abc&code_challenge_method=S256&state=e.s",
      "https://cloud.hersir.dev/oauth/authorize",
      "https://cloud.hersir.dev/login",
      "https://accounts.google.com/o/oauth2/auth?x=1",
      "https://app.hersir.dev.evil.example/callback?code=c",
    ]) expect((await nav(url)).responded, url).toBe(0);
    expect(fetched).toEqual([]);
  });

  it("a page without network and no shell kept: a network error, not a hang", async () => {
    await load(SHELL);
    network = async () => { throw new TypeError("Failed to fetch"); };
    const r = await dispatch("fetch", { request: { url: SCOPE, method: "GET", mode: "navigate" } });
    expect(r.response!.type).toBe("error");
  });

  it("the build's files from the shell, without the network; one not kept from the network", async () => {
    await load(SHELL);
    network = async (url) => (url.endsWith(".css") ? new Response("", { status: 500 }) : new Response(`net ${new URL(url).pathname}`));
    await dispatch("install");
    network = async (url) => new Response(`later ${new URL(url).pathname}`);
    const get = (path: string) => dispatch("fetch", { request: { url: `${ORIGIN}${path}`, method: "GET", mode: "no-cors" } });
    expect(await (await get("/assets/web-abc.js")).response!.text()).toBe("net /assets/web-abc.js");
    expect(await (await get("/assets/web-abc.css")).response!.text()).toBe("later /assets/web-abc.css");
  });

  it("leaves alone what isn't the shell's: other origins (Hersir Cloud, Reverb, R2), other paths, and what isn't a GET", async () => {
    await load(SHELL);
    const req = (url: string, method = "GET", mode = "cors") => dispatch("fetch", { request: { url, method, mode } });
    expect((await req("https://cloud.hersir.dev/api/v1/devices/me")).responded).toBe(0);
    expect((await req("https://cloud.hersir.dev/", "GET", "navigate")).responded).toBe(0);
    expect((await req(`${ORIGIN}/api/thing`)).responded).toBe(0);
    expect((await req(`${ORIGIN}/assets/web-abc.js`, "POST")).responded).toBe(0);
  });

  it("the dev server's worker keeps no shell and answers no request", async () => {
    await load();
    await dispatch("install");
    expect(stores.size).toBe(0);
    expect(skipped).toBe(1);
    expect((await dispatch("fetch", { request: { url: SCOPE, method: "GET", mode: "navigate" } })).responded).toBe(0);
  });
});

describe("pushsubscriptionchange: the new subscription goes to Hersir Cloud", () => {
  it("the push service's new one: PUT /devices/me/push with the device's token and the subscription's JSON", async () => {
    await load();
    const d = await theDevice();
    loadDevice = async () => d;
    let put: { url: string; init?: RequestInit } | null = null;
    g.fetch = async (url: string, init?: RequestInit) => { put = { url, init }; return new Response(null, { status: 204 }); };
    const r = await dispatch("pushsubscriptionchange", { newSubscription: { toJSON: () => ({ endpoint: "https://push.example/1", keys: { p256dh: "x", auth: "y" } }) } });
    expect(r.during).toBe(1);
    expect(put!.url).toBe("https://cloud.hersir.test/api/v1/devices/me/push");
    expect(put!.init?.method).toBe("PUT");
    expect((put!.init?.headers as Record<string, string>).Authorization).toBe("Bearer device-token");
    expect(JSON.parse(put!.init!.body as string)).toEqual({ endpoint: "https://push.example/1", keys: { p256dh: "x", auth: "y" } });
    expect(subscribed).toEqual([]);
  });

  it("none given: it subscribes again with the old one's key, or with the build's VAPID key", async () => {
    await load();
    const d = await theDevice();
    loadDevice = async () => d;
    const puts: string[] = [];
    g.fetch = async (_url: string, init?: RequestInit) => { puts.push(init!.body as string); return new Response(null, { status: 204 }); };
    const old = new Uint8Array([1, 2, 3]);
    await dispatch("pushsubscriptionchange", { oldSubscription: { options: { applicationServerKey: old } } });
    await dispatch("pushsubscriptionchange", {});
    expect(subscribed).toEqual([
      { userVisibleOnly: true, applicationServerKey: old },
      { userVisibleOnly: true, applicationServerKey: new Uint8Array(65).fill(4) },
    ]);
    expect(puts.map((b) => JSON.parse(b).endpoint)).toEqual(["https://push.example/new", "https://push.example/new"]);
  });

  it("signed out, or Hersir Cloud down: nothing sent, nothing thrown", async () => {
    await load();
    loadDevice = async () => null;
    await expect(dispatch("pushsubscriptionchange", { newSubscription: { toJSON: () => ({}) } })).resolves.toBeTruthy();
    loadDevice = async () => theDevice();
    g.fetch = async () => { throw new TypeError("Failed to fetch"); };
    await expect(dispatch("pushsubscriptionchange", { newSubscription: { toJSON: () => ({}) } })).resolves.toBeTruthy();
  });
});
