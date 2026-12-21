// HT-176: browser mode's Use from other devices has no pairing. Its devices are the account's devices, as GET /devices
// lists them (with online), Remove from account takes one off the list, the switch is on by default, and a computer
// signed out of Hersir Cloud keeps the switch on and says so. Nothing answers the pairing commands any more.
// The module reads the address once, when it loads, so each test loads it again for its own.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RemoteStatus } from "../types";

const h = vi.hoisted(() => ({ emitted: [] as [string, unknown][] }));
vi.mock("@tauri-apps/api/event", () => ({ emit: (name: string, payload: unknown) => { h.emitted.push([name, payload]); return Promise.resolve(); } }));

/** mockRemote.ts as browser mode loads it with `search` in the address. */
async function load(search: string) {
  vi.resetModules();
  vi.stubGlobal("location", { search });
  return await import("./mockRemote");
}
const changes = () => h.emitted.filter(([n]) => n === "remote-changed").map(([, p]) => p as RemoteStatus);
const lastChange = () => changes().at(-1)!;

beforeEach(() => { h.emitted.length = 0; vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

describe("browser mode's Use from other devices: the account's devices, no pairing (HT-176)", () => {
  it("the status as the backend serialises it: no pairing and no request, each device with online", async () => {
    const { remoteAnswer } = await load("?remote=host");
    const s = await remoteAnswer("remote_status", {}) as RemoteStatus;
    expect(Object.keys(s).sort()).toEqual(["devices", "keepAwake", "on", "plan", "problem", "signedIn"]);
    expect(s.devices.map((d) => d.name)).toEqual(["MacBook", "iPhone (Safari)", "Laptop"]);
    for (const d of s.devices) {
      expect(Object.keys(d).sort()).toEqual(["connected", "id", "kind", "lastSeenAt", "name", "online", "pairedAt", "push", "scope"]);
    }
    // Laptop is on (in presence) without a session to this computer
    expect(s.devices.find((d) => d.name === "Laptop")).toMatchObject({ online: true, connected: false });
  });

  it("on by default: without ?remote= the switch is on, with no other devices and no problem", async () => {
    const { remoteAnswer } = await load("");
    expect(await remoteAnswer("remote_status", {})).toMatchObject({ on: true, signedIn: true, devices: [], problem: null });
  });

  it("the switch still turns it off, and on again", async () => {
    const { remoteAnswer } = await load("?remote=host");
    expect(await remoteAnswer("remote_set", { s: { on: false } })).toMatchObject({ on: false });
    expect(lastChange().on).toBe(false);
    expect(lastChange().devices.every((d) => !d.connected)).toBe(true);
    expect(await remoteAnswer("remote_set", { s: { on: true } })).toMatchObject({ on: true });
  });

  it("Remove from account takes the device off the list, in remote-changed too", async () => {
    const { remoteAnswer } = await load("?remote=host");
    const after = await remoteAnswer("remote_remove_device", { id: "d-iphone" }) as RemoteStatus;
    expect(after.devices.map((d) => d.name)).toEqual(["MacBook", "Laptop"]);
    expect(lastChange().devices.map((d) => d.id)).not.toContain("d-iphone");
  });

  it("signed out of Hersir Cloud: the switch stays on, the problem says signed_out, and turning it on asks to sign in", async () => {
    const { remoteAnswer } = await load("?remote=signed-out");
    const s = await remoteAnswer("remote_status", {}) as RemoteStatus;
    expect(s).toMatchObject({ on: true, signedIn: false, problem: { kind: "signed_out" } });
    await expect(remoteAnswer("remote_set", { s: { on: true } })).rejects.toBe(s.problem!.message);
  });

  it("the pairing commands are gone: none of them has an answer, and nothing sends remote-pairing", async () => {
    const { remoteAnswer } = await load("?remote=host");
    for (const cmd of ["remote_pair_start", "remote_pair_answer", "remote_pair_cancel", "remote_pair_request_answer", "host_pair"]) {
      expect(remoteAnswer(cmd, {}), cmd).toBeUndefined();
    }
    vi.advanceTimersByTime(10_000);
    expect(h.emitted.map(([n]) => n)).not.toContain("remote-pairing");
  });

  it("a computer the account doesn't list is never connected to: Check again says it isn't signed in to the account", async () => {
    const { remoteAnswer } = await load("?remote=device");
    await expect(remoteAnswer("host_check_again", { hostId: "not-a-computer-of-the-account" }))
      .rejects.toBe("That computer isn't signed in to your Hersir Cloud account.");
  });
});
