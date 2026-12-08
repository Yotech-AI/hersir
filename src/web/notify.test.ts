// GA-400 QA: notifications, the page's side (notify.ts), with the browser's Notification, service worker and push manager
// faked and Hersir Cloud answered here (fetch):
// - Allow notifications asks the browser first, in the tap itself (nothing awaited before the question), then subscribes
//   with the build's VAPID key, sends the subscription's JSON with PUT /devices/me/push, then turns pushes on for the
//   computers; a no stops before any of that; a subscription Hersir Cloud didn't take is dropped again;
// - Turn off: the computers, then DELETE /devices/me/push, then the browser's subscription;
// - the state Settings shows, iOS's tab (S5), the test notification, the subscription sent again at the start and
//   persistent storage after pairing.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { b64url } from "./webcrypto.test-util";
import type { WebDevice } from "./device";

const SERVER = "https://cloud.hersir.test";
const VAPID_BYTES = new Uint8Array(65).map((_, i) => (i * 7 + 4) & 0xff);
const VAPID = b64url(VAPID_BYTES);
const SUB_JSON = { endpoint: "https://push.example/abc", expirationTime: null, keys: { p256dh: "BPk", auth: "au" } };

type Sub = { toJSON: () => unknown; unsubscribe: () => Promise<boolean> };
let log: string[];
let permission: NotificationPermission;
let answer: NotificationPermission;
let sub: Sub | null;
let subscribeOptions: { userVisibleOnly: boolean; applicationServerKey: Uint8Array }[];
let notifications: { title: string; options: Record<string, unknown> }[];
let registered: boolean;
let activates: boolean;
let cloudAnswer: (method: string, path: string) => number;
let persisted: boolean;

const g = globalThis as unknown as Record<string, unknown>;
const saved = { fetch: g.fetch, window: g.window, Notification: g.Notification };

function newSub(): Sub {
  const s: Sub = { toJSON: () => SUB_JSON, unsubscribe: async () => { log.push("unsubscribe"); if (sub === s) sub = null; return true; } };
  return s;
}

const registration = {
  pushManager: {
    getSubscription: async () => sub,
    subscribe: async (o: { userVisibleOnly: boolean; applicationServerKey: Uint8Array }) => {
      log.push("subscribe");
      subscribeOptions.push(o);
      sub = newSub();
      return sub;
    },
  },
  showNotification: async (title: string, options: Record<string, unknown>) => { notifications.push({ title, options }); },
};

function browser(nav: Record<string, unknown> = {}) {
  const container = {
    getRegistration: async () => (registered ? registration : undefined),
    register: async (url: string, o: unknown) => { log.push(`register ${url} ${JSON.stringify(o)}`); registered = true; return registration; },
    get ready() { return activates ? Promise.resolve(registration) : new Promise(() => {}); },
  };
  const values: Record<string, unknown> = { serviceWorker: container, maxTouchPoints: 0, standalone: undefined, ...nav,
    storage: { persisted: async () => persisted, persist: async () => { log.push("persist"); return true; } } };
  for (const [k, v] of Object.entries(values)) Object.defineProperty(globalThis.navigator, k, { value: v, configurable: true });
  const N = {
    get permission() { return permission; },
    requestPermission: () => { log.push("ask"); permission = answer; return Promise.resolve(answer); },
  };
  g.Notification = N;
  g.window = { PushManager: class {}, Notification: N };
  g.fetch = async (url: string, init: RequestInit) => {
    const path = url.replace(`${SERVER}/api/v1`, "");
    const method = init.method ?? "GET";
    log.push(`${method} ${path}${init.body ? ` ${init.body}` : ""}`);
    const status = cloudAnswer(method, path);
    return new Response(status === 204 ? null : JSON.stringify(status < 300 ? {} : { message: `Cloud says ${status}.` }), { status });
  };
}

const device = (): WebDevice => ({ deviceId: "d1", token: "device-token", server: SERVER, box: {} as WebDevice["box"], hosts: [] });
/** The computers' side (main.ts's pushOnComputers): what each was told, and the ones that refused. */
const computers = (refuse: string[] = []) => async (on: boolean) => { log.push(`computers ${on}`); return refuse; };

async function load(vapid = VAPID) {
  vi.resetModules();
  vi.stubEnv("VITE_VAPID_PUBLIC_KEY", vapid);
  return import("./notify");
}

beforeEach(() => {
  log = [];
  permission = "default";
  answer = "granted";
  sub = null;
  subscribeOptions = [];
  notifications = [];
  registered = true;
  activates = true;
  persisted = false;
  cloudAnswer = () => 204;
  browser();
});
afterEach(() => {
  vi.unstubAllEnvs();
  vi.useRealTimers();
  g.fetch = saved.fetch;
  g.window = saved.window;
  g.Notification = saved.Notification;
  for (const k of ["serviceWorker", "maxTouchPoints", "standalone", "storage"]) delete (globalThis.navigator as unknown as Record<string, unknown>)[k];
});

describe("Allow notifications (S6)", () => {
  it("asks in the tap itself, then subscribes with the VAPID key, sends PUT /devices/me/push, then turns pushes on for the computers", async () => {
    const n = await load();
    const p = n.allow(device(), computers());
    // the question is asked before allow() awaits anything, so the tap's user activation still counts
    expect(log).toEqual(["ask"]);
    expect(await p).toBe("on");
    expect(log).toEqual(["ask", "subscribe", `PUT /devices/me/push ${JSON.stringify(SUB_JSON)}`, "computers true"]);
    expect(subscribeOptions).toEqual([{ userVisibleOnly: true, applicationServerKey: VAPID_BYTES }]);
    expect(await n.pushState()).toBe("on");
  });

  it("the PUT carries the device's token as a bearer and JSON", async () => {
    const n = await load();
    let headers: Record<string, string> = {};
    const f = g.fetch as (u: string, i: RequestInit) => Promise<Response>;
    g.fetch = (u: string, i: RequestInit) => { headers = i.headers as Record<string, string>; return f(u, i); };
    await n.allow(device(), computers());
    expect(headers).toMatchObject({ Authorization: "Bearer device-token", "Content-Type": "application/json" });
  });

  it("a subscription the browser already has is sent again, not made twice", async () => {
    const n = await load();
    sub = newSub();
    expect(await n.allow(device(), computers())).toBe("on");
    expect(log).not.toContain("subscribe");
    expect(log).toContain(`PUT /devices/me/push ${JSON.stringify(SUB_JSON)}`);
  });

  it("No to the browser's question: blocked, and nothing subscribed, sent or told", async () => {
    const n = await load();
    answer = "denied";
    expect(await n.allow(device(), computers())).toBe("blocked");
    expect(log).toEqual(["ask"]);
    expect(await n.pushState()).toBe("blocked");
  });

  it("the question closed without an answer: off, and nothing else", async () => {
    const n = await load();
    answer = "default";
    expect(await n.allow(device(), computers())).toBe("off");
    expect(log).toEqual(["ask"]);
  });

  it("Hersir Cloud refuses the subscription: it is dropped again, the computers aren't told, and the error says why", async () => {
    const n = await load();
    cloudAnswer = () => 500;
    await expect(n.allow(device(), computers())).rejects.toThrow("Cloud says 500.");
    expect(log.filter((l) => !l.startsWith("PUT"))).toEqual(["ask", "subscribe", "unsubscribe"]);
    expect(log).not.toContain("computers true");
    expect(await n.pushState()).toBe("off");
  });

  it("a computer that refuses: the subscription stays on, and its sentence is the error", async () => {
    const n = await load();
    await expect(n.allow(device(), computers(["MacBook: This device was removed from MacBook."]))).rejects.toThrow("MacBook: This device was removed from MacBook.");
    expect(await n.pushState()).toBe("on");
  });

  it("a build without VITE_VAPID_PUBLIC_KEY says so and asks nothing", async () => {
    const n = await load("");
    await expect(n.allow(device(), computers())).rejects.toThrow("Notifications can't be turned on in this version of Hersir.");
    expect(log).toEqual([]);
  });

  it("a worker that was dropped is registered again; one that never becomes active fails after 15 seconds with a sentence", async () => {
    const n = await load();
    registered = false;
    expect(await n.allow(device(), computers())).toBe("on");
    expect(log[1]).toBe('register /sw.js {"scope":"/"}');
    sub = null;
    activates = false;
    vi.useFakeTimers();
    const p = n.allow(device(), computers());
    const failed = expect(p).rejects.toThrow("Hersir's service worker didn't start. Reload the page and try again.");
    await vi.advanceTimersByTimeAsync(15_000);
    await failed;
  });
});

describe("Turn off notifications (S7)", () => {
  it("the computers first, then DELETE /devices/me/push, then the browser's subscription: off", async () => {
    const n = await load();
    permission = "granted";
    sub = newSub();
    expect(await n.turnOff(device(), computers())).toBe("off");
    expect(log).toEqual(["computers false", "DELETE /devices/me/push", "unsubscribe"]);
  });

  it("Hersir Cloud that has no subscription (404) is fine", async () => {
    const n = await load();
    permission = "granted";
    sub = newSub();
    cloudAnswer = () => 404;
    expect(await n.turnOff(device(), computers())).toBe("off");
    expect(log).toContain("unsubscribe");
  });

  it("Hersir Cloud that can't take it leaves notifications on, and says why", async () => {
    const n = await load();
    permission = "granted";
    sub = newSub();
    cloudAnswer = () => 503;
    await expect(n.turnOff(device(), computers())).rejects.toThrow("Cloud says 503.");
    expect(log).not.toContain("unsubscribe");
    expect(await n.pushState()).toBe("on");
  });

  it("a computer that refused: the rest still goes, then its sentence is the error", async () => {
    const n = await load();
    permission = "granted";
    sub = newSub();
    await expect(n.turnOff(device(), computers(["PC: no"]))).rejects.toThrow("PC: no");
    expect(log).toEqual(["computers false", "DELETE /devices/me/push", "unsubscribe"]);
  });
});

describe("what Settings shows, S5, and the rest", () => {
  it("pushState: install in Safari on an iPhone in a tab, unsupported, blocked, off, on", async () => {
    const n = await load();
    expect(await n.pushState()).toBe("off");
    permission = "granted";
    expect(await n.pushState()).toBe("off");
    sub = newSub();
    expect(await n.pushState()).toBe("on");
    permission = "denied";
    expect(await n.pushState()).toBe("blocked");
    g.window = {};
    expect(await n.pushState()).toBe("unsupported");
    browser({ standalone: false, maxTouchPoints: 5 });
    expect(await n.pushState()).toBe("install");
  });

  it("inIosTab: only Safari on an iPhone or iPad outside the Home Screen", async () => {
    const n = await load();
    expect(n.inIosTab({ standalone: false, maxTouchPoints: 5 } as unknown as Navigator)).toBe(true);
    // the Home Screen app
    expect(n.inIosTab({ standalone: true, maxTouchPoints: 5 } as unknown as Navigator)).toBe(false);
    // a Mac's Safari has standalone false but no touch
    expect(n.inIosTab({ standalone: false, maxTouchPoints: 0 } as unknown as Navigator)).toBe(false);
    // Chrome and Firefox, on a phone too, have no standalone
    expect(n.inIosTab({ maxTouchPoints: 5 } as unknown as Navigator)).toBe(false);
  });

  it("Allow notifications in Safari's tab doesn't ask: the state is install, which opens S5", async () => {
    const n = await load();
    browser({ standalone: false, maxTouchPoints: 5 });
    expect(await n.pushState()).toBe("install");
    expect(log).toEqual([]);
  });

  it("Send a test notification: GA-321's text, shown by the worker, opening Settings", async () => {
    const n = await load();
    await n.testNotification();
    expect(notifications).toEqual([{ title: "Hersir: notifications work on this phone.", options: { tag: "hersir-test", icon: "/icon-192.png", data: { url: "#/settings", host: null } } }]);
  });

  it("at the start with notifications on, the subscription goes to Hersir Cloud again; with them off, nothing", async () => {
    const n = await load();
    await n.resubscribe(device());
    expect(log).toEqual([]);
    permission = "granted";
    sub = newSub();
    await n.resubscribe(device());
    expect(log).toEqual([`PUT /devices/me/push ${JSON.stringify(SUB_JSON)}`]);
    // a Hersir Cloud that can't be reached: quietly
    cloudAnswer = () => 500;
    await expect(n.resubscribe(device())).resolves.toBeUndefined();
  });

  it("persistent storage is asked after pairing unless it is already granted", async () => {
    const n = await load();
    n.keepStorage();
    await vi.waitFor(() => expect(log).toEqual(["persist"]));
    log = [];
    persisted = true;
    n.keepStorage();
    await new Promise((r) => setTimeout(r, 5));
    expect(log).toEqual([]);
  });

  it("the worker is registered at /sw.js with the whole PWA as its scope", async () => {
    const n = await load();
    n.registerWorker();
    expect(log).toEqual(['register /sw.js {"scope":"/"}']);
    expect(n.vapidKey(VAPID)).toEqual(VAPID_BYTES);
  });
});
