// The PWA's service worker (GA-400; research 3.14): `/sw.js`, built on its own as one classic script by vite.config.ts
// (web mode), with the build's files as `__HERSIR_SHELL__`.
//
// - **The app shell**: at install it keeps the build's page and files in a cache of their own for that build; a page
//   opened without network comes from it, and the PWA says No connection (S8). The page itself is asked of the network
//   first, so a new build shows as soon as it is out; the hashed files come from the cache. Nothing from another origin
//   (Hersir Cloud, Reverb, R2) passes through it. The dev server's worker (`npm run web`) keeps no shell. HT-173: nor does
//   `/callback`, the way back from signing in: the browser asks the network for it as it is.
// - **A push** (push.ts): the computer's sealed body, opened with this device's key from IndexedDB, and always a
//   notification: the computer's title and body (GA-321's frame N), or the fallback when it can't be opened.
// - **A tap** on one focuses the PWA and opens its chat on that computer, or opens the PWA there.
// - **A new subscription** from the push service is sent to Hersir Cloud (`PUT /devices/me/push`).
import { loadDevice } from "./device";
import { openAddress, openFrom, safeUrl, sealedOf, shownOf, type Shown } from "./push";

// the service worker's own types: the project's TypeScript knows the page's (DOM), not a worker's
type Extendable = Event & { waitUntil(p: Promise<unknown>): void };
type FetchEv = Extendable & { request: Request; respondWith(r: Response | Promise<Response>): void };
type PushEv = Extendable & { data: { arrayBuffer(): ArrayBuffer } | null };
type ClickEv = Extendable & { notification: Notification };
type SubscriptionChangeEv = Extendable & { oldSubscription?: PushSubscription | null; newSubscription?: PushSubscription | null };
type WindowClient = { url: string; focus(): Promise<WindowClient>; postMessage(message: unknown): void };
type Worker = {
  registration: ServiceWorkerRegistration;
  location: Location;
  clients: {
    matchAll(o: { type: "window"; includeUncontrolled: boolean }): Promise<WindowClient[]>;
    openWindow(url: string): Promise<WindowClient | null>;
    claim(): Promise<void>;
  };
  skipWaiting(): Promise<void>;
  addEventListener(type: "install" | "activate", f: (e: Extendable) => void): void;
  addEventListener(type: "fetch", f: (e: FetchEv) => void): void;
  addEventListener(type: "push", f: (e: PushEv) => void): void;
  addEventListener(type: "notificationclick", f: (e: ClickEv) => void): void;
  addEventListener(type: "pushsubscriptionchange", f: (e: SubscriptionChangeEv) => void): void;
};

declare const __HERSIR_SHELL__: string[];
declare const __HERSIR_SHELL_VERSION__: string;
declare const __HERSIR_VAPID__: string;

const sw = self as unknown as Worker;
/** The build's page (`/`) and files; none from the dev server. */
const SHELL: string[] = typeof __HERSIR_SHELL__ !== "undefined" ? __HERSIR_SHELL__ : [];
const SHELL_SET = new Set(SHELL);
const PREFIX = "hersir-shell-";
const CACHE = `${PREFIX}${typeof __HERSIR_SHELL_VERSION__ !== "undefined" ? __HERSIR_SHELL_VERSION__ : "dev"}`;
const VAPID: string = typeof __HERSIR_VAPID__ !== "undefined" ? __HERSIR_VAPID__ : "";
/** The page's message for a tap on a notification while it is open (main.ts). */
const OPEN = "hersir-open";

// ---- the app shell ----

sw.addEventListener("install", (e) => {
  e.waitUntil((async () => {
    if (SHELL.length) {
      const cache = await caches.open(CACHE);
      // each file fresh from the network, never from the browser's HTTP cache, so the shell is one build's; a file that
      // doesn't come costs only the shell, never the pushes
      await Promise.all(SHELL.map((f) => cache.add(new Request(f, { cache: "reload" })).catch(() => {})));
    }
    await sw.skipWaiting();
  })());
});

sw.addEventListener("activate", (e) => {
  e.waitUntil((async () => {
    for (const name of await caches.keys()) if (name.startsWith(PREFIX) && name !== CACHE) await caches.delete(name);
    await sw.clients.claim();
  })());
});

/** HT-173: the way back from Hersir Cloud's sign-in (`/callback?code=…&state=…` or `?error=…`). */
const CALLBACK = /^\/callback\/*$/;

sw.addEventListener("fetch", (e) => {
  const req = e.request;
  if (!SHELL.length || req.method !== "GET") return;
  const url = new URL(req.url);
  // HT-173: another origin (Hersir Cloud's sign-in and its authorize request among them) is never answered here
  if (url.origin !== sw.location.origin) return;
  if (req.mode === "navigate") {
    // HT-173: back from signing in goes to the network as it came, never from the cache and never rewritten
    if (CALLBACK.test(url.pathname)) return;
    // the network's page first; without network the shell's (/ and /pair are the same page)
    e.respondWith(fetch(req).catch(async () => (await caches.match("/", { cacheName: CACHE })) ?? Response.error()));
    return;
  }
  if (SHELL_SET.has(url.pathname)) {
    e.respondWith((async () => (await caches.match(url.pathname, { cacheName: CACHE })) ?? fetch(req))());
  }
});

// ---- pushes ----

/** What a push shows: the computer's text when it opens, else the fallback; never nothing. */
async function shownFor(data: PushEv["data"]): Promise<Shown> {
  let device: Awaited<ReturnType<typeof loadDevice>> = null;
  try { device = await loadDevice(); } catch { /* storage that can't be read: the fallback */ }
  try {
    const sealed = data ? sealedOf(data.arrayBuffer()) : null;
    const opened = device && sealed ? await openFrom(device, sealed) : null;
    return shownOf(opened, device?.hosts ?? []);
  } catch {
    return shownOf(null, device?.hosts ?? []);
  }
}

sw.addEventListener("push", (e) => {
  e.waitUntil((async () => {
    const shown = await shownFor(e.data);
    await sw.registration.showNotification(shown.title, { ...shown.options, icon: "/icon-192.png" });
  })());
});

sw.addEventListener("notificationclick", (e) => {
  e.notification.close();
  const data = (e.notification.data ?? null) as { url?: unknown; host?: unknown } | null;
  e.waitUntil((async () => {
    const open = await sw.clients.matchAll({ type: "window", includeUncontrolled: true });
    const win = open.find((w) => new URL(w.url).origin === sw.location.origin);
    if (win) {
      // the PWA is open: it switches to that computer and opens the chat itself, without loading again
      win.postMessage({ type: OPEN, host: typeof data?.host === "string" ? data.host : null, url: safeUrl(typeof data?.url === "string" ? data.url : null) });
      await win.focus().catch(() => {});
      return;
    }
    await sw.clients.openWindow(openAddress(sw.registration.scope, data));
  })());
});

/** base64url → bytes (a VAPID public key). */
function keyBytes(b64url: string): Uint8Array<ArrayBuffer> {
  const s = atob(b64url.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((b64url.length + 3) % 4));
  const out = new Uint8Array(new ArrayBuffer(s.length));
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

sw.addEventListener("pushsubscriptionchange", (e) => {
  e.waitUntil((async () => {
    const key = e.oldSubscription?.options.applicationServerKey ?? (VAPID ? keyBytes(VAPID) : null);
    const sub = e.newSubscription ?? (key ? await sw.registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key }) : null);
    const d = await loadDevice();
    if (!sub || !d) return;
    await fetch(`${d.server}/api/v1/devices/me/push`, {
      method: "PUT",
      headers: { Authorization: `Bearer ${d.token}`, Accept: "application/json", "Content-Type": "application/json" },
      body: JSON.stringify(sub.toJSON()),
      credentials: "omit",
      cache: "no-store",
    });
  })().catch(() => {}));
});
