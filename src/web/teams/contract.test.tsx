// HT-186 QA: what app.hersir.dev reads from Hersir Cloud's Teams calls and says about it, as hersir-cloud's PROTOCOL.md
// has them (*Workspaces*, *Billing*, *The entitlement*): a workspace's plan states (`active` with 0 seats is no plan yet),
// an invite's `created_at` and sender, the audit page's `device` object, a cut log's checkpoint, the refusals' codes and
// sentences, the entitlement's own and Team plan, and the addresses Stripe sends the tab back to. The answers here are the
// real server's shapes; the pages render to markup (react-dom/server), so what they load is a stand-in (`loads`).
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import server from "./audit.server.json";

/** What the page's `useLoad`s give, in their order. */
let loads: unknown[] = [];
vi.mock("./store", async (orig) => ({ ...(await orig<Record<string, unknown>>()),
  useMembersEpoch: () => 0, usePlanEpoch: () => 0, useWorkspaces: () => ({ list: [], error: null }),
  useLoad: () => ({ data: loads.length ? loads.shift() : null, error: null, again: () => {}, loading: false }) }));
vi.mock("@tauri-apps/api/event", () => ({ emit: () => Promise.resolve(), listen: () => Promise.resolve(() => {}) }));
vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });

const api = await import("./api");
const { stripeReturn, webPlace } = await import("./route");
const { onOf, whatOf } = await import("./AuditLog");
const { WorkspacePage } = await import("./Workspace");
const { seatsLine } = await import("./Members");
const { planState } = await import("./Account");
const words = await import("./words");
type AuditEvent = import("./api").AuditEvent;
type Workspace = import("./api").Workspace;

const device = { deviceId: "d-1", token: "tok", server: "https://cloud.test", box: {} as never, hosts: [] };
let calls: { method: string; path: string; body: unknown }[] = [];
let answer: { status: number; body: unknown } = { status: 200, body: null };
beforeEach(() => {
  calls = [];
  loads = [];
  vi.stubGlobal("fetch", (url: string, init?: RequestInit) => {
    calls.push({ method: init?.method ?? "GET", path: url.replace("https://cloud.test/api/v1", ""), body: init?.body ? JSON.parse(String(init.body)) : undefined });
    return Promise.resolve(new Response(answer.body === null ? "" : JSON.stringify(answer.body), { status: answer.status }));
  });
});
const answers = (body: unknown, status = 200) => { answer = { status, body }; };
const raw = (o: Record<string, unknown> = {}) => ({ id: "w1", name: "Yotech", role: "owner", member_id: "m1", seats: 3, status: "active", ...o });

describe("a workspace's plan (GET /workspaces)", () => {
  it.each([
    ["active", 0, "none"], ["active", 3, "active"], ["read_only", 0, "read_only"], ["lapsed", 0, "lapsed"],
  ])("%s with %i seats is %s", async (status, seats, shown) => {
    answers([raw({ status, seats })]);
    expect(await api.workspaces(device)).toEqual([{ id: "w1", name: "Yotech", role: "owner", memberId: "m1", seats, status: shown }]);
  });

  it("the members' foot says so: no plan yet, its seats, or that the plan ended", () => {
    const w = (o: Record<string, unknown>) => api.toWorkspace(raw(o))!;
    expect(seatsLine(w({ seats: 0 }), [])).toContain("No plan yet");
    expect(seatsLine(w({}), [])).toBe("0 of 3 seats used · 0 of 10 free viewers · Hersir Team");
    for (const status of ["read_only", "lapsed"]) expect(seatsLine(w({ status, seats: 0 }), [])).toContain("Its plan ended");
  });
});

describe("Plan and seats", () => {
  afterEach(() => { vi.unstubAllGlobals(); vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} }); });
  /** The page of a workspace: `pastDue` as the entitlement tells it; `back` after Checkout. */
  function page(o: Record<string, unknown>, { pastDue = false, back = "" } = {}): string {
    vi.stubGlobal("location", { hash: `#/ws/w1/plan${back}` });
    loads = [[], pastDue];
    return renderToStaticMarkup(createElement(WorkspacePage, { d: device, w: api.toWorkspace(raw(o)) as Workspace, place: "plan" })).replace(/&#x27;/g, "'");
  }

  it("made, no plan yet: pick the seats and go on to payment", () => {
    const html = page({ seats: 0 });
    expect(html).toContain("Continue to payment");
    expect(html).not.toContain("Manage billing");
    expect(html).not.toContain("plan ended");
  });

  it("active: its seats and billing; a failed payment says so", () => {
    const html = page({});
    expect(html).toContain("3 seats, 0 used");
    expect(html).toContain("Manage billing");
    expect(html).not.toContain(words.paymentFailed);
    expect(page({}, { pastDue: true })).toContain(words.paymentFailed);
  });

  it("read_only: read-only for 60 days; lapsed: its shared projects are deleted there; both offer a plan", () => {
    const soon = page({ status: "read_only", seats: 0 });
    expect(soon).toContain(words.planEnded("Yotech"));
    expect(soon).toContain(words.PLAN_ENDED_TEXT);
    const late = page({ status: "lapsed", seats: 0 });
    expect(late).toContain(words.PLAN_OVER_TEXT);
    expect(late).not.toContain(words.PLAN_ENDED_TEXT);
    for (const html of [soon, late]) expect(html).toContain("Pick a plan");
  });

  it("back from Checkout: on already, or on within a minute; not after Checkout was left", () => {
    expect(page({}, { back: "?back=checkout" })).toContain(words.TEAM_ON("Yotech"));
    expect(page({ seats: 0 }, { back: "?back=checkout" })).toContain(words.PLAN_SOON);
    expect(page({ seats: 0 })).not.toContain(words.PLAN_SOON);
  });
});

describe("Stripe's return addresses", () => {
  it("/w/<id>/plan and /account open the plan pages; only a paid Checkout says so", () => {
    expect(stripeReturn("/w/0197-ab/plan", "?checkout=success&session_id=cs_test_1", true)).toBe("#/ws/0197-ab/plan?back=checkout");
    expect(stripeReturn("/w/0197-ab/plan", "?checkout=cancelled", true)).toBe("#/ws/0197-ab/plan");
    expect(stripeReturn("/w/0197-ab/plan", "", true), "the portal").toBe("#/ws/0197-ab/plan");
    expect(stripeReturn("/account", "?checkout=success&session_id=cs_test_1", true)).toBe("#/account/plan?back=checkout");
    expect(stripeReturn("/account", "?checkout=cancelled", false)).toBe("#/account/plan");
    expect(webPlace("#/ws/0197-ab/plan?back=checkout")).toEqual({ kind: "ws", id: "0197-ab", place: "plan", back: "checkout" });
    expect(webPlace("#/account/plan?back=checkout")).toEqual({ kind: "account", tab: "plan", back: "checkout" });
  });

  it("with Teams off a workspace's is the chat, and Hersir Personal's still works; no other address is one", () => {
    expect(stripeReturn("/w/0197-ab/plan", "?checkout=success", false)).toBe("#/chat");
    expect(stripeReturn("/account", "?checkout=success", false)).toBe("#/account/plan?back=checkout");
    for (const p of ["/", "/callback", "/invite", "/w/x", "/w/x/members", "/account/plan"]) expect(stripeReturn(p, "?checkout=success", true), p).toBeNull();
  });
});

describe("refusals keep Hersir Cloud's code and sentence", () => {
  const dead = "This invite does not work (any more). Ask for a new one.";
  it.each([
    [404, "not_found", dead, () => api.acceptInvite(device, "t")],
    [402, "plan_required", "Yotech has no free seat. Ask its owner to add one.", () => api.acceptInvite(device, "t")],
    [402, "plan_required", "Yotech's plan has ended.", () => api.sendInvite(device, "w1", "ana@example.com", "member")],
    [422, "invalid", "You are the last owner of Yotech. Make another member an owner before you leave.", () => api.leave(device, "w1", "m1")],
    [403, "code_required", "To do this in Yotech, enter the current code from your authenticator app.", () => api.setRole(device, "w1", "m2", "admin", "000000")],
    [403, "role", "Your role in Yotech can't do this.", () => api.audit(device, "w1")],
  ] as [number, string, string, () => Promise<unknown>][])("%i %s: %s", async (status, code, message, call) => {
    answers({ error: code, message }, status);
    await expect(call()).rejects.toMatchObject({ status, code, message });
  });
});

describe("invites, the entitlement and billing", () => {
  it("an invite that waits has when it was sent (created_at) and who sent it", async () => {
    answers([{ id: "i1", email: "ana@example.com", role: "member", expires_at: 2000, created_at: 1000, invited_by: { member_id: "m1", name: "Sam Bos" } },
      { id: "i2", email: "bo@example.com", role: "viewer", expires_at: 2000, created_at: 1000, invited_by: null }]);
    expect(await api.invites(device, "w1")).toEqual([
      { id: "i1", email: "ana@example.com", role: "member", expiresAt: 2000, createdAt: 1000, invitedBy: "Sam Bos" },
      { id: "i2", email: "bo@example.com", role: "viewer", expiresAt: 2000, createdAt: 1000, invitedBy: null },
    ]);
  });

  const entitled = (p: Record<string, unknown>) => answers({ payload: JSON.stringify({ valid_until: null, read_only_until: null, ...p }), signature: "s" });
  it("your own plan is Hersir Personal's; a seat's Team plan isn't one you pay for, until it ended", async () => {
    entitled({ plan: "personal", status: "active", valid_until: 5 });
    expect(await api.personal(device)).toEqual({ plan: "personal", status: "active", validUntil: 5, readOnlyUntil: null });
    entitled({ plan: "team", status: "active", valid_until: 5 });
    expect(await api.personal(device)).toMatchObject({ status: "none", validUntil: null });
    entitled({ plan: "team", status: "lapsed", valid_until: 5, read_only_until: 9 });
    expect(await api.personal(device)).toEqual({ plan: "team", status: "lapsed", validUntil: 5, readOnlyUntil: 9 });
  });

  it("Plan and billing says each state of it", () => {
    const p = { plan: "personal", validUntil: null, readOnlyUntil: null };
    const t = Date.UTC(2026, 11, 23, 12);
    expect(planState({ ...p, status: "none" }).text).toBe("No plan");
    expect(planState({ ...p, status: "active" })).toEqual({ kind: "ok", text: "Active" });
    expect(planState({ ...p, status: "active", validUntil: t }).text).toMatch(/^Cancelled · active until 23 Dec/);
    expect(planState({ ...p, status: "past_due" })).toEqual({ kind: "fail", text: "Payment failed" });
    expect(planState({ ...p, status: "lapsed", validUntil: t }).text).toMatch(/^Ended on 23 Dec/);
  });

  it("a workspace's failed payment is the Team entitlement's past_due, not Personal's", async () => {
    entitled({ plan: "team", status: "past_due" });
    expect(await api.teamPastDue(device)).toBe(true);
    entitled({ plan: "personal", status: "past_due" });
    expect(await api.teamPastDue(device)).toBe(false);
    entitled({ plan: "team", status: "active" });
    expect(await api.teamPastDue(device)).toBe(false);
  });

  it("Checkout and the portal send what the contract names, and open only a web address", async () => {
    answers({ url: "https://checkout.stripe.test/c/1" });
    expect(await api.checkout(device, { workspace_id: "w1", seats: 3, interval: "year" })).toBe("https://checkout.stripe.test/c/1");
    await api.portal(device, "w1");
    await api.portal(device);
    expect(calls).toEqual([
      { method: "POST", path: "/billing/checkout", body: { workspace_id: "w1", seats: 3, interval: "year" } },
      { method: "POST", path: "/billing/portal", body: { workspace_id: "w1" } },
      { method: "POST", path: "/billing/portal", body: undefined },
    ]);
    answers({ url: "javascript:alert(1)" });
    await expect(api.portal(device)).rejects.toThrow("Hersir Cloud didn't give Stripe's page.");
  });
});

describe("the audit log's answers and page", () => {
  it("a page has the events as sent, the latest head without a key, and the checkpoint of a cut log", async () => {
    answers({ events: server.events, head: { ...server.heads[0], key: "not read" }, checkpoint: { seq: 4, hash: "ab" } });
    const page = await api.audit(device, "w1", 10);
    expect(calls[0]!.path).toBe("/workspaces/w1/audit?limit=100&before=10");
    expect(page.events[0]!.device).toEqual({ device_id: server.events[0]!.device.device_id, name: "Sam's browser" });
    expect(page.head).toEqual(server.heads[0]);
    expect(page.checkpoint).toEqual({ seq: 4, hash: "ab" });
    answers({ events: [], head: null, checkpoint: null });
    expect(await api.audit(device, "w1")).toEqual({ events: [], head: null, checkpoint: null });
  });

  const names = new Map([["m1", "Sam Bos"], ["m2", "Ana Jansen"]]);
  const on = (kind: string, details: Record<string, unknown>, o: Partial<AuditEvent> = {}) =>
    onOf({ seq: 1, id: "e", at: 0, member: { member_id: "m1", name: "Sam Bos" }, device: null, kind, target_type: null, target_id: null, details, hash: "", ...o },
      (id) => names.get(id) ?? null);

  it("says who and what an event was on, by the members' names", () => {
    expect(on("member.role_changed", { from: "member", to: "admin" }, { target_id: "m2" })).toBe("Ana Jansen: Member to Admin");
    expect(on("member.removed", { reassign_to: "m1" }, { target_id: "gone" })).toBe("Someone who left · cards to Sam Bos");
    expect(on("claim.taken", { task: "KADE-4", member_id: "m1" })).toBe("KADE-4");
    expect(on("claim.expired", { task: "KADE-4", member_id: "m2" }, { member: null })).toBe("KADE-4 · Ana Jansen");
    expect(on("run.ended", { task: "KADE-4", agent: "Backend Agent" })).toBe("KADE-4 · Backend Agent");
    expect(on("invite.sent", { email: "ana@example.com", role: "member" })).toBe("ana@example.com · Member");
  });

  it("every event of the real server's log reads as a sentence, never as an object", () => {
    for (const e of server.events as AuditEvent[]) {
      expect(words.KIND_TEXT[e.kind], e.kind).toBeDefined();
      expect(`${whatOf(e)} ${onOf(e, (id) => names.get(id) ?? null)}`).not.toMatch(/undefined|\[object|null/);
    }
  });
});
