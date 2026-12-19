// HT-29: the two blocks under a Chief answer (design/chief-cockpit → Cards made, Pull request rows; Figma frames 01 and 24, and
// the sheet "Pull request card · states"). What they read is src/lib/chatBlocks.ts's.
// - CardsMade: create_task calls that follow each other in one answer, as one block: its head ("24 cards made in shop-web",
//   and quieter "3 running · 3 in To do · 18 in Backlog"), a row per card (order, id, title, the agent's badge while it runs,
//   "after WEB-52" when it builds on cards, its column now as a chip), and its foot (Show all 24, "3 run at once", Open on the
//   board). Up to three cards are one line: "2 cards made in shop-api · API-41, API-42". The cards are asked again after each
//   change to a card, so a column follows the card.
// - HT-23: cards made with a pick (a request on another model) end the line, or the block's quieter head, with it: "SITE-51
//   made in website · Pricing page with three plans · Opus 5.5 · High, this card only" for one card.
// - PullRows: a row per pull request of the cards an answer links, at most five, then "and N more": its title and number,
//   under it the card, "branch → base", its checks or QA's verdict, the lines and files (HT-40, Figma frame 01), at the right
//   its state as a chip and an arrow. The row opens the card beside the chat; its number opens the pull request.
import { memo, useEffect, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRight, Check, CircleCheck, CircleX, Columns3, GitMerge, GitPullRequest, GitPullRequestClosed, GitPullRequestDraft, ListChecks, LoaderCircle } from "lucide-react";
import { getAgent, getSettings, getTask, onRowsChanged, pullRequestsFor } from "../../api";
import {
  afterCards, CONFLICTS, filesLabel, keyOf, MADE_LINE_MAX, MADE_SHOWN, madeCounts, madeOne, madeTitle, PULLS_SHOWN, pullStanding, runAtOnce, showAll, type MadeCard,
} from "../../lib/chatBlocks";
import { CLAUDE_CODE } from "../../lib/clis";
import { useModels } from "../../lib/modelList";
import { pickNote } from "../../lib/projectPicks";
import { andMore } from "../../lib/chatOpen";
import { openBoardTab, openCardTab } from "../../lib/chatSide";
import { pullBadge } from "../../lib/pulls";
import { useLiveRuns } from "../../lib/useLiveRuns";
import { whenShown } from "../../lib/windowFocus";
import type { PullRow, Task } from "../../types";
import { Avatar } from "../Avatar";
import { Diffstat } from "../changes/Diffstat";
import { ProviderIcon } from "./ProviderIcon";

/** `load`, now and again after each change to a card (while the window is hidden, once it shows again); a later answer wins.
 *  HT-70: the links under a question in the chat use it too. */
export function useOnCards<T>(key: string, load: () => Promise<T>, none: T): T {
  const [value, setValue] = useState<T>(none);
  useEffect(() => {
    if (!key) { setValue(none); return; }
    let alive = true, asked = 0;
    let un: (() => void) | undefined;
    const ask = () => {
      const n = ++asked;
      load().then((v) => { if (alive && n === asked) setValue(v); }, () => {});
    };
    ask();
    const again = whenShown(ask);
    onRowsChanged((table) => { if (table === "tasks") again.run(); }).then((f) => (alive ? (un = f) : f())).catch(() => {});
    return () => { alive = false; un?.(); again.stop(); };
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  return key ? value : none;
}

// ---------- cards made ----------

const NO_CARDS: ReadonlyMap<string, Task> = new Map();

/** The cards as they are now, by id; one that is gone is left out. */
function useCardsNow(ids: readonly string[]): ReadonlyMap<string, Task> {
  const key = ids.join(" ");
  return useOnCards(key, () => Promise.all(key.split(" ").map((id) => getTask(id).catch(() => null)))
    .then((found) => new Map(found.filter((t): t is Task => !!t).map((t) => [t.id, t]))), NO_CARDS);
}

/** Agents' names by id, kept while Hersir runs: the badge of an agent at work on a card. HT-151: and the phone's card
 *  block's working line. */
const agentNames = new Map<string, Promise<string | null>>();
export function useAgentNames(ids: readonly string[]): ReadonlyMap<string, string> {
  const key = [...new Set(ids)].sort().join(" ");
  const [names, setNames] = useState<ReadonlyMap<string, string>>(new Map());
  useEffect(() => {
    if (!key) return;
    let alive = true;
    const list = key.split(" ");
    Promise.all(list.map((id) => {
      if (!agentNames.has(id)) agentNames.set(id, getAgent(id).then((a) => a.name, () => null));
      return agentNames.get(id)!;
    })).then((found) => { if (alive) setNames(new Map(list.flatMap((id, i) => (found[i] ? [[id, found[i]!] as const] : [])))); });
    return () => { alive = false; };
  }, [key]);
  return names;
}

/** Settings → Runs: how many runs Hersir starts at the same time; null until known. */
function useRunsAtOnce(): number | null {
  const [n, setN] = useState<number | null>(null);
  useEffect(() => {
    let alive = true;
    getSettings().then((s) => { if (alive) setN(s.maxConcurrentRuns); }, () => {});
    return () => { alive = false; };
  }, []);
  return n;
}

/** The project the cards were made in: its name as the board has it, else as the Chief named it, else its key. */
function projectName(cards: readonly MadeCard[], now: ReadonlyMap<string, Task>): string {
  for (const c of cards) { const t = now.get(c.id); if (t?.projectName) return t.projectName; }
  return cards[0]?.project ?? keyOf(cards[0]?.identifier ?? "");
}

/** HT-23: "Opus 5.5 · High, this card only" for cards made with a pick (all of them have the same one); null without. */
function usePickNote(cards: readonly MadeCard[]): string | null {
  const line = cards[0]?.runsOn;
  // the model's name as Claude Code's list has it today (every Claude Code account takes the same models); another CLI's
  // model by its own name
  const models = useModels(CLAUDE_CODE, !!line);
  return line ? pickNote(line, models, cards.length) : null;
}

/** Two or three cards made: one line, its ids each opening the card beside the chat. HT-23: one card made with a pick too:
 *  its id, then its title, then the pick. */
function CardsMadeLine({ cards }: { cards: readonly MadeCard[] }) {
  const ids = useMemo(() => cards.map((c) => c.id), [cards]);
  const now = useCardsNow(ids);
  const project = projectName(cards, now);
  const pick = usePickNote(cards);
  const one = cards.length === 1 ? cards[0]! : null;
  const idButton = (c: MadeCard) => (
    <button type="button" className="made-id" title={c.title ? `${c.identifier} ${c.title}` : c.identifier} onClick={() => openCardTab(c.identifier)}>{c.identifier}</button>
  );
  return (
    <div className="tool-card ok made-line">
      <div className="tc-row">
        <span className="tc-state" aria-hidden><Check className="icon sm" /></span>
        {one ? <>
          <span className="tc-verb">{idButton(one)}{madeOne(one.identifier, project).slice(one.identifier.length)}</span>
          {(now.get(one.id)?.title ?? one.title) && <>
            <span className="made-sep" aria-hidden>·</span>
            <span className="made-ids">{now.get(one.id)?.title ?? one.title}</span>
          </>}
        </> : <>
          <span className="tc-verb">{madeTitle(cards.length, project)}</span>
          <span className="made-sep" aria-hidden>·</span>
          <span className="made-ids">
            {cards.map((c, i) => (
              <span key={c.id}>
                {idButton(c)}
                {i < cards.length - 1 && ", "}
              </span>
            ))}
          </span>
        </>}
        {pick && <>
          <span className="made-sep" aria-hidden>·</span>
          <span className="made-pick">{pick}</span>
        </>}
      </div>
    </div>
  );
}

/** create_task calls that followed each other in one answer, in one project: one line for up to three, else the block. */
export const CardsMade = memo(function CardsMade({ cards }: { cards: readonly MadeCard[] }) {
  return cards.length <= MADE_LINE_MAX ? <CardsMadeLine cards={cards} /> : <CardsMadeBlock cards={cards} />;
});

function CardsMadeBlock({ cards }: { cards: readonly MadeCard[] }) {
  const ids = useMemo(() => cards.map((c) => c.id), [cards]);
  const now = useCardsNow(ids);
  const runs = useLiveRuns();
  const [all, setAll] = useState(false);
  const atOnce = useRunsAtOnce();
  const mine = useMemo(() => new Set(ids), [ids]);
  const agentOf = useMemo(() => new Map(runs.filter((r) => mine.has(r.taskId)).map((r) => [r.taskId, r.agentId])), [runs, mine]);
  const names = useAgentNames([...agentOf.values()]);
  const title = madeTitle(cards.length, projectName(cards, now));
  const counts = madeCounts(cards, now, new Set(agentOf.keys()));
  const pick = usePickNote(cards);
  const shown = all ? cards : cards.slice(0, MADE_SHOWN);
  return (
    <section className="made-block" aria-label={title}>
      <div className="made-head">
        <ListChecks className="icon sm" aria-hidden />
        <b>{title}</b>
        {counts && <span className="made-counts">{counts}</span>}
        {pick && <span className="made-counts made-pick">{pick}</span>}
      </div>
      <ol className="made-rows">
        {shown.map((c, i) => {
          const t = now.get(c.id);
          const agent = agentOf.get(c.id);
          const name = agent ? names.get(agent) : undefined;
          const column = t?.stateName ?? c.column;
          return (
            <li key={c.id}>
              <button type="button" className="made-row" title={`Open ${c.identifier} beside the chat`} onClick={() => openCardTab(c.identifier)}>
                <span className="made-n">{i + 1}</span>
                <span className="id">{c.identifier}</span>
                <span className="made-title">{t?.title ?? c.title}</span>
                {agent && name && <Avatar name={name} kind="agent" size="sm" />}
                {c.buildsOn.length > 0 && <span className="made-after">{afterCards(c.buildsOn)}</span>}
                {column && <span className={`badge${agent ? " info" : ""}`}>{column}</span>}
              </button>
            </li>
          );
        })}
      </ol>
      <div className="made-foot">
        {cards.length > MADE_SHOWN && (
          <button type="button" className="btn ghost sm made-all" aria-expanded={all} onClick={() => setAll((a) => !a)}>
            {all ? "Show fewer" : showAll(cards.length)}</button>
        )}
        {atOnce != null && <span className="made-at-once">{runAtOnce(atOnce)}</span>}
        <button type="button" className="btn ghost sm" title="Open the board beside the chat" onClick={openBoardTab}><Columns3 className="icon" />Open on the board</button>
      </div>
    </section>
  );
}

// ---------- pull requests ----------

const NO_PULLS: PullRow[] = [];
export const ICONS = { open: GitPullRequest, draft: GitPullRequestDraft, merged: GitMerge, closed: GitPullRequestClosed };
const STANDING_ICONS = { running: LoaderCircle, failed: CircleX, passed: CircleCheck };

/** HT-84: what a pull request row says, shared by HT-29's rows under an answer and the rows of the cards to review: the
 *  title (`onOpen`: it opens the card) and its number (which opens the pull request in the browser; `provider`: with
 *  GitHub's or Bitbucket's icon), and under them the card, "branch → base", its checks or QA's verdict, "Conflicts" when it
 *  has conflicts with its base, the lines and files, then `extra`. */
export function PullRowMain({ r, onOpen, provider, extra }: {
  r: PullRow; onOpen: (e: React.MouseEvent) => void; provider?: boolean; extra?: React.ReactNode;
}) {
  const standing = pullStanding(r);
  const StandingIcon = standing ? STANDING_ICONS[standing.kind] : null;
  return (
    <div className="pr-main">
      <div className="pr-line">
        <button type="button" className="pr-title" title={`Open ${r.identifier} beside the chat`}
          onClick={(e) => { e.stopPropagation(); onOpen(e); }}>{r.title}</button>
        {r.number != null && (
          <a className="pr-num" href={r.url} title={`Open pull request #${r.number}${provider ? ` on ${r.provider === "bitbucket" ? "Bitbucket" : "GitHub"}` : ""}`}
            onClick={(e) => { e.preventDefault(); e.stopPropagation(); openUrl(r.url).catch(() => {}); }}>
            {provider && <ProviderIcon provider={r.provider} className="icon sm" />}#{r.number}</a>
        )}
      </div>
      <div className="pr-sub">
        <span className="id">{r.identifier}</span>
        {r.branch && <span className="pr-branch">{r.branch} → {r.base}</span>}
        {standing && StandingIcon && <span className={`pr-standing ${standing.kind}`}><StandingIcon className={`icon sm${standing.kind === "running" ? " spin" : ""}`} aria-hidden />{standing.text}</span>}
        {r.conflicts === true && <span className="pr-standing failed pr-conflicts"><CircleX className="icon sm" aria-hidden />{CONFLICTS}</span>}
        {r.additions != null && r.deletions != null && <Diffstat add={r.additions} del={r.deletions} />}
        {r.files != null && <span className="pr-files">{filesLabel(r.files)}</span>}
        {extra}
      </div>
    </div>
  );
}

function PullRowView({ r }: { r: PullRow }) {
  const Icon = ICONS[r.state] ?? GitPullRequest;
  const chip = pullBadge(r.state);
  return (
    <li className={`pr-row ${r.state}`} onClick={() => openCardTab(r.identifier)}>
      <span className="pr-icon" aria-hidden><Icon className="icon sm" /></span>
      <PullRowMain r={r} onOpen={() => openCardTab(r.identifier)} />
      <div className="pr-end">
        <span className={`badge ${chip.cls}`}>{chip.text}</span>
        <ArrowUpRight className="icon pr-go" aria-hidden />
      </div>
    </li>
  );
}

/** The pull requests of the cards an answer links (`cards`, identifiers in order): nothing while none has one. */
export const PullRows = memo(function PullRows({ cards }: { cards: readonly string[] }) {
  const key = cards.join(" ");
  const rows = useOnCards(key, () => pullRequestsFor(key.split(" ")), NO_PULLS);
  const [all, setAll] = useState(false);
  if (!rows.length) return null;
  const shown = all ? rows : rows.slice(0, PULLS_SHOWN);
  return (
    <div className="pr-rows">
      <ul aria-label="Pull requests">{shown.map((r) => <PullRowView key={r.taskId} r={r} />)}</ul>
      {rows.length > PULLS_SHOWN && !all && (
        <button type="button" className="btn ghost sm pr-more" onClick={() => setAll(true)}>{andMore(rows.length - PULLS_SHOWN)}</button>
      )}
    </div>
  );
});
