// GA-397 on the phone's frame (QA after merging main's GA-398 phone layout): under 600px the computer chip sits at the
// left of the one chat's top bar (HT-10) and opens YOUR COMPUTERS (GA-321 P3, design/hersir-phone.md points 3 and 4), while
// an earlier chat and Earlier chats keep Back there; a computer that went offline while its chat was open keeps the chat under
// the band (P13) at the island's top, the page under it at 50 % and taking no taps; going on (to Settings and back, from the
// chip's menu) shows its offline page (P12) in the island, with Check again; a phone without network shows S8 in the island. At 600px and wider the
// desktop's layout stays, with the chip in the side tools. In Chromium and WebKit with Playwright's mobile emulation, at
// 375 × 812 and 430 × 932, dark and light, with the fixture's phone (paired with PC, as phone.spec.ts and chat.spec.ts).
//
// PC "goes offline" here by closing the phone's connection to the relay (Playwright's routeWebSocket) and refusing new
// ones: the phone's client then ends every session, as when the relay can't be reached, and that is what the band says.
import { randomBytes } from "node:crypto";
import { expect, test, type APIRequestContext, type Locator, type Page, type WebSocketRoute } from "@playwright/test";
import { CONTROL } from "../../playwright.config";

const SIZES = [{ width: 375, height: 812 }, { width: 430, height: 932 }] as const;
const TOUCH = 44;
const CONNECTED = /^PC: Connected · you work on PC now\. Your computers$/;
const S8_TEXT = "This phone is offline, so Hersir can't reach PC. It tries again as soon as the phone is back online.";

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

const unique = (what: string) => `${what} ${randomBytes(6).toString("hex")}`;
const top = (page: Page) => page.locator(".web-app.phone .phone-top");
const title = (page: Page) => top(page).locator(".phone-title");
const chip = (page: Page) => top(page).locator(".web-chip");
const back = (page: Page) => top(page).getByRole("button", { name: "Back", exact: true });

async function setTheme(page: Page, theme: "dark" | "light") {
  await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
}

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b, "drawn").not.toBeNull();
  return b!;
}

/** The class of the top bar's first element: what sits at its left. */
const firstInTop = (page: Page) => top(page).evaluate((e) => (e.firstElementChild as HTMLElement | null)?.getAttribute("aria-label") ?? e.firstElementChild?.className ?? null);

/** The one chat with PC's Chief (HT-10), once PC answers: the chip at the top bar's left, Chat, and its message box; no New
 *  chat. */
async function chatsList(page: Page) {
  await expect(page.getByText("Message the Chief on PC…")).toBeVisible({ timeout: 45_000 });
  await expect(title(page)).toHaveText("Chat");
  await expect(chip(page)).toHaveAttribute("aria-label", CONNECTED);
  await expect(top(page).getByRole("link", { name: "New chat", exact: true })).toHaveCount(0);
}

/** `text` with Send in the one chat, and the Chief's answer (the chat's last group); the address stays #/chat. */
async function chatWithChief(page: Page, text: string) {
  await page.locator(".composer-editor .cm-content").tap();
  await page.keyboard.insertText(text);
  await page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true }).tap();
  await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout: 30_000 });
  await expect(page.locator(".chat-group").last()).toContainText("Here is the overview.", { timeout: 30_000 });
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0, { timeout: 30_000 });
  await expect(page).toHaveURL(/#\/chat$/);
}

/** An earlier chat on PC (web_host's POST /earlier): its id and title. */
async function earlierChat(request: APIRequestContext): Promise<{ id: string; title: string }> {
  const r = await request.post(`${CONTROL}/earlier?word=${randomBytes(6).toString("hex")}`);
  expect(r.ok(), await r.text()).toBe(true);
  return (await r.json()) as { id: string; title: string };
}

/** The phone's connection to Hersir Cloud's relay, passed through until `cut()`: then closed, and every new one too, until
 *  `mend()`. */
async function relay(page: Page) {
  const state = { cut: false, open: [] as WebSocketRoute[] };
  await page.routeWebSocket(/\/app\//, (ws) => {
    if (state.cut) { void ws.close().catch(() => {}); return; }
    ws.connectToServer();
    state.open.push(ws);
  });
  return {
    async cut() { state.cut = true; for (const ws of state.open.splice(0)) await ws.close().catch(() => {}); },
    mend() { state.cut = false; },
  };
}

for (const size of SIZES) {
  test.describe(`${size.width} × ${size.height}`, () => {
    test.use({ viewport: size });

    test("the chip at the left of the one chat's top bar opens YOUR COMPUTERS (P3), dark and light; an earlier chat and Earlier chats keep Back there", async ({ page, request }, info) => {
      const earlier = await earlierChat(request);
      await page.goto("/");
      await chatsList(page);

      // the chip: the top bar's first element, a 44px target, PC's initials with the connected dot and its name
      expect(await firstInTop(page)).toMatch(CONNECTED);
      const c = await box(chip(page));
      const bar = await box(top(page));
      expect(c.height).toBeGreaterThanOrEqual(TOUCH - 0.5);
      expect(c.x).toBeLessThan(bar.x + 8);
      await expect(chip(page)).toContainText("PC");
      await expect(chip(page).locator(".web-dot")).toHaveCount(1);
      // no desktop top bar, no side tools under 600px
      await expect(page.locator(".topbar, .web-side-tools")).toHaveCount(0);

      for (const theme of ["dark", "light"] as const) {
        await setTheme(page, theme);
        await chip(page).tap();
        const menu = page.getByRole("dialog", { name: "Your computers" });
        await expect(menu.getByText("YOUR COMPUTERS", { exact: true })).toBeVisible();
        const pc = menu.getByRole("button", { name: /^PC/ });
        await expect(pc).toContainText("Connected · you work on PC now");
        await expect(pc).toHaveAttribute("aria-current", "true");
        await expect(menu.getByRole("button", { name: "Pair with a computer" })).toBeVisible();
        // the switcher fits the phone's screen
        const m = await box(menu);
        expect(m.x).toBeGreaterThanOrEqual(0);
        expect(m.x + m.width).toBeLessThanOrEqual(size.width + 0.5);
        await page.screenshot({ path: info.outputPath(`p3-${size.width}-${theme}.png`) });
        await menu.getByRole("button", { name: "Close" }).tap();
        await expect(menu).toHaveCount(0);
      }

      // HT-10: writing in the one chat keeps the chip at the left: there is no Back to a list
      const text = unique("Chip and no Back");
      await chatWithChief(page, text);
      expect(await firstInTop(page)).toMatch(CONNECTED);
      await expect(back(page)).toHaveCount(0);

      // Earlier chats, from the link above the first message: Back at the left, no chip
      await page.locator(".chat-older").getByRole("link", { name: "Earlier chats", exact: true }).tap();
      await expect(title(page)).toHaveText("Earlier chats");
      expect(await firstInTop(page)).toBe("Back");
      await expect(chip(page)).toHaveCount(0);
      // an earlier chat: Back at the left, no chip
      await page.locator(`a[href="#/chat/${earlier.id}"]`).first().tap();
      await expect(title(page)).toHaveText(earlier.title);
      expect(await firstInTop(page)).toBe("Back");
      await expect(chip(page)).toHaveCount(0);
      await back(page).tap();
      await expect(title(page)).toHaveText("Earlier chats");
      await back(page).tap();
      await chatsList(page);
    });

    test("PC goes offline while its chat is open: the band (P13) at the island's top, the chat under it at 50 % taking no taps; going on shows its offline page (P12) in the island; Check again brings the chat back", async ({ page }, info) => {
      test.setTimeout(120_000);
      const link = await relay(page);
      await page.goto("/");
      await chatsList(page);
      const text = unique("Under the band");
      await chatWithChief(page, text);
      await setTheme(page, size.width === 375 ? "dark" : "light");

      await link.cut();
      const band = page.locator(".phone-island > .host-band");
      await expect(band).toBeVisible({ timeout: 20_000 });
      await expect(band).toHaveText(/^PC went offline at \d\d:\d\d\. What you see may be out of date; changes can't be sent\.$/);
      await expect(band).toHaveAttribute("role", "status");
      // the band is the island's first element, inside it
      expect(await page.locator(".phone-island").evaluate((e) => e.firstElementChild?.classList.contains("host-band"))).toBe(true);
      const island = await box(page.locator(".phone-island"));
      const b = await box(band);
      expect(b.y).toBeGreaterThanOrEqual(island.y);
      expect(b.x).toBeGreaterThanOrEqual(island.x);
      expect(b.x + b.width).toBeLessThanOrEqual(island.x + island.width + 0.5);
      // the chat stays, at 50 %, and takes no taps (inert)
      const under = page.locator(".phone-island > .phone-page");
      await expect(under).toHaveClass(/host-gone/);
      await expect(under).toHaveCSS("opacity", "0.5");
      expect(await under.evaluate((e) => (e as HTMLElement).inert)).toBe(true);
      await expect(under.locator(".chat-group.user").filter({ hasText: text })).toBeVisible();
      // the top bar has only the chip, which stays on (pins and More are gone, HT-9; Back to a list, HT-10)
      await expect(top(page).getByRole("button")).toHaveCount(1);
      expect(await firstInTop(page)).toMatch(/^PC: /);
      // the message box under the band takes no tap: no keyboard. (Playwright's roles still list an inert element, so it is
      // tapped where it is drawn, as a finger would.)
      const cb0 = await box(under.locator(".composer-editor"));
      await page.touchscreen.tap(cb0.x + cb0.width / 2, cb0.y + cb0.height / 2);
      await page.waitForTimeout(500);
      expect(await page.evaluate(() => !!document.activeElement?.closest(".cm-editor"))).toBe(false);
      // no offline page while the band shows
      await expect(page.getByRole("heading", { name: "PC is offline" })).toHaveCount(0);
      await page.screenshot({ path: info.outputPath(`p13-${size.width}.png`) });

      // going on: Settings from the chip's menu, then Chat: the offline page (P12) in the island, under the phone's top bar
      // with the chip and PC's name
      await chip(page).tap();
      await page.getByRole("dialog", { name: "Your computers" }).getByRole("link", { name: "Settings", exact: true }).tap();
      await expect(title(page)).toHaveText("Settings");
      await chip(page).tap();
      await page.getByRole("dialog", { name: "Your computers" }).getByRole("link", { name: "Chat", exact: true }).tap();
      await expect(page.getByRole("heading", { name: "PC is offline" })).toBeVisible({ timeout: 20_000 });
      await expect(band).toHaveCount(0);
      await expect(title(page)).toHaveText("PC");
      await expect(chip(page)).toHaveAttribute("aria-label", /^PC: Offline/);
      expect(await firstInTop(page)).toMatch(/^PC: Offline/);
      await expect(page.locator(".topbar")).toHaveCount(0);
      await expect(page.locator(".phone-island .host-off")).toBeVisible();
      const check = page.getByRole("button", { name: "Check again", exact: true });
      await expect(check).toBeVisible();
      await expect(page.getByText("Tell me when PC is back")).toBeVisible();
      await expect(page.getByRole("button", { name: "Try again", exact: true })).toHaveCount(0);
      await expect(page.locator(".composer-editor")).toHaveCount(0);
      // Check again full width in the page, a 44px target
      const cb = await box(check);
      const page12 = await box(page.locator(".phone-island .host-off"));
      expect(cb.height).toBeGreaterThanOrEqual(TOUCH - 0.5);
      expect(cb.width).toBeGreaterThan(page12.width - 60);
      await page.screenshot({ path: info.outputPath(`p12-${size.width}.png`) });

      // PC can be reached again: Check again brings its chat back
      link.mend();
      await check.tap();
      await chatsList(page);
      await expect(page.getByRole("heading", { name: "PC is offline" })).toHaveCount(0);
    });

    test("no network: S8 in the phone's island, under the top bar with the chip's offline mark and Chat; the chats come back with the network", async ({ page, context }, info) => {
      await page.goto("/");
      await chatsList(page);
      await setTheme(page, size.width === 375 ? "light" : "dark");
      await context.setOffline(true);
      await expect(page.getByRole("heading", { name: "No connection" })).toBeVisible({ timeout: 20_000 });
      await expect(page.locator(".phone-island").getByText(S8_TEXT)).toBeVisible();
      await expect(page.locator(".phone-island").getByRole("button", { name: "Try again", exact: true })).toBeVisible();
      await expect(title(page)).toHaveText("Chat");
      await expect(chip(page)).toHaveAttribute("aria-label", /^PC: Offline/);
      await expect(chip(page).locator(".web-dot")).toHaveCount(0);
      await expect(page.locator(".topbar, .composer-editor")).toHaveCount(0);
      expect((await box(page.locator(".phone-island").getByRole("button", { name: "Try again", exact: true }))).height).toBeGreaterThanOrEqual(TOUCH - 0.5);
      await page.screenshot({ path: info.outputPath(`s8-${size.width}.png`) });
      await context.setOffline(false);
      await expect(page.getByRole("heading", { name: "No connection" })).toHaveCount(0, { timeout: 20_000 });
      await chatsList(page);
    });
  });
}

test("at 600px and wider the desktop's layout stays: the chip in the side tools opens YOUR COMPUTERS, and the Chat page", async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 812 });
  await page.goto("/");
  await expect(page.getByText("Ask the Chief on PC. @ names a project")).toBeVisible({ timeout: 45_000 });
  await expect(page.locator(".web-app.phone, .phone-top")).toHaveCount(0);
  const sideChip = page.locator(".web-side-tools .web-chip");
  await expect(sideChip).toHaveAttribute("aria-label", CONNECTED);
  await sideChip.tap();
  const menu = page.getByRole("dialog", { name: "Your computers" });
  await expect(menu.getByRole("button", { name: /^PC/ })).toContainText("Connected · you work on PC now");
  await menu.getByRole("button", { name: "Close" }).tap();
  // turned to a phone's width: the chip moves to the one chat's top bar
  await page.setViewportSize({ width: 375, height: 812 });
  await chatsList(page);
  await expect(page.locator(".web-side-tools")).toHaveCount(0);
});
