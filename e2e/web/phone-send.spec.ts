// HT-149 QA: the text box and sending on a phone (design/pwa-2/README.md, the part Composer, C2 and C3), in Chromium and
// WebKit with Playwright's mobile emulation at 375 × 812, against PC through the fake Hersir Cloud (playwright.config.ts
// starts both), as phone.spec.ts.
// - After Send your message shows at once, within one frame, in its bubble with "Sending…" under it, before PC has it: the
//   phone's frames to the relay are held here (Playwright's routeWebSocket) until the test lets them go. Then the line
//   goes, and the message is there once.
// - The box: one box with radius 24; + on the left and Send on the right; Send off and dim while empty, the accent with
//   text; while the Chief works (the fake Claude Code's FAKE_CHAT_HANG goes on until Stop) and the box is empty a square
//   Stop in the same round button, not teal; with text, Send again. Stop ends the answer: PC writes "Stopped.", the page
//   says "Stopped by you", and the button says Resume.
// - The status line while it works: the live dot and "<step> · N s". The answer's steps fold into one line that opens.
// - + opens one sheet, Add to this message, with Take a photo, Add photos and Add files; Escape and a tap beside it close it.
import { randomBytes } from "node:crypto";
import { expect, test, type Locator, type Page, type WebSocketRoute } from "@playwright/test";
import { CONTROL } from "../../playwright.config";

const HINT = "Message the Chief";
const SENDING = "Sending…";

test.use({ viewport: { width: 375, height: 812 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

type Thread = { id: string; messages: { role: string; text: string | null }[] };

const problems = new WeakMap<Page, string[]>();
test.beforeEach(async ({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) seen.push(`uncaught: ${e.message}`); });
});
test.afterEach(async ({ page }) => {
  expect(problems.get(page) ?? [], "no uncaught error").toEqual([]);
});

const unique = (what: string) => `${what} ${randomBytes(6).toString("hex")}`;
const composer = (page: Page) => page.locator(".composer-editor .cm-content");
const foot = (page: Page) => page.locator(".phone-composer-foot");
const sendButton = (page: Page) => foot(page).getByRole("button", { name: "Send", exact: true });
const stopButton = (page: Page) => foot(page).getByRole("button", { name: "Stop", exact: true });
const plus = (page: Page) => foot(page).getByRole("button", { name: "Add photos or files", exact: true });

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b, "drawn").not.toBeNull();
  return b!;
}

async function openChat(page: Page) {
  await page.goto("/");
  await expect(page).toHaveURL(/#\/chat$/);
  await expect(page.locator(".app.web-app.phone")).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
}

async function setTheme(page: Page, theme: "dark" | "light") {
  await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
}

/** PC's chats, as web_host has them. */
async function pcHas(page: Page, text: string): Promise<boolean> {
  const r = await page.request.get(`${CONTROL}/chat`);
  expect(r.ok()).toBe(true);
  return ((await r.json()) as Thread[]).some((t) => t.messages.some((m) => m.role === "user" && (m.text ?? "").includes(text)));
}

/** A colour as the page computes it from a CSS value (a token like var(--accent)). */
async function colourOf(page: Page, value: string): Promise<string> {
  return page.evaluate((v) => {
    const el = document.createElement("span");
    el.style.background = v;
    document.querySelector(".app")!.appendChild(el);
    const c = getComputedStyle(el).backgroundColor;
    el.remove();
    return c;
  }, value);
}
const discOf = (button: Locator) => button.locator(".phone-disc").evaluate((e) => getComputedStyle(e).backgroundColor);

/** The phone's connection to the relay, passed through; `hold()` keeps what the phone sends until `release()`. */
async function relay(page: Page) {
  const s = { held: false, queue: [] as { server: WebSocketRoute; message: string | Buffer }[] };
  await page.routeWebSocket(/\/app\//, (ws) => {
    const server = ws.connectToServer();
    ws.onMessage((message) => { if (s.held) s.queue.push({ server, message }); else server.send(message); });
  });
  return {
    hold() { s.held = true; },
    get waiting() { return s.queue.length; },
    release() { s.held = false; for (const { server, message } of s.queue.splice(0)) server.send(message); },
  };
}

test("after Send the message shows within a frame with Sending… under it, before PC has it; the line goes once PC has it, and the message shows once", async ({ page }, info) => {
  const link = await relay(page);
  await openChat(page);
  const text = unique("Sent from the phone");
  await composer(page).tap();
  await page.keyboard.insertText(text);
  await expect(sendButton(page)).toBeEnabled();

  // the phone's frames wait: PC can't have it yet. Send, and one frame later the message is on screen with Sending…
  link.hold();
  const seen = await page.evaluate(async () => {
    const send = document.querySelector<HTMLButtonElement>(".phone-composer-foot .phone-send")!;
    send.click();
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    const out = document.querySelector(".chat-group.user.outgoing");
    return { bubble: out?.querySelector(".bubble")?.textContent ?? null, state: out?.querySelector(".msg-state[role=status]")?.textContent ?? null,
      box: document.querySelector(".composer-editor .cm-content")?.textContent ?? null };
  });
  expect(seen.bubble).toContain(text);
  expect(seen.state).toBe(SENDING);
  // the box emptied at Send
  expect(seen.box ?? "").not.toContain(text);
  await page.screenshot({ path: info.outputPath("ht149-sending.png") });

  // still on its way while the frames wait: Sending… stays, and PC hasn't got it
  await page.waitForTimeout(1500);
  expect(link.waiting, "the phone sent something to the relay").toBeGreaterThan(0);
  const mine = page.locator(".chat-group.user").filter({ hasText: text });
  await expect(mine.locator(".msg-state")).toHaveText(SENDING);
  expect(await pcHas(page, text), "PC hasn't got it yet").toBe(false);

  // the frames go: PC has it, the line goes, and the message is there once, with the Chief's answer under it
  link.release();
  await expect.poll(() => pcHas(page, text), { timeout: 30_000 }).toBe(true);
  await expect(page.locator(".msg-state").filter({ hasText: SENDING })).toHaveCount(0, { timeout: 30_000 });
  await expect(page.locator(".chat-group").last()).toContainText("Here is the overview.", { timeout: 30_000 });
  await expect(mine).toHaveCount(1);
  await expect(page.locator(".chat-group.user.outgoing")).toHaveCount(0);
});

test("the box: + on the left and Send on the right, radius 24; Send dim while empty and the accent with text; while the Chief works a square Stop, not teal, which stops it; the status line has the live dot", async ({ page }, info) => {
  await openChat(page);
  const theBox = page.locator(".composer-box.phone-box");
  expect(await theBox.evaluate((e) => getComputedStyle(e).borderTopLeftRadius)).toBe("24px");
  // + on the left, Send on the right, under the text, inside the box
  const b = await box(theBox);
  const p = await box(plus(page));
  const s = await box(sendButton(page));
  const t = await box(composer(page));
  expect(p.x).toBeLessThan(b.x + 16);
  expect(s.x + s.width).toBeGreaterThan(b.x + b.width - 16);
  expect(p.y).toBeGreaterThanOrEqual(t.y + t.height - 1);
  // no row of three under the box
  for (const name of ["Take a photo", "Add photos", "Add files"]) await expect(page.getByRole("button", { name, exact: true })).toHaveCount(0);

  const accent = await colourOf(page, "var(--accent)");
  const live = await colourOf(page, "var(--live)");
  // empty: off and dim
  await expect(sendButton(page)).toBeDisabled();
  await expect(sendButton(page)).not.toHaveClass(/\bready\b/);
  expect(await discOf(sendButton(page))).not.toBe(accent);
  // text: the accent
  await composer(page).tap();
  const text = unique("Go on until Stop FAKE_CHAT_HANG");
  await page.keyboard.insertText(text);
  await expect(sendButton(page)).toBeEnabled();
  await expect(sendButton(page)).toHaveClass(/\bready\b/);
  expect(await discOf(sendButton(page))).toBe(accent);
  await page.screenshot({ path: info.outputPath("ht149-ready.png") });

  // while the Chief works and the box is empty: the square Stop in the same round button, not teal; no Send
  await sendButton(page).tap();
  await expect(stopButton(page)).toBeVisible({ timeout: 30_000 });
  await expect(sendButton(page)).toHaveCount(0);
  await expect(stopButton(page).locator(".phone-square")).toBeVisible();
  await expect(stopButton(page)).toHaveAttribute("title", "Stop the answer");
  const st = await box(stopButton(page));
  expect(Math.abs(st.x - s.x)).toBeLessThan(1);
  expect(st.width).toBeCloseTo(s.width, 0);
  for (const theme of ["dark", "light"] as const) {
    await setTheme(page, theme);
    const l = await colourOf(page, "var(--live)");
    expect(await discOf(stopButton(page)), `${theme}: Stop isn't teal`).not.toBe(l);
    expect(await stopButton(page).locator(".phone-square").evaluate((e) => getComputedStyle(e).backgroundColor)).not.toBe(l);
    await page.screenshot({ path: info.outputPath(`ht149-working-${theme}.png`) });
  }
  await setTheme(page, "dark");
  expect(live).not.toBe("");

  // the status line: the live dot, and the step with its time ("Working · 12 s")
  const status = page.locator(".chat-working.phone-working[role=status]");
  await expect(status).toBeVisible();
  await expect(status.locator('.status-dot[data-status="live"]')).toBeVisible();
  await expect(status.locator(".chat-working-words")).toHaveText(/^[A-Z][a-z]+(?: [^·]+)? · \d+ s/);
  await expect(page.locator(".chat-working-mark")).toHaveCount(0);

  // with text while it works: Send again (the message goes into that answer); empty again: Stop
  await composer(page).tap();
  await page.keyboard.insertText("x");
  await expect(sendButton(page)).toHaveClass(/\bready\b/);
  await expect(stopButton(page)).toHaveCount(0);
  await page.keyboard.press("Backspace");
  await expect(stopButton(page)).toBeVisible();

  // Stop stops it: the status line goes, the button says Resume (the chat ends with your stop), PC wrote Stopped. in the
  // chat and the page says who stopped it
  await stopButton(page).tap();
  await expect(stopButton(page)).toHaveCount(0, { timeout: 30_000 });
  await expect(status).toHaveCount(0);
  await expect(page.locator(".phone-composer-foot").getByRole("button", { name: "Resume", exact: true })).toBeEnabled();
  const r = await page.request.get(`${CONTROL}/chat`);
  const after = ((await r.json()) as Thread[]).find((th) => th.messages.some((m) => (m.text ?? "") === text))!.messages;
  expect(after.at(-1)).toMatchObject({ role: "system", text: "Stopped." });
  await expect(page.getByText("Stopped by you", { exact: true }).last()).toBeVisible({ timeout: 30_000 });
});

test("the answer's steps fold into one line that opens and closes", async ({ page }) => {
  await openChat(page);
  const text = unique("Show me the steps");
  await composer(page).tap();
  await page.keyboard.insertText(text);
  await sendButton(page).tap();
  const answer = page.locator(".chat-group.agent").last();
  await expect(answer).toContainText("Here is the overview.", { timeout: 30_000 });
  await expect(page.locator(".chat-group.user").last()).toContainText(text);
  const line = answer.locator(".steps-line");
  await expect(line).toHaveCount(1);
  await expect(line).toHaveAttribute("aria-expanded", "false");
  await expect(line).not.toHaveText("");
  await expect(answer.locator(".tool-card")).toHaveCount(0);
  expect((await box(line)).height).toBeGreaterThanOrEqual(43.5);
  await line.tap();
  await expect(line).toHaveAttribute("aria-expanded", "true");
  await expect(answer.locator(".steps-list .tool-card").first()).toBeVisible();
  await line.tap();
  await expect(line).toHaveAttribute("aria-expanded", "false");
  await expect(answer.locator(".tool-card")).toHaveCount(0);
});

test("+ opens one sheet, Add to this message, with Take a photo, Add photos and Add files; Escape and a tap beside it close it", async ({ page }, info) => {
  await openChat(page);
  await plus(page).tap();
  const sheet = page.getByRole("dialog", { name: "Add to this message" });
  await expect(sheet).toBeVisible();
  await expect(plus(page)).toHaveAttribute("aria-expanded", "true");
  await expect(sheet.getByRole("button")).toHaveText(["Take a photo", "Add photos", "Add files"]);
  for (const row of await sheet.getByRole("button").all()) expect((await box(row)).height).toBeGreaterThanOrEqual(44);
  for (const theme of ["dark", "light"] as const) {
    await setTheme(page, theme);
    await page.screenshot({ path: info.outputPath(`ht149-plus-sheet-${theme}.png`) });
  }
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
  await expect(plus(page)).toHaveAttribute("aria-expanded", "false");
  // a tap beside it closes it too, and nothing was added
  await plus(page).tap();
  await expect(sheet).toBeVisible();
  await page.mouse.click(187, 60);
  await expect(sheet).toHaveCount(0);
  await expect(page.getByRole("list", { name: "Files to add" })).toHaveCount(0);
});
