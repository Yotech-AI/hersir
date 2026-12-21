// The browser mode's Hersir on your other computers (GA-328): research 5.8's commands with made-up hosts and devices, so the
// Computers in Settings → Hersir Cloud and the chip "On PC" (HT-43, where the rail was), the offline page, the band and
// Use from other devices with the account's devices (HT-176: no pairing) can be seen and clicked through in a browser.
// `?remote=<state>` in the address starts in a state of GA-317's sheets B and C:
// - on a host (B): host (MacBook connected, iPhone seen 2 hours ago, Laptop online), host-off (the switch off), host-empty
//   (on, no other devices), signed-out, no-plan, unreachable;
// - on a device (C): one (one host, PC, and no projects here: the window opens on PC), device (this computer, PC with 3 waiting
//   for you, and Laptop offline), connecting, offline, remote-off, old, removed, plan (Hersir Cloud's plan ended).
// Without it, this computer is the only host (Computers has its one row), Use from other devices on with no other devices.
// `&drop=<seconds>` makes PC go offline after that long (the band). Remove from account takes the device off the list. Any
// repository is EUQR on PC in the repository note, on a device.
import { emit } from "@tauri-apps/api/event";
import type { Host, HostState, RemoteAction, RemoteDevice, RemoteStatus } from "../types";

type Row = Record<string, unknown>;
const MIN = 60_000, HOUR = 60 * MIN, DAY = 24 * HOUR;
const q = new URLSearchParams(globalThis.location?.search ?? "");
const asked = q.get("remote") ?? "";
const drop = Number(q.get("drop") ?? "0");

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
    { id: "d-mac", name: "MacBook", kind: "desktop", scope: "full", connected: true, online: true, lastSeenAt: Date.now(), pairedAt: Date.now() - 9 * DAY, push: false },
    { id: "d-iphone", name: "iPhone (Safari)", kind: "web", scope: "full", connected: false, online: false, lastSeenAt: Date.now() - 2 * HOUR, pairedAt: Date.now() - 3 * DAY, push: true },
    { id: "d-laptop", name: "Laptop", kind: "desktop", scope: "full", connected: false, online: true, lastSeenAt: Date.now() - 5 * MIN, pairedAt: Date.now() - 20 * DAY, push: false },
  ];
  const base: RemoteStatus = { on: true, keepAwake: true, signedIn: true, plan: true, devices: [], problem: null };
  switch (state) {
    case "host": return { ...base, devices };
    case "host-empty": return base;
    // HT-176: a token that ran out leaves the switch on: Settings says Signed out of Hersir Cloud, with Sign in
    case "signed-out": return { ...base, signedIn: false, plan: false, problem: { kind: "signed_out", message: "Sign in to Hersir Cloud first: Hersir Cloud above." } };
    case "no-plan": return { ...base, on: false, plan: false, problem: { kind: "plan", message: "Hersir Cloud's plan ended on 9 Dec 2026: use PC on PC itself, or renew." } };
    case "unreachable": return { ...base, devices: devices.map((d) => ({ ...d, connected: false, online: false })),
      problem: { kind: "offline", message: "Hersir Cloud can't be reached, so your devices can't reach PC now. Hersir keeps trying." } };
    case "plan": return { ...base, on: false, plan: false, problem: { kind: "plan", message: "Hersir Cloud's plan ended on 9 Dec 2026: use PC on PC itself, or renew." } };
    case "host-off": return { ...base, on: false, devices: devices.map((d) => ({ ...d, connected: false })) };
  }
  // HT-176: on by default
  return base;
}

let hosts = hostsFor(asked);
let st = statusFor(asked);

const hostsChanged = () => { void emit("hosts-changed", structuredClone(hosts)); return structuredClone(hosts); };
const status = (): RemoteStatus => structuredClone(st);
const remoteChanged = () => { void emit("remote-changed", status()); return status(); };
const setHost = (id: string, change: Partial<Host>) => { hosts = hosts.map((h) => (h.id === id ? { ...h, ...change } : h)); };

if (drop > 0) setTimeout(() => { setHost("pc", { state: "offline", offlineSince: Date.now() }); hostsChanged(); }, drop * 1000);

const LOG: RemoteAction[] = [
  { at: Date.now() - 20 * MIN, cmd: "start_run", target: "GA-328" },
  { at: Date.now() - 45 * MIN, cmd: "approve_pending_action", target: "Release 0.22" },
  { at: Date.now() - 3 * HOUR, cmd: "move_task", target: "GA-325" },
  { at: Date.now() - DAY, cmd: "send_chat", target: "Release 0.22" },
  { at: Date.now() - 2 * DAY, cmd: "set_task_labels", target: "GA-310" },
];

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
    case "remote_remove_device": { st = { ...st, devices: st.devices.filter((d) => d.id !== args.id) }; return remoteChanged(); }
    case "remote_disconnect_all": { st = { ...st, devices: st.devices.map((d) => ({ ...d, connected: false, lastSeenAt: Date.now() })) }; remoteChanged(); return null; }
    case "remote_device_log": return args.id === "d-mac" ? structuredClone(LOG) : [];
    case "hosts": return structuredClone(hosts);
    case "host_select": return null;
    case "host_check_again": {
      const h = hosts.find((x) => x.id === args.hostId);
      if (!h) return Promise.reject("That computer isn't signed in to your Hersir Cloud account.");
      return new Promise((resolve) => setTimeout(() => resolve(structuredClone(h)), 900));
    }
    case "host_notify_when_back": return null;
    case "repo_elsewhere": {
      const pc = hosts.find((h) => h.id === "pc");
      if (!pc || !args.repoUrl) return [];
      return [{ hostId: pc.id, hostName: pc.name, hostState: pc.state, offlineSince: pc.offlineSince, projectId: "p-euqr", key: "EUQR", name: "EU QR" }];
    }
  }
  return undefined;
}

export const isRemoteCommand = (cmd: string) => cmd.startsWith("remote_") || cmd === "hosts" || cmd.startsWith("host_") || cmd === "repo_elsewhere";
