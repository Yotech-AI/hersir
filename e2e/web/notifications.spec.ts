// GA-400 QA: the phone's side of notifications, and installing, with the fixture's phone (a web device of PC's account):
// - the service worker at /sw.js keeps the build's page and files, and the PWA opens without network and says No
//   connection (S8);
// - Chromium: a push sealed for this device (with its key from the fixture, as PC seals one: X25519 with PC's box key,
//   HKDF with hersir-push-1, AES-256-GCM, "HP1"), delivered by CDP's ServiceWorker.deliverPushMessage while the PWA is
//   closed, shows PC's title and body; the address a tap opens shows that chat, and the worker's message to an open PWA
//   (what a tap does then) switches it to that chat; a push it can't open shows GA-321's fallback;
// - Chromium: Allow notifications asks nothing until it is tapped, then subscribes with the build's VAPID key, sends
//   PUT /devices/me/push and turns pushes on on PC (remote_push_set: PC's pushOn); Send a test notification; Turn off
//   sends DELETE /devices/me/push and turns them off on PC. The browser's push service is stood in for (headless
//   Chromium has none): PushManager's subscribe and getSubscription are faked in the page;
// - Chromium: the manifest parses and Chrome finds the PWA installable;
// - HT-154: Safari on an iPhone outside the Home Screen (an iPhone's user agent, navigator.standalone false, faked in both
//   browsers): A1's last line opens I1 before anything is stored, Got it closes it; no line on Android, in a computer's
//   browser or in the Home Screen app; nothing between signing in and the chat; Allow notifications there opens I1;
// - HT-154: N1 (#/settings/notifications) reads PC's switches for this phone (on, on, on, off) and a switch changes PC's
//   at once (web_host's GET /devices pushKinds); Settings' row opens it once notifications are on; Turn off notifications
//   still turns pushes off on PC. A1, I1, S6, S7 and N1 are photographed at 375 and 430 px, dark and light, into the
//   results folder.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { randomBytes, webcrypto } from "node:crypto";
import { expect, test, type APIRequestContext, type BrowserContext, type Page } from "@playwright/test";
import { CONTROL, FIXTURE_FILE, SIGN_IN_PWA, VAPID_PUBLIC_KEY } from "../../playwright.config";
import { noQuestions } from "./computer";

type Fixture = { deviceId: string; boxSecret: string; hosts: { hostId: string; name: string; boxPub: string }[] };
type Shown = { title: string; body: string; tag: string; data: { url?: string; host?: string | null } | null };
type Call = { method: string; path: string; status: number };
type Device = { id: string; pushOn?: boolean };

// Playwright's Chromium headless shell says Notification.permission is denied even when granted, and its worker shows no
// notification: this file runs on Chromium itself, in its new headless mode, which shows them (WebKit stays as it is)
test.use({ channel: [async ({ browserName }, use) => { await use(browserName === "chromium" ? "chromium" : undefined); }, { scope: "worker" }] } as never);

const subtle = webcrypto.subtle;
const SIZES = [{ width: 375, height: 812 }, { width: 430, height: 932 }] as const;
const origin = (page: Page) => new URL(page.url()).origin;

async function control<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.get(`${CONTROL}${path}`);
  expect(r.ok(), `${path}: ${r.status()}`).toBe(true);
  return (await r.json()) as T;
}

/** Every CSP violation and uncaught error of the page, checked after each test (as the other specs). */
const problems = new WeakMap<Page, string[]>();
test.beforeEach(async ({ page, context, browserName, baseURL, request }) => {
  await noQuestions(request);
  // headless Chromium starts with notifications denied, and a page reads the permission once: grant it before any page
  // loads (a phone where you said yes when asked; requestPermission still answers, and is counted, in the tests below)
  if (browserName === "chromium") await context.grantPermissions(["notifications"], { origin: new URL(baseURL!).origin });
  const seen: string[] = [];
  problems.set(page, seen);
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) seen.push(`uncaught: ${e.message}`); });
  await page.exposeFunction("__cspViolation", (v: string) => { seen.push(`CSP: ${v}`); });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => {
      (window as unknown as { __cspViolation(v: string): void }).__cspViolation(`${e.violatedDirective} ${e.blockedURI}`);
    });
  });
});
test.afterEach(async ({ page }) => {
  expect(problems.get(page) ?? [], "no CSP violation and no uncaught error").toEqual([]);
});

/** Opens the web app on the desktop's layout and waits for the Chief's chat on PC. */
async function openChat(page: Page, at = "/") {
  await page.goto(at);
  await expect(page).toHaveURL(/#\/chat/);
  await expect(page.getByText("Ask the Chief on PC. @ names a project")).toBeVisible({ timeout: 45_000 });
}

/** The worker, active: its script's address. */
const workerReady = (page: Page) => page.evaluate(async () => (await navigator.serviceWorker.ready).active?.scriptURL ?? null);

/** HT-10: the Chief asks "Question <word>" in the one chat on PC (web_host's POST /item), an item that waits for you, as a
 *  push about it says: the item's id, and the address a push about it opens (#/chat?item=<id>, HT-7). */
async function askedItem(request: APIRequestContext, word: string): Promise<{ id: string; url: string }> {
  const r = await request.post(`${CONTROL}/item?word=${word}`);
  expect(r.ok(), await r.text()).toBe(true);
  const { id } = (await r.json()) as { id: string };
  return { id, url: `#/chat?item=${id}` };
}

// ---- sealing a push as PC does (GA-399), with the device's own secret: X25519 gives both sides the same ----

const fixture = (): Fixture => JSON.parse(readFileSync(FIXTURE_FILE, "utf8")) as Fixture;
const PKCS8_X25519 = Buffer.from("302e020100300506032b656e04220420", "hex");

async function pushKey(f: Fixture): Promise<CryptoKey> {
  const host = f.hosts[0];
  const secret = await subtle.importKey("pkcs8", Buffer.concat([PKCS8_X25519, Buffer.from(f.boxSecret, "base64")]), { name: "X25519" }, false, ["deriveBits"]);
  const pub = await subtle.importKey("raw", Buffer.from(host.boxPub, "base64"), { name: "X25519" }, true, []);
  const shared = await subtle.deriveBits({ name: "X25519", public: pub } as unknown as EcdhKeyDeriveParams, secret, 256);
  const ikm = await subtle.importKey("raw", shared, "HKDF", false, ["deriveBits"]);
  const info = Buffer.from(`hersir-push-1${host.hostId.toLowerCase()}${f.deviceId.toLowerCase()}`, "utf8");
  const raw = await subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt: new Uint8Array(0), info }, ikm, 256);
  return subtle.importKey("raw", raw, { name: "AES-GCM" }, false, ["encrypt"]);
}

/** "HP1" ‖ nonce ‖ AES-256-GCM(JSON), as base64 text (CDP carries only text; the worker takes it). */
async function sealed(push: Record<string, string>, damage = false): Promise<string> {
  const nonce = randomBytes(12);
  const ct = Buffer.from(await subtle.encrypt({ name: "AES-GCM", iv: nonce }, await pushKey(fixture()), Buffer.from(JSON.stringify(push), "utf8")));
  const body = Buffer.concat([Buffer.from("HP1"), nonce, ct]);
  if (damage) body[body.length - 3] ^= 0x10;
  return body.toString("base64");
}

/** Delivers `data` to the PWA's worker as a push, from `via` (any page of the context, the PWA's or not). */
async function deliver(via: Page, scope: string, data: string) {
  const cdp = await via.context().newCDPSession(via);
  const id = new Promise<string>((resolve) => {
    cdp.on("ServiceWorker.workerRegistrationUpdated", (e: { registrations: { registrationId: string; scopeURL: string; isDeleted: boolean }[] }) => {
      const r = e.registrations.find((x) => x.scopeURL === scope && !x.isDeleted);
      if (r) resolve(r.registrationId);
    });
  });
  await cdp.send("ServiceWorker.enable");
  await cdp.send("ServiceWorker.deliverPushMessage", { origin: new URL(scope).origin, registrationId: await id, data });
  await cdp.detach();
}

/** The notifications the PWA's worker shows now, read from the worker itself. */
async function notifications(context: BrowserContext, scope: string): Promise<Shown[]> {
  const w = context.serviceWorkers().find((x) => x.url().startsWith(scope));
  if (!w) throw new Error("no handle on the worker");
  return w.evaluate(async () => {
    const reg = (self as unknown as { registration: ServiceWorkerRegistration }).registration;
    return (await reg.getNotifications()).map((n) => ({ title: n.title, body: n.body, tag: n.tag, data: n.data }));
  });
}

async function clearNotifications(context: BrowserContext, scope: string) {
  const w = context.serviceWorkers().find((x) => x.url().startsWith(scope));
  await w?.evaluate(async () => {
    const reg = (self as unknown as { registration: ServiceWorkerRegistration }).registration;
    for (const n of await reg.getNotifications()) n.close();
  });
}

// ---- the app shell ----

test("the service worker at /sw.js keeps the build's page and files, and without network the PWA opens and says No connection", async ({ page, context }) => {
  await openChat(page);
  expect(await workerReady(page)).toBe(`${origin(page)}/sw.js`);
  const kept = await page.evaluate(async () => {
    const name = (await caches.keys()).find((k) => k.startsWith("hersir-shell-"));
    if (!name) return null;
    const files = (await (await caches.open(name)).keys()).map((r) => new URL(r.url).pathname);
    const page = [...document.querySelectorAll<HTMLScriptElement | HTMLLinkElement>("script[src], link[rel=stylesheet], link[rel=modulepreload]")]
      .map((e) => new URL("src" in e && e.src ? e.src : (e as HTMLLinkElement).href).pathname);
    return { files, page };
  });
  expect(kept, "a hersir-shell-* cache").not.toBeNull();
  expect(kept!.files).toEqual(expect.arrayContaining(["/", "/manifest.webmanifest", "/icon-192.png", "/icon-512.png", ...kept!.page]));
  expect(kept!.page.length).toBeGreaterThan(0);

  await context.setOffline(true);
  await page.reload();
  await expect(page.getByRole("heading", { name: "No connection", exact: true })).toBeVisible({ timeout: 15_000 });
  await expect(page.getByText("This phone is offline, so Hersir can't reach PC. It tries again as soon as the phone is back online.", { exact: true })).toBeVisible();
  // whether the browser's offline mode reached the worker's own fetches (then the page above came from the shell)
  const w = context.serviceWorkers()[0];
  const workerNet = w ? await w.evaluate(() => fetch(`/manifest.webmanifest?${Math.random()}`, { cache: "no-store" }).then(() => "online", () => "offline")).catch(() => "unknown") : "no worker handle";
  test.info().annotations.push({ type: "worker network while offline", description: workerNet });
  await context.setOffline(false);
});

// ---- pushes (Chromium: CDP delivers them) ----

test.describe("pushes", () => {
  test.skip(({ browserName }) => browserName !== "chromium", "CDP's ServiceWorker.deliverPushMessage is Chromium's");

  test("a push sent while the PWA is closed shows PC's title and body; the address a tap opens shows the one chat at the item it is about", async ({ page, context, request }) => {
    const ready = await control<{ hostId: string }>(request, "/ready");
    const word = randomBytes(6).toString("hex");
    const text = `Question ${word}`;
    const asked = await askedItem(request, word);
    await openChat(page);
    await workerReady(page);
    const scope = `${origin(page)}/`;
    await context.grantPermissions(["notifications"], { origin: origin(page) });
    await clearNotifications(context, scope);

    // the PWA closed: only a blank page left
    const blank = await context.newPage();
    await page.close();
    const push = { kind: "leadAsks", title: `PC: The Chief asks: ${text}`, body: "Question about GA-400", url: asked.url, host: ready.hostId };
    await deliver(blank, scope, await sealed(push));
    await expect.poll(() => notifications(context, scope), { timeout: 15_000 }).toEqual([{
      title: push.title, body: "Question about GA-400", tag: `${ready.hostId}:${asked.url}`, data: { url: asked.url, host: ready.hostId },
    }]);

    // with no PWA open a tap opens /?hersir.host=<PC>#/chat?item=<id> (sw.test.ts): the one chat on PC at that item, with
    // what the Chief asks in it and above the text box what your next message answers
    const tapped = await context.newPage();
    await tapped.goto(`${scope}?hersir.host=${ready.hostId}${asked.url}`);
    await expect(tapped.getByRole("group", { name: "What you answer" })).toContainText(text, { timeout: 45_000 });
    await expect(tapped.getByText(`Shall I go on with ${word}?`)).toBeInViewport({ timeout: 30_000 });
    await expect(tapped.getByText("Ask the Chief on PC. @ names a project")).toBeVisible();
    await expect(tapped.getByText("An earlier chat. Read only.")).toHaveCount(0);
    await expect(tapped).toHaveURL(new RegExp(`#/chat\\?item=${asked.id}$`));
    await tapped.close();
    await blank.close();
  });

  test("a tap while the PWA is open: the worker's message switches it to the one chat at the item the push is about", async ({ page, context, request }) => {
    const ready = await control<{ hostId: string }>(request, "/ready");
    const word = randomBytes(6).toString("hex");
    const asked = await askedItem(request, word);
    await page.goto("/#/chat");
    // what waits is in the sheet above the text box, and your own answer goes in the box
    await expect(page.getByRole("region", { name: `Question ${word}` }).getByText(`Shall I go on with ${word}?`)).toBeVisible({ timeout: 45_000 });
    await expect(page.getByRole("textbox", { name: "Type your own answer" })).toBeVisible();
    await workerReady(page);
    const w = context.serviceWorkers().find((x) => x.url().startsWith(origin(page)));
    expect(w, "the worker").toBeTruthy();
    // what sw.ts's notificationclick does with an open window: its message, from the worker
    await w!.evaluate(async ({ host, url }) => {
      const clients = (self as unknown as { clients: { matchAll(o: object): Promise<{ postMessage(m: unknown): void }[]> } }).clients;
      for (const c of await clients.matchAll({ type: "window", includeUncontrolled: true })) c.postMessage({ type: "hersir-open", host, url });
    }, { host: ready.hostId, url: asked.url });
    await expect(page).toHaveURL(new RegExp(`#/chat\\?item=${asked.id}$`));
    await expect(page.getByRole("group", { name: "What you answer" })).toContainText(`Question ${word}`, { timeout: 30_000 });
    await expect(page.getByText(`Shall I go on with ${word}?`)).toBeVisible({ timeout: 30_000 });
  });

  test("a push it can't open still shows GA-321's fallback: Hersir: something on PC needs you", async ({ page, context, request }) => {
    const ready = await control<{ hostId: string }>(request, "/ready");
    await openChat(page);
    await workerReady(page);
    const scope = `${origin(page)}/`;
    await context.grantPermissions(["notifications"], { origin: origin(page) });
    await clearNotifications(context, scope);
    const blank = await context.newPage();
    await page.close();
    await deliver(blank, scope, await sealed({ kind: "leadAsks", title: "PC: The Chief asks: changed", body: "x", url: "#/chat/1", host: ready.hostId }, true));
    const fallback = { title: "Hersir: something on PC needs you", body: "", tag: "hersir", data: { url: "#/chat", host: null } };
    await expect.poll(() => notifications(context, scope), { timeout: 15_000 }).toEqual([fallback]);
    // text that isn't a sealed push at all: the same one (same tag: it replaces the one before)
    await deliver(blank, scope, "hello");
    await expect.poll(() => notifications(context, scope), { timeout: 15_000 }).toEqual([fallback]);
    await blank.close();
  });

  test("the manifest parses and Chrome finds the PWA installable", async ({ page }) => {
    await openChat(page);
    await workerReady(page);
    const cdp = await page.context().newCDPSession(page);
    const m = await cdp.send("Page.getAppManifest") as { url: string; errors: { message: string; critical: number }[]; data?: string };
    expect(m.url).toBe(`${origin(page)}/manifest.webmanifest`);
    expect(m.errors).toEqual([]);
    const inst = await cdp.send("Page.getInstallabilityErrors") as { installabilityErrors: { errorId: string }[] };
    test.info().annotations.push({ type: "installability errors", description: JSON.stringify(inst.installabilityErrors) });
    // Playwright's contexts are off the record, as an incognito window: that one is the test's, not the PWA's
    expect(inst.installabilityErrors.map((e) => e.errorId).filter((id) => id !== "in-incognito")).toEqual([]);
  });
});

// ---- Allow notifications (S6, S7) ----

/** The browser's push service, stood in for: what was asked and subscribed, in window.__push. */
async function fakePushService(page: Page) {
  await page.addInitScript(() => {
    type Sub = { endpoint: string; toJSON(): unknown; unsubscribe(): Promise<boolean> };
    const state = { asked: 0, keys: [] as string[], unsubscribed: 0, sub: null as Sub | null };
    (window as unknown as { __push: typeof state }).__push = state;
    const ask = Notification.requestPermission.bind(Notification);
    Notification.requestPermission = ((...a: unknown[]) => { state.asked++; return (ask as (...x: unknown[]) => Promise<NotificationPermission>)(...a); }) as typeof Notification.requestPermission;
    PushManager.prototype.getSubscription = async function () { return state.sub as unknown as PushSubscription; };
    PushManager.prototype.subscribe = async function (o?: PushSubscriptionOptionsInit) {
      const key = new Uint8Array(o!.applicationServerKey as ArrayBuffer);
      state.keys.push(btoa(String.fromCharCode(...key)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, ""));
      // keys of the sizes a push service gives (Hersir Cloud checks them): p256dh 65 bytes, auth 16, in base64url
      const b64url = (n: number) => btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(n)))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
      const keys = { p256dh: b64url(65), auth: b64url(16) };
      state.sub = {
        endpoint: "https://push.example/ga-400-qa",
        toJSON() { return { endpoint: this.endpoint, expirationTime: null, keys }; },
        async unsubscribe() { state.unsubscribed++; state.sub = null; return true; },
      };
      return state.sub as unknown as PushSubscription;
    };
  });
}
const pushLog = (page: Page) => page.evaluate(() => {
  const s = (window as unknown as { __push: { asked: number; keys: string[]; unsubscribed: number; sub: unknown } }).__push;
  return { asked: s.asked, keys: s.keys, unsubscribed: s.unsubscribed, subscribed: !!s.sub };
});
const pushOnPc = async (request: APIRequestContext, deviceId: string) =>
  (await control<Device[]>(request, "/devices")).find((d) => d.id === deviceId)?.pushOn ?? null;
const cloudCalls = async (request: APIRequestContext, method: string) =>
  (await control<Call[]>(request, "/calls")).filter((c) => c.method === method && c.path.endsWith("/devices/me/push"));

test.describe("Allow notifications", () => {
  test.skip(({ browserName }) => browserName !== "chromium", "Playwright's WebKit has no Web Push");

  test("asks nothing until tapped; then subscribes, PUT /devices/me/push and pushes on on PC; Turn off removes both", async ({ page, context, request }) => {
    const ready = await control<{ deviceId: string }>(request, "/ready");
    await fakePushService(page);
    await openChat(page);
    await context.grantPermissions(["notifications"], { origin: origin(page) });
    const puts = (await cloudCalls(request, "PUT")).length;
    const deletes = (await cloudCalls(request, "DELETE")).length;
    expect(await pushOnPc(request, ready.deviceId)).toBe(false);

    await page.goto("/#/settings");
    const allow = page.getByRole("button", { name: "Allow notifications", exact: true });
    await expect(allow).toBeEnabled({ timeout: 30_000 });
    await expect(page.getByText("Hersir tells you when something needs you on PC, also while this app is closed. Each computer sends its own, sealed so only this phone can read them.", { exact: true })).toBeVisible();
    // without a tap: no question, no subscription, nothing to Hersir Cloud or PC
    await page.waitForTimeout(1_000);
    expect(await pushLog(page)).toEqual({ asked: 0, keys: [], unsubscribed: 0, subscribed: false });
    expect((await cloudCalls(request, "PUT")).length).toBe(puts);

    await allow.click();
    await expect(page.getByText("Notifications are on for this phone.", { exact: true })).toBeVisible({ timeout: 30_000 });
    expect(await pushLog(page)).toEqual({ asked: 1, keys: [VAPID_PUBLIC_KEY], unsubscribed: 0, subscribed: true });
    const put = (await cloudCalls(request, "PUT")).slice(puts);
    expect(put.length).toBe(1);
    expect(put[0].status).toBeLessThan(300);
    await expect.poll(() => pushOnPc(request, ready.deviceId), { timeout: 15_000 }).toBe(true);

    // S7: Send a test notification, from the worker
    const scope = `${origin(page)}/`;
    await clearNotifications(context, scope);
    await page.getByRole("button", { name: "Send a test notification", exact: true }).click();
    await expect.poll(async () => (await notifications(context, scope)).map((n) => n.title), { timeout: 15_000 }).toEqual(["Hersir: notifications work on this phone."]);

    await page.getByRole("button", { name: "Turn off notifications", exact: true }).click();
    await expect(allow).toBeVisible({ timeout: 30_000 });
    expect((await pushLog(page)).unsubscribed).toBe(1);
    const del = (await cloudCalls(request, "DELETE")).slice(deletes);
    expect(del.length).toBe(1);
    expect(del[0].status).toBeLessThan(300);
    await expect.poll(() => pushOnPc(request, ready.deviceId), { timeout: 15_000 }).toBe(false);
  });
});

// ---- HT-154: I1 Add to Home Screen (from A1's last line, and Allow notifications), N1, and their pictures ----

/** Safari on an iPhone: navigator.standalone (false in a tab, true from the Home Screen) and touch. */
async function iphone(page: Page, standalone: boolean) {
  await page.addInitScript((s) => {
    Object.defineProperty(Navigator.prototype, "standalone", { get: () => s, configurable: true });
    Object.defineProperty(Navigator.prototype, "maxTouchPoints", { get: () => 5, configurable: true });
  }, standalone);
}

const IPHONE_SAFARI = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
const ANDROID_CHROME = "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
const A1_TITLE = "Hersir on your phone";
/** HT-172: A1's first step in Safari on an iPhone outside the Home Screen (HT-154 had "On iPhone, add Hersir to your Home
 *  Screen first." as its last line), and the line over the two ways in, the second choice there. */
const A1_FIRST = "Add Hersir to your Home Screen first. Signing in here doesn't carry over to it.";
const A1_ANYWAY = "Sign in here anyway";
const I1 = {
  title: "Add Hersir to your Home Screen",
  why: "On iPhone, notifications only come to Hersir on the Home Screen.",
  steps: ["Tap Share in Safari's bar", "Tap Add to Home Screen", "Open Hersir there and sign in"],
};
const N1 = {
  label: "Tell me on this phone when",
  kinds: ["The Chief asks something", "An agent asks to run something", "A card is ready for review", "A run failed"],
  foot: "PC sends these. Each computer has its own switches.",
};

/** What the sign-in PWA keeps: the names of its IndexedDB databases and how many keys its storage has (nothing before
 *  you sign in). */
const storedNothing = (page: Page) => page.evaluate(async () => {
  const dbs = typeof indexedDB.databases === "function" ? (await indexedDB.databases()).map((d) => d.name) : [];
  let device = false;
  if (dbs.includes("hersir")) {
    device = await new Promise<boolean>((resolve) => {
      const r = indexedDB.open("hersir");
      r.onsuccess = () => {
        const db = r.result;
        if (!db.objectStoreNames.contains("token")) { db.close(); resolve(false); return; }
        const g = db.transaction("token").objectStore("token").get("device");
        g.onsuccess = () => { db.close(); resolve(!!g.result); };
        g.onerror = () => { db.close(); resolve(false); };
      };
      r.onerror = () => resolve(false);
    });
  }
  return { device, local: localStorage.length };
});

test.describe("I1 Add to Home Screen, from A1's first step", () => {
  test.use({ viewport: SIZES[0], isMobile: true, hasTouch: true, deviceScaleFactor: 2, userAgent: IPHONE_SAFARI });
  test.skip(({ browserName }) => browserName === "firefox");

  test("Safari's tab on an iPhone: A1's first step is the Home Screen, signing in here the second choice; Show me how opens I1 before anything is stored, Got it closes it", async ({ page }) => {
    await iphone(page, false);
    await page.goto(SIGN_IN_PWA);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
    const before = await storedNothing(page);
    expect(before.device).toBe(false);
    await expect(page.getByText(A1_FIRST, { exact: true })).toBeVisible();
    // HT-172: the order on screen: title, text, the first step and Show me how, then Sign in here anyway over the two ways
    const main = page.locator("main");
    const order = await main.evaluate((m) => (m as HTMLElement).innerText.split("\n").map((l) => l.trim()).filter(Boolean));
    expect(order.slice(order.indexOf(A1_TITLE))).toEqual([A1_TITLE, "Chat with the Chief on your computer and answer what waits for you, from anywhere.",
      A1_FIRST, "Show me how", A1_ANYWAY, "Continue with Google", "Continue with email", "Use the account your computer signs in with."]);
    const how = page.getByRole("button", { name: "Show me how", exact: true });
    await expect(how).toBeVisible();
    await expect(how).toHaveClass(/\bprimary\b/);
    // Show me how is above Sign in here anyway, which is above the two ways in
    const y = async (l: ReturnType<Page["getByText"]>) => (await l.boundingBox())!.y;
    expect(await y(how)).toBeLessThan(await y(page.getByText(A1_ANYWAY, { exact: true })));
    expect(await y(page.getByText(A1_ANYWAY, { exact: true }))).toBeLessThan(await y(page.getByRole("button", { name: "Continue with Google", exact: true })));
    await how.tap();
    const sheet = page.getByRole("dialog", { name: I1.title });
    await expect(sheet).toBeVisible();
    await expect(sheet.getByText(I1.why, { exact: true })).toBeVisible();
    await expect(sheet.locator("ol li")).toHaveText(I1.steps);
    await expect(sheet.locator("ol li svg")).toHaveCount(3);
    const ok = sheet.getByRole("button", { name: "Got it", exact: true });
    await expect(ok).toBeFocused();
    expect((await ok.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    // nothing was stored by opening it, and A1 is still under it
    expect(await storedNothing(page)).toEqual(before);
    await ok.tap();
    await expect(sheet).toHaveCount(0);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible();
    await expect(page.locator(".web-ways button")).toHaveText(["Continue with Google", "Continue with email"]);
    // Escape closes it too
    await how.tap();
    await expect(sheet).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
  });

  test("no first step and no Sign in here anyway on Android, in a computer's browser, or in the Home Screen app", async ({ browser }) => {
    const cases = [
      { name: "the Home Screen app", ua: IPHONE_SAFARI, mobile: true, standalone: true as boolean | null },
      { name: "Android", ua: ANDROID_CHROME, mobile: true, standalone: null },
      { name: "a computer's browser", ua: undefined, mobile: false, standalone: null },
    ];
    for (const c of cases) {
      const ctx = await browser.newContext({ viewport: c.mobile ? SIZES[0] : { width: 1280, height: 800 }, isMobile: c.mobile, hasTouch: c.mobile,
        ...(c.ua ? { userAgent: c.ua } : {}) });
      const p = await ctx.newPage();
      if (c.standalone !== null) await iphone(p, c.standalone);
      else if (c.mobile) await p.addInitScript(() => { Object.defineProperty(Navigator.prototype, "maxTouchPoints", { get: () => 5, configurable: true }); });
      await p.goto(SIGN_IN_PWA);
      await expect(p.getByRole("heading", { name: A1_TITLE, exact: true }), c.name).toBeVisible({ timeout: 45_000 });
      await expect(p.locator(".web-ways button"), c.name).toHaveText(["Continue with Google", "Continue with email"]);
      await expect(p.getByText(A1_FIRST), c.name).toHaveCount(0);
      await expect(p.getByText(A1_ANYWAY), c.name).toHaveCount(0);
      await expect(p.getByRole("button", { name: "Show me how" }), c.name).toHaveCount(0);
      await ctx.close();
    }
  });

  test("the signed-in phone in Safari's tab opens the chat with nothing between; Allow notifications there opens I1", async ({ page }) => {
    await iphone(page, false);
    await page.goto("/");
    await expect(page.locator(".web-app.phone .phone-top")).toBeVisible({ timeout: 45_000 });
    await expect(page.getByRole("heading", { name: I1.title, exact: true })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Not now" })).toHaveCount(0);
    await page.goto("/#/settings");
    const allow = page.getByRole("button", { name: "Allow notifications", exact: true });
    await expect(allow).toBeEnabled({ timeout: 30_000 });
    await allow.tap();
    const sheet = page.getByRole("dialog", { name: I1.title });
    await expect(sheet).toBeVisible();
    await expect(sheet.locator("ol li")).toHaveText(I1.steps);
    await sheet.getByRole("button", { name: "Got it", exact: true }).tap();
    await expect(sheet).toHaveCount(0);
    await expect(allow).toBeVisible();
  });
});

const pushKindsOnPc = async (request: APIRequestContext, deviceId: string) =>
  (await control<(Device & { pushKinds?: Record<string, boolean> })[]>(request, "/devices")).find((d) => d.id === deviceId)?.pushKinds ?? null;

test.describe("N1, Settings → Notifications", () => {
  test.use({ viewport: SIZES[0], isMobile: true, hasTouch: true });
  test.skip(({ browserName }) => browserName === "firefox");

  test("Tell me on this phone when, four switches on, on, on, off from PC, the footnote; a switch changes PC's for this phone at once", async ({ page, request }) => {
    const ready = await control<{ deviceId: string }>(request, "/ready");
    expect(await pushKindsOnPc(request, ready.deviceId)).toEqual({ chief: true, agentAsks: true, review: true, runFailed: false });
    await page.goto("/");
    await expect(page.locator(".web-app.phone .phone-top")).toBeVisible({ timeout: 45_000 });
    await page.goto("/#/settings/notifications");
    await expect(page.locator(".phone-top")).toContainText("Notifications");
    await expect(page.getByRole("heading", { name: N1.label, exact: true })).toBeVisible({ timeout: 30_000 });
    const switches = page.getByRole("switch");
    await expect(switches).toHaveCount(4);
    for (const [i, name] of N1.kinds.entries()) await expect(page.locator(".web-switch-row").nth(i)).toHaveText(name);
    const checked = () => switches.evaluateAll((els) => els.map((e) => (e as HTMLInputElement).checked));
    expect(await checked()).toEqual([true, true, true, false]);
    await expect(page.getByText(N1.foot, { exact: true })).toBeVisible();
    // one change at a time: a switch, then PC's answer, before the next
    const flip = async (name: string) => {
      await page.getByRole("switch", { name }).tap();
      await expect(page.locator(".web-switches[aria-busy]")).toHaveCount(0, { timeout: 15_000 });
    };

    // A run failed on: PC has it for this phone at once, the others as they were
    await flip("A run failed");
    await expect.poll(() => pushKindsOnPc(request, ready.deviceId), { timeout: 15_000 }).toEqual({ chief: true, agentAsks: true, review: true, runFailed: true });
    // The Chief asks something off
    await flip("The Chief asks something");
    await expect.poll(() => pushKindsOnPc(request, ready.deviceId), { timeout: 15_000 }).toEqual({ chief: false, agentAsks: true, review: true, runFailed: true });
    // read from PC again on a new visit
    await page.reload();
    await expect(page.getByRole("heading", { name: N1.label, exact: true })).toBeVisible({ timeout: 45_000 });
    await expect.poll(checked, { timeout: 30_000 }).toEqual([false, true, true, true]);

    // back as they were, for the next test; Back goes to Settings
    await flip("A run failed");
    await expect.poll(() => pushKindsOnPc(request, ready.deviceId), { timeout: 15_000 }).toEqual({ chief: false, agentAsks: true, review: true, runFailed: false });
    await flip("The Chief asks something");
    await expect.poll(() => pushKindsOnPc(request, ready.deviceId), { timeout: 15_000 }).toEqual({ chief: true, agentAsks: true, review: true, runFailed: false });
    await page.locator(".phone-top").getByRole("button", { name: "Back" }).tap();
    await expect(page).toHaveURL(/#\/settings$/);
  });

  test("once notifications are on, Settings has the row that opens N1; Turn off notifications still turns PC's off", async ({ page, context, request, browserName }) => {
    test.skip(browserName !== "chromium", "Playwright's WebKit has no Web Push");
    const ready = await control<{ deviceId: string }>(request, "/ready");
    await fakePushService(page);
    await page.goto("/");
    await expect(page.locator(".web-app.phone .phone-top")).toBeVisible({ timeout: 45_000 });
    await page.goto("/#/settings");
    await context.grantPermissions(["notifications"], { origin: origin(page) });
    const allow = page.getByRole("button", { name: "Allow notifications", exact: true });
    await expect(allow).toBeEnabled({ timeout: 30_000 });
    await expect(page.getByText("Choose what PC sends this phone")).toHaveCount(0);
    await allow.tap();
    await expect(page.getByText("Notifications are on for this phone.", { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => pushOnPc(request, ready.deviceId), { timeout: 15_000 }).toBe(true);
    await page.getByRole("link", { name: "Choose what PC sends this phone" }).tap();
    await expect(page).toHaveURL(/#\/settings\/notifications$/);
    await expect(page.getByRole("heading", { name: N1.label, exact: true })).toBeVisible({ timeout: 30_000 });
    await page.locator(".phone-top").getByRole("button", { name: "Back" }).tap();
    await page.getByRole("button", { name: "Turn off notifications", exact: true }).tap();
    await expect(allow).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => pushOnPc(request, ready.deviceId), { timeout: 15_000 }).toBe(false);
    // the switches per kind stay as they were
    expect(await pushKindsOnPc(request, ready.deviceId)).toEqual({ chief: true, agentAsks: true, review: true, runFailed: false });
  });
});

test.describe("I1, N1, S6 and S7, photographed", () => {
  test.use({ viewport: SIZES[0], isMobile: true, hasTouch: true, deviceScaleFactor: 2, userAgent: IPHONE_SAFARI });
  test.skip(({ browserName }) => browserName !== "chromium", "once is enough; S7 needs the faked push service");

  test("pictures of I1 (on A1), N1, S6 and S7 at 375 and 430 px, dark and light", async ({ page, context }) => {
    const dir = test.info().outputPath();
    const shoot = async (name: string) => {
      for (const size of SIZES) for (const theme of ["dark", "light"] as const) {
        await page.setViewportSize(size);
        await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
        await page.waitForTimeout(300);
        await page.screenshot({ path: join(dir, `${name}-${size.width}-${theme}.png`) });
      }
    };
    await fakePushService(page);
    await iphone(page, false);
    await page.goto(SIGN_IN_PWA);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
    await shoot("A1");
    await page.getByRole("button", { name: "Show me how", exact: true }).tap();
    await expect(page.getByRole("dialog", { name: I1.title })).toBeVisible();
    await shoot("I1");
    // S6, S7 and N1 in the Home Screen app
    await page.addInitScript(() => { Object.defineProperty(Navigator.prototype, "standalone", { get: () => true, configurable: true }); });
    await page.goto("/#/settings");
    await context.grantPermissions(["notifications"], { origin: origin(page) });
    const allow = page.getByRole("button", { name: "Allow notifications", exact: true });
    await expect(allow).toBeEnabled({ timeout: 45_000 });
    await shoot("S6");
    await allow.tap();
    await expect(page.getByText("Notifications are on for this phone.", { exact: true })).toBeVisible({ timeout: 30_000 });
    await shoot("S7");
    await page.getByRole("link", { name: "Choose what PC sends this phone" }).tap();
    await expect(page.getByRole("switch")).toHaveCount(4, { timeout: 30_000 });
    await shoot("N1");
    await page.locator(".phone-top").getByRole("button", { name: "Back" }).tap();
    await page.getByRole("button", { name: "Turn off notifications", exact: true }).tap();
    await expect(allow).toBeVisible({ timeout: 30_000 });
    test.info().annotations.push({ type: "pictures", description: dir });
  });
});
