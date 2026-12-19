// HT-137 QA: app.hersir.dev's account page and a workspace's pages (Teams, HT-b), end to end in Chromium and WebKit against
// the fake Hersir Cloud (web_host's control port sets each case up: `POST /teams/workspace`, `/teams/member`,
// `/teams/invite`, `/teams/tamper`, `/teams/plan`; `GET /teams/invites`, `/teams/audit`). The web app is the fixture's
// (its device is on the fake's first account, paired with PC), built with VITE_HERSIR_TEAMS=1 (playwright.config.ts); the
// web build without it is src/web/WebApp.test.tsx's. Every test makes workspaces of its own, with names no other test
// uses, as the fake stays up for the whole run.
//
// No reload: Playwright's WebKit on Linux can't read the stored device back after one (signin.spec.ts), so a page is read
// again by going to another address and back.
import { randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { CLOUD, CONTROL, FIXTURE_FILE } from "../../playwright.config";

type SignInInfo = { clientId: string; email: string; password: string; code: string; recoveryCode: string };

const WRONG_CODE = "That code didn't work. Codes change every 30 seconds: type the one it shows now.";

const tag = () => randomBytes(3).toString("hex");

async function control<T>(request: APIRequestContext, method: "GET" | "POST", path: string): Promise<T> {
  const r = method === "GET" ? await request.get(`${CONTROL}${path}`) : await request.post(`${CONTROL}${path}`);
  expect(r.ok(), `${method} ${path}: ${await r.text()}`).toBe(true);
  return await r.json() as T;
}

/** The fixture's account: its email, and the authenticator's code the fake takes. */
const me = (request: APIRequestContext) => control<SignInInfo>(request, "GET", "/signin");

const q = (o: Record<string, string>) => new URLSearchParams(o).toString();

/** The workspaces this run made: the fixture's account leaves them (or deletes the ones it owns) after each test, so the
 *  specs after this one see the account as they knew it, without workspaces. */
const made = new Set<string>();

/** A workspace on the fake: the fixture's account owns it, or `owner`'s. */
async function workspace(request: APIRequestContext, o: { name: string; owner?: string; status?: string; seats?: string }) {
  const w = await control<{ id: string; memberId: string }>(request, "POST", `/teams/workspace?${q(o as Record<string, string>)}`);
  made.add(w.id);
  return w;
}

test.afterEach(async ({ request }) => {
  if (made.size === 0) return;
  const { code } = await me(request);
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
  const left = await (await request.get(`${f.server}/api/v1/workspaces`, { headers })).json() as unknown[];
  expect(left).toEqual([]);
});

/** Opens an address of the web app without loading the page again. */
async function go(page: Page, hash: string) {
  await page.evaluate((h) => { location.hash = h; }, hash);
}

test.describe("the account page (not Teams)", () => {
  test.afterEach(async ({ request }) => { await control(request, "POST", "/teams/plan?status=active"); });

  test("Account has the profile and links out to cloud.hersir.dev for the password, two-step sign-in, Google and Delete account", async ({ page }) => {
    await page.goto("/#/account");
    await expect(page.getByRole("heading", { level: 1, name: "Account" })).toBeVisible();
    await expect(page.getByText("Sign-in and security, on cloud.hersir.dev")).toBeVisible();
    for (const [name, path] of [["Password", "password"], ["Two-step sign-in", "two-factor"], ["Google", "google"], ["Delete account", "delete"]]) {
      await expect(page.getByRole("link", { name: new RegExp(`^${name}`) })).toHaveAttribute("href", `${CLOUD}/account/${path}`);
    }
    // the side: Account, Devices, Plan and billing
    for (const name of ["Devices", "Plan and billing"]) await expect(page.getByRole("link", { name, exact: true }).first()).toBeVisible();
  });

  test("Devices lists the account's computers under Computers, PC among them", async ({ page }) => {
    await page.goto("/#/account/devices");
    await expect(page.getByRole("heading", { level: 1, name: "Devices" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Computers" })).toBeVisible();
    await expect(page.locator(".tm-account").getByText("PC", { exact: true }).first()).toBeVisible();
  });

  test("Plan and billing shows Hersir Personal in each state: No plan, Active, Cancelled, Payment failed, Ended", async ({ page, request }) => {
    const states: [string, RegExp][] = [
      ["none", /No plan/],
      ["active", /Active/],
      ["cancelled", /Cancelled · active until \d{1,2} [A-Z][a-z]+ \d{4}/],
      ["past_due", /Payment failed/],
      ["lapsed", /Ended on \d{1,2} [A-Z][a-z]+ \d{4}/],
    ];
    await page.goto("/#/account");
    await expect(page.getByRole("heading", { level: 1, name: "Account" })).toBeVisible();
    for (const [status, shown] of states) {
      await control(request, "POST", `/teams/plan?status=${status}`);
      await go(page, "#/account");
      await go(page, "#/account/plan");
      await expect(page.getByRole("heading", { level: 1, name: "Plan and billing" })).toBeVisible();
      await expect(page.locator(".tm-account"), status).toContainText(shown);
    }
  });
});

test.describe("a workspace's pages (Teams)", () => {
  test("a viewer sees the members but no admin action: no Invite, no role menus, no Remove, no Rename, no Audit log or Plan and seats", async ({ page, request }) => {
    const { email } = await me(request);
    const name = `Viewers ${tag()}`;
    const w = await workspace(request, { name, owner: `boss-${tag()}@example.com` });
    await control(request, "POST", `/teams/member?${q({ ws: w.id, email, role: "viewer" })}`);

    await page.goto(`/#/ws/${w.id}/members`);
    await expect(page.locator("tr[data-member]")).toHaveCount(2);
    await expect(page.getByText(/^Only owners and admins invite people and change roles: /)).toBeVisible();
    await expect(page.getByRole("button", { name: "Invite" })).toHaveCount(0);
    await expect(page.locator("button.role")).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^More for (?!you)/ })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Audit log" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Plan and seats" })).toHaveCount(0);
    // the Overview: no Rename, no Invite
    await go(page, `#/ws/${w.id}`);
    await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
    await expect(page.getByRole("button", { name: "Rename" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Invite" })).toHaveCount(0);
    // the audit log's address: the sentence for members and viewers, no events
    await go(page, `#/ws/${w.id}/audit`);
    await expect(page.getByText(`Only ${name}'s owners and admins see its audit log.`, { exact: false })).toBeVisible();
    await expect(page.locator("tr[data-seq]")).toHaveCount(0);
  });

  test("an owner changes a role with the code: a wrong code shows the server's sentence and changes nothing, the right one changes it", async ({ page, request }) => {
    const { code } = await me(request);
    const name = `Owners ${tag()}`;
    const ana = `Ana ${tag()}`;
    const w = await workspace(request, { name });
    const { memberId } = await control<{ memberId: string }>(request, "POST", `/teams/member?${q({ ws: w.id, email: `ana-${tag()}@example.com`, role: "member", name: ana })}`);

    await page.goto(`/#/ws/${w.id}/members`);
    await expect(page.getByRole("button", { name: "Invite" })).toBeVisible();
    for (const place of ["Overview", "Members", "Audit log", "Plan and seats"]) await expect(page.getByRole("link", { name: place }).first()).toBeVisible();
    const row = page.locator(`tr[data-member="${memberId}"]`);
    await row.getByRole("button", { name: `${ana}'s role: Member. Change` }).click();
    await page.getByRole("menuitemradio", { name: /^Admin/ }).click();
    const ask = page.getByRole("dialog", { name: `Make ${ana} an admin?` });
    await expect(ask).toBeVisible();
    await ask.getByLabel("Your authenticator's code").fill("000000");
    await ask.getByRole("button", { name: "Change role" }).click();
    await expect(ask.getByRole("alert")).toHaveText(WRONG_CODE);
    await expect(row.locator(".role").first()).toHaveText(/Member/);
    expect((await control<{ kind: string }[]>(request, "GET", `/teams/audit?ws=${w.id}`)).some((e) => e.kind === "member.role_changed")).toBe(false);

    await ask.getByLabel("Your authenticator's code").fill(code);
    await ask.getByRole("button", { name: "Change role" }).click();
    await expect(ask).toHaveCount(0);
    await expect(row.locator(".role").first()).toHaveText(/Admin/);
    expect((await control<{ kind: string }[]>(request, "GET", `/teams/audit?ws=${w.id}`)).filter((e) => e.kind === "member.role_changed")).toHaveLength(1);

    // Plan and seats, the owner's
    await go(page, `#/ws/${w.id}/plan`);
    await expect(page.getByText(/5 seats, \d+ used/)).toBeVisible();
  });

  test("the audit log checks its heads' signatures; once Hersir Cloud changes an event, the check fails", async ({ page, request }) => {
    const name = `Audit ${tag()}`;
    const w = await workspace(request, { name });
    for (const who of ["cem", "dee"]) await control(request, "POST", `/teams/invite?${q({ ws: w.id, email: `${who}-${tag()}@example.com`, role: "viewer" })}`);

    await page.goto(`/#/ws/${w.id}/audit`);
    await expect(page.locator("tr[data-seq]")).toHaveCount(3);
    const foot = page.locator(".tablefoot");
    await expect(foot).toContainText(/3 events, checked up to/);
    await expect(page.locator(".tm-audit-failed")).toHaveCount(0);

    await control(request, "POST", `/teams/tamper?${q({ ws: w.id, seq: "2" })}`);
    await go(page, `#/ws/${w.id}/members`);
    await go(page, `#/ws/${w.id}/audit`);
    await expect(page.locator(".tm-audit-failed")).toContainText(`${name}'s audit log changed after this browser saw it on`);
    await expect(foot).toContainText("The check failed on");
  });

  test("an invite link /invite#t=… joins once, then opens the workspace; the token leaves the address", async ({ page, request }) => {
    const { email } = await me(request);
    const name = `Invited ${tag()}`;
    const w = await workspace(request, { name, owner: `boss-${tag()}@example.com` });
    const invite = await control<{ id: string; token: string; link: string }>(request, "POST", `/teams/invite?${q({ ws: w.id, email, role: "member" })}`);
    expect(invite.link).toBe(`/invite#t=${invite.token}`);

    await page.goto(invite.link);
    await expect(page.getByRole("heading", { name: "Join the workspace?" })).toBeVisible();
    expect(page.url()).not.toContain(invite.token);
    await page.getByRole("button", { name: "Join" }).click();
    await expect(page.getByRole("heading", { name: `You're in ${name}` })).toBeVisible();
    await page.getByRole("button", { name: `Open ${name}` }).click();
    await expect(page).toHaveURL(new RegExp(`#/ws/${w.id}$`));
    await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
    const used = await control<{ id: string; state: string }[]>(request, "GET", `/teams/invites?ws=${w.id}`);
    expect(used.find((i) => i.id === invite.id)?.state).toBe("used");

    // the link again: it opens the workspace, and nobody joins twice
    await page.goto(invite.link);
    await page.getByRole("button", { name: "Join" }).click();
    await expect(page.getByRole("heading", { name: `You're in ${name}` })).toBeVisible();
    const accepted = (await control<{ kind: string }[]>(request, "GET", `/teams/audit?ws=${w.id}`)).filter((e) => e.kind === "invite.accepted");
    expect(accepted).toHaveLength(1);
  });
});
