// HT-153: the board on a phone, read-only (design/pwa-2/README.md, *The desktop app on the web*, step 1, and *The screens* →
// "The board is read-only first"; Figma Giz-AI B1). It opens from the Places bar (#/board; a project's, #/board/project/<id>).
// - The top bar: ☰ on the left, and the project's name with ⌄ in the middle, which opens the project picker (a sheet with
//   the computer's active projects, each with its open cards). A pick changes the address in this same step.
// - The project's columns as tabs, each with its count; the one an agent works in opens first, and the one picked last
//   stays when you come back. A column's cards are rows between hairlines: the id in mono, the title, and a line with a dot
//   for an agent at work ("Frontend is working · 12 min", live) or a card on hold for you (needs). A row opens the card's
//   page (PhoneCardPage).
// - Under the rows and over the Places bar, one line: Read-only on the phone. Ask the Chief to move or change a card.
// Nothing here writes: no Move to, no Run, no comment. What it shows comes from lib/boardSource (getBoard).
// HT-138: `shared`, a Hersir Cloud workspace's shared projects on app.hersir.dev (#/ws/<id>/board): the same screen, its
// reads answered by the workspace's rows (src/web/teams/cloud.ts), its rows and picker going to the workspace's addresses,
// and its own two lines; no Places bar.
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Check, ChevronDown } from "lucide-react";
import { href } from "../../router";
import { getBoard, listBoardProjects, type BoardCard, type BoardColumn, type BoardProject } from "../../lib/boardSource";
import { emptyColumn, firstColumn, firstProject, NO_PROJECT, noProjects, ON_HOLD, openCards, pickerProjects, PROJECTS_TITLE, READ_ONLY_LINE,
  workingLine } from "../../lib/phoneBoard";
import { useData } from "../../lib/useData";
import { useClock } from "../../lib/windowFocus";
import { Icon } from "../../web/Icon";
import { StatusDot } from "../../web/StatusDot";
import { replaceRoute } from "./back";
import { BottomSheet } from "./BottomSheet";
import { PhoneTopBar } from "./PhoneChat";

/** HT-138: a workspace's board: where a card and a project open, what shows without projects, and the line under it. */
export type InWorkspace = { card: (identifier: string) => string; project: (id: string) => string; none: string; line: string };

/** The project shown last on this phone, while the web app is open: #/board opens it again. */
let lastProject: string | null = null;
/** The column picked last per project, while the web app is open: back from a card, the board opens at it again. */
const lastColumn = new Map<string, string>();

/** The top bar's title: the project's name with ⌄, which opens the project picker. */
function ProjectTitle({ name, open, onOpen }: { name: string; open: boolean; onOpen: () => void }) {
  return (
    <button type="button" className="phone-computer" aria-haspopup="dialog" aria-expanded={open} aria-label={`${name}. Switch project`}
      title="Switch project" onClick={onOpen}>
      <span className="phone-computer-name">{name}</span><Icon icon={ChevronDown} size={16} />
    </button>
  );
}

/** The project picker: the projects, the current one ticked; a pick opens its board. */
function ProjectPicker({ projects, current, onPick, onClose }: {
  projects: BoardProject[]; current: string | null; onPick: (p: BoardProject) => void; onClose: () => void;
}) {
  return (
    <BottomSheet title={PROJECTS_TITLE} onClose={onClose} first={[".computer-row.on", ".computer-row"]}>
      <ul className="computers pbd-projects" aria-label={PROJECTS_TITLE}>
        {projects.map((p) => {
          const on = p.id === current;
          return (
            <li key={p.id}>
              <button type="button" className={`computer-row${on ? " on" : ""}`} aria-current={on ? "true" : undefined} data-project={p.id}
                onClick={() => { onClose(); onPick(p); }}>
                <span className="computer-text">
                  <span className="computer-name">{p.name}</span>
                  <span className="computer-state">{openCards(p.openCards)}</span>
                </span>
                {on && <Icon icon={Check} className="computer-check" />}
              </button>
            </li>
          );
        })}
      </ul>
    </BottomSheet>
  );
}

/** A card's row: its id, its title, and who works on it now or that it waits for you. It opens the card's page. */
function Row({ card, now, link }: { card: BoardCard; now: number; link?: (identifier: string) => string }) {
  return (
    <li>
      <a className="pbd-row" href={link ? link(card.identifier) : href({ page: "task", id: card.identifier })}>
        <span className="id">{card.identifier}</span>
        <span className="pbd-title">{card.title}</span>
        {card.working ? <span className="pbd-state"><StatusDot status="live" /><span>{workingLine(card.working, now)}</span></span>
          : card.onHold ? <span className="pbd-state"><StatusDot status="needs" /><span>{ON_HOLD}</span></span> : null}
      </a>
    </li>
  );
}

/** The columns as tabs, each with its count. Left and right arrows move between them, as tabs do. */
function Tabs({ columns, current, onPick }: { columns: BoardColumn[]; current: string; onPick: (id: string) => void }) {
  const list = useRef<HTMLDivElement>(null);
  const tabOf = (id: string) => [...(list.current?.children ?? [])].find((el) => el.getAttribute("data-column") === id) as HTMLElement | undefined;
  // the current tab in view, also one far to the right
  useEffect(() => {
    const tab = tabOf(current);
    if (tab && typeof tab.scrollIntoView === "function") tab.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [current]); // eslint-disable-line react-hooks/exhaustive-deps
  const key = (e: KeyboardEvent<HTMLDivElement>) => {
    const at = columns.findIndex((c) => c.id === current);
    const to = e.key === "ArrowRight" ? at + 1 : e.key === "ArrowLeft" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? columns.length - 1 : null;
    if (to === null || !columns[to]) return;
    e.preventDefault();
    onPick(columns[to].id);
    tabOf(columns[to].id)?.focus();
  };
  return (
    <div ref={list} className="pbd-tabs" role="tablist" aria-label="Columns" onKeyDown={key}>
      {columns.map((c) => {
        const on = c.id === current;
        return (
          <button key={c.id} type="button" role="tab" id={`pbd-tab-${c.id}`} className={`pbd-tab${on ? " on" : ""}`} aria-selected={on} aria-controls="pbd-cards"
            tabIndex={on ? 0 : -1} data-column={c.id} onClick={() => onPick(c.id)}>
            <span className="pbd-pill"><span className="pbd-name">{c.name}</span><span className="pbd-count">{c.cards.length}</span></span>
          </button>
        );
      })}
    </div>
  );
}

/** B1. `project`: the address's project (#/board/project/<id>); none, the one shown last or the first. `ask`: whether the
 *  computer can be asked; `host`: its name. `menu`: ☰ for the top bar's left; `places`: the Places bar under the page. */
export function PhoneBoard({ project: wanted, ask, host, menu, places, shared }: {
  project?: string; ask: boolean; host: string | null; menu: ReactNode; places: ReactNode; shared?: InWorkspace;
}) {
  const projects = useData(() => (ask ? listBoardProjects() : Promise.resolve(null)), [ask]);
  const current = projects.data ? firstProject(projects.data, wanted ?? (shared ? undefined : lastProject)) : null;
  useEffect(() => { if (current && !shared) lastProject = current.id; }, [current?.id]); // eslint-disable-line react-hooks/exhaustive-deps
  const board = useData(() => (current ? getBoard(current) : Promise.resolve(null)), [current?.id, current?.teamId]);
  // the board read for another project doesn't show under this one's name
  const columns = board.data && current && board.data.project.id === current.id ? board.data.columns : null;
  const [picked, setPicked] = useState<ReadonlyMap<string, string>>(() => new Map(lastColumn));
  const shown = columns && current ? firstColumn(columns, picked.get(current.id)) : null;
  const column = columns?.find((c) => c.id === shown) ?? null;
  const pick = (id: string) => {
    if (!current) return;
    lastColumn.set(current.id, id);
    setPicked(new Map(lastColumn));
  };
  const [picking, setPicking] = useState(false);
  // how long an agent works, again each minute while the phone shows it
  const now = useClock(60_000);
  const error = projects.error ?? board.error;
  return (
    <>
      <PhoneTopBar left={menu} title={current ? <ProjectTitle name={current.name} open={picking} onOpen={() => setPicking(true)} /> : NO_PROJECT} />
      <div className="phone-island">
        <div className="phone-board">
          {columns && column && <Tabs columns={columns} current={column.id} onPick={pick} />}
          <div className="pbd-scroll" {...(column ? { role: "tabpanel", id: "pbd-cards", "aria-labelledby": `pbd-tab-${column.id}` } : {})}>
            {error ? <p className="pbd-note" role="alert">{error}</p>
              : projects.data && projects.data.length === 0 ? <p className="pbd-note">{shared ? shared.none : noProjects(host)}</p>
              : column && (column.cards.length === 0 ? <p className="pbd-note">{emptyColumn(column.name)}</p> : (
                <ul className="pbd-list" aria-label={column.name}>
                  {column.cards.map((c) => <Row key={c.id} card={c} now={now} link={shared?.card} />)}
                </ul>
              ))}
          </div>
          <p className="pbd-readonly">{shared ? shared.line : READ_ONLY_LINE}</p>
        </div>
      </div>
      {places}
      {picking && projects.data && (
        <ProjectPicker projects={pickerProjects(projects.data, current?.id)} current={current?.id ?? null} onClose={() => setPicking(false)}
          onPick={(p) => {
            if (shared) { replaceRoute(shared.project(p.id)); return; }
            lastProject = p.id;
            replaceRoute({ page: "board", project: p.id });
          }} />
      )}
    </>
  );
}
