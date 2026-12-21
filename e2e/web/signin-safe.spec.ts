// HT-173 QA: Brave on an iPhone ended a sign-in on Hersir Cloud's raw JSON ("Hersir Cloud only accepts PKCE with
// code_challenge_method=S256."), from an authorize request without its query. End to end in Chromium and WebKit (what
// Brave on iOS uses), against the fake Hersir Cloud (playwright.config.ts's third server, SIGN_IN_PWA), whose authorize
// refuses a request without `code_challenge_method=S256` word for word as Hersir Cloud's RequirePkceS256 does:
// - every authorize request a page of this spec sends is recorded with the fake's answer: each has `code_challenge` and
//   `code_challenge_method=S256`, and the fake never refuses one;
// - a page without `crypto.subtle` (not a secure context, or an old WebKit) stays and says "This browser can't sign in to
//   Hersir safely. Open app.hersir.dev in Safari.", on A1 and on the invite page;
// - a return to /callback that no sign-in on its way here matches, and a sign-in that never came back within 30 minutes,
//   show HT-172's sentence and the one way it started, never A1 with nothing said;
// - the service worker doesn't answer /callback: the browser asks the network for it as it is.
import { expect, test, type APIRequestContext, type Page, type Request } from "@playwright/test";
import { CLOUD, CONTROL, SIGN_IN_PWA } from "../../playwright.config";

type SignInInfo = { clientId: string; email: string; password: string; code: string };

const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
test.use({ userAgent: IPHONE, viewport: { width: 375, height: 812 } });

const A1_TITLE = "Hersir on your phone";
const UNSAFE = "This browser can't sign in to Hersir safely. Open app.hersir.dev in Safari.";
const STALE = "That sign-in was started elsewhere or too long ago. Sign in again.";
const HINT = "Hersir Cloud only accepts PKCE with code_challenge_method=S256.";
/** Signed in, a phone with no computers yet: PC asks (HT-148's P2). */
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

/** Every authorize request this test's pages sent, with the fake's status (302 to its sign-in or back; 400 refused). */
const authorizes: { url: string; status: number | null }[] = [];
const problems: string[] = [];
const isAuthorize = (r: Request) => r.url().startsWith(`${CLOUD}/oauth/authorize`);

async function watch(page: Page) {
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) problems.push(`uncaught: ${e.message}`); });
  page.on("requestfinished", async (r) => {
    if (isAuthorize(r)) authorizes.push({ url: r.url(), status: (await r.response())?.status() ?? null });
  });
  page.on("requestfailed", (r) => { if (isAuthorize(r)) authorizes.push({ url: r.url(), status: null }); });
}

/** A page whose browser has no crypto.subtle, as a page that isn't a secure context, or an old WebKit. */
async function withoutSubtle(page: Page) {
  await page.addInitScript(() => {
    Object.defineProperty(Crypto.prototype, "subtle", { configurable: true, get: () => undefined });
  });
}

const pendingKeys = (page: Page) => page.evaluate(() =>
  Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i)!).filter((k) => k.startsWith("hersir-sign-in")).sort());

test.beforeEach(async ({ page, request }) => {
  problems.length = 0;
  authorizes.length = 0;
  await post(request, "/pair/request/clear");
  await watch(page);
});
test.afterEach(async ({ request }) => {
  await post(request, "/pair/request/clear");
  expect(problems, "no uncaught error").toEqual([]);
  for (const a of authorizes) {
    const q = new URL(a.url).searchParams;
    expect(q.getAll("code_challenge_method"), a.url).toEqual(["S256"]);
    expect(q.get("code_challenge"), a.url).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(a.status, `the fake took ${a.url}`).not.toBe(400);
  }
});

test.describe("HT-173: the authorize request, always S256", () => {
  test("the fake refuses a bare authorize and a plain one with Hersir Cloud's own JSON; the PWA's own passes", async ({ page, request }) => {
    const base = { response_type: "code", client_id: "hersir-web-test", redirect_uri: `${SIGN_IN_PWA}/callback`, state: "e.x" };
    for (const q of [base, { ...base, code_challenge: "abc", code_challenge_method: "plain" }, { ...base, code_challenge_method: "S256" }]) {
      const r = await request.get(`${CLOUD}/oauth/authorize?${new URLSearchParams(q)}`, { maxRedirects: 0 });
      expect(r.status(), JSON.stringify(q)).toBe(400);
      expect(((await r.json()) as { hint: string }).hint).toBe(HINT);
    }
    // A1's two ways: each authorize passes, and the tab shows the fake's sign-in page, not its JSON
    for (const via of ["google", "email"] as const) {
      await page.goto(`${SIGN_IN_PWA}/`);
      await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
      await page.getByRole("button", { name: WAY[via], exact: true }).click();
      await page.waitForURL((u) => u.origin === CLOUD);
      await expect(page.getByLabel("Email address")).toBeVisible();
      await expect(page.locator("body")).not.toContainText(HINT);
      const q = new URL(page.url()).searchParams;
      expect(q.getAll("via")).toEqual([via]);
      expect(q.get("redirect_uri")).toBe(`${SIGN_IN_PWA}/callback`);
    }
    expect(authorizes).toHaveLength(2);
  });
});

test.describe("HT-173: a browser without crypto.subtle", () => {
  test("A1: both ways say so, the tab stays at app.hersir.dev and nothing is kept or sent", async ({ page }) => {
    await withoutSubtle(page);
    await page.goto(`${SIGN_IN_PWA}/`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
    expect(await page.evaluate(() => typeof crypto.subtle), "the init script took").toBe("undefined");
    for (const via of ["google", "email"] as const) {
      await page.getByRole("button", { name: WAY[via], exact: true }).click();
      await expect(page.getByText(UNSAFE, { exact: true })).toBeVisible();
      // the buttons work again for another try
      await expect(page.getByRole("button", { name: WAY[via], exact: true })).toBeEnabled();
    }
    await page.waitForTimeout(500);
    expect(new URL(page.url()).origin).toBe(SIGN_IN_PWA);
    expect(authorizes, "no authorize request").toEqual([]);
    expect(await pendingKeys(page), "no sign-in kept").toEqual([]);
  });

  test("the invite page, signed out: both ways say so, and the tab stays", async ({ page }) => {
    await withoutSubtle(page);
    await page.goto(`${SIGN_IN_PWA}/invite#t=some-token`);
    await expect(page.getByRole("button", { name: WAY.google, exact: true })).toBeVisible({ timeout: 45_000 });
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toHaveCount(0);
    for (const via of ["google", "email"] as const) {
      await page.getByRole("button", { name: WAY[via], exact: true }).click();
      await expect(page.getByText(UNSAFE, { exact: true })).toBeVisible();
    }
    await page.waitForTimeout(500);
    expect(new URL(page.url()).origin).toBe(SIGN_IN_PWA);
    expect(authorizes).toEqual([]);
    expect(await pendingKeys(page)).toEqual([]);
  });
});

test.describe("HT-173: a return that matches no sign-in says so, not A1", () => {
  test("/callback with a code for a state this browser has no sign-in for: the sentence and the way from its state; that button signs in", async ({ page, request }) => {
    test.setTimeout(120_000);
    for (const [q, way] of [
      [{ code: "c", state: "e.unknown" }, WAY.email],
      [{ code: "c" }, WAY.email],
      [{ code: "c", state: "g.unknown" }, WAY.google],
    ] as [Record<string, string>, string][]) {
      await page.goto(`${SIGN_IN_PWA}/callback?${new URLSearchParams(q)}`);
      await expect(page.getByRole("heading", { name: STALE, exact: true }), JSON.stringify(q)).toBeVisible({ timeout: 30_000 });
      await expect(page.getByRole("button"), JSON.stringify(q)).toHaveText([way]);
      await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toHaveCount(0);
      expect(new URL(page.url()).pathname, "the address leaves /callback").toBe("/");
    }
    // Try again: the same way, an authorize the fake takes, and signed in
    await page.getByRole("button", { name: WAY.google, exact: true }).click();
    await page.waitForURL((u) => u.origin === CLOUD);
    expect(new URL(page.url()).searchParams.getAll("via")).toEqual(["google"]);
    const who = await get<SignInInfo>(request, "/signin");
    await page.getByLabel("Email address").fill(who.email);
    await page.getByLabel("Password").fill(who.password);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await page.getByLabel("Code from your app").fill(who.code);
    await page.getByRole("button", { name: "Continue", exact: true }).click();
    await page.waitForURL((u) => u.origin === SIGN_IN_PWA);
    await expect(page.getByRole("heading", { name: P2, exact: true })).toBeVisible({ timeout: 30_000 });
    expect(authorizes).toHaveLength(1);
  });

  test("a sign-in that never came back within 30 minutes: opening the app says so once, with the way it started", async ({ page }) => {
    await page.goto(`${SIGN_IN_PWA}/`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
    await page.evaluate(() => {
      const at = Date.now() - 31 * 60_000;
      localStorage.setItem("hersir-sign-in:g.gone", JSON.stringify({ verifier: "v", state: "g.gone", server: "s", redirect: "r", at, via: "google" }));
    });
    await page.reload();
    await expect(page.getByRole("heading", { name: STALE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole("button")).toHaveText([WAY.google]);
    expect(await pendingKeys(page), "the old sign-in goes").toEqual([]);
    // once: the next start is A1 with both ways
    await page.reload();
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.locator(".web-ways button")).toHaveText([WAY.google, WAY.email]);
    // a sign-in on its way that is still fresh: A1, nothing said
    await page.evaluate(() => {
      localStorage.setItem("hersir-sign-in:e.fresh", JSON.stringify({ verifier: "v", state: "e.fresh", server: "s", redirect: "r", at: Date.now() - 60_000, via: "email" }));
    });
    await page.reload();
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole("heading", { name: STALE, exact: true })).toHaveCount(0);
  });
});

test.describe("HT-173: the service worker and /callback", () => {
  test("once the worker controls the page, / comes through it and /callback doesn't", async ({ page, browserName }) => {
    await page.goto(`${SIGN_IN_PWA}/`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
    await page.evaluate(async () => { await navigator.serviceWorker.ready; });
    await page.reload();
    await expect.poll(() => page.evaluate(() => !!navigator.serviceWorker.controller), { timeout: 15_000 }).toBe(true);
    const home = await page.goto(`${SIGN_IN_PWA}/`);
    test.skip(!home?.fromServiceWorker(), `${browserName} doesn't say which responses came from the worker`);
    const back = await page.goto(`${SIGN_IN_PWA}/callback?${new URLSearchParams({ code: "c", state: "e.unknown" })}`);
    expect(back?.fromServiceWorker(), "/callback is the network's, not the worker's").toBe(false);
    expect(back?.url()).toBe(`${SIGN_IN_PWA}/callback?code=c&state=e.unknown`);
    await expect(page.getByRole("heading", { name: STALE, exact: true })).toBeVisible({ timeout: 30_000 });
  });
});
