// HT-153 QA (design/pwa-2/README.md, *The desktop app on the web*, step 1, and *The screens* → "The board is read-only
// first"; Figma Giz-AI B1 and B2): the board on a phone, read-only, in Chromium and WebKit with Playwright's mobile
// emulation at 375 × 812 and 430 × 932, against PC through the fake Hersir Cloud (as waiting-phone.spec.ts).
// - B1: Board in the Places bar opens the board: the project's name with ⌄ in the top bar (Kade portal, web_host's), which
//   opens the project picker (Projects, each with its open cards, the current one ticked; Escape closes it); the columns
//   as tabs with their counts (arrow keys move between them); the cards as rows, the id in mono and the title; the line
//   "Read-only on the phone. Ask the Chief to move or change a card." over the Places bar.
// - B2: a row opens the card's page (#/task/<id>): Back and the card's id, no Places bar; its title, Column, Agent and
//   Priority, Description, Runs and Comments; nothing that writes. Back: the board again, at the same tab.
// - The page's text box says "Ask the Chief about KADE-n"; what is typed goes to the one chat as "About KADE-n: …" and the
//   chat opens.
// Its name sorts it after chat-offline.spec.ts and chat.spec.ts: the cards it makes lengthen the one chat, and
// chat-offline's reconnect test finds its first message only in a short chat (the chat draws the messages near the view).
// The card is made by the fake Claude Code in the one chat ("create task … in KADE", as phone.spec.ts). An agent at work on
// a card, its runs and its comments aren't made by web_host: components/phone/PhoneBoard.test.tsx has them.
import { randomBytes } from "node:crypto";
import { expect, test, type Locator, type Page } from "@playwright/test";

const HINT = "Message the Chief";
const READ_ONLY = "Read-only on the phone. Ask the Chief to move or change a card.";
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

const unique = (what: string) => `${what} ${randomBytes(6).toString("hex")}`;
const top = (page: Page) => page.locator(".web-app.phone .phone-top");
const title = (page: Page) => top(page).locator(".phone-title");
const places = (page: Page) => page.locator(".web-app.phone nav.places");
const boardPlace = (page: Page) => places(page).getByRole("link", { name: "Board", exact: true });
const tabs = (page: Page) => page.locator(".phone-board").getByRole("tab");
const tab = (page: Page, name: string) => tabs(page).filter({ has: page.locator(".pbd-name", { hasText: new RegExp(`^${name}$`) }) });
const composer = (page: Page) => page.locator(".composer-editor .cm-content");
const sendButton = (page: Page) => page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true });

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b, "drawn").not.toBeNull();
  return b!;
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

/** Every touch target of the board or card page under 44px high (or wide, for one with no text), as "what: w × h". */
async function smallTargets(page: Page): Promise<string[]> {
  return page.evaluate((min) => {
    const out: string[] = [];
    // the text box's field sits in its box, which is what a tap hits (as the chat's): the box is checked on its own
    const seen = document.querySelectorAll<HTMLElement>("button, a[href], [role=button], [role=tab], input:not([type=hidden]), .pcp-box");
    for (const el of Array.from(seen)) {
      if (el.closest(".prose, .cm-content, .bubble, .pcp-text")) continue;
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

async function openChat(page: Page) {
  await page.goto("/");
  await expect(page.locator(".app.web-app.phone")).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(HINT, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(title(page)).toHaveText("PC");
}

/** A new card in KADE's Backlog, made by the Chief in the one chat; its identifier. */
async function newCard(page: Page, cardTitle: string): Promise<string> {
  await composer(page).tap();
  await page.keyboard.insertText(`create task ${cardTitle} in KADE`);
  await expect(sendButton(page)).toBeEnabled();
  await sendButton(page).tap();
  const steps = page.locator(".chat-group.agent .steps-line").filter({ hasText: cardTitle });
  await expect(steps).toBeVisible({ timeout: 30_000 });
  await steps.tap();
  const link = page.locator(".chat-group.agent").getByRole("link", { name: new RegExp(`^KADE-\\d+ ${cardTitle}$`) });
  await expect(link).toBeVisible({ timeout: 30_000 });
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0, { timeout: 30_000 });
  return (await link.textContent())!.trim().split(" ")[0]!;
}

for (const size of SIZES) {
  test.describe(`${size.width} × ${size.height}`, () => {
    test.use({ viewport: size });

    test("B1: Board opens from the Places bar with the project's name, the columns as tabs with their counts, cards as rows and the read-only line; the project picker", async ({ page }, info) => {
      await openChat(page);
      const cardTitle = unique("Board card");
      const identifier = await newCard(page, cardTitle);

      await boardPlace(page).tap();
      await expect(page).toHaveURL(/#\/board$/);
      await expect(boardPlace(page)).toHaveAttribute("aria-current", "page");
      // the project's name with ⌄, a button that opens the picker; ☰ on the left
      const name = title(page).getByRole("button", { name: "Kade portal. Switch project" });
      await expect(name).toBeVisible({ timeout: 30_000 });
      await expect(name).toHaveText("Kade portal");
      await expect(name.locator("svg")).toHaveCount(1);
      await expect(top(page).getByRole("button", { name: "Menu", exact: true })).toBeVisible();

      // the columns as tabs, each with its count; Backlog has this card
      await expect(tabs(page).first()).toBeVisible();
      const names = await tabs(page).locator(".pbd-name").allTextContents();
      expect(names).toContain("Backlog");
      expect(names).toContain("To do");
      for (const t of await tabs(page).all()) await expect(t.locator(".pbd-count")).toHaveText(/^\d+$/);
      await tab(page, "Backlog").tap();
      await expect(tab(page, "Backlog")).toHaveAttribute("aria-selected", "true");
      const rows = page.locator(".pbd-list .pbd-row");
      const backlogCount = Number(await tab(page, "Backlog").locator(".pbd-count").textContent());
      await expect(rows).toHaveCount(backlogCount);
      expect(backlogCount).toBeGreaterThanOrEqual(1);
      // the card's row: the id in mono, the title; it links to its page
      const row = rows.filter({ hasText: cardTitle });
      await expect(row).toHaveCount(1);
      await expect(row.locator(".id")).toHaveText(identifier);
      expect(await row.locator(".id").evaluate((e) => getComputedStyle(e).fontFamily)).toMatch(/Mono/i);
      await expect(row.locator(".pbd-title")).toHaveText(cardTitle);
      await expect(row).toHaveAttribute("href", `#/task/${identifier}`);

      // the read-only line, over the Places bar; nothing that writes
      const line = page.locator(".pbd-readonly");
      await expect(line).toHaveText(READ_ONLY);
      expect((await box(line)).y + (await box(line)).height).toBeLessThanOrEqual((await box(places(page))).y + 0.5);
      await expect(page.locator(".phone-board").getByRole("button", { name: /Move to|Run|Stop|New/ })).toHaveCount(0);
      await expect(page.locator(".phone-board textarea, .phone-board input")).toHaveCount(0);
      await expect(page.getByText("The board opens in Hersir on PC.", { exact: true })).toHaveCount(0);
      expect.soft(await smallTargets(page)).toEqual([]);
      await shots(page, info, size, "27-b1-board");

      // a tab with no cards says so; the arrow keys move between tabs
      const empty = tabs(page).filter({ has: page.locator(".pbd-count", { hasText: /^0$/ }) }).first();
      if (await empty.count()) {
        const emptyName = (await empty.locator(".pbd-name").textContent())!;
        await empty.tap();
        await expect(page.locator(".pbd-note")).toHaveText(`No cards in ${emptyName}.`);
      }
      await tab(page, "Backlog").tap();
      await tab(page, "Backlog").focus();
      await page.keyboard.press("ArrowRight");
      const next = names[names.indexOf("Backlog") + 1]!;
      await expect(tab(page, next)).toHaveAttribute("aria-selected", "true");
      await expect(tab(page, next)).toBeFocused();
      await page.keyboard.press("ArrowLeft");
      await expect(tab(page, "Backlog")).toHaveAttribute("aria-selected", "true");

      // the project picker: Projects, Kade portal ticked with its open cards; Escape closes it
      await name.tap();
      const sheet = page.getByRole("dialog", { name: "Projects" });
      await expect(sheet).toBeVisible();
      const kade = sheet.locator(".computer-row", { hasText: "Kade portal" });
      await expect(kade).toHaveAttribute("aria-current", "true");
      await expect(kade.locator(".computer-state")).toHaveText(/^(No open cards|1 open card|\d+ open cards)$/);
      await expect(kade.locator(".computer-check")).toHaveCount(1);
      await page.keyboard.press("Escape");
      await expect(sheet).toHaveCount(0);
      // a pick names the project in the address, in this same step
      await name.tap();
      await page.getByRole("dialog", { name: "Projects" }).locator(".computer-row", { hasText: "Kade portal" }).tap();
      await expect(page).toHaveURL(/#\/board\/project\/[^/]+$/);
      await expect(boardPlace(page)).toHaveAttribute("aria-current", "page");
      await expect(title(page)).toHaveText("Kade portal");
    });

    test("B2: a card's page shows its id, title, Column, Agent, Priority, Description, Runs and Comments, read-only; Back is the board at the same tab", async ({ page }, info) => {
      await openChat(page);
      const cardTitle = unique("Page card");
      const identifier = await newCard(page, cardTitle);
      await boardPlace(page).tap();
      await expect(tabs(page).first()).toBeVisible({ timeout: 30_000 });
      await tab(page, "Backlog").tap();
      await page.locator(".pbd-row", { hasText: cardTitle }).tap();
      await expect(page).toHaveURL(new RegExp(`#/task/${identifier}$`));

      // Back and the card's id in mono; no Places bar
      await expect(top(page).getByRole("button", { name: "Back", exact: true })).toBeVisible();
      await expect(top(page).locator(".pcp-id")).toHaveText(identifier);
      expect(await top(page).locator(".pcp-id").evaluate((e) => getComputedStyle(e).fontFamily)).toMatch(/Mono/i);
      await expect(places(page)).toHaveCount(0);
      // its title, Column, Agent and Priority, each a label with its value
      await expect(page.locator(".pcp-title")).toHaveText(cardTitle, { timeout: 30_000 });
      const props = page.locator(".pcp-prop");
      await expect(props.locator("dt")).toHaveText(["Column", "Agent", "Priority"]);
      await expect(props.nth(0).locator("dd")).toHaveText("Backlog");
      await expect(props.nth(1).locator("dd")).not.toBeEmpty();
      await expect(props.nth(2).locator("dd")).toHaveText(/^(None|Urgent|High|Medium|Low)$/);
      // Description, Runs and Comments
      await expect(page.locator(".pcp-head")).toHaveText(["Description", "Runs", "Comments"]);
      await expect(page.locator(".pcp-section").nth(1)).toContainText(/No runs yet\.|·/);
      await expect(page.locator(".pcp-section").nth(2)).toContainText(/No comments yet\.|·/);
      // read-only: Back and Send are its only buttons, one text box
      const buttons = await page.locator(".phone-card-page button, .phone-top button").evaluateAll((bs) => bs.map((b) => b.getAttribute("aria-label") ?? b.textContent));
      expect(buttons).toEqual(["Back", "Send"]);
      await expect(page.locator(".phone-card-page textarea, .phone-card-page input")).toHaveCount(1);
      // the text box at its foot: Ask the Chief about the card
      const field = page.getByRole("textbox", { name: `Ask the Chief about ${identifier}` });
      await expect(field).toHaveAttribute("placeholder", `Ask the Chief about ${identifier}`);
      const f = await box(page.locator(".pcp-ask"));
      expect(f.y + f.height).toBeLessThanOrEqual(size.height + 0.5);
      expect(f.y).toBeGreaterThan(size.height / 2);
      expect.soft(await smallTargets(page)).toEqual([]);
      await shots(page, info, size, "28-b2-card-page");

      // Back: the board, at the tab it was on
      await top(page).getByRole("button", { name: "Back", exact: true }).tap();
      await expect(page).toHaveURL(/#\/board$/);
      await expect(tab(page, "Backlog")).toHaveAttribute("aria-selected", "true", { timeout: 30_000 });
      await expect(page.locator(".pbd-row", { hasText: cardTitle })).toBeVisible();
    });

    test("the card page's text box sends to the chat a message that names the card, and the chat opens", async ({ page }) => {
      await openChat(page);
      const cardTitle = unique("Ask card");
      const identifier = await newCard(page, cardTitle);
      await page.goto(`/#/task/${identifier}`);
      await expect(page.locator(".pcp-title")).toHaveText(cardTitle, { timeout: 30_000 });
      const field = page.getByRole("textbox", { name: `Ask the Chief about ${identifier}` });
      const send = page.locator(".pcp-ask").getByRole("button", { name: "Send", exact: true });
      await expect(send).toBeDisabled();
      const question = unique("What is left on it?");
      await field.tap();
      await page.keyboard.insertText(question);
      await expect(send).toBeEnabled();
      await send.tap();
      await expect(page).toHaveURL(/#\/chat$/, { timeout: 30_000 });
      await expect(page.locator(".chat-group.user").filter({ hasText: `About ${identifier}: ${question}` })).toHaveCount(1, { timeout: 30_000 });
    });
  });
}
