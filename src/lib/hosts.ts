// The window's workspace (GA-328; research 3.11 and 5.8): this computer's own, or another computer's (a host) whose projects
// this window shows and whose commands it sends there. One store for the window: the hosts (`hosts`, then `hosts-changed`),
// which one the window shows, and the band of a host that went offline while its page was open.
// - The host sits beside the route, as ?hersir.host=<id> in the window's address (this computer has none), so a link to a
//   card opens on the right host; the routes (src/router.ts) don't change.
// - Choosing a host calls host_select first; the workspace (App.tsx) is drawn again once it has answered, so every screen
//   reads that host's data, never the last host's. A host that can't be reached doesn't wait: its offline page shows at once.
// - While the window shows a host that can't be reached, every command of the workspace is refused at once with the
//   host's sentence ("PC is offline.", api.ts), never queued.
// - Without the hosts command (a Hersir without Remote) there is one workspace, this computer's, and no Computers in
//   Settings (HT-43: they moved there from the rail).
import { useSyncExternalStore } from "react";
import { hostSelect, hosts as readHosts, onHostsChanged, setHostRefusal } from "../api";
import type { Host } from "../types";
import { isReachable, offlineRefusal } from "./remote";
import { newSession } from "./session";
import { forgetKept } from "./share";
import { go, type Route } from "../router";

export const HOST_PARAM = "hersir.host";

type State = {
  hosts: Host[];
  /** The host the window shows; null until the hosts are known (this computer's workspace meanwhile). */
  selected: string | null;
  /** host_select is on its way: the workspace waits, so no screen reads from the host it leaves. */
  switching: boolean;
  /** Counts the workspace's fresh starts: a host chosen, or the shown host reachable again. App keys the workspace on it. */
  epoch: number;
  /** The shown host went offline while its page was open (3.11): the page stays drawn under the band until you go on. */
  went: { hostId: string; at: number } | null;
  error: string | null;
};

let state: State = { hosts: [], selected: null, switching: false, epoch: 0, went: null, error: null };
const subs = new Set<() => void>();

/** Which workspace the window shows: this computer (also before the hosts are known) or a host, its fresh start, and
 *  whether it is switching. */
const workspaceKey = (s: State) =>
  `${s.selected === null || s.selected === thisOf(s.hosts)?.id ? "" : s.selected}\n${s.epoch}\n${s.switching}`;

function set(next: Partial<State>) {
  const before = workspaceKey(state);
  const epoch = state.epoch;
  state = { ...state, ...next };
  // GA-421: the kept answers (lib/share.ts) are only the shown workspace's: gone before a page of the next one reads,
  // and none kept while it switches
  if (workspaceKey(state) !== before) forgetKept(state.switching);
  const h = shownHost(state);
  setHostRefusal(h && !isReachable(h.state) ? refusalOf(h) : null);
  for (const f of [...subs]) f();
  // HT-150: a fresh start: what stays drawn for it (the web app's chat) reads anew
  if (state.epoch > epoch) newSession();
}

/** The sentence a host that can't be reached refuses with. */
function refusalOf(h: Host): string {
  switch (h.state) {
    case "removed": return `This device was removed from ${h.name}.`;
    case "signed_out": return `${h.name} is signed out. Sign in on that computer.`;
    case "remote_off": return `Remote use is off on ${h.name}.`;
    case "old_version": return `Update Hersir on ${h.name} to do this from here.`;
    default: return offlineRefusal(h.name);
  }
}

const shownHost = (s: State) => s.hosts.find((h) => h.id === s.selected) ?? null;
const thisOf = (list: Host[]) => list.find((h) => h.state === "this") ?? null;

/** Where a window starts without a host in its address: this computer when it has projects of its own (or is all there
 *  is), else the first other host (a Mac used only for PC, C1a). */
function startHost(list: Host[]): string | null {
  const own = thisOf(list);
  const others = list.filter((h) => h.state !== "this");
  if (own && (own.projects.length > 0 || others.length === 0)) return own.id;
  return others[0]?.id ?? own?.id ?? null;
}

function urlHost(): string | null {
  if (typeof location === "undefined") return null;
  return new URLSearchParams(location.search).get(HOST_PARAM);
}

/** Puts the host beside the route in the address, without loading the page again; this computer's has none. */
function writeUrl(id: string | null) {
  if (typeof location === "undefined" || typeof history === "undefined") return;
  const q = new URLSearchParams(location.search);
  if (id) q.set(HOST_PARAM, id); else q.delete(HOST_PARAM);
  const s = q.toString();
  const url = `${location.pathname}${s ? `?${s}` : ""}${location.hash}`;
  if (url !== `${location.pathname}${location.search}${location.hash}`) history.replaceState(history.state, "", url);
}

/** New hosts from `hosts` or `hosts-changed`: the band when the shown host went offline, and a fresh workspace when it is
 *  back. */
function take(list: Host[]) {
  const before = shownHost(state);
  const next: Partial<State> = { hosts: list };
  const after = list.find((h) => h.id === state.selected) ?? null;
  if (before && after) {
    const was = isReachable(before.state), is = isReachable(after.state);
    if (was && !is && !state.switching) next.went = { hostId: after.id, at: after.offlineSince ?? Date.now() };
    if (!was && is) { next.went = null; next.epoch = state.epoch + 1; }
    // HT-178 (app.hersir.dev): signed out on the account, it doesn't come back by itself: its own page, never the band
    if (after.state === "signed_out") next.went = null;
  }
  // the shown host is gone from the list (removed from the account): back to this computer
  if (state.selected && !after && list.length > 0) {
    const own = thisOf(list);
    if (own) { void select(own.id); return set({ hosts: list }); }
  }
  set(next);
}

let started = false;
/** Reads the hosts once for the window, then follows `hosts-changed`; picks the host the address names, or where a
 *  window starts. Safe to call again. */
export function startHosts() {
  if (started) return;
  started = true;
  let first: Promise<Host[]>;
  try { first = readHosts(); } catch (e) { first = Promise.reject(e); }
  first.then((list) => {
    const l = Array.isArray(list) ? list : [];
    const asked = urlHost();
    const pick = asked && l.some((h) => h.id === asked) ? asked : startHost(l);
    set({ hosts: l });
    if (pick && l.length > 1) void select(pick);
    else { set({ selected: pick }); writeUrl(pick && thisOf(l)?.id !== pick ? pick : null); }
  }).catch(() => { /* a Hersir without Remote: this computer only */ });
  try { onHostsChanged((l) => take(Array.isArray(l) ? l : [])).catch(() => {}); } catch { /* no events (tests) */ }
}

let selecting = 0;
/** Shows `hostId`'s workspace in the window. A host that can't be reached shows its offline page at once (it reads
 *  nothing, and its commands are refused from then on); host_select still tells Hersir which host the window shows. Any
 *  other host waits for host_select, so no screen reads from the host the window leaves, and stays where it was when that
 *  is refused. Only the last click counts: an answer to an earlier one changes nothing. */
export async function select(hostId: string): Promise<void> {
  const h = state.hosts.find((x) => x.id === hostId);
  const prev = state.selected;
  const own = thisOf(state.hosts);
  const mine = ++selecting;
  const waits = !h || isReachable(h.state);
  set(waits
    ? { selected: hostId, switching: true, went: null, error: null }
    : { selected: hostId, switching: false, went: null, error: null, epoch: state.epoch + 1 });
  writeUrl(own?.id === hostId ? null : hostId);
  try {
    await hostSelect(hostId);
    if (mine === selecting && waits) set({ switching: false, epoch: state.epoch + 1 });
  } catch (e) {
    // a host that can't be reached keeps its offline page; else the window stays on the last host, with the refusal
    if (mine !== selecting || !waits) return;
    set({ selected: prev, switching: false, error: String(e) });
    writeUrl(prev && own?.id !== prev ? prev : null);
  }
}

/** HT-177: opens `to` on the computer `hostId` (the rail's projects of every computer): at once when the window shows that
 *  computer, else the window moves there (`select`, whose switch starts in this same call, so no page of the computer it
 *  leaves reads the new route) and the route follows. No Switch computer step first. */
export function openOn(hostId: string, to: Route) {
  const shown = shownHost(state) ?? thisOf(state.hosts);
  if (!shown || shown.id === hostId) { go(to); return; }
  void select(hostId);
  go(to);
}

/** Leaves the band: the next page of a host that went offline is its offline page. */
export function leaveBand() { if (state.went) set({ went: null }); }

export function dismissHostError() { if (state.error) set({ error: null }); }

/** A host's own answer (Check again): kept until the next `hosts-changed`. */
export function putHost(h: Host) {
  if (!h || !state.hosts.some((x) => x.id === h.id)) return;
  take(state.hosts.map((x) => (x.id === h.id ? h : x)));
}

/** Hosts as a whole list, in place of the ones kept (tests). */
export function putHosts(list: Host[]) { if (Array.isArray(list)) take(list); }

const subscribe = (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; };
const snapshot = () => state;

export type Workspace = State & {
  /** This computer, as a host (first in the list); null without Remote. */
  own: Host | null;
  /** The host the window shows; null for this computer's workspace before the hosts are known. */
  shown: Host | null;
  /** The window shows another computer's workspace. */
  remote: boolean;
};

export function useWorkspace(): Workspace {
  const s = useSyncExternalStore(subscribe, snapshot, snapshot);
  return workspaceOf(s);
}

export function workspaceOf(s: State): Workspace {
  const own = thisOf(s.hosts);
  const shown = shownHost(s) ?? own;
  return { ...s, own, shown, remote: !!shown && shown.state !== "this" };
}

/** Tests: the store as at the window's start. */
export function resetHosts() {
  started = false;
  selecting = 0;
  state = { hosts: [], selected: null, switching: false, epoch: 0, went: null, error: null };
  setHostRefusal(null);
  forgetKept();
}
