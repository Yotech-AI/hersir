// The browser mode's Hersir on your other computers (GA-328): research 5.8's commands with made-up hosts and devices, so the
// Computers in Settings → Hersir Cloud and the chip "On PC" (HT-43, where the rail was), the offline page, the band,
// pairing and Use from other devices can be seen and clicked through in a browser.
// `?remote=<state>` in the address starts in a state of GA-317's sheets B and C:
// - on a host (B): host (MacBook connected, iPhone seen 2 hours ago), host-off (the switch off), host-empty (on, no devices),
//   signed-out, no-plan, unreachable;
// - on a device (C): one (one host, PC, and no projects here: the window opens on PC), device (this computer, PC with 3 waiting
//   for you, and Laptop offline), connecting, offline, remote-off, old, removed, plan (Hersir Cloud's plan ended).
// Without it, this computer is the only host (Computers has its one row), Use from other devices off. `&drop=<seconds>`
// makes PC go offline after that long (the band). Connect a phone's code (HT-174) is joined by "iPhone (Safari)" after 4 seconds
// and the phone is kept at once (remote-changed, with the pairing in the status, `connected`, as the host sends it);
// `&pairing=desktop` has "MacBook" join instead, which PC asks about (Add), `&pairing=none` has nobody join, and
// `&pairing=mismatch` ends it with a code that doesn't match. `&slot=<seconds>` makes each slot that long, so the QR code
// that renews itself (remote_pair_renew, shortly before the slot runs out) can be seen. Any
// repository is EUQR on PC in the repository note, on a device. HT-148: `&pairing=request` has "iPhone" ask this computer
// to add it 2 seconds after the start, with the numbers 047 and 518, as a signed-in phone's request (the status's
// `request`); Add keeps it, Not this phone lets it go, and it ends after 2 minutes.
import { emit } from "@tauri-apps/api/event";
import type { Host, HostState, PairRequest, Pairing, RemoteAction, RemoteDevice, RemoteStatus } from "../types";

type Row = Record<string, unknown>;
const MIN = 60_000, HOUR = 60 * MIN, DAY = 24 * HOUR;
const q = new URLSearchParams(globalThis.location?.search ?? "");
const asked = q.get("remote") ?? "";
const drop = Number(q.get("drop") ?? "0");
const mismatch = q.get("pairing") === "mismatch";
const phoneAsks = q.get("pairing") === "request";
/** HT-174: who joins Connect a phone's code: a phone (kept at once), a desktop (asked about), or nobody. */
const joiner = q.get("pairing") === "desktop" ? "desktop" : q.get("pairing") === "none" ? "none" : "phone";
/** HT-174: how long a slot lasts (5 minutes, or `&slot=<seconds>`). */
const SLOT_MS = Number(q.get("slot") ?? "0") * 1000 || 5 * 60_000;

const at = (h: number, m: number, daysAgo = 0) => { const d = new Date(Date.now() - daysAgo * DAY); d.setHours(h, m, 0, 0); return d.getTime(); };

const PC_PROJECTS: Host["projects"] = [
  { id: "p-euqr", key: "EUQR", name: "EU QR", color: "#6f97ff", repoUrl: "https://github.com/yotech/euqr" },
  { id: "p-ga", key: "GA", name: "Giz AI", color: "#3fb8a0", repoUrl: "https://github.com/yotech/hersir" },
  { id: "p-hc", key: "HC", name: "Hersir Cloud", color: "#a98bfa", repoUrl: "https://github.com/yotech/hersir-cloud" },
];

function hostsFor(state: string): Host[] {
  const own: Host = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null,
    projects: state === "one" ? [] : [{ id: "p-site", key: "SITE", name: "Website", color: "#e3bd3c", repoUrl: null }] };
  const pcState: Record<string, HostState> = { connecting: "connecting", offline: "offline", "remote-off": "remote_off", old: "old_version", removed: "removed", plan: "offline" };
  const pc: Host = { id: "pc", name: "PC", state: pcState[state] ?? "connected", offlineSince: state === "offline" || state === "plan" ? at(9, 12) : null,
    inbox: 3, message: null, projects: PC_PROJECTS };
  const laptop: Host = { id: "laptop", name: "Laptop", state: "offline", offlineSince: at(18, 40, 1), inbox: 0, message: null,
    projects: [{ id: "p-old", key: "OLD", name: "Old site", color: "#8a8e98", repoUrl: null }] };
  if (state === "one") return [own, pc];
  if (["device", "connecting", "offline", "remote-off", "old", "removed", "plan"].includes(state)) return [own, pc, laptop];
  return [{ ...own, name: "PC", projects: PC_PROJECTS }];
}

function statusFor(state: string): RemoteStatus {
  const devices: RemoteDevice[] = [
    { id: "d-mac", name: "MacBook", kind: "desktop", scope: "full", connected: true, lastSeenAt: Date.now(), pairedAt: Date.now() - 9 * DAY, push: false },
    { id: "d-iphone", name: "iPhone (Safari)", kind: "web", scope: "board", connected: false, lastSeenAt: Date.now() - 2 * HOUR, pairedAt: Date.now() - 3 * DAY, push: true },
  ];
  const base: RemoteStatus = { on: true, keepAwake: true, signedIn: true, plan: true, devices: [], problem: null, pairing: null, request: null };
  switch (state) {
    case "host": return { ...base, devices };
    case "host-empty": return base;
    case "signed-out": return { ...base, on: false, signedIn: false, plan: false, problem: { kind: "signed_out", message: "Sign in to Hersir Cloud first: Hersir Cloud above." } };
    case "no-plan": return { ...base, on: false, plan: false, problem: { kind: "plan", message: "Hersir Cloud's plan ended on 9 Dec 2026: use PC on PC itself, or renew." } };
    case "unreachable": return { ...base, devices: devices.map((d) => ({ ...d, connected: false })),
      problem: { kind: "offline", message: "Hersir Cloud can't be reached, so your devices can't reach PC now. Hersir keeps trying." } };
    case "plan": return { ...base, on: false, plan: false, problem: { kind: "plan", message: "Hersir Cloud's plan ended on 9 Dec 2026: use PC on PC itself, or renew." } };
  }
  return { ...base, on: false };
}

let hosts = hostsFor(asked);
let st = statusFor(asked);
let pairing: Pairing | null = null;
let joinTimer: ReturnType<typeof setTimeout> | null = null;
let pairings = 0;
/** HT-148: the phone's request this computer asks about now. */
let request: PairRequest | null = null;

const hostsChanged = () => { void emit("hosts-changed", structuredClone(hosts)); return structuredClone(hosts); };
// the status with the pairing this host offers now, as the host sends it
const status = (): RemoteStatus => structuredClone({ ...st, pairing, request });
const remoteChanged = () => { void emit("remote-changed", status()); return status(); };
const setHost = (id: string, change: Partial<Host>) => { hosts = hosts.map((h) => (h.id === id ? { ...h, ...change } : h)); };

if (phoneAsks) {
  setTimeout(() => {
    if (!st.on) return;
    request = { id: "req-1", deviceId: "d-phone", name: "iPhone", numbers: ["047", "518"], expiresAt: Date.now() + 2 * MIN };
    remoteChanged();
    setTimeout(() => { if (request?.id === "req-1") { request = null; remoteChanged(); } }, 2 * MIN);
  }, 2000);
}

if (drop > 0) setTimeout(() => { setHost("pc", { state: "offline", offlineSince: Date.now() }); hostsChanged(); }, drop * 1000);

const LOG: RemoteAction[] = [
  { at: Date.now() - 20 * MIN, cmd: "start_run", target: "GA-328" },
  { at: Date.now() - 45 * MIN, cmd: "approve_pending_action", target: "Release 0.22" },
  { at: Date.now() - 3 * HOUR, cmd: "move_task", target: "GA-325" },
  { at: Date.now() - DAY, cmd: "send_chat", target: "Release 0.22" },
  { at: Date.now() - 2 * DAY, cmd: "set_task_labels", target: "GA-310" },
];

const code = () => `HP-${Math.random().toString(36).slice(2, 6).toUpperCase()}-7K2Q-M4XD-9TRP-B6WN-3HFJ-Q`;

/** A new slot, with when the window asks for the next one (as `pairing::renew_at`: 30 seconds before it runs out, or a
 *  quarter of a shorter slot). */
function newPairing(): Pairing {
  const now = Date.now(), expiresAt = now + SLOT_MS;
  return { pairingId: `pair-${++pairings}`, qr: `https://app.hersir.dev/pair#p=0193b0c4-7d1e-7c55-9d2a-${now}&h=pc&s=k3Jx9QmZ2vB7tYpW5nL0aA`,
    code: code(), expiresAt, renewAt: Math.max(expiresAt - Math.min(30_000, Math.floor(SLOT_MS / 4)), now + 1000),
    joined: null, problem: null, connected: false };
}

/** Whether nobody joined the pairing, and only its time ended it: the window may swap it for a new slot. */
const renewable = (p: Pairing) => !p.joined && !p.connected && (p.problem === null || p.problem === "This code has expired.");

/** The answer to a remote command, or undefined for a command that isn't one. */
export function remoteAnswer(cmd: string, args: Row): unknown {
  switch (cmd) {
    case "remote_status": return status();
    case "remote_set": {
      const s = (args.s ?? {}) as { on?: boolean; keepAwake?: boolean };
      if (s.on && st.problem && (st.problem.kind === "signed_out" || st.problem.kind === "plan")) return Promise.reject(st.problem.message);
      st = { ...st, ...(s.on !== undefined ? { on: s.on } : {}), ...(s.keepAwake !== undefined ? { keepAwake: s.keepAwake } : {}) };
      if (s.on === false) st = { ...st, devices: st.devices.map((d) => ({ ...d, connected: false })) };
      return remoteChanged();
    }
    case "remote_pair_start": {
      if (!st.on) return Promise.reject("Turn on Use from other devices first.");
      pairing = newPairing();
      if (joinTimer) clearTimeout(joinTimer);
      const id = pairing.pairingId;
      if (joiner !== "none") joinTimer = setTimeout(() => {
        if (!pairing || pairing.pairingId !== id) return;
        if (mismatch) pairing = { ...pairing, problem: "A device joined with a code that doesn't match. Show a new code and try again." };
        else if (joiner === "desktop") pairing = { ...pairing, joined: { deviceId: `d-${Date.now()}`, name: "MacBook", kind: "desktop" } };
        else {
          // HT-174: a phone with the right code is kept at once, with no Add
          const phone = { deviceId: `d-${Date.now()}`, name: "iPhone (Safari)", kind: "web" as const };
          pairing = { ...pairing, joined: phone, connected: true };
          st = { ...st, devices: [...st.devices.filter((d) => d.name !== phone.name),
            { id: phone.deviceId, name: phone.name, kind: "web", scope: "full", connected: false, lastSeenAt: null, pairedAt: Date.now(), push: false }] };
        }
        remoteChanged();
      }, 4000);
      remoteChanged();
      return structuredClone(pairing);
    }
    case "remote_pair_renew": {
      const p = pairing;
      if (!p || p.pairingId !== args.pairingId) return Promise.reject("That pairing has ended: show a new code.");
      if (!renewable(p)) return structuredClone(p);
      pairing = newPairing();
      remoteChanged();
      return structuredClone(pairing);
    }
    case "remote_pair_answer": {
      const p = pairing;
      pairing = null;
      if (p?.connected && p.pairingId === args.pairingId) return remoteChanged();
      if (!p || p.pairingId !== args.pairingId || !p.joined) return Promise.reject("That code has expired: show a new one on PC.");
      if (args.add) {
        st = { ...st, devices: [...st.devices.filter((d) => d.name !== p.joined!.name),
          { id: p.joined.deviceId, name: p.joined.name, kind: p.joined.kind, scope: args.scope === "board" ? "board" : "full", connected: true, lastSeenAt: Date.now(), pairedAt: Date.now(), push: false }] };
      }
      return remoteChanged();
    }
    case "remote_pair_request_answer": {
      const r = request;
      if (!r || r.id !== args.id) return Promise.reject("This phone's request has ended. Ask again on the phone.");
      request = null;
      if (args.add) {
        st = { ...st, devices: [...st.devices.filter((d) => d.id !== r.deviceId),
          { id: r.deviceId, name: r.name, kind: "web", scope: "full", connected: true, lastSeenAt: Date.now(), pairedAt: Date.now(), push: false }] };
      }
      return remoteChanged();
    }
    case "remote_pair_cancel": { if (pairing?.pairingId === args.pairingId) { pairing = null; remoteChanged(); } return null; }
    case "remote_remove_device": { st = { ...st, devices: st.devices.filter((d) => d.id !== args.id) }; return remoteChanged(); }
    case "remote_disconnect_all": { st = { ...st, devices: st.devices.map((d) => ({ ...d, connected: false, lastSeenAt: Date.now() })) }; remoteChanged(); return null; }
    case "remote_device_log": return args.id === "d-mac" ? structuredClone(LOG) : [];
    case "hosts": return structuredClone(hosts);
    case "host_select": return null;
    case "host_check_again": {
      const h = hosts.find((x) => x.id === args.hostId);
      if (!h) return Promise.reject("That computer isn't paired with this one.");
      return new Promise((resolve) => setTimeout(() => resolve(structuredClone(h)), 900));
    }
    case "host_notify_when_back": return null;
    case "host_pair": {
      const typed = String(args.code ?? "").trim().toUpperCase();
      if (!typed.startsWith("HP-") || typed.length < 8) return Promise.reject("That code has expired: show a new one on PC.");
      if (!hosts.some((h) => h.id === "studio")) {
        hosts = [...hosts, { id: "studio", name: "Studio", state: "connected", offlineSince: null, inbox: 0, message: null,
          projects: [{ id: "p-film", key: "FILM", name: "Film", color: "#f29a4a", repoUrl: null }] }];
      }
      return hostsChanged();
    }
    case "repo_elsewhere": {
      const pc = hosts.find((h) => h.id === "pc");
      if (!pc || !args.repoUrl) return [];
      return [{ hostId: pc.id, hostName: pc.name, hostState: pc.state, offlineSince: pc.offlineSince, projectId: "p-euqr", key: "EUQR", name: "EU QR" }];
    }
  }
  return undefined;
}

export const isRemoteCommand = (cmd: string) => cmd.startsWith("remote_") || cmd === "hosts" || cmd.startsWith("host_") || cmd === "repo_elsewhere";
