// HT-142 (HT-f; HT-134's TD21–TD29; research 3.3 and phase 3's rules): the Agent run of a shared card on this computer.
// A shared card runs only on the computer that took it (HT-140), so before the usual Agent run (RunPanel) it says whose
// the card is, and offers Take where you may take it:
//
// - it waits for your Take (assigned to you, nobody holds it): the gold dot, "Assigned to you", which of your agents start
//   it here, "Nobody runs it before you take it." and Take, gold: the one place gold `--needs` shows on a card (TD21);
// - nobody holds it and it isn't yours: "Nobody has taken it", and Take, plain (TD26), above the usual Agent run: a card made
//   here for you is this computer's without a Take (HT-140), so its Run stays;
// - Hersir Cloud can't be reached: "Take works once Hersir Cloud can be reached", Take off (TD24);
// - taken here: the usual Agent run, with "Taken by you on PC" and Release while no run goes (TD25);
// - taken by you on another computer: "Taken by you on MacBook", and your agents here leave it (TD28);
// - taken by someone else: "Taken by Ben Smit on MacBook", your agents leave it, and its log and worktree are on Ben's
//   MacBook (TD22, TD27);
// - a viewer: whose it is, and "You can only view Kade Logistics' projects.", nothing that writes (TD29).
//
// A Take refused because another computer took it first shows Hersir's sentence ("Taken by Ana on PC").
import { useEffect, useState } from "react";
import { CircleAlert, CloudOff, Eye, Hand, Monitor, Unlock } from "lucide-react";
import { releaseCard, suggestAgent, takeCard } from "../../api";
import {
  firstName, TAKE_ALONE, TAKE_NOBODY, TAKE_NOBODY_LINE, TAKE_OFFLINE, TAKE_OFFLINE_LINE, takenValue, tookFirstLine, viewerLine, yoursElsewhere,
  yoursElsewhereLine,
} from "../../lib/teams";
import { refreshClaim, useClaim, useMembers, useTeams, youIn, type SharedOf } from "../../lib/useTeams";
import { useLiveRuns } from "../../lib/useLiveRuns";
import type { Task, Team } from "../../types";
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

export function SharedRun({ task, team, of }: { task: Task; team: Team; of: SharedOf }) {
  const t = useTeams();
  const claim = useClaim(task.id, true);
  useMembers(of.workspace.id);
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

  if (claim) {
    const first = firstName(claim.memberName);
    return (
      <Box>
        <Claim mark={<Hand className="icon" aria-hidden="true" />} title={`Taken by ${takenValue(claim)}`} line={tookFirstLine(first)} />
        <p className="run-local"><Monitor className="icon" aria-hidden="true" />{`The run's log, the worktree and the editor are on ${first}'s ${claim.deviceName}.`}</p>
      </Box>
    );
  }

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
    return (
      <Box actions={<>
        <span className="grow faint">{TAKE_ALONE}</span>
        <button type="button" className="btn sm take" disabled={busy} onClick={take}><Hand className="icon" />Take</button>
      </>}>
        <Claim mark={<span className="d needs" aria-hidden="true" />} title="Assigned to you"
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
