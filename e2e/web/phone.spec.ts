// The PWA on a phone (GA-398 QA; design/hersir-phone.md, GA-321's P9, P10 and P14), in Chromium and WebKit with
// Playwright's mobile emulation (a touch screen, isMobile, 375 × 812 and 430 × 932), against PC through the fake Hersir
// Cloud as chat.spec.ts (playwright.config.ts starts both). Under 600px the web app shows the one chat (HT-10) full screen,
// with ☰ and the computer's name at the top (HT-146): no list of chats, no New chat; Earlier chats, from the side menu's All
// earlier chats, with Back, and an earlier chat to read with Back and its title; a push about an item (#/chat?item=<id>) opens
// the chat at that item; its message box stays above the keyboard; Take a photo, Add photos and Add files (in +'s sheet, HT-149) send what is
// picked up to PC with the message; the Chief's waiting calls have Approve and Discard full width, a held card's OK too,
// and PC acts on each tap; a card link says Open this on a computer.; every touch target is at least 44px.
//
// A call that waits for your OK and a held card need an answer that used a tool from outside Hersir before them (HT-18: per
// answer, not per chat): the fake Claude Code's FAKE_OUTSIDE makes its answer use WebSearch first. Its FAKE_REMEMBER calls
// memory_append (kept then for your OK). "create task <title> in KADE" is handed to KADE's Coordinator, which creates
// the card (held then, when that answer was handed on after a tool from outside Hersir). The host still refuses the
// Chief's own create_task (HT-46). web_host's
// `GET /pending?thread=<id>` gives a chat's kept calls and `GET /task?id=<KEY-n>` a card's hold. HT-10: `POST
// /earlier?word=<w>` makes an earlier chat and `POST /item?word=<w>[&thread=<id>]` has the Chief ask something there.
import { createHash, randomBytes } from "node:crypto";
import { crc32, deflateSync } from "node:zlib";
import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";
import { CONTROL } from "../../playwright.config";

/** HT-149: the phone's text box hint, the same on every computer (before it, "Message the Chief on PC…"). */
const HINT = "Message the Chief";

const ON_A_COMPUTER = "Open this on a computer.";
const SIZES = [{ width: 375, height: 812 }, { width: 430, height: 932 }] as const;
/** GA-321's size-touch: the least touch target on a phone. */
const TOUCH = 44;

type ChatFile = { name: string; mime: string; bytes: number; sha256: string; copyBytes: number | null; copySha256: string | null };
type Thread = { id: string; title: string | null; messages: { role: string; text: string | null; files: ChatFile[] }[] };
type Kept = { id: string; tool: string; args: Record<string, unknown>; status: string; result: string | null };

test.use({ viewport: SIZES[0], isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

async function control<T>(request: APIRequestContext, path: string, method: "GET" | "POST" = "GET"): Promise<T> {
  const r = method === "POST" ? await request.post(`${CONTROL}${path}`) : await request.get(`${CONTROL}${path}`);
  expect(r.ok(), `${path}: ${r.status()} ${await r.text()}`).toBe(true);
  return (await r.json()) as T;
}

const unique = (what: string) => `${what} ${randomBytes(6).toString("hex")}`;

/** Every uncaught error of the page and every CSP violation, checked after each test (as chat.spec.ts). */
const problems = new WeakMap<Page, string[]>();

test.beforeEach(async ({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  // WebKit now and then reports "ResizeObserver loop completed with undelivered notifications" as an error: a notice that a
  // ResizeObserver's answer changed a size in the same frame, harmless, and not an error of the app's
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

const phone = (page: Page) => page.locator(".app.web-app.phone");
const topTitle = (page: Page) => page.locator(".phone-top .phone-title");
const composer = (page: Page) => page.locator(".composer-editor .cm-content");
const sendButton = (page: Page) => page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true });

const backButton = (page: Page) => page.locator(".phone-top").getByRole("button", { name: "Back", exact: true });
/** What sits at the top bar's left (HT-146): Menu (☰) or Back. */
const leftOfTop = (page: Page) => page.locator(".phone-top .phone-top-start").evaluate((e) => e.firstElementChild?.getAttribute("aria-label") ?? e.firstElementChild?.className ?? null);
/** HT-146: the chat's title, the computer's name with ⌄. */
const CHAT_TITLE = "PC";

/** Opens the web app on the phone: the one chat (HT-10), once PC's Chief is there: ☰ and PC at the top (HT-146). */
async function openChat(page: Page, theme: "dark" | "light" = "dark") {
  await page.goto("/");
  await expect(page).toHaveURL(/#\/chat$/);
  await expect(phone(page)).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(topTitle(page)).toHaveText(CHAT_TITLE);
  await setTheme(page, theme);
}

async function setTheme(page: Page, theme: "dark" | "light") {
  await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
}

/** `text` with Send in the one chat, and the Chief's answer: the id of the chat on PC it went in. The address stays #/chat. */
async function say(page: Page, request: APIRequestContext, text: string, answer: string | RegExp = "Here is the overview."): Promise<string> {
  await sendText(page, text);
  await answered(page, text, answer);
  await expect(page).toHaveURL(/#\/chat$/);
  return threadWith(request, text);
}

/** The id of PC's chat with a message that says `text`. */
async function threadWith(request: APIRequestContext, text: string): Promise<string> {
  let id = "";
  await expect.poll(async () => (id = (await control<Thread[]>(request, "/chat")).find((t) => t.messages.some((m) => m.text === text))?.id ?? ""),
    { timeout: 30_000 }).not.toBe("");
  return id;
}

/** An earlier chat on PC (web_host's POST /earlier): its id, its title ("Earlier chat <word>") and the one you write in. */
async function earlierChat(request: APIRequestContext): Promise<{ id: string; title: string; main: string }> {
  return control(request, `/earlier?word=${randomBytes(6).toString("hex")}`, "POST");
}

/** Types `text` in the message box and taps Send (Enter is a new line on a phone). */
async function sendText(page: Page, text: string) {
  await composer(page).tap();
  await page.keyboard.insertText(text);
  await expect(sendButton(page)).toBeEnabled();
  await sendButton(page).tap();
}

/** The Chief's answer to `text` is done in the page: its "Here is the overview." or "Done: …" in the chat's last group, and
 *  no Stop. (HT-10: the one chat holds the answers to every test's messages before, so it is the last group that answers.) */
async function answered(page: Page, text: string, answer: string | RegExp = "Here is the overview.") {
  const mine = page.locator(".chat-group.user").filter({ hasText: text.slice(0, 60) });
  await expect(mine).toHaveCount(1, { timeout: 30_000 });
  await expect(page.locator(".chat-group").last()).toHaveClass(/\bagent\b/, { timeout: 30_000 });
  await expect(page.locator(".chat-group").last()).toContainText(answer, { timeout: 30_000 });
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0, { timeout: 30_000 });
}

/** PC's chat with that id. */
async function pcThread(request: APIRequestContext, id: string): Promise<Thread | undefined> {
  return (await control<Thread[]>(request, "/chat")).find((t) => t.id === id);
}

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b, "drawn").not.toBeNull();
  return b!;
}

/** Every touch target in the page under 44px high (or wide, for one with no text), as "what: w × h". Inline links in a
 *  message's text aren't targets of their own (WCAG 2.5.8's inline exception), nor are the hidden file inputs. */
async function smallTargets(page: Page): Promise<string[]> {
  return page.evaluate((min) => {
    const out: string[] = [];
    const seen = document.querySelectorAll<HTMLElement>("button, a[href], [role=button], [role=menuitem], [role=tab], input:not([type=hidden]), select, summary");
    for (const el of Array.from(seen)) {
      if (el.matches(".phone-file") || el.closest(".prose, .cm-content, .bubble")) continue;
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      if (r.width === 0 || r.height === 0 || style.visibility === "hidden" || style.display === "none") continue;
      const iconOnly = !(el.textContent ?? "").trim();
      if (r.height < min - 0.5 || (iconOnly && r.width < min - 0.5)) {
        const name = el.getAttribute("aria-label") || el.getAttribute("title") || (el.textContent ?? "").trim().slice(0, 40) || el.className;
        out.push(`${el.tagName.toLowerCase()} "${name}": ${Math.round(r.width)} × ${Math.round(r.height)}`);
      }
    }
    return out;
  }, TOUCH);
}

/** A small PNG photo (64 × 64 of noise) with a text chunk that says `marker`. */
function photo(marker: string): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const head = Buffer.alloc(4);
    head.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([head, body, crc]);
  };
  const side = 64;
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(side, 0);
  ihdr.writeUInt32BE(side, 4);
  ihdr.set([8, 2, 0, 0, 0], 8);
  const row = 1 + side * 3;
  const raw = randomBytes(row * side);
  for (let y = 0; y < side; y++) raw[y * row] = 0;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr), chunk("tEXt", Buffer.from(`Comment\0${marker}`, "latin1")), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0)),
  ]);
}

const sha = (b: Buffer) => createHash("sha256").update(b).digest("hex");

// ---------------------------------------------------------------------------------------------------------------------

for (const size of SIZES) {
  test.describe(`${size.width} × ${size.height}`, () => {
    test.use({ viewport: size });

    test("the one chat (HT-10) in dark and light: ☰ at the top bar's left and PC (HT-146); no list of chats, no New chat, no Archive; Send stays in #/chat and makes no new chat", async ({ page, request }, info) => {
      await openChat(page);
      // only the phone's layout: no sidebar, no desktop topbar, no chat list island or side island
      await expect(page.locator("#sidebar, .topbar, .chat-threads, .chat-side-in")).toHaveCount(0);
      // HT-10: the chats' list, New chat and the Archive are gone; the top bar is ☰ and PC with ⌄ (HT-146), nothing else
      await expect(page.getByRole("navigation", { name: "Chats" })).toHaveCount(0);
      await expect(page.locator(".phone-threads, .phone-th")).toHaveCount(0);
      await expect(page.getByRole("link", { name: "New chat", exact: true })).toHaveCount(0);
      await expect(page.getByRole("link", { name: "Archive", exact: true })).toHaveCount(0);
      expect(await leftOfTop(page)).toBe("Menu");
      await expect(page.locator(".phone-top a")).toHaveCount(0);
      await expect(page.locator(".phone-top button")).toHaveCount(2);
      await expect(page.locator(".phone-top .phone-computer")).toHaveAccessibleName("PC. Switch computer");
      await expect(page.locator(".composer-editor")).toBeVisible();

      // what you write goes in the one chat: the address stays #/chat in the same step, and PC makes no new chat
      const chats = (await control<Thread[]>(request, "/chat")).length;
      const steps = await page.evaluate(() => history.length);
      const text = unique("In the one chat");
      const id = await say(page, request, text);
      const next = unique("Still the one chat");
      expect(await say(page, request, next), "the next message goes in the same chat").toBe(id);
      expect(await page.evaluate(() => history.length)).toBe(steps);
      expect((await control<Thread[]>(request, "/chat")).length, "no new chat on PC").toBe(chats);
      await expect(topTitle(page)).toHaveText(CHAT_TITLE);
      await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1);

      // the frame: the top bar 48 high on the background (HT-146), the island 6px from the sides, the chat full screen in it
      const top = await box(page.locator(".phone-top"));
      expect(top.height).toBe(48);
      const island = await box(page.locator(".phone-island"));
      expect(island.x).toBeCloseTo(6, 0);
      expect(island.x + island.width).toBeCloseTo(size.width - 6, 0);
      expect(island.y).toBeCloseTo(top.y + top.height, 0);
      expect(island.y + island.height).toBeLessThanOrEqual(size.height);
      const composerBox = await box(page.locator(".chat-composer"));
      expect(composerBox.y + composerBox.height).toBeCloseTo(island.y + island.height, 0);

      for (const theme of ["dark", "light"] as const) {
        await setTheme(page, theme);
        // the island is the theme's island, the background its canvas: they differ, and light is light
        const [islandBg, bodyText] = await page.evaluate(() => [getComputedStyle(document.querySelector(".phone-island")!).backgroundColor,
          getComputedStyle(document.querySelector(".phone-island")!).color]);
        const lum = (c: string) => { const [r, g, b] = c.match(/[\d.]+/g)!.map(Number); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
        if (theme === "light") expect(lum(islandBg)).toBeGreaterThan(lum(bodyText));
        else expect(lum(islandBg)).toBeLessThan(lum(bodyText));
        expect.soft(await smallTargets(page), `${theme}: every touch target at least 44px`).toEqual([]);
        await page.screenshot({ path: info.outputPath(`ht10-chat-${size.width}-${theme}.png`) });
      }
    });

    test("Earlier chats (HT-10, HT-146's C8): the side menu's All earlier chats opens them with Back, a search and without the one chat; one opens to read with Back and its title; Back and Back to the chat go to the chat", async ({ page, request }, info) => {
      const earlier = await earlierChat(request);
      await openChat(page);
      // HT-146: the link above the one chat's first message is gone; Earlier chats are in the side menu
      await expect(page.locator(".chat-older")).toHaveCount(0);
      await page.locator(".phone-top").getByRole("button", { name: "Menu", exact: true }).tap();
      const all = page.getByRole("dialog", { name: "Menu" }).getByRole("link", { name: "All earlier chats", exact: true });
      expect((await box(all)).height).toBeGreaterThanOrEqual(TOUCH - 0.5);
      await all.tap();
      await expect(page).toHaveURL(/#\/chats$/);
      await expect(topTitle(page)).toHaveText("Earlier chats");
      expect(await leftOfTop(page)).toBe("Back");
      await expect(page.locator(".phone-top .phone-computer, .places")).toHaveCount(0);
      const search = page.getByRole("searchbox", { name: "Search earlier chats" });
      await expect(search).toBeVisible();
      // the earlier chat is listed, the one you write in isn't
      const listed = page.getByRole("list", { name: "Earlier chats" });
      await expect(listed.locator(`a[href="#/chat/${earlier.id}"]`)).toBeVisible({ timeout: 30_000 });
      await expect(page.locator(`a[href="#/chat/${earlier.main}"]`)).toHaveCount(0);
      expect.soft(await smallTargets(page), "Earlier chats: every touch target at least 44px").toEqual([]);
      await page.screenshot({ path: info.outputPath(`ht10-earlier-chats-${size.width}.png`) });
      // the search finds it by its message
      await search.fill(earlier.title.split(" ").at(-1)!);
      const found = page.getByRole("list", { name: "Chats found" }).locator(`a[href="#/chat/${earlier.id}"]`);
      await expect(found).toBeVisible({ timeout: 30_000 });

      // open it: Back and its title, the line that says it is there to read, its messages, no text box
      await found.tap();
      await expect(page).toHaveURL(new RegExp(`#/chat/${earlier.id}$`));
      await expect(topTitle(page)).toHaveText(earlier.title);
      expect(await leftOfTop(page)).toBe("Back");
      await expect(page.locator(".phone-top .phone-computer, .places")).toHaveCount(0);
      await expect(page.getByText("An earlier chat. Read only.", { exact: true })).toBeVisible();
      await expect(page.locator(".chat-group.user").filter({ hasText: earlier.title })).toHaveCount(1, { timeout: 30_000 });
      await expect(page.locator(".composer-editor")).toHaveCount(0);
      const backToChat = page.getByRole("link", { name: "Back to the chat", exact: true });
      expect((await box(backToChat)).height).toBeGreaterThanOrEqual(TOUCH - 0.5);
      for (const theme of ["dark", "light"] as const) {
        await setTheme(page, theme);
        expect.soft(await smallTargets(page), `${theme}: every touch target at least 44px`).toEqual([]);
        await page.screenshot({ path: info.outputPath(`ht10-earlier-${size.width}-${theme}.png`) });
      }
      await setTheme(page, "dark");

      // Back: Earlier chats, the step before; Back again: the chat
      await backButton(page).tap();
      await expect(page).toHaveURL(/#\/chats$/);
      await expect(topTitle(page)).toHaveText("Earlier chats");
      await backButton(page).tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(topTitle(page)).toHaveText(CHAT_TITLE);
      await expect(page.getByText(HINT, { exact: true })).toBeVisible();

      // an earlier chat opened from a link (nothing of the web app behind it): Back goes to the chat in its place
      await page.goto(`/#/chat/${earlier.id}`);
      await expect(page.getByText("An earlier chat. Read only.", { exact: true })).toBeVisible({ timeout: 30_000 });
      await backButton(page).tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(topTitle(page)).toHaveText(CHAT_TITLE);
      // and Back to the chat, in the line over it
      await page.goto(`/#/chat/${earlier.id}`);
      await expect(backToChat).toBeVisible({ timeout: 30_000 });
      await backToChat.tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
      expect(await leftOfTop(page)).toBe("Menu");
    });

    test("the chat full screen (P10): Enter makes a new line; Send sends both lines in one message, in the one chat, without a new step", async ({ page, request }) => {
      await openChat(page);
      // the keyboard doesn't come up by itself
      expect(await page.evaluate(() => !!document.activeElement?.closest(".cm-editor"))).toBe(false);
      // the message box (HT-149): + for photos and files, and a round Send, off while the box is empty; no row of three
      const foot = page.locator(".phone-composer-foot");
      await expect(foot.getByRole("button", { name: "Add photos or files", exact: true })).toBeVisible();
      for (const name of ["Take a photo", "Add photos", "Add files"]) await expect(page.getByRole("button", { name, exact: true })).toHaveCount(0);
      await expect(sendButton(page)).toBeDisabled();
      await expect(page.getByText(HINT, { exact: true })).toBeVisible();

      // Enter makes a new line: nothing goes
      const first = unique("First line");
      const second = unique("Second line");
      await composer(page).tap();
      await page.keyboard.insertText(first);
      await page.keyboard.press("Enter");
      await page.keyboard.insertText(second);
      await expect(page.locator(".chat-group.user").filter({ hasText: first })).toHaveCount(0);
      await expect(composer(page)).toContainText(first);
      await expect(composer(page)).toContainText(second);
      const steps = await page.evaluate(() => history.length);

      // Send: in the one chat, at the same address and in the same step
      await sendButton(page).tap();
      await answered(page, second);
      await expect(page).toHaveURL(/#\/chat$/);
      expect(await page.evaluate(() => history.length)).toBe(steps);
      await expect(topTitle(page)).toHaveText(CHAT_TITLE);
      // PC has both lines in one message
      await expect.poll(async () => (await control<Thread[]>(request, "/chat")).flatMap((t) => t.messages).find((m) => m.role === "user" && (m.text ?? "").includes(first))?.text ?? "",
        { timeout: 30_000 }).toMatch(new RegExp(`${first}\\s*\\n+\\s*${second}`));

      // the chat is full screen: the conversation and the message box fill the island; the box is at its foot
      const island = await box(page.locator(".phone-island"));
      const box2 = await box(page.locator(".chat-composer"));
      expect(box2.y + box2.height).toBeCloseTo(island.y + island.height, 0);
      expect(box2.width).toBeCloseTo(island.width, 0);
      // your message on the right
      const bubble = await box(page.locator(".chat-msg.user .bubble").last());
      expect(bubble.x + bubble.width).toBeGreaterThan(island.x + island.width - 30);

      expect.soft(await smallTargets(page)).toEqual([]);
    });
  });
}

test("a push about an item (#/chat?item=<id>, HT-7) opens the one chat at that item and the next message answers it; one asked in an earlier chat opens that chat to read", async ({ page, request }) => {
  test.setTimeout(120_000);
  // the Chief asks in the one chat; the push's tap opens the web app at #/chat?item=<id> (push.ts openAddress)
  const word = randomBytes(6).toString("hex");
  const asked = await control<{ id: string; thread: string }>(request, `/item?word=${word}`, "POST");
  await page.goto(`/#/chat?item=${asked.id}`);
  await expect(phone(page)).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(topTitle(page)).toHaveText(CHAT_TITLE);
  expect(await leftOfTop(page)).toBe("Menu");
  // at that item: what it asks is in view, and above the text box your next message answers it
  await expect(page.getByText(`Shall I go on with ${word}?`)).toBeInViewport({ timeout: 30_000 });
  const answering = page.getByRole("group", { name: "What you answer" });
  await expect(answering).toContainText(`Question ${word}`);
  expect.soft(await smallTargets(page)).toEqual([]);
  const reply = unique("My answer");
  await sendText(page, reply);
  await answered(page, reply);
  await expect(answering).toHaveCount(0, { timeout: 30_000 });
  // it went in the one chat on PC, the chat that was asked in
  expect(await threadWith(request, reply)).toBe(asked.thread);

  // asked in an earlier chat: that chat opens to read, with Back and its title, and Back goes to the one chat
  const earlier = await earlierChat(request);
  const before = await control<{ id: string; thread: string }>(request, `/item?word=${randomBytes(6).toString("hex")}&thread=${earlier.id}`, "POST");
  expect(before.thread).toBe(earlier.id);
  await page.goto("about:blank");
  await page.goto(`/#/chat?item=${before.id}`);
  await expect(page.getByText("An earlier chat. Read only.", { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(topTitle(page)).toHaveText(earlier.title);
  expect(await leftOfTop(page)).toBe("Back");
  await expect(page.locator(".composer-editor")).toHaveCount(0);
  await expect(page.locator(".chat-group.user").filter({ hasText: earlier.title })).toHaveCount(1, { timeout: 30_000 });
  await backButton(page).tap();
  await expect(page).toHaveURL(/#\/chat$/);
  await expect(topTitle(page)).toHaveText(CHAT_TITLE);
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
});

test("the message box stays above the keyboard: when the visible part gets shorter (iOS) or the page does (Android)", async ({ page, request }) => {
  await openChat(page);
  const text = unique("Keyboard");
  await say(page, request, text);
  // iOS Safari: the keyboard covers the page, and only the visual viewport gets shorter (and may scroll). The browser's
  // own visualViewport, its height and top moved as the keyboard would, with the events it sends then.
  await page.evaluate(() => {
    const vv = window.visualViewport!;
    let height = vv.height;
    let top = 0;
    Object.defineProperty(vv, "height", { configurable: true, get: () => height });
    Object.defineProperty(vv, "offsetTop", { configurable: true, get: () => top });
    (window as unknown as { __keyboard(h: number, top?: number): void }).__keyboard = (h: number, t = 0) => {
      height = innerHeight - h;
      top = t;
      vv.dispatchEvent(new Event("resize"));
      vv.dispatchEvent(new Event("scroll"));
    };
  });
  const keyboard = (h: number, top = 0) => page.evaluate(([h, top]) => (window as unknown as { __keyboard(h: number, top: number): void }).__keyboard(h, top), [h, top]);
  const bottomOfBox = async () => { const b = await box(page.locator(".chat-composer")); return b.y + b.height; };

  await composer(page).tap();
  // 336px of keyboard (an iPhone's): the box ends above it, and the island's foot loses the home indicator's room
  await keyboard(336);
  await expect.poll(() => page.evaluate(() => document.documentElement.classList.contains("kb-open"))).toBe(true);
  // HT-149 (C2): writing in the box with the keyboard up, the Places bar hides and Send is ready
  await page.keyboard.insertText("Typing with the keyboard up");
  await expect(page.locator(".places")).toBeHidden();
  await expect(sendButton(page)).toHaveClass(/\bready\b/);
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--phone-h").trim())).toBe(`${812 - 336}px`);
  await expect.poll(bottomOfBox).toBeLessThanOrEqual(812 - 336);
  expect(await bottomOfBox()).toBeGreaterThan(812 - 336 - 20);
  await expect(composer(page)).toBeInViewport();
  // iOS scrolls the visible part down by 100: the frame follows
  await keyboard(336, 100);
  await expect.poll(async () => (await box(phone(page))).y).toBeCloseTo(100, 0);
  // the newest message stays in view
  await expect(page.locator(".chat-group.user").last()).toBeInViewport();
  // the keyboard goes down: the whole screen again, no kb-open; the box ends above the Places bar again (HT-146)
  await keyboard(0);
  await expect.poll(() => page.evaluate(() => document.documentElement.classList.contains("kb-open"))).toBe(false);
  await expect(page.locator(".places")).toBeVisible();
  const placesTop = (await box(page.locator(".places"))).y;
  await expect.poll(bottomOfBox).toBeLessThanOrEqual(placesTop + 0.5);
  expect(await bottomOfBox()).toBeGreaterThan(placesTop - 30);
  // the browser's own bars (under 120px) are not a keyboard
  await keyboard(80);
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--phone-h").trim())).toBe(`${812 - 80}px`);
  expect(await page.evaluate(() => document.documentElement.classList.contains("kb-open"))).toBe(false);
});

test("Android: when the keyboard makes the page itself shorter, the message box stays at its foot, above the keyboard", async ({ page, request }) => {
  await openChat(page);
  const text = unique("Android keyboard");
  await say(page, request, text);
  await composer(page).tap();
  await page.setViewportSize({ width: 375, height: 812 - 300 });
  await expect.poll(async () => { const b = await box(page.locator(".chat-composer")); return b.y + b.height; }).toBeLessThanOrEqual(512);
  await expect(composer(page)).toBeInViewport();
  await expect(sendButton(page).or(page.locator(".phone-composer-foot .btn").last())).toBeInViewport();
  await expect(page.locator(".chat-group.user").last()).toBeInViewport();
});

test("Take a photo and Add photos take images (the camera's input with capture), Add files any file; a photo reaches PC with the message, byte for byte", async ({ page, request }) => {
  await openChat(page);
  const first = unique("Before the photo");
  const id = await say(page, request, first);

  const camera = page.locator("input[data-pick=camera]");
  const photos = page.locator("input[data-pick=photos]");
  const files = page.locator("input[data-pick=files]");
  await expect(camera).toHaveAttribute("type", "file");
  await expect(camera).toHaveAttribute("accept", "image/*");
  await expect(camera).toHaveAttribute("capture", "environment");
  expect(await camera.evaluate((e: HTMLInputElement) => e.multiple)).toBe(false);
  await expect(photos).toHaveAttribute("accept", "image/*");
  expect(await photos.evaluate((e: HTMLInputElement) => e.multiple && !e.hasAttribute("capture"))).toBe(true);
  expect(await files.evaluate((e: HTMLInputElement) => e.multiple && !e.accept && !e.hasAttribute("capture"))).toBe(true);
  // HT-149: + opens a sheet with the three; each row opens its own input (a tap on Take a photo is a click on the camera's
  // input), and the sheet closes
  for (const [name, pick] of [["Take a photo", "camera"], ["Add photos", "photos"], ["Add files", "files"]] as const) {
    await page.locator(".phone-composer-foot").getByRole("button", { name: "Add photos or files", exact: true }).tap();
    const sheet = page.getByRole("dialog", { name: "Add to this message" });
    await expect(sheet).toBeVisible();
    const chooser = page.waitForEvent("filechooser");
    await sheet.getByRole("button", { name, exact: true }).tap();
    const c = await chooser;
    expect(await c.element().getAttribute("data-pick"), name).toBe(pick);
    expect(c.isMultiple(), name).toBe(pick !== "camera");
    await c.setFiles([]);
    await expect(sheet).toHaveCount(0);
  }

  // a photo from the camera and one from the library, and a text file
  const shot = photo(unique("camera marker"));
  const library = photo(unique("library marker"));
  const note = Buffer.from(unique("a note from the phone"));
  const names = { shot: `${unique("IMG").replace(" ", "_")}.png`, library: `${unique("library").replace(" ", "-")}.png`, note: `${unique("note").replace(" ", "-")}.txt` };
  const list = page.getByRole("list", { name: "Files to add" });
  await camera.setInputFiles({ name: names.shot, mimeType: "image/png", buffer: shot });
  await expect(list.getByText(names.shot)).toBeVisible({ timeout: 60_000 });
  await photos.setInputFiles({ name: names.library, mimeType: "image/png", buffer: library });
  await expect(list.getByText(names.library)).toBeVisible({ timeout: 60_000 });
  await files.setInputFiles({ name: names.note, mimeType: "text/plain", buffer: note });
  await expect(list.getByText(names.note)).toBeVisible({ timeout: 60_000 });

  const text = unique("Here are the photos");
  await sendText(page, text);
  await answered(page, text);
  const sent = page.locator(".chat-group.user").filter({ hasText: text }).getByRole("list", { name: "Files" });
  for (const n of Object.values(names)) await expect(sent.getByText(n)).toBeVisible();

  // PC has the three with the message, byte for byte, and the Chief's copies are the same
  await expect.poll(async () => (await pcThread(request, id))?.messages.find((m) => m.text === text)?.files.length ?? 0, { timeout: 30_000 }).toBe(3);
  const message = (await pcThread(request, id))!.messages.find((m) => m.text === text)!;
  for (const [n, b] of [[names.shot, shot], [names.library, library], [names.note, note]] as const) {
    expect(message.files.find((f) => f.name === n), n).toMatchObject({ bytes: b.length, sha256: sha(b), copyBytes: b.length, copySha256: sha(b) });
  }
  expect.soft(await smallTargets(page)).toEqual([]);
});

test("Approve and Discard on the Chief's waiting calls are full width, stacked, 44px, and PC acts on one tap; a held card's OK too", async ({ page, request }, info) => {
  test.setTimeout(120_000);
  await openChat(page);
  const hello = unique("Before Otus");
  const id = await say(page, request, hello);
  // HT-18: a tool from outside Hersir counts per answer, so each answer below that must wait uses one first (FAKE_OUTSIDE:
  // WebSearch), and the one chat carries no mark into the tests after this one

  // 1. memory_append after web search in the same answer waits: Approve and Discard full width, stacked
  const fact = unique("Approved from the phone");
  await sendText(page, `FAKE_OUTSIDE FAKE_REMEMBER ${fact}`);
  const waiting = page.locator("section.pending-actions");
  await expect(waiting).toBeVisible({ timeout: 30_000 });
  await expect(waiting.getByText("Waiting for your OK", { exact: true })).toBeVisible();
  const approve = waiting.getByRole("button", { name: "Approve", exact: true });
  const discard = waiting.getByRole("button", { name: "Discard", exact: true });
  await expect(approve).toBeVisible();
  await expect(discard).toBeVisible();
  const card = await box(waiting.locator(".pa-card").first());
  const a = await box(approve);
  const d = await box(discard);
  for (const [name, b] of [["Approve", a], ["Discard", d]] as const) {
    expect(b.height, `${name} is 44 high`).toBeGreaterThanOrEqual(TOUCH);
    expect(b.x, `${name} starts at the box's left`).toBeCloseTo(card.x, 0);
    expect(b.width, `${name} is as wide as the box`).toBeCloseTo(card.width, 0);
  }
  expect(d.y, "Discard under Approve").toBeGreaterThanOrEqual(a.y + a.height);
  expect.soft(await smallTargets(page)).toEqual([]);
  await page.screenshot({ path: info.outputPath("p10-waiting-dark.png") });
  await setTheme(page, "light");
  expect.soft(await smallTargets(page)).toEqual([]);
  await page.screenshot({ path: info.outputPath("p10-waiting-light.png") });
  await setTheme(page, "dark");

  const kept = await control<Kept[]>(request, `/pending?thread=${id}`);
  const call = kept.find((k) => k.tool === "memory_append" && String(k.args.text ?? "").includes(fact));
  expect(call, JSON.stringify(kept)).toBeTruthy();
  expect(call!.status).toBe("pending");
  await approve.tap();
  await expect.poll(async () => (await control<Kept[]>(request, `/pending?thread=${id}`)).find((k) => k.id === call!.id)?.status, { timeout: 30_000 }).toBe("approved");
  await expect(waiting.getByRole("button", { name: "Approve", exact: true })).toHaveCount(0, { timeout: 30_000 });

  // 2. another answer, after web search again: Discard runs nothing
  const nope = unique("Discarded from the phone");
  await sendText(page, `FAKE_OUTSIDE FAKE_REMEMBER ${nope}`);
  await expect.poll(async () => (await control<Kept[]>(request, `/pending?thread=${id}`)).find((k) => String(k.args.text ?? "").includes(nope))?.status,
    { timeout: 30_000 }).toBe("pending");
  const second = (await control<Kept[]>(request, `/pending?thread=${id}`)).find((k) => String(k.args.text ?? "").includes(nope));
  await expect(page.locator("section.pending-actions").getByRole("button", { name: "Discard", exact: true })).toBeVisible({ timeout: 30_000 });
  await page.locator("section.pending-actions").getByRole("button", { name: "Discard", exact: true }).tap();
  await expect.poll(async () => (await control<Kept[]>(request, `/pending?thread=${id}`)).find((k) => k.id === second!.id)?.status, { timeout: 30_000 }).toBe("discarded");

  // 3. a card the Coordinator made after the Chief handed this on, the same answer having used web search first, is held:
  // its OK, full width, takes the hold off on PC (in To do, an Auto column: in Backlog no agent would start it, so it
  // isn't held; GA-101). The mark travels with the hand, so the Coordinator's create_task is held too
  const title = unique("Held phone card");
  await composer(page).tap();
  await page.keyboard.insertText(`create task ${title} in KADE`);
  await page.keyboard.press("Enter");
  await page.keyboard.insertText("FAKE_COLUMN To do");
  await page.keyboard.press("Enter");
  await page.keyboard.insertText("FAKE_OUTSIDE");
  await sendButton(page).tap();
  // HT-10: the one chat may hold cards of the tests before this one too: this test's card, by its title
  const held = page.getByRole("group", { name: /^KADE-\d+ waits on hold$/ }).filter({ hasText: title });
  await expect(held).toBeVisible({ timeout: 30_000 });
  const identifier = (await held.getAttribute("aria-label"))!.split(" ")[0];
  const onPc = await control<{ title: string; hold: string | null; holdKind: string | null }>(request, `/task?id=${identifier}`);
  expect(onPc.title).toBe(title);
  expect(onPc.hold, "held on PC").toBeTruthy();
  const ok = held.getByRole("button", { name: "OK", exact: true });
  const okBox = await box(ok);
  const heldBox = await box(held);
  expect(okBox.height).toBeGreaterThanOrEqual(TOUCH);
  expect(okBox.width, "OK is as wide as its box").toBeCloseTo(heldBox.width, 0);
  expect(okBox.x).toBeCloseTo(heldBox.x, 0);
  expect.soft(await smallTargets(page)).toEqual([]);
  await ok.tap();
  await expect.poll(async () => (await control<{ hold: string | null }>(request, `/task?id=${identifier}`)).hold ?? null, { timeout: 30_000 }).toBeNull();
});

test("a card link in a chat says Open this on a computer., with Back to the chat", async ({ page }) => {
  await openChat(page);
  const title = unique("Phone card");
  const first = `create task ${title} in KADE`;
  await sendText(page, first);
  // HT-149: on the phone the answer's steps fold into one line: the card made is in it, and opens with it
  const steps = page.locator(".chat-group.agent .steps-line").filter({ hasText: title });
  await expect(steps).toBeVisible({ timeout: 30_000 });
  await steps.tap();
  await expect(steps).toHaveAttribute("aria-expanded", "true");
  const link = page.locator(".chat-group.agent").getByRole("link", { name: new RegExp(`^KADE-\\d+ ${title}$`) });
  await expect(link).toBeVisible({ timeout: 30_000 });
  expect((await box(link)).height).toBeGreaterThanOrEqual(TOUCH);
  const identifier = (await link.textContent())!.trim().split(" ")[0];
  await link.tap();
  await expect(page.getByText(ON_A_COMPUTER, { exact: true })).toBeVisible();
  await expect(page.getByText(`${identifier} opens in Hersir on PC.`, { exact: true })).toBeVisible();
  await expect(page.locator(".composer-editor")).toHaveCount(0);
  await expect(page.locator(".phone-top").getByRole("button", { name: "Back", exact: true })).toBeVisible();
  expect.soft(await smallTargets(page)).toEqual([]);
  await page.getByRole("link", { name: "Back to the chat" }).tap();
  await expect(page).toHaveURL(/#\/chat$/);
  await expect(page.getByText(ON_A_COMPUTER)).toHaveCount(0);

  // any other place too, with This
  await page.goto("/#/projects");
  await expect(page.getByText(ON_A_COMPUTER, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText("This opens in Hersir on PC.", { exact: true })).toBeVisible();
  // HT-146: the board is a place of the Places bar, its placeholder until card 9 says the board opens on PC
  await page.goto("/#/board");
  await expect(page.getByText(ON_A_COMPUTER, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText("The board opens in Hersir on PC.", { exact: true })).toBeVisible();
});

// GA-397 (merged with this): a phone without network showed S8 (No connection) instead of main's sentence with Try again.
// HT-150 (C6): once the phone kept the chat, the chat stays instead, under the band, in the phone's top bar and island; S8
// shows only where nothing is kept (e2e/web/hosts-phone.spec.ts). A computer that is off: its offline page (P12) there.
test("no network keeps the chat under the band (C6, HT-150) in the phone's top bar and island; back online the band goes by itself", async ({ page, context, request }) => {
  await openChat(page);
  const text = unique("Before offline");
  await say(page, request, text);
  // the phone loses its connection
  await context.setOffline(true);
  const band = page.locator(".phone-island > .chat-band");
  await expect(band).toHaveText("No connection. What is here stays, and a new message waits on this phone.", { timeout: 60_000 });
  // inside the phone's frame: its top bar says PC (HT-146), the chat under the band in the one island; no desktop topbar
  await expect(phone(page)).toBeVisible();
  await expect(topTitle(page)).toHaveText(CHAT_TITLE);
  await expect(page.locator(".topbar")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "No connection" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Try again", exact: true })).toHaveCount(0);
  await expect(page.locator(".chat-group.user").filter({ hasText: text })).toBeVisible();
  await expect(page.locator(".composer-editor")).toBeVisible();
  expect.soft(await smallTargets(page)).toEqual([]);
  // back online: the phone tries again by itself, and the band goes; the chat is where it was
  await context.setOffline(false);
  await expect(band).toHaveCount(0, { timeout: 30_000 });
  await expect(page.locator(".chat-group.user").filter({ hasText: text })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 60_000 });
});
  await expect(again).toBeVisible({ timeout: 60_000 });
  // inside the phone's frame: its top bar says PC (HT-146), S8 and Try again in the one island; no desktop topbar
  await expect(phone(page)).toBeVisible();
  await expect(topTitle(page)).toHaveText(CHAT_TITLE);
  await expect(page.locator(".topbar")).toHaveCount(0);
  const status = page.locator(".phone-island").getByRole("status");
  await expect(status).toBeVisible();
  await expect(status.getByRole("heading", { name: "No connection" })).toBeVisible();
  await expect(status).toContainText("This phone is offline, so Hersir can't reach PC. It tries again as soon as the phone is back online.");
  await expect(page.locator(".composer-editor")).toHaveCount(0);
  expect((await box(again)).height).toBeGreaterThanOrEqual(TOUCH);
  expect.soft(await smallTargets(page)).toEqual([]);
  // Try again while still offline: S8 stays
  await again.tap();
  await expect(status.getByRole("heading", { name: "No connection" })).toBeVisible();
  // back online: the phone tries again by itself, and the chat comes back where it was
  await context.setOffline(false);
  await expect(again).toHaveCount(0, { timeout: 30_000 });
  await expect(page.locator(".chat-group.user").filter({ hasText: text })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 60_000 });
});

test("at 600px and wider the web app has the desktop's chat, and turning the phone switches between them", async ({ page }) => {
  await page.setViewportSize({ width: 600, height: 812 });
  await page.goto("/");
  await expect(page.getByText("Ask the Chief on PC. @ names a project")).toBeVisible({ timeout: 30_000 });
  await expect(phone(page)).toHaveCount(0);
  await expect(page.locator(".app.web-app .page-island")).toBeVisible();
  await expect(page.locator(".phone-top, .phone-composer-foot")).toHaveCount(0);
  // the desktop's composer: Enter sends, + adds
  await expect(page.locator(".composer-foot")).toBeVisible();

  await page.setViewportSize({ width: 599, height: 812 });
  await expect(phone(page)).toBeVisible();
  await expect(page.locator(".phone-top")).toBeVisible();
  await page.setViewportSize({ width: 812, height: 375 });
  await expect(phone(page)).toHaveCount(0);
  await expect(page.locator(".page-island")).toBeVisible();
});
