// GA-400 QA: the phone's side of notifications, and installing, with the fixture's phone (paired with PC):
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
// - Safari on an iPhone outside the Home Screen (navigator.standalone false, faked in both browsers): S5 at the start until
//   Not now, again from Allow notifications; not in the Home Screen app. S5, S6 and S7 are photographed at 375 and 430 px,
//   dark and light, into the results folder.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { randomBytes, webcrypto } from "node:crypto";
import { expect, test, type APIRequestContext, type BrowserContext, type Page } from "@playwright/test";
import { CONTROL, FIXTURE_FILE, VAPID_PUBLIC_KEY } from "../../playwright.config";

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
test.beforeEach(async ({ page, context, browserName, baseURL }) => {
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
    await expect(page.getByText("Ask the Chief on PC. @ names a project")).toBeVisible({ timeout: 45_000 });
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

// ---- S5 Add to Home Screen, and the pictures of S5 to S7 ----

/** Safari on an iPhone: navigator.standalone (false in a tab, true from the Home Screen) and touch. */
async function iphone(page: Page, standalone: boolean) {
  await page.addInitScript((s) => {
    Object.defineProperty(Navigator.prototype, "standalone", { get: () => s, configurable: true });
    Object.defineProperty(Navigator.prototype, "maxTouchPoints", { get: () => 5, configurable: true });
  }, standalone);
}

const S5 = [
  "Add Hersir to your Home Screen",
  "On iPhone, Hersir can notify you only when it opens from your Home Screen. It takes three taps.",
  "Tap Share in Safari's toolbar.",
  "Choose Add to Home Screen, then Add.",
  "Open Hersir from your Home Screen, then allow notifications in its Settings.",
];

test.describe("Add to Home Screen (S5)", () => {
  test.use({ viewport: SIZES[0], isMobile: true, hasTouch: true, deviceScaleFactor: 2 });
  test.skip(({ browserName }) => browserName === "firefox");

  test("Safari's tab: S5 at the start with GA-321's words, until Not now in this tab; Allow notifications opens it again", async ({ page }) => {
    await iphone(page, false);
    await page.goto("/");
    await expect(page.getByRole("heading", { name: S5[0], exact: true })).toBeVisible({ timeout: 45_000 });
    for (const t of S5.slice(1)) await expect(page.getByText(t, { exact: true })).toBeVisible();
    const notNow = page.getByRole("button", { name: "Not now", exact: true });
    await expect(notNow).toBeVisible();
    await expect(page.locator(".composer-editor")).toHaveCount(0);
    const nb = await notNow.boundingBox();
    expect(nb!.height).toBeGreaterThanOrEqual(44);
    await notNow.tap();
    await expect(page.getByRole("heading", { name: S5[0], exact: true })).toHaveCount(0);
    await expect(page.locator(".web-app.phone .phone-top")).toBeVisible({ timeout: 45_000 });
    // the same tab again: no S5
    await page.reload();
    await expect(page.locator(".web-app.phone .phone-top")).toBeVisible({ timeout: 45_000 });
    await expect(page.getByRole("heading", { name: S5[0], exact: true })).toHaveCount(0);
    // Settings' Allow notifications says so in Safari's tab: S5
    await page.goto("/#/settings");
    const allow = page.getByRole("button", { name: "Allow notifications", exact: true });
    await expect(allow).toBeEnabled({ timeout: 30_000 });
    await allow.tap();
    await expect(page.getByRole("heading", { name: S5[0], exact: true })).toBeVisible();
  });

  test("a new tab shows S5 again; the Home Screen app never does", async ({ browser, baseURL }) => {
    for (const standalone of [false, true]) {
      const ctx = await browser.newContext({ viewport: SIZES[0], isMobile: true, hasTouch: true });
      const p = await ctx.newPage();
      await iphone(p, standalone);
      await p.goto(new URL("/", baseURL).href);
      if (standalone) {
        await expect(p.locator(".web-app.phone .phone-top")).toBeVisible({ timeout: 45_000 });
        await expect(p.getByRole("heading", { name: S5[0], exact: true })).toHaveCount(0);
      } else {
        await expect(p.getByRole("heading", { name: S5[0], exact: true })).toBeVisible({ timeout: 45_000 });
      }
      await ctx.close();
    }
  });

});

test.describe("S5 to S7, photographed", () => {
  test.use({ viewport: SIZES[0], isMobile: true, hasTouch: true, deviceScaleFactor: 2 });
  test.skip(({ browserName }) => browserName !== "chromium", "once is enough; S7 needs the faked push service");

  test("pictures of S5, S6 and S7 at 375 and 430 px, dark and light (for the comparison with GA-321)", async ({ page, context }) => {
    await fakePushService(page);
    await iphone(page, false);
    await page.goto("/");
    await expect(page.getByRole("heading", { name: S5[0], exact: true })).toBeVisible({ timeout: 45_000 });
    const dir = test.info().outputPath();
    const shoot = async (name: string) => {
      for (const size of SIZES) for (const theme of ["dark", "light"] as const) {
        await page.setViewportSize(size);
        await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
        await page.waitForTimeout(150);
        await page.screenshot({ path: join(dir, `${name}-${size.width}-${theme}.png`) });
      }
    };
    await shoot("S5");
    await page.getByRole("button", { name: "Not now", exact: true }).tap();
    await page.goto("/#/settings");
    // S6 outside Safari's tab: the Home Screen app
    await page.addInitScript(() => { Object.defineProperty(Navigator.prototype, "standalone", { get: () => true, configurable: true }); });
    await page.reload();
    await context.grantPermissions(["notifications"], { origin: origin(page) });
    const allow = page.getByRole("button", { name: "Allow notifications", exact: true });
    await expect(allow).toBeEnabled({ timeout: 30_000 });
    await shoot("S6");
    await allow.tap();
    await expect(page.getByText("Notifications are on for this phone.", { exact: true })).toBeVisible({ timeout: 30_000 });
    await shoot("S7");
    await page.getByRole("button", { name: "Turn off notifications", exact: true }).tap();
    await expect(allow).toBeVisible({ timeout: 30_000 });
    test.info().annotations.push({ type: "pictures", description: dir });
  });
});
