// HT-178: every computer of the account and its projects at once, on app.hersir.dev. The side menu (C9) has Projects: the
// projects of every computer together, in the account's order of computers, each with a small label with its computer's
// name ("linux pc"). They are each computer's own list as it last told it (`remote_directory`, kept on this device), so a
// computer that is asleep still shows its projects, under one line that says so and when it was last seen ("linux pc is
// offline · last seen 14:05"), and one that is signed out says that.
//
// A project opens its board on a phone (#/board/project/<id>, read-only, HT-153) on its own computer, which the chat then
// works on too. At 600 px and wider, where the board opens on the computer, it opens that computer's chat.
import type { Host } from "../types";
import { isReachable } from "../lib/remote";
import { SIGNED_OUT_LINE } from "./pair";
import { sinceText } from "./screens";

/** The side menu's heading. */
export const PROJECTS_HEAD = "Projects";

/** The line over the projects of a computer that can't be reached now: asleep since it was last seen, signed out, Use from
 *  other devices off there, or an older Hersir. None while it connects or is on. */
export function hostNote(h: Host, now = Date.now()): string | null {
  switch (h.state) {
    case "offline": return h.offlineSince ? `${h.name} is offline · last seen ${sinceText(h.offlineSince, now)}` : `${h.name} is offline`;
    case "signed_out": return `${h.name}: ${SIGNED_OUT_LINE}`;
    case "remote_off": return `Remote use is off on ${h.name}`;
    case "old_version": return `Update Hersir on ${h.name}`;
    case "removed": return `This device was removed from ${h.name}`;
    default: return null;
  }
}

/** A computer's name as a small label beside a project (and a chat message from it). */
export function HostTag({ name }: { name: string }) {
  return <span className="host-tag" title={name}>{name}</span>;
}

/** Projects in the side menu: every computer's, each with its computer's label. `onPick`: a project was picked (its
 *  computer and its id). A computer that can't be reached shows its line even when this browser doesn't know its
 *  projects yet; nothing shows while no computer has told its projects and each is on. */
export function AllProjects({ hosts, onPick }: { hosts: Host[]; onPick: (hostId: string, projectId: string) => void }) {
  const shown = hosts.map((h) => ({ h, note: hostNote(h) })).filter(({ h, note }) => h.projects.length > 0 || note);
  if (!shown.some(({ h }) => h.projects.length > 0)) return null;
  return (
    <section className="menu-group" aria-labelledby="menu-projects">
      <h3 id="menu-projects" className="menu-head">{PROJECTS_HEAD}</h3>
      {shown.map(({ h, note }) => {
        return (
          <div key={h.id} className="menu-projects" data-host={h.id} data-state={h.state}>
            {note && <p className="menu-note menu-host-note">{note}</p>}
            {h.projects.length > 0 && <ul className="menu-list" aria-label={`${h.name}'s projects`}>
              {h.projects.map((p) => (
                <li key={p.id}>
                  <button type="button" className={`menu-row menu-project${isReachable(h.state) ? "" : " off"}`} data-project={p.id}
                    onClick={() => onPick(h.id, p.id)}>
                    <span className="menu-row-title">{p.key && <span className="id">{p.key}</span>} {p.name}</span>
                    <HostTag name={h.name} />
                  </button>
                </li>
              ))}
            </ul>}
          </div>
        );
      })}
    </section>
  );
}
