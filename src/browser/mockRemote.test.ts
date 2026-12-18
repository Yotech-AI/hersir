// GA-384 QA: browser mode's Add a device sends what the host sends. A device that joins comes in remote-changed, the
// status with the pairing again (`joined` set), never in remote-pairing, which nothing in the backend sends; with
// `&pairing=mismatch` in the address the pairing ends with the backend's sentence for a code that doesn't match instead.
// The module reads the address once, when it loads, so each test loads it again for its own.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Pairing, RemoteStatus } from "../types";

const h = vi.hoisted(() => ({ emitted: [] as [string, unknown][] }));
vi.mock("@tauri-apps/api/event", () => ({ emit: (name: string, payload: unknown) => { h.emitted.push([name, payload]); return Promise.resolve(); } }));

/** mockRemote.ts as browser mode loads it with `search` in the address. */
async function load(search: string) {
  vi.resetModules();
  vi.stubGlobal("location", { search });
  return (await import("./mockRemote")).remoteAnswer;
}
const changes = () => h.emitted.filter(([n]) => n === "remote-changed").map(([, p]) => p as RemoteStatus);
const lastChange = () => changes().at(-1)!;

beforeEach(() => { h.emitted.length = 0; vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

describe("browser mode's Add a device sends the join as the host does: remote-changed with the pairing (GA-384)", () => {
  it("the code, then iPhone (Safari) joining after 4 seconds, each in remote-changed's status, by the same pairingId", async () => {
    const answer = await load("?remote=host");
    const p = await answer("remote_pair_start", {}) as Pairing;
    expect(p).toMatchObject({ joined: null, problem: null });
    expect(lastChange().pairing).toEqual(p);
    // the status as the backend serialises it: every field there, pairing and HT-148's request included
    expect(Object.keys(lastChange()).sort()).toEqual(["devices", "keepAwake", "on", "pairing", "plan", "problem", "request", "signedIn"]);
    vi.advanceTimersByTime(3999);
    expect(lastChange().pairing!.joined).toBeNull();
    vi.advanceTimersByTime(1);
    expect(lastChange().pairing).toEqual({ ...p, joined: { deviceId: expect.stringMatching(/^d-/), name: "iPhone (Safari)", kind: "web" }, problem: null });
    expect((await answer("remote_status", {}) as RemoteStatus).pairing!.joined!.name).toBe("iPhone (Safari)");
    // nothing sends remote-pairing, here either
    expect(h.emitted.map(([n]) => n)).not.toContain("remote-pairing");
    // Add: the device is listed, and the pairing is over
    const after = await answer("remote_pair_answer", { pairingId: p.pairingId, add: true, scope: "full" }) as RemoteStatus;
    expect(after.pairing).toBeNull();
    expect(after.devices.map((d) => [d.name, d.scope, d.connected])).toContainEqual(["iPhone (Safari)", "full", true]);
    expect(lastChange().pairing).toBeNull();
  });

  it("&pairing=mismatch: after 4 seconds the pairing ends with the backend's sentence for a code that doesn't match", async () => {
    const answer = await load("?remote=host&pairing=mismatch");
    const p = await answer("remote_pair_start", {}) as Pairing;
    vi.advanceTimersByTime(4000);
    expect(lastChange().pairing).toEqual({ ...p, joined: null, problem: "A device joined with a code that doesn't match. Show a new code and try again." });
    expect(h.emitted.map(([n]) => n)).not.toContain("remote-pairing");
  });

  it("Cancel ends the pairing: remote-changed without it, and no join comes later", async () => {
    const answer = await load("?remote=host");
    const p = await answer("remote_pair_start", {}) as Pairing;
    await answer("remote_pair_cancel", { pairingId: p.pairingId });
    expect(lastChange().pairing).toBeNull();
    const before = h.emitted.length;
    vi.advanceTimersByTime(5000);
    expect(h.emitted).toHaveLength(before);
  });
});
