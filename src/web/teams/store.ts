// HT-137: the account's workspaces as the web app's screens share them (the switcher, the side menu, a workspace's pages),
// read with `GET /workspaces` and again on Reverb's `workspaces.changed {}` and `member.removed { workspace_id }` on the
// account's channel; a workspace's pages read their members again on `members.changed {}` on `private-workspace.<ws>`
// (main.ts hands these events here). HT-186: `entitlement.changed {}` reads the plan pages again: Stripe's webhook sets a
// plan up to a minute after Checkout sent the person back.
import { useEffect, useState, useSyncExternalStore } from "react";
import type { WebDevice } from "../device";
import { TEAMS_ON } from "../../lib/teams";
import { workspaces as list, type Workspace } from "./api";

type State = { list: Workspace[] | null; error: string | null };

let device: WebDevice | null = null;
let state: State = { list: null, error: null };
const listeners = new Set<() => void>();
/** Per workspace, how many times its members changed: a page reads again when it moves. */
const epochs = new Map<string, number>();
/** How many times the account's plan changed. */
let planEpoch = 0;
let removedNote: ((name: string) => void) | null = null;
let watcher: ((id: string) => void) | null = null;
let reading: Promise<void> | null = null;

const emit = () => { for (const f of [...listeners]) f(); };
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The device the calls go with; the list is read at once (only with TEAMS_ON: without it there are no workspaces). */
export function startTeams(d: WebDevice, opts: { onRemoved?: (name: string) => void; watch?: (id: string) => void } = {}) {
  device = d;
  removedNote = opts.onRemoved ?? null;
  watcher = opts.watch ?? null;
  if (TEAMS_ON) void refreshWorkspaces();
}

export function teamsDevice(): WebDevice | null {
  return device;
}

export function refreshWorkspaces(): Promise<void> {
  const d = device;
  if (!d || !TEAMS_ON) return Promise.resolve();
  if (reading) return reading;
  reading = list(d).then((l) => {
    state = { list: l, error: null };
    for (const w of l) watcher?.(w.id);
  }, (e) => { state = { list: state.list, error: message(e) }; })
    .finally(() => { reading = null; emit(); });
  return reading;
}

/** Hersir Cloud's events on the account's channel and on a workspace's. */
export function teamsEvent(event: string, data: unknown, workspace?: string) {
  if (event === "entitlement.changed") { planEpoch++; emit(); return; }
  if (!TEAMS_ON) return;
  if (event === "workspaces.changed") { void refreshWorkspaces(); return; }
  if (event === "member.removed") {
    const id = String((data as { workspace_id?: unknown } | null)?.workspace_id ?? "");
    const name = state.list?.find((w) => w.id === id)?.name;
    void refreshWorkspaces();
    if (id && location.hash.startsWith(`#/ws/${encodeURIComponent(id)}`)) {
      location.hash = "#/chat";
      if (name) removedNote?.(name);
    }
    return;
  }
  if (event === "members.changed" && workspace) {
    epochs.set(workspace, (epochs.get(workspace) ?? 0) + 1);
    emit();
    // a role change may be yours
    void refreshWorkspaces();
  }
}

const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f); }; };

/** The account's workspaces (null while they're first read). */
export function useWorkspaces(): State {
  return useSyncExternalStore(subscribe, () => state);
}

/** Moves when a workspace's members changed (Reverb's `members.changed`). */
export function useMembersEpoch(id: string): number {
  return useSyncExternalStore(subscribe, () => epochs.get(id) ?? 0);
}

/** Moves when the account's plan changed (Reverb's `entitlement.changed`). */
export function usePlanEpoch(): number {
  return useSyncExternalStore(subscribe, () => planEpoch);
}

/** `f()` once, and again when `deps` change: its data, its error, and a way to read again. */
export function useLoad<T>(f: () => Promise<T>, deps: unknown[]): { data: T | null; error: string | null; again: () => void; loading: boolean } {
  const [n, setN] = useState(0);
  const [out, setOut] = useState<{ data: T | null; error: string | null; loading: boolean }>({ data: null, error: null, loading: true });
  useEffect(() => {
    let live = true;
    setOut((o) => ({ ...o, loading: true }));
    f().then((data) => { if (live) setOut({ data, error: null, loading: false }); },
      (e) => { if (live) setOut((o) => ({ data: o.data, error: message(e), loading: false })); });
    return () => { live = false; };
    // the caller names what it depends on
  }, [...deps, n]);
  return { ...out, again: () => setN((x) => x + 1) };
}
