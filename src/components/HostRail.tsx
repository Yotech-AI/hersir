// The hosts' rail (GA-328; GA-317's sheet C, C1b to C1g; research 3.11): one tile per computer whose projects this window
// can show, on the background left of the sidebar island; this computer first. A tile is the host's initials (this
// computer: `monitor`) in a 32px mark with its name under it; the window's host is selected. A connected host has a dot
// (`success`, with its words in the tooltip) and its Inbox count; a host that can't be used has a dashed mark and a corner
// icon (connecting, offline, remote off, an older Hersir, removed) and no dot or count. A click switches the whole window
// to that host (lib/hosts.ts); + opens Add a computer.
import { CircleArrowUp, Link2Off, LoaderCircle, Monitor, MonitorOff, Plus, Unplug, type LucideIcon } from "lucide-react";
import type { Host, HostState } from "../types";
import { select, useWorkspace } from "../lib/hosts";
import { ADD_COMPUTER, initials, isReachable, tileTip } from "../lib/remote";

const CORNER: Partial<Record<HostState, LucideIcon>> = {
  connecting: LoaderCircle, offline: MonitorOff, remote_off: Unplug, old_version: CircleArrowUp, removed: Link2Off,
};

export function HostTile({ host, on, now, onPick }: { host: Host; on: boolean; now: number; onPick: (id: string) => void }) {
  const usable = isReachable(host.state);
  const Corner = CORNER[host.state];
  const tip = tileTip(host, now);
  return (
    <button type="button" className={`host-tile${on ? " on" : ""}${usable ? "" : " off"}`} data-state={host.state} title={tip}
      aria-label={tip} aria-current={on ? "true" : undefined} onClick={() => onPick(host.id)}>
      <span className="host-mark">
        {host.state === "this" ? <Monitor className="icon" /> : <span className="host-initials">{initials(host.name)}</span>}
        {usable && host.inbox > 0 && <span className="host-badge">{host.inbox}</span>}
        {host.state === "connected" && <span className="host-dot" />}
        {Corner && <span className="host-corner"><Corner className={`icon${host.state === "connecting" ? " spin" : ""}`} /></span>}
      </span>
      <span className="host-name">{host.name}</span>
    </button>
  );
}

export function HostRail({ onAdd }: { onAdd: () => void }) {
  const ws = useWorkspace();
  if (!ws.rail) return null;
  const now = Date.now();
  return (
    <nav className="host-rail" aria-label="Computers">
      {ws.hosts.map((h) => <HostTile key={h.id} host={h} on={h.id === ws.shown?.id} now={now} onPick={(id) => { if (id !== ws.selected || ws.error) void select(id); }} />)}
      <button type="button" className="host-tile host-add" title={ADD_COMPUTER} aria-label={ADD_COMPUTER} onClick={onAdd}>
        <span className="host-mark"><Plus className="icon" /></span>
      </button>
    </nav>
  );
}
