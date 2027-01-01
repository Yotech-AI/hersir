// HT-188 QA: a background job of the Chief's (HT-187: a command an answer left running) on app.hersir.dev, on a phone (375 × 812)
// and at a computer's width, in Chromium and WebKit, against PC through the fake Hersir Cloud (playwright.config.ts starts
// both). PC's chats run on fake-claude-jobs.py here (web_host's `POST /jobs`): "JOB <id>" in a message starts the job <id>,
// "Watch <id>", and `POST /end-job` ends one.
// - The answer is done while its job runs: no working line, Send and no Stop, and one quiet row, "Background job: Watch … · 3 s",
//   whose time counts up; neither teal nor gold; Stop job is 44 high on a phone; what the job is is cut before its time.
// - A message sent then is an ordinary one with its own answer. Stop job stops that job on PC, and the row goes.
// - Five jobs: three rows and "and 2 more". The job that wakes the chat: its row goes, the working line shows, the answer comes.
// - Scrolled up to read, a job that comes or goes doesn't move the view; at the end the row is in sight.
// - A Coordinator's job has no row in the Chief's chat, and the status bar doesn't say its project works.
import { randomBytes } from "node:crypto";
import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { CONTROL } from "../../playwright.config";
import { noQuestions } from "./computer";

const SIZES = [
  { name: "a phone", phone: true, use: { viewport: { width: 375, height: 812 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 } },
  { name: "a computer's width", phone: false, use: { viewport: { width: 1100, height: 800 } } },
] as const;

async function post(request: APIRequestContext, path: string): Promise<{ since: number }> {
  const r = await request.post(`${CONTROL}${path}`);
  expect(r.ok(), `POST ${path}: ${r.status()} ${await r.text()}`).toBe(true);
  return (await r.json()) as { since: number };
}
const endJob = (page: Page, id: string, wake?: string) => post(page.request, `/end-job?id=${id}${wake === undefined ? "" : `&wake=${encodeURIComponent(wake)}`}`);
/** A job's id no other test has. */
const unique = (what: string) => `${what}${randomBytes(4).toString("hex")}`;

const problems = new WeakMap<Page, string[]>();
// the specs share PC's one chat: what was written here goes again, as the others count on how long it is
let since = 0;
test.beforeAll(async ({ request }) => { since = (await post(request, "/jobs?on=true")).since; });
test.afterAll(async ({ request }) => { await post(request, `/jobs?on=false&since=${since}`); });
test.beforeEach(async ({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  page.on("pageerror", (e) => { if (!/^ResizeObserver loop/.test(e.message)) seen.push(`uncaught: ${e.message}`); });
});
test.afterEach(async ({ page }) => {
  // a job a failed test left: stopped, so the next test starts without one
  for (let i = 0; i < 6 && await stopJob(page).count() > 0; i++) {
    const n = await stopJob(page).count();
    await stopJob(page).first().click();
    await expect.poll(() => stopJob(page).count()).toBeLessThan(n);
  }
  expect(problems.get(page) ?? [], "no uncaught error").toEqual([]);
});

const rows = (page: Page) => page.locator(".chat-job-words");
const rowOf = (page: Page, id: string) => page.locator(".chat-job").filter({ hasText: `Watch ${id}` });
const stopJob = (page: Page) => page.getByRole("button", { name: "Stop job", exact: true });
const answer = (page: Page, text: string) => page.locator(".chat-group.agent").filter({ hasText: text });

async function openChat(page: Page, phone: boolean) {
  await noQuestions(page.request);
  await page.goto("/");
  await expect(page.getByText(phone ? "Message the Chief" : "Ask the Chief on PC. @ names a project", { exact: phone })).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".app.web-app.phone")).toHaveCount(phone ? 1 : 0);
}

/** Sends `text` and waits until its answer is written and done. */
async function tell(page: Page, phone: boolean, text: string) {
  await page.locator(".composer-editor .cm-content").click();
  await page.keyboard.insertText(text);
  if (phone) await page.locator(".phone-composer-foot").getByRole("button", { name: "Send", exact: true }).tap();
  else await page.keyboard.press("Enter");
  await expect(answer(page, `Answer: ${text}`)).toHaveCount(1, { timeout: 30_000 });
  await looksDone(page);
}

/** Nothing says an answer runs: no working line, and no Stop where Send is. */
async function looksDone(page: Page) {
  await expect(page.locator(".chat-working")).toHaveCount(0, { timeout: 30_000 });
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Send", exact: true })).toBeVisible();
}

/** A CSS colour as the page computes it. */
const colour = (page: Page, value: string) => page.evaluate((v) => {
  const el = document.createElement("span");
  el.style.color = v;
  document.querySelector(".app")!.appendChild(el);
  const c = getComputedStyle(el).color;
  el.remove();
  return c;
}, value);

for (const size of SIZES) {
  test.describe(`on ${size.name}`, () => {
    test.use(size.use);
    const phone = size.phone;

    test("an answer with a job looks done, with one quiet row; a message then is an ordinary one; Stop job ends the job", async ({ page }, info) => {
      await openChat(page, phone);
      const id = unique("ci");
      await tell(page, phone, `JOB ${id}`);
      await expect(rows(page)).toHaveCount(1);
      await expect(rows(page)).toHaveText(new RegExp(`^Background job: Watch ${id} · \\d+ s$`));
      const secs = async () => Number(/(\d+) s$/.exec((await rows(page).textContent()) ?? "")?.[1]);
      const from = await secs();
      await expect.poll(secs, { timeout: 10_000 }).toBeGreaterThan(from + 1);

      for (const theme of ["dark", "light"] as const) {
        await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
        const not = [await colour(page, "var(--live)"), await colour(page, "var(--needs)")];
        const used = await page.locator(".chat-jobs, .chat-jobs *").evaluateAll((all) => all.flatMap((e) => {
          const s = getComputedStyle(e);
          return [s.color, s.backgroundColor, s.borderTopColor];
        }));
        for (const c of not) expect(used, `${theme}: neither teal nor gold`).not.toContain(c);
        expect(await rows(page).evaluate((e) => getComputedStyle(e).color)).toBe(await colour(page, "var(--text-3)"));
        await page.screenshot({ path: info.outputPath(`ht188-row-${theme}.png`) });
      }
      await page.evaluate(() => { document.documentElement.dataset.theme = "dark"; });
      const b = (await stopJob(page).boundingBox())!;
      if (phone) expect(b.height).toBeGreaterThanOrEqual(44);
      expect(b.x + b.width).toBeLessThanOrEqual(size.use.viewport.width);

      // a message now: an ordinary one with its answer, and the job goes on under it
      const text = unique("How is it ");
      await tell(page, phone, text);
      await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1);
      await expect(page.locator(".chat-queue .q-meta")).toHaveCount(0);
      await expect(rowOf(page, id)).toHaveCount(1);
      const last = (await answer(page, `Answer: ${text}`).boundingBox())!;
      expect((await rowOf(page, id).boundingBox())!.y).toBeGreaterThanOrEqual(last.y + last.height - 1);

      if (phone) await stopJob(page).tap(); else await stopJob(page).click();
      await expect(page.locator(".chat-jobs")).toHaveCount(0, { timeout: 15_000 });
      await expect(page.locator('[role="alert"]')).toHaveCount(0);
      await looksDone(page);
    });

    test("five jobs: three rows and 'and 2 more', which opens the rest; a long one is cut before its time, its title whole", async ({ page }, info) => {
      await openChat(page, phone);
      const long = unique("w".repeat(150));
      const ids = [long, ...["b", "c", "d", "e"].map(unique)];
      await tell(page, phone, ids.map((id) => `JOB ${id}`).join(" "));
      await expect(rows(page)).toHaveCount(3);
      const first = rows(page).first();
      await expect(first).toHaveAttribute("title", `Watch ${long}`);
      expect(await first.locator(".chat-job-what").evaluate((e) => e.scrollWidth > e.clientWidth), "cut").toBe(true);
      const width = size.use.viewport.width;
      for (const part of [first.locator(".chat-job-time"), stopJob(page).first()]) {
        const p = (await part.boundingBox())!;
        expect(p.width).toBeGreaterThan(10);
        expect(p.x + p.width).toBeLessThanOrEqual(width);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      await page.screenshot({ path: info.outputPath("ht188-five.png") });
      const more = page.getByRole("button", { name: "and 2 more", exact: true });
      if (phone) expect((await more.boundingBox())!.height).toBeGreaterThanOrEqual(44);
      await more.click();
      await expect(rows(page)).toHaveCount(5);
      await page.screenshot({ path: info.outputPath("ht188-five-open.png") });
      for (const [i, id] of ids.entries()) {
        await endJob(page, id);
        await expect(rows(page)).toHaveCount(4 - i, { timeout: 15_000 });
      }
    });

    test("the job that wakes the chat: its row goes and the normal working line shows, then its answer", async ({ page }) => {
      await openChat(page, phone);
      const id = unique("wake");
      await tell(page, phone, `JOB ${id}`);
      await expect(rowOf(page, id)).toHaveCount(1);
      // a first step, then a while: the answer shows from Claude Code's first word on
      await endJob(page, id, "TOOLS 1 SLOW 4");
      await expect(page.locator(".chat-working")).toHaveCount(1, { timeout: 15_000 });
      await expect(page.locator(".chat-jobs")).toHaveCount(0);
      await expect(answer(page, `Job ${id} is done.`)).toHaveCount(1, { timeout: 30_000 });
      await looksDone(page);
    });

    test("scrolled up to read, a job that goes or comes doesn't move the view; at the end its row is in sight", async ({ page }) => {
      test.setTimeout(120_000);
      await openChat(page, phone);
      // one long paragraph: the message and its answer are taller than the view
      const tall = Array.from({ length: 400 }, (_, k) => `word${k}`).join(" ");
      await tell(page, phone, unique("first "));
      const mark = unique("tall");
      await page.locator(".composer-editor .cm-content").click();
      await page.keyboard.insertText(`JOB ${mark} ${tall}`);
      await page.getByRole("button", { name: "Send", exact: true }).click();
      await expect(rowOf(page, mark)).toHaveCount(1, { timeout: 30_000 });
      await looksDone(page);
      const scroller = page.locator(".chat-scroll");
      await expect(rowOf(page, mark)).toBeInViewport({ ratio: 0.9 });
      const view = (await scroller.boundingBox())!;
      await page.mouse.move(view.x + view.width / 2, view.y + view.height / 2);
      await scroller.evaluate((e) => {
        e.dispatchEvent(new WheelEvent("wheel", { deltaY: -300, bubbles: true }));
        e.scrollTop -= 300;
      });
      await page.waitForTimeout(700);
      const at = () => scroller.evaluate((e) => e.scrollTop);
      const was = await at();
      const next = unique("next");
      // this one goes, and the answer it wakes the chat for leaves another
      await endJob(page, mark, `JOB ${next}`);
      await expect(rowOf(page, next)).toHaveCount(1, { timeout: 30_000 });
      await expect(rowOf(page, mark)).toHaveCount(0);
      await page.waitForTimeout(500);
      expect(Math.abs((await at()) - was), "the reader stays").toBeLessThanOrEqual(2);
      await endJob(page, next);
      await expect(page.locator(".chat-jobs")).toHaveCount(0, { timeout: 15_000 });
      await page.waitForTimeout(500);
      expect(Math.abs((await at()) - was), "the reader stays").toBeLessThanOrEqual(2);
    });
  });
}

test.describe("a Coordinator's job", () => {
  test.use({ viewport: { width: 1100, height: 800 } });
  test("has no row in the Chief's chat, and the status bar doesn't say its project works once its answer is done", async ({ page }) => {
    await openChat(page, false);
    const id = unique("kade");
    await page.locator(".composer-editor .cm-content").click();
    // in JSON's escapes, so the Chief's own turn doesn't read the words: SLOW 3 JOB <id>
    await page.keyboard.insertText(`CALL hand_to_coordinator {"project": "KADE", "request_md": "SLO\\u0057 3 JO\\u0042 ${id}"}`);
    await page.keyboard.press("Enter");
    const bar = page.locator(".status-bar");
    // while it writes, its project's chip says so; then it doesn't, with the job still there
    await expect(bar.locator(".sb-chip.working")).toHaveCount(1, { timeout: 30_000 });
    await expect(answer(page, `Answer: SLOW 3 JOB ${id}`)).toHaveCount(1, { timeout: 30_000 });
    await expect(bar.locator(".sb-chip.working")).toHaveCount(0, { timeout: 15_000 });
    await looksDone(page);
    await expect(page.locator(".chat-jobs")).toHaveCount(0);
    await endJob(page, id);
  });
});
