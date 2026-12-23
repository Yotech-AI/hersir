// HT-186 QA: Hersir Cloud's events on the account's channel as the web app hears them (teams/store.ts). Stripe's webhook sets
// a plan up to a minute after Checkout sent the person back, and every member's account then hears `workspaces.changed {}` and
// `entitlement.changed {}` (PROTOCOL.md, *The plan and seats*): the first reads the workspaces again, the second the plan
// pages (`usePlanEpoch`), and leaves the workspaces alone.
import { beforeEach, describe, expect, it, vi } from "vitest";

let reads = 0;
let seats = 0;
/** What the store's hooks read, as React would, each time the store says something changed. */
let snapshot: (() => unknown) | null = null;
let told = 0;
vi.mock("react", async (orig) => ({ ...(await orig<Record<string, unknown>>()),
  useSyncExternalStore: (subscribe: (f: () => void) => () => void, get: () => unknown) => { subscribe(() => { told++; }); snapshot = get; return get(); } }));
vi.stubGlobal("location", { hash: "#/ws/w1/plan" });
vi.stubGlobal("fetch", () => {
  reads++;
  return Promise.resolve(new Response(JSON.stringify([{ id: "w1", name: "Yotech", role: "owner", member_id: "m1", status: "active", seats }])));
});

const { startTeams, teamsEvent, usePlanEpoch, useWorkspaces } = await import("./store");
const device = { deviceId: "d-1", token: "tok", server: "https://cloud.test", box: {} as never, hosts: [] };

beforeEach(async () => {
  seats = 0;
  startTeams(device);
  await vi.waitFor(() => expect(useWorkspaces().list).not.toBeNull());
  reads = 0;
  told = 0;
});

describe("the plan comes on after Checkout", () => {
  it("workspaces.changed reads the workspaces again: no plan becomes active", async () => {
    await vi.waitFor(() => expect(useWorkspaces().list![0]!.status).toBe("none"));
    seats = 3;
    teamsEvent("workspaces.changed", {});
    await vi.waitFor(() => expect(useWorkspaces().list![0]).toMatchObject({ status: "active", seats: 3 }));
    expect(reads).toBe(1);
  });

  it("entitlement.changed has the plan pages read again, not the workspaces", () => {
    const before = usePlanEpoch();
    const epoch = snapshot!;
    teamsEvent("entitlement.changed", {});
    expect(epoch()).toBe(before + 1);
    expect(told).toBeGreaterThan(0);
    expect(reads).toBe(0);
  });
});
