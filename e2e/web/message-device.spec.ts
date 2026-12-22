// HT-179 QA: on app.hersir.dev a chat message written on another device of the account shows that device's small label over
// it, and one sent from this browser never does. End to end in Chromium and WebKit, with two browsers of one account on PC's
// one chat (playwright.config.ts starts all of it): "mine", the fixture's web device ("Browser"), and "other", the web app
// that signs in on the fake Hersir Cloud (SIGN_IN_PWA), a device with a name of its own.
// - Sent from the other browser: its name over the bubble, at the right, small text-3 text with no line around it; the same
//   message has none in the browser it was sent from.
// - Typed on PC itself (web_host's `POST /earlier`, a message with no device): "PC".
// - Sent from this browser, at 390 and 1280 px wide: none while it is on its way (the phone's frames are held, so
//   "Sending…" stays), none in any drawing until it is answered (a MutationObserver looks at each), none after a reload.
// - Sent while the Chief answers, then queued because the answer stopped before it read them (HT-63): the same rule in both
//   browsers, and again once the messages have gone.
// - The side menu's Projects at 390 px: the desktop's label, 13 px, no line around it, a long name cut with …; and this
//   browser is in neither Projects nor Switch computer.
import { randomBytes } from "node:crypto";
import { expect, test, type APIRequestContext, type Browser, type Locator, type Page, type WebSocketRoute } from "@playwright/test";
import { CLOUD, CONTROL, SIGN_IN_PWA } from "../../playwright.config";
import { Computer, noQuestions, project } from "./computer";

const DESKTOP = { width: 1280, height: 800 };
const ANSWER = "Here is the overview.";
const PC_HINT = "Ask the Chief on PC. @ names a project";
const PHONE_HINT = "Message the Chief";

type Device = { id: string; name: string; kind: string };
type Ready = { hostId: string; deviceId: string };

async function get<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.get(`${CONTROL}${path}`);
  expect(r.ok(), `GET ${path}: ${r.status()}`).toBe(true);
  return (await r.json()) as T;
}
const unique = (what: string) => `${what} ${randomBytes(6).toString("hex")}`;

/** Every uncaught error of the pages, checked after each test. */
const problems: string[] = [];
function guard(page: Page) {
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) problems.push(`uncaught: ${e.message}`); });
}
test.beforeEach(async ({ page, request }) => { problems.length = 0; guard(page); await noQuestions(request); });
test.afterEach(() => { expect(problems, "no uncaught error").toEqual([]); });

/** Your message with `text` in the chat (sent or queued), and the label over it. */
const mineOf = (page: Page, text: string) => page.locator(".chat-msg.user").filter({ hasText: text });
const labelOf = (page: Page, text: string) => mineOf(page, text).locator(".msg-device .computer-label");

async function openChat(page: Page) {
  await page.goto("/");
  await expect(page.getByText(PC_HINT)).toBeVisible({ timeout: 45_000 });
}

async function send(page: Page, text: string) {
  await page.locator(".composer-editor .cm-content").click();
  await page.keyboard.insertText(text);
  await page.keyboard.press("Enter");
}

/** The last answer is done: it says ANSWER, and there is no Stop. */
async function answered(page: Page) {
  await expect(page.locator(".chat-group").last()).toContainText(ANSWER, { timeout: 30_000 });
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0, { timeout: 30_000 });
}

/** The second browser: signed in to the same account in a context of its own, on PC's chat; `name`, as PC knows it. */
async function otherBrowser(browser: Browser, request: APIRequestContext) {
  const before = new Set((await get<Device[]>(request, "/devices")).map((d) => d.id));
  const who = await get<{ email: string; password: string; code: string }>(request, "/signin");
  const context = await browser.newContext({ viewport: DESKTOP });
  const page = await context.newPage();
  guard(page);
  await page.goto(`${SIGN_IN_PWA}/`);
  await page.getByRole("button", { name: "Continue with email", exact: true }).click({ timeout: 45_000 });
  await page.waitForURL((u) => u.origin === CLOUD);
  await page.getByLabel("Email address").fill(who.email);
  await page.getByLabel("Password").fill(who.password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.getByLabel("Code from your app").fill(who.code);
  await page.getByRole("button", { name: "Continue", exact: true }).click();
  await page.waitForURL((u) => u.origin === SIGN_IN_PWA);
  await expect(page.getByText(PC_HINT)).toBeVisible({ timeout: 45_000 });
  const added = (await get<Device[]>(request, "/devices")).filter((d) => !before.has(d.id));
  expect(added, "PC has the other browser as a device").toHaveLength(1);
  return { context, page, name: added[0]!.name };
}

/** Keeps every label drawn over the message with `text`, in any drawing from now on. */
async function watchLabels(page: Page, text: string): Promise<() => Promise<string[]>> {
  await page.evaluate((t) => {
    const w = window as unknown as { __labels: string[] };
    w.__labels = [];
    new MutationObserver(() => {
      for (const m of document.querySelectorAll(".chat-msg.user")) {
        const l = m.textContent?.includes(t) ? m.querySelector(".computer-label") : null;
        if (l) w.__labels.push(l.textContent ?? "");
      }
    }).observe(document.body, { subtree: true, childList: true, characterData: true });
  }, text);
  return () => page.evaluate(() => (window as unknown as { __labels: string[] }).__labels);
}

/** The label's look, as the browser computes it, and --text-3 as it computes that. */
const look = (l: Locator) => l.evaluate((e) => {
  const probe = document.createElement("span");
  probe.style.color = "var(--text-3)";
  e.parentElement!.append(probe);
  const text3 = getComputedStyle(probe).color;
  probe.remove();
  const s = getComputedStyle(e);
  return { border: s.borderTopWidth, background: s.backgroundColor, size: s.fontSize, isText3: s.color === text3, overflow: s.textOverflow,
    cut: e.scrollWidth > e.clientWidth };
});
const PLAIN = { border: "0px", background: "rgba(0, 0, 0, 0)", size: "13px", isText3: true, overflow: "ellipsis" };

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b, "drawn").not.toBeNull();
  return b!;
}

test.describe("two browsers of one account, on PC's chat", () => {
  test.use({ viewport: DESKTOP });

  test("a message from the other browser shows its name, one typed on PC shows PC, and each browser's own have none", async ({ page, browser, request }, info) => {
    test.setTimeout(150_000);
    await openChat(page);
    const other = await otherBrowser(browser, request);
    try {
      const { deviceId } = await get<Ready>(request, "/ready");
      const own = (await get<Device[]>(request, "/devices")).find((d) => d.id === deviceId)!.name;
      expect(other.name).not.toBe(own);

      const theirs = unique("From the other browser");
      const seenThere = await watchLabels(other.page, theirs);
      await send(other.page, theirs);
      await expect(labelOf(page, theirs)).toHaveText(other.name, { timeout: 30_000 });
      await expect(labelOf(page, theirs)).toHaveAttribute("title", `Sent from ${other.name}`);
      await answered(other.page);
      await answered(page);
      await expect(mineOf(other.page, theirs)).toHaveCount(1);
      expect(await seenThere(), "no label in the browser it was sent from").toEqual([]);

      const mine = unique("From this browser");
      const seenHere = await watchLabels(page, mine);
      await send(page, mine);
      await expect(labelOf(other.page, mine)).toHaveText(own, { timeout: 30_000 });
      await answered(page);
      await expect(mineOf(page, mine)).toHaveCount(1);
      expect(await seenHere(), "no label in the browser it was sent from").toEqual([]);

      // over the bubble, at its right, plain small grey text
      const label = labelOf(page, theirs);
      expect(await look(label)).toEqual({ ...PLAIN, cut: false });
      const l = await box(label);
      const b = await box(mineOf(page, theirs).locator(".bubble"));
      expect(l.y + l.height).toBeLessThanOrEqual(b.y + 1);
      expect(Math.abs(l.x + l.width - (b.x + b.width))).toBeLessThan(2);
      await page.screenshot({ path: info.outputPath("ht179-chat.png") });

      // typed on PC itself: a message with no device
      const word = randomBytes(4).toString("hex");
      const r = await request.post(`${CONTROL}/earlier?word=${word}`);
      expect(r.ok()).toBe(true);
      const { id } = (await r.json()) as { id: string };
      await page.evaluate((to) => { location.hash = to; }, `#/chat/${id}`);
      await expect(labelOf(page, `Earlier chat ${word}`)).toHaveText("PC", { timeout: 30_000 });
    } finally {
      await other.context.close();
    }
  });

  test("messages queued while the Chief answers: the other browser's has its name, this browser's none, and the same once they have gone", async ({ page, browser, request }) => {
    test.setTimeout(150_000);
    await openChat(page);
    const other = await otherBrowser(browser, request);
    try {
      await send(page, unique("Go on until Stop FAKE_CHAT_HANG"));
      const stop = page.getByRole("button", { name: "Stop", exact: true });
      await expect(stop).toBeVisible({ timeout: 30_000 });
      await expect(other.page.getByRole("button", { name: "Stop", exact: true })).toBeVisible({ timeout: 30_000 });

      // written into the answer under way (HT-63), so they are in the chat at once
      const theirs = unique("Queued there");
      const mine = unique("Queued here");
      const seenHere = await watchLabels(page, mine);
      await send(other.page, theirs);
      await expect(labelOf(page, theirs)).toHaveText(other.name, { timeout: 30_000 });
      await send(page, mine);
      await expect(mineOf(other.page, mine)).toHaveCount(1, { timeout: 30_000 });

      // the answer stops before it read them: they wait in the queue, in both browsers
      await stop.click();
      const queued = (p: Page, text: string) => p.locator(".chat-msg.user.queued").filter({ hasText: text });
      for (const p of [page, other.page]) for (const text of [theirs, mine]) await expect(queued(p, text)).toHaveCount(1, { timeout: 30_000 });
      const label = (p: Page, text: string) => queued(p, text).locator(".msg-device .computer-label");
      await expect(label(page, theirs)).toHaveText(other.name);
      await expect(label(page, mine)).toHaveCount(0);
      await expect(label(other.page, theirs)).toHaveCount(0);
      await expect(label(other.page, mine)).toHaveCount(1);

      // Send now: they go
      await page.getByRole("button", { name: "Send now", exact: true }).click({ timeout: 30_000 });
      await expect(page.locator(".chat-msg.user.queued")).toHaveCount(0, { timeout: 30_000 });
      await answered(page);
      await expect(mineOf(page, theirs)).toHaveCount(1);
      await expect(mineOf(page, mine)).toHaveCount(1);
      await expect(labelOf(page, theirs)).toHaveText(other.name);
      expect(await seenHere(), "no label on this browser's own, queued or gone").toEqual([]);
    } finally {
      // the fake Chief hangs until Stop: never leave it so for the next test
      const stop = page.getByRole("button", { name: "Stop", exact: true });
      if (await stop.isVisible()) await stop.click();
      await other.context.close();
    }
  });

  test("at 1280 px a message sent from this browser has no label: not on its way, not once sent, not after a reload", async ({ page }) => {
    await openChat(page);
    const text = unique("Mine on a computer");
    const seen = await watchLabels(page, text);
    await send(page, text);
    await expect(mineOf(page, text)).toHaveCount(1, { timeout: 30_000 });
    await answered(page);
    expect(await seen()).toEqual([]);
    await page.reload();
    await expect(mineOf(page, text)).toHaveCount(1, { timeout: 45_000 });
    await expect(labelOf(page, text)).toHaveCount(0);
  });
});

test.describe("on a phone, 390 px wide", () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

  test("a message sent from this browser has no label: not with Sending…, not once sent, not after a reload", async ({ page }) => {
    // the phone's frames to the relay, kept while `held`
    const link = { held: false, kept: [] as { server: WebSocketRoute; message: string | Buffer }[] };
    await page.routeWebSocket(/\/app\//, (ws) => {
      const server = ws.connectToServer();
      ws.onMessage((message) => { if (link.held) link.kept.push({ server, message }); else server.send(message); });
    });
    await page.goto("/");
    await expect(page.getByText(PHONE_HINT, { exact: true })).toBeVisible({ timeout: 45_000 });
    const text = unique("Mine on the phone");
    const seen = await watchLabels(page, text);
    await page.locator(".composer-editor .cm-content").tap();
    await page.keyboard.insertText(text);
    link.held = true;
    await page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true }).tap();
    await expect(mineOf(page, text).locator(".msg-state")).toHaveText("Sending…");
    await expect(labelOf(page, text)).toHaveCount(0);
    link.held = false;
    for (const { server, message } of link.kept.splice(0)) server.send(message);

    await expect(page.locator(".chat-group.user.outgoing")).toHaveCount(0, { timeout: 30_000 });
    await expect(page.locator(".chat-group").last()).toContainText(ANSWER, { timeout: 30_000 });
    await expect(mineOf(page, text)).toHaveCount(1);
    expect(await seen(), "no label in any drawing").toEqual([]);
    await page.reload();
    await expect(mineOf(page, text)).toHaveCount(1, { timeout: 45_000 });
    await expect(labelOf(page, text)).toHaveCount(0);
  });

  test("Projects' labels have the desktop's look and a long name is cut with …; this browser is listed nowhere as a computer", async ({ page, request }, info) => {
    const long = "Jeffrey's MacBook Pro in the studio upstairs";
    const mac = await Computer.make(request, long, [project("LONG", "A project with a name far too long for one row of a phone"), project("SITE", "Site")]);
    try {
      await mac.online();
      await page.goto("/");
      await expect(page.getByText(PHONE_HINT, { exact: true })).toBeVisible({ timeout: 45_000 });
      await page.getByRole("button", { name: "Menu", exact: true }).tap();
      const menu = page.getByRole("dialog", { name: "Menu" });
      const labels = menu.locator(".menu-project .computer-label");
      await expect(labels).toHaveText([long, long, "PC"], { timeout: 30_000 });
      await expect(labels.first()).toHaveAttribute("title", long);
      expect(await look(labels.nth(0))).toEqual({ ...PLAIN, cut: true });
      expect(await look(labels.nth(1))).toEqual({ ...PLAIN, cut: true });
      expect(await look(labels.nth(2))).toEqual({ ...PLAIN, cut: false });
      // the long project name and the label share the row: neither over the other, nor past the row's end
      const row = await box(menu.locator(".menu-project").first());
      const title = await box(menu.locator(".menu-project .menu-row-title").first());
      const label = await box(labels.first());
      expect(title.width).toBeGreaterThan(60);
      expect(title.x + title.width).toBeLessThanOrEqual(label.x + 0.5);
      expect(label.x + label.width).toBeLessThanOrEqual(row.x + row.width + 0.5);
      expect(row.x + row.width).toBeLessThanOrEqual(390);
      await page.screenshot({ path: info.outputPath("ht179-projects.png") });
      await expect(menu.locator(".menu-projects")).toHaveCount(2);
      await page.keyboard.press("Escape");

      // Switch computer: the two computers, not this browser
      await page.locator(".phone-top .phone-title").getByRole("button").tap();
      const rows = page.getByRole("dialog", { name: "Switch to" }).getByRole("list", { name: "Your computers" }).getByRole("button");
      await expect(rows).toHaveCount(2);
      await expect(rows.filter({ hasText: "Browser" })).toHaveCount(0);
    } finally {
      await mac.forget(request);
    }
  });
});
