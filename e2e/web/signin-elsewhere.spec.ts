// HT-172 QA: the PWA's sign-in where Brave and Safari take it, end to end in Chromium and WebKit, against the fake Hersir
// Cloud (playwright.config.ts's third server, SIGN_IN_PWA, as signin.spec.ts):
// - Hersir Cloud's answer opens in another tab of the same browser: a new page of the same context, so the same
//   localStorage and an empty sessionStorage. The sign-in on its way is found there by its state, and only once.
// - Hersir Cloud's refusal (`/callback?error=…&error_description=…&state=…`): one sentence of the PWA's own and one
//   button, the way it started, which starts that sign-in again; never A1, never the description.
// - Chromium with third-party cookies and storage blocked (Brave's default; Chrome's own setting in a profile of its own):
//   signing in, in the same tab and in another one, works as before.
// The fake ignores `via` and shows its own email and password pages for both ways (HT-147); what Hersir Cloud does with
// `via` is its own card. A tab is moved by catching the fake's answer to the authenticator's code (its 302 to
// /callback) and opening that address in a new page, as Brave on a phone does with an app link.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromium, expect, test, type APIRequestContext, type BrowserContext, type Page } from "@playwright/test";
import { CLOUD, CONTROL, SIGN_IN_PWA } from "../../playwright.config";

type SignInInfo = { clientId: string; email: string; password: string; code: string };

const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const PHONE = { userAgent: IPHONE, viewport: { width: 375, height: 812 } };
test.use(PHONE);

const A1_TITLE = "Hersir on your phone";
const A1_TEXT = "Chat with the Chief on your computer and answer what waits for you, from anywhere.";
const DENIED = "You didn't let Hersir on this phone sign in.";
const NOT_NOW = "Hersir Cloud couldn't sign you in just now.";
const NOT_SIGNED_IN = "Hersir Cloud didn't sign you in.";
/** Signed in, a phone with no computers yet: the account has one, PC, so P1 is skipped and PC asks (HT-148's P2). */
const P2 = "Add this phone on PC";
const WAY = { email: "Continue with email", google: "Continue with Google" } as const;

async function get<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.get(`${CONTROL}${path}`);
  expect(r.ok(), `GET ${path}: ${r.status()}`).toBe(true);
  return (await r.json()) as T;
}

async function post(request: APIRequestContext, path: string) {
  const r = await request.post(`${CONTROL}${path}`, { timeout: 45_000 });
  expect(r.ok(), `POST ${path}: ${r.status()} ${await r.text()}`).toBe(true);
}

/** Uncaught errors and CSP violations of every page a test opens, checked after it. */
const problems: string[] = [];
async function watch(page: Page) {
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) problems.push(`uncaught: ${e.message}`); });
  await page.exposeFunction("__cspViolation", (v: string) => { problems.push(`CSP: ${v}`); });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => {
      (window as unknown as { __cspViolation(v: string): void }).__cspViolation(`${e.violatedDirective} ${e.blockedURI}`);
    });
  });
}

// PC asks about no request an earlier test left (each signed-in phone asks PC, HT-148)
test.beforeEach(async ({ page, request }) => {
  problems.length = 0;
  await post(request, "/pair/request/clear");
  await watch(page);
});
test.afterEach(async ({ request }) => {
  await post(request, "/pair/request/clear");
  expect(problems, "no CSP violation and no uncaught error").toEqual([]);
});

/** What this origin keeps of sign-ins on their way: localStorage's hersir-sign-in:<state> keys, and sessionStorage's. */
const pending = (page: Page) => page.evaluate(() => {
  const keys = (s: Storage) => Array.from({ length: s.length }, (_, i) => s.key(i)!).filter((k) => k.startsWith("hersir-sign-in")).sort();
  return { local: keys(localStorage), session: keys(sessionStorage) };
});

/** A1's `via` button, then the fake Hersir Cloud's pages (email and password, the authenticator's code). The fake's answer
 *  (its 302 to /callback) is caught: the tab shows a page of its own instead, as when Hersir Cloud's answer opens elsewhere.
 *  Returns the authorize request's query and the /callback address. */
async function signInElsewhere(page: Page, request: APIRequestContext, via: "email" | "google"): Promise<{ authorize: URLSearchParams; callback: string }> {
  const who = await get<SignInInfo>(request, "/signin");
  await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
  await page.getByRole("button", { name: WAY[via], exact: true }).click();
  await page.waitForURL((u) => u.origin === CLOUD);
  const authorize = new URL(page.url()).searchParams;
  await page.getByLabel("Email address").fill(who.email);
  await page.getByLabel("Password").fill(who.password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Your authenticator's code" })).toBeVisible();
  let callback = "";
  await page.route(`${CLOUD}/two-factor-challenge`, async (route) => {
    const r = await route.fetch({ maxRedirects: 0 });
    callback = r.headers().location ?? "";
    await route.fulfill({ status: 200, contentType: "text/html", body: "<!doctype html><title>elsewhere</title><p>Hersir Cloud's answer opened in another tab.</p>" });
  });
  await page.getByLabel("Code from your app").fill(who.code);
  await page.getByRole("button", { name: "Continue", exact: true }).click();
  await expect(page.getByText("Hersir Cloud's answer opened in another tab.")).toBeVisible();
  expect(callback.startsWith(`${SIGN_IN_PWA}/callback?code=`), callback).toBe(true);
  return { authorize, callback };
}

/** Opens `url` in a new tab of the same browser: the same localStorage, its own (empty) sessionStorage. */
async function otherTab(context: BrowserContext, url: string): Promise<Page> {
  const tab = await context.newPage();
  await watch(tab);
  await tab.goto(url);
  return tab;
}

test.describe("HT-172: sign-in where Brave and Safari take it", () => {
  for (const via of ["email", "google"] as const) {
    test(`${via}: Hersir Cloud's answer in another tab finishes the sign-in, found by its state in localStorage, and used once`, async ({ page, context, request }) => {
      test.setTimeout(120_000);
      await page.goto(`${SIGN_IN_PWA}/`);
      const { authorize, callback } = await signInElsewhere(page, request, via);
      const state = authorize.get("state")!;
      expect(authorize.getAll("via")).toEqual([via]);
      expect(state).toMatch(via === "google" ? /^g\./ : /^e\./);
      expect(new URL(callback).searchParams.get("state")).toBe(state);

      const tab = await otherTab(context, callback);
      await expect(tab.getByRole("heading", { name: P2, exact: true })).toBeVisible({ timeout: 30_000 });
      expect(await pending(tab), "used once: nothing waits any more, in either storage").toEqual({ local: [], session: [] });
      await tab.close();
    });
  }

  test("two sign-ins started in two tabs: the first one's answer, in a third tab, finishes it, and the second waits for its own", async ({ page, context, request }) => {
    test.setTimeout(120_000);
    await page.goto(`${SIGN_IN_PWA}/`);
    const second = await context.newPage();
    await watch(second);
    await second.goto(`${SIGN_IN_PWA}/`);
    await expect(second.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
    await second.getByRole("button", { name: WAY.google, exact: true }).click();
    await second.waitForURL((u) => u.origin === CLOUD);
    const secondState = new URL(second.url()).searchParams.get("state")!;

    const { authorize, callback } = await signInElsewhere(page, request, "email");
    expect(authorize.get("state")).not.toBe(secondState);
    const tab = await otherTab(context, callback);
    await expect(tab.getByRole("heading", { name: P2, exact: true })).toBeVisible({ timeout: 30_000 });
    expect((await pending(tab)).local, "the second tab's sign-in still waits, under its own state").toEqual([`hersir-sign-in:${secondState}`]);
    await second.close();
    await tab.close();
  });

  test("a refusal at /callback?error= shows one sentence and one button, the way it started, which starts the same sign-in again; never A1", async ({ page, request }) => {
    test.setTimeout(120_000);
    // Continue with Google, and Hersir Cloud refuses it: access_denied, with a description of its own
    await page.goto(`${SIGN_IN_PWA}/`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
    await page.getByRole("button", { name: WAY.google, exact: true }).click();
    await page.waitForURL((u) => u.origin === CLOUD);
    const state = new URL(page.url()).searchParams.get("state")!;
    await page.goto(`${SIGN_IN_PWA}/callback?${new URLSearchParams({ error: "access_denied", error_description: "Call +31 555 0100 to unlock your account", state })}`);
    await expect(page.getByRole("heading", { name: DENIED, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole("alert")).toContainText(DENIED);
    await expect(page.getByRole("button")).toHaveText([WAY.google]);
    await expect(page.locator("body")).not.toContainText(/\+31|unlock|Hersir on your phone|Chat with the Chief|Use the account/);
    expect(new URL(page.url()).pathname, "the address leaves /callback").toBe("/");
    expect(await pending(page), "the refused sign-in goes").toEqual({ local: [], session: [] });
    // the button starts the same way again, with a new state
    await page.getByRole("button", { name: WAY.google, exact: true }).click();
    await page.waitForURL((u) => u.origin === CLOUD);
    const again = new URL(page.url());
    expect(again.pathname).toBe("/oauth/authorize");
    expect(again.searchParams.getAll("via")).toEqual(["google"]);
    expect(again.searchParams.get("state")).toMatch(/^g\./);
    expect(again.searchParams.get("state")).not.toBe(state);
    // ... and it signs in as before
    const who = await get<SignInInfo>(request, "/signin");
    await page.getByLabel("Email address").fill(who.email);
    await page.getByLabel("Password").fill(who.password);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await page.getByLabel("Code from your app").fill(who.code);
    await page.getByRole("button", { name: "Continue", exact: true }).click();
    await page.waitForURL((u) => u.origin === SIGN_IN_PWA);
    await expect(page.getByRole("heading", { name: P2, exact: true })).toBeVisible({ timeout: 30_000 });
  });

  test("a refusal whose sign-in this browser doesn't have: the sentence for its error and the way from its state, else email", async ({ page }) => {
    const cases: [Record<string, string>, string, string][] = [
      [{ error: "server_error", state: "e.unknown" }, NOT_NOW, WAY.email],
      [{ error: "temporarily_unavailable", state: "g.unknown" }, NOT_NOW, WAY.google],
      [{ error: "invalid_request", error_description: "<b>bold</b>" }, NOT_SIGNED_IN, WAY.email],
    ];
    for (const [q, sentence, button] of cases) {
      await page.goto(`${SIGN_IN_PWA}/callback?${new URLSearchParams(q)}`);
      await expect(page.getByRole("heading", { name: sentence, exact: true }), JSON.stringify(q)).toBeVisible({ timeout: 30_000 });
      await expect(page.getByRole("button"), JSON.stringify(q)).toHaveText([button]);
      await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toHaveCount(0);
      await expect(page.locator("body")).not.toContainText("bold");
    }
    // a plain start afterwards is A1 again, with both ways
    await page.goto(`${SIGN_IN_PWA}/`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText(A1_TEXT)).toBeVisible();
    await expect(page.locator(".web-ways button")).toHaveText([WAY.google, WAY.email]);
  });
});

test.describe("HT-172: Chromium with third-party cookies and storage blocked", () => {
  test.skip(({ browserName }) => browserName !== "chromium", "a Chromium setting");

  /** What a frame of another site gets in `where`: unpartitioned storage (`document.hasStorageAccess()`), and whether its
   *  localStorage works. */
  async function thirdPartyAccess(where: { newPage(): Promise<Page> }): Promise<{ access: boolean; localStorage: string }> {
    const probe = await where.newPage();
    try {
      await probe.route("http://localhost:1/top", (r) => r.fulfill({ contentType: "text/html", body: `<!doctype html><iframe src="${CLOUD}/third-party-probe"></iframe>` }));
      await probe.route(`${CLOUD}/third-party-probe`, (r) => r.fulfill({ contentType: "text/html", body: "<!doctype html><p>probe</p>" }));
      await probe.goto("http://localhost:1/top");
      await expect.poll(() => probe.frames().some((f) => f.url().startsWith(CLOUD))).toBe(true);
      const frame = probe.frames().find((f) => f.url().startsWith(CLOUD))!;
      await frame.waitForLoadState();
      return await frame.evaluate(async () => ({
        access: await document.hasStorageAccess(),
        localStorage: (() => { try { localStorage.setItem("probe", "1"); return "works"; } catch (e) { return (e as Error).name; } })(),
      }));
    } finally {
      await probe.close();
    }
  }

  /** Chromium with Chrome's own Block third-party cookies (Settings → Privacy; what Brave does by default), in a new
   *  profile `name`. */
  async function blockedChromium(name: string): Promise<BrowserContext> {
    const profile = test.info().outputPath(name);
    mkdirSync(join(profile, "Default"), { recursive: true });
    writeFileSync(join(profile, "Default", "Preferences"), JSON.stringify({ profile: { cookie_controls_mode: 1, block_third_party_cookies: true } }));
    // the full Chromium's new headless mode: the headless shell Playwright uses by default doesn't apply the setting
    return chromium.launchPersistentContext(profile, { channel: "chromium", headless: true, ...PHONE, args: ["--test-third-party-cookie-phaseout"] });
  }

  test("the setting holds: a frame of another site gets storage in Playwright's own Chromium, and none in this one", async ({ browser }) => {
    expect(await thirdPartyAccess(browser), "Playwright's own Chromium allows third-party storage").toEqual({ access: true, localStorage: "works" });
    const context = await blockedChromium("probe");
    try {
      expect(await thirdPartyAccess(context), "this Chromium blocks third-party cookies and storage").toEqual({ access: false, localStorage: "SecurityError" });
    } finally {
      await context.close();
    }
  });

  test("signing in in the same tab works as before", async ({ request }) => {
    test.setTimeout(120_000);
    const context = await blockedChromium("same-tab");
    try {
      const page = context.pages()[0] ?? await context.newPage();
      await watch(page);
      await page.goto(`${SIGN_IN_PWA}/`);
      const who = await get<SignInInfo>(request, "/signin");
      await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
      await page.getByRole("button", { name: WAY.email, exact: true }).click();
      await page.waitForURL((u) => u.origin === CLOUD);
      expect(new URL(page.url()).searchParams.getAll("via")).toEqual(["email"]);
      await page.getByLabel("Email address").fill(who.email);
      await page.getByLabel("Password").fill(who.password);
      await page.getByRole("button", { name: "Sign in", exact: true }).click();
      await page.getByLabel("Code from your app").fill(who.code);
      await page.getByRole("button", { name: "Continue", exact: true }).click();
      await page.waitForURL((u) => u.origin === SIGN_IN_PWA);
      await expect(page.getByRole("heading", { name: P2, exact: true })).toBeVisible({ timeout: 30_000 });
      expect(await pending(page)).toEqual({ local: [], session: [] });
    } finally {
      await context.close();
    }
  });

  test("signing in with Hersir Cloud's answer in another tab works as before", async ({ request }) => {
    test.setTimeout(120_000);
    const context = await blockedChromium("other-tab");
    try {
      const first = context.pages()[0] ?? await context.newPage();
      await watch(first);
      await first.goto(`${SIGN_IN_PWA}/`);
      const { callback } = await signInElsewhere(first, request, "google");
      const tab = await otherTab(context, callback);
      await expect(tab.getByRole("heading", { name: P2, exact: true })).toBeVisible({ timeout: 30_000 });
      expect(await pending(tab)).toEqual({ local: [], session: [] });
    } finally {
      await context.close();
    }
  });
});
