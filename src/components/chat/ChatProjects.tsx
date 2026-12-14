// HT-26: the Projects tab of the side panel beside the chat (Figma frames 02 and 03), always its first tab: a block per
// project, in the status bar's order (statusBar: asks, on hold, working and testing, review, idle).
// - A block: the state's dot, the name, its state ("working · 10 min", "2 to review", "idle"); while it runs the CLI's badge
//   and "Opus 5.5 · High"; its cards in In progress and Testing (as the board has them, live), then those in Review, each a
//   row: id, title on one line, the column as a chip, and the agent's two letters (FE, BE, QA), or the pull request's
//   number for a card in Review; then one quiet line with the newest step of its runs: "Frontend Agent · WEB-41 · Edit:
//   src/components/Header.tsx". A project with nothing at work: "4 cards in Backlog · nothing in progress".
// - A click on a block's head opens it (one at a time; a click on its chip in the status bar does too): under the rows,
//   the chosen card's branch and the live log of its newest run, a line per step with its time, newest last, with the
//   agent's own words between the steps; a block's foot: "WEB-41 · Frontend Agent · run 1 · 84k tokens", Open card and Stop
//   while it runs. A click on a row chooses its card.
// - The foot of the tab: "Today 1 h 42 min · 1.2M tokens" and the link Usage.
// - HT-41 (Figma frame 02): the tab's icon is a folder. Each block is raised, a 1px line, radius 10, 8 apart; its head row
//   has the CLI's badge, the model and the chevron at the right; a row's column is a chip in its column's colour (In
//   progress accent, Testing violet, Review success); the newest step sits in a sunk strip; the foot's Usage has a ›.
// - HT-48: under its head, a line for the project's Coordinator ("Coordinator idle", "Coordinator working on: <the request's
//   first line>", "Coordinator waits for you"), kept live, with Open: its conversation in a side panel tab (CoordinatorChat.tsx).
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Folder, Square, X } from "lucide-react";
import { getTeam, listRuns, listTasks, listTeams, statusBar, stopRun, workBetween } from "../../api";
import type { CoordinatorState, Member, ProjectStatus, Task, WorkflowState } from "../../types";
import { go, href } from "../../router";
import { useData } from "../../lib/useData";
import { useLiveRuns } from "../../lib/useLiveRuns";
import { useClock } from "../../lib/windowFocus";
import { useDrawer } from "../../lib/drawers";
import { isWebApp } from "../../lib/webApp";
import { pullNumber } from "../../lib/pulls";
import { stepTab } from "../../lib/editor";
import { runNumber } from "../../lib/chatCard";
import { cliLetter, modelText } from "../../lib/statusBar";
import {
  blockCards, blockState, boardColumnOrder, idleLine, newestLine, rowAgent, runFoot, stepTime, todayRange, todayText, type Step,
} from "../../lib/chatProjects";
import { stepsOf, useRunSteps } from "../../lib/runSteps";
import { openCardTab, openCoordinatorTab, openProjectIn, PROJECTS_TAB, showSideTab, tabKey, useProjectOpened } from "../../lib/chatSide";
import { coordinatorLine, coordinatorName, useCoordinators } from "../../lib/coordinators";

const KEY = tabKey({ kind: "projects", id: PROJECTS_TAB });

/** The Projects tab in the side panel's header: a folder and "Projects" (HT-41). ← and → go to the tab beside it, middle
 *  click and × close it. */
export function ProjectsTab({ on, keys, close }: { on: boolean; keys: string[]; close: () => void }) {
  return (
    <div className="ed-tab projects-tab" role="tab" data-tab={KEY} tabIndex={on ? 0 : -1} aria-selected={on} title="Projects: what runs where"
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
      <Folder className="icon" />
      <span className="name">Projects</span>
      <button className="x" aria-label="Close Projects" title="Close (middle click)" tabIndex={-1}
        onClick={(e) => { e.stopPropagation(); close(); }}><X className="icon" /></button>
    </div>
  );
}

/** Every agent of every team, by its id (for a live run's name and two letters), and every team's columns (for the
 *  board's order of a block's cards). */
function useTeams(): { agents: Map<string, Member>; states: WorkflowState[] } {
  const { data } = useData(async () => {
    const teams = await listTeams();
    return Promise.all(teams.map((t) => getTeam(t.id)));
  }, [], { counts: false });
  return useMemo(() => ({
    agents: new Map((data ?? []).flatMap((t) => t.members).map((m) => [m.actorId, m])),
    states: (data ?? []).flatMap((t) => t.states ?? []),
  }), [data]);
}

/** The shown Projects tab's body. */
export function ChatProjectsBody() {
  const { data: status } = useData(() => statusBar());
  const { data: tasks } = useData(() => listTasks({}));
  const live = useLiveRuns();
  const { agents, states } = useTeams();
  const opened = useProjectOpened();
  const now = useClock(30_000);
  const drawer = useDrawer();
  const runIds = useMemo(() => live.map((r) => r.runId), [live]);
  useRunSteps(runIds);
  const coordinators = useCoordinators();
  const coordinatorOf = useMemo(() => new Map((coordinators ?? []).map((c) => [c.projectId, c])), [coordinators]);

  const all = tasks ?? [];
  const list = status ?? [];
  const liveOf = useMemo(() => new Map(live.map((r) => [r.taskId, r])), [live]);
  const columnOrder = useMemo(() => boardColumnOrder(states, all), [states, all]);
  if (!status || !tasks) return <div className="chat-side-body chat-projects" />;
  return (
    <div className="chat-projects">
      <div className="chat-projects-body">
        {list.length === 0 && (
          <div className="chat-projects-empty t-body">
            <p>No projects yet.</p>
            {!isWebApp() && <button type="button" className="btn sm" onClick={() => drawer({ kind: "project" })}>Add a project</button>}
          </div>
        )}
        {list.map((s) => (
          <ProjectBlock key={s.project.id} s={s} cards={blockCards(all, s.project.id, columnOrder)} tasks={all} now={now} open={opened === s.project.id}
            liveOf={liveOf} agents={agents} coordinator={coordinatorOf.get(s.project.id) ?? null} />
        ))}
      </div>
      <TodayFoot />
    </div>
  );
}

type LiveOf = Map<string, { runId: string; taskId: string; agentId: string }>;

/** One project's block; `open`: its log shows. */
function ProjectBlock({ s, cards, tasks, now, open, liveOf, agents, coordinator }: {
  s: ProjectStatus; cards: Task[]; tasks: Task[]; now: number; open: boolean; liveOf: LiveOf; agents: Map<string, Member>; coordinator: CoordinatorState | null;
}) {
  const model = modelText(s);
  const [picked, setPicked] = useState<string | null>(null);
  // the card whose log shows: the one picked, else the first at work now, else the first row
  const chosen = cards.find((t) => t.id === picked) ?? cards.find((t) => liveOf.has(t.id)) ?? cards[0] ?? null;
  // the newest step of the project's live runs
  const newest = (() => {
    let best: { step: Step; card: Task; agent: string } | null = null;
    for (const t of cards) {
      const r = liveOf.get(t.id);
      if (!r) continue;
      const steps = stepsOf(r.runId).filter((x) => x.kind === "tool");
      const last = steps[steps.length - 1];
      if (!last) continue;
      if (!best || (last.at ?? 0) >= (best.step.at ?? 0)) best = { step: last, card: t, agent: agents.get(r.agentId)?.name ?? "An agent" };
    }
    return best;
  })();
  const active = cards.some((t) => t.stateCategory !== "review");
  const toggle = () => openProjectIn(open ? null : s.project.id);
  const pick = (t: Task) => { setPicked(t.id); if (!open) openProjectIn(s.project.id); };

  return (
    <section className={`pj-block ${s.state}${open ? " open" : ""}`} aria-label={s.project.name} data-project={s.project.id}>
      <button type="button" className="pj-head" aria-expanded={open} onClick={toggle}>
        <span className="sb-dot" aria-hidden />
        <b className="pj-name">{s.project.name}</b>
        <span className="pj-state">{blockState(s, now)}</span>
        <span className="grow" />
        {/* HT-22: while it runs, the live runs' line; else the project's own line, or the agents' default */}
        {s.cliKind && <span className="sb-cli" title={s.account}>{cliLetter(s.cliKind, s.account)}</span>}
        {model && <span className="pj-model">{model}</span>}
        {open ? <ChevronDown className="icon" /> : <ChevronRight className="icon" />}
      </button>
      {coordinator && <CoordinatorRow c={coordinator} />}
      {cards.length > 0 && (
        <ul className="pj-cards">
          {cards.map((t) => (
            <li key={t.id}><CardRow t={t} live={liveOf.get(t.id) ?? null} agents={agents} chosen={open && chosen?.id === t.id} pick={() => pick(t)} /></li>
          ))}
        </ul>
      )}
      {!active && <p className="pj-quiet t-small">{idleLine(tasks, s.project.id)}</p>}
      {!open && newest && (
        <p className="pj-quiet pj-newest t-small" title={newest.step.text}>{newestLine(newest.agent, newest.card.identifier, newest.step.text)}</p>
      )}
      {open && chosen && <CardLog t={chosen} live={liveOf.get(chosen.id) ?? null} agents={agents} />}
    </section>
  );
}

/** HT-48: the project's Coordinator: what it does now, and Open, which shows its conversation in a side panel tab. */
function CoordinatorRow({ c }: { c: CoordinatorState }) {
  const line = coordinatorLine(c);
  return (
    <div className={`pj-coord t-small ${c.state}`}>
      <span className="what" title={line}>{line}</span>
      <button type="button" className="btn ghost sm" onClick={() => openCoordinatorTab(c.key)} title={`${coordinatorName(c.key)}'s conversation beside the chat`}
        aria-label={`Open ${coordinatorName(c.key)}`}>Open</button>
    </div>
  );
}

/** A card's row: id, title on one line, the column as a chip, and the agent's two letters (the pull request's number for a
 *  card in Review). A click chooses the card, so its log shows. */
function CardRow({ t, live, agents, chosen, pick }: { t: Task; live: { agentId: string } | null; agents: Map<string, Member>; chosen: boolean; pick: () => void }) {
  const review = t.stateCategory === "review";
  const agent = rowAgent(t, live ? agents.get(live.agentId) : null);
  const pr = t.prUrl ? pullNumber(t.prUrl) : null;
  return (
    <button type="button" className={`pj-card t-small${chosen ? " on" : ""}${live ? " live" : ""}`} aria-pressed={chosen} title={`${t.identifier}: ${t.title}`} onClick={pick}>
      <span className="t-id id">{t.identifier}</span>
      <span className="title">{t.title}</span>
      {review && pr != null && <span className="pr">#{pr}</span>}
      <span className={`pj-col ${t.stateCategory}`}>{t.stateName}</span>
      {!review && agent && <span className="pj-agent" title={agent.name}>{agent.badge}</span>}
    </button>
  );
}

/** An opened block's chosen card: its branch, the log of its newest run (the live one while it runs), and a foot with the
 *  run, Open card, and Stop while it runs. */
function CardLog({ t, live, agents }: { t: Task; live: { runId: string; agentId: string } | null; agents: Map<string, Member> }) {
  const { data: runs } = useData(() => listRuns(t.id), [t.id]);
  const runId = live?.runId ?? runs?.[0]?.id ?? null;
  useRunSteps(runId ? [runId] : []);
  const steps = stepsOf(runId);
  const run = runs?.find((r) => r.id === runId) ?? null;
  const agent = live ? agents.get(live.agentId)?.name ?? null : run?.agentName ?? null;
  const tokens = (runs ?? []).reduce((n, r) => n + r.inputTokens + r.outputTokens, 0);
  const n = runId && runs ? runNumber(runs, runId) : 0;
  const [stopping, setStopping] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { setErr(null); }, [t.id]);
  const stop = () => {
    if (!live) return;
    setErr(null);
    setStopping(live.runId);
    stopRun(live.runId).catch((e) => { setStopping(null); setErr(String(e).replace(/^Error:\s*/, "")); });
  };

  // newest last: the log stays at its end while you haven't scrolled up
  const box = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  useLayoutEffect(() => {
    const el = box.current;
    if (el && atEnd.current) el.scrollTop = el.scrollHeight;
  }, [steps.length, runId]);

  return (
    <div className="pj-log">
      {t.branch && <p className="pj-branch t-small"><code>{t.branch}</code></p>}
      <div ref={box} className={`pj-steps t-small${steps.some((x) => x.at != null) ? "" : " no-times"}`} role="log" aria-label={`${t.identifier}'s log`}
        onScroll={(e) => { const el = e.currentTarget; atEnd.current = el.scrollHeight - el.scrollTop - el.clientHeight < 8; }}>
        {!runId && runs && <p className="faint">No runs on {t.identifier} yet.</p>}
        {runId && steps.length === 0 && <p className="faint">{live ? "Starting…" : "Nothing in this run's log."}</p>}
        {steps.map((s, i) => (s.kind === "tool"
          ? <div key={i} className="step"><span className="at">{s.at != null ? stepTime(s.at) : ""}</span><span className="what">{s.text}</span></div>
          : <div key={i} className="words">{s.text}</div>))}
      </div>
      {err && <p className="err t-small" role="alert">{err}</p>}
      <div className="pj-log-foot t-small">
        <span className="what">{runFoot(t.identifier, agent, n, tokens)}</span>
        <span className="grow" />
        <button type="button" className="btn ghost sm" onClick={() => openCardTab(t.identifier)}>Open card</button>
        {live && (
          <button type="button" className="btn sm" disabled={stopping === live.runId} onClick={stop} title={`Stops ${agent ?? "the agent"} on ${t.identifier}`}>
            <Square className="icon" />{stopping === live.runId ? "Stopping…" : "Stop"}
          </button>
        )}
      </div>
    </div>
  );
}

/** The tab's foot: today's time and tokens, and the link to Usage. */
function TodayFoot() {
  const now = useClock(60_000);
  const { since, until } = todayRange(now);
  const { data } = useData(() => workBetween(since, until), [since]);
  return (
    <div className="chat-projects-foot t-small">
      <span>{data ? todayText(data.timeMs, data.inputTokens + data.outputTokens) : ""}</span>
      <span className="grow" />
      <a className="link" href={href({ page: "usage" })} onClick={(e) => { e.preventDefault(); go({ page: "usage" }); }}>Usage<ChevronRight className="icon" aria-hidden /></a>
    </div>
  );
}
