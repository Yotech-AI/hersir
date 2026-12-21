// HT-150 QA (design/pwa-2/README.md, *The chat* 5 and 6; C6 and C7): the phone's chat offline, with the computer asleep,
// and after a reconnect. In Chromium and WebKit with Playwright's mobile emulation at 375 × 812, against PC through the
// fake Hersir Cloud (playwright.config.ts starts both), as phone-send.spec.ts.
// - C6: the browser set offline. The chat and the draft stay, under the band "No connection. What is here stays, and a
//   new message waits on this phone."; a message written then shows "Waits for the connection · Cancel", survives a
//   reload, and goes by itself once the phone is online, in the order written; Cancel takes one out, and it never goes.
// - C7: PC "sleeps" as in hosts-phone.spec.ts: the phone's connection to the relay is closed and new ones are refused.
//   The band "PC is asleep since HH:MM. The Chief answers when it wakes." with Switch, which opens Switch computer; PC
//   with the hollow ring; a message sent then shows "Waits for PC" and goes once PC answers again (the phone asks every
//   30 s, and when the PWA shows again).
// - A reconnect keeps the messages (the same elements: the chat isn't drawn again) and the place scrolled to; at the
//   bottom it stays at the bottom.
import { randomBytes } from "node:crypto";
import { expect, test, type Page, type WebSocketRoute } from "@playwright/test";
import { CONTROL } from "../../playwright.config";

const HINT = "Message the Chief";
const OFFLINE_BAND = "No connection. What is here stays, and a new message waits on this phone.";
const WAITS_CONNECTION = "Waits for the connection · Cancel";
const WAITS_PC = "Waits for PC";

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
const sendButton = (page: Page) => page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true });
const band = (page: Page) => page.locator(".phone-island > .chat-band");
const mine = (page: Page, text: string) => page.locator(".chat-group.user").filter({ hasText: text });

async function openChat(page: Page) {
  await page.goto("/");
  await expect(page).toHaveURL(/#\/chat$/);
  await expect(page.locator(".app.web-app.phone")).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 45_000 });
}

async function setTheme(page: Page, theme: "dark" | "light") {
  await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
}

/** Types `text` in the box (and sends it unless `send` is false). */
async function write(page: Page, text: string, send = true) {
  await composer(page).tap();
  await page.keyboard.insertText(text);
  if (send) await sendButton(page).tap();
}

/** `text` sent while all is well, and the Chief's answer. */
async function chatWithChief(page: Page, text: string) {
  await write(page, text);
  await expect(mine(page, text)).toHaveCount(1, { timeout: 30_000 });
  await expect(page.locator(".chat-group").last()).toContainText("Here is the overview.", { timeout: 30_000 });
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0, { timeout: 30_000 });
}

/** The user messages PC's chats have that contain `mark`, in the order PC got them. */
async function pcGot(page: Page, mark: string): Promise<string[]> {
  const r = await page.request.get(`${CONTROL}/chat`);
  expect(r.ok()).toBe(true);
  return ((await r.json()) as Thread[]).flatMap((t) => t.messages.filter((m) => m.role === "user" && (m.text ?? "").includes(mark)).map((m) => m.text!.trim()));
}

/** The phone's connection to the relay, passed through until `cut()`: then closed, and every new one too, until `mend()`. */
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

test("C6: offline the chat and the draft stay under the band; a message written then waits with Cancel, survives a reload, and goes by itself once online, in the order written; Cancel takes one out", async ({ page, context }, info) => {
  test.setTimeout(150_000);
  await openChat(page);
  const mark = randomBytes(6).toString("hex");
  const before = `Before offline ${mark}`;
  await chatWithChief(page, before);

  await context.setOffline(true);
  await expect(band(page)).toHaveText(OFFLINE_BAND, { timeout: 20_000 });
  await expect(band(page)).toHaveAttribute("role", "status");
  // the chat stays, readable and writable; no full-screen No connection
  await expect(mine(page, before)).toBeVisible();
  await expect(page.getByRole("heading", { name: "No connection" })).toHaveCount(0);
  await expect(page.locator(".phone-island > .phone-page")).not.toHaveClass(/host-gone/);
  await expect(page.locator(".places")).toBeVisible();

  // three messages written offline: each waits, in the order written, with the line and its Cancel
  const [a, b, c] = [`First ${mark}`, `Second ${mark}`, `Third ${mark}`];
  for (const t of [a, b, c]) {
    await write(page, t);
    await expect(mine(page, t).locator(".msg-state")).toHaveText(WAITS_CONNECTION);
  }
  const waiting = page.locator(".chat-group.user.outgoing.waiting");
  await expect(waiting).toHaveCount(3);
  expect(await waiting.locator(".bubble").allTextContents()).toEqual([a, b, c]);
  // a draft in the box stays while offline
  const draft = `A draft ${mark}`;
  await write(page, draft, false);
  await expect(composer(page)).toContainText(draft);
  await page.waitForTimeout(1000);
  await expect(composer(page)).toContainText(draft);
  await expect(band(page)).toHaveText(OFFLINE_BAND);
  await setTheme(page, "dark");
  await page.screenshot({ path: info.outputPath("c6-375-dark.png") });
  await setTheme(page, "light");
  await page.screenshot({ path: info.outputPath("c6-375-light.png") });
  // PC has none of them
  expect(await pcGot(page, mark)).toEqual([before]);

  // Cancel takes the second out
  await mine(page, b).getByRole("button", { name: "Cancel", exact: true }).tap();
  await expect(mine(page, b)).toHaveCount(0);
  await expect(waiting).toHaveCount(2);

  // a reload keeps the waiting ones (localStorage), still offline
  const kept = await page.evaluate(() => localStorage.getItem("hersir.chat.outbox") ?? "");
  expect(kept).toContain(a);
  expect(kept).toContain(c);
  expect(kept).not.toContain(b);
  await page.reload();
  await expect(band(page)).toHaveText(OFFLINE_BAND, { timeout: 30_000 });
  await expect(page.getByRole("heading", { name: "No connection" })).toHaveCount(0);
  await expect(waiting).toHaveCount(2, { timeout: 20_000 });
  expect(await waiting.locator(".bubble").allTextContents()).toEqual([a, c]);
  await expect(mine(page, a).locator(".msg-state")).toHaveText(WAITS_CONNECTION);

  // what the third message's line says, each time it changes, from here on: once it showed Sending… it shouldn't wait again
  await page.evaluate((t) => {
    const log: string[] = [];
    (window as unknown as { __lines: string[] }).__lines = log;
    const look = () => {
      const g = [...document.querySelectorAll(".chat-group.user")].filter((e) => e.textContent?.includes(t));
      const now = g.map((e) => e.querySelector(".msg-state")?.textContent ?? "-").join(" | ") || "none";
      if (log[log.length - 1] !== now) log.push(now);
    };
    look();
    new MutationObserver(look).observe(document.body, { subtree: true, childList: true, characterData: true });
  }, c);
  const lines = () => page.evaluate(() => (window as unknown as { __lines: string[] }).__lines);

  // online again: they go by themselves, in the order written; the second never does
  await context.setOffline(false);
  await expect(band(page)).toHaveCount(0, { timeout: 30_000 });
  await expect.poll(() => pcGot(page, mark), { timeout: 60_000 }).toEqual([before, a, c]);
  await expect(waiting).toHaveCount(0, { timeout: 30_000 });
  await expect(mine(page, a)).toHaveCount(1);
  await expect(mine(page, c)).toHaveCount(1);
  await expect(mine(page, a).locator(".msg-state")).toHaveCount(0, { timeout: 20_000 });
  await expect(mine(page, b)).toHaveCount(0);
  // the Chief is done with both (the box holds the draft, so there is no Stop to wait for)
  await expect(page.locator(".chat-working")).toHaveCount(0, { timeout: 60_000 });
  await expect.poll(() => page.evaluate(() => localStorage.getItem("hersir.chat.outbox") ?? ""), { timeout: 30_000 }).not.toContain(mark);
  await expect(waiting).toHaveCount(0);
  expect(await pcGot(page, mark)).toEqual([before, a, c]);
  // the third went once: after Sending… it never showed Waits for PC again
  const seen = await lines();
  const sent = seen.findIndex((l) => l.includes("Sending…"));
  expect(seen.slice(sent < 0 ? seen.length : sent).filter((l) => /Waits for/.test(l)), JSON.stringify(seen)).toEqual([]);
  await expect(composer(page)).toContainText(draft);
});

test("C7: with PC asleep the chat stays under PC is asleep since HH:MM with Switch, which opens Switch computer; a message sent then waits for PC and goes once PC answers again", async ({ page }, info) => {
  test.setTimeout(150_000);
  const link = await relay(page);
  await openChat(page);
  const mark = randomBytes(6).toString("hex");
  const before = `Before PC sleeps ${mark}`;
  await chatWithChief(page, before);

  await link.cut();
  await expect(band(page)).toBeVisible({ timeout: 30_000 });
  await expect(band(page)).toHaveText(/^PC is asleep since \d\d:\d\d\. The Chief answers when it wakes\. Switch$/);
  await expect(band(page)).toHaveAttribute("role", "status");
  // PC ⌄ with the hollow ring; the chat stays, not dimmed and not inert; no offline page, no P13 band
  await expect(page.locator(".phone-top .phone-computer .status-dot[data-status='off']")).toHaveCount(1);
  await expect(mine(page, before)).toBeVisible();
  await expect(page.locator(".phone-island > .phone-page")).not.toHaveClass(/host-gone/);
  await expect(page.locator(".host-band")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "PC is offline" })).toHaveCount(0);

  // Switch opens Switch computer
  await band(page).getByRole("button", { name: "Switch", exact: true }).tap();
  // HT-137: the e2e builds turn Teams on (VITE_HERSIR_TEAMS=1), so Switch computer is HT-134's switcher "Switch to"
  const sheet = page.getByRole("dialog", { name: "Switch to" });
  await expect(sheet).toBeVisible();
  await expect(sheet.getByRole("button", { name: /^PC/ })).toContainText(/Asleep/);
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);

  // a message sent now waits for PC, without Cancel
  const asleep = `While PC sleeps ${mark}`;
  await write(page, asleep);
  await expect(mine(page, asleep).locator(".msg-state")).toHaveText(WAITS_PC);
  await expect(mine(page, asleep).getByRole("button", { name: "Cancel" })).toHaveCount(0);
  await setTheme(page, "dark");
  await page.screenshot({ path: info.outputPath("c7-375-dark.png") });
  await setTheme(page, "light");
  await page.screenshot({ path: info.outputPath("c7-375-light.png") });
  expect(await pcGot(page, mark)).toEqual([before]);

  // PC wakes: within the phone's 30 s check the band goes, and the message goes by itself
  link.mend();
  await expect(band(page)).toHaveCount(0, { timeout: 45_000 });
  await expect.poll(() => pcGot(page, mark), { timeout: 30_000 }).toEqual([before, asleep]);
  await expect(mine(page, asleep)).toHaveCount(1);
  await expect(mine(page, asleep).locator(".msg-state")).toHaveCount(0, { timeout: 20_000 });
  await expect(page.locator(".phone-top .phone-computer .status-dot")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0, { timeout: 60_000 });
});

test("a reconnect keeps the messages and the place scrolled to; at the bottom it stays at the bottom", async ({ page }) => {
  test.setTimeout(180_000);
  const link = await relay(page);
  await openChat(page);
  const mark = randomBytes(6).toString("hex");
  // a chat long enough to scroll: three tall messages and their answers
  for (let i = 1; i <= 3; i++) await chatWithChief(page, `Line ${i} ${mark}\n${Array.from({ length: 14 }, (_, k) => `row ${k}`).join("\n")}`);
  const scroller = page.locator(".chat-scroll");
  const room = await scroller.evaluate((e) => e.scrollHeight - e.clientHeight);
  expect(room, "the chat scrolls").toBeGreaterThan(400);

  /** A reconnect: PC's session ends, then a new one starts (the PWA shown again asks at once). */
  const reconnect = async () => {
    await link.cut();
    await expect(band(page)).toBeVisible({ timeout: 30_000 });
    link.mend();
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
    await expect(band(page)).toHaveCount(0, { timeout: 45_000 });
    await expect(page.locator(".phone-top .phone-computer .status-dot")).toHaveCount(0);
    // what changed since is asked for; give it time to come and draw
    await page.waitForTimeout(2000);
  };

  // scrolled up into the middle; each message element is marked, to see the chat isn't drawn again
  const first = mine(page, `Line 1 ${mark}`);
  await first.scrollIntoViewIfNeeded();
  await scroller.evaluate((e) => { e.scrollTop = Math.round((e.scrollHeight - e.clientHeight) / 2); });
  await page.waitForTimeout(500);
  const at = await scroller.evaluate((e) => e.scrollTop);
  const count = await page.locator(".chat-group").count();
  await page.evaluate(() => document.querySelectorAll(".chat-group").forEach((e) => { (e as HTMLElement).dataset.qaMark = "kept"; }));

  await reconnect();
  expect(Math.abs((await scroller.evaluate((e) => e.scrollTop)) - at), "the place scrolled to stays").toBeLessThanOrEqual(2);
  await expect(page.locator(".chat-group")).toHaveCount(count);
  // the same elements: none was drawn again
  expect(await page.locator(".chat-group:not([data-qa-mark='kept'])").count()).toBe(0);
  for (let i = 1; i <= 3; i++) await expect(mine(page, `Line ${i} ${mark}`)).toHaveCount(1);

  // at the bottom: it stays at the bottom, with the same messages (the chat draws only the messages near the view, so
  // they are counted and read again here)
  await scroller.evaluate((e) => { e.scrollTop = e.scrollHeight; });
  await page.waitForTimeout(500);
  const atEnd = await page.locator(".chat-group").allTextContents();
  await reconnect();
  expect(await scroller.evaluate((e) => e.scrollHeight - e.clientHeight - e.scrollTop)).toBeLessThanOrEqual(2);
  await expect(page.locator(".chat-group")).toHaveText(atEnd);
});

// HT-150 QA (the fix round): with the chat kept on the phone, a fresh load still opens a push about an item in the one chat
// there with What you answer, and an earlier chat by its address with its title. These pass without lib/session.ts too
// (the race it fixes shows in phone.spec.ts's item push asked in an earlier chat, which fails without it); they keep the
// kept chat from hiding what a load reads.
test("with the chat kept on the phone, a load while PC connects reads again once connected: a push about an item in the one chat shows What you answer, and an earlier chat gets its title", async ({ page }) => {
  test.setTimeout(120_000);
  const post = async <T,>(path: string): Promise<T> => {
    const r = await page.request.post(`${CONTROL}${path}`);
    expect(r.ok(), path).toBe(true);
    return (await r.json()) as T;
  };
  await openChat(page);
  await expect.poll(() => page.evaluate(() => localStorage.getItem("hersir.chat.outbox") ?? ""), { timeout: 30_000 }).not.toBe("");

  // an item the Chief asks in the one chat; the push opens #/chat?item=<id> on a fresh load
  const word = randomBytes(6).toString("hex");
  const asked = await post<{ id: string; thread: string }>(`/item?word=${word}`);
  await page.goto("about:blank");
  await page.goto(`/#/chat?item=${asked.id}`);
  await expect(page.getByText(`Shall I go on with ${word}?`)).toBeInViewport({ timeout: 30_000 });
  await expect(page.getByRole("group", { name: "What you answer" })).toContainText(`Question ${word}`, { timeout: 30_000 });
  await expect(page.locator(".phone-top .phone-title")).toHaveText("PC");

  // an earlier chat opened by its address on a fresh load: read only, with its own title once PC answers
  const earlier = await post<{ id: string; title: string }>(`/earlier?word=${randomBytes(6).toString("hex")}`);
  await page.goto("about:blank");
  await page.goto(`/#/chat/${earlier.id}`);
  await expect(page.getByText("An earlier chat. Read only.", { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".phone-top .phone-title")).toHaveText(earlier.title, { timeout: 30_000 });
  await expect(page.locator(".composer-editor")).toHaveCount(0);
});
