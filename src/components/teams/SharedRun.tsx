// HT-142 (HT-f; HT-134's TD21–TD29; research 3.3 and phase 3's rules): the Agent run of a shared card on this computer.
// A shared card runs only on the computer that took it (HT-140), so before the usual Agent run (RunPanel) it says whose
// the card is, and offers Take where you may take it:
//
// - it waits for your Take (assigned to you, nobody holds it): the gold dot, "Assigned to you by Ana Ruiz" (HT-171: who,
//   from the card's activity), which of your agents start it here, "Nobody runs it before you take it." and Take, gold: the
//   one place gold `--needs` shows on a card (TD21);
// - nobody holds it and it isn't yours: "Nobody has taken it", and Take, plain (TD26), above the usual Agent run: a card made
//   here for you is this computer's without a Take (HT-140), so its Run stays;
// - Hersir Cloud can't be reached: "Take works once Hersir Cloud can be reached", Take off (TD24);
// - taken here: the usual Agent run, with "Taken by you on PC" and Release while no run goes (TD25);
// - taken by you on another computer: "Taken by you on MacBook", and your agents here leave it (TD28);
// - taken by someone else: "Taken by Ben Smit on MacBook", your agents leave it, and its log and worktree are on Ben's
//   MacBook (TD27); HT-171: while a run of theirs goes (its run summary, HT-136's, from Hersir Cloud's rows), "Frontend
//   Agent for Ben Smit is working · 12 min" with the teal dot, and "Taken by Ben Smit on MacBook · Claude Code, Opus 5.5"
//   (TD22);
// - a viewer: whose it is, and "You can only view Kade Logistics' projects.", nothing that writes (TD29).
//
// A Take refused because another computer took it first shows Hersir's sentence ("Taken by Ana on PC").
import { useEffect, useState } from "react";
import { CircleAlert, CloudOff, Eye, Hand, Monitor, Unlock } from "lucide-react";
import { cardRunSummaries, onRowsChanged, releaseCard, suggestAgent, takeCard } from "../../api";
import {
  assignedBy, cliSaid, firstName, runGoes, runIsThere, TAKE_ALONE, TAKE_NOBODY, TAKE_NOBODY_LINE, TAKE_OFFLINE, TAKE_OFFLINE_LINE, takenValue,
  teammateTaken, teammateWorking, tookFirstLine, viewerLine, yoursElsewhere, yoursElsewhereLine,
} from "../../lib/teams";
import { modelLabel, runningFor } from "../../lib/statusBar";
import { refreshClaim, useClaim, useMembers, useTeams, youIn, type SharedOf } from "../../lib/useTeams";
import { useLiveRuns } from "../../lib/useLiveRuns";
import type { CardClaim, ChangeEntry, RunSummary, Task, Team } from "../../types";
import { RunPanel } from "../RunPanel";
import { Notice } from "./Notice";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** A box as RunPanel's, titled Agent run. */
const Box = ({ children, actions }: { children: React.ReactNode; actions?: React.ReactNode }) => (
  <section className="run-card shared-run" aria-label="Agent run">
    <div className="run-head"><span className="title">Agent run</span></div>
    <div className="run-summary">{children}</div>
    {actions && <div className="run-actions">{actions}</div>}
  </section>
);

/** The claim's line: a dot or icon, a bold line and a second one. */
const Claim = ({ mark, title, line, end }: { mark: React.ReactNode; title: React.ReactNode; line?: React.ReactNode; end?: React.ReactNode }) => (
  <div className="claim">{mark}<div className="grow"><b>{title}</b>{line && <span>{line}</span>}</div>{end}</div>
);

/** HT-171: now, again every 30 seconds, so "· 12 min" counts on. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const tick = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(tick);
  }, []);
  return now;
}

/** HT-171: the card's run summaries, read again as they change (a teammate's run comes from Hersir Cloud's feed). Read only
 *  while `on` (another computer holds the card). */
export function useRunSummaries(taskId: string, on: boolean): RunSummary[] {
  const [runs, setRuns] = useState<RunSummary[]>([]);
  useEffect(() => {
    if (!on) { setRuns([]); return; }
    let alive = true;
    const read = () => { try { cardRunSummaries(taskId).then((r) => { if (alive) setRuns(r ?? []); }).catch(() => {}); } catch { /* not there */ } };
    read();
    let un: (() => void) | undefined;
    try {
      onRowsChanged((table) => { if (table === "run_summaries" || table === "runs") read(); })
        .then((f) => { if (alive) un = f; else f(); }).catch(() => {});
    } catch { /* not there */ }
    return () => { alive = false; un?.(); };
  }, [taskId, on]);
  return runs;
}

/** HT-171: the run of the claim's member going now on this card, from the run summaries; null when none goes. */
export const teammateRun = (runs: RunSummary[], claim: CardClaim): RunSummary | null =>
  runs.find((r) => runGoes(r.status, r.endedAt) && (r.memberId === claim.memberId || (!r.memberId && r.computerName === claim.deviceName))) ?? null;

/** The keys a card's assignee has in its activity: `assigneeId` for a change made here, `assignee_actor_id` (the
 *  column's) for a teammate's change pulled from Hersir Cloud. */
const ASSIGNEE_KEYS = ["assigneeId", "assignee_actor_id"] as const;

/** HT-171: who assigned the card to you, from its activity: the last change that set its assignee to one of `you`; null
 *  when it isn't known or you did it yourself. */
export function assigner(activity: ChangeEntry[] | null | undefined, you: Set<string>, yourNames: Set<string>): string | null {
  const list = (activity ?? []).filter((a) => a.table === "tasks");
  for (let i = list.length - 1; i >= 0; i--) {
    const d = (list[i]!.diff ?? {}) as Record<string, unknown>;
    const key = ASSIGNEE_KEYS.find((k) => k in d);
    if (!key) continue;
    const to = d[key];
    if (typeof to !== "string" || !you.has(to)) return null;
    const by = list[i]!.actorName?.trim();
    return by && !yourNames.has(by) ? by : null;
  }
  return null;
}

/** HT-171: the Agent run of a card another computer holds (TD22, TD27; TW44 on app.hersir.dev): while the holder's run goes
 *  (its run summary), "Frontend Agent for Ben Smit is working · 12 min" with the teal dot and "Taken by Ben Smit on MacBook
 *  · Claude Code, Opus 5.5"; else "Taken by Ben Smit on MacBook" and `line`. Then where its log and worktree are. */
export function HeldElsewhere({ claim, runs, line }: { claim: CardClaim; runs: RunSummary[]; line?: string }) {
  const now = useNow();
  const run = teammateRun(runs, claim);
  const there = <p className="run-local"><Monitor className="icon" aria-hidden="true" />{runIsThere(claim.memberName, claim.deviceName)}</p>;
  if (run) {
    return (
      <Box>
        <Claim mark={<span className="pulse" aria-hidden="true" />}
          title={teammateWorking(run.agentName, claim.memberName, runningFor(run.startedAt ?? now, now))}
          line={teammateTaken(claim.memberName, claim.deviceName, cliSaid(run.cli), modelLabel(run.model))} />
        {there}
      </Box>
    );
  }
  return (
    <Box>
      <Claim mark={<Hand className="icon" aria-hidden="true" />} title={`Taken by ${takenValue(claim)}`} line={line} />
      {there}
    </Box>
  );
}

export function SharedRun({ task, team, of, activity }: { task: Task; team: Team; of: SharedOf; activity?: ChangeEntry[] | null }) {
  const t = useTeams();
  const claim = useClaim(task.id, true);
  const members = useMembers(of.workspace.id);
  const theirs = !!claim && !claim.isYours && !youIn(t, of.workspace.id).has(claim.memberId);
  const summaries = useRunSummaries(task.id, theirs);
  const live = useLiveRuns().some((r) => r.taskId === task.id);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [agent, setAgent] = useState<string | null>(null);
  useEffect(() => { setErr(null); }, [task.id]);
  useEffect(() => {
    suggestAgent(task.id).then((id) => setAgent(team.members.find((m) => m.actorId === id)?.name ?? null)).catch(() => setAgent(null));
  }, [task.id, task.stateId, task.assigneeId, team]);

  const ws = of.workspace;
  const you = youIn(t, ws.id);
  const viewer = ws.role === "viewer";
  const act = (f: () => Promise<unknown>) => {
    setBusy(true);
    setErr(null);
    f().then(() => refreshClaim(task.id)).catch((e) => { setErr(why(e)); refreshClaim(task.id); }).finally(() => setBusy(false));
  };
  const take = () => act(() => takeCard(task.id));
  const release = () => act(() => releaseCard(task.id));
  const error = err && <div style={{ marginTop: 10 }}><Notice icon={CircleAlert} fail role="alert" title={err} /></div>;

  if (claim === undefined) return null;

  if (viewer) {
    return (
      <Box>
        <Claim mark={<Eye className="icon" aria-hidden="true" />} title={claim ? `Taken by ${takenValue(claim)}` : TAKE_NOBODY} line={viewerLine(ws.name)} />
      </Box>
    );
  }

  // taken here, or a run of it goes here: the usual Agent run, with whose it is
  if (claim?.isYours || live) {
    const line = claim ? `Taken by ${takenValue(claim)}` : null;
    return (
      <>
        {line && (
          <div className="claim shared-claim-line">
            <span className={live ? "d live" : "d off"} aria-hidden="true" />
            <div className="grow"><span>{line}</span></div>
            {!live && <button type="button" className="btn sm ghost" disabled={busy} onClick={release}
              title="Your agents leave it until someone takes it again"><Unlock className="icon" />Release</button>}
          </div>
        )}
        {error}
        <RunPanel task={task} team={team} />
      </>
    );
  }

  if (claim && you.has(claim.memberId)) {
    return (
      <Box>
        <Claim mark={<span className="ring" aria-hidden="true" />} title={yoursElsewhere(claim.deviceName)} line={yoursElsewhereLine(null, claim.deviceName)} />
      </Box>
    );
  }

  // another member holds it: their run while it goes (TD22), else whose it is (TD27)
  if (claim) return <HeldElsewhere claim={claim} runs={summaries} line={tookFirstLine(firstName(claim.memberName))} />;

  // nobody holds it
  const runs = agent ? `${agent}, on ${task.stateName}` : null;
  if (t.cloud === "offline") {
    return (
      <Box actions={<button type="button" className="btn sm take" disabled><Hand className="icon" />Take</button>}>
        <Claim mark={<CloudOff className="icon" aria-hidden="true" />} title={TAKE_OFFLINE} line={TAKE_OFFLINE_LINE} />
      </Box>
    );
  }
  const mine = !!task.assigneeId && you.has(task.assigneeId);
  if (mine) {
    const yourNames = new Set((members ?? []).filter((m) => m.isYou).map((m) => m.name));
    const by = assigner(activity, you, yourNames);
    return (
      <Box actions={<>
        <span className="grow faint">{TAKE_ALONE}</span>
        <button type="button" className="btn sm take" disabled={busy} onClick={take}><Hand className="icon" />Take</button>
      </>}>
        <Claim mark={<span className="d needs" aria-hidden="true" />} title={assignedBy(by)}
          line={runs ? `Your agents start it on this computer: ${runs}.` : "Your agents start it on this computer once you take it."} />
        {error}
      </Box>
    );
  }
  // nobody's (TD26): Take, above the usual Agent run: a card made on this computer for you is this computer's without a
  // Take (HT-140), so Run stays; for another card Hersir refuses Run with its sentence until it is taken
  return (
    <>
      <div className="claim shared-claim-line">
        <span className="ring" aria-hidden="true" />
        <div className="grow"><b>{TAKE_NOBODY}</b><span>{runs ? `${TAKE_NOBODY_LINE} Runs ${runs}.` : TAKE_NOBODY_LINE}</span></div>
        <button type="button" className="btn sm" disabled={busy} onClick={take}><Hand className="icon" />Take</button>
      </div>
      {error}
      <RunPanel task={task} team={team} />
    </>
  );
}
