// The PWA on a phone (GA-398 QA; design/hersir-phone.md, GA-321's P9, P10 and P14), in Chromium and WebKit with
// Playwright's mobile emulation (a touch screen, isMobile, 375 × 812 and 430 × 932), against PC through the fake Hersir
// Cloud as chat.spec.ts (playwright.config.ts starts both). Under 600px the web app shows the chats' list, then one chat
// full screen with Back; its message box stays above the keyboard; Take a photo, Add photos and Add files send what is
// picked up to PC with the message; the Chief's waiting calls have Approve and Discard full width, a held card's OK too,
// and PC acts on each tap; a card link says Open this on a computer.; every touch target is at least 44px.
//
// A call that waits for your OK and a held card need a chat that used a tool from outside Hersir (GA-261): web_host's
// `POST /mark?thread=<id>` marks one, `GET /pending?thread=<id>` gives its kept calls and `GET /task?id=<KEY-n>` a card's
// hold. The fake Claude Code's FAKE_REMEMBER calls memory_append (kept there for your OK), and "create task <title> in
// KADE" creates a card (held there).
import { createHash, randomBytes } from "node:crypto";
import { crc32, deflateSync } from "node:zlib";
import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";
import { CONTROL } from "../../playwright.config";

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

/** Opens the web app on the phone: the chats' list, once PC's Chief is there. */
async function openList(page: Page, theme: "dark" | "light" = "dark") {
  await page.goto("/");
  await expect(page).toHaveURL(/#\/chat$/);
  await expect(phone(page)).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".phone-top").getByRole("link", { name: "New chat", exact: true })).toBeVisible({ timeout: 30_000 });
  await setTheme(page, theme);
}

async function setTheme(page: Page, theme: "dark" | "light") {
  await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
}

/** New chat from the list's top bar, then the first message with Send: the chat's id. */
async function newChat(page: Page, text: string): Promise<string> {
  await page.locator(".phone-top").getByRole("link", { name: "New chat", exact: true }).tap();
  await expect(page).toHaveURL(/#\/chat\/new$/);
  await expect(topTitle(page)).toHaveText("New chat");
  await sendText(page, text);
  await expect(page).toHaveURL(/#\/chat\/(?!new$)[^/]+$/, { timeout: 30_000 });
  return new URL(page.url()).hash.split("/").at(-1)!;
}

/** Types `text` in the message box and taps Send (Enter is a new line on a phone). */
async function sendText(page: Page, text: string) {
  await composer(page).tap();
  await page.keyboard.insertText(text);
  await expect(sendButton(page)).toBeEnabled();
  await sendButton(page).tap();
}

/** The Chief's answer to `text` is done in the page: its "Here is the overview." or "Done: …", and no Stop. */
async function answered(page: Page, text: string, answer: string | RegExp = "Here is the overview.") {
  const mine = page.locator(".chat-group.user").filter({ hasText: text.slice(0, 60) });
  await expect(mine).toHaveCount(1, { timeout: 30_000 });
  await expect(page.locator(".chat-group.agent").filter({ hasText: answer }).last()).toBeVisible({ timeout: 30_000 });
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

    test("the chats' list (P9) in dark and light: Chat, New chat, PINNED and RECENT rows with their time, and Archive at the foot", async ({ page }, info) => {
      await openList(page);
      // a chat to list: New chat, a message, Back
      const text = unique("A chat for the list");
      await newChat(page, text);
      await answered(page, text);
      await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
      await expect(page).toHaveURL(/#\/chat$/);

      // only the phone's layout: no sidebar, no desktop topbar, no chat list island or side island
      await expect(page.locator("#sidebar, .topbar, .chat-threads, .chat-side-in")).toHaveCount(0);
      await expect(topTitle(page)).toHaveText("Chat");
      const list = page.getByRole("navigation", { name: "Chats" });
      await expect(list.locator(".nav-label").filter({ hasText: /^Recent$/i })).toBeVisible();
      const row = list.locator("a.phone-th").filter({ hasText: text });
      await expect(row).toHaveCount(1);
      await expect(row).toBeVisible();
      await expect(row.locator(".phone-th-when")).not.toBeEmpty();
      await expect(list.getByRole("link", { name: "Archive", exact: true })).toBeVisible();
      // RECENT shows in capitals as drawn (t-nav-label)
      expect(await list.locator(".nav-label").first().evaluate((e) => getComputedStyle(e).textTransform)).toBe("uppercase");

      // the frame: the top bar 44 high on the background, the island 6px from the sides, the rows across the island
      const top = await box(page.locator(".phone-top"));
      expect(top.height).toBe(TOUCH);
      const island = await box(page.locator(".phone-island"));
      expect(island.x).toBeCloseTo(6, 0);
      expect(island.x + island.width).toBeCloseTo(size.width - 6, 0);
      expect(island.y).toBeCloseTo(top.y + top.height, 0);
      expect(island.y + island.height).toBeLessThanOrEqual(size.height);
      expect((await box(row)).height).toBeGreaterThanOrEqual(TOUCH);

      // pinned: More → Pin to the top in the chat puts it under PINNED
      await row.tap();
      await expect(page).toHaveURL(/#\/chat\/[^/]+$/);
      await page.locator(".phone-top").getByRole("button", { name: "More", exact: true }).tap();
      await page.getByRole("menuitem", { name: "Pin to the top" }).tap();
      await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
      await expect(list.locator(".nav-label").first()).toHaveText(/^Pinned$/i);
      await expect(list.locator("a.phone-th").first()).toContainText(text);

      for (const theme of ["dark", "light"] as const) {
        await setTheme(page, theme);
        // the island is the theme's island, the background its canvas: they differ, and light is light
        const [islandBg, bodyText] = await page.evaluate(() => [getComputedStyle(document.querySelector(".phone-island")!).backgroundColor,
          getComputedStyle(document.querySelector(".phone-th-title")!).color]);
        const lum = (c: string) => { const [r, g, b] = c.match(/[\d.]+/g)!.map(Number); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
        if (theme === "light") expect(lum(islandBg)).toBeGreaterThan(lum(bodyText));
        else expect(lum(islandBg)).toBeLessThan(lum(bodyText));
        expect.soft(await smallTargets(page), `${theme}: every touch target at least 44px`).toEqual([]);
        await page.screenshot({ path: info.outputPath(`p9-${size.width}-${theme}.png`) });
      }

      // unpin again, so the other tests' lists start as they were
      await row.tap();
      await expect(topTitle(page)).toHaveText(text);
      await page.locator(".phone-top").getByRole("button", { name: "More", exact: true }).tap();
      await page.getByRole("menuitem", { name: "Unpin" }).tap();
    });

    test("each row's last line (P9): The Chief: <answer>, then You: <text> while it isn't answered, one line in t-small text-2, the row 62 high", async ({ page }) => {
      await openList(page);
      const text = unique("Last line");
      await newChat(page, text);
      await answered(page, text);
      await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
      await expect(page).toHaveURL(/#\/chat$/);
      const row = page.getByRole("navigation", { name: "Chats" }).locator("a.phone-th").filter({ hasText: text });
      await expect(row).toHaveCount(1);
      const last = row.locator(".phone-th-last");
      await expect(last).toHaveText("The Chief: Here is the overview.", { timeout: 30_000 });
      // under the title, a row without a badge 62 high as drawn
      await expect(row.locator(".phone-th-badge")).toHaveCount(0);
      expect((await box(last)).y).toBeGreaterThanOrEqual((await box(row.locator(".phone-th-title"))).y + 18);
      expect(Math.round((await box(row)).height)).toBe(62);
      // RECENT and the Archive row at the list's foot, as tall as in a list that fits
      const list = page.getByRole("navigation", { name: "Chats" });
      const recent = list.locator(".nav-label").filter({ hasText: /^Recent$/i });
      const archive = list.getByRole("link", { name: "Archive", exact: true });
      const recentHeight = Math.round((await box(recent)).height);
      const archiveHeight = Math.round((await box(archive)).height);
      expect(recentHeight).toBeGreaterThan(0);
      expect(archiveHeight).toBeGreaterThanOrEqual(TOUCH);
      // more chats than fit (a shorter screen, so it doesn't hang on how many chats the run made): the list scrolls, and
      // each row keeps its 62 and its last line, not squeezed to 44
      await page.setViewportSize({ width: size.width, height: 160 });
      await expect.poll(() => page.locator(".phone-threads").evaluate((el) => el.scrollHeight > el.clientHeight + 1)).toBe(true);
      await row.scrollIntoViewIfNeeded();
      expect(Math.round((await box(row)).height), "a row in a list that scrolls").toBe(62);
      expect(Math.round((await box(last)).height), "its last line").toBe(18);
      await recent.scrollIntoViewIfNeeded();
      expect(Math.round((await box(recent)).height), "RECENT in a list that scrolls").toBe(recentHeight);
      await archive.scrollIntoViewIfNeeded();
      expect(Math.round((await box(archive)).height), "the Archive row in a list that scrolls").toBe(archiveHeight);
      await page.setViewportSize(size);
      for (const theme of ["dark", "light"] as const) {
        await setTheme(page, theme);
        // t-small (12.5 / 18) in text-2, on one line
        const look = await last.evaluate((el) => {
          const probe = document.createElement("span");
          probe.style.color = "var(--text-2)";
          el.parentElement!.appendChild(probe);
          const text2 = getComputedStyle(probe).color;
          probe.remove();
          const s = getComputedStyle(el);
          return { color: s.color, text2, size: s.fontSize, line: s.lineHeight, wrap: s.whiteSpace, overflow: s.textOverflow, height: el.getBoundingClientRect().height };
        });
        expect(look, theme).toMatchObject({ color: look.text2, size: "12.5px", line: "18px", wrap: "nowrap", overflow: "ellipsis", height: 18 });
      }
      await setTheme(page, "dark");

      // your next message, not answered yet (the fake Claude Code waits 30 s): You: and your text
      await row.tap();
      await expect(topTitle(page)).toHaveText(text);
      const waiting = unique("FAKE_CHAT_WAIT Still to answer");
      await sendText(page, waiting);
      await expect(page.locator(".chat-group.user").filter({ hasText: waiting })).toHaveCount(1, { timeout: 30_000 });
      await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(last).toHaveText(`You: ${waiting}`, { timeout: 20_000 });
    });

    test("a chat full screen (P10): Back, its title and More; Enter makes a new line; Send; Back and the browser's back go to the list, not to an empty new chat", async ({ page, request }) => {
      await openList(page);
      await page.locator(".phone-top").getByRole("link", { name: "New chat", exact: true }).tap();
      await expect(page).toHaveURL(/#\/chat\/new$/);
      await expect(topTitle(page)).toHaveText("New chat");
      // the keyboard doesn't come up by itself
      expect(await page.evaluate(() => !!document.activeElement?.closest(".cm-editor"))).toBe(false);
      // the message box: Take a photo, Add photos, Add files and a round Send, off while the box is empty
      const foot = page.locator(".phone-composer-foot");
      for (const name of ["Take a photo", "Add photos", "Add files"]) await expect(foot.getByRole("button", { name, exact: true })).toBeVisible();
      await expect(sendButton(page)).toBeDisabled();
      await expect(page.getByText("Message the Chief on PC…")).toBeVisible();

      // Enter makes a new line: nothing goes
      const first = unique("First line");
      const second = unique("Second line");
      await composer(page).tap();
      await page.keyboard.insertText(first);
      await page.keyboard.press("Enter");
      await page.keyboard.insertText(second);
      await expect(page).toHaveURL(/#\/chat\/new$/);
      await expect(page.locator(".chat-group.user")).toHaveCount(0);
      await expect(composer(page)).toContainText(first);
      await expect(composer(page)).toContainText(second);
      const steps = await page.evaluate(() => history.length);

      // Send: the chat's address in the same step
      await sendButton(page).tap();
      await expect(page).toHaveURL(/#\/chat\/(?!new$)[^/]+$/, { timeout: 30_000 });
      await answered(page, second);
      const id = new URL(page.url()).hash.split("/").at(-1)!;
      expect(await page.evaluate(() => history.length)).toBe(steps);
      // PC has both lines in one message
      await expect.poll(async () => (await pcThread(request, id))?.messages.find((m) => m.role === "user")?.text ?? "", { timeout: 30_000 })
        .toMatch(new RegExp(`${first}\\s*\\n+\\s*${second}`));
      // the title is the chat's
      await expect(topTitle(page)).not.toHaveText("New chat");
      await expect(topTitle(page)).not.toBeEmpty();

      // the chat is full screen: the conversation and the message box fill the island; the box is at its foot
      const island = await box(page.locator(".phone-island"));
      const box2 = await box(page.locator(".chat-composer"));
      expect(box2.y + box2.height).toBeCloseTo(island.y + island.height, 0);
      expect(box2.width).toBeCloseTo(island.width, 0);
      // your message on the right
      const bubble = await box(page.locator(".chat-msg.user .bubble").first());
      expect(bubble.x + bubble.width).toBeGreaterThan(island.x + island.width - 30);

      // the browser's back: the list (not #/chat/new)
      await page.goBack();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(topTitle(page)).toHaveText("Chat");
      await page.goForward();
      await expect(page).toHaveURL(new RegExp(`#/chat/${id}$`));
      // the top bar's Back: the list too
      await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(topTitle(page)).toHaveText("Chat");

      // a chat opened from a link (nothing of the web app behind it): Back still goes to the list, in its place
      await page.goto(`/#/chat/${id}`);
      await expect(page.locator(".chat-group.user")).toHaveCount(1, { timeout: 30_000 });
      await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
      await expect(page).toHaveURL(/#\/chat$/);
      await expect(topTitle(page)).toHaveText("Chat");

      expect.soft(await smallTargets(page)).toEqual([]);
    });
  });
}

test("a row's last line is the Chief's Markdown as plain text, cut with an ellipsis on one line", async ({ page }) => {
  test.setTimeout(120_000);
  await openList(page);
  // FAKE_CHAT_STREAM: a long Markdown answer that starts "# Where KADE stands\n\nI went through the board, …"
  const text = unique("FAKE_CHAT_STREAM Long answer");
  await newChat(page, text);
  await answered(page, text, "Where KADE stands");
  await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
  const last = page.getByRole("navigation", { name: "Chats" }).locator("a.phone-th").filter({ hasText: text }).locator(".phone-th-last");
  await expect(last).toHaveText(/^The Chief: Where KADE stands I went through the board, this week's runs and the notes\. /, { timeout: 30_000 });
  const shown = (await last.textContent())!;
  expect(shown).not.toMatch(/[#*`\n]/);
  expect(shown).not.toContain("](");
  // its first 300 characters from PC, cut to the row: one line with an ellipsis
  expect(shown.length).toBeLessThanOrEqual("The Chief: ".length + 300);
  // (its height in a list longer than the screen: the 62-high row test above)
  const fit = await last.evaluate((el) => ({ wrap: getComputedStyle(el).whiteSpace, cut: el.scrollWidth > el.clientWidth }));
  expect(fit).toEqual({ wrap: "nowrap", cut: true });
});

test("the message box stays above the keyboard: when the visible part gets shorter (iOS) or the page does (Android)", async ({ page }) => {
  await openList(page);
  const text = unique("Keyboard");
  await newChat(page, text);
  await answered(page, text);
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
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--phone-h").trim())).toBe(`${812 - 336}px`);
  await expect.poll(bottomOfBox).toBeLessThanOrEqual(812 - 336);
  expect(await bottomOfBox()).toBeGreaterThan(812 - 336 - 20);
  await expect(composer(page)).toBeInViewport();
  // iOS scrolls the visible part down by 100: the frame follows
  await keyboard(336, 100);
  await expect.poll(async () => (await box(phone(page))).y).toBeCloseTo(100, 0);
  // the newest message stays in view
  await expect(page.locator(".chat-group.user").last()).toBeInViewport();
  // the keyboard goes down: the whole screen again, no kb-open
  await keyboard(0);
  await expect.poll(() => page.evaluate(() => document.documentElement.classList.contains("kb-open"))).toBe(false);
  await expect.poll(bottomOfBox).toBeGreaterThan(812 - 30);
  // the browser's own bars (under 120px) are not a keyboard
  await keyboard(80);
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--phone-h").trim())).toBe(`${812 - 80}px`);
  expect(await page.evaluate(() => document.documentElement.classList.contains("kb-open"))).toBe(false);
});

test("Android: when the keyboard makes the page itself shorter, the message box stays at its foot, above the keyboard", async ({ page }) => {
  await openList(page);
  const text = unique("Android keyboard");
  await newChat(page, text);
  await answered(page, text);
  await composer(page).tap();
  await page.setViewportSize({ width: 375, height: 812 - 300 });
  await expect.poll(async () => { const b = await box(page.locator(".chat-composer")); return b.y + b.height; }).toBeLessThanOrEqual(512);
  await expect(composer(page)).toBeInViewport();
  await expect(sendButton(page).or(page.locator(".phone-composer-foot .btn").last())).toBeInViewport();
  await expect(page.locator(".chat-group.user").last()).toBeInViewport();
});

test("Take a photo and Add photos take images (the camera's input with capture), Add files any file; a photo reaches PC with the message, byte for byte", async ({ page, request }) => {
  await openList(page);
  const first = unique("Before the photo");
  const id = await newChat(page, first);
  await answered(page, first);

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
  // each button opens its own input (a tap on Take a photo is a click on the camera's input)
  for (const [name, pick] of [["Take a photo", "camera"], ["Add photos", "photos"], ["Add files", "files"]] as const) {
    const chooser = page.waitForEvent("filechooser");
    await page.locator(".phone-composer-foot").getByRole("button", { name, exact: true }).tap();
    const c = await chooser;
    expect(await c.element().getAttribute("data-pick"), name).toBe(pick);
    expect(c.isMultiple(), name).toBe(pick !== "camera");
    await c.setFiles([]);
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
  await openList(page);
  const hello = unique("Before Otus");
  const id = await newChat(page, hello);
  await answered(page, hello);
  // the chat used a tool from outside Hersir: what the Chief does here now waits for your OK
  expect((await control<{ outsideTool: string | null }>(request, `/mark?thread=${id}`, "POST")).outsideTool).toBe("mcp__otus__search");

  // 1. memory_append waits: Approve and Discard full width, stacked
  const fact = unique("Approved from the phone");
  await sendText(page, `FAKE_REMEMBER ${fact}`);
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

  // 2. another: Discard runs nothing
  const nope = unique("Discarded from the phone");
  await sendText(page, `FAKE_REMEMBER ${nope}`);
  await expect.poll(async () => (await control<Kept[]>(request, `/pending?thread=${id}`)).find((k) => String(k.args.text ?? "").includes(nope))?.status,
    { timeout: 30_000 }).toBe("pending");
  const second = (await control<Kept[]>(request, `/pending?thread=${id}`)).find((k) => String(k.args.text ?? "").includes(nope));
  await expect(page.locator("section.pending-actions").getByRole("button", { name: "Discard", exact: true })).toBeVisible({ timeout: 30_000 });
  await page.locator("section.pending-actions").getByRole("button", { name: "Discard", exact: true }).tap();
  await expect.poll(async () => (await control<Kept[]>(request, `/pending?thread=${id}`)).find((k) => k.id === second!.id)?.status, { timeout: 30_000 }).toBe("discarded");

  // 3. a card the Chief made here is held: its OK, full width, takes the hold off on PC
  // (in To do, an Auto column: in Backlog no agent would start it, so it isn't held; GA-101)
  const title = unique("Held phone card");
  await composer(page).tap();
  await page.keyboard.insertText(`create task ${title} in KADE`);
  await page.keyboard.press("Enter");
  await page.keyboard.insertText("FAKE_COLUMN To do");
  await sendButton(page).tap();
  const held = page.getByRole("group", { name: /^KADE-\d+ waits on hold$/ });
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
  await openList(page);
  const title = unique("Phone card");
  const first = `create task ${title} in KADE`;
  const id = await newChat(page, first);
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
  await expect(page).toHaveURL(new RegExp(`#/chat/${id}$`));
  await expect(page.getByText(ON_A_COMPUTER)).toHaveCount(0);

  // any other place too, with This
  await page.goto("/#/board");
  await expect(page.getByText(ON_A_COMPUTER, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText("This opens in Hersir on PC.", { exact: true })).toBeVisible();
});

test("the Archive on the phone: Back, and each chat a 44px row", async ({ page }) => {
  await openList(page);
  const text = unique("For the Archive");
  await newChat(page, text);
  await answered(page, text);
  await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
  await page.getByRole("navigation", { name: "Chats" }).getByRole("link", { name: "Archive", exact: true }).tap();
  await expect(page).toHaveURL(/#\/chats$/);
  await expect(topTitle(page)).toHaveText("Archive");
  await expect(page.getByText(text).first()).toBeVisible({ timeout: 30_000 });
  expect.soft(await smallTargets(page)).toEqual([]);
  await page.locator(".phone-top").getByRole("button", { name: "Back", exact: true }).tap();
  await expect(page).toHaveURL(/#\/chat$/);
});

// GA-397 (merged with this): a phone without network shows S8 (No connection) instead of main's sentence with Try again,
// in the phone's top bar and island; a computer that is off shows its offline page (P12), e2e/web/hosts-phone.spec.ts.
test("no network shows S8 in the phone's top bar and island, with Try again; back online the chat comes back by itself", async ({ page, context }) => {
  await openList(page);
  const text = unique("Before offline");
  await newChat(page, text);
  await answered(page, text);
  // the phone loses its connection
  await context.setOffline(true);
  const again = page.getByRole("button", { name: "Try again", exact: true });
  await expect(again).toBeVisible({ timeout: 60_000 });
  // inside the phone's frame: its top bar says Chat, S8 and Try again in the one island; no desktop topbar
  await expect(phone(page)).toBeVisible();
  await expect(topTitle(page)).toHaveText("Chat");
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
  await expect(page.getByText("Message the Chief on PC…")).toBeVisible({ timeout: 60_000 });
});

test("at 600px and wider the web app has the desktop's chat, and turning the phone switches between them", async ({ page }) => {
  await page.setViewportSize({ width: 600, height: 812 });
  await page.goto("/");
  await expect(page.getByText("Message the Chief on PC…")).toBeVisible({ timeout: 30_000 });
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
