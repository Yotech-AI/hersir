// HT-146 QA: the phone's shell (design/pwa-2/README.md, C8 to C10 and the part Places), in Chromium and WebKit with
// Playwright's mobile emulation at 375 × 812 and 430 × 932, against PC through the fake Hersir Cloud (as phone.spec.ts).
// - The Places bar, 52 high under the text box: Chat, Waiting for you with its count (needs, with its dot, on needs-soft)
//   and Board, 22 px icons without labels, each named for screen readers; the current one on a raised-2 pill. It hides
//   while the keyboard is up (a resized viewport, as Android's keyboard does it). The board is the read-only board since
//   HT-153 (readonly-board-phone.spec.ts); Waiting for you is its list since HT-152 (waiting-phone.spec.ts).
// - The side menu (C9) from ☰: Search chats and cards, the four latest earlier chats, All earlier chats, and you at its foot,
//   which opens Settings one level down (Back, no Places bar). A search hit opens its chat at the message, marked.
// - Switch computer (C10): its grabber drags it down to close it; a short drag puts it back.
// web_host's `POST /earlier?word=<w>` makes an earlier chat ("Earlier chat <w>") and `POST /item?word=<w>` has the Chief ask
// something in the one chat, so something waits for you.
import { randomBytes } from "node:crypto";
import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";
import { CONTROL } from "../../playwright.config";

/** HT-149: the phone's text box hint, the same on every computer (before it, "Message the Chief on PC…"). */
const HINT = "Message the Chief";

const SIZES = [{ width: 375, height: 812 }, { width: 430, height: 932 }] as const;
const TOUCH = 44;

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
const earlierChat = (request: APIRequestContext) => control<{ id: string; title: string; main: string }>(request, `/earlier?word=${randomBytes(6).toString("hex")}`);

const top = (page: Page) => page.locator(".web-app.phone .phone-top");
const title = (page: Page) => top(page).locator(".phone-title");
const places = (page: Page) => page.locator(".web-app.phone nav.places");
const place = (page: Page, name: string | RegExp) => places(page).getByRole("link", { name });
const menuButton = (page: Page) => top(page).getByRole("button", { name: "Menu", exact: true });
const back = (page: Page) => top(page).getByRole("button", { name: "Back", exact: true });
const sideMenu = (page: Page) => page.getByRole("dialog", { name: "Menu" });

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b, "drawn").not.toBeNull();
  return b!;
}

async function setTheme(page: Page, theme: "dark" | "light") {
  await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
}

/** A token's colour as the browser computes it for a background, inside the web app. */
const tokenColour = (page: Page, token: string) => page.evaluate((t) => {
  const probe = document.createElement("div");
  probe.style.background = `var(${t})`;
  document.querySelector(".web-app")!.append(probe);
  const c = getComputedStyle(probe).backgroundColor;
  probe.remove();
  return c;
}, token);

/** Opens the web app on the phone's one chat, once PC's Chief is there: ☰ and PC at the top. */
async function openChat(page: Page, at = "/") {
  await page.goto(at);
  await expect(page.locator(".app.web-app.phone")).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(title(page)).toHaveText("PC");
}

for (const size of SIZES) {
  test.describe(`${size.width} × ${size.height}`, () => {
    test.use({ viewport: size });

    test("the Places bar under the text box: Chat, Waiting for you with its count and Board, 22 px icons named for screen readers, the current one on a raised-2 pill; Waiting opens its list and Board the board", async ({ page, request }, info) => {
      // something waits for you: the Chief asks in the one chat
      await control(request, `/item?word=${randomBytes(6).toString("hex")}`);
      await openChat(page);
      await expect(places(page)).toBeVisible();
      await expect(places(page)).toHaveAttribute("aria-label", "Places");

      // 52 high, under the text box, at the screen's foot
      const bar = await box(places(page));
      expect(bar.height).toBeCloseTo(52, 0);
      const composer = await box(page.locator(".chat-composer"));
      expect(bar.y).toBeGreaterThanOrEqual(composer.y + composer.height - 0.5);
      expect(bar.y + bar.height).toBeLessThanOrEqual(size.height + 0.5);

      // three links, in this order, named for screen readers, with no words of their own; 22 px icons; 44 px to tap
      const links = places(page).getByRole("link");
      await expect(links).toHaveCount(3);
      const names = await links.evaluateAll((ls) => ls.map((l) => l.getAttribute("aria-label")));
      expect(names[0]).toBe("Chat");
      expect(names[1]).toMatch(/^Waiting for you: [1-9]\d*$/);
      expect(names[2]).toBe("Board");
      for (const l of await links.all()) {
        const svg = await box(l.locator("svg").first());
        expect([Math.round(svg.width), Math.round(svg.height)]).toEqual([22, 22]);
        const b = await box(l);
        expect(b.height).toBeGreaterThanOrEqual(TOUCH - 0.5);
      }
      await expect(place(page, "Chat")).toHaveText("");
      await expect(place(page, "Board")).toHaveText("");

      // Waiting's count: the number screen readers hear, in needs with its dot, on needs-soft
      const count = place(page, /^Waiting for you/).locator(".place-count");
      await expect(count).toHaveText(names[1]!.split(": ")[1]!);
      await expect(count).toHaveAttribute("aria-hidden", "true");
      await expect(count.locator('.status-dot[data-status="needs"]')).toHaveCount(1);
      expect(await count.evaluate((e) => getComputedStyle(e).backgroundColor)).toBe(await tokenColour(page, "--needs-soft"));
      expect(await count.evaluate((e) => getComputedStyle(e).color)).toBe(await tokenColour(page, "--needs"));

      // the current place: Chat, on a raised-2 pill; the others aren't
      const raised2 = await tokenColour(page, "--raised-2");
      await expect(place(page, "Chat")).toHaveAttribute("aria-current", "page");
      expect(await place(page, "Chat").evaluate((e) => getComputedStyle(e).backgroundColor)).toBe(raised2);
      expect(await place(page, "Board").evaluate((e) => getComputedStyle(e).backgroundColor)).not.toBe(raised2);
      for (const theme of ["dark", "light"] as const) {
        await setTheme(page, theme);
        expect(await place(page, "Chat").evaluate((e) => getComputedStyle(e).backgroundColor)).toBe(await tokenColour(page, "--raised-2"));
        await page.screenshot({ path: info.outputPath(`places-${size.width}-${theme}.png`) });
      }
      await setTheme(page, "dark");

      // Waiting for you: its placeholder under ☰ and its title, the Places bar with Waiting current
      await place(page, /^Waiting for you/).tap();
      await expect(page).toHaveURL(/#\/waiting$/);
      await expect(title(page)).toHaveText("Waiting for you");
      await expect(menuButton(page)).toBeVisible();
      await expect(place(page, /^Waiting for you/)).toHaveAttribute("aria-current", "page");
      await expect(place(page, "Chat")).not.toHaveAttribute("aria-current", "page");
      // HT-152: its list (waiting-phone.spec.ts), no longer a placeholder
      await expect(page.locator(".pw-count")).toHaveText(/^\d+ things? on PC$/);
      await expect(page.locator(".pw-row").first()).toBeVisible();
      await expect(page.locator(".composer-editor")).toHaveCount(0);

      // Board: HT-153, the board read-only, the project's name in the top bar (readonly-board-phone.spec.ts has the rest)
      await place(page, "Board").tap();
      await expect(page).toHaveURL(/#\/board$/);
      await expect(title(page)).toHaveText("Kade portal");
      await expect(place(page, "Board")).toHaveAttribute("aria-current", "page");
      await expect(page.getByText("Read-only on the phone. Ask the Chief to move or change a card.", { exact: true })).toBeVisible();
      await expect(page.getByText("The board opens in Hersir on PC.", { exact: true })).toHaveCount(0);

      // and Chat again
      await place(page, "Chat").tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
    });

    test("the side menu (C9): Search chats and cards, the four latest earlier chats, All earlier chats and you at its foot, which opens Settings one level down", async ({ page, request }, info) => {
      const made: { id: string; title: string }[] = [];
      for (const _ of [1, 2, 3, 4, 5]) made.push(await earlierChat(request));
      await openChat(page);
      await expect(menuButton(page)).toHaveAttribute("aria-expanded", "false");
      await menuButton(page).tap();
      const menu = sideMenu(page);
      await expect(menu).toBeVisible();
      await expect(menuButton(page)).toHaveAttribute("aria-expanded", "true");

      // a sheet on float from the left, with the shadow
      const m = await box(page.locator(".side-menu"));
      expect(m.x).toBeCloseTo(0, 0);
      expect(m.height).toBeCloseTo(size.height, 0);
      expect(m.width).toBeLessThan(size.width);
      expect(await page.locator(".side-menu").evaluate((e) => getComputedStyle(e).backgroundColor)).toBe(await tokenColour(page, "--float"));
      expect(await page.locator(".side-menu").evaluate((e) => getComputedStyle(e).boxShadow)).not.toBe("none");

      // the search first, then Earlier chats with the four latest (the newest made here, newest first) and All earlier chats
      await expect(menu.getByRole("searchbox", { name: "Search chats and cards" })).toBeVisible();
      const rows = menu.locator(".menu-group .menu-list a.menu-row");
      await expect(rows).toHaveCount(4, { timeout: 30_000 });
      const hrefs = await rows.evaluateAll((as) => as.map((a) => a.getAttribute("href")));
      expect(hrefs).toEqual(made.slice(1).reverse().map((c) => `#/chat/${c.id}`));
      await expect(rows.first()).toHaveText(made[4]!.title);
      await expect(menu.getByRole("link", { name: "All earlier chats", exact: true })).toBeVisible();
      // you at its foot: your name, then Settings and account
      const you = menu.locator("a.menu-you");
      await expect(you).toContainText("Settings and account");
      await expect(you).toHaveAttribute("href", "#/settings");
      // at the menu's foot, over its 8 px bottom space
      const y = await box(you);
      expect(size.height - (y.y + y.height)).toBeGreaterThanOrEqual(0);
      expect(size.height - (y.y + y.height)).toBeLessThanOrEqual(16);
      for (const r of [...(await rows.all()), menu.getByRole("link", { name: "All earlier chats", exact: true }), you]) {
        expect((await box(r)).height).toBeGreaterThanOrEqual(TOUCH - 0.5);
      }
      for (const theme of ["dark", "light"] as const) {
        await setTheme(page, theme);
        await page.screenshot({ path: info.outputPath(`c9-${size.width}-${theme}.png`) });
      }
      await setTheme(page, "dark");

      // Escape closes it, and ☰ has the focus again; a tap beside it closes it too
      await page.keyboard.press("Escape");
      await expect(menu).toHaveCount(0);
      await expect(menuButton(page)).toBeFocused();
      await menuButton(page).tap();
      await expect(menu).toBeVisible();
      await page.touchscreen.tap(size.width - 20, size.height / 2);
      await expect(menu).toHaveCount(0);

      // an earlier chat from the menu opens to read, one level down
      await menuButton(page).tap();
      await rows.first().tap();
      await expect(page).toHaveURL(new RegExp(`#/chat/${made[4]!.id}$`));
      await expect(title(page)).toHaveText(made[4]!.title);
      await expect(back(page)).toBeVisible();
      await expect(places(page)).toHaveCount(0);
      await back(page).tap();
      await expect(title(page)).toHaveText("PC");

      // you: Settings, one level down: Back and Settings, no Places bar; Back goes to the chat
      await menuButton(page).tap();
      await sideMenu(page).locator("a.menu-you").tap();
      await expect(page).toHaveURL(/#\/settings$/);
      await expect(title(page)).toHaveText("Settings");
      await expect(back(page)).toBeVisible();
      await expect(menuButton(page)).toHaveCount(0);
      await expect(places(page)).toHaveCount(0);
      await expect(page.getByRole("heading", { name: "Notifications", exact: true })).toBeVisible();
      await expect(page.getByRole("heading", { name: "This phone", exact: true })).toBeVisible();
      await back(page).tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(title(page)).toHaveText("PC");
    });

    test("Search chats and cards: a hit opens its chat at the message, marked; nothing found says so", async ({ page, request }) => {
      const earlier = await earlierChat(request);
      const word = earlier.title.split(" ").at(-1)!;
      await openChat(page);
      await menuButton(page).tap();
      const menu = sideMenu(page);
      const field = menu.getByRole("searchbox", { name: "Search chats and cards" });
      await field.fill(`nothing-${randomBytes(4).toString("hex")}`);
      await expect(menu.getByRole("status")).toHaveText(/^Nothing matches “nothing-[0-9a-f]+”\.$/, { timeout: 30_000 });
      await expect(menu.getByText("Earlier chats", { exact: true })).toHaveCount(0);
      await field.fill(word);
      const hit = menu.getByRole("region", { name: "Chats" }).locator(`a[href^="#/chat/${earlier.id}?at="]`).first();
      await expect(hit).toBeVisible({ timeout: 30_000 });
      await expect(hit.locator("mark")).toHaveText(word);
      await hit.tap();
      await expect(menu).toHaveCount(0);
      await expect(page).toHaveURL(new RegExp(`#/chat/${earlier.id}\\?at=`));
      await expect(title(page)).toHaveText(earlier.title);
      await expect(page.locator(".chat-row.marked")).toContainText(word, { timeout: 30_000 });
      await expect(places(page)).toHaveCount(0);
    });

    test("Switch computer (C10): its grabber dragged down more than a row closes it; a short drag puts it back", async ({ page }) => {
      await openChat(page);
      const opener = top(page).locator(".phone-computer");
      await opener.tap();
      // HT-137: the e2e builds turn Teams on (VITE_HERSIR_TEAMS=1), so Switch computer is HT-134's switcher "Switch to"
      const sheet = page.getByRole("dialog", { name: "Switch to" });
      await expect(sheet).toBeVisible();
      const grab = await box(page.locator(".sheet-head"));
      const x = grab.x + grab.width / 2;
      const y0 = grab.y + grab.height / 2;
      const before = await box(page.locator(".sheet"));
      // a short drag (30 px): it goes back up
      await page.mouse.move(x, y0);
      await page.mouse.down();
      await page.mouse.move(x, y0 + 30, { steps: 5 });
      await page.mouse.up();
      await expect(sheet).toBeVisible();
      await expect.poll(async () => (await box(page.locator(".sheet"))).y).toBeCloseTo(before.y, 0);
      // a long one (120 px): it closes
      await page.mouse.move(x, y0);
      await page.mouse.down();
      await page.mouse.move(x, y0 + 120, { steps: 8 });
      await page.mouse.up();
      await expect(sheet).toHaveCount(0);
      await expect(opener).toHaveAttribute("aria-expanded", "false");
    });
  });
}

test("the Places bar hides while the keyboard is up: a viewport made shorter by it (Android), and shows again when it goes down", async ({ page }) => {
  await openChat(page);
  await expect(places(page)).toBeVisible();
  await page.locator(".composer-editor .cm-content").tap();
  await page.setViewportSize({ width: 375, height: 812 - 300 });
  await expect.poll(() => page.evaluate(() => document.documentElement.classList.contains("kb-open"))).toBe(true);
  await expect(places(page)).toBeHidden();
  // the text box is at the foot, above the keyboard, where the Places bar was
  await expect.poll(async () => { const b = await box(page.locator(".chat-composer")); return b.y + b.height; }).toBeLessThanOrEqual(512);
  await expect(page.locator(".composer-editor .cm-content")).toBeInViewport();
  // the keyboard goes down
  await page.setViewportSize({ width: 375, height: 812 });
  await expect.poll(() => page.evaluate(() => document.documentElement.classList.contains("kb-open"))).toBe(false);
  await expect(places(page)).toBeVisible();
  const bar = await box(places(page));
  expect(bar.height).toBeCloseTo(52, 0);
  const composer = await box(page.locator(".chat-composer"));
  expect(bar.y).toBeGreaterThanOrEqual(composer.y + composer.height - 0.5);
});
