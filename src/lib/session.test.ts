// HT-150 QA (the fix round): lib/hosts.ts sends a new session (lib/session.ts) each time its epoch goes up: a host picked
// and reached, or the shown host reachable again after it slept or connected. Not when it goes offline, not for a pick the
// computer refuses, and not for a change that keeps the epoch. The PWA's reads ask again on it (lib/useData.ts), so a
// push's earlier chat, what waits and the CLIs are found once the computer answers. src/api.ts is faked: only the hosts.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Host, HostState } from "../types";

const h = vi.hoisted(() => ({ list: [] as unknown[], select: (_id: string): Promise<void> => Promise.resolve() }));
vi.mock("../api", () => ({
  hosts: () => Promise.resolve(h.list),
  hostSelect: (id: string) => h.select(id),
  onHostsChanged: () => Promise.resolve(() => {}),
  setHostRefusal: () => {},
}));

const { onNewSession, newSession } = await import("./session");
const hosts = await import("./hosts");

const host = (id: string, state: HostState): Host => ({ id, name: id === "pc" ? "PC" : "Mac", state, offlineSince: state === "offline" ? 1 : null, inbox: 0, projects: [], message: null });
const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

let heard = 0;
let stop: () => void = () => {};
beforeEach(() => {
  hosts.resetHosts();
  h.select = () => Promise.resolve();
  heard = 0;
  stop = onNewSession(() => { heard++; });
});
afterEach(() => { stop(); });

describe("HT-150: a new session with the shown computer", () => {
  it("newSession calls each listener; one that stopped is no longer called", () => {
    let other = 0;
    const off = onNewSession(() => { other++; });
    newSession();
    expect([heard, other]).toEqual([1, 1]);
    off();
    newSession();
    expect([heard, other]).toEqual([2, 1]);
  });

  it("a host picked and reached: once", async () => {
    h.list = [host("mac", "this"), host("pc", "connected")];
    hosts.putHosts(h.list as Host[]);
    expect(heard).toBe(0);
    await hosts.select("pc");
    await settle();
    expect(heard).toBe(1);
  });

  it("a pick the computer refuses: none", async () => {
    hosts.putHosts([host("mac", "this"), host("pc", "connected")]);
    h.select = () => Promise.reject(new Error("refused"));
    await hosts.select("pc");
    await settle();
    expect(heard).toBe(0);
  });

  it("the shown host goes asleep: none; it is reachable again: once, and only once", async () => {
    hosts.putHosts([host("mac", "this"), host("pc", "connected")]);
    await hosts.select("pc");
    await settle();
    heard = 0;
    hosts.putHosts([host("mac", "this"), host("pc", "offline")]);
    expect(heard).toBe(0);
    hosts.putHosts([host("mac", "this"), host("pc", "connecting")]);
    expect(heard).toBe(0);
    hosts.putHosts([host("mac", "this"), host("pc", "connected")]);
    expect(heard).toBe(1);
    // the same list again keeps the session
    hosts.putHosts([host("mac", "this"), host("pc", "connected")]);
    hosts.leaveBand();
    expect(heard).toBe(1);
  });

  it("another host than the one shown changes: none", async () => {
    hosts.putHosts([host("mac", "this"), host("pc", "connected"), host("nas", "offline")]);
    await hosts.select("pc");
    await settle();
    heard = 0;
    hosts.putHosts([host("mac", "this"), host("pc", "connected"), host("nas", "connected")]);
    expect(heard).toBe(0);
  });
});
