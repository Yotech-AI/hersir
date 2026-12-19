// HT-145 QA: the PWA in hersir.dev's look (design/pwa-2/README.md, *The look*), in Chromium and WebKit on a phone (375 ×
// 812, touch), in dark and in light, on the sign-in screen (SIGN_IN_PWA, no device yet) and in the chat on PC (the
// fixture's PWA, as phone.spec.ts). What only a browser can tell:
// - the theme follows the phone's appearance (prefers-color-scheme), also when it changes over, unless Dark or Light is
//   kept in gizai-theme; the page and the browser's bars take the page colour;
// - no text on screen under 13 px, and fields 16 px;
// - every icon is 16, 18, 20 or 22 px, its line 1.5 px, never filled, in the colour of its text (stroke currentColor);
// - Inter, Geist and Geist Mono come from the PWA's own origin, with no CSP violation;
// - the main action is a 52 px accent pill; the computer chip's dot is 8 px in success.
// Each screen's screenshot goes to the test's output folder (playwright.config.ts's outputDir), for the pull request.
import { expect, test, type Page } from "@playwright/test";
import { SIGN_IN_PWA } from "../../playwright.config";

/** HT-149: the phone's text box hint, the same on every computer (before it, "Message the Chief on PC…"). */
const HINT = "Message the Chief";

const PAGE = { dark: "rgb(15, 17, 20)", light: "rgb(255, 255, 255)" } as const;
const PAGE_HEX = { dark: "#0f1114", light: "#ffffff" } as const;
const ACCENT = "rgb(37, 99, 235)";
const SUCCESS = { dark: "rgb(124, 200, 164)", light: "rgb(24, 122, 75)" } as const;
type Theme = keyof typeof PAGE;

test.use({ viewport: { width: 375, height: 812 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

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

/** What the page shows, measured: its theme, text sizes under 13, icons and their lines, fonts and where they came from. */
async function measure(page: Page) {
  return page.evaluate(async () => {
    await document.fonts.ready;
    const shown = (e: Element) => {
      const r = e.getBoundingClientRect();
      const s = getComputedStyle(e);
      return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none" && Number(s.opacity) > 0;
    };
    const small: string[] = [];
    for (const e of document.querySelectorAll("body *")) {
      if (e.closest("svg") || !shown(e)) continue;
      const own = [...e.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && (n.textContent ?? "").trim() !== "");
      if (!own) continue;
      const size = Number.parseFloat(getComputedStyle(e).fontSize);
      if (size < 13) small.push(`${e.tagName.toLowerCase()}.${e.className} "${(e.textContent ?? "").trim().slice(0, 30)}" ${size}px`);
    }
    const icons = [...document.querySelectorAll("svg.lucide")].filter(shown).map((svg) => {
      const r = svg.getBoundingClientRect();
      const s = getComputedStyle(svg);
      const parts = [...svg.querySelectorAll("path, circle, rect, line, polyline, polygon, ellipse")];
      const lines = parts.map((p) => {
        const ps = getComputedStyle(p);
        const w = Number.parseFloat(ps.strokeWidth);
        // a non-scaling stroke is drawn at its width in px; otherwise the 24-unit box scales it
        return ps.vectorEffect === "non-scaling-stroke" ? w : (w * r.width) / 24;
      });
      return {
        name: svg.getAttribute("class") ?? "",
        width: Math.round(r.width * 100) / 100,
        height: Math.round(r.height * 100) / 100,
        lines: [...new Set(lines.map((l) => Math.round(l * 100) / 100))],
        fills: [...new Set(parts.map((p) => getComputedStyle(p).fill))],
        ownColour: s.stroke !== s.color && s.stroke !== "currentcolor",
      };
    });
    const fields = [...document.querySelectorAll("input, textarea, select, .cm-content")].filter(shown)
      .map((e) => `${e.tagName.toLowerCase()} ${getComputedStyle(e).fontSize}`);
    const fontFiles = performance.getEntriesByType("resource").map((r) => r.name).filter((n) => /\.woff2(\?|$)/.test(n));
    const loaded = [...document.fonts].filter((f) => f.status === "loaded").map((f) => f.family.replace(/["']/g, ""));
    return {
      theme: document.documentElement.dataset.theme,
      bars: document.querySelector('meta[name="theme-color"]')?.getAttribute("content"),
      background: getComputedStyle(document.body).backgroundColor,
      bodyFont: getComputedStyle(document.body).fontFamily,
      small, icons, fields, fontFiles, loaded: [...new Set(loaded)],
    };
  });
}

/** `icons`: whether the page has Lucide icons to check (HT-147: A1 has none; Google's G is Google's own mark). */
function checkLook(m: Awaited<ReturnType<typeof measure>>, theme: Theme, { icons = true } = {}) {
  expect([m.theme, m.bars, m.background]).toEqual([theme, PAGE_HEX[theme], PAGE[theme]]);
  expect.soft(m.small, "no text under 13 px").toEqual([]);
  if (icons) expect(m.icons.length).toBeGreaterThan(0);
  for (const icon of m.icons) {
    expect.soft([icon.name, icon.width === icon.height && [16, 18, 20, 22].includes(icon.width)], `${icon.name} is ${icon.width} × ${icon.height}`)
      .toEqual([icon.name, true]);
    expect.soft([icon.name, icon.lines], "one 1.5 px line").toEqual([icon.name, [1.5]]);
    expect.soft([icon.name, icon.fills], "never filled").toEqual([icon.name, ["none"]]);
    expect.soft([icon.name, icon.ownColour], "the colour of its text").toEqual([icon.name, false]);
  }
  for (const f of m.fields) expect.soft(f, "fields are 16 px").toMatch(/ 16px$/);
  for (const url of m.fontFiles) expect(new URL(url).protocol).toBe("http:");
}

async function shot(page: Page, name: string) {
  await page.screenshot({ path: test.info().outputPath(`ht-145-${name}.png`) });
}

for (const theme of ["dark", "light"] as const) {
  test.describe(`${theme}, like the phone`, () => {
    test.use({ colorScheme: theme });

    test(`the sign-in screen in hersir.dev's look (${theme})`, async ({ page }) => {
      await page.goto(`${SIGN_IN_PWA}/`);
      await expect(page.getByRole("heading", { name: "Hersir on your phone" })).toBeVisible({ timeout: 30_000 });
      const m = await measure(page);
      checkLook(m, theme, { icons: false });
      // HT-147: A1's one mark is Google's G on Continue with Google, 20 × 20 in Google's own colours
      expect(await page.locator(".web-ways button").first().locator("svg.web-google").evaluate((e) => [e.getBoundingClientRect().width, e.getBoundingClientRect().height])).toEqual([20, 20]);
      for (const url of m.fontFiles) expect(new URL(url).origin).toBe(SIGN_IN_PWA);
      expect(m.bodyFont).toMatch(/^Inter,/);
      expect(m.loaded).toEqual(expect.arrayContaining(["Inter", "Geist"]));
      // Hero 34/1.14 600; Logo 20 Geist 700 beside the mark
      const title = await page.getByRole("heading", { name: "Hersir on your phone" }).evaluate((e) => {
        const s = getComputedStyle(e);
        return [s.fontSize, s.fontWeight, s.fontFamily.split(",")[0]];
      });
      expect(title).toEqual(["34px", "600", "Inter"]);
      const logo = await page.locator(".web-name").evaluate((e) => { const s = getComputedStyle(e); return [s.fontSize, s.fontWeight, s.fontFamily.split(",")[0]?.replace(/"/g, "")]; });
      expect(logo).toEqual(["20px", "700", "Geist"]);
      // HT-147 (A1): Continue with Google, then Continue with email, two 52 px secondary pills (not the accent's fill), 16 apart
      const ways = await page.locator(".web-ways button").evaluateAll((bs) => bs.map((e) => {
        const s = getComputedStyle(e);
        const r = e.getBoundingClientRect();
        return { text: e.textContent, height: Math.round(r.height), top: Math.round(r.top), bottom: Math.round(r.bottom), pill: Number.parseFloat(s.borderTopLeftRadius) >= 26, bg: s.backgroundColor };
      }));
      expect(ways.map((w) => [w.text, w.height, w.pill])).toEqual([["Continue with Google", 52, true], ["Continue with email", 52, true]]);
      for (const w of ways) expect(w.bg, w.text ?? "").not.toBe(ACCENT);
      expect(ways[1].top - ways[0].bottom).toBe(16);
      await shot(page, `sign-in-${theme}`);
    });

    test(`the chat in hersir.dev's look (${theme})`, async ({ page }) => {
      await page.goto("/");
      await expect(page.locator(".app.web-app.phone")).toBeVisible({ timeout: 30_000 });
      await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
      // the chat has drawn: its empty state (Ask Chief, with the Chief's tile) or, after a test before it, its messages
      await expect(page.getByRole("heading", { name: "Ask Chief" }).or(page.locator(".chat-msg").first())).toBeVisible({ timeout: 30_000 });
      const m = await measure(page);
      await shot(page, `chat-${theme}`);
      checkLook(m, theme);
      expect(m.bodyFont).toMatch(/^Inter,/);
      expect(m.fields.length).toBeGreaterThan(0);
      // HT-146: the top bar has no chip; the computer's state dot is in Switch computer (C10): 8 px, success, never teal
      await expect(page.locator(".phone-top .status-dot")).toHaveCount(0);
      await page.locator(".phone-top .phone-computer").tap();
      // HT-137: the e2e builds turn Teams on (VITE_HERSIR_TEAMS=1), so Switch computer is HT-134's switcher "Switch to"
      const dot = await page.getByRole("dialog", { name: "Switch to" }).locator(".computer-row .status-dot").first().evaluate((e) =>
        [e.clientWidth, e.clientHeight, getComputedStyle(e).backgroundColor]);
      expect(dot).toEqual([8, 8, SUCCESS[theme]]);
    });

    test(`the chat with an answer and Settings in hersir.dev's look (${theme})`, async ({ page }) => {
      await page.goto("/");
      await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
      const said = `Look check ${theme} ${Date.now()}`;
      await page.locator(".composer-editor .cm-content").tap();
      await page.keyboard.insertText(said);
      const send = page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true });
      await expect(send).toBeEnabled();
      await send.tap();
      await expect(page.locator(".chat-msg.user").filter({ hasText: said })).toBeVisible({ timeout: 30_000 });
      // the chat shows its latest messages only, so the answer is the last of the Chief's (not one more of them)
      await expect(page.locator(".chat-msg.user").last()).toContainText(said);
      await expect(page.locator(".chat-msg.agent").last()).toContainText("Here is the overview.", { timeout: 30_000 });
      await expect(page.locator(".composer-editor .cm-content")).not.toContainText(said);
      checkLook(await measure(page), theme);
      // the answer's Copy: 44 × 44 and round to tap, yet its row stays 28 high and the Copy icon and the time keep the
      // places they had with the 28 px button (icon centred 14 from the row's left, the time 32 from it)
      const foot = await page.locator(".chat-group.agent").last().locator(".answer-foot").evaluate((f) => {
        const r = f.getBoundingClientRect();
        const copy = f.querySelector(".answer-copy")!;
        const c = copy.getBoundingClientRect();
        const i = copy.querySelector("svg")!.getBoundingClientRect();
        const t = f.querySelector(".answer-time")!.getBoundingClientRect();
        return {
          row: Math.round(r.height),
          copy: [Math.round(c.width), Math.round(c.height), getComputedStyle(copy).borderTopLeftRadius],
          icon: Math.round(i.left + i.width / 2 - r.left),
          time: Math.round(t.left - r.left),
        };
      });
      expect(foot).toEqual({ row: 28, copy: [44, 44, "999px"], icon: 14, time: 32 });
      await shot(page, `chat-answered-${theme}`);
      await page.goto("/#/settings");
      await expect(page.locator(".phone-top .phone-title")).toHaveText("Settings", { timeout: 30_000 });
      checkLook(await measure(page), theme);
      await shot(page, `settings-${theme}`);
    });
  });
}

test("the theme follows the phone when it changes over, unless Dark or Light is kept", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto(`${SIGN_IN_PWA}/`);
  await expect(page.getByRole("heading", { name: "Hersir on your phone" })).toBeVisible({ timeout: 30_000 });
  const now = () => page.evaluate(() => [document.documentElement.dataset.theme, document.querySelector('meta[name="theme-color"]')?.getAttribute("content")]);
  expect(await now()).toEqual(["dark", "#0f1114"]);
  await page.emulateMedia({ colorScheme: "light" });
  await expect.poll(now).toEqual(["light", "#ffffff"]);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(now).toEqual(["dark", "#0f1114"]);
  // Light kept: the phone's dark doesn't change it, also after a reload
  await page.evaluate(() => localStorage.setItem("gizai-theme", "light"));
  await page.reload();
  await expect(page.getByRole("heading", { name: "Hersir on your phone" })).toBeVisible({ timeout: 30_000 });
  expect(await now()).toEqual(["light", "#ffffff"]);
  await page.emulateMedia({ colorScheme: "light" });
  await page.emulateMedia({ colorScheme: "dark" });
  expect(await now()).toEqual(["light", "#ffffff"]);
});
