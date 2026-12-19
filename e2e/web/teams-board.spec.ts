// HT-138 QA: app.hersir.dev's read-only team board and card page (Teams, HT-d), end to end in Chromium and WebKit against the
// fake Hersir Cloud. web_host's control port plays the sharing computer: `POST /teams/share` shares a project (To do, In
// progress, Review, Done; KEY-1 "Sign-in page" in To do with a comment, KEY-2 "Board on the web" in In progress with
// Frontend at work, KEY-3 "Release notes" in Done), `/teams/change` sends a change as its outbox would (Hersir Cloud rings
// `ws.changed`), `/teams/forget` makes the fake forget the feed (`410 too_old`) and `/teams/ring?on=false` silences
// `ws.changed`. The web app is the fixture's, built with VITE_HERSIR_TEAMS=1 (playwright.config.ts).
//
// - a change on the sharing computer shows on the board within two seconds;
// - nothing that writes shows, on the board or a card's page; a viewer and a member see the same board;
// - with Reverb gone (the browser's socket to it closed and refused) the board catches up within 30 seconds;
// - after `410 too_old` the board loads the rows again.
// The cloud adapter's own checks (every write refused, the 30-second ask only while Reverb is down, a reconnect) are
// src/web/teams/cloud.test.ts's. Every test makes workspaces of its own and leaves them after (as teams.spec.ts).
import { randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, test, type APIRequestContext, type Page, type WebSocketRoute } from "@playwright/test";
import { CONTROL, FIXTURE_FILE } from "../../playwright.config";

const READ_ONLY = "Read-only for now. Cards change on the computers that share them.";
const COLUMNS = ["To do", "In progress", "Review", "Done"];
/** The columns the desktop's board draws open: Done is a rail with its count, as on the desktop. */
const OPEN = ["To do", "In progress", "Review"];

const tag = () => randomBytes(3).toString("hex");
/** A project key no other test uses: letters only. */
const key = () => `Q${[...randomBytes(4)].map((b) => String.fromCharCode(65 + (b % 26))).join("")}`;
const q = (o: Record<string, string>) => new URLSearchParams(o).toString();

async function control<T>(request: APIRequestContext, method: "GET" | "POST", path: string): Promise<T> {
  const r = method === "GET" ? await request.get(`${CONTROL}${path}`) : await request.post(`${CONTROL}${path}`);
  expect(r.ok(), `${method} ${path}: ${await r.text()}`).toBe(true);
  return await r.json() as T;
}

type Shared = { projectId: string; teamId: string; memberId: string; columns: Record<string, string>; cards: Record<string, string> };

const made = new Set<string>();

async function workspace(request: APIRequestContext, o: Record<string, string>) {
  const w = await control<{ id: string; memberId: string }>(request, "POST", `/teams/workspace?${q(o)}`);
  made.add(w.id);
  return w;
}

const share = (request: APIRequestContext, ws: string, k: string, extra: Record<string, string> = {}) =>
  control<Shared>(request, "POST", `/teams/share?${q({ ws, key: k, name: `Kade ${k}`, ...extra })}`);

/** The sharing computer changes a card. */
const change = (request: APIRequestContext, ws: string, row: string, cols: Record<string, unknown>, extra: Record<string, string> = {}) =>
  control<{ accepted: unknown[] }>(request, "POST", `/teams/change?${q({ ws, tbl: "tasks", row, cols: JSON.stringify(cols), ...extra })}`);

test.afterEach(async ({ request }) => {
  await control(request, "POST", "/teams/ring?on=true");
  if (made.size === 0) return;
  const { code } = await control<{ code: string }>(request, "GET", "/signin");
  const f = JSON.parse(readFileSync(FIXTURE_FILE, "utf8")) as { token: string; server: string };
  const headers = { Authorization: `Bearer ${f.token}`, "Content-Type": "application/json" };
  const list = await (await request.get(`${f.server}/api/v1/workspaces`, { headers })).json() as { id: string; role: string; member_id: string }[];
  for (const w of list.filter((x) => made.has(x.id))) {
    const r = w.role === "owner"
      ? await request.delete(`${f.server}/api/v1/workspaces/${w.id}`, { headers, data: { code } })
      : await request.delete(`${f.server}/api/v1/workspaces/${w.id}/members/${w.member_id}`, { headers, data: {} });
    expect(r.status(), `${w.id}: ${await r.text()}`).toBe(204);
  }
  made.clear();
});

const problems = new WeakMap<Page, string[]>();
test.beforeEach(async ({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) seen.push(`uncaught: ${e.message}`); });
});
test.afterEach(async ({ page }) => {
  expect(problems.get(page) ?? [], "no uncaught error").toEqual([]);
});

const board = (page: Page) => page.locator(".tm-board");
const column = (page: Page, name: string) => board(page).locator(`.col[data-col="${name}"]`);
const card = (page: Page, id: string) => board(page).locator(`.card[data-card="${id}"]`);

/** Opens a workspace's board at a computer's width and waits for its cards. */
async function openBoard(page: Page, ws: string, k: string) {
  await page.goto(`/#/ws/${ws}/board`);
  await expect(card(page, `${k}-1`)).toBeVisible({ timeout: 30_000 });
}

/** What a board shows, the same for every role: each column with its cards' ids (the key taken out) and titles. */
async function boardText(page: Page, k: string): Promise<string[]> {
  const out: string[] = [];
  for (const name of OPEN) {
    const cards = await column(page, name).locator(".card").evaluateAll((els) => els.map((e) => `${e.querySelector(".id")?.textContent} ${e.querySelector(".title")?.textContent}`));
    out.push(`${name}: ${cards.map((c) => c.replace(new RegExp(`^${k}-`), "#")).join(", ")}`);
  }
  out.push(`Done: ${await column(page, "Done").locator(".col-head .n").textContent()}`);
  return out;
}

/** No control that writes: no drag, no tick, no Archive, no Move all, no Run, no comment box. */
async function nothingWrites(page: Page) {
  const main = page.locator("main");
  await expect(main.getByRole("button", { name: /^(Archive|Move|Run|Continue|Restore|Send|Comment|Edit|Delete|Take|Release|Open pull request|New|Add)\b/i })).toHaveCount(0);
  await expect(main.locator("textarea, [contenteditable=true], input:not([type=hidden]):not([readonly])")).toHaveCount(0);
  await expect(main.locator(".card-check, .card-archive")).toHaveCount(0);
}

test.describe("the board at a computer's width", () => {
  test("shows the shared project's columns and cards read-only, with the line under it; a change on the sharing computer shows within two seconds", async ({ page, request }) => {
    const w = await workspace(request, { name: `Board ${tag()}` });
    const k = key();
    const s = await share(request, w.id, k);
    await openBoard(page, w.id, k);
    expect(await boardText(page, k)).toEqual(["To do: #1 Sign-in page", "In progress: #2 Board on the web", "Review: ", "Done: 1"]);
    await expect(page.locator(".tm-board-line")).toHaveText(READ_ONLY);
    // a teammate's agent at work: Frontend, with the teal dot
    await expect(card(page, `${k}-2`).locator(".run")).toHaveAttribute("title", /^Frontend for .+ is working$/);
    await nothingWrites(page);
    // the side lists the shared project, current
    await expect(page.locator(".tm-side").getByRole("link", { name: `Kade ${k}` })).toHaveAttribute("aria-current", "page");

    // the sharing computer moves KEY-1 to In progress and renames it: shown within 2 s
    const title = `Sign-in page ${tag()}`;
    const t0 = Date.now();
    await change(request, w.id, s.cards[`${k}-1`], { title, state_id: s.columns["In progress"] });
    await expect(column(page, "In progress").locator(`.card[data-card="${k}-1"] .title`)).toHaveText(title, { timeout: 2_000 });
    const took = Date.now() - t0;
    test.info().annotations.push({ type: "shown after", description: `${took} ms` });
    expect(took).toBeLessThan(2_000);
    await expect(column(page, "To do").locator(".card")).toHaveCount(0);
  });

  test("a viewer and a member see the same board, and neither has a control that writes", async ({ page, request }) => {
    const { email } = await control<{ email: string }>(request, "GET", "/signin");
    const seen: string[][] = [];
    for (const role of ["viewer", "member"]) {
      const owner = `owner-${tag()}@example.com`;
      const w = await workspace(request, { name: `${role} ${tag()}`, owner });
      await control(request, "POST", `/teams/member?${q({ ws: w.id, email, role })}`);
      const k = key();
      await share(request, w.id, k, { email: owner });
      await openBoard(page, w.id, k);
      await expect(page.locator(".tm-board-line")).toHaveText(READ_ONLY);
      await expect(card(page, `${k}-2`).locator(".run")).toHaveAttribute("title", /^Frontend for .+ is working$/);
      await nothingWrites(page);
      seen.push(await boardText(page, k));
      // a card's page, read-only too
      await card(page, `${k}-1`).click();
      await expect(page).toHaveURL(new RegExp(`#/ws/${w.id}/card/${k}-1$`));
      await expect(page.locator("main").getByText("The form goes first, then the reset link.")).toBeVisible();
      await nothingWrites(page);
    }
    expect(seen[0]).toEqual(seen[1]);
  });

  test("a card's page shows the agent at work and its comment, and a change to the card while it is open", async ({ page, request }) => {
    const w = await workspace(request, { name: `Card ${tag()}` });
    const k = key();
    const s = await share(request, w.id, k);
    await page.goto(`/#/ws/${w.id}/card/${k}-2`);
    const main = page.locator("main");
    await expect(main.getByText("Board on the web").first()).toBeVisible({ timeout: 30_000 });
    await expect(main.getByText("Live", { exact: true })).toBeVisible();
    await nothingWrites(page);
    await main.getByRole("tab", { name: /^Runs/ }).click();
    await expect(main.getByText(/Frontend for /).first()).toBeVisible();
    // the crumbs lead back to the board
    await expect(main.getByRole("link", { name: `Kade ${k}` }).first()).toHaveAttribute("href", `#/ws/${w.id}/board/${s.projectId}`);
    const title = `Board on the web ${tag()}`;
    await change(request, w.id, s.cards[`${k}-2`], { title });
    // the title is the card page's read-only Title field
    await expect(main.getByRole("textbox", { name: "Title" })).toHaveValue(title, { timeout: 2_000 });
    await expect(main.getByRole("textbox", { name: "Title" })).toHaveAttribute("readonly", "");
  });
});

test.describe("catching up", () => {
  /** The browser's socket to Reverb, passed through until `cut()`: then closed, and every new one refused. */
  async function reverb(page: Page) {
    const state = { cut: false, open: [] as WebSocketRoute[] };
    await page.routeWebSocket(/\/app\//, (ws) => {
      if (state.cut) { void ws.close().catch(() => {}); return; }
      ws.connectToServer();
      state.open.push(ws);
    });
    return { async cut() { state.cut = true; for (const ws of state.open.splice(0)) await ws.close().catch(() => {}); } };
  }

  test("with Reverb gone the board still catches up within 30 seconds", async ({ page, request }) => {
    test.setTimeout(120_000);
    const r = await reverb(page);
    const w = await workspace(request, { name: `No Reverb ${tag()}` });
    const k = key();
    const s = await share(request, w.id, k);
    await openBoard(page, w.id, k);
    await r.cut();
    const title = `Without Reverb ${tag()}`;
    const t0 = Date.now();
    await change(request, w.id, s.cards[`${k}-2`], { title });
    // the 30-second ask, plus the time a read takes
    await expect(card(page, `${k}-2`).locator(".title")).toHaveText(title, { timeout: 32_000 });
    test.info().annotations.push({ type: "shown after", description: `${Date.now() - t0} ms` });
  });

  test("after 410 too_old the board loads the rows again, with what it missed", async ({ page, request }) => {
    const w = await workspace(request, { name: `Too old ${tag()}` });
    const k = key();
    const s = await share(request, w.id, k);
    const rowReads: string[] = [];
    page.on("request", (rq) => { if (/\/projects\/[^/]+\/rows$/.test(new URL(rq.url()).pathname)) rowReads.push(rq.url()); });
    const tooOld: number[] = [];
    page.on("response", (rs) => { if (/\/changes\?/.test(rs.url()) && rs.status() === 410) tooOld.push(rs.status()); });
    await openBoard(page, w.id, k);
    const before = rowReads.length;
    // the board misses a change (no ws.changed), and Hersir Cloud forgets the feed past it
    await control(request, "POST", "/teams/ring?on=false");
    const missed = `Missed ${tag()}`;
    await change(request, w.id, s.cards[`${k}-1`], { title: missed });
    await control(request, "POST", `/teams/forget?${q({ ws: w.id })}`);
    await control(request, "POST", "/teams/ring?on=true");
    // the next change rings: the feed answers 410, and the rows are read again
    const next = `Next ${tag()}`;
    await change(request, w.id, s.cards[`${k}-2`], { title: next });
    await expect(card(page, `${k}-2`).locator(".title")).toHaveText(next, { timeout: 5_000 });
    await expect(card(page, `${k}-1`).locator(".title")).toHaveText(missed);
    expect(tooOld.length).toBeGreaterThan(0);
    expect(rowReads.length).toBeGreaterThan(before);
  });
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 375, height: 812 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

  test("HT-153's board shows the shared project read-only, and a change shows within two seconds", async ({ page, request }) => {
    const w = await workspace(request, { name: `Phone ${tag()}` });
    const k = key();
    const s = await share(request, w.id, k);
    await page.goto(`/#/ws/${w.id}/board`);
    const tabs = page.locator(".phone-board").getByRole("tab");
    await expect(tabs).toHaveCount(4, { timeout: 30_000 });
    await expect(tabs.locator(".pbd-name")).toHaveText(COLUMNS);
    await expect(page.locator(".pbd-readonly")).toHaveText(READ_ONLY);
    await expect(tabs.filter({ hasText: "In progress" })).toHaveAttribute("aria-selected", "true");
    await expect(page.locator(".pbd-row").filter({ hasText: `${k}-2` })).toContainText(/Frontend for .+ is working/);
    await tabs.filter({ hasText: "To do" }).click();
    await expect(page.locator(".pbd-row").filter({ hasText: `${k}-1` })).toContainText("Sign-in page");
    await expect(page.locator("textarea, [contenteditable=true]")).toHaveCount(0);
    const title = `On the phone ${tag()}`;
    await change(request, w.id, s.cards[`${k}-1`], { title });
    await expect(page.locator(".pbd-row").filter({ hasText: `${k}-1` })).toContainText(title, { timeout: 2_000 });
    // a row opens the card's page, without a text box
    await page.locator(".pbd-row").filter({ hasText: `${k}-1` }).click();
    await expect(page).toHaveURL(new RegExp(`#/ws/${w.id}/card/${k}-1$`));
    await expect(page.getByText("The form goes first, then the reset link.")).toBeVisible();
    await expect(page.locator(".composer-editor, textarea, [contenteditable=true]")).toHaveCount(0);
  });
});
