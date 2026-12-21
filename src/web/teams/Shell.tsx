// HT-137: the web app's shell for the account and a workspace (HT-132's F1 and F2, HT-134's TW01; HT-146's on a phone): the
// switcher's chip for a workspace, the switcher's workspaces, and the side menu's Workspaces group on a phone. HT-138: the
// open workspace's shared projects there too, each opening its board.
import { ChevronDown, Plus } from "lucide-react";
import { Icon } from "../Icon";
import type { SwitcherWorkspaces } from "../screens";
import type { Workspace } from "./api";
import { boardHref, wsHref, type WsPlace } from "./route";
import { useShared } from "./SharedBoard";
import { WsMark, placesOf } from "./Workspace";
import { ROLE_NAMES } from "./words";

/** The switcher with a workspace open: its letter, its name (cut), ⌄. */
export function WsChip({ w, name, open, onOpen }: { w: Workspace | null; name?: string; open: boolean; onOpen: () => void }) {
  const label = w?.name ?? name ?? "Workspace";
  return (
    <button type="button" className="ws-switch" aria-haspopup="dialog" aria-expanded={open} aria-label={`${label}. Switch to a computer or another workspace`}
      title={label} onClick={onOpen}>
      <WsMark name={label} /><span>{label}</span><Icon icon={ChevronDown} size={16} />
    </button>
  );
}

/** The switcher's workspaces (TW01): each with its role; picking one opens its Overview. */
export function switcherWorkspaces(list: Workspace[], current: string | null, onMake: () => void): SwitcherWorkspaces {
  return {
    list: list.map((w) => ({ id: w.id, name: w.name, role: ROLE_NAMES[w.role], line: w.status === "none" ? "No plan yet" : undefined })),
    current,
    onPick: (id) => { location.hash = wsHref(id); },
    onMake,
  };
}

/** On a phone, the side menu's Workspaces: each workspace, the open one's places under it, and Make a workspace. */
export function WorkspacesMenu({ list, current, place, onClose, onMake }: {
  list: Workspace[]; current: string | null; place: WsPlace | null; onClose: () => void; onMake: () => void;
}) {
  return (
    <section className="menu-group" aria-labelledby="menu-workspaces">
      <h3 id="menu-workspaces" className="menu-head">Workspaces</h3>
      <ul className="menu-list">
        {list.map((w) => (
          <li key={w.id}>
            <a className={`menu-row${w.id === current ? " on" : ""}`} href={wsHref(w.id)} onClick={onClose} aria-current={w.id === current && place === "overview" ? "page" : undefined}>
              <span className="menu-row-title">{w.name}</span></a>
            {w.id === current && (
              <ul className="menu-list tm-menu-places">
                <BoardRows w={w} onClose={onClose} />
                {placesOf(w).filter((p) => p.place !== "overview").map((p) => (
                  <li key={p.place}><a className={`menu-row${p.place === place ? " on" : ""}`} href={wsHref(w.id, p.place)} onClick={onClose}
                    aria-current={p.place === place ? "page" : undefined}><span className="menu-row-title">{p.label}</span></a></li>
                ))}
              </ul>
            )}
          </li>
        ))}
      </ul>
      <button type="button" className="menu-row menu-all" onClick={() => { onClose(); onMake(); }}><Icon icon={Plus} size={16} />Make a workspace</button>
    </section>
  );
}

/** HT-138: the open workspace's shared projects in the side menu, each opening its board. */
function BoardRows({ w, onClose }: { w: Workspace; onClose: () => void }) {
  const { list } = useShared(w.id);
  return <>{(list ?? []).map((p) => (
    <li key={p.id}><a className="menu-row" href={boardHref(w.id, p.id)} onClick={onClose} data-project={p.id}><span className="menu-row-title">{p.name}</span></a></li>
  ))}</>;
}
