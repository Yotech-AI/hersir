// Kanban board. The drag logic is the one the WebKitGTK spike proved (2026-10-06): pointerWithin, then
// closestCenter inside the hovered column, at most one column change per frame. Backlog, Done and
// Cancelled are narrow rails (still drop targets; click to open). At most 50 cards render per column.
// Compact (GA-298, the Chat's Board tab; design/islands-chat → Board): columns 180 wide on side, compact cards (the id, the
// assignee, the title in 3 lines at most, On hold), the chat's cards marked with an accent border and a chat icon; the
// same drag and drop rules.
// GA-306 (the Tasks page's board): Deploy and Done have Move all (to Deploy's next column) and Archive all in their head,
// and a checkbox on each card to move or archive a selection at once, one column at a time.
// GA-343: readOnly, no card can be dragged. GA-349: the board in Claude Desktop's chat (src/widget) drags, with move_task.
// HT-42 (Figma hersir-slim, frame 23 Board): each column is a lane with a head in sentence case (its kind's dot, the name,
// the count and Auto); a card has its id and the agent's two letters, the title, and one quiet line with what applies:
// the cards it builds on ("after …"), its labels, its run (the CLI, the model and its minutes), its pull request.
// HT-112: a batch (HT-111) shows in each lane where it has cards: those cards together under the batch's name and its state
// ("2 of 3 merged into the feature branch", "With QA", …), in the batch's order (lib/batches.ts), with a rule on their left;
// each of them (not its QA card, whose title names it) names the batch in its quiet line, before "after …". Cards in no
// batch look as before.
// HT-177: on another computer's workspace each card has that computer's small label ("linux pc", ComputerLabel): last in
// its quiet line, and on a compact card before the assignee.
import { memo, useCallback, useEffect, useRef, useState } from "react";
import {
  DndContext, MeasuringStrategy, PointerSensor, closestCenter, getFirstCollision, pointerWithin, useDroppable, useSensor, useSensors,
  type CollisionDetection, type DragEndEvent, type DragOverEvent, type UniqueIdentifier,
} from "@dnd-kit/core";
import { SortableContext, arrayMove, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { Member, Task, WorkflowState } from "../types";
import { dropKey, groupByColumn } from "../lib/board";
import { boardNote } from "../lib/columns";
import { hostName } from "../lib/provider";
import { pullBadge } from "../lib/pulls";
import { PriorityIcon } from "./StatusIcon";
import { Avatar } from "./Avatar";
import { WorkDot } from "./WorkDot";
import { byHandTip } from "../lib/hand";
import { Archive, ChevronsRight, CloudOff, MessagesSquare, X } from "lucide-react";
import { Popover } from "./Popover";
import { askArchiveAll, askMoveAll } from "../lib/bulk";
import { BoardShotSign } from "./screenshots/ShotSign";
import { waitsLine, waitsTip } from "../lib/buildsOn";
import { agentBadge, dotKind, isMustHave, pullRef, runWords, workDot, type CardRun } from "../lib/boardCard";
import { takesAgents } from "../lib/columns";
import { withBadge } from "../lib/runs";
import { gatherBatches, laneRuns, STAGE_CATEGORY, type BoardBatch } from "../lib/batches";
import { runsOnText } from "../lib/remote";
import { ComputerLabel } from "./ComputerLabel";

const CAP = 50;
const RAIL_CATEGORIES = new Set(["backlog", "done", "cancelled"]);

type Cols = Record<string, string[]>;
/** A click or Enter on a card: Ctrl and Cmd say whether it was a Ctrl+click (Cmd+click on macOS). */
type OpenEvent = { ctrlKey: boolean; metaKey: boolean };
/** GA-306: the ticked cards, all in one column, and the last one ticked (where Shift+click's range starts). */
type Selection = { col: string; ids: ReadonlySet<string>; last: string | null };
/** A checkbox's change is done in its click (which has Shift); React wants an onChange too. */
const noop = () => {};

const Card = memo(function Card({ task, onOpen, onArchive, working, shots, waitsFor, onPick, picked, badge, badgeTip, runCli, runText, batch, team, locked, computer }: {
  task: Task; onOpen: (id: string, e?: OpenEvent) => void; working?: string;
  /** HT-177: the computer its project runs on, when that is another computer ("linux pc"): its small label, last in the quiet line. */
  computer?: string;
  /** HT-142: a shared card's Teams tag: it waits for your Take (gold), or whose it is ("Taken by Ana on PC"). */
  team?: TeamTag;
  /** HT-142: a card of a project shared where your role is Viewer: it doesn't drag (and has no Archive or checkbox). */
  locked?: boolean;
  /** GA-306, cards in Deploy and Done: the checkbox, which ticks the card (with Shift, the cards since the last one ticked). */
  onPick?: (id: string, range: boolean) => void;
  /** Ticked: the accent border and background. */
  picked?: boolean;
  /** GA-228: the tooltip of "after …", naming the cards it builds on that aren't merged yet (a string, so the card draws
   *  again only when it changes). */
  waitsFor?: string;
  /** In Review, its newest round's screenshots (GA-185): the sign after the pull request's. */
  shots?: number;
  /** Cards in a Done column: the Archive button, shown on hover and focus. */
  onArchive?: (task: Task) => void;
  /** HT-42: the two letters of the agent on it (FE, BE, QA) on the top line's right, and whose they are. */
  badge?: string | null; badgeTip?: string;
  /** HT-42, a running card: its CLI's letter and "Opus 5.5 · 10 min" (strings, so the card draws again only when they change). */
  runCli?: string | null; runText?: string;
  /** HT-112: the name of the batch it is in, first in the quiet line. */
  batch?: string;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: task.id, disabled: locked });
  const after = waitsLine(task);
  const pr = pullRef(task.prUrl);
  const prTip = task.prUrl ? `Pull request: ${pullBadge(task.prState).text.toLowerCase()} on ${hostName(task.prUrl)}` : undefined;
  const cat = task.stateCategory;
  const merged = task.prState === "merged";
  // HT-42: one quiet line with what applies: the cards it builds on, its labels, its run, its pull request, By hand
  const quiet = !!batch || !!after || task.labels.length > 0 || !!working || !!pr || task.byHand || (!!shots && cat === "review") || !!team || !!computer;
  return (
    <div ref={setNodeRef} className={"card" + (picked ? " picked" : "") + (isDragging ? " dragging" : "") + (team?.kind === "take" ? " waits" : "")} data-card={task.identifier}
      style={{ transform: CSS.Transform.toString(transform), transition }} {...attributes} {...listeners}
      onClick={(e) => onOpen(task.id, e)} onKeyDown={(e) => {
        if (e.key === "Enter") onOpen(task.id, e);
        // Space on the card ticks it too, as on its checkbox
        else if (e.key === " " && onPick && e.target === e.currentTarget) { e.preventDefault(); onPick(task.id, e.shiftKey); }
      }}>
      <div className="top">
        {onPick && (
          // As the Archive button's, its pointer and key events stay here: ticking it neither starts a drag nor opens the card.
          <input type="checkbox" className="card-check" aria-label={`Select ${task.identifier}`} checked={!!picked} onChange={noop}
            onPointerDown={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}
            onClick={(e) => { e.stopPropagation(); onPick(task.id, e.shiftKey); }} />
        )}
        {/* The id gives its auto margin to the dot only when a dot follows it, so a card without one keeps its id on the left. */}
        <span className={"id" + (workDot(task, working) ? " dotted" : "")}>{task.identifier}</span>
        <WorkDot task={task} working={working} />
        {task.hold && (task.withLead ? <span className="badge live" title={withBadge(task.withCoordinator).title}>{withBadge(task.withCoordinator).text}</span>
          : <span className="badge needs">On hold</span>)}{task.priority > 0 && <PriorityIcon priority={task.priority} />}
        {onArchive && (
          // Its own pointer and key events stay here: pressing it neither starts a drag nor opens the card.
          <button className="btn ghost sm icon-only card-archive" aria-label={`Archive ${task.identifier}`} title="Archive"
            onPointerDown={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}
            onClick={(e) => { e.stopPropagation(); onArchive(task); }}><Archive className="icon" /></button>
        )}
        {badge && <span className="agent-badge" title={badgeTip}>{badge}</span>}</div>
      <div className="title">{task.title}</div>
      {quiet && (
        <div className="quiet">
          {batch && <span className="batch" title={`In the batch ${batch}`}>{batch}</span>}
          {after && <span className="waits" title={waitsFor}>{after}</span>}
          {task.labels.map((l) => <span key={l.id} className={"label-chip" + (isMustHave(l.name) ? " must" : "")}>{l.name}</span>)}
          {working && <span className="run" title={`${working} is working`}>{runCli && <span className="cli">{runCli}</span>}{runText || "working"}</span>}
          {pr && (cat === "done" || cat === "deploy") && merged ? <span className="pr" title={prTip}>merged · {pr}</span>
            : pr ? <span className="pr" title={prTip}>{pr}</span> : null}
          {cat === "review" && task.testing && pr && <span className="passed">QA passed</span>}
          {!!shots && cat === "review" && <BoardShotSign taskId={task.id} count={shots} />}
          {task.byHand && <span className="by-hand" title={byHandTip(task)}>By hand</span>}
          {team?.kind === "take" && <span className="take-tag"><span className="d" aria-hidden="true" />{team.text}</span>}
          {team?.kind === "taken" && <span className="who-tag">{team.text}</span>}
          {team?.kind === "unsent" && <span className="who-tag"><CloudOff className="icon" aria-hidden="true" />{team.text}</span>}
          {computer && <ComputerLabel name={computer} title={runsOnText(computer)} />}
        </div>
      )}
    </div>
  );
});

/** HT-142: a shared card's tag on the board: "Waits for your Take" (gold, with its dot and the card's gold edge), "Taken by
 *  Ana on PC", or "Numbered once sent" for a card made here that Hersir Cloud hasn't numbered yet (GFW-?). */
export type TeamTag = { kind: "take" | "taken" | "unsent"; text: string };

/** A compact card (the Chat's Board tab): the id (with the chat icon when it is one of the chat's cards), the assignee's
 *  avatar, the title in 3 lines at most, and On hold when held. Dragged as a card on the Tasks page is. */
const CompactCard = memo(function CompactCard({ task, onOpen, marked, working, batch, computer }: {
  task: Task; onOpen: (id: string, e?: OpenEvent) => void; marked: boolean; working?: string;
  /** HT-177: another computer's name, as the full card has it: its small label before the assignee. */
  computer?: string;
  /** HT-112: the name of its batch, under the title. */
  batch?: string;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: task.id });
  return (
    <div ref={setNodeRef} className={"card compact" + (marked ? " marked" : "") + (isDragging ? " dragging" : "")} data-card={task.identifier}
      style={{ transform: CSS.Transform.toString(transform), transition }} {...attributes} {...listeners}
      aria-label={marked ? `${task.identifier}, in this chat` : undefined} title={task.title}
      onClick={(e) => onOpen(task.id, e)} onKeyDown={(e) => { if (e.key === "Enter") onOpen(task.id, e); }}>
      <div className="top">
        <span className="id">{task.identifier}</span>
        {marked && <MessagesSquare className="icon in-chat" aria-hidden />}
        {working && <span className="pulse" title={`${working} is working`} />}
        <span className="grow" />
        {computer && <ComputerLabel name={computer} title={runsOnText(computer)} />}
        {task.assigneeName && <Avatar name={task.assigneeName} kind={task.assigneeKind} size="sm" />}
      </div>
      <div className="title">{task.title}</div>
      {batch && <div className="batch" title={`In the batch ${batch}`}>{batch}</div>}
      {task.hold && (task.withLead ? <span className="badge live" title={withBadge(task.withCoordinator).title}>{withBadge(task.withCoordinator).text}</span> : <span className="badge needs">On hold</span>)}
    </div>
  );
});

/** HT-42: a column head's dot, by the column's kind (lib/boardCard.ts dotKind; the colours in components.css). */
function ColDot({ category }: { category: string }) {
  return <span className={`col-dot ${dotKind(category)}`} aria-hidden />;
}

/** HT-112: the head of a batch's cards in a lane: its name, and its state in words after the dot of its stage. */
function BatchHead({ batch }: { batch: BoardBatch }) {
  return (
    <div className="batch-head">
      <span className="batch-name" title={batch.name}>{batch.name}</span>
      <span className="batch-state"><ColDot category={STAGE_CATEGORY[batch.stage]} />{batch.state}</span>
    </div>
  );
}

/** GA-306: Move all (Deploy, to `target`) or Archive all (Done) in a column's head: it asks first, with the number of cards. */
function MoveAll({ state, target, cards, onGo }: { state: WorkflowState; target?: WorkflowState; cards: Task[]; onGo: () => void }) {
  const ids = cards.map((t) => t.identifier);
  const label = target ? `Move all to ${target.name}` : "Archive all";
  const ask = target ? askMoveAll(ids, state.name, target.name) : askArchiveAll(ids, state.name);
  return (
    <Popover label={label} align="right" button={() => (
      <button className="btn ghost sm icon-only" aria-label={label} title={label}>{target ? <ChevronsRight className="icon" /> : <Archive className="icon" />}</button>
    )}>
      {(close) => (
        <div className="bulk-ask">
          <p>{ask.question}</p>
          <div className="bulk-ask-acts">
            <button className="btn primary sm" onClick={() => { close(); onGo(); }}>{ask.go}</button>
            <button className="btn sm" onClick={close}>Cancel</button>
          </div>
        </div>
      )}
    </Popover>
  );
}

function Column({ state, ids, byId, rail, onToggleRail, onOpen, onArchive, working, members, shots, titleOf, compact, marked,
  target, onMoveMany, onArchiveMany, picked, onPick, onClear, runs, now, batchOf, teamTags, locked, computer }: {
  state: WorkflowState; ids: string[]; byId: Map<string, Task>; rail: boolean; working: Map<string, string>; members?: Member[]; shots?: Map<string, number>;
  teamTags?: Map<string, TeamTag>; locked?: ReadonlySet<string>; computer?: string;
  /** HT-42: the running cards' runs (task id → its CLI, model and start) and the time their minutes count to. */
  runs?: Map<string, CardRun>; now?: number;
  /** A card's title by its identifier, for the "Waits for" tooltips (GA-228). */
  titleOf: (identifier: string) => string | undefined;
  onToggleRail: (id: string) => void; onOpen: (id: string, e?: OpenEvent) => void; onArchive?: (task: Task) => void;
  compact?: boolean; marked?: ReadonlySet<string>;
  /** GA-306: where Deploy's Move all and Move to go (its next column, or the team's first Done). */
  target?: WorkflowState;
  onMoveMany?: (tasks: Task[], fromStateId: string, toStateId: string) => void; onArchiveMany?: (tasks: Task[]) => void;
  /** The column's ticked cards (null: none here), ticking one, and Clear selection. */
  picked: ReadonlySet<string> | null; onPick: (id: string, range: boolean) => void; onClear: () => void;
  /** HT-112: a card's batch, undefined for none: its cards together under its head. */
  batchOf: (id: string) => BoardBatch | undefined;
}) {
  // Only a card in Done can be archived (not Deploy, not Cancelled).
  const archive = state.category === "done" ? onArchive : undefined;
  // GA-306: Deploy's cards move to its target at once, Done's are archived at once; no other column, nor the compact board.
  const bulk = compact ? null
    : state.category === "deploy" && target && onMoveMany ? (cards: Task[]) => onMoveMany(cards, state.id, target.id)
    : state.category === "done" && onArchiveMany ? onArchiveMany : null;
  // HT-142: a viewer's shared cards (`locked`) are never among the cards Move all and Archive act on
  const cardsOf = (list: string[]) => list.filter((id) => !locked?.has(id)).map((id) => byId.get(id)).filter((t): t is Task => !!t);
  const { setNodeRef } = useDroppable({ id: state.id });
  const [shown, setShown] = useState(CAP);
  if (rail) {
    return (
      <div ref={setNodeRef} className="col rail" data-col={state.name} onClick={() => onToggleRail(state.id)} title={`Show ${state.name}`}>
        <div className="col-head"><ColDot category={state.category} /><span className="name">{state.name}</span><span className="n">{ids.length}</span></div>
      </div>
    );
  }
  const visible = ids.slice(0, shown);
  const card = (id: string) => {
    const t = byId.get(id);
    if (!t) return null;
    // a batch's name on its cards; its QA card's title ("Batch: <name>") says it already
    const of = batchOf(id);
    const batch = of && of.qaTaskId !== id ? of.name : undefined;
    if (compact) return <CompactCard key={id} task={t} onOpen={onOpen} marked={!!marked?.has(t.identifier)} working={working.get(id)} batch={batch} computer={computer} />;
    const waits = t.waitsFor?.length ? waitsTip(t.waitsFor, titleOf) : undefined;
    const run = runs?.get(id);
    // without a model of its own the run has its agent's
    const words = run ? runWords({ ...run, model: run.model || members?.find((m) => m.actorId === run.agentId)?.model }, now ?? Date.now()) : null;
    const badgeOf = agentBadge(t, members, run?.agentId ?? undefined);
    const who = (run?.agentId && members?.find((m) => m.actorId === run.agentId)?.name) || working.get(id) || t.assigneeName || undefined;
    const lock = !!locked?.has(id);
    return <Card key={id} task={t} onOpen={onOpen} onArchive={lock ? undefined : archive} working={working.get(id)} shots={shots?.get(id)} waitsFor={waits}
      onPick={bulk && !lock ? onPick : undefined} picked={!!sel?.has(id)} badge={badgeOf} badgeTip={who} runCli={words?.cli} runText={words?.text} batch={batch}
      team={teamTags?.get(id)} locked={lock} computer={computer} />;
  };
  // The note follows the column: your review, or who starts its cards (its agents when Auto, Run when Manual).
  const note = compact ? null : boardNote(state, members);
  const sel = bulk && picked ? picked : null;
  return (
    <div className={"col" + (sel ? " selecting" : "")} data-col={state.name}>
      <div className="col-head">
        {/* HT-42: the dot for its kind, the name in sentence case, the count, and Auto as a small tag; the note is the name's tooltip */}
        <ColDot category={state.category} /><span className="name" title={note ?? undefined}>{state.name}</span>
        <span className="n">{sel ? `${sel.size} selected` : <>{ids.length}{state.wipLimit ? ` / ${state.wipLimit}` : ""}</>}</span>
        {!compact && state.auto && takesAgents(state.category) && <span className="auto-tag" title={note ?? undefined}>Auto</span>}
        <span className="add">
          {sel ? (<>
            {/* a selection: its action, on exactly the ticked cards (the toast has Undo), and Clear selection */}
            <button className="btn primary sm" onClick={() => { bulk!(cardsOf(ids.filter((id) => sel.has(id)))); onClear(); }}>
              {state.category === "deploy" ? `Move to ${target!.name}` : "Archive"}</button>
            <button className="btn ghost sm icon-only" aria-label="Clear selection" title="Clear selection" onClick={onClear}><X className="icon" /></button>
          </>) : (<>
            {bulk && cardsOf(ids).length > 0 && (
              <MoveAll state={state} target={state.category === "deploy" ? target : undefined} cards={cardsOf(ids)} onGo={() => { bulk(cardsOf(ids)); onClear(); }} />
            )}
            {RAIL_CATEGORIES.has(state.category) && <button className="btn ghost sm" onClick={() => onToggleRail(state.id)}>Collapse</button>}
          </>)}
        </span>
      </div>
      <SortableContext id={state.id} items={visible} strategy={verticalListSortingStrategy}>
        <div ref={setNodeRef} className="col-body">
          {laneRuns(visible, batchOf).map((r, i, all) => {
            const cards = r.ids.map(card);
            if (!r.batch) return cards;
            // HT-112: a batch's cards together, under its name and state. Its key is the batch's (with how many of its groups
            // came before in this lane, should a card dragged in between split it for a moment).
            const before = all.slice(0, i).filter((x) => x.batch?.id === r.batch!.id).length;
            return (
              <div key={`batch:${r.batch.id}:${before}`} className="batch-group" role="group" data-batch={r.batch.name}
                aria-label={`Batch ${r.batch.name}: ${r.batch.state}`}>
                <BatchHead batch={r.batch} />{cards}
              </div>
            );
          })}
          {ids.length > shown && (
            <button className="show-more" onClick={() => setShown((s) => s + CAP)}>Show {Math.min(CAP, ids.length - shown)} more of {ids.length - shown}</button>
          )}
          {ids.length === 0 && <div className="col-empty">No tasks</div>}
        </div>
      </SortableContext>
    </div>
  );
}

export function Board({ tasks, states, onMove, onOpen, onArchive, onMoveMany, onArchiveMany, working = new Map(), members, shots, compact, marked,
  readOnly, runs, now, batches, teamTags, locked, computer }: {
  tasks: Task[]; states: WorkflowState[];
  /** HT-177: the computer the board's cards run on, when the window shows another computer ("linux pc"): each card has its
   *  small label. None on this computer's own board. */
  computer?: string;
  /** HT-142: the Teams tags of a shared project's cards, by task id (lib/teamTags). */
  teamTags?: Map<string, TeamTag>;
  /** HT-142: the cards of projects shared where your role is Viewer (lib/useTeams' useViewOnly): they don't drag, and
   *  Archive, Move all and the checkboxes leave them out. */
  locked?: ReadonlySet<string>;
  /** HT-112: the batches, by id (lib/batches.ts boardBatches; the same map until they change): in each lane a batch's cards
   *  sit together under its name and state. None: the board as before. */
  batches?: ReadonlyMap<string, BoardBatch>;
  /** HT-42: task id → its live run's CLI, model, start and agent: a running card's quiet line and badge. */
  runs?: Map<string, CardRun>;
  /** The time a run's minutes count to (ticks on the page), else now at each draw. */
  now?: number;
  /** GA-343 (the board view in Claude Desktop's chat): no card can be dragged. */
  readOnly?: boolean;
  /** task id → the newest round's screenshots of a card in Review (GA-185); the other columns show none. */
  shots?: Map<string, number>;
  /** The team's members, so an Auto column's note names its agents. */
  members?: Member[];
  /** task id → name of the agent working on it now */
  working?: Map<string, string>;
  onMove: (taskId: string, stateId: string, sortKey: string) => void;
  /** A click or Enter on a card; `e` says whether Ctrl (Cmd on macOS) was down. */
  onOpen: (taskId: string, e?: OpenEvent) => void;
  /** The Chat's Board tab (GA-298): compact columns and cards. */
  compact?: boolean;
  /** The cards marked as the chat's, by their ids (GA-259). */
  marked?: ReadonlySet<string>;
  /** Archive a card in a Done column (its button shows on hover and focus). */
  onArchive?: (task: Task) => void;
  /** GA-306 (the Tasks page's board): move these cards of Deploy, in board order, to Deploy's next column (Move all, a
   *  selection's Move to). */
  onMoveMany?: (tasks: Task[], fromStateId: string, toStateId: string) => void;
  /** GA-306: archive these cards of a Done column (Archive all, a selection's Archive). */
  onArchiveMany?: (tasks: Task[]) => void;
}) {
  const stateIds = states.map((s) => s.id);
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const byIdRef = useRef(byId);
  byIdRef.current = byId;
  // HT-112: a card's batch, and the lanes with each batch's cards together in its order (a drop's key still comes from the
  // cards next to it: lib/sortKey keyForDrop)
  const batchOf = (id: string) => { const b = byIdRef.current.get(id)?.batchId; return b ? batches?.get(b) : undefined; };
  const place = (list: Task[], ids: string[]): Cols => {
    const cols = groupByColumn(list, ids);
    if (!batches?.size) return cols;
    const of = new Map(list.map((t) => [t.id, t.batchId ? batches.get(t.batchId) : undefined]));
    return gatherBatches(cols, (id) => of.get(id));
  };
  const [cols, setCols] = useState<Cols>(() => place(tasks, stateIds));
  const colsRef = useRef(cols);
  colsRef.current = cols;
  const dragging = useRef<{ id: string; from: string; index: number } | null>(null);
  const [openRails, setOpenRails] = useState<Set<string>>(new Set());
  const titles = new Map(tasks.map((t) => [t.identifier, t.title]));
  const titleOf = (identifier: string) => titles.get(identifier);

  // Follow the data unless a card is in the air.
  const stateKey = stateIds.join(",");
  useEffect(() => {
    if (!dragging.current) setCols(place(tasks, stateKey.split(",")));
  }, [tasks, stateKey, batches]); // eslint-disable-line react-hooks/exhaustive-deps

  const pointer = useSensor(PointerSensor, { activationConstraint: { distance: 5 } });
  const sensors = useSensors(readOnly ? null : pointer);
  const findCol = (id: string) => (id in colsRef.current ? id : Object.keys(colsRef.current).find((k) => colsRef.current[k].includes(id)));
  const isRail = (stateId: string) => {
    const s = states.find((x) => x.id === stateId);
    return !!s && RAIL_CATEGORIES.has(s.category) && !openRails.has(stateId);
  };
  const isRailRef = useRef(isRail);
  isRailRef.current = isRail;

  const lastOverId = useRef<UniqueIdentifier | null>(null);
  const recentlyMoved = useRef(false);
  const collision: CollisionDetection = useCallback((args) => {
    const hits = pointerWithin(args);
    let overId = getFirstCollision(hits, "id");
    if (overId != null) {
      const items = colsRef.current[String(overId)];
      if (items && items.length > 0 && !isRailRef.current(String(overId))) {
        const inCol = new Set(items);
        overId = closestCenter({ ...args, droppableContainers: args.droppableContainers.filter((c) => inCol.has(String(c.id))) })[0]?.id ?? overId;
      }
      lastOverId.current = overId;
      return [{ id: overId }];
    }
    if (recentlyMoved.current && dragging.current) lastOverId.current = dragging.current.id;
    return lastOverId.current ? [{ id: lastOverId.current }] : [];
  }, []);
  useEffect(() => { requestAnimationFrame(() => { recentlyMoved.current = false; }); }, [cols]);

  const onDragOver = ({ active, over }: DragOverEvent) => {
    if (!over || over.id === active.id) return;
    const from = findCol(String(active.id)), to = findCol(String(over.id));
    if (!from || !to || from === to || recentlyMoved.current) return;
    recentlyMoved.current = true;
    setCols((prev) => {
      const a = prev[from].filter((x) => x !== active.id);
      const overIdx = prev[to].indexOf(String(over.id));
      const b = [...prev[to]];
      b.splice(isRailRef.current(to) ? 0 : overIdx >= 0 ? overIdx : b.length, 0, String(active.id));
      return { ...prev, [from]: a, [to]: b };
    });
  };

  const onDragEnd = ({ active, over }: DragEndEvent) => {
    const start = dragging.current;
    dragging.current = null;
    if (!start) return;
    const id = String(active.id);
    let next = colsRef.current;
    const to = findCol(id);
    if (over && to) {
      const overCol = findCol(String(over.id));
      if (overCol === to) {
        const oi = next[to].indexOf(id), ni = next[to].indexOf(String(over.id));
        if (ni >= 0 && oi !== ni) next = { ...next, [to]: arrayMove(next[to], oi, ni) };
      }
    }
    if (!to) { setCols(place(tasks, stateIds)); return; }
    setCols(next);
    const index = next[to].indexOf(id);
    if (to === start.from && index === start.index) return;
    const key = dropKey(next[to], id, (x) => byIdRef.current.get(x)?.sortKey ?? "a0");
    onMove(id, to, key);
  };

  const toggleRail = useCallback((id: string) => setOpenRails((s) => { const n = new Set(s); n.has(id) ? n.delete(id) : n.add(id); return n; }), []);

  // GA-306: the ticked cards. One column at a time: a card ticked in another column starts a new selection there.
  const [sel, setSel] = useState<Selection | null>(null);
  const pick = useCallback((id: string, range: boolean) => setSel((s) => {
    const col = Object.keys(colsRef.current).find((k) => colsRef.current[k].includes(id));
    if (!col) return s;
    if (!s || s.col !== col) return { col, ids: new Set([id]), last: id };
    const ids = new Set(s.ids);
    const order = colsRef.current[col];
    const from = s.last ? order.indexOf(s.last) : -1, to = order.indexOf(id);
    if (range && from >= 0 && from !== to) {
      // Shift+click: every card between the last one ticked and this one
      for (const x of order.slice(Math.min(from, to), Math.max(from, to) + 1)) ids.add(x);
      return { col, ids, last: id };
    }
    if (ids.delete(id)) return ids.size ? { col, ids, last: s.last === id ? null : s.last } : null;
    ids.add(id);
    return { col, ids, last: id };
  }), []);
  const clearSel = useCallback(() => setSel(null), []);
  // A card that leaves the column (a filter, a search, an agent's move) leaves the selection.
  useEffect(() => {
    if (dragging.current) return;
    setSel((s) => {
      if (!s) return s;
      const here = new Set(cols[s.col] ?? []);
      if ([...s.ids].every((id) => here.has(id))) return s;
      const ids = new Set([...s.ids].filter((id) => here.has(id)));
      return ids.size ? { col: s.col, ids, last: s.last && here.has(s.last) ? s.last : null } : null;
    });
  }, [cols]);
  // Escape clears it.
  const selecting = !!sel;
  useEffect(() => {
    if (!selecting) return;
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") setSel(null); };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [selecting]);
  // Deploy's Move all and Move to go to its next column; without one, to the team's first Done column.
  const targetOf = (s: WorkflowState) => (s.category !== "deploy" ? undefined
    : states.find((x) => x.id === s.nextStateId) ?? states.find((x) => x.category === "done"));

  return (
    <DndContext sensors={sensors} collisionDetection={collision} measuring={{ droppable: { strategy: MeasuringStrategy.Always } }}
      onDragStart={({ active }) => {
        const from = findCol(String(active.id)) ?? "";
        dragging.current = { id: String(active.id), from, index: colsRef.current[from]?.indexOf(String(active.id)) ?? -1 };
      }}
      onDragCancel={() => { dragging.current = null; setCols(place(tasks, stateIds)); }}
      onDragOver={onDragOver}
      onDragEnd={onDragEnd}>
      <div className={compact ? "board compact" : "board"}>
        {states.map((s) => (
          <Column key={s.id} state={s} ids={cols[s.id] ?? []} byId={byId} rail={isRail(s.id)} onToggleRail={toggleRail} onOpen={onOpen} onArchive={onArchive} working={working} members={members} shots={shots} titleOf={titleOf} teamTags={teamTags} locked={locked} computer={computer}
            compact={compact} marked={marked} target={targetOf(s)} onMoveMany={onMoveMany} onArchiveMany={onArchiveMany}
            picked={sel?.col === s.id ? sel.ids : null} onPick={pick} onClear={clearSel} runs={runs} now={now} batchOf={batchOf} />
        ))}
      </div>
    </DndContext>
  );
}
