// The chip at the top left that says which other computer the window shows (HT-43, in place of the rail's selected tile):
// "On PC", beside the menu button (SidebarToolbar while the sidebar is closed, the sidebar's head while it is open), with the
// state's icon while that computer isn't connected, and "On PC · offline since 09:12" as its tooltip. A click opens
// Settings → Hersir Cloud, which starts with Computers (ComputersSettings.tsx). On this computer there is none.
// Its own file, so the start (the sidebar and its toolbar) doesn't take in Settings' Computers and Add a computer.
import { CircleArrowUp, Link2Off, LoaderCircle, MonitorOff, Unplug, type LucideIcon } from "lucide-react";
import type { HostState } from "../types";
import { go } from "../router";
import { useWorkspace } from "../lib/hosts";
import { hostSign } from "../lib/remote";

/** The icon of a state in which the computer can't be used, as the rail's corner had it. */
const STATE_ICON: Partial<Record<HostState, LucideIcon>> = {
  connecting: LoaderCircle, offline: MonitorOff, remote_off: Unplug, old_version: CircleArrowUp, removed: Link2Off,
};

/** While the window shows another computer: "On PC", with the state's icon while it isn't connected. A click opens
 *  Settings → Hersir Cloud at Computers. On this computer, and without Remote, there is none. */
export function HostChip() {
  const ws = useWorkspace();
  const host = ws.remote ? ws.shown : null;
  if (!host) return null;
  const Icon = STATE_ICON[host.state];
  return (
    <button type="button" className="host-chip" data-state={host.state} title={hostSign(host, Date.now())}
      onClick={() => go({ page: "settings", id: "cloud" })}>
      {Icon && <Icon className={`icon${host.state === "connecting" ? " spin" : ""}`} />}
      <span>On {host.name}</span>
    </button>
  );
}
