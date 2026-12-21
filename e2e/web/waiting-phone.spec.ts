// HT-152 QA (design/pwa-2/README.md, *The chat* 9; Figma Giz-AI W1 to W3): Waiting for you as a place of its own on a
// phone, in Chromium and WebKit with Playwright's mobile emulation at 375 × 812 and 430 × 932, against PC through the fake
// Hersir Cloud (as shell-phone.spec.ts).
// - W1: the hourglass in the Places bar opens #/waiting: ☰, "Waiting for you", "N things on PC" and a row per thing with
//   the needs dot, who ("The Chief asks"), how long ago ("just now") and its text; the newest at the bottom.
// - W2: a row opens #/waiting/<id>: Back, who asks in the top bar, no Places bar, and the thing as its block with its
//   ready answer as a button.
// - W3: the answer goes to PC as the chat's would (the one chat gets it as your message), the phone is back on the list,
//   which drops it and says "Sent to the Chief: Yes.", and Waiting's count in the Places bar is one less.
// - The chat has no pill above its text box ("1 waiting for you · 1 of 1"); the waiting block stays in the chat.
// web_host's `POST /item?word=<w>` has the Chief ask "Shall I go on with <w>?" in the one chat, with the ready answer Yes.
// The permission question and a card in Review aren't made by web_host: components/phone/PhoneWaiting.test.tsx has them.
import { randomBytes } from "node:crypto";
import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { CONTROL } from "../../playwright.config";

const HINT = "Message the Chief";
const SIZES = [{ width: 375, height: 812 }, { width: 430, height: 932 }] as const;

test.use({ viewport: SIZES[0], isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

/** Every CSP violation and uncaught error of the page, checked after each test (as phone.spec.ts). */
const problems = new WeakMap<Page, string[]>();

test.beforeEach(async ({ page }) => {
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

async function control<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.post(`${CONTROL}${path}`);
  expect(r.ok(), `${path}: ${r.status()} ${await r.text()}`).toBe(true);
  return (await r.json()) as T;
}
const ask = (request: APIRequestContext, word: string) => control<{ id: string; thread: string }>(request, `/item?word=${word}`);

const top = (page: Page) => page.locator(".web-app.phone .phone-top");
const title = (page: Page) => top(page).locator(".phone-title");
const places = (page: Page) => page.locator(".web-app.phone nav.places");
const waitingPlace = (page: Page) => places(page).getByRole("link", { name: /^Waiting for you/ });
const rows = (page: Page) => page.locator(".phone-waiting .pw-row");

/** Waiting's count in the Places bar, as screen readers hear it (0 without one). */
async function count(page: Page): Promise<number> {
  const name = (await waitingPlace(page).getAttribute("aria-label")) ?? "";
  return Number(/: (\d+)$/.exec(name)?.[1] ?? 0);
}

async function setTheme(page: Page, theme: "dark" | "light") {
  await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
}

/** The screenshots for review, at 375 × 812 only, in dark and light. */
async function shots(page: Page, info: { outputPath(n: string): string }, size: { width: number }, name: string) {
  if (size.width !== 375) return;
  for (const theme of ["dark", "light"] as const) {
    await setTheme(page, theme);
    await page.screenshot({ path: info.outputPath(`${name}-375-${theme}.png`) });
  }
  await setTheme(page, "dark");
}

async function openChat(page: Page) {
  await page.goto("/");
  await expect(page.locator(".app.web-app.phone")).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(title(page)).toHaveText("PC");
}

for (const size of SIZES) {
  test.describe(`${size.width} × ${size.height}`, () => {
    test.use({ viewport: size });

    test("Waiting for you: the list (W1), one thing open (W2), answered (W3); the count goes down and the chat has no pill", async ({ page, request }, info) => {
      const word = randomBytes(6).toString("hex");
      const asked = await ask(request, word);
      const question = `Shall I go on with ${word}?`;
      await openChat(page);

      // the chat: no pill above the text box, and the question waits at the chat's end, where it was asked
      await expect(page.getByText(question).first()).toBeVisible({ timeout: 30_000 });
      await expect(page.locator(".waiting-pill")).toHaveCount(0);
      await expect(page.getByText(/\d+ waiting for you/)).toHaveCount(0);
      await expect(waitingPlace(page).locator(".place-count .status-dot")).toBeVisible();

      // W1: the hourglass opens the list
      await waitingPlace(page).tap();
      await expect(page).toHaveURL(/#\/waiting$/);
      await expect(title(page)).toHaveText("Waiting for you");
      await expect(top(page).getByRole("button", { name: "Menu", exact: true })).toBeVisible();
      await expect(waitingPlace(page)).toHaveAttribute("aria-current", "page");
      const row = rows(page).filter({ hasText: question });
      await expect(row).toHaveCount(1, { timeout: 30_000 });
      const before = await count(page);
      expect(before).toBeGreaterThan(0);
      await expect(page.locator(".pw-count")).toHaveText(`${before} ${before === 1 ? "thing" : "things"} on PC`);
      await expect(rows(page)).toHaveCount(before);
      await expect(row.locator(".pw-who")).toHaveText("The Chief asks");
      await expect(row.locator(".pw-ago")).toHaveText("just now");
      await expect(row.locator(".pw-text")).toHaveText(question);
      await expect(row.locator(".status-dot")).toHaveAttribute("data-status", "needs");
      // the newest at the bottom
      await expect(rows(page).last()).toContainText(question);
      // at most two lines of text in a row
      const lines = await row.locator(".pw-text").evaluate((e) => {
        const s = getComputedStyle(e);
        return Math.round(e.getBoundingClientRect().height / parseFloat(s.lineHeight));
      });
      expect(lines).toBeLessThanOrEqual(2);
      await shots(page, info, size, "24-w1-waiting-list");

      // W2: the row opens the thing, one level down
      await row.tap();
      await expect(page).toHaveURL(new RegExp(`#/waiting/${encodeURIComponent(asked.id)}$`));
      await expect(title(page)).toHaveText("The Chief asks");
      await expect(top(page).getByRole("button", { name: "Back", exact: true })).toBeVisible();
      await expect(places(page)).toHaveCount(0);
      const block = page.locator(".phone-waiting .pb-ask");
      await expect(block).toContainText(question);
      await expect(block).toContainText("asked just now");
      const yes = block.getByRole("button", { name: "Yes", exact: true });
      await expect(yes).toBeVisible();
      await shots(page, info, size, "25-w2-waiting-one-open");

      // Back goes to the list, and the row opens it again
      await top(page).getByRole("button", { name: "Back", exact: true }).tap();
      await expect(page).toHaveURL(/#\/waiting$/);
      await rows(page).filter({ hasText: question }).tap();
      await expect(yes).toBeVisible();

      // W3: the answer goes to PC as the chat's; the list drops it and says what was sent; the count is one less
      await yes.tap();
      await expect(page).toHaveURL(/#\/waiting$/);
      await expect(page.locator(".pw-note")).toHaveText("Sent to the Chief: Yes.");
      await expect(rows(page).filter({ hasText: question })).toHaveCount(0);
      if (before > 1) await expect.poll(() => count(page)).toBe(before - 1);
      else await expect(waitingPlace(page).locator(".place-count")).toHaveCount(0);
      await shots(page, info, size, "26-w3-waiting-answered");
      await expect.poll(async () => {
        const chats = await (await request.get(`${CONTROL}/chat`)).json() as { id: string; messages: { role: string; text: string | null }[] }[];
        return chats.find((c) => c.id === asked.thread)?.messages.some((m) => m.role === "user" && m.text === "Yes") ?? false;
      }, { timeout: 30_000 }).toBe(true);
      // once PC's list is read again it is gone there too, and stays gone
      await expect(page.locator(".pw-note")).toBeHidden({ timeout: 15_000 });
      await expect(rows(page).filter({ hasText: question })).toHaveCount(0);
    });
  });
}
