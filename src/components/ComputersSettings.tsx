// Settings → Hersir Cloud → Computers (HT-43): the computers whose projects this window can show, in the hosts' order (this
// computer first), each with its mark (a monitor for this computer, initials for another), its name and its state in words,
// and its count of what needs you while it can be used. The computer the window shows reads "Shown now"; any other has
// Show, which closes Settings and switches the window to it (lib/hosts.ts select), an offline one to its offline page.
// Under the rows Add a computer opens its dialog. A Hersir without Remote (no hosts command) has no hosts, and no section.
// HostChip.tsx: the chip at the top left that says which other computer the window shows; a click opens this section.
import { useState } from "react";
import { Monitor, MonitorSmartphone } from "lucide-react";
import type { Host } from "../types";
import { select, useWorkspace } from "../lib/hosts";
import { ADD_COMPUTER, computerState, COMPUTERS_TEXT, initials, isReachable, needYou } from "../lib/remote";
import { FormSection } from "./Form";
import { AddComputer } from "./AddComputer";

/** `onShown`: Show was clicked (the Settings window closes). */
export function ComputersSettings({ onShown }: { onShown?: () => void }) {
  const ws = useWorkspace();
  const [adding, setAdding] = useState(false);
  if (ws.hosts.length === 0) return null;
  const now = Date.now();
  const show = (id: string) => { onShown?.(); void select(id); };
  return (
    <>
      <FormSection id="computers" title="Computers" text={COMPUTERS_TEXT}>
        <ul className="host-list" aria-label="Computers">
          {ws.hosts.map((h) => <HostRow key={h.id} host={h} on={h.id === ws.shown?.id} now={now} onShow={show} />)}
        </ul>
        <div className="bk-actions">
          <button type="button" className="btn sm" onClick={() => setAdding(true)}><MonitorSmartphone className="icon" />{ADD_COMPUTER}</button>
        </div>
      </FormSection>
      {adding && <AddComputer onClose={() => setAdding(false)} />}
    </>
  );
}

function HostRow({ host, on, now, onShow }: { host: Host; on: boolean; now: number; onShow: (id: string) => void }) {
  const usable = isReachable(host.state);
  const count = usable && host.inbox > 0 ? host.inbox : 0;
  return (
    <li className={`host-row${usable ? "" : " off"}`} data-state={host.state} aria-current={on ? "true" : undefined}>
      <span className="host-mark" aria-hidden="true">
        {host.state === "this" ? <Monitor className="icon" /> : <span className="host-initials">{initials(host.name)}</span>}
      </span>
      <span className="host-row-text">
        <span className="host-row-name">{host.name}</span>
        <span className="host-row-state">{computerState(host, now)}</span>
      </span>
      {count > 0 && <span className="host-count" title={needYou(count)} aria-label={needYou(count)}>{count}</span>}
      <span className="host-row-do">
        {on ? <span className="host-shown">Shown now</span>
          : <button type="button" className="btn sm" aria-label={`Show ${host.name}`} onClick={() => onShow(host.id)}>Show</button>}
      </span>
    </li>
  );
}
