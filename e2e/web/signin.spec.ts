// The PWA signs in to Hersir Cloud (GA-397), end to end in Chromium and WebKit: the web app built with no fixture
// (SIGN_IN_PWA, playwright.config.ts's third server) signs in to the fake Hersir Cloud as its test client hersir-web-test,
// on the fake's own pages (email and password, then the authenticator's code), and registers as a web device. HT-178:
// signed in means connected: PC, the harness's Hersir and the account's one computer, is there at once, with nothing to
// pick or pair (connected.spec.ts has the card's criteria with two computers, at a computer's size). PC removing this
// phone, or the account page doing so, signs it out (web_host's control port: `POST /remove`, `/revoke`). Each test is a
// new browser context, so a phone that has never signed in.
//
// "MacBook" is a second computer of the account that only the spec plays (computer.ts): it signs in on the fake as a
// desktop and stays asleep (its Reverb connection never opens), so it is a computer that is off. Each test's MacBooks
// leave the account after it (web_host's `/forget`), so the next test's account has PC as its one computer.
//
// Playwright's WebKit on Linux stores a CryptoKey in IndexedDB but can't read it back, so what needs a reload or reads
// the stored keys runs in Chromium only.
//
// The phone is 375 wide, so the web app shows the phone's frame (GA-398): the one chat of the computer's Chief (#/chat),
// with ☰ and the computer's name with ⌄ in its top bar, and the offline page (P12) and S8 in the phone's island.
import { createHash, randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, test, type APIRequestContext, type BrowserContext, type Page } from "@playwright/test";
import { CLOUD, CONTROL, SIGN_IN_PWA } from "../../playwright.config";
import { Computer, project } from "./computer";

/** HT-149: the phone's text box hint, the same on every computer. */
const HINT = "Message the Chief";

type SignInInfo = { clientId: string; email: string; password: string; code: string; recoveryCode: string };
type Ready = { cloud: string; hostId: string; deviceId: string; fixture: string };
type Sent = { method: string; url: string; headers: Record<string, string>; body: string };
/** What the fake relay passed on (web_host's `GET /relayed`): the channel, the sender and the frame's session and number. */
type Relayed = { channel: string; from: string; data: { s?: unknown; n?: unknown } };

/** An iPhone's Safari, so the phone's name is made from it (HT-148). */
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const PHONE = "iPhone (Safari)";
const ANSWER = "Here is the overview.";
const VERSION = (JSON.parse(readFileSync(new URL("../../package.json", import.meta.url), "utf8")) as { version: string }).version;

// GA-321's texts (design/pwa/README.md), word for word
const A1_TITLE = "Hersir on your phone";
const A1_TEXT = "Chat with the Chief on your computer and answer what waits for you, from anywhere.";
const WRONG_PASSWORD = "That email and password don't match. Check both, or reset your password at cloud.hersir.dev.";
const WRONG_CODE = "That code didn't work. Codes change every 30 seconds: type the new one.";
const REMOVED_FROM_CLOUD = "This device was removed from Hersir Cloud on the account page. Sign in to use it again.";
/** What pairing said (HT-148's P1 to P6, and the QR link's screens): none of it shows again (HT-178). */
const PAIRING = /Pick a computer|Add this phone|asks to add this phone|Add a computer|two numbers|Not this phone|Ask PC again|added this phone|Paired with/;

test.use({ userAgent: IPHONE, viewport: { width: 375, height: 812 } });

async function get<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.get(`${CONTROL}${path}`);
  expect(r.ok(), `GET ${path}: ${r.status()}`).toBe(true);
  return (await r.json()) as T;
}

async function post<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.post(`${CONTROL}${path}`, { timeout: 45_000 });
  expect(r.ok(), `POST ${path}: ${r.status()} ${await r.text()}`).toBe(true);
  return (await r.json()) as T;
}

/** Every request the browser sends, its body too. */
function watch(context: BrowserContext): Sent[] {
  const sent: Sent[] = [];
  context.on("request", (r) => { sent.push({ method: r.method(), url: r.url(), headers: r.headers(), body: r.postData() ?? "" }); });
  return sent;
}
/** Nothing the browser sent to Hersir Cloud was about pairing (HT-178). */
const pairingCalls = (sent: Sent[]) => sent.filter((s) => s.url.startsWith(CLOUD) && /\/pairings?\b/.test(new URL(s.url).pathname)).map((s) => `${s.method} ${s.url}`);

/** The MacBooks this test made, off the account after it. */
const made: Computer[] = [];
/** MacBook, a second computer of the account, asleep: it signed in and isn't online. */
async function asleepMacBook(request: APIRequestContext): Promise<Computer> {
  const c = await Computer.make(request, "MacBook", [project("SITE", "Site")]);
  made.push(c);
  return c;
}

/** Every CSP violation and uncaught error of the page, checked after each test. */
const problems = new WeakMap<Page, string[]>();

test.beforeEach(async ({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  // WebKit now and then reports "ResizeObserver loop completed with undelivered notifications" as an error: harmless, and not
  // the app's (as phone.spec.ts). HT-10: the phone opens on the one chat, whose conversation is measured as it is drawn
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) seen.push(`uncaught: ${e.message}`); });
  await page.exposeFunction("__cspViolation", (v: string) => { seen.push(`CSP: ${v}`); });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => {
      (window as unknown as { __cspViolation(v: string): void }).__cspViolation(`${e.violatedDirective} ${e.blockedURI}`);
    });
    // what main.ts asks once signed in (HT-178)
    const storage = navigator.storage as StorageManager | undefined;
    if (storage?.persist) {
      const real = storage.persist.bind(storage);
      // on the object itself: WebKit ignores a plain assignment over its prototype's method
      Object.defineProperty(storage, "persist", { configurable: true, value: () => { sessionStorage.setItem("test-persist-asked", "1"); return real(); } });
    }
  });
});

test.afterEach(async ({ page, request }) => {
  // the MacBooks this test made leave the account, so PC is its one computer again
  for (const c of made.splice(0)) await c.forget(request);
  expect(problems.get(page) ?? [], "no CSP violation and no uncaught error").toEqual([]);
});

/** A1's Continue with email (or Google's, `via`), then the fake Hersir Cloud's pages: a wrong password and a wrong code
 *  first when `wrong`. Ends back on the PWA. Returns the authorize request's query. `title`: the screen it starts on (A1,
 *  or HT-147's A5 and A6). */
async function signIn(page: Page, request: APIRequestContext, { wrong = false, via = "email", title = A1_TITLE }: { wrong?: boolean; via?: "email" | "google"; title?: string } = {}): Promise<URLSearchParams> {
  const who = await get<SignInInfo>(request, "/signin");
  await expect(page.getByRole("heading", { name: title, exact: true })).toBeVisible({ timeout: 30_000 });
  if (title === A1_TITLE) await expect(page.getByText(A1_TEXT)).toBeVisible();
  // HT-147: Continue with Google first, Continue with email second
  await expect(page.locator(".web-ways button")).toHaveText(["Continue with Google", "Continue with email"]);
  await page.getByRole("button", { name: via === "google" ? "Continue with Google" : "Continue with email", exact: true }).click();
  await page.waitForURL((u) => u.origin === CLOUD);
  const authorize = new URL(page.url());
  await expect(page.getByLabel("Email address")).toBeVisible();
  if (wrong) {
    await page.getByLabel("Email address").fill(who.email);
    await page.getByLabel("Password").fill("not the password");
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(page.getByRole("alert")).toHaveText(WRONG_PASSWORD);
  }
  await page.getByLabel("Email address").fill(who.email);
  await page.getByLabel("Password").fill(who.password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Your authenticator's code" })).toBeVisible();
  await expect(page.getByText(`Type the 6-digit code your authenticator app shows for ${who.email}.`)).toBeVisible();
  if (wrong) {
    await page.getByLabel("Code from your app").fill("000000");
    await page.getByRole("button", { name: "Continue", exact: true }).click();
    await expect(page.getByRole("alert")).toHaveText(WRONG_CODE);
  }
  await page.getByLabel("Code from your app").fill(who.code);
  await page.getByRole("button", { name: "Continue", exact: true }).click();
  await page.waitForURL((u) => u.origin === SIGN_IN_PWA);
  return authorize.searchParams;
}

/** The phone's one chat with `host`'s Chief (HT-10), once it answers: ☰ at the top bar's left and `host`'s name with ⌄ as
 *  its title (HT-146), and the chat's message box (GA-398's P10); no New chat, and nothing of pairing on the way. */
async function chatsOf(page: Page, host = "PC", timeout = 30_000) {
  const top = page.locator(".web-app.phone .phone-top");
  await expect(page.locator(".web-app.phone .composer-editor")).toBeVisible({ timeout });
  await expect(top.getByRole("link", { name: "New chat", exact: true })).toHaveCount(0);
  await expect(top.locator(".phone-title")).toHaveText(host);
  await expect(top.locator(".phone-computer")).toHaveAttribute("aria-label", `${host}. Switch computer`);
  expect(await top.locator(".phone-top-start").evaluate((e) => e.firstElementChild?.getAttribute("aria-label")), "☰ at the top bar's left").toBe("Menu");
  await expect(page.locator(".topbar")).toHaveCount(0);
  await expect(page.locator("body")).not.toContainText(PAIRING);
}

/** HT-146: Switch computer (C10), opened from the top bar's computer name with ⌄; it shows `host` as the current one. */
async function switchComputer(page: Page, host: string) {
  await page.getByRole("button", { name: `${host}. Switch computer`, exact: true }).click();
  // HT-137: the e2e builds turn Teams on (VITE_HERSIR_TEAMS=1), so Switch computer is HT-134's switcher "Switch to"
  const sheet = page.getByRole("dialog", { name: "Switch to" });
  await expect(sheet).toBeVisible();
  await expect(sheet.getByRole("button", { name: new RegExp(`^${host}`) })).toHaveAttribute("aria-current", "true");
  return sheet;
}

/** `text` with Send in the one chat (Enter is a new line on the phone), and the Chief's answer; the address stays #/chat. */
async function messageChief(page: Page, text: string, timeout = 30_000) {
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout });
  await page.locator(".composer-editor .cm-content").click();
  await page.keyboard.type(text);
  await page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout });
  await expect(page.locator(".chat-group").last()).toContainText(ANSWER, { timeout });
  await expect(page).toHaveURL(/#\/chat$/);
}

/** Signs in on A1 and is connected: PC's chat, with nothing to pick or pair. The phone's id. */
async function signedIn(page: Page, request: APIRequestContext): Promise<string> {
  const sent = watch(page.context());
  await page.goto(`${SIGN_IN_PWA}/`);
  await signIn(page, request);
  await chatsOf(page, "PC");
  const regs = registrations(sent);
  expect(regs.length, "the phone registered").toBeGreaterThan(0);
  return regs[regs.length - 1].device_id.toLowerCase();
}

/** The device registrations the browser sent (`POST /api/v1/devices`): their ids and public keys. */
const registrations = (sent: Sent[]) => sent.filter((s) => s.method === "POST" && s.url === `${CLOUD}/api/v1/devices`)
  .map((s) => JSON.parse(s.body) as { device_id: string; box_pub: string; sign_pub: string; name: string });

/** The PWA's IndexedDB `hersir`: what each key is (never its bytes), the token's device and the computers. */
async function stored(page: Page) {
  return page.evaluate(async () => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const r = indexedDB.open("hersir", 1);
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    });
    const read = (store: string, key?: string) => new Promise<unknown>((resolve, reject) => {
      const s = db.transaction(store).objectStore(store);
      const r = key === undefined ? s.getAll() : s.get(key);
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    });
    type Keys = { secret: CryptoKey; pub: ArrayBuffer } | undefined;
    const [box, sign, token, hosts] = await Promise.all([read("keys", "box"), read("keys", "sign"), read("token", "device"), read("hosts")]) as
      [Keys, Keys, { deviceId: string; server: string; account?: { id: string; email: string } } | undefined, { hostId: string; name: string; boxPub: ArrayBuffer }[]];
    db.close();
    const about = async (k: Keys) => k && {
      isCryptoKey: k.secret instanceof CryptoKey, extractable: k.secret.extractable, algorithm: k.secret.algorithm.name, type: k.secret.type,
      pubBytes: k.pub.byteLength, exported: await crypto.subtle.exportKey("pkcs8", k.secret).then(() => "exported", () => "refused"),
    };
    return {
      box: await about(box), sign: await about(sign),
      device: token ? { deviceId: token.deviceId, server: token.server, email: token.account?.email ?? null } : null,
      hosts: hosts.map((h) => ({ hostId: h.hostId, name: h.name, boxPub: h.boxPub.byteLength })),
    };
  });
}

const b64url = (b: Buffer) => b.toString("base64").replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");

test.describe("signing in the phone (GA-397; HT-178: signed in means connected)", () => {
  test("PKCE (S256) and the authenticator's code on Hersir Cloud's pages, a web device with keys made in the browser, and PC's chat opens with nothing to pick or pair", async ({ page, request, browserName }) => {
    test.setTimeout(120_000);
    const sent = watch(page.context());
    const ready = await get<Ready>(request, "/ready");
    await page.goto(`${SIGN_IN_PWA}/`);
    const q = await signIn(page, request, { wrong: true });

    // the authorization asked for: Hersir web, PKCE S256, back to the PWA's /callback
    expect(q.get("response_type")).toBe("code");
    expect(q.get("client_id")).toBe("hersir-web-test");
    expect(q.get("redirect_uri")).toBe(`${SIGN_IN_PWA}/callback`);
    expect(q.get("scope")).toBe("device:register");
    expect(q.get("code_challenge_method")).toBe("S256");
    expect(q.get("code_challenge")).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(q.get("state")).toBeTruthy();

    // signed in means connected: PC's chat, with no name to type and nothing to pick or pair (HT-178)
    await chatsOf(page, "PC");
    await expect(page.getByRole("textbox", { name: /name/i })).toHaveCount(0);
    expect(page.url()).not.toContain("code=");

    // the code was traded with its verifier, and the device registered as a web device with its own keys
    const tokenCall = sent.find((s) => s.method === "POST" && s.url === `${CLOUD}/oauth/token`);
    expect(tokenCall, "POST /oauth/token").toBeTruthy();
    const form = new URLSearchParams(tokenCall!.body);
    expect(form.get("grant_type")).toBe("authorization_code");
    expect(form.get("client_id")).toBe("hersir-web-test");
    expect(form.get("redirect_uri")).toBe(`${SIGN_IN_PWA}/callback`);
    expect(b64url(createHash("sha256").update(form.get("code_verifier") ?? "").digest())).toBe(q.get("code_challenge"));
    const regs = registrations(sent);
    expect(regs, "POST /api/v1/devices").toHaveLength(1);
    const reg = regs[0] as Record<string, string>;
    const id = reg.device_id.toLowerCase();
    expect(reg).toMatchObject({ name: PHONE, kind: "web", platform: "web", app_version: VERSION });
    expect(Buffer.from(reg.box_pub, "base64")).toHaveLength(32);
    expect(Buffer.from(reg.sign_pub, "base64")).toHaveLength(32);
    const registerCall = sent.find((s) => s.method === "POST" && s.url === `${CLOUD}/api/v1/devices`)!;
    expect(registerCall.headers.authorization).toMatch(/^Bearer \S+/);

    // the account's computers come from its device list; Hersir Cloud has the phone, and nothing was paired
    expect(sent.some((s) => s.method === "GET" && s.url === `${CLOUD}/api/v1/devices`), "GET /api/v1/devices").toBe(true);
    expect(await get<{ id: string; kind: string; name: string }[]>(request, "/devices")).toContainEqual(expect.objectContaining({ id, kind: "web", name: PHONE }));
    expect(pairingCalls(sent), "no pairing call").toEqual([]);
    // (Chromium only: Playwright's WebKit doesn't show the spy on navigator.storage.persist, so it can't be checked there)
    if (browserName === "chromium") {
      expect(await page.evaluate(() => sessionStorage.getItem("test-persist-asked"))).toBe("1");
    }

    // the chat works with the phone's own keys: the Chief on PC answers
    const text = `From the phone ${randomBytes(4).toString("hex")}`;
    await messageChief(page, text);

    if (browserName !== "chromium") return;
    // IndexedDB hersir: the two key pairs as non-extractable CryptoKeys, the token and PC
    const db = await stored(page);
    expect(db.box).toEqual({ isCryptoKey: true, extractable: false, algorithm: "X25519", type: "private", pubBytes: 32, exported: "refused" });
    expect(db.sign).toEqual({ isCryptoKey: true, extractable: false, algorithm: "Ed25519", type: "private", pubBytes: 32, exported: "refused" });
    expect(db.device).toEqual({ deviceId: id, server: CLOUD, email: (await get<SignInInfo>(request, "/signin")).email });
    expect(db.hosts).toEqual([{ hostId: ready.hostId, name: "PC", boxPub: 32 }]);

    // after a reload the phone is still signed in and connected, and the chat opens, with what was said
    await page.reload();
    await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout: 30_000 });
    await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole("heading", { name: A1_TITLE })).toHaveCount(0);
    await page.goto(`${SIGN_IN_PWA}/`);
    await chatsOf(page, "PC");
    // HT-10: the one chat, with what was said
    await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout: 30_000 });
    expect(registrations(sent), "registered once").toHaveLength(1);
    expect(pairingCalls(sent), "no pairing call").toEqual([]);
  });

  test("PC removes the phone from the account: it goes back to Sign in (A1) with GA-321's sentence, and forgets its keys", async ({ page, request, browserName }) => {
    test.setTimeout(120_000);
    const id = await signedIn(page, request);
    await post(request, `/remove?device=${id}`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText(REMOVED_FROM_CLOUD)).toBeVisible();
    await expect(page.locator("body")).not.toContainText(PAIRING);
    if (browserName === "chromium") expect(await stored(page)).toMatchObject({ box: undefined, sign: undefined, device: null, hosts: [] });
  });

  test("the account page removes the phone: it goes back to Sign in (A1) with GA-321's sentence and forgets its keys", async ({ page, request, browserName }) => {
    test.skip(browserName !== "chromium", "a reload reads the stored keys, which Playwright's WebKit on Linux can't");
    test.setTimeout(120_000);
    const id = await signedIn(page, request);
    await post(request, `/revoke?device=${id}`);
    await page.reload();
    await expect(page.getByRole("heading", { name: A1_TITLE })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText(REMOVED_FROM_CLOUD)).toBeVisible();
    const db = await stored(page);
    expect(db).toMatchObject({ box: undefined, sign: undefined, device: null, hosts: [] });
  });

  // HT-150 (C6): the phone kept PC's chat, so no network keeps it under the band instead of S8 (S8 is for a phone that
  // kept nothing: hosts-phone.spec.ts)
  test("no network keeps the chat under the band (C6), and the band goes with the network back", async ({ page, context, baseURL }) => {
    // the fixture's phone, a web device of PC's account
    await page.goto(baseURL!);
    await chatsOf(page, "PC");
    await context.setOffline(true);
    const band = page.locator(".phone-island > .chat-band");
    await expect(band).toHaveText("No connection. What is here stays, and a new message waits on this phone.", { timeout: 20_000 });
    // in the phone's island, under its top bar with ☰ and PC (HT-146)
    await expect(page.locator(".phone-top .phone-title")).toHaveText("PC");
    await expect(page.getByRole("heading", { name: "No connection" })).toHaveCount(0);
    await expect(page.locator(".composer-editor")).toBeVisible();
    await context.setOffline(false);
    await expect(band).toHaveCount(0, { timeout: 20_000 });
    await chatsOf(page, "PC");
  });

  test("two computers, MacBook asleep: Switch computer says PC is on and MacBook asleep; MacBook shows its offline page (P12) with 3.11's text, never the band (P13), and PC's chat comes back", async ({ page, request }) => {
    test.setTimeout(150_000);
    await asleepMacBook(request);
    await signedIn(page, request);

    // Switch computer: PC is on (a success dot), MacBook asleep (the hollow ring); nothing to add
    const menu = await switchComputer(page, "PC");
    // HT-137: with Teams on, the switcher "Switch to" has its computers under Your computers (HT-134's TW01)
    await expect(menu.getByRole("heading", { name: "Your computers" })).toBeVisible();
    await expect(menu.getByRole("button", { name: /^PC/ })).toContainText("On");
    await expect(menu.getByRole("button", { name: /^PC/ }).locator('.status-dot[data-status="success"]')).toHaveCount(1);
    await expect(menu.getByRole("button", { name: /^MacBook/ })).toContainText(/Asleep/, { timeout: 20_000 });
    await expect(menu.getByRole("button", { name: /^MacBook/ }).locator('.status-dot[data-status="off"]')).toHaveCount(1);
    await expect(menu.getByRole("button", { name: "Add a computer" })).toHaveCount(0);

    // MacBook: its offline page, in the phone's frame: ☰ and MacBook's name with ⌄ in the top bar (HT-146), P12 in the island
    await menu.getByRole("button", { name: /^MacBook/ }).click();
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toBeVisible({ timeout: 40_000 });
    await expect(page.locator(".phone-top .phone-computer")).toHaveAttribute("aria-label", "MacBook. Switch computer");
    await expect(page.locator(".phone-top .phone-title")).toHaveText("MacBook");
    await expect(page.locator(".phone-island .host-off")).toBeVisible();
    await expect(page.locator(".topbar")).toHaveCount(0);
    await expect(page.getByText("MacBook went offline at")).toHaveCount(0);
    await expect(page.getByText(HINT, { exact: true })).toHaveCount(0);
    await expect(page.getByText("Error: MacBook is offline.")).toHaveCount(0);
    await expect(page.locator("body")).not.toContainText(/isn't signed in to your/);
    // GA-321 P12: the title, then 3.11's text (src/lib/remote.ts offlineText), as GA-317's offline page has it; not the title again
    const text = page.locator(".host-off-text");
    await expect(text).toContainText("Its projects are on MacBook, and Hersir keeps no copies of them, so they open again when MacBook is on, awake and running Hersir.");
    await expect(text).toContainText(/^Since /);
    await expect(text).not.toHaveText("MacBook is offline.");
    // Check again tries MacBook again: its offline page again, still with no band
    await page.getByRole("button", { name: "Check again" }).click();
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toBeVisible({ timeout: 40_000 });
    await expect(page.getByRole("button", { name: "Check again" })).toBeVisible();
    await expect(page.getByText("MacBook went offline at")).toHaveCount(0);

    // and back to PC: its chat
    await (await switchComputer(page, "MacBook")).getByRole("button", { name: /^PC/ }).click();
    await chatsOf(page, "PC");
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toHaveCount(0);
  });

  test("after a reload every computer of the account is there: Switch computer says PC is on and MacBook, which is off, is asleep", async ({ page, request, browserName }) => {
    test.skip(browserName !== "chromium", "a reload reads the stored keys, which Playwright's WebKit on Linux can't");
    test.setTimeout(150_000);
    await asleepMacBook(request);
    await signedIn(page, request);
    await expect.poll(async () => (await stored(page)).hosts.map((h) => h.name).sort(), { timeout: 20_000 }).toEqual(["MacBook", "PC"]);

    await page.reload();
    await chatsOf(page, "PC");
    const menu = await switchComputer(page, "PC");
    await expect(menu.getByRole("button", { name: /^PC/ })).toContainText("On");
    await expect(menu.getByRole("button", { name: /^MacBook/ })).toContainText("Asleep", { timeout: 20_000 });
  });

  test("a slow phone network (the relay's frames 1.25 s each way): the chat opens on the session of the newest handshake, the one PC keeps, never offline, and the Chief answers", async ({ page, request, baseURL }) => {
    // QA round 3 (GA-397): the phone resends an unanswered handshake after 2 s; with 2.5 s there and back the first
    // answer comes after that resend, and PC keeps only the newest handshake's session
    test.setTimeout(120_000);
    const DELAY = 1_250;
    const ready = await get<Ready>(request, "/ready");
    const channel = `private-remote.${ready.hostId}.${ready.deviceId}`;
    const before = (await get<Relayed[]>(request, "/relayed")).length;
    await page.routeWebSocket(/\/app\//, (ws) => {
      const server = ws.connectToServer();
      const later = (f: () => void) => setTimeout(() => { try { f(); } catch { /* closed by then */ } }, DELAY);
      ws.onMessage((m) => later(() => server.send(m)));
      server.onMessage((m) => later(() => ws.send(m)));
    });
    // whether the page ever said PC is offline (the offline page or the band), and whether it said Connecting…
    await page.addInitScript(() => {
      const look = () => {
        const t = document.body?.innerText ?? "";
        if (/PC is offline|PC went offline/.test(t)) sessionStorage.setItem("test-saw-offline", t.slice(0, 300));
        if (t.includes("Connecting to PC…")) sessionStorage.setItem("test-saw-connecting", "1");
      };
      new MutationObserver(look).observe(document, { subtree: true, childList: true, characterData: true });
    });

    // the fixture's phone, a web device of PC's account
    await page.goto(baseURL!);
    await chatsOf(page, "PC", 45_000);
    const text = `Over a slow network ${randomBytes(4).toString("hex")}`;
    await messageChief(page, text, 45_000);
    expect(await page.evaluate(() => sessionStorage.getItem("test-saw-connecting"))).toBe("1");
    expect(await page.evaluate(() => sessionStorage.getItem("test-saw-offline")), "PC never showed as offline").toBeNull();

    // what PC and the phone sent on the phone's channel: two handshakes from the phone (at 0 and 2 s; the first answer
    // stopped a third), PC's answer to each, and every later frame of the phone's on the second one's session
    const mine = (await get<Relayed[]>(request, "/relayed")).slice(before).filter((r) => r.channel === channel);
    const hs = mine.filter((r) => r.from === ready.deviceId && r.data.n === 0).map((r) => r.data.s);
    expect(hs).toHaveLength(2);
    expect(new Set(hs).size).toBe(2);
    expect(mine.filter((r) => r.from === ready.hostId && r.data.n === 0).map((r) => r.data.s)).toEqual(hs);
    const later = mine.filter((r) => r.from === ready.deviceId && r.data.n !== 0);
    expect(later.length).toBeGreaterThan(0);
    expect(new Set(later.map((r) => r.data.s))).toEqual(new Set([hs[1]]));
    // and PC's frames after its answer to the second one are in that session too
    const answered = mine.findIndex((r) => r.from === ready.hostId && r.data.n === 0 && r.data.s === hs[1]);
    const fromPc = mine.slice(answered + 1).filter((r) => r.from === ready.hostId);
    expect(fromPc.length).toBeGreaterThan(0);
    expect(new Set(fromPc.map((r) => r.data.s))).toEqual(new Set([hs[1]]));
  });
});

// ---- HT-147: Continue with Google or email, coming back (A5) and Sign out (S2, then A6) ----

const A5_TITLE = "Sign in again";
const A6_TITLE = "You signed out";
const S2_TITLE = "Sign out of this phone?";

/** Changes the stored token record of the PWA's IndexedDB `hersir` (its token or its end), as a token that ran out or that
 *  Hersir Cloud no longer knows. */
async function patchToken(page: Page, patch: { token?: string; expiresAt?: number }) {
  await page.evaluate(async (p) => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const r = indexedDB.open("hersir", 1);
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    });
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("token", "readwrite");
      const s = tx.objectStore("token");
      const r = s.get("device");
      r.onsuccess = () => s.put({ ...r.result, ...p }, "device");
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
    db.close();
  }, patch);
}

test.describe("HT-147: sign-in in the PWA", () => {
  test("A1: Continue with Google sends the tab to /oauth/authorize with via=google and everything else as with email; the fake, which ignores via, signs in as before", async ({ page, request }) => {
    test.setTimeout(120_000);
    await page.goto(`${SIGN_IN_PWA}/`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText(A1_TEXT)).toBeVisible();
    // no promise of boards and cards, no No account yet line, no Sign in to Hersir Cloud
    await expect(page.locator("main")).not.toContainText(/boards|cards|No account yet|Sign in to Hersir Cloud/);
    await expect(page.getByText("Use the account your computer signs in with.")).toBeVisible();

    // Continue with email: the authorize address, with via=email (HT-172; HT-147 sent no via)
    await page.getByRole("button", { name: "Continue with email", exact: true }).click();
    await page.waitForURL((u) => u.origin === CLOUD);
    const email = new URL(page.url());
    expect(email.pathname).toBe("/oauth/authorize");
    expect(email.searchParams.getAll("via")).toEqual(["email"]);

    // Continue with Google, from a fresh A1: the same, with via=google
    await page.goto(`${SIGN_IN_PWA}/`);
    const q = await signIn(page, request, { via: "google" });
    const sent = new URL(page.url());
    expect(sent.origin).toBe(SIGN_IN_PWA);
    expect(q.getAll("via")).toEqual(["google"]);
    const keys = (p: URLSearchParams) => [...p.keys()].filter((k) => k !== "via").sort();
    expect(keys(q)).toEqual(keys(email.searchParams));
    for (const k of ["response_type", "client_id", "redirect_uri", "scope", "code_challenge_method"]) expect(q.get(k), k).toBe(email.searchParams.get(k));
    expect(q.get("redirect_uri")).toBe(`${SIGN_IN_PWA}/callback`);
    expect(q.get("code_challenge")).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(q.get("state")).not.toBe(email.searchParams.get("state"));
    // signed in means connected (HT-178): PC's chat, the account's one computer
    await chatsOf(page, "PC");
  });

  test("A5: a sign-in that ran out, then a token Hersir Cloud refuses (401 signed_out), keep PC; signing in again brings it back as the same device", async ({ page, request, browserName }) => {
    test.skip(browserName !== "chromium", "a reload reads the stored keys, which Playwright's WebKit on Linux can't");
    test.setTimeout(180_000);
    const sent = watch(page.context());
    const ready = await get<Ready>(request, "/ready");
    const id = await signedIn(page, request);

    for (const how of ["ran out", "refused"] as const) {
      // the token's end has passed, or Hersir Cloud doesn't know the token (401 signed_out, not removed)
      await patchToken(page, how === "ran out" ? { expiresAt: Date.now() - 60_000 } : { token: `hcd_${randomBytes(16).toString("hex")}`, expiresAt: Date.now() + 86_400_000 });
      await page.reload();
      await expect(page.getByRole("heading", { name: A5_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
      await expect(page.getByText("Your sign-in on this phone ran out. Sign in and PC is back.", { exact: true })).toBeVisible();
      await expect(page.getByText(`You signed in as ${(await get<SignInInfo>(request, "/signin")).email}.`)).toBeVisible();
      await expect(page.getByText(REMOVED_FROM_CLOUD)).toHaveCount(0);
      await expect(page.locator("body")).not.toContainText(PAIRING);
      // the keys and PC stay; only the token went
      const db = await stored(page);
      expect(db.box?.isCryptoKey, how).toBe(true);
      expect(db.sign?.isCryptoKey, how).toBe(true);
      expect(db.device?.deviceId, how).toBe(id);
      expect(db.hosts, how).toEqual([{ hostId: ready.hostId, name: "PC", boxPub: 32 }]);

      // signing in again: straight back to PC's chat, as the same device
      await signIn(page, request, { title: A5_TITLE });
      await chatsOf(page, "PC");
      await messageChief(page, `Back after it ${how} ${randomBytes(3).toString("hex")}`);
      const after = await stored(page);
      expect(after.device?.deviceId, how).toBe(id);
      expect(after.hosts.map((h) => h.hostId), how).toEqual([ready.hostId]);
    }

    // three registrations (the first sign-in and two again), all as the same device with the same keys; nothing paired
    const regs = registrations(sent);
    expect(regs).toHaveLength(3);
    expect(new Set(regs.map((r) => r.device_id))).toEqual(new Set([id]));
    expect(new Set(regs.map((r) => r.box_pub)).size).toBe(1);
    expect(new Set(regs.map((r) => r.sign_pub)).size).toBe(1);
    expect(pairingCalls(sent), "no pairing call").toEqual([]);
    // and a reload after it: still signed in and connected
    await page.reload();
    await chatsOf(page, "PC");
  });

  test("S2: Sign out asks in a sheet with its grabber and the README's words; Cancel keeps everything; Sign out forgets PC and shows A6, and signing in again is connected to PC again as a new device", async ({ page, request, browserName }) => {
    test.setTimeout(150_000);
    const sent = watch(page.context());
    const id = await signedIn(page, request);

    // Settings (no reload: WebKit can't read the stored keys back)
    await page.evaluate(() => { location.hash = "#/settings"; });
    await expect(page.locator(".phone-top .phone-title")).toHaveText("Settings", { timeout: 20_000 });
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    const sheet = page.getByRole("alertdialog", { name: S2_TITLE });
    await expect(sheet).toBeVisible();
    await expect(sheet.locator(".sheet-grabber")).toBeVisible();
    // HT-178: signing in is all it takes to use PC here again
    await expect(sheet).toHaveAccessibleDescription("To use PC here again, sign in.");
    await expect(sheet.getByRole("button")).toHaveText(["Sign out", "Cancel"]);
    // Cancel takes the focus; Sign out is the one destructive button, in danger-fill (#dc2626) with white words
    await expect(sheet.getByRole("button", { name: "Cancel", exact: true })).toBeFocused();
    const out = sheet.getByRole("button", { name: "Sign out", exact: true });
    expect(await out.evaluate((e) => [getComputedStyle(e).backgroundColor, getComputedStyle(e).color])).toEqual(["rgb(220, 38, 38)", "rgb(255, 255, 255)"]);
    expect(await sheet.getByRole("button", { name: "Cancel", exact: true }).evaluate((e) => getComputedStyle(e).backgroundColor)).not.toBe("rgb(220, 38, 38)");
    // the old ask is gone
    await expect(page.getByText("Sign out of Hersir Cloud on this phone?")).toHaveCount(0);

    // Cancel: nothing changes
    await sheet.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(sheet).toHaveCount(0);
    await expect(page.locator(".phone-top .phone-title")).toHaveText("Settings");
    // Escape cancels too
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await expect(sheet).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
    if (browserName === "chromium") expect((await stored(page)).hosts.map((h) => h.name)).toEqual(["PC"]);

    // Sign out: A6, which names what signing in brings back
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await sheet.getByRole("button", { name: "Sign out", exact: true }).click();
    await expect(page.getByRole("heading", { name: A6_TITLE, exact: true })).toBeVisible({ timeout: 20_000 });
    await expect(page.getByText("Sign in and PC is back.", { exact: true })).toBeVisible();
    await expect(page.locator(".web-ways button")).toHaveText(["Continue with Google", "Continue with email"]);
    await expect(page.locator("body")).not.toContainText(PAIRING);
    if (browserName === "chromium") {
      expect(await stored(page)).toMatchObject({ box: undefined, sign: undefined, device: null, hosts: [] });
    }

    // signing in again: a new device with new keys, and PC's chat at once, with nothing to pair
    await signIn(page, request, { title: A6_TITLE });
    await chatsOf(page, "PC");
    const regs = registrations(sent);
    expect(regs).toHaveLength(2);
    expect(regs[0].device_id).toBe(id);
    expect(regs[1].device_id).not.toBe(id);
    expect(regs[1].box_pub).not.toBe(regs[0].box_pub);
    expect(regs[1].sign_pub).not.toBe(regs[0].sign_pub);
    expect(pairingCalls(sent), "no pairing call").toEqual([]);
  });
});
