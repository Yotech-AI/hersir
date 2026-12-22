// HT-178: signed in means connected. What pair.ts keeps once pairing went: the account's computers as Hersir Cloud lists
// them (`GET /devices`, answered here by a stand-in fetch), the sentences the app shows for them word for word, and the
// client's `sync`, which starts and ends the sessions from that same list. The list and the connection read one source,
// so a computer listed as on is never refused as "isn't signed in to your account" (the screenshot of 21 Dec 2026).
import { afterEach, describe, expect, it } from "vitest";
import { b64, rand } from "./webcrypto.test-util";
import type { WebDevice, WebHost } from "./device";

// the web mode of vite.config.ts defines the app's version; vitest doesn't
(globalThis as unknown as { __APP_VERSION__: string }).__APP_VERSION__ = "0.31.0";
const pair = await import("./pair");
const { NO_COMPUTER, PAIRING_GONE, SIGNED_OUT_LINE, accountDevices, computers, directoryProjects, hostOf, isComputer } = pair;
const { Client, NOT_LISTED, signedOutHost } = await import("./client");
const { generateBoxKeys } = await import("./noise");
import pairSource from "./pair.ts?raw";
import mainSource from "./main.ts?raw";

const SERVER = "https://cloud.example";
const g = globalThis as unknown as { fetch: typeof fetch };
const realFetch = g.fetch;
let calls: { method: string; url: string; auth: string | null }[] = [];

/** Hersir Cloud's `GET /devices`, as `list`; anything else 404. */
function listing(list: unknown, status = 200) {
  calls = [];
  g.fetch = (async (url: string, init: RequestInit) => {
    const headers = (init.headers ?? {}) as Record<string, string>;
    calls.push({ method: init.method ?? "GET", url, auth: headers.Authorization ?? null });
    if (url === `${SERVER}/api/v1/devices`) return new Response(JSON.stringify(list), { status });
    return new Response(JSON.stringify({ message: "No such route." }), { status: 404 });
  }) as typeof fetch;
}
afterEach(() => { g.fetch = realFetch; });

const BROWSER = "0193a5b0-7c1e-7d2a-9f00-00000000d001";
async function browser(hosts: WebHost[] = []): Promise<WebDevice> {
  return { deviceId: BROWSER, token: "device-token", server: SERVER, box: await generateBoxKeys(), hosts, name: "Chrome on Linux", expiresAt: 0 };
}

const key = () => b64(rand(32));
/** One of the account's devices as Hersir Cloud lists it (snake_case, its keys as base64). */
const listed = (id: string, name: string, more: Record<string, unknown> = {}) => ({
  id, name, kind: "desktop", platform: "linux", app_version: "0.31.0", remote_on: true, online: true, last_seen_at: 1_766_300_000_000,
  this: false, box_pub: key(), sign_pub: key(), revoked_at: null, ...more,
});

describe("the words, word for word (the card's)", () => {
  it("an old pairing link, no computer yet, and a computer signed out", () => {
    expect(PAIRING_GONE).toBe("Pairing isn't needed any more. You're connected once you're signed in.");
    expect(NO_COMPUTER).toBe("Sign in to Hersir on your computer with the same account. It shows up here by itself.");
    expect(SIGNED_OUT_LINE).toBe("Signed out. Sign in on that computer.");
    expect(signedOutHost("MacBook")).toBe("MacBook is signed out. Sign in on that computer.");
  });
});

describe("computers: the account's computers from GET /devices", () => {
  it("asks Hersir Cloud with this browser's token, and keeps only computers that aren't this browser", async () => {
    const d = await browser();
    listing([
      listed("PC-ID", "Linux PC"), listed(BROWSER, "Chrome on Linux", { kind: "web" }), listed("phone", "iPhone", { kind: "web" }),
      listed("mac-id", "MacBook", { online: false }),
    ]);
    const list = await computers(d);
    expect(calls).toEqual([{ method: "GET", url: `${SERVER}/api/v1/devices`, auth: "Bearer device-token" }]);
    expect(list.map((c) => c.name)).toEqual(["Linux PC", "MacBook"]);
    // ids in lowercase, as the sessions' channels have them
    expect(list[0].id).toBe("pc-id");
    expect(isComputer({ kind: "desktop" })).toBe(true);
    expect(isComputer({ kind: "web" })).toBe(false);
  });

  it("each with its keys (32 bytes), online, Use from other devices and when it was last seen", async () => {
    const box = rand(32);
    const sign = rand(32);
    listing([listed("pc", "Linux PC", { box_pub: b64(box), sign_pub: b64(sign), online: true, remote_on: true, last_seen_at: 1_766_300_100_000 })]);
    const [pc] = await computers(await browser());
    expect(pc).toEqual({
      id: "pc", name: "Linux PC", online: true, remoteOn: true, lastSeenAt: 1_766_300_100_000, boxPub: box, signPub: sign, signedOut: false,
    });
  });

  it("online ones first, then by name; the signed-out ones last", async () => {
    listing([
      listed("z", "Zed", { online: false }), listed("m", "MacBook", { online: false }), listed("s", "Studio", { revoked_at: 1_766_300_000_000 }),
      listed("p", "PC"), listed("a", "Air"),
    ]);
    expect((await computers(await browser())).map((c) => c.name)).toEqual(["Air", "PC", "MacBook", "Zed", "Studio"]);
  });

  it("removed or signed out on the account (revoked_at), or without keys there: signed out, never online", async () => {
    listing([
      listed("gone", "Old PC", { revoked_at: 1_766_300_000_000, online: true }),
      listed("nokey", "Mini", { box_pub: "", sign_pub: "" }),
      listed("short", "Studio", { box_pub: b64(rand(16)) }),
    ]);
    const list = await computers(await browser());
    expect(list.map((c) => [c.name, c.signedOut, c.online])).toEqual([["Mini", true, false], ["Old PC", true, false], ["Studio", true, false]]);
  });

  it("Use from other devices off (remote_on false) stays listed, with remoteOn false", async () => {
    listing([listed("pc", "PC", { remote_on: false })]);
    expect((await computers(await browser()))[0]).toMatchObject({ remoteOn: false, online: true, signedOut: false });
  });

  it("no computer on the account: none; a list that isn't one: none", async () => {
    listing([listed(BROWSER, "Chrome on Linux", { kind: "web" })]);
    expect(await computers(await browser())).toEqual([]);
    listing({ data: [] });
    expect(await accountDevices(await browser())).toEqual([]);
  });

  it("a 401 comes back as Hersir Cloud's refusal (main.ts signs in again), and no network as its own sentence", async () => {
    listing({ error: "signed_out", message: "Sign in again." }, 401);
    await expect(computers(await browser())).rejects.toMatchObject({ status: 401, code: "signed_out" });
    g.fetch = (async () => { throw new TypeError("Failed to fetch"); }) as typeof fetch;
    await expect(computers(await browser())).rejects.toMatchObject({ status: 0, message: "Hersir Cloud can't be reached. Check this phone's connection." });
  });
});

describe("hostOf: a computer as this browser keeps it", () => {
  it("its keys and state as listed now, and its projects and first time from what was kept", async () => {
    const box = rand(32);
    listing([listed("pc", "Linux PC", { box_pub: b64(box), online: false, last_seen_at: 1_766_300_000_000 })]);
    const [c] = await computers(await browser());
    const projects = [{ id: "p1", key: "KADE", name: "Kade portal", color: null, repoUrl: null }];
    const kept: WebHost = { hostId: "pc", name: "PC", boxPub: rand(32), pairedAt: 1_700_000_000_000, projects };
    expect(hostOf(c, kept)).toMatchObject({
      hostId: "pc", name: "Linux PC", boxPub: box, pairedAt: 1_700_000_000_000, online: false, remoteOn: true, lastSeenAt: 1_766_300_000_000,
      signedOut: false, projects,
    });
    // a computer this browser didn't know: no projects yet
    expect(hostOf(c, null).projects).toBeUndefined();
  });

  it("one signed out keeps an empty key, so nothing can start a session with it", async () => {
    listing([listed("pc", "PC", { box_pub: "" })]);
    const [c] = await computers(await browser());
    expect(hostOf(c).boxPub).toHaveLength(0);
    expect(hostOf(c).signedOut).toBe(true);
  });
});

describe("directoryProjects: a computer's projects from its remote_directory answer", () => {
  it("the fields the lists show; a project without id or name is left out; not a directory: null", () => {
    expect(directoryProjects({ projects: [
      { id: "p1", key: "KADE", name: "Kade portal", color: "#f80", repoUrl: "https://example.com/kade.git", extra: 1 },
      { id: "p2", name: "Notes" }, { key: "X" }, null,
    ] })).toEqual([
      { id: "p1", key: "KADE", name: "Kade portal", color: "#f80", repoUrl: "https://example.com/kade.git" },
      { id: "p2", key: "", name: "Notes", color: null, repoUrl: null },
    ]);
    expect(directoryProjects({})).toBeNull();
    expect(directoryProjects(null)).toBeNull();
  });
});

describe("Client.sync: the sessions follow the same list", () => {
  const host = (id: string, name: string, more: Partial<WebHost> = {}): WebHost => ({ hostId: id, name, boxPub: rand(32), pairedAt: 1, ...more });

  it("as listed: on is Connecting… (a session starts), asleep is offline, Use from other devices off is remote_off, signed out says so", async () => {
    const c = new Client(await browser());
    c.sync([
      host("pc", "Linux PC", { online: true }), host("mac", "MacBook", { online: false }), host("mini", "Mini", { online: true, remoteOn: false }),
      host("old", "Old PC", { signedOut: true, boxPub: new Uint8Array(0) }),
    ]);
    expect(c.hosts().map((h) => [h.name, h.state, h.message])).toEqual([
      ["Linux PC", "connecting", null], ["MacBook", "offline", "MacBook is offline."], ["Mini", "remote_off", "Remote use is off on Mini."],
      ["Old PC", "signed_out", "Old PC is signed out. Sign in on that computer."],
    ]);
    c.close();
  });

  it("a computer listed as on is never refused as not on the account; one signed out is refused with its own sentence, never tried", async () => {
    const c = new Client(await browser());
    c.sync([host("pc", "Linux PC", { online: true }), host("old", "Old PC", { signedOut: true, boxPub: new Uint8Array(0) })]);
    // nothing listed: the one refusal that names the account
    await expect(c.call("nobody", "chat_list")).rejects.toThrow(NOT_LISTED);
    await expect(c.call("old", "chat_list")).rejects.toThrow("Old PC is signed out. Sign in on that computer.");
    await expect(c.connect("old")).rejects.toThrow("Old PC is signed out. Sign in on that computer.");
    expect(c.hosts().find((h) => h.id === "old")?.state).toBe("signed_out");
    // the computer listed as on is the client's: it is never NOT_LISTED
    expect(c.hosts().some((h) => h.id === "pc")).toBe(true);
    c.close();
  });

  it("one added to the account shows up, one gone goes (its calls get NOT_LISTED), and a name that changed follows", async () => {
    const c = new Client(await browser());
    let moved = 0;
    c.onChange(() => { moved++; });
    const pc = host("PC", "Linux PC", { online: false });
    c.sync([pc]);
    expect(c.hosts().map((h) => h.id)).toEqual(["pc"]);
    c.sync([{ ...pc, name: "linux pc" }, host("mac", "MacBook", { online: false })]);
    expect(c.hosts().map((h) => h.name)).toEqual(["linux pc", "MacBook"]);
    c.sync([host("mac", "MacBook", { online: false })]);
    expect(c.hosts().map((h) => h.id)).toEqual(["mac"]);
    await expect(c.call("pc", "chat_list")).rejects.toThrow(NOT_LISTED);
    expect(moved).toBeGreaterThanOrEqual(3);
    c.close();
  });

  it("a computer that signs in again (new keys) or out starts again; signed out and back, it is tried again", async () => {
    const c = new Client(await browser());
    const pc = host("pc", "PC", { online: false });
    c.sync([pc]);
    c.sync([{ ...pc, signedOut: true, boxPub: new Uint8Array(0) }]);
    expect(c.hosts()[0].state).toBe("signed_out");
    c.sync([{ ...pc, boxPub: rand(32), online: false }]);
    expect(c.hosts()[0].state).toBe("offline");
    c.close();
  });
});

describe("nothing of pairing is left", () => {
  it("pair.ts asks Hersir Cloud nothing about pairings, and has no pairing request, code or numbers", () => {
    expect(pairSource).not.toMatch(/\/pairings|pairingNumbers|askComputer|PairRequest|notListed|confirmation/);
    expect(Object.keys(pair).sort()).toEqual([
      "CloudError", "NO_COMPUTER", "PAIRING_GONE", "SIGNED_OUT_LINE", "accountDevices", "cloud", "computers", "directoryProjects", "hostOf",
      "isComputer", "signedOut",
    ]);
  });

  it("main.ts takes an old /pair link out of the address without reading its part after #, and says PAIRING_GONE", () => {
    const branch = mainSource.slice(mainSource.indexOf('} else if (path === "/pair") {'), mainSource.indexOf('} else if (path === "/callback") {'));
    expect(branch).toContain("oldPairLink = true;");
    expect(branch).toContain('history.replaceState(null, "", "/#/chat");');
    expect(branch).not.toMatch(/location\.hash|URLSearchParams/);
    expect(mainSource).toContain("useState<string | null>(oldPairLink ? PAIRING_GONE : null)");
    expect(mainSource).not.toMatch(/from "\.\/pairing"|\/pair\/start|pairingNumbers/);
  });
});
