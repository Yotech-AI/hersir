// The PWA signs in to Hersir Cloud and pairs with a computer (GA-397), end to end in Chromium and WebKit: the web app built
// with no fixture (SIGN_IN_PWA, playwright.config.ts's third server) signs in to the fake Hersir Cloud as its test client
// hersir-web-test, on the fake's own pages (email and password, then the authenticator's code), registers as a web
// device, and pairs with PC, the harness's Hersir, from PC's QR link or its typed code. A test asks PC to start its Add a
// device, add the phone, end the pairing or remove the phone on web_host's control port (`POST /pair/start` and the
// others). Each test is a new browser context, so a phone that has never signed in.
//
// "MacBook" is a second computer of the account that only this spec plays: it registers on the fake as a desktop, shows
// a pairing code and confirms the phone's join with its own MAC, worked out here with node:crypto from pairing.rs's
// rules; it never answers a session, so it is a computer that is off.
//
// Playwright's WebKit on Linux stores a CryptoKey in IndexedDB but can't read it back, so what needs a reload or reads
// the stored keys runs in Chromium only.
//
// The phone is 375 or 430 wide, so since main's GA-398 is merged the web app shows the phone's frame: the chats list of
// the computer's Chief (#/chat), with the computer chip at the left of its top bar, a chat full screen with Back, and the
// offline page (P12) and S8 in the phone's island (QA of GA-397 after the merge).
import { createHash, createHmac, hkdfSync, randomBytes, randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, test, type APIRequestContext, type BrowserContext, type Page } from "@playwright/test";
import { CLOUD, CONTROL, SIGN_IN_PWA } from "../../playwright.config";

/** HT-149: the phone's text box hint, the same on every computer (before it, "Message the Chief on PC…"). */
const HINT = "Message the Chief";

type SignInInfo = { clientId: string; email: string; password: string; code: string; recoveryCode: string };
type Ready = { cloud: string; hostId: string; deviceId: string; fixture: string };
type Started = { pairingId: string; qr: string; code: string; expiresAt: number; hash: string };
type Added = { deviceId: string; name: string; kind: string };
type Sent = { method: string; url: string; headers: Record<string, string>; body: string };
/** A client-m the fake relay passed on (web_host's `GET /relayed`). */
type Relayed = { channel: string; from: string; data: { s?: unknown; n?: unknown } };

/** The phone: an iPhone's Safari, so this phone's name is GA-321's "iPhone (Safari)". */
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const PHONE = "iPhone (Safari)";
const ANSWER = "Here is the overview.";
/** The desktop's client id (src-tauri/src/cloud.rs): the fake signs it in at once, for "MacBook". */
const DESKTOP_CLIENT = "01a21388-1d0c-7e76-9253-3af81455f4d0";
const VERSION = (JSON.parse(readFileSync(new URL("../../package.json", import.meta.url), "utf8")) as { version: string }).version;

// GA-321's sentences, word for word (design/hersir-phone.md, *Every text, word for word*)
// HT-147: A1, A5, S2 and A6, word for word (design/pwa-2/README.md, *Words that change*)
const A1_TITLE = "Hersir on your phone";
const A1_TEXT = "Chat with the Chief on your computer and answer what waits for you, from anywhere.";
const WRONG_PASSWORD = "That email and password don't match. Check both, or reset your password at cloud.hersir.dev.";
const WRONG_CODE = "That code didn't work. Codes change every 30 seconds: type the new one.";
const S3_TEXT = "Hersir on your phone works with the computers that hold your projects. Pair each one once; nothing is copied to this phone.";
const EXPIRED = "That code has expired: show a new one on PC.";
const NOT_ADDED = "PC didn't add this phone.";
const REMOVED = "This device was removed from PC.";
const REMOVED_FROM_CLOUD = "This device was removed from Hersir Cloud on the account page. Sign in to use it again.";
const TYPO = "That pairing code has a typing mistake: check each character and try again.";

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

/** Every request the browser sends, its body too, for the checks that a secret never goes out. */
function watch(context: BrowserContext): Sent[] {
  const sent: Sent[] = [];
  context.on("request", (r) => { sent.push({ method: r.method(), url: r.url(), headers: r.headers(), body: r.postData() ?? "" }); });
  return sent;
}

/** Every CSP violation and uncaught error of the page, checked after each test. */
const problems = new WeakMap<Page, string[]>();

test.beforeEach(async ({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  // WebKit now and then reports "ResizeObserver loop completed with undelivered notifications" as an error: harmless, and not
  // the app's (as phone.spec.ts). HT-10: the phone now opens on the one chat, whose conversation is measured as it is drawn
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) seen.push(`uncaught: ${e.message}`); });
  await page.exposeFunction("__cspViolation", (v: string) => { seen.push(`CSP: ${v}`); });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => {
      (window as unknown as { __cspViolation(v: string): void }).__cspViolation(`${e.violatedDirective} ${e.blockedURI}`);
    });
    // what pair.ts asks once a computer is kept
    const storage = navigator.storage as StorageManager | undefined;
    if (storage?.persist) {
      const real = storage.persist.bind(storage);
      // on the object itself: WebKit ignores a plain assignment over its prototype's method
      Object.defineProperty(storage, "persist", { configurable: true, value: () => { sessionStorage.setItem("test-persist-asked", "1"); return real(); } });
    }
  });
});

test.afterEach(async ({ page }) => {
  expect(problems.get(page) ?? [], "no CSP violation and no uncaught error").toEqual([]);
});

/** A1's Continue with email (or Google's, `via`), then the fake Hersir Cloud's pages: a wrong password and a wrong code
 *  first when `wrong`. Ends back on the PWA. Returns the authorize request's query. `title`: the screen it starts on (A1,
 *  or HT-147's A5 and A6). */
async function signIn(page: Page, request: APIRequestContext, { wrong = false, via = "email", title = A1_TITLE }: { wrong?: boolean; via?: "email" | "google"; title?: string } = {}): Promise<URLSearchParams> {
  const who = await get<SignInInfo>(request, "/signin");
  await expect(page.getByRole("heading", { name: title, exact: true })).toBeVisible();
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

/** S3: types `code` and presses Pair. */
async function typeCode(page: Page, code: string) {
  await expect(page.getByRole("heading", { name: "Pair with a computer" })).toBeVisible();
  await page.getByLabel("Code", { exact: true }).fill(code);
  await page.getByRole("button", { name: "Pair", exact: true }).click();
}

/** S4 until PC adds the phone, then Open the chat (HT-147): the Chief's chat on PC. */
async function addedByPc(page: Page, request: APIRequestContext): Promise<Added> {
  await expect(page.getByRole("heading", { name: "Pair with PC" })).toBeVisible();
  await expect(page.getByText(`Accept this phone on PC: it asks 'Add ${PHONE} to PC?' and what it may do.`)).toBeVisible();
  await expect(page.getByText(/^Waiting for PC… The code works until \d\d:\d\d\.$/)).toBeVisible();
  const added = await post<Added>(request, "/pair/add?scope=board");
  await expect(page.getByText("Paired with PC")).toBeVisible({ timeout: 20_000 });
  await page.getByRole("button", { name: "Open the chat" }).click();
  await chatsOf(page, "PC");
  return added;
}

/** The phone's one chat with `host`'s Chief (HT-10), once it answers: ☰ at the top bar's left and `host`'s name with ⌄ as
 *  its title (HT-146), and the chat's message box (GA-398's P10); no New chat. */
async function chatsOf(page: Page, host = "PC", timeout = 30_000) {
  const top = page.locator(".web-app.phone .phone-top");
  await expect(page.locator(".web-app.phone .composer-editor")).toBeVisible({ timeout });
  await expect(top.getByRole("link", { name: "New chat", exact: true })).toHaveCount(0);
  await expect(top.locator(".phone-title")).toHaveText(host);
  await expect(top.locator(".phone-computer")).toHaveAttribute("aria-label", `${host}. Switch computer`);
  expect(await top.locator(".phone-top-start").evaluate((e) => e.firstElementChild?.getAttribute("aria-label")), "☰ at the top bar's left").toBe("Menu");
  await expect(page.locator(".topbar")).toHaveCount(0);
}

/** HT-146: Switch computer (C10), opened from the top bar's computer name with ⌄; it shows `host` as the current one. */
async function switchComputer(page: Page, host: string) {
  await page.getByRole("button", { name: `${host}. Switch computer`, exact: true }).click();
  const sheet = page.getByRole("dialog", { name: "Computers" });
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

/** Signs in and pairs with PC by its typed code: the phone's id. */
async function signedInAndPaired(page: Page, request: APIRequestContext): Promise<string> {
  await page.goto(`${SIGN_IN_PWA}/`);
  await signIn(page, request);
  const started = await post<Started>(request, "/pair/start");
  await typeCode(page, started.code);
  return (await addedByPc(page, request)).deviceId;
}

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

/** Whether any form of `secret` (as the link has it, base64, base64url or hex) is in `text`. */
function carries(text: string, secret: Buffer): string | null {
  for (const form of [b64url(secret), secret.toString("base64"), secret.toString("base64").replace(/=+$/, ""), secret.toString("hex")]) {
    if (text.includes(form) || text.includes(encodeURIComponent(form))) return form;
  }
  return null;
}

test.describe("signing in and pairing the phone (GA-397)", () => {
  test("a QR link opened before signing in: PKCE (S256) and the authenticator's code on Hersir Cloud's pages, a web device with keys made in the browser, PC adds it, and the link's secret is in no request", async ({ page, request, browserName }) => {
    test.setTimeout(120_000);
    const sent = watch(page.context());
    const ready = await get<Ready>(request, "/ready");
    const started = await post<Started>(request, "/pair/start");
    const link = new URLSearchParams(started.hash);
    const secret = Buffer.from(link.get("s")!.replace(/-/g, "+").replace(/_/g, "/"), "base64");
    expect(secret.length).toBe(8);
    expect(started.qr).toBe(`https://app.hersir.dev/pair#${started.hash}`);

    await page.goto(`${SIGN_IN_PWA}/pair#${started.hash}`);
    // the part after # leaves the address before anything else: no request, history entry or reload carries it
    await expect(page.getByRole("heading", { name: A1_TITLE })).toBeVisible();
    expect(page.url()).not.toContain(link.get("s")!);
    expect(page.url()).not.toContain("/pair");
    const q = await signIn(page, request, { wrong: true });

    // the authorization asked for: Hersir web, PKCE S256, back to the PWA's /callback
    expect(q.get("response_type")).toBe("code");
    expect(q.get("client_id")).toBe("hersir-web-test");
    expect(q.get("redirect_uri")).toBe(`${SIGN_IN_PWA}/callback`);
    expect(q.get("scope")).toBe("device:register");
    expect(q.get("code_challenge_method")).toBe("S256");
    expect(q.get("code_challenge")).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(q.get("state")).toBeTruthy();

    // then S4 for the link's computer, with this phone's name
    const added = await addedByPc(page, request);
    expect(added).toMatchObject({ name: PHONE, kind: "web" });
    expect(page.url()).not.toContain("code=");

    // the code was traded with its verifier, and the device registered as a web device with its own keys
    const tokenCall = sent.find((s) => s.method === "POST" && s.url === `${CLOUD}/oauth/token`);
    expect(tokenCall, "POST /oauth/token").toBeTruthy();
    const form = new URLSearchParams(tokenCall!.body);
    expect(form.get("grant_type")).toBe("authorization_code");
    expect(form.get("client_id")).toBe("hersir-web-test");
    expect(form.get("redirect_uri")).toBe(`${SIGN_IN_PWA}/callback`);
    expect(b64url(createHash("sha256").update(form.get("code_verifier") ?? "").digest())).toBe(q.get("code_challenge"));
    const registerCall = sent.find((s) => s.method === "POST" && s.url === `${CLOUD}/api/v1/devices`);
    expect(registerCall, "POST /api/v1/devices").toBeTruthy();
    const reg = JSON.parse(registerCall!.body) as Record<string, string>;
    expect(reg).toMatchObject({ device_id: added.deviceId, name: PHONE, kind: "web", platform: "web", app_version: VERSION });
    expect(Buffer.from(reg.box_pub, "base64")).toHaveLength(32);
    expect(Buffer.from(reg.sign_pub, "base64")).toHaveLength(32);
    expect(registerCall!.headers.authorization).toMatch(/^Bearer \S+/);

    // the join carries the device's MAC under the link's secret (worked out here as pairing.rs does)
    const joinCall = sent.find((s) => s.method === "POST" && s.url === `${CLOUD}/api/v1/pairings/${started.pairingId}/join`);
    expect(joinCall, "POST /pairings/{id}/join").toBeTruthy();
    const join = JSON.parse(joinCall!.body) as Record<string, string>;
    expect(join).toMatchObject({ device_id: added.deviceId, name: PHONE, kind: "web", box_pub: reg.box_pub, sign_pub: reg.sign_pub });
    expect(join.mac).toBe(deviceMac(secret, started.pairingId, { deviceId: added.deviceId, name: PHONE, kind: "web", box: reg.box_pub, sign: reg.sign_pub }));

    // PC and Hersir Cloud have the pair; the phone asked to keep its storage
    expect(await get<{ id: string; kind: string; name: string }[]>(request, "/devices")).toContainEqual(expect.objectContaining({ id: added.deviceId, kind: "web", name: PHONE }));
    expect(await get<{ hostId: string; deviceId: string }[]>(request, "/pairs")).toContainEqual({ hostId: ready.hostId, deviceId: added.deviceId });
    // (Chromium only: Playwright's WebKit doesn't show the spy on navigator.storage.persist, so it can't be checked there)
    if (browserName === "chromium") {
      expect(await page.evaluate(() => sessionStorage.getItem("test-persist-asked"))).toBe("1");
    }
    expect(await page.evaluate(() => sessionStorage.getItem("hersir-pair")), "the waiting pairing is gone once read").toBeNull();

    // the link's secret: in no request the browser sent (addresses, headers, bodies), nor in anything Hersir Cloud got
    for (const s of sent) {
      expect(carries(`${s.url}\n${JSON.stringify(s.headers)}\n${s.body}`, secret), `${s.method} ${s.url}`).toBeNull();
      expect(s.url, `${s.method} ${s.url}`).not.toContain(started.hash);
    }
    const got = Buffer.from((await get<{ bytes: string }>(request, "/received")).bytes, "base64").toString("latin1");
    expect(carries(got, secret), "the fake Hersir Cloud never got the secret").toBeNull();

    // the chat works with the phone's own keys: the Chief on PC answers
    const text = `From the phone ${randomBytes(4).toString("hex")}`;
    await messageChief(page, text);

    if (browserName !== "chromium") return;
    // IndexedDB hersir: the two key pairs as non-extractable CryptoKeys, the token and PC
    const db = await stored(page);
    expect(db.box).toEqual({ isCryptoKey: true, extractable: false, algorithm: "X25519", type: "private", pubBytes: 32, exported: "refused" });
    expect(db.sign).toEqual({ isCryptoKey: true, extractable: false, algorithm: "Ed25519", type: "private", pubBytes: 32, exported: "refused" });
    expect(db.device).toEqual({ deviceId: added.deviceId, server: CLOUD, email: (await get<SignInInfo>(request, "/signin")).email });
    expect(db.hosts).toEqual([{ hostId: ready.hostId, name: "PC", boxPub: 32 }]);

    // after a reload the phone is still signed in and paired, and the chat opens, with what was said
    await page.reload();
    await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout: 30_000 });
    await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole("heading", { name: A1_TITLE })).toHaveCount(0);
    await page.goto(`${SIGN_IN_PWA}/`);
    await chatsOf(page, "PC");
    // HT-10: the one chat, with what was said
    await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout: 30_000 });
    expect(sent.filter((s) => s.url === `${CLOUD}/api/v1/devices` && s.method === "POST"), "registered once").toHaveLength(1);
  });

  test("typing PC's code pairs too; a typing mistake, an expired code and someone else's keys are refused with GA-321's sentences, and nothing is kept", async ({ page, request, browserName }) => {
    test.setTimeout(150_000);
    await page.addInitScript(() => localStorage.setItem("gizai-theme", "light"));
    await page.setViewportSize({ width: 430, height: 932 });
    const ready = await get<Ready>(request, "/ready");
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request);

    // S3, word for word
    await expect(page.getByRole("heading", { name: "Pair with a computer" })).toBeVisible();
    await expect(page.getByText(S3_TEXT)).toBeVisible();
    await expect(page.locator(".web-steps li")).toHaveText([
      "1On the computer, open Hersir: Settings Hersir Cloud Use from other devices Add a device.",
      "2Scan the code it shows with your phone's camera. The link opens Hersir here.",
      "3Or type the code it shows:",
    ]);
    await expect(page.getByText("It works for 5 minutes after the computer shows it.")).toBeVisible();
    await expect(page.getByLabel("Code", { exact: true })).toHaveAttribute("placeholder", "HP-____-____-____-____-____-__");

    // a typing mistake: one character changed
    let started = await post<Started>(request, "/pair/start");
    const chars = [...started.code];
    const at = chars.findIndex((c, i) => i > 3 && /[0-9A-Z]/.test(c));
    chars[at] = chars[at] === "7" ? "8" : "7";
    await typeCode(page, chars.join(""));
    await expect(page.getByRole("alert")).toHaveText(TYPO);
    await expect(page.getByRole("heading", { name: "Pair with a computer" })).toBeVisible();

    // an expired code
    started = await post<Started>(request, "/pair/start");
    await post(request, "/pair/expire");
    await typeCode(page, started.code.toLowerCase().replace(/-/g, " "));
    await expect(page.getByRole("heading", { name: "Pair with PC" })).toBeVisible();
    await expect(page.getByRole("alert")).toHaveText(EXPIRED);
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    if (browserName === "chromium") expect((await stored(page)).hosts).toEqual([]);

    // someone else's keys: Hersir Cloud hands the phone another key than PC's, so PC's MAC doesn't match
    started = await post<Started>(request, "/pair/start");
    await post(request, "/pair/swap-host-key");
    await typeCode(page, started.code);
    await expect(page.getByRole("heading", { name: "Pair with PC" })).toBeVisible();
    const joined = await post<Added>(request, "/pair/add?scope=board");
    await expect(page.getByRole("alert")).toHaveText(NOT_ADDED, { timeout: 20_000 });
    await expect(page.getByText("Paired with PC")).toHaveCount(0);
    // the pair Hersir Cloud made goes again, and the phone keeps nothing
    await expect.poll(async () => (await get<{ hostId: string; deviceId: string }[]>(request, "/pairs"))
      .some((p) => p.hostId === ready.hostId && p.deviceId === joined.deviceId), { timeout: 10_000 }).toBe(false);
    if (browserName === "chromium") expect((await stored(page)).hosts).toEqual([]);
    await page.getByRole("button", { name: "Cancel", exact: true }).click();

    // and the right code pairs
    started = await post<Started>(request, "/pair/start");
    await typeCode(page, started.code);
    const added = await addedByPc(page, request);
    expect(added.deviceId).toBe(joined.deviceId);
    expect(await get<{ hostId: string; deviceId: string }[]>(request, "/pairs")).toContainEqual({ hostId: ready.hostId, deviceId: added.deviceId });
    if (browserName === "chromium") expect((await stored(page)).hosts.map((h) => h.hostId)).toEqual([ready.hostId]);
  });

  test("PC removes the phone: it goes back to Pair with a computer with GA-321's sentence", async ({ page, request }) => {
    test.setTimeout(120_000);
    const id = await signedInAndPaired(page, request);
    await post(request, `/remove?device=${id}`);
    await expect(page.getByRole("heading", { name: "Pair with a computer" })).toBeVisible({ timeout: 20_000 });
    await expect(page.getByText(REMOVED)).toBeVisible();
  });

  test("the account page removes the phone: it goes back to Sign in (A1) with GA-321's sentence and forgets its keys", async ({ page, request, browserName }) => {
    test.skip(browserName !== "chromium", "a reload reads the stored keys, which Playwright's WebKit on Linux can't");
    test.setTimeout(120_000);
    const id = await signedInAndPaired(page, request);
    await post(request, `/revoke?device=${id}`);
    await page.reload();
    await expect(page.getByRole("heading", { name: A1_TITLE })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText(REMOVED_FROM_CLOUD)).toBeVisible();
    const db = await stored(page);
    expect(db).toMatchObject({ box: undefined, sign: undefined, device: null, hosts: [] });
  });

  test("no network shows S8, and the chat comes back with it", async ({ page, context, baseURL }) => {
    // the fixture's phone, already paired with PC
    await page.goto(baseURL!);
    await chatsOf(page, "PC");
    await context.setOffline(true);
    await expect(page.getByRole("heading", { name: "No connection" })).toBeVisible();
    // in the phone's island, under its top bar with ☰ and PC (HT-146)
    await expect(page.locator(".phone-island").getByRole("heading", { name: "No connection" })).toBeVisible();
    await expect(page.locator(".phone-top .phone-title")).toHaveText("PC");
    await expect(page.getByText("This phone is offline, so Hersir can't reach PC. It tries again as soon as the phone is back online.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
    await context.setOffline(false);
    await expect(page.getByRole("heading", { name: "No connection" })).toHaveCount(0);
    await chatsOf(page, "PC");
  });

  test("two computers: MacBook, which is off, paired by its code; Switch computer changes whose chat shows, and picking MacBook shows its offline page", async ({ page, request }) => {
    test.setTimeout(150_000);
    const ready = await get<Ready>(request, "/ready");
    await signedInAndPaired(page, request);

    // MacBook shows its code; the phone pairs with it from Switch computer → Add a computer (HT-146)
    const mac = await macBook(request, ready.hostId);
    const pairing = await cloudCall<{ pairing_id: string }>(request, mac.token, "POST", "/pairings", {});
    const secret = randomBytes(8);
    const menu = await switchComputer(page, "PC");
    await expect(menu.getByRole("heading", { name: "Computers" })).toBeVisible();
    await expect(page.getByText(/your computers/i)).toHaveCount(0);
    await expect(menu.getByRole("button", { name: /^PC/ })).toContainText("On");
    await menu.getByRole("button", { name: "Add a computer" }).click();
    await typeCode(page, code(pairing.pairing_id, secret, hint(mac.id)));
    await expect(page.getByRole("heading", { name: "Pair with MacBook" })).toBeVisible();

    // MacBook checks the phone's MAC and adds it with its own
    let join: { device_id: string; name: string; kind: string; box_pub: string; sign_pub: string; mac: string } | null = null;
    await expect.poll(async () => {
      const r = await request.get(`${CLOUD}/api/v1/pairings/${pairing.pairing_id}`, { headers: { Authorization: `Bearer ${mac.token}` } });
      join = r.ok() ? await r.json() : null;
      return !!join;
    }, { timeout: 20_000 }).toBe(true);
    expect(join!.mac).toBe(deviceMac(secret, pairing.pairing_id, { deviceId: join!.device_id, name: join!.name, kind: "web", box: join!.box_pub, sign: join!.sign_pub }));
    const hostMac = macOf(secret, pairing.pairing_id, [Buffer.from("host"), Buffer.from(pairing.pairing_id), Buffer.from(mac.id), Buffer.from(join!.device_id),
      mac.box, mac.sign, Buffer.from(join!.box_pub, "base64"), Buffer.from(join!.sign_pub, "base64"), Buffer.from([0])]);
    await cloudCall(request, mac.token, "POST", `/pairings/${pairing.pairing_id}/confirm`, {
      host_box_pub: mac.box.toString("base64"), host_sign_pub: mac.sign.toString("base64"), mac: hostMac, both_ways: false,
    });
    await expect(page.getByText("Paired with MacBook")).toBeVisible({ timeout: 20_000 });
    await page.getByRole("button", { name: "Open the chat" }).click();

    // MacBook is off (what shows at first is the next test's)
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toBeVisible({ timeout: 40_000 });

    // Switch computer: PC is on (a success dot), MacBook asleep (the hollow ring); PC's chat, then MacBook's offline page (P12)
    await switchComputer(page, "MacBook");
    await expect(menu.getByRole("button", { name: /^PC/ })).toContainText("On");
    await expect(menu.getByRole("button", { name: /^PC/ }).locator('.status-dot[data-status="success"]')).toHaveCount(1);
    await expect(menu.getByRole("button", { name: /^MacBook/ })).toContainText(/Asleep/);
    await expect(menu.getByRole("button", { name: /^MacBook/ }).locator('.status-dot[data-status="off"]')).toHaveCount(1);
    await menu.getByRole("button", { name: /^PC/ }).click();
    await chatsOf(page, "PC");
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toHaveCount(0);
    await switchComputer(page, "PC");
    await menu.getByRole("button", { name: /^MacBook/ }).click();
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toBeVisible({ timeout: 40_000 });
    await expect(page.getByRole("button", { name: "Check again" })).toBeVisible();
    await expect(page.getByText(HINT, { exact: true })).toHaveCount(0);
    // in the phone's frame: MacBook's name in the top bar, ☰ at its left, the page in the island
    await expect(page.locator(".phone-top .phone-title")).toHaveText("MacBook");
    await expect(page.locator(".phone-island").getByRole("heading", { name: "MacBook is offline" })).toBeVisible();
    await expect(page.locator(".topbar")).toHaveCount(0);
  });

  test("a computer that is off shows its offline page (P12) when opened, with 3.11's text, not the band (P13) over a chat that can't load", async ({ page, request }) => {
    test.setTimeout(150_000);
    const ready = await get<Ready>(request, "/ready");
    await signedInAndPaired(page, request);
    const mac = await macBook(request, ready.hostId);
    const pairing = await cloudCall<{ pairing_id: string }>(request, mac.token, "POST", "/pairings", {});
    const secret = randomBytes(8);
    await (await switchComputer(page, "PC")).getByRole("button", { name: "Add a computer" }).click();
    await typeCode(page, code(pairing.pairing_id, secret, hint(mac.id)));
    let join: { device_id: string; box_pub: string; sign_pub: string } | null = null;
    await expect.poll(async () => {
      const r = await request.get(`${CLOUD}/api/v1/pairings/${pairing.pairing_id}`, { headers: { Authorization: `Bearer ${mac.token}` } });
      join = r.ok() ? await r.json() : null;
      return !!join;
    }, { timeout: 20_000 }).toBe(true);
    await cloudCall(request, mac.token, "POST", `/pairings/${pairing.pairing_id}/confirm`, {
      host_box_pub: mac.box.toString("base64"), host_sign_pub: mac.sign.toString("base64"), both_ways: false,
      mac: macOf(secret, pairing.pairing_id, [Buffer.from("host"), Buffer.from(pairing.pairing_id), Buffer.from(mac.id), Buffer.from(join!.device_id),
        mac.box, mac.sign, Buffer.from(join!.box_pub, "base64"), Buffer.from(join!.sign_pub, "base64"), Buffer.from([0])]),
    });
    await page.getByRole("button", { name: "Open the chat" }).click();
    // QA round 2: a computer not reached yet shows Connecting… (no chat under it), then, after the handshake's 10 s, its
    // offline page (P12); the band (P13) is only for one that went offline while its chat was open
    await expect(page.getByRole("heading", { name: "Connecting to MacBook…" })).toBeVisible({ timeout: 5_000 });
    await expect(page.getByText(HINT, { exact: true })).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toBeVisible({ timeout: 20_000 });
    // in the phone's frame (GA-398 merged): ☰ and MacBook's name with ⌄ in the top bar (HT-146), P12 in the island, no desktop bar
    await expect(page.locator(".phone-top .phone-computer")).toHaveAttribute("aria-label", "MacBook. Switch computer");
    await expect(page.locator(".phone-top .phone-title")).toHaveText("MacBook");
    await expect(page.locator(".phone-island .host-off")).toBeVisible();
    await expect(page.locator(".topbar")).toHaveCount(0);
    await expect(page.getByText("MacBook went offline at")).toHaveCount(0);
    await expect(page.getByText(HINT, { exact: true })).toHaveCount(0);
    await expect(page.getByText("Error: MacBook is offline.")).toHaveCount(0);
    // GA-321 P12: the title, then 3.11's text (src/lib/remote.ts offlineText), as GA-317's offline page has it; not the title again
    const text = page.locator(".host-off-text");
    await expect(text).toContainText("Its projects are on MacBook, and Hersir keeps no copies of them, so they open again when MacBook is on, awake and running Hersir.");
    await expect(text).toContainText(/^Since /);
    await expect(text).not.toHaveText("MacBook is offline.");
    // Check again tries MacBook again: Connecting…, then the offline page, still with no band
    await page.getByRole("button", { name: "Check again" }).click();
    await expect(page.getByRole("heading", { name: "Connecting to MacBook…" })).toBeVisible({ timeout: 5_000 });
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toBeVisible({ timeout: 20_000 });
    await expect(page.getByRole("button", { name: "Check again" })).toBeVisible();
    await expect(page.getByText("MacBook went offline at")).toHaveCount(0);
  });

  test("after a reload every computer is tried: Switch computer says PC is on and MacBook, which is off, is asleep, whichever one shows", async ({ page, request, browserName }) => {
    test.skip(browserName !== "chromium", "a reload reads the stored keys, which Playwright's WebKit on Linux can't");
    test.setTimeout(150_000);
    const ready = await get<Ready>(request, "/ready");
    await signedInAndPaired(page, request);
    const mac = await macBook(request, ready.hostId);
    const pairing = await cloudCall<{ pairing_id: string }>(request, mac.token, "POST", "/pairings", {});
    const secret = randomBytes(8);
    await (await switchComputer(page, "PC")).getByRole("button", { name: "Add a computer" }).click();
    await typeCode(page, code(pairing.pairing_id, secret, hint(mac.id)));
    let join: { device_id: string; box_pub: string; sign_pub: string } | null = null;
    await expect.poll(async () => {
      const r = await request.get(`${CLOUD}/api/v1/pairings/${pairing.pairing_id}`, { headers: { Authorization: `Bearer ${mac.token}` } });
      join = r.ok() ? await r.json() : null;
      return !!join;
    }, { timeout: 20_000 }).toBe(true);
    await cloudCall(request, mac.token, "POST", `/pairings/${pairing.pairing_id}/confirm`, {
      host_box_pub: mac.box.toString("base64"), host_sign_pub: mac.sign.toString("base64"), both_ways: false,
      mac: macOf(secret, pairing.pairing_id, [Buffer.from("host"), Buffer.from(pairing.pairing_id), Buffer.from(mac.id), Buffer.from(join!.device_id),
        mac.box, mac.sign, Buffer.from(join!.box_pub, "base64"), Buffer.from(join!.sign_pub, "base64"), Buffer.from([0])]),
    });
    await expect(page.getByText("Paired with MacBook")).toBeVisible({ timeout: 20_000 });
    expect((await stored(page)).hosts.map((h) => h.name).sort()).toEqual(["MacBook", "PC"]);

    // back to PC's chat, then a reload: MacBook isn't opened, yet Switch computer knows it is off
    await page.getByRole("button", { name: "Open the chat" }).click();
    await (await switchComputer(page, "MacBook")).getByRole("button", { name: /^PC/ }).click();
    await chatsOf(page, "PC");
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

    // the fixture's phone, already paired with PC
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

/** The device registrations the browser sent (`POST /api/v1/devices`): their ids and public keys. */
const registrations = (sent: Sent[]) => sent.filter((s) => s.method === "POST" && s.url === `${CLOUD}/api/v1/devices`)
  .map((s) => JSON.parse(s.body) as { device_id: string; box_pub: string; sign_pub: string; name: string });

test.describe("HT-147: sign-in in the PWA", () => {
  test("A1: Continue with Google sends the tab to /oauth/authorize with via=google and everything else as with email; the fake, which ignores via, signs in as before", async ({ page, request }) => {
    test.setTimeout(120_000);
    await page.goto(`${SIGN_IN_PWA}/`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText(A1_TEXT)).toBeVisible();
    // no promise of boards and cards, no No account yet line, no Sign in to Hersir Cloud
    await expect(page.locator("main")).not.toContainText(/boards|cards|No account yet|Sign in to Hersir Cloud/);
    await expect(page.getByText("Use the account your computer signs in with.")).toBeVisible();

    // Continue with email: the authorize address, without via
    await page.getByRole("button", { name: "Continue with email", exact: true }).click();
    await page.waitForURL((u) => u.origin === CLOUD);
    const email = new URL(page.url());
    expect(email.pathname).toBe("/oauth/authorize");
    expect(email.searchParams.has("via")).toBe(false);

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
    // signed in: S3, a phone with no computers yet
    await expect(page.getByRole("heading", { name: "Pair with a computer" })).toBeVisible({ timeout: 20_000 });
  });

  test("A5: a sign-in that ran out, then a token Hersir Cloud refuses (401 signed_out), keep PC; signing in again brings it back without pairing", async ({ page, request, browserName }) => {
    test.skip(browserName !== "chromium", "a reload reads the stored keys, which Playwright's WebKit on Linux can't");
    test.setTimeout(180_000);
    const sent = watch(page.context());
    const ready = await get<Ready>(request, "/ready");
    const id = await signedInAndPaired(page, request);
    const pairsBefore = (await get<{ hostId: string; deviceId: string }[]>(request, "/pairs")).filter((p) => p.deviceId === id);
    expect(pairsBefore).toEqual([{ hostId: ready.hostId, deviceId: id }]);

    for (const how of ["ran out", "refused"] as const) {
      // the token's end has passed, or Hersir Cloud doesn't know the token (401 signed_out, not removed)
      await patchToken(page, how === "ran out" ? { expiresAt: Date.now() - 60_000 } : { token: `hcd_${randomBytes(16).toString("hex")}`, expiresAt: Date.now() + 86_400_000 });
      await page.reload();
      await expect(page.getByRole("heading", { name: A5_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
      await expect(page.getByText("Your sign-in on this phone ran out. PC stays paired: sign in and it's back.")).toBeVisible();
      await expect(page.locator(".web-kept li")).toHaveText(["PCPaired with this phone"]);
      await expect(page.getByText(`You signed in as ${(await get<SignInInfo>(request, "/signin")).email}.`)).toBeVisible();
      await expect(page.getByText(REMOVED_FROM_CLOUD)).toHaveCount(0);
      // the keys and PC stay; only the token went
      const db = await stored(page);
      expect(db.box?.isCryptoKey, how).toBe(true);
      expect(db.sign?.isCryptoKey, how).toBe(true);
      expect(db.device?.deviceId, how).toBe(id);
      expect(db.hosts, how).toEqual([{ hostId: ready.hostId, name: "PC", boxPub: 32 }]);

      // signing in again: straight back to PC's chat, as the same device, without pairing
      await signIn(page, request, { title: A5_TITLE });
      await chatsOf(page, "PC");
      await expect(page.getByRole("heading", { name: "Pair with a computer" })).toHaveCount(0);
      await messageChief(page, `Back after it ${how} ${randomBytes(3).toString("hex")}`);
      const after = await stored(page);
      expect(after.device?.deviceId, how).toBe(id);
      expect(after.hosts.map((h) => h.hostId), how).toEqual([ready.hostId]);
    }

    // three registrations (the first sign-in and two again), all as the same device with the same keys; no second pairing
    const regs = registrations(sent);
    expect(regs).toHaveLength(3);
    expect(new Set(regs.map((r) => r.device_id))).toEqual(new Set([id]));
    expect(new Set(regs.map((r) => r.box_pub)).size).toBe(1);
    expect(new Set(regs.map((r) => r.sign_pub)).size).toBe(1);
    expect(sent.filter((s) => s.method === "POST" && /\/api\/v1\/pairings\/[^/]+\/join$/.test(s.url))).toHaveLength(1);
    expect((await get<{ hostId: string; deviceId: string }[]>(request, "/pairs")).filter((p) => p.deviceId === id)).toEqual(pairsBefore);
    // and a reload after it: still signed in and paired
    await page.reload();
    await chatsOf(page, "PC");
  });

  test("S2: Sign out asks in a sheet with its grabber and the README's words; Cancel keeps everything; Sign out forgets PC and shows A6, and signing in again needs a pairing", async ({ page, request, browserName }) => {
    test.setTimeout(150_000);
    const sent = watch(page.context());
    const id = await signedInAndPaired(page, request);

    // Settings (no reload: WebKit can't read the stored keys back)
    await page.evaluate(() => { location.hash = "#/settings"; });
    await expect(page.locator(".phone-top .phone-title")).toHaveText("Settings", { timeout: 20_000 });
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    const sheet = page.getByRole("alertdialog", { name: S2_TITLE });
    await expect(sheet).toBeVisible();
    await expect(sheet.locator(".sheet-grabber")).toBeVisible();
    await expect(sheet).toHaveAccessibleDescription("This phone forgets PC. To use it here again, sign in and pair it.");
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

    // Sign out: A6, which names what this phone forgot
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await sheet.getByRole("button", { name: "Sign out", exact: true }).click();
    await expect(page.getByRole("heading", { name: A6_TITLE, exact: true })).toBeVisible({ timeout: 20_000 });
    await expect(page.getByText("This phone forgot PC. Sign in, then pair a computer to use it here again.")).toBeVisible();
    await expect(page.locator(".web-ways button")).toHaveText(["Continue with Google", "Continue with email"]);
    if (browserName === "chromium") {
      expect(await stored(page)).toMatchObject({ box: undefined, sign: undefined, device: null, hosts: [] });
    }

    // signing in again: a new device with new keys, and Pair with a computer, not PC's chat
    await signIn(page, request, { title: A6_TITLE });
    await expect(page.getByRole("heading", { name: "Pair with a computer" })).toBeVisible({ timeout: 20_000 });
    await expect(page.locator(".web-app.phone .composer-editor")).toHaveCount(0);
    const regs = registrations(sent);
    expect(regs).toHaveLength(2);
    expect(regs[0].device_id).toBe(id);
    expect(regs[1].device_id).not.toBe(id);
    expect(regs[1].box_pub).not.toBe(regs[0].box_pub);
    expect(regs[1].sign_pub).not.toBe(regs[0].sign_pub);
  });
});

// ---- MacBook, a second computer of the account, played here ----

/** A call to the fake Hersir Cloud's API with a device's token. */
async function cloudCall<T = unknown>(request: APIRequestContext, token: string, method: string, path: string, body: unknown): Promise<T> {
  const r = await request.fetch(`${CLOUD}/api/v1${path}`, { method, headers: { Authorization: `Bearer ${token}`, Accept: "application/json" }, data: body });
  expect(r.ok(), `${method} ${path}: ${r.status()} ${await r.text()}`).toBe(true);
  const text = await r.text();
  return (text ? JSON.parse(text) : null) as T;
}

/** The 3 bits that tell which computer showed a code (pairing.rs): SHA-256 of its id, first byte, 3 lowest bits. */
const hint = (id: string) => createHash("sha256").update(id.toLowerCase()).digest()[0] & 7;

/** MacBook signs in (the desktop's client, which the fake signs in at once) and registers as a desktop, with an id whose
 *  hint isn't PC's, so its code points at it. */
async function macBook(request: APIRequestContext, pcId: string) {
  let id = randomUUID();
  while (hint(id) === hint(pcId)) id = randomUUID();
  const verifier = b64url(randomBytes(32));
  const redirect = "http://127.0.0.1:9/callback";
  const q = new URLSearchParams({
    response_type: "code", client_id: DESKTOP_CLIENT, redirect_uri: redirect, scope: "device:register", state: "s",
    code_challenge: b64url(createHash("sha256").update(verifier).digest()), code_challenge_method: "S256",
  });
  const back = await request.get(`${CLOUD}/oauth/authorize?${q}`, { maxRedirects: 0 });
  const code = new URL(back.headers().location).searchParams.get("code")!;
  const tokenAnswer = await request.post(`${CLOUD}/oauth/token`, {
    form: { grant_type: "authorization_code", client_id: DESKTOP_CLIENT, redirect_uri: redirect, code_verifier: verifier, code },
  });
  expect(tokenAnswer.ok(), await tokenAnswer.text()).toBe(true);
  const browser = ((await tokenAnswer.json()) as { access_token: string }).access_token;
  const [box, sign] = [randomBytes(32), randomBytes(32)];
  const r = await request.post(`${CLOUD}/api/v1/devices`, {
    headers: { Authorization: `Bearer ${browser}`, Accept: "application/json" },
    data: { device_id: id, name: "MacBook", platform: "macos", app_version: VERSION, kind: "desktop", box_pub: box.toString("base64"), sign_pub: sign.toString("base64") },
  });
  expect(r.ok(), await r.text()).toBe(true);
  const token = ((await r.json()) as { device_token: string }).device_token;
  // its Use from other devices is on; it is off (asleep, or Hersir isn't running), so no session answers
  await cloudCall(request, token, "PUT", "/devices/me", { remote_on: true });
  return { id, token, box, sign };
}

const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/** A pairing code as pairing.rs shows it: HP- and 40 characters in fours, the pairing id's 16 bytes, the secret's 8 and the
 *  host's hint, 5 bits each, then a check character (Luhn mod 32). */
function code(pairingId: string, secret: Buffer, hostHint: number): string {
  const bytes = Buffer.concat([Buffer.from(pairingId.replace(/-/g, ""), "hex"), secret]);
  let bits = "";
  for (const b of bytes) bits += b.toString(2).padStart(8, "0");
  bits += hostHint.toString(2).padStart(3, "0");
  const values: number[] = [];
  for (let i = 0; i < bits.length; i += 5) values.push(parseInt(bits.slice(i, i + 5), 2));
  let sum = 0;
  for (let i = 0; i < values.length; i++) {
    let add = values[values.length - 1 - i];
    if (i % 2 === 0) { add *= 2; add = Math.floor(add / 32) + (add % 32); }
    sum += add;
  }
  values.push((32 - (sum % 32)) % 32);
  const text = values.map((v) => ALPHABET[v]).join("");
  return `HP-${text.match(/.{1,4}/g)!.join("-")}`;
}

/** HMAC-SHA256 under HKDF-SHA256(salt "hersir-pair-1", the secret, info the pairing id) over fields, each as its length (2
 *  bytes, big-endian) and its bytes: base64. */
function macOf(secret: Buffer, pairingId: string, parts: Buffer[]): string {
  const key = Buffer.from(hkdfSync("sha256", secret, Buffer.from("hersir-pair-1"), Buffer.from(pairingId.toLowerCase()), 32));
  const h = createHmac("sha256", key);
  for (const p of parts) h.update(Buffer.from([p.length >> 8, p.length & 0xff])).update(p);
  return h.digest("base64");
}

/** The device's MAC on its join. */
function deviceMac(secret: Buffer, pairingId: string, d: { deviceId: string; name: string; kind: string; box: string; sign: string }): string {
  return macOf(secret, pairingId, [Buffer.from("device"), Buffer.from(pairingId.toLowerCase()), Buffer.from(d.deviceId.toLowerCase()), Buffer.from(d.name),
    Buffer.from(d.kind), Buffer.from(d.box, "base64"), Buffer.from(d.sign, "base64")]);
}
