// The Board tab's head in the Chat's side island, its name and Own page (ChatBoard.tsx has the header comment). They are in
// the start files; the tab's body (ChatBoardBody, with components/Board.tsx) loads with import() once it shows (ChatSide).
import { Columns3, X } from "lucide-react";
import { listTeams } from "../../api";
import type { Project } from "../../types";
import { go } from "../../router";
import { useData } from "../../lib/useData";
import { pickTeam, shownTeam, useCurrentTeam } from "../../lib/team";
import { stepTab } from "../../lib/editor";
import { BOARD_TAB, closeSideTabs, showSideTab, tabKey } from "../../lib/chatSide";
import { useChatBoardProject } from "./useChatProject";

const KEY = tabKey({ kind: "board", id: BOARD_TAB });

/** The team whose board shows: the project's team (else the first team), or with no project the team picked on the Tasks
 *  page; and every team, for the cards of the team's board. */
export function useBoardTeam(project: Project | null | undefined) {
  const { data: teams } = useData(() => listTeams(), [], { counts: false });
  const [picked] = useCurrentTeam();
  const first = teams?.[0]?.id ?? null;
  const teamId = !teams || project === undefined ? undefined : project ? project.teamId || first : shownTeam(teams, picked);
  return { teams, first, teamId };
}

/** The tab's name: the project's, or Board for the team's board. */
export const boardName = (project: Project | null | undefined) => project?.name ?? "Board";

/** The Board tab in the island's header: columns-3 and the project's name; the tooltip "Board of Hersir". ← and → go to the
 *  tab beside it, middle click and × close it. */
export function BoardTab({ on, keys, close }: { on: boolean; keys: string[]; close: () => void }) {
  const { project } = useChatBoardProject();
  const { teams, teamId } = useBoardTeam(project);
  const of = project?.name ?? teams?.find((t) => t.id === teamId)?.name ?? "the team";
  const name = boardName(project);
  return (
    <div className="ed-tab board-tab" role="tab" data-tab={KEY} tabIndex={on ? 0 : -1} aria-selected={on} title={`Board of ${of}`}
      onClick={() => showSideTab(KEY)}
      onAuxClick={(e) => { if (e.button === 1) { e.preventDefault(); close(); } }}
      onMouseDown={(e) => { if (e.button === 1) e.preventDefault(); }}
      onKeyDown={(e) => {
        if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
        e.preventDefault();
        const next = stepTab(keys, KEY, e.key === "ArrowRight" ? 1 : -1);
        if (!next) return;
        showSideTab(next);
        (e.currentTarget.parentElement?.querySelector(`[data-tab="${CSS.escape(next)}"], [data-term="${CSS.escape(next.slice(next.indexOf(":") + 1))}"]`) as HTMLElement | null)?.focus();
      }}
      ref={(el) => { if (el && on) el.scrollIntoView({ block: "nearest", inline: "nearest" }); }}>
      <Columns3 className="icon" />
      <span className="name">{name}</span>
      <button className="x" aria-label={`Close ${name}`} title="Close (middle click)" tabIndex={-1}
        onClick={(e) => { e.stopPropagation(); close(); }}><X className="icon" /></button>
    </div>
  );
}

/** Own page: the board on the Tasks page, of the project at its address, #/board/project/<id> (GA-372; the team's board:
 *  #/board, every project of the team picked); the tab closes here. */
export function boardOwnPage(project: Project | null | undefined) {
  if (project) pickTeam(project.teamId ?? null);
  closeSideTabs([KEY]);
  go(project ? { page: "board", project: project.id } : { page: "board" });
}
