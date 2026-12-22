// HT-178: on app.hersir.dev, signed in means connected. End to end in Chromium and WebKit, against the fake Hersir Cloud:
// the web app built with no fixture (SIGN_IN_PWA, playwright.config.ts's third server) signs in on the fake's own pages,
// in a window of a computer's size (Jefsev's Brave on the Linux desktop), and every computer of the account is there with
// no pairing step. PC is web_host's Hersir (its Chief answers); MacBook is a second computer of the account that the spec
// plays (computer.ts): online it answers a session and tells its projects, asleep its connection is closed. Each test's
// MacBooks leave the account after it (web_host's `/forget`), so the next test has PC alone again.
//
// What it checks, the card's criteria in its order: both computers' projects at once, each with its label, and Switch
// computer only a switcher; staying connected across a reload, a tab closed and opened again, and a browser started again
// (a persistent profile, closed and launched again), with nothing to pick or pair; the screenshot's setup (PC on, MacBook
// asleep): PC's chat opens and nothing says "isn't signed in to your account"; a computer signed out on the account says
// so in the list; a computer added or removed shows up or goes without a reload; asleep, a computer's projects say since
// when, and awake it is on again by itself; an old /pair#… link says pairing isn't needed; no computer: one sentence.
//
// Playwright's WebKit on Linux stores a CryptoKey in IndexedDB but can't read it back, so what needs a reload or a new
// tab runs in Chromium only (as signin.spec.ts).
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomBytes } from "node:crypto";
import { chromium, expect, test, type APIRequestContext, type BrowserContext, type Page } from "@playwright/test";
import { CLOUD, CONTROL, SIGN_IN_PWA } from "../../playwright.config";
import { Computer, noQuestions, project } from "./computer";

const DESKTOP = { width: 1280, height: 800 };
test.use({ viewport: DESKTOP });

const A1_TITLE = "Hersir on your phone";
const ANSWER = "Here is the overview.";
/** The desktop chat's hint on PC (GA-396), once the chat is there. */
const PC_HINT = "Ask the Chief on PC. @ names a project";
const SIGNED_OUT = "Signed out. Sign in on that computer.";
const PAIRING_GONE = "Pairing isn't needed any more. You're connected once you're signed in.";
const NO_COMPUTER = "Sign in to Hersir on your computer with the same account. It shows up here by itself.";
/** What the screenshot of 21 Dec 2026 showed beside PC "On". It never shows again. */
const NOT_SIGNED_IN = /isn't signed in to your/;
/** What pairing said: none of it shows again. */
const PAIRING = /Pick a computer|Add this phone|asks to add this phone|Add a computer|two numbers|Not this phone|Ask PC again/;

type SignInInfo = { email: string; password: string; code: string };
type Ready = { hostId: string };

async function get<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.get(`${CONTROL}${path}`);
  expect(r.ok(), `GET ${path}: ${r.status()}`).toBe(true);
  return (await r.json()) as T;
}

/** The computers this test made, off the account after it. */
const made: Computer[] = [];
async function computer(request: APIRequestContext, name: string, projects = [project("SITE", "Site")], online = true): Promise<Computer> {
  const c = await Computer.make(request, name, projects);
  made.push(c);
  if (online) await c.online();
  return c;
}

/** Every request a context sends (the browser's own, not the spec's). */
function watch(context: BrowserContext): string[] {
  const sent: string[] = [];
  context.on("request", (r) => { sent.push(`${r.method()} ${r.url()}`); });
  return sent;
}
/** Nothing was asked of Hersir Cloud about pairing. */
const noPairing = (sent: string[]) => expect(sent.filter((s) => /\/pair(ings)?\b/.test(s.replace(/^\w+ https?:\/\/[^/]+/, "")) && s.includes(CLOUD)), "no pairing call").toEqual([]);

/** Every CSP violation and uncaught error of a page, checked after each test. */
const problems: string[] = [];
async function guard(page: Page) {
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) problems.push(`uncaught: ${e.message}`); });
  await page.exposeFunction("__cspViolation", (v: string) => { problems.push(`CSP: ${v}`); });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => {
      (window as unknown as { __cspViolation(v: string): void }).__cspViolation(`${e.violatedDirective} ${e.blockedURI}`);
    });
  });
}

test.beforeEach(async ({ page, request }) => {
  problems.length = 0;
  await noQuestions(request);
  await guard(page);
});
test.afterEach(async ({ request }) => {
  for (const c of made.splice(0)) await c.forget(request);
  expect(problems, "no CSP violation and no uncaught error").toEqual([]);
});

/** A1's Continue with email, then the fake's pages (email and password, the authenticator's code); back on the web app.
 *  `email`: another account's (the first account's by default). */
async function signIn(page: Page, request: APIRequestContext, email?: string) {
  const who = await get<SignInInfo>(request, "/signin");
  await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 45_000 });
  await page.getByRole("button", { name: "Continue with email", exact: true }).click();
  await page.waitForURL((u) => u.origin === CLOUD);
  await page.getByLabel("Email address").fill(email ?? who.email);
  await page.getByLabel("Password").fill(who.password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.getByLabel("Code from your app").fill(who.code);
  await page.getByRole("button", { name: "Continue", exact: true }).click();
  await page.waitForURL((u) => u.origin === SIGN_IN_PWA);
}

/** The computer chip at the side tools' top (600 px and wider): `host`, and how it is. */
const chip = (page: Page) => page.locator(".web-side-tools .web-chip");

/** PC's chat, there: the chip names PC and its composer's hint is PC's. */
async function pcChat(page: Page, timeout = 45_000) {
  await expect(page.getByText(PC_HINT)).toBeVisible({ timeout });
  await expect(chip(page)).toHaveAttribute("aria-label", "PC: Connected · you work on PC now. Switch computer");
}

/** Switch computer (C10), from the chip: the sheet (HT-137's "Switch to": the e2e builds have Teams on). */
async function switcher(page: Page) {
  await chip(page).click();
  const sheet = page.getByRole("dialog", { name: "Switch to" });
  await expect(sheet).toBeVisible();
  return sheet;
}
/** A computer's row in the switcher. */
const row = (sheet: ReturnType<Page["getByRole"]>, name: string) => sheet.getByRole("list", { name: "Your computers" }).getByRole("button", { name: new RegExp(`^${name}`) });

/** The side menu (☰), with Projects. */
async function menu(page: Page) {
  await page.locator(".web-side-tools").getByRole("button", { name: "Menu", exact: true }).click();
  const m = page.getByRole("dialog", { name: "Menu" });
  await expect(m).toBeVisible();
  return m;
}
/** A computer's projects in the side menu: its rows (buttons). */
const projectsOf = (m: ReturnType<Page["getByRole"]>, name: string) => m.getByRole("list", { name: `${name}'s projects` }).getByRole("button");
/** A computer's projects in the side menu are `titles` (key and name), each with the small label naming that computer. */
async function hasProjects(m: ReturnType<Page["getByRole"]>, name: string, titles: string[], timeout = 20_000) {
  await expect(projectsOf(m, name).locator(".menu-row-title")).toHaveText(titles, { timeout });
  await expect(projectsOf(m, name).locator(".computer-label")).toHaveText(titles.map(() => name));
}

/** A message to the Chief on PC, sent with Enter, and its answer. */
async function messagePc(page: Page) {
  const text = `Connected ${randomBytes(3).toString("hex")}`;
  await page.locator(".composer-editor .cm-content").click();
  await page.keyboard.type(text);
  await page.keyboard.press("Enter");
  await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout: 30_000 });
  await expect(page.locator(".chat-group").last()).toContainText(ANSWER, { timeout: 30_000 });
}

/** Today's time as the switcher and Projects say it ("14:05"). */
const clockRe = /\d\d:\d\d/;

test.describe("HT-178: signed in means connected", () => {
  test("after sign-in, two computers of the account: both computers' projects at once, each with its label, and no pairing step", async ({ page, request }) => {
    test.setTimeout(150_000);
    const sent = watch(page.context());
    const mac = await computer(request, "MacBook", [project("SITE", "Site"), project("NOTE", "Notes")]);
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request);

    // no pairing step: straight to the app, with both computers on
    await expect(chip(page)).toBeVisible({ timeout: 45_000 });
    await expect(page.locator("body")).not.toContainText(PAIRING);
    const sheet = await switcher(page);
    await expect(row(sheet, "PC")).toContainText("On", { timeout: 30_000 });
    await expect(row(sheet, "MacBook")).toContainText("On", { timeout: 30_000 });
    await page.keyboard.press("Escape");

    // ☰ → Projects: every computer's projects together, each with its computer's label
    const m = await menu(page);
    await expect(m.getByRole("heading", { name: "Projects", exact: true })).toBeVisible({ timeout: 30_000 });
    await hasProjects(m, "PC", ["KADE Kade portal"]);
    await hasProjects(m, "MacBook", ["SITE Site", "NOTE Notes"]);
    // in the account's order: online first, then by name
    await expect(m.locator(".menu-project .computer-label")).toHaveText(["MacBook", "MacBook", "PC"]);
    await expect(m.locator(".menu-host-note")).toHaveCount(0);

    // a project opens its own computer: MacBook's Site switches the chat to MacBook, PC's Kade portal back to PC
    await projectsOf(m, "MacBook").first().click();
    await expect(chip(page)).toHaveAttribute("aria-label", /^MacBook: Connected/, { timeout: 20_000 });
    await (await menu(page)).getByRole("list", { name: "PC's projects" }).getByRole("button").click();
    await pcChat(page);
    await messagePc(page);
    expect(mac.cmds()).toContain("remote_directory");
    await expect(page.locator("body")).not.toContainText(NOT_SIGNED_IN);
    noPairing(sent);
  });

  test("Pick a computer is only a switcher: the account's computers and how each is, a check on the one shown; no request, no numbers, nothing to add", async ({ page, request }) => {
    test.setTimeout(150_000);
    const sent = watch(page.context());
    await computer(request, "MacBook");
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request);
    await expect(chip(page)).toBeVisible({ timeout: 45_000 });
    const sheet = await switcher(page);
    await expect(row(sheet, "PC")).toContainText("On", { timeout: 30_000 });
    await expect(row(sheet, "MacBook")).toContainText("On", { timeout: 30_000 });
    await expect(sheet).not.toContainText(PAIRING);
    await expect(sheet.getByRole("button", { name: /Add a computer|Add this phone/ })).toHaveCount(0);
    await expect(sheet.getByRole("textbox")).toHaveCount(0);
    // picking switches, and the one shown has the check
    await row(sheet, "PC").click();
    await pcChat(page);
    const again = await switcher(page);
    await expect(row(again, "PC")).toHaveAttribute("aria-current", "true");
    await expect(row(again, "MacBook")).not.toHaveAttribute("aria-current", "true");
    await row(again, "MacBook").click();
    await expect(chip(page)).toHaveAttribute("aria-label", /^MacBook: Connected/, { timeout: 20_000 });
    await expect(page.locator("body")).not.toContainText(PAIRING);
    noPairing(sent);
  });

  test("the screenshot's setup: PC on and MacBook asleep; PC's chat opens and the Chief answers, MacBook is asleep since it was last seen, and nothing says it isn't signed in", async ({ page, request }) => {
    test.setTimeout(150_000);
    const sent = watch(page.context());
    // MacBook is on the account, asleep: it signed in and hasn't been online since
    await computer(request, "MacBook", [], false);
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request);
    await pcChat(page);
    const sheet = await switcher(page);
    await expect(row(sheet, "PC")).toContainText("On");
    await expect(row(sheet, "PC").locator('.status-dot[data-status="success"]')).toHaveCount(1);
    await expect(row(sheet, "MacBook")).toContainText(new RegExp(`Asleep since ${clockRe.source}`));
    await expect(row(sheet, "MacBook").locator('.status-dot[data-status="off"]')).toHaveCount(1);
    // the computer listed as on is the one the chat works on
    await row(sheet, "PC").click();
    await pcChat(page);
    await messagePc(page);
    await expect(page.locator("body")).not.toContainText(NOT_SIGNED_IN);
    // Projects: PC's, and MacBook's line: offline since it was last seen
    const m = await menu(page);
    await hasProjects(m, "PC", ["KADE Kade portal"]);
    await expect(m.locator('.menu-projects[data-state="offline"] .menu-host-note')).toHaveText(new RegExp(`^MacBook is offline · last seen ${clockRe.source}$`));
    await page.keyboard.press("Escape");
    // MacBook picked: its offline page, never a refusal
    await row(await switcher(page), "MacBook").click();
    await expect(page.getByRole("heading", { name: "MacBook is offline" })).toBeVisible({ timeout: 20_000 });
    await expect(page.locator("body")).not.toContainText(NOT_SIGNED_IN);
    noPairing(sent);
  });

  test("a computer signed out on the account says so in the list, at once; picked, its page says so, with nothing to press and no error", async ({ page, request }) => {
    test.setTimeout(150_000);
    const mac = await computer(request, "MacBook");
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request);
    await expect(chip(page)).toBeVisible({ timeout: 45_000 });
    await expect(row(await switcher(page), "MacBook")).toContainText("On", { timeout: 30_000 });
    await page.keyboard.press("Escape");

    // MacBook is removed on the account (Hersir Cloud lists it with revoked_at): no reload
    await mac.remove();
    const sheet = await switcher(page);
    await expect(row(sheet, "MacBook")).toContainText(SIGNED_OUT, { timeout: 20_000 });
    await expect(row(sheet, "MacBook")).toHaveAttribute("data-state", "signed_out");
    await expect(row(sheet, "MacBook").locator('.status-dot[data-status="off"]')).toHaveCount(1);
    await expect(row(sheet, "PC")).toContainText("On");
    await row(sheet, "MacBook").click();
    await expect(page.getByRole("heading", { name: "MacBook is signed out" })).toBeVisible({ timeout: 20_000 });
    await expect(page.getByText("Sign in to Hersir on MacBook with the same account. It shows up here by itself.")).toBeVisible();
    await expect(page.locator(".host-off-actions button")).toHaveCount(0);
    await expect(page.locator("body")).not.toContainText(NOT_SIGNED_IN);
    await expect(page.locator(".error-banner")).toHaveCount(0);
    // in Projects too
    const m = await menu(page);
    await expect(m.locator('.menu-projects[data-state="signed_out"] .menu-host-note')).toHaveText(`MacBook: ${SIGNED_OUT}`);
  });

  test("a computer added to the account shows up, and one taken off it goes, without a reload", async ({ page, request }) => {
    test.setTimeout(150_000);
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request);
    await pcChat(page);
    const before = await switcher(page);
    await expect(before.getByRole("list", { name: "Your computers" }).getByRole("button")).toHaveCount(1);
    await page.keyboard.press("Escape");
    const loads: string[] = [];
    page.on("load", () => loads.push(page.url()));

    // Studio signs in (device.added), comes online and tells its projects
    const studio = await computer(request, "Studio", [project("ART", "Artwork")]);
    const sheet = await switcher(page);
    await expect(row(sheet, "Studio")).toContainText("On", { timeout: 30_000 });
    await page.keyboard.press("Escape");
    await hasProjects(await menu(page), "Studio", ["ART Artwork"]);
    await page.keyboard.press("Escape");

    // Studio leaves the account (device.removed): it goes from the list and from Projects
    await studio.forget(request);
    made.splice(made.indexOf(studio), 1);
    const after = await switcher(page);
    await expect(row(after, "Studio")).toHaveCount(0, { timeout: 20_000 });
    await expect(row(after, "PC")).toContainText("On");
    await page.keyboard.press("Escape");
    await expect((await menu(page)).getByRole("list", { name: "Studio's projects" })).toHaveCount(0);
    expect(loads, "no reload").toEqual([]);
    await pcChat(page);
  });

  test("asleep, a computer's projects say it is offline and when it was last seen; awake, it is on again by itself, with nothing to pick or pair", async ({ page, request }) => {
    test.setTimeout(180_000);
    const sent = watch(page.context());
    const mac = await computer(request, "MacBook", [project("SITE", "Site")]);
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request);
    await expect(row(await switcher(page), "MacBook")).toContainText("On", { timeout: 30_000 });
    await row(page.getByRole("dialog", { name: "Switch to" }), "PC").click();
    await pcChat(page);
    await hasProjects(await menu(page), "MacBook", ["SITE Site"]);
    await page.keyboard.press("Escape");

    // MacBook sleeps: its connection closes; its session goes quiet and isn't answered (client.ts's probe, within ~35 s)
    await mac.asleep();
    await expect(row(await switcher(page), "MacBook")).toContainText(new RegExp(`Asleep since ${clockRe.source}`), { timeout: 60_000 });
    await page.keyboard.press("Escape");
    const m = await menu(page);
    await expect(m.locator('.menu-projects[data-state="offline"] .menu-host-note')).toHaveText(new RegExp(`^MacBook is offline · last seen ${clockRe.source}$`));
    // its projects stay, grayed
    await hasProjects(m, "MacBook", ["SITE Site"]);
    await expect(m.locator(".menu-project.off")).toHaveCount(1);
    await page.keyboard.press("Escape");

    // MacBook wakes (device.online): on again by itself
    await mac.online();
    await expect(row(await switcher(page), "MacBook")).toContainText("On", { timeout: 30_000 });
    await page.keyboard.press("Escape");
    const awake = await menu(page);
    await expect(awake.locator(".menu-host-note")).toHaveCount(0);
    await expect(awake.locator(".menu-project.off")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await pcChat(page);
    await expect(page.locator("body")).not.toContainText(PAIRING);
    noPairing(sent);
  });

  test("an old /pair#… link opens the app and says pairing isn't needed; its part after # is never read or sent", async ({ page, request, baseURL }) => {
    test.setTimeout(120_000);
    const secret = randomBytes(8).toString("hex");
    const link = `/pair#p=0193a5b0-7c1e-7d2a-9f00-00000000c001&h=0193a5b0-7c1e-7d2a-9f00-00000000a001&s=${secret}`;
    const sent = watch(page.context());
    // not signed in: A1, with the sentence over it
    await page.goto(`${SIGN_IN_PWA}${link}`);
    await expect(page.getByRole("heading", { name: A1_TITLE, exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText(PAIRING_GONE, { exact: true })).toBeVisible();
    expect(new URL(page.url()).pathname).toBe("/");
    expect(page.url()).not.toContain(secret);
    await expect(page.locator("body")).not.toContainText(PAIRING);
    // signed in (the fixture's browser, on PC's account): the chat, with the sentence in the banner
    await page.goto(`${baseURL}${link.slice(1)}`);
    await expect(page.getByText(PAIRING_GONE, { exact: true })).toBeVisible({ timeout: 30_000 });
    await pcChat(page);
    expect(page.url()).not.toContain(secret);
    expect(sent.filter((s) => s.includes(secret)), "the link's secret is in no request").toEqual([]);
    noPairing(sent);
    // the sentence closes, and the chat stays
    await page.locator(".error-banner").getByRole("button", { name: "Close" }).click();
    await expect(page.getByText(PAIRING_GONE)).toHaveCount(0);
    await pcChat(page);
    void request;
  });

  test("no computer on the account: the one sentence, and no button", async ({ page, request }) => {
    test.setTimeout(120_000);
    const email = `nobody-${randomBytes(3).toString("hex")}@example.com`;
    const r = await request.post(`${CONTROL}/account?email=${encodeURIComponent(email)}`);
    expect(r.ok(), await r.text()).toBe(true);
    await page.goto(`${SIGN_IN_PWA}/`);
    await signIn(page, request, email);
    await expect(page.getByText(NO_COMPUTER, { exact: true })).toBeVisible({ timeout: 45_000 });
    await expect(page.getByRole("button")).toHaveCount(0);
    await expect(page.getByRole("link")).toHaveCount(0);
    await expect(page.locator("body")).not.toContainText(PAIRING);
  });
});

test.describe("HT-178: the browser on a computer stays connected", () => {
  test.skip(({ browserName }) => browserName !== "chromium", "a reload reads the stored keys, which Playwright's WebKit on Linux can't");

  test("across a reload, a tab closed and opened again, and the browser started again: PC's chat each time, with nothing to pick, pair or sign in", async ({ request }) => {
    test.setTimeout(240_000);
    await computer(request, "MacBook", [project("SITE", "Site")]);
    const profile = mkdtempSync(join(tmpdir(), "hersir-web-profile-"));
    try {
      const open = async () => {
        const context = await chromium.launchPersistentContext(profile, { headless: true, viewport: DESKTOP });
        const sent = watch(context);
        const page = context.pages()[0] ?? await context.newPage();
        await guard(page);
        return { context, sent, page };
      };
      let b = await open();
      await b.page.goto(`${SIGN_IN_PWA}/`);
      await signIn(b.page, request);
      await expect(chip(b.page)).toBeVisible({ timeout: 45_000 });
      await row(await switcher(b.page), "PC").click();
      await pcChat(b.page);
      const signedInAs = (sent: string[]) => sent.filter((s) => s.startsWith(`POST ${CLOUD}/api/v1/devices`) || s.includes(`${CLOUD}/oauth/`));
      expect(signedInAs(b.sent).length, "signed in once").toBeGreaterThan(0);
      const settled = async (page: Page) => {
        await pcChat(page);
        const sheet = await switcher(page);
        await expect(row(sheet, "PC")).toContainText("On", { timeout: 30_000 });
        await expect(row(sheet, "MacBook")).toContainText("On", { timeout: 30_000 });
        await page.keyboard.press("Escape");
        await expect(page.locator("body")).not.toContainText(PAIRING);
        await expect(page.getByRole("heading", { name: A1_TITLE })).toHaveCount(0);
      };

      // a reload
      b.sent.length = 0;
      await b.page.reload();
      await settled(b.page);
      // the tab closed, and a new one opened
      await b.page.close();
      const tab = await b.context.newPage();
      await guard(tab);
      await tab.goto(`${SIGN_IN_PWA}/`);
      await settled(tab);
      expect(signedInAs(b.sent), "no sign-in again").toEqual([]);
      noPairing(b.sent);
      // the browser started again, with the same profile
      await b.context.close();
      b = await open();
      await b.page.goto(`${SIGN_IN_PWA}/`);
      await settled(b.page);
      await messagePc(b.page);
      expect(signedInAs(b.sent), "no sign-in again").toEqual([]);
      noPairing(b.sent);
      await b.context.close();
    } finally {
      rmSync(profile, { recursive: true, force: true });
    }
  });
});
