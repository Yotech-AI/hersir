// The task's properties panel (design system: PropertiesPanel). Values are popover pickers; changes save at once.
import { Check, X } from "lucide-react";
import { getProject, listTasks, moveTask, setTaskLabels, updateTask } from "../api";
import { href } from "../router";
import { relTime, textEnd } from "../lib/format";
import { keyBetween } from "../lib/sortKey";
import { files } from "../lib/changes";
import { cardShotsHint } from "../lib/screenshotSettings";
import { useData } from "../lib/useData";
import { HOLD_NAMES } from "../lib/holds";
import { withText, withTitle } from "../lib/runs";
import type { CardChanges, CardClaim, Person, Task, Team, WorkspaceMember } from "../types";
import { ASSIGN_HINT, membersOf, NOBODY_YET, roleLabel, takenValue } from "../lib/teams";
import { PRIORITY_NAMES, PriorityIcon, StatusIcon } from "./StatusIcon";
import { Avatar } from "./Avatar";
import { Popover } from "./Popover";
import { NewLabel } from "./NewLabel";
import { Diffstat } from "./changes/Diffstat";
import { BuildsOnRows } from "./BuildsOn";

const date = (ms: number) => new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
/** A hold reason longer than this shows its end: about two lines of the value column (some 30 characters a line). */
const REASON_CHARS = 60;

/** `readOnly` (an archived card): the values show, but nothing can be changed. `onReadComments`: the Hold row's "Read in
 *  comments" under a shortened reason. `changes`: the card's changes, counted under its branch (GA-112). `onWeb` (HT-138): a
 *  shared card on app.hersir.dev, where what only its computer has (Testing, Screenshots, Created, Updated) doesn't show and
 *  its project opens its board there. */
/** HT-142: a card of a project shared with a workspace: the workspace's name, its members (the assignee picker lists them,
 *  never agents: an agent is one computer's own), and the card's claim (Taken by; undefined while it's read). HT-171: on
 *  app.hersir.dev too, from Hersir Cloud's claims. */
export type TeamsProps = { workspace: string; members: WorkspaceMember[] | null; claim?: CardClaim | null;
  /** On app.hersir.dev: your actor id in the workspace, for Assign to me. */
  you?: string | null };

export function Properties({ task, team, people, onError, onClose, onReadComments, readOnly, changes, onWeb, teams }: {
  task: Task; team: Team; people: Person[]; onError: (msg: string) => void; onClose: () => void; onReadComments?: () => void; readOnly?: boolean;
  changes?: CardChanges | null; onWeb?: { projectHref: string } | null; teams?: TeamsProps | null;
}) {
  const run = (p: Promise<unknown>) => p.catch((e) => onError(String(e)));
  // The project's Screenshots switch, which Screenshots before Review follows until the card has its own (GA-185)
  const { data: project } = useData(() => (task.projectId ? getProject(task.projectId) : Promise.resolve(null)), [task.projectId]);
  // A value that opens its picker, or only shows when the card is read-only.
  const pick = (label: string, cls: string, value: React.ReactNode, menu: (close: () => void) => React.ReactNode, style?: React.CSSProperties) => readOnly
    ? <span className={`v${cls}`} style={style}>{value}</span>
    : <Popover label={label} button={() => <span className={`v editable${cls}`} role="button" tabIndex={0} style={style}>{value}</span>}>{menu}</Popover>;
  const agents = team.members.filter((m) => m.kind === "agent");
  const states = [...team.states].sort((a, b) => (a.sortKey < b.sortKey ? -1 : 1));
  const moveToColumn = async (stateId: string) => {
    const others = (await listTasks({ projectId: task.projectId })).filter((t) => t.stateId === stateId && t.id !== task.id);
    await moveTask(task.id, stateId, keyBetween(others.map((t) => t.sortKey).sort().pop() ?? null, null));
  };
  const toggleLabel = (id: string) => {
    const ids = task.labels.map((l) => l.id);
    run(setTaskLabels(task.id, ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id]));
  };
  const row = (k: string, v: React.ReactNode) => <div className="prop-row"><span className="k">{k}</span>{v}</div>;
  const testing = task.testing !== false; // on unless the card says off
  // Screenshots before Review: the card's own switch, else its project's (on until the project says, as a new one is)
  const ownShots = task.screenshots ?? null;
  const projectShots = project?.screenshots?.on;
  const projectName = task.projectName || project?.name || "the project";
  // A long hold reason is usually the agent's whole summary, which the comments show: only its end (the questions) here.
  const reasonEnd = task.holdReason ? textEnd(task.holdReason, REASON_CHARS) : null;
  return (
    <aside className="props" aria-label="Properties">
      <div className="props-head">Properties<button className="btn ghost sm icon-only" aria-label="Close properties" title="Close properties (])" onClick={onClose}><X className="icon" /></button></div>
      <div className="props-body">
        {row("Status", pick("Status", "", <><StatusIcon category={task.stateCategory} />{task.stateName}</>,
          (close) => states.map((s) => <button key={s.id} className="opt" onClick={() => { close(); run(moveToColumn(s.id)); }}><StatusIcon category={s.category} />{s.name}{s.id === task.stateId && <Check className="icon tick" />}</button>)))}
        {row("Priority", pick("Priority", "", <><PriorityIcon priority={task.priority} />{PRIORITY_NAMES[task.priority]}</>,
          (close) => [1, 2, 3, 4, 0].map((p) => <button key={p} className="opt" onClick={() => { close(); run(updateTask(task.id, { priority: p })); }}><PriorityIcon priority={p} />{PRIORITY_NAMES[p]}{p === task.priority && <Check className="icon tick" />}</button>)))}
        {!onWeb && row("Testing", <label className={`v${readOnly ? "" : " editable"} check`} title={testing ? "On: the QA Agent tests the card before Review" : "Off: the card skips Testing and goes straight to Review"}>
          <input type="checkbox" checked={testing} disabled={readOnly} onChange={(e) => run(updateTask(task.id, { testing: e.target.checked }))} />Test before Review</label>)}
        {!onWeb && <div className="prop-row prop-shots">
          <span className="k">Screenshots</span>
          <label className={`v${readOnly ? "" : " editable"} check`}>
            <input id="props-screenshots" type="checkbox" checked={ownShots ?? projectShots ?? true} disabled={readOnly} aria-describedby="props-screenshots-hint"
              onChange={(e) => run(updateTask(task.id, { screenshots: e.target.checked }))} />Screenshots before Review</label>
          <div className="prop-note">
            <span id="props-screenshots-hint">{cardShotsHint(ownShots, projectShots, projectName)}</span>
            {!readOnly && ownShots !== null && (
              <button type="button" className="btn ghost sm" title={`Follow ${projectName}’s Screenshots switch again`}
                onClick={() => run(updateTask(task.id, { screenshots: null }))}>{`Follow ${projectName}`}</button>
            )}
          </div>
        </div>}
        {/* HT-142: on app.hersir.dev a member edits a shared card, but its labels stay as the computers set them */}
        {onWeb ? row("Labels", <span className={`v${task.labels.length ? "" : " none"}`} style={{ flexWrap: "wrap" }}>
          {task.labels.length ? task.labels.map((l) => <span key={l.id} className="label-pill"><span className="dot" style={{ background: l.color ?? "var(--text-3)" }} />{l.name}</span>) : "No labels"}</span>)
        : row("Labels", pick("Labels", task.labels.length ? "" : " none",
          task.labels.length ? task.labels.map((l) => <span key={l.id} className="label-pill"><span className="dot" style={{ background: l.color ?? "var(--text-3)" }} />{l.name}</span>) : "No labels",
          () => (<>
            {team.labels.map((l) => { const on = task.labels.some((x) => x.id === l.id); return (
              <button key={l.id} className="opt" onClick={() => toggleLabel(l.id)}><span className="dot" style={{ width: 8, height: 8, borderRadius: "50%", background: l.color ?? "var(--text-3)" }} />{l.name}{on && <Check className="icon tick" />}</button>); })}
            {team.labels.length > 0 && <div className="sep" />}
            <NewLabel labels={team.labels} onCreated={(l) => setTaskLabels(task.id, [...task.labels.map((x) => x.id), l.id])} />
          </>),
          { flexWrap: "wrap" }))}
        {teams ? row("Assignee", pick("Assignee", task.assigneeName ? "" : " none",
          task.assigneeName ? <><Avatar name={task.assigneeName} kind={task.assigneeKind} size="sm" />{task.assigneeName}</> : "Unassigned",
          (close) => (<>
            {/* TD23: the workspace's members; a viewer can't take cards, so isn't offered */}
            <div className="pop-label">{membersOf(teams.workspace)}</div>
            {(teams.members ?? []).map((m) => {
              const viewer = m.role === "viewer";
              return (
                <button key={m.memberId} className="opt has-two" disabled={viewer} onClick={() => { close(); run(updateTask(task.id, { assigneeId: m.actorId })); }}>
                  <Avatar name={m.name} size="sm" />
                  <span className="two">{m.name}{m.isYou ? " (you)" : ""}<small>{viewer ? "Viewer: can't take cards" : roleLabel(m.role)}</small></span>
                  {task.assigneeId === m.actorId && <Check className="icon tick" />}
                </button>
              );
            })}
            {!teams.members && <div className="pop-empty">Loading…</div>}
            <div className="sep" />
            <button className="opt" onClick={() => { close(); run(updateTask(task.id, { assigneeId: "" })); }}><span className="faint">Unassigned</span>{!task.assigneeId && <Check className="icon tick" />}</button>
            <div className="sep" />
            <p className="pop-hint">{ASSIGN_HINT}</p>
          </>)))
        : row("Assignee", pick("Assignee", task.assigneeName ? "" : " none",
          task.assigneeName ? <><Avatar name={task.assigneeName} kind={task.assigneeKind} size="sm" />{task.assigneeName}</> : "Unassigned",
          (close) => (<>
            <button className="opt" onClick={() => { close(); run(updateTask(task.id, { assigneeId: "" })); }}>Unassigned{!task.assigneeId && <Check className="icon tick" />}</button>
            <div className="pop-label">People</div>
            {people.map((p) => <button key={p.id} className="opt" onClick={() => { close(); run(updateTask(task.id, { assigneeId: p.id })); }}><Avatar name={p.name} size="sm" />{p.name}{task.assigneeId === p.id && <Check className="icon tick" />}</button>)}
            {agents.length > 0 && <div className="pop-label">Agents</div>}
            {agents.map((a) => <button key={a.actorId} className="opt" onClick={() => { close(); run(updateTask(task.id, { assigneeId: a.actorId })); }}><Avatar name={a.name} kind="agent" size="sm" />{a.name}{task.assigneeId === a.actorId && <Check className="icon tick" />}</button>)}
          </>)))}
        {teams?.you && !readOnly && task.assigneeId !== teams.you && <div className="prop-row"><span className="k" />
          <span className="v"><button type="button" className="btn sm ghost" onClick={() => run(updateTask(task.id, { assigneeId: teams.you! }))}>Assign to me</button></span></div>}
        {teams && teams.claim !== undefined && row("Taken by", teams.claim ? <span className="v">{takenValue(teams.claim)}</span> : <span className="v none">{NOBODY_YET}</span>)}
        {row("Project", task.projectId ? <a className="v editable" href={onWeb?.projectHref ?? href({ page: "project", id: task.projectId })}><span className="dot" style={{ width: 9, height: 9, borderRadius: "50%", background: task.projectColor ?? "var(--text-3)" }} />{task.projectName}</a> : <span className="v none">None</span>)}
        {teams && row("Workspace", <span className="v">{teams.workspace}</span>)}
        {/* GA-228: the cards it builds on (it waits until they are merged) and the cards that build on it */}
        <BuildsOnRows task={task} readOnly={readOnly || !!onWeb} />
        {task.hold && row("Hold", <span className="v" style={{ flexDirection: "column", alignItems: "flex-start", gap: 6 }}>
          {/* GA-70: the question is with the Chief, or HT-56 with its project's Coordinator by name (an agent at work, so teal), not with you yet. */}
          {task.withLead ? <span className="badge live" title={withTitle(task.withCoordinator)}>{withText(task.withCoordinator)}</span>
            : <span className="badge needs">{HOLD_NAMES[task.hold] ?? task.hold}</span>}
          {task.holdReason && <span className="muted" style={{ fontSize: "var(--fs-sm)", overflowWrap: "anywhere" }} title={reasonEnd ? task.holdReason : undefined}>
            {reasonEnd ?? task.holdReason}</span>}
          {reasonEnd && onReadComments && <button className="link" style={{ color: "var(--accent)" }} onClick={onReadComments}>Read in comments</button>}
          {!readOnly && <button className="btn sm" onClick={() => run(updateTask(task.id, { hold: "" }))}>Clear hold</button>}</span>)}
        {row("Branch", task.branch ? <span className="v"><span className="id" style={{ color: "var(--text-2)", whiteSpace: "normal", wordBreak: "break-all" }}>{task.branch}</span></span> : <span className="v none">Set when an agent starts</span>)}
        {changes && changes.files.length > 0 && row("Changes", <a className="v" href={href({ page: "task", id: task.id, view: "changes" })} title="Show what this card changed">
          <Diffstat add={changes.additions} del={changes.deletions} /><span className="faint" style={{ fontSize: "var(--fs-sm)" }}>{files(changes.files.length)}</span></a>)}
        {!onWeb && <div className="props-sep" />}
        {!onWeb && row("Created", <span className="v" title={new Date(task.createdAt).toLocaleString("en-GB")}>{date(task.createdAt)}</span>)}
        {!onWeb && row("Updated", <span className="v" title={new Date(task.updatedAt).toLocaleString("en-GB")}>{relTime(task.updatedAt)}</span>)}
        {task.archivedAt && row("Archived", <span className="v" title={new Date(task.archivedAt).toLocaleString("en-GB")}>
          {date(task.archivedAt)}{task.archivedBy ? ` by ${task.archivedBy}` : ""}</span>)}
      </div>
    </aside>
  );
}
