// HT-73: what moved on the boards while the main chat was quiet (src/lib/boardSummary.ts), under the Chief's line "What moved
// on the boards since 14:05.": one block per project, in the look of the cards made block (HT-29). Head: the project's colour
// dot and name, and quieter its counts ("2 running · 1 waits for you · 1 on hold · 3 finished"). A numbered row per card: its
// id and title, the agent's badge while it ran, and a chip (its column, or "Waits for you", "On hold"); a row opens the card
// beside the chat. The first 6 rows, then Show all N, and Show fewer once open. Foot: the summary's time, "then" once it is ten
// minutes old (as the progress block's, HT-30), and Open on the board for that project's board. The rows are the boards as
// they were then, saved with the message: they don't follow the cards.
import { memo, useState } from "react";
import { Columns3 } from "lucide-react";
import { timeOfDay } from "../../lib/chat";
import { showAll } from "../../lib/chatBlocks";
import { moreProjects, rowChip, SUMMARY_SHOWN, summaryCounts, type BoardSummary, type SummaryProject } from "../../lib/boardSummary";
import { chatNow, openBoardOn, openBoardTab, openCardTab } from "../../lib/chatSide";
import { Avatar } from "../Avatar";
import { useThen } from "./ProgressBlock";

/** One project's block of a summary posted at `at`. */
function ProjectSummary({ p, at, then }: { p: SummaryProject; at: number; then: boolean }) {
  const [all, setAll] = useState(false);
  const counts = summaryCounts(p.rows);
  const shown = all ? p.rows : p.rows.slice(0, SUMMARY_SHOWN);
  const openBoard = () => (p.id ? openBoardOn(chatNow(), p.id) : openBoardTab());
  return (
    <section className="made-block summary-block" aria-label={`What moved in ${p.name}`}>
      <div className="made-head">
        <span className="summary-dot" style={p.color ? { background: p.color } : undefined} aria-hidden />
        <b>{p.name}</b>
        {counts && <span className="made-counts">{counts}</span>}
      </div>
      <ol className="made-rows">
        {shown.map((r, i) => {
          const chip = rowChip(r);
          return (
            <li key={r.taskId || r.identifier}>
              <button type="button" className="made-row" title={`Open ${r.identifier} beside the chat`} onClick={() => openCardTab(r.identifier)}>
                <span className="made-n">{i + 1}</span>
                <span className="id">{r.identifier}</span>
                <span className="made-title">{r.title}</span>
                {r.group === "running" && r.agent && <Avatar name={r.agent} kind="agent" size="sm" />}
                {chip.text && <span className={`badge${chip.cls ? ` ${chip.cls}` : ""}`}>{chip.text}</span>}
              </button>
            </li>
          );
        })}
      </ol>
      <div className="made-foot">
        {p.rows.length > SUMMARY_SHOWN && (
          <button type="button" className="btn ghost sm made-all" aria-expanded={all} onClick={() => setAll((a) => !a)}>
            {all ? "Show fewer" : showAll(p.rows.length)}</button>
        )}
        <span className="made-at-once" title={then ? `As it was at ${timeOfDay(at)}` : undefined}>{timeOfDay(at)}{then ? " then" : ""}</span>
        <button type="button" className="btn ghost sm" title="Open the board beside the chat" onClick={openBoard}><Columns3 className="icon" />Open on the board</button>
      </div>
    </section>
  );
}

/** The blocks of a summary posted at `at`, one per project, then "and N more projects" with their keys when it left some out. */
export const BoardSummaryBlocks = memo(function BoardSummaryBlocks({ s, at }: { s: BoardSummary; at: number }) {
  const then = useThen(at);
  const more = moreProjects(s.more);
  return (
    <div className="summary-blocks">
      {s.projects.map((p) => <ProjectSummary key={p.id || p.key} p={p} at={at} then={then} />)}
      {more && <p className="summary-more">{more}</p>}
    </div>
  );
});
