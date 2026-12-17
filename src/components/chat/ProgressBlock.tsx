// HT-30: a project's progress as a block under a Chief answer (Figma frame 27), from what the Chief's show_progress
// returned (src/lib/chatProgress.ts). Head: the project, "working · 4 h 12 min", the CLI's badge and name, the model and
// effort. A strip with a part per column, as wide as its share of the cards, and its legend. A row per running card: the
// agent's badge, id and title, its newest step, its time; each opens the card beside the chat. Foot: today's tokens, the
// cards QA sent back, what waits for you, and Open on the board.
// The numbers are those of the moment the Chief asked, saved with the answer: an older answer says "then" beside its time.
import { memo, useEffect, useState } from "react";
import { Columns3 } from "lucide-react";
import { timeOfDay } from "../../lib/chat";
import {
  cliLetter, duration, footText, headState, isThen, modelText, moreRunning, stepText, stripLabel, stripTotal, THEN_AFTER_MS, type Progress,
} from "../../lib/chatProgress";
import { chatNow, openBoardOn, openBoardTab, openCardTab } from "../../lib/chatSide";
import { Avatar } from "../Avatar";

/** Whether the block is of an older answer now: true from `THEN_AFTER_MS` after `at` on, also while it is on screen. HT-73: the
 *  summary of the boards' blocks say "then" the same way. */
export function useThen(at: number): boolean {
  const [now, setNow] = useState(() => Date.now());
  const then = isThen(at, now);
  useEffect(() => {
    if (then) return;
    const t = window.setTimeout(() => setNow(Date.now()), Math.max(1000, at + THEN_AFTER_MS - Date.now() + 1000));
    return () => window.clearTimeout(t);
  }, [at, then]);
  return then;
}

export const ProgressBlock = memo(function ProgressBlock({ p }: { p: Progress }) {
  const then = useThen(p.at);
  const total = stripTotal(p);
  const model = modelText(p);
  const running = p.state !== "idle";
  const more = moreRunning(p);
  const openBoard = () => (p.project.id ? openBoardOn(chatNow(), p.project.id) : openBoardTab());
  return (
    <section className="progress-block" aria-label={`Progress of ${p.project.name}`}>
      <div className="pg-head">
        <span className="pg-project-dot" style={p.project.color ? { background: p.project.color } : undefined} aria-hidden />
        <b className="pg-name">{p.project.name}</b>
        <span className="pg-state" title={then ? `As it was at ${timeOfDay(p.at)}` : undefined}>{headState(p, then)}</span>
        {running && (p.cli || model) && (
          <span className="pg-runs-on">
            {p.cli && <span className="pg-cli" aria-hidden>{cliLetter(p.cli.kind, p.cli.name)}</span>}
            {p.cli && <span className="pg-account">{p.cli.name}</span>}
            {model && <span className="pg-model">{model}</span>}
          </span>
        )}
      </div>
      {total > 0 ? (
        <div className="pg-columns">
          <div className="pg-strip" role="img" aria-label={stripLabel(p)}>
            {p.columns.map((c, i) => <span key={`${c.name}-${i}`} className={`pg-part st-${c.category}`} style={{ flexGrow: c.cards }} />)}
          </div>
          <ul className="pg-legend">
            {p.columns.map((c, i) => (
              <li key={`${c.name}-${i}`}><span className={`pg-dot st-${c.category}`} aria-hidden />{c.name}<b>{c.cards}</b></li>
            ))}
          </ul>
        </div>
      ) : (
        <p className="pg-empty">No cards yet</p>
      )}
      {p.running.length > 0 && (
        <ul className="pg-rows" aria-label="Running">
          {p.running.map((r) => (
            <li key={r.task}>
              <button type="button" className="pg-row" title={`Open ${r.task} beside the chat`} onClick={() => openCardTab(r.task)}>
                {r.agent ? <Avatar name={r.agent} kind="agent" size="sm" role={r.role} /> : <span className="pg-no-agent" aria-hidden />}
                <span className="id">{r.task}</span>
                <span className="pg-title">{r.title}</span>
                <span className="pg-step">{stepText(r)}</span>
                <span className="pg-time">{duration(r.minutes)}</span>
              </button>
            </li>
          ))}
          {more && <li className="pg-more">{more}</li>}
        </ul>
      )}
      <div className="pg-foot">
        <span className="pg-foot-text">{footText(p)}</span>
        <button type="button" className="btn sm" title="Open the board beside the chat" onClick={openBoard}><Columns3 className="icon" />Open on the board</button>
      </div>
    </section>
  );
});
