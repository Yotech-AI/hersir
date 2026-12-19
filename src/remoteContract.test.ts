// GA-328 QA: Hersir on your other computers, the contract and the window's workspace (research 5.8, Hersir's commands for
// the remote screens; GA-317's design, design/hersir-cloud.md, sheets B and C). src/types.ts holds 5.8's types word for
// word and src/api.ts sends each command by its 5.8 name with the argument names Tauri passes on; GA-325 builds the Rust
// side from the same words, so the commands are mocked here at Tauri's own invoke. Then the window's workspace
// (src/lib/hosts.ts) on those commands: which host a window starts on, host_select before the workspace is drawn again,
// ?hersir.host beside the route, the band of a host that went offline, and every command of a host that can't be reached
// refused at once with its sentence ("PC is offline."), never sent to Tauri and never queued.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import typesTs from "./types.ts?raw";
import apiTs from "./api.ts?raw";
import addComputerTsx from "./components/AddComputer.tsx?raw";
import hostOfflineTsx from "./components/HostOffline.tsx?raw";
import computersTsx from "./components/ComputersSettings.tsx?raw";
import hostChipTsx from "./components/HostChip.tsx?raw";
import useRemoteTs from "./lib/useRemote.ts?raw";
import hostsTs from "./lib/hosts.ts?raw";
import type { Host } from "./types";

const h = vi.hoisted(() => ({
  invoked: [] as [string, unknown][],
  /** Answers by command: a value, or a function of the arguments (a thrown or rejected one is Tauri's refusal). */
  answers: {} as Record<string, unknown>,
  heard: new Map<string, (m: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => {
    h.invoked.push([cmd, args]);
    const a = h.answers[cmd];
    try { return Promise.resolve(typeof a === "function" ? (a as (x: unknown) => unknown)(args) : a ?? null); }
    catch (e) { return Promise.reject(e); }
  },
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, f: (m: { payload: unknown }) => void) => { h.heard.set(name, f); return Promise.resolve(() => {}); },
}));

// the window's address: ?hersir.host sits beside the hash route (history.replaceState, no reload)
const loc = { pathname: "/", search: "", hash: "#/tasks" };
const replaced: string[] = [];
vi.stubGlobal("location", loc);
vi.stubGlobal("history", {
  state: null,
  replaceState(_s: unknown, _t: string, url: string) {
    replaced.push(url);
    const u = new URL(url, "http://x");
    loc.pathname = u.pathname; loc.search = u.search; loc.hash = u.hash;
  },
});

const api = await import("./api");
const hosts = await import("./lib/hosts");

const settle = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

// ---- 5.8's contract, as it is written there; RemoteStatus.pairing and Pairing.problem are beyond it (GA-384), and
// RemoteStatus.request (HT-148, always sent, null while no phone asks), as
// src-tauri/src/remote/mod.rs sends them ----
const CONTRACT = `
type RemoteScope = "full" | "board";
type RemoteDevice = { id: string; name: string; kind: "desktop" | "web"; scope: RemoteScope;
  connected: boolean; lastSeenAt: number | null; pairedAt: number; push: boolean };
type RemoteStatus = { on: boolean; keepAwake: boolean; signedIn: boolean; plan: boolean;
  devices: RemoteDevice[];
  problem: null | { kind: "signed_out" | "plan" | "offline" | "web_mismatch"; message: string };
  pairing: Pairing | null;                       // GA-384: the pairing this host offers now
  request: PairRequest | null };                 // HT-148: a signed-in phone's request this computer asks about now
type Pairing = { pairingId: string; qr: string; code: string; expiresAt: number;
  joined: null | { deviceId: string; name: string; kind: "desktop" | "web" };
  problem: string | null };                      // GA-384: why it ended, a sentence
type RemoteAction = { at: number; cmd: string; target: string | null };
type HostState = "this" | "connected" | "connecting" | "offline" | "remote_off" | "old_version" | "removed";
type Host = { id: string; name: string; state: HostState; offlineSince: number | null; inbox: number;
  projects: { id: string; key: string; name: string; color: string | null; repoUrl: string | null }[];
  message: string | null };
type RepoElsewhere = { hostId: string; hostName: string; hostState: HostState; offlineSince: number | null;
  projectId: string; key: string; name: string };`;

/** A type as words, without comments, `export` and the spacing. */
const squash = (s: string) => s.replace(/\/\/.*$/gm, "").replace(/^export /gm, "").replace(/\s+/g, " ").replace(/\s*([{};:|,()[\]])\s*/g, "$1").trim();
const typeText = (src: string, name: string) => {
  const at = src.search(new RegExp(`^(export )?type ${name} =`, "m"));
  if (at < 0) throw new Error(`no type ${name}`);
  let depth = 0;
  for (let i = at; i < src.length; i++) {
    const c = src[i];
    if (c === "{") depth++;
    else if (c === "}") depth--;
    else if (c === ";" && depth === 0) return squash(src.slice(at, i + 1));
  }
  throw new Error(`type ${name} doesn't end`);
};
/** types.ts names a host's project HostProject; 5.8 writes it out in Host. Written out here the same way. */
const inlined = (name: string) => {
  const project = typeText(typesTs, "HostProject").replace(/^type HostProject ?=/, "").replace(/;$/, "");
  return typeText(typesTs, name).replace(/HostProject\[\]/g, `${project}[]`);
};

describe("the types (src/types.ts) are 5.8's, word for word", () => {
  for (const name of ["RemoteScope", "RemoteDevice", "RemoteStatus", "Pairing", "RemoteAction", "HostState", "Host", "RepoElsewhere"])
    it(name, () => { expect(inlined(name)).toBe(typeText(CONTRACT, name)); });
});

// GA-384: RemoteStatus and Pairing as the backend serialises them (src-tauri/src/remote/mod.rs, serde's camelCase): each
// field by its name, null where the backend's is an Option (none skips a None, so each is always there), and no more. The
// window's RemoteStatus lacked `pairing`, so Add a device never read the joined device the status carried.
// node:fs comes in through a computed specifier: the build type-checks tests without Node's types.
const nodeFs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const modRs: string = nodeFs.readFileSync(new URL("../src-tauri/src/remote/mod.rs", import.meta.url), "utf8");
const camel = (s: string) => s.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
/** A struct of mod.rs as the window gets it: each field's serde name, and whether it is an Option. */
const rustFields = (name: string): [string, boolean][] => {
  const m = new RegExp(`((?:#\\[[^\\n]*\\]\\n)*)pub struct ${name} \\{\\n([\\s\\S]*?)\\n\\}`).exec(modRs);
  if (!m) throw new Error(`mod.rs has no struct ${name}`);
  expect(m[1], `${name} is serialised camelCase`).toContain("#[serde(rename_all = \"camelCase\")]");
  expect(m[2], `${name} has no field of its own serde names or skips`).not.toContain("#[serde");
  return [...m[2].matchAll(/^\s*pub (\w+): (.+),\s*$/gm)].map(([, f, t]) => [camel(f), t.startsWith("Option<")]);
};
/** `s` split at `sep` outside braces, brackets and parentheses. */
const topSplit = (s: string, sep: string) => {
  const out: string[] = [];
  let depth = 0, from = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if ("{[(".includes(c)) depth++;
    else if ("}])".includes(c)) depth--;
    else if (c === sep && depth === 0) { out.push(s.slice(from, i)); from = i + 1; }
  }
  return [...out, s.slice(from)].filter(Boolean);
};
/** An object type's fields, from its squashed words (`{a:x;b:y|null}`): each name and its type. */
const objFields = (obj: string): [string, string][] => topSplit(obj.slice(1, -1), ";").map((f) => [f.slice(0, f.indexOf(":")), f.slice(f.indexOf(":") + 1)]);
const nullable = (t: string) => topSplit(t, "|").includes("null");
/** A type of src/types.ts as its squashed words, without `type X =`. */
const tsType = (name: string) => typeText(typesTs, name).replace(/^type \w+ ?=/, "").replace(/;$/, "");
const tsFields = (obj: string): [string, boolean][] => objFields(obj).map(([n, t]) => [n, nullable(t)]);
/** The object in a field's type (`null|{…}`). */
const inner = (t: string) => topSplit(t, "|").find((x) => x.startsWith("{"))!;

describe("RemoteStatus and Pairing (src/types.ts) are as src-tauri/src/remote/mod.rs sends them (GA-384)", () => {
  it("RemoteStatus: each field by its serde name, problem and pairing null when unset", () => {
    expect(tsFields(tsType("RemoteStatus"))).toEqual(rustFields("RemoteStatus"));
    expect(Object.fromEntries(objFields(tsType("RemoteStatus"))).pairing).toBe("Pairing|null");
    expect(rustFields("RemoteStatus")).toContainEqual(["pairing", true]);
    expect(tsFields(inner(Object.fromEntries(objFields(tsType("RemoteStatus"))).problem))).toEqual(rustFields("Problem"));
  });
  it("Pairing: each field by its serde name, joined and problem null when unset, problem a sentence", () => {
    expect(tsFields(tsType("Pairing"))).toEqual(rustFields("Pairing"));
    const fields = Object.fromEntries(objFields(tsType("Pairing")));
    expect(fields.problem).toBe("string|null");
    expect(modRs).toMatch(/pub struct Pairing \{[^}]*pub problem: Option<String>,/);
    expect(tsFields(inner(fields.joined))).toEqual(rustFields("Joined"));
  });
  it("HT-148 PairRequest: each field by its serde name, the two numbers as two texts", () => {
    expect(tsFields(tsType("PairRequest"))).toEqual(rustFields("PairRequest"));
    expect(Object.fromEntries(objFields(tsType("PairRequest"))).numbers).toBe("[string,string]");
    expect(modRs).toMatch(/pub struct PairRequest \{[^}]*pub numbers: \[String; 2\],/);
  });
  it("RemoteDevice: each field by its serde name, lastSeenAt null when unset", () => {
    expect(tsFields(tsType("RemoteDevice"))).toEqual(rustFields("RemoteDevice"));
  });
});

describe("the commands (src/api.ts): 5.8's names, and the argument names Tauri passes on", () => {
  beforeEach(() => { h.invoked.length = 0; h.answers = {}; hosts.resetHosts(); });
  const cases: [string, () => Promise<unknown>, string, unknown][] = [
    ["remoteStatus", () => api.remoteStatus(), "remote_status", undefined],
    ["remoteSet", () => api.remoteSet({ on: true, keepAwake: false }), "remote_set", { s: { on: true, keepAwake: false } }],
    ["remotePairStart", () => api.remotePairStart(), "remote_pair_start", undefined],
    ["remotePairAnswer", () => api.remotePairAnswer("p1", true, "board"), "remote_pair_answer", { pairingId: "p1", add: true, scope: "board" }],
    ["remotePairCancel", () => api.remotePairCancel("p1"), "remote_pair_cancel", { pairingId: "p1" }],
    // HT-148: Add or Not this phone on a signed-in phone's request
    ["remotePairRequestAnswer", () => api.remotePairRequestAnswer("r1", false), "remote_pair_request_answer", { id: "r1", add: false }],
    ["remoteRemoveDevice", () => api.remoteRemoveDevice("d1"), "remote_remove_device", { id: "d1" }],
    ["remoteDisconnectAll", () => api.remoteDisconnectAll(), "remote_disconnect_all", undefined],
    ["remoteDeviceLog", () => api.remoteDeviceLog("d1"), "remote_device_log", { id: "d1" }],
    ["hosts", () => api.hosts(), "hosts", undefined],
    ["hostPair", () => api.hostPair("HP-ABCD"), "host_pair", { code: "HP-ABCD" }],
    ["hostSelect", () => api.hostSelect("pc"), "host_select", { hostId: "pc" }],
    ["hostCheckAgain", () => api.hostCheckAgain("pc"), "host_check_again", { hostId: "pc" }],
    ["hostNotifyWhenBack", () => api.hostNotifyWhenBack("pc", true), "host_notify_when_back", { hostId: "pc", on: true }],
    ["repoElsewhere", () => api.repoElsewhere("https://github.com/acme/shop"), "repo_elsewhere", { repoUrl: "https://github.com/acme/shop" }],
  ];
  for (const [name, call, cmd, args] of cases) {
    it(`${name} → ${cmd}`, async () => {
      await call();
      expect(h.invoked).toEqual([[cmd, args]]);
    });
  }
  // GA-384: nothing sent remote-pairing, so Add a device hears a joined device from remote-changed, whose status has the pairing
  it("listens to remote-changed and hosts-changed (5.8), and no more to remote-pairing, which nothing sends (GA-384)", async () => {
    h.heard.clear();
    const got: unknown[] = [];
    await api.onRemoteChanged((s) => got.push(["remote", s]));
    await api.onHostsChanged((l) => got.push(["hosts", l]));
    const pairing = { pairingId: "p1", qr: "https://app.hersir.dev/pair#x", code: "HP-1", expiresAt: 1, joined: { deviceId: "d1", name: "iPhone", kind: "web" }, problem: null };
    h.heard.get("remote-changed")!({ payload: { on: true, pairing } });
    h.heard.get("hosts-changed")!({ payload: [] });
    expect(got).toEqual([["remote", { on: true, pairing }], ["hosts", []]]);
    expect([...h.heard.keys()].sort()).toEqual(["hosts-changed", "remote-changed"]);
    expect("onRemotePairing" in api).toBe(false);
    expect(apiTs).not.toMatch(/onRemotePairing|remote-pairing/);
  });
});

// ---- the window's workspace (src/lib/hosts.ts) ----
const NOW = Date.now();
const mac = (projects = 1): Host => ({ id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null,
  projects: projects ? [{ id: "p-site", key: "SITE", name: "Website", color: null, repoUrl: null }] : [] });
const pc = (over: Partial<Host> = {}): Host => ({ id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 3, message: null,
  projects: [{ id: "p-euqr", key: "EUQR", name: "EU QR", color: "#6f97ff", repoUrl: "https://github.com/yotech/euqr" },
    { id: "p-ga", key: "GA", name: "Giz AI", color: null, repoUrl: null }], ...over });
const laptop = (): Host => ({ id: "laptop", name: "Laptop", state: "offline", offlineSince: NOW - 3_600_000, inbox: 0, message: null, projects: [] });

async function start(list: Host[], search = "") {
  loc.search = search; loc.hash = "#/tasks"; replaced.length = 0;
  h.answers.hosts = list;
  hosts.startHosts();
  await settle();
}
const hostsChanged = async (list: Host[]) => { h.heard.get("hosts-changed")!({ payload: list }); await settle(); };
const sent = () => h.invoked.map(([c]) => c);

describe("the window's workspace (lib/hosts.ts)", () => {
  beforeEach(() => { h.invoked.length = 0; h.answers = {}; h.heard.clear(); hosts.resetHosts(); });
  afterEach(() => { hosts.resetHosts(); });
  /** What a component sees: useWorkspace, React's useSyncExternalStore reading the store's snapshot (mocked below). */
  const ws = () => hosts.useWorkspace();

  it("starts on this computer when it has projects of its own (C1b), and asks host_select for it", async () => {
    await start([mac(), pc(), laptop()]);
    expect(sent()).toEqual(["hosts", "host_select"]);
    expect(h.invoked[1]).toEqual(["host_select", { hostId: "this" }]);
    const w = ws();
    expect(w.shown?.id).toBe("this");
    expect(w.remote).toBe(false);
    // HT-43: the rail is gone (its computers are in Settings → Hersir Cloud → Computers), and so is useWorkspace().rail
    expect("rail" in w).toBe(false);
    // this computer's workspace has nothing beside the route
    expect(loc.search).toBe("");
  });

  it("a Mac used only for PC (one host, no projects here) opens on PC (C1a), PC beside the route", async () => {
    await start([mac(0), pc()]);
    const w = ws();
    expect(w.shown?.id).toBe("pc");
    expect(w.remote).toBe(true);
    expect(h.invoked).toContainEqual(["host_select", { hostId: "pc" }]);
    expect(loc.search).toBe("?hersir.host=pc");
    expect(loc.hash).toBe("#/tasks");
  });

  it("a link with ?hersir.host opens on that host; one that isn't paired opens where a window starts", async () => {
    await start([mac(), pc(), laptop()], "?hersir.host=pc");
    expect(ws().shown?.id).toBe("pc");
    hosts.resetHosts(); h.invoked.length = 0;
    await start([mac(), pc()], "?hersir.host=nope");
    expect(ws().shown?.id).toBe("this");
  });

  it("without the hosts command (a Hersir without Remote) there is one workspace, this computer's, and no hosts (HT-43: no Computers and no chip)", async () => {
    h.answers.hosts = () => { throw "command hosts not found"; };
    hosts.startHosts();
    await settle();
    const w = ws();
    expect(w.hosts).toEqual([]);
    expect(w.shown).toBeNull();
    expect(w.remote).toBe(false);
    // and nothing of the window is refused
    await api.listTasks({} as never);
    expect(sent()).toContain("list_tasks");
  });

  it("a click on a host switches the window: host_select first, the workspace drawn again once it answered, the host in the address", async () => {
    await start([mac(), pc(), laptop()]);
    let answer: () => void = () => {};
    h.answers.host_select = () => new Promise<void>((r) => { answer = r; });
    const epoch = ws().epoch;
    const going = hosts.select("pc");
    // while host_select is on its way, the workspace waits: no screen reads from the host it leaves
    expect(ws().switching).toBe(true);
    expect(ws().epoch).toBe(epoch);
    expect(loc.search).toBe("?hersir.host=pc");
    answer();
    await going;
    expect(ws().switching).toBe(false);
    expect(ws().epoch).toBe(epoch + 1);
    expect(ws().shown?.name).toBe("PC");
    // back to this computer: nothing beside the route again
    h.answers.host_select = null;
    await hosts.select("this");
    expect(loc.search).toBe("");
    expect(loc.hash).toBe("#/tasks");
  });

  it("a click on a host that can't be reached shows its offline page at once, without waiting for host_select (select's own comment)", async () => {
    await start([mac(), pc({ state: "offline", offlineSince: NOW - 60_000 }), laptop()]);
    h.answers.host_select = () => new Promise(() => {}); // host_select hasn't answered (yet)
    void hosts.select("pc");
    expect(ws().shown?.id).toBe("pc");
    // App draws nothing while switching (AppHosts.test.tsx): for a host that can't be reached it must not wait
    expect(ws().switching).toBe(false);
    // and its commands are refused already
    await expect(api.listTasks({} as never)).rejects.toBe("PC is offline.");
  });

  it("a host_select that is refused leaves the window where it was, with the refusal", async () => {
    await start([mac(), pc(), laptop()]);
    h.answers.host_select = () => { throw "PC didn't answer."; };
    await hosts.select("pc");
    expect(ws().shown?.id).toBe("this");
    expect(ws().error).toBe("PC didn't answer.");
    expect(loc.search).toBe("");
    hosts.dismissHostError();
    expect(ws().error).toBeNull();
  });

  it("while PC is offline every command of its workspace is refused at once with \"PC is offline.\", never sent or queued", async () => {
    await start([mac(), pc({ state: "offline", offlineSince: NOW - 60_000 }), laptop()]);
    await hosts.select("pc");
    h.invoked.length = 0;
    for (const call of [() => api.listTasks({} as never), () => api.startRun("t1", null), () => api.addComment("t1", "hi")]) {
      await expect(call()).rejects.toBe("PC is offline.");
    }
    expect(sent()).toEqual([]);
    // the window's own commands and the hosts' still run on this computer
    await api.appInfo();
    await api.remoteStatus();
    await api.hosts();
    await api.hostCheckAgain("pc");
    await api.repoElsewhere("x");
    expect(sent()).toEqual(["app_info", "remote_status", "hosts", "host_check_again", "repo_elsewhere"]);
  });

  it("each state that can't be used refuses with its own sentence", async () => {
    const cases: [Partial<Host>, string][] = [
      [{ state: "offline" }, "PC is offline."],
      [{ state: "connecting" }, "PC is offline."],
      [{ state: "removed" }, "This device was removed from PC."],
      [{ state: "remote_off" }, "Remote use is off on PC."],
      [{ state: "old_version" }, "Update Hersir on PC to do this from here."],
    ];
    for (const [over, sentence] of cases) {
      hosts.resetHosts();
      await start([mac(), pc(over)]);
      await hosts.select("pc");
      await expect(api.listTasks({} as never)).rejects.toBe(sentence);
    }
  });

  it("this computer's own Hersir Cloud still works while an offline or removed host is shown: Add a computer and Renew on the account page", async () => {
    // Add a computer (under Settings → Hersir Cloud → Computers, HT-43, and the removed page's button) lists cloud_computers; the plan page's Renew opens the
    // account page (cloud_open_account): both are this computer's own, not the host's
    for (const state of ["offline", "removed"] as const) {
      hosts.resetHosts();
      await start([mac(), pc({ state })]);
      await hosts.select("pc");
      h.invoked.length = 0;
      await expect(api.cloudComputers()).resolves.toBeDefined();
      await expect(api.cloudOpenAccount()).resolves.toBeDefined();
      expect(sent(), state).toEqual(["cloud_computers", "cloud_open_account"]);
    }
  });

  it("every command Computers, the chip, the offline page and Add a computer send runs on this computer while a host that can't be reached is shown", async () => {
    // read from the screens' own imports of ../api, so a command one of them starts using later is checked too
    const fromApi = (src: string) => [...src.matchAll(/import\s*\{([^}]*)\}\s*from\s*"\.\.\/api"/g)]
      .flatMap((m) => m[1].split(","))
      .map((s) => s.trim().replace(/\s+as\s+\w+$/, ""))
      .filter((s) => s && !s.startsWith("type ") && !/^on[A-Z]/.test(s) && s !== "setHostRefusal");
    const used = [...new Set([addComputerTsx, hostOfflineTsx, computersTsx, hostChipTsx, useRemoteTs, hostsTs].flatMap(fromApi))].sort();
    // the ones the fix round named are among them
    expect(used).toEqual(expect.arrayContaining(["cloudComputers", "cloudOpenAccount", "hostCheckAgain", "hostNotifyWhenBack", "hostPair", "hostSelect", "hosts", "remoteStatus"]));
    for (const state of ["offline", "connecting", "removed", "remote_off", "old_version"] as const) {
      hosts.resetHosts();
      await start([mac(), pc({ state }), laptop()]);
      await hosts.select("pc");
      expect(ws().shown?.id, state).toBe("pc");
      for (const name of used) {
        h.invoked.length = 0;
        const f = (api as unknown as Record<string, (...a: unknown[]) => Promise<unknown>>)[name];
        expect(typeof f, name).toBe("function");
        await expect(f("pc", true), `${name} with PC ${state}`).resolves.toBeDefined();
        expect(h.invoked.length, `${name} reaches Tauri with PC ${state}`).toBe(1);
      }
    }
  });

  it("only the last click counts: PC clicked, then the offline Laptop before PC's host_select answered, the window stays on Laptop", async () => {
    await start([mac(), pc(), laptop()]);
    let answer: () => void = () => {};
    h.answers.host_select = ({ hostId }: { hostId: string }) => (hostId === "pc" ? new Promise<void>((r) => { answer = r; }) : null);
    const going = hosts.select("pc");
    expect(ws().switching).toBe(true);
    await hosts.select("laptop");
    const epoch = ws().epoch;
    expect([ws().shown?.id, ws().switching, loc.search]).toEqual(["laptop", false, "?hersir.host=laptop"]);
    // PC's late answer changes nothing: no fresh start, Laptop's offline page and its refusal stay
    answer();
    await going;
    expect([ws().shown?.id, ws().switching, ws().epoch, ws().error, loc.search]).toEqual(["laptop", false, epoch, null, "?hersir.host=laptop"]);
    await expect(api.listTasks({} as never)).rejects.toBe("Laptop is offline.");
  });

  it("only the last click counts: a refusal of an earlier click's host_select doesn't take the window back or show an error", async () => {
    await start([mac(), pc(), laptop()]);
    let refuse: (e: unknown) => void = () => {};
    h.answers.host_select = ({ hostId }: { hostId: string }) => (hostId === "pc" ? new Promise<void>((_r, j) => { refuse = j; }) : null);
    const going = hosts.select("pc");
    await hosts.select("laptop");
    refuse("PC didn't answer.");
    await going;
    expect([ws().shown?.id, ws().switching, ws().error, loc.search]).toEqual(["laptop", false, null, "?hersir.host=laptop"]);
  });

  it("an offline host whose host_select is refused keeps its offline page, with no error banner", async () => {
    await start([mac(), pc({ state: "offline", offlineSince: NOW - 60_000 }), laptop()]);
    h.answers.host_select = () => { throw "PC is offline."; };
    const epoch = ws().epoch;
    await hosts.select("pc");
    expect([ws().shown?.id, ws().switching, ws().error, ws().epoch, loc.search]).toEqual(["pc", false, null, epoch + 1, "?hersir.host=pc"]);
  });

  it("the offline Laptop clicked, then PC: the window waits for PC's host_select, and Laptop's late answer doesn't end that wait", async () => {
    await start([mac(), pc(), laptop()]);
    let laptopAnswer: () => void = () => {}, pcAnswer: () => void = () => {};
    h.answers.host_select = ({ hostId }: { hostId: string }) => new Promise<void>((r) => { if (hostId === "laptop") laptopAnswer = r; else pcAnswer = r; });
    const toLaptop = hosts.select("laptop");
    expect([ws().shown?.id, ws().switching]).toEqual(["laptop", false]);
    const toPc = hosts.select("pc");
    const epoch = ws().epoch;
    expect([ws().shown?.id, ws().switching]).toEqual(["pc", true]);
    laptopAnswer();
    await toLaptop;
    expect([ws().shown?.id, ws().switching, ws().epoch]).toEqual(["pc", true, epoch]);
    pcAnswer();
    await toPc;
    expect([ws().shown?.id, ws().switching, ws().epoch, loc.search]).toEqual(["pc", false, epoch + 1, "?hersir.host=pc"]);
    h.invoked.length = 0;
    await api.listTasks({} as never);
    expect(sent()).toEqual(["list_tasks"]);
  });

  it("two connected hosts clicked quickly: the first one's answer doesn't draw the workspace, the last one's does", async () => {
    await start([mac(), pc(), laptop()]);
    const answers: Record<string, () => void> = {};
    h.answers.host_select = ({ hostId }: { hostId: string }) => new Promise<void>((r) => { answers[hostId] = r; });
    const toPc = hosts.select("pc");
    const toThis = hosts.select("this");
    const epoch = ws().epoch;
    answers.pc();
    await toPc;
    expect([ws().shown?.id, ws().switching, ws().epoch]).toEqual(["this", true, epoch]);
    answers.this();
    await toThis;
    expect([ws().shown?.id, ws().switching, ws().epoch, loc.search]).toEqual(["this", false, epoch + 1, ""]);
  });

  it("a connected host's commands go through; the refusal ends when the host is back", async () => {
    await start([mac(), pc(), laptop()]);
    await hosts.select("pc");
    h.invoked.length = 0;
    await api.listTasks({} as never);
    expect(sent()).toEqual(["list_tasks"]);
  });

  it("PC going offline while its page is open: the band with when it went (C4), commands refused; back: a fresh workspace", async () => {
    await start([mac(), pc(), laptop()]);
    await hosts.select("pc");
    const epoch = ws().epoch;
    const at = NOW - 5_000;
    await hostsChanged([mac(), pc({ state: "offline", offlineSince: at }), laptop()]);
    expect(ws().went).toEqual({ hostId: "pc", at });
    await expect(api.listTasks({} as never)).rejects.toBe("PC is offline.");
    // going on to another page leaves the band: that page is the offline page
    hosts.leaveBand();
    expect(ws().went).toBeNull();
    // back: every screen is drawn again (no last data), and commands go through
    await hostsChanged([mac(), pc(), laptop()]);
    expect(ws().epoch).toBe(epoch + 1);
    h.invoked.length = 0;
    await api.listTasks({} as never);
    expect(sent()).toEqual(["list_tasks"]);
  });

  it("another host going offline doesn't put a band over this computer's page", async () => {
    await start([mac(), pc(), laptop()]);
    await hostsChanged([mac(), pc({ state: "offline", offlineSince: NOW }), laptop()]);
    expect(ws().went).toBeNull();
    await api.listTasks({} as never);
    expect(sent()).toContain("list_tasks");
  });

  it("Check again's answer (host_check_again) and host_pair's hosts update the hosts (Computers, HT-43: the rail before)", async () => {
    await start([mac(), pc({ state: "offline", offlineSince: NOW }), laptop()]);
    hosts.putHost(pc());
    expect(ws().hosts.find((x) => x.id === "pc")?.state).toBe("connected");
    const studio: Host = { id: "studio", name: "Studio", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
    hosts.putHosts([mac(), pc(), laptop(), studio]);
    expect(ws().hosts.map((x) => x.id)).toEqual(["this", "pc", "laptop", "studio"]);
  });

  it("a shown host that is gone from the list (removed from the account) takes the window back to this computer", async () => {
    await start([mac(), pc(), laptop()]);
    await hosts.select("pc");
    await hostsChanged([mac(), laptop()]);
    await settle();
    expect(ws().shown?.id).toBe("this");
    expect(loc.search).toBe("");
  });
});

// useWorkspace is useSyncExternalStore(subscribe, snapshot): outside React here, a stand-in reads the snapshot, so the
// tests see what a component would
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  return { ...R, useSyncExternalStore: (_sub: unknown, get: () => unknown) => get() };
});
