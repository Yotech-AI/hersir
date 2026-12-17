import type { DayStat, LeadAnswer, Run, RunOutcome, SeqEvent } from "../types";

/** History from run_events plus live run-events messages: one copy per seq, oldest first, newest `cap` kept. */
export function mergeEvents(a: SeqEvent[], b: SeqEvent[], cap = 500): SeqEvent[] {
  const bySeq = new Map<number, SeqEvent>();
  for (const e of [...a, ...b]) if (!bySeq.has(e.seq)) bySeq.set(e.seq, e);
  return [...bySeq.values()].sort((x, y) => x.seq - y.seq).slice(-cap);
}

export function formatCost(micros: number): string {
  return `$${(micros / 1_000_000).toFixed(2)}`;
}

export function formatTokens(n: number): string {
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${Math.round(n / 1000)}k`;
  return `${(n / 1_000_000).toFixed(1)}M`;
}

/** HT-11: "80% from cache": the share of a run's input tokens its CLI read from the prompt cache, or null when it read none
 *  (or didn't say). Under 1% that isn't 0 reads "<1% from cache". */
export function fromCache(r: { inputTokens: number; cacheReadTokens?: number | null }): string | null {
  const cached = r.cacheReadTokens ?? 0;
  if (cached <= 0 || r.inputTokens <= 0) return null;
  const pct = Math.min(100, Math.round((cached / r.inputTokens) * 100));
  return pct < 1 ? "<1% from cache" : `${pct}% from cache`;
}

export function elapsed(from: number, to: number): string {
  const s = Math.max(0, Math.round((to - from) / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}

/** Paste into a terminal to continue the agent's session by hand. */
export function resumeCommand(worktree: string, sessionId: string): string {
  return `cd '${worktree.replaceAll("'", "'\\''")}' && claude --resume ${sessionId}`;
}

const OUTCOME_TEXT: Record<RunOutcome, string> = {
  ready_for_testing: "Ready for testing", qa_pass: "QA passed", qa_fail: "QA failed", needs_decision: "Needs your decision",
  deployed: "Deployed", no_result: "Ended without a result", error: "Failed",
};
const STATUS_TEXT: Record<string, string> = { timed_out: "Hit a limit", failed: "Failed", running: "Running", queued: "Starting", succeeded: "Done" };

/** A run's badge: teal while it works (the design system keeps teal for that), then how it ended. */
export function badgeOf(r: Run): { cls: string; text: string } {
  if (r.status === "running" || r.status === "queued") return { cls: "live", text: STATUS_TEXT[r.status] };
  if (r.status === "cancelled") return { cls: "", text: "stopped" };
  if (r.status === "timed_out") return { cls: "warn", text: STATUS_TEXT.timed_out };
  // GA-70: a question the Team Lead has, or answered, doesn't need you (teal while it works on it).
  // HT-56: a question its project's Coordinator has names it ("With HT Coordinator"); the Chief's stays "With the Chief".
  if (r.outcome === "needs_decision" && (r.lead?.state === "asking" || r.lead?.state === "answering")) return { cls: "live", text: withText(r.lead.coordinator) };
  if (r.outcome === "needs_decision" && r.lead?.state === "answered") return { cls: "ok", text: `${r.lead.coordinator || "Chief"} answered` };
  const ok = r.status === "succeeded" && r.outcome !== "no_result";
  const cls = r.outcome === "needs_decision" || r.outcome === "qa_fail" ? "needs" : ok ? "ok" : "fail";
  const text = r.trigger === "chat" && r.status === "succeeded" ? "answered" : (r.outcome ? OUTCOME_TEXT[r.outcome] : undefined) ?? STATUS_TEXT[r.status] ?? r.status;
  return { cls, text };
}

/** The share of a day's finished runs that succeeded; null when none finished (running runs don't count). */
export function dayRate(d: DayStat): number | null {
  const finished = d.succeeded + d.failed;
  return finished === 0 ? null : d.succeeded / finished;
}

/** Why a run ended the way it did, in full; null for a run that reported its result. */
export function runReason(r: Run): string | null {
  if (r.error) return r.error;
  if (r.status === "cancelled") return "Stopped before it finished.";
  if (r.outcome === "no_result") return "It ended without reporting a result (no HERSIR_RESULT line), so the card went back for another try or on hold.";
  if (r.status === "failed" || r.status === "timed_out" || r.outcome === "error") return "It failed with no error message. Its output below shows how far it got.";
  return null;
}

/** Gizai's notes in a run's output are warnings (a folder or MCP server left out, a push that failed), except what
 * Gizai pushed after the run (GA-56), which is good news. Runs from before GA-232 say Gizai, later ones Hersir. */
export function noteIsGood(text: string): boolean {
  return /^(Hersir|Gizai) pushed /.test(text);
}

/** The agent's last words in a run, without the result line (HERSIR_RESULT, or GIZAI_RESULT before GA-434). */
export function lastAgentText(events: SeqEvent[]): string | null {
  for (let i = events.length - 1; i >= 0; i--) {
    const e = events[i].event;
    if (e.kind !== "text") continue;
    const t = e.text.replace(/^(?:HERSIR|GIZAI)_RESULT:.*$/m, "").trim();
    if (t) return t;
  }
  return null;
}

const TRIGGER_TEXT: Record<string, string> = {
  manual: "Manual", routed: "Heartbeat", assigned: "Assigned", chat: "Chat", board_check: "Board check", nudge: "Continue", result_nudge: "Nudge",
  question: "Question",
};

/** HT-56: who has a card's or a run's question, as a sentence names it: its project's Coordinator by name ("HT Coordinator"),
 *  else the Chief ("the Chief"; a project without a Coordinator). `coordinator`: `Task.withCoordinator` or `LeadAnswer.coordinator`. */
export function questionWith(coordinator?: string | null): string {
  return coordinator || "the Chief";
}

/** HT-56: "With HT Coordinator" while a project's Coordinator has the question, "With the Chief" while the Chief has it. */
export function withText(coordinator?: string | null): string {
  return `With ${questionWith(coordinator)}`;
}

/** HT-56: the hover text of a "With …" badge: "HT Coordinator answers it, or asks you in the chat"; the Chief's "The Chief answers
 *  it, or asks you in the chat". */
export function withTitle(coordinator?: string | null): string {
  return `${coordinator || "The Chief"} answers it, or asks you in the chat`;
}

/** HT-56: the board's and the list's badge while a card's question is with the Chief or a Coordinator: "Coordinator" with the
 *  title "Its question is with HT Coordinator", else "Chief" with "Its question is with the Chief". */
export function withBadge(coordinator?: string | null): { text: string; title: string } {
  return { text: coordinator ? "Coordinator" : "Chief", title: `Its question is with ${questionWith(coordinator)}` };
}

/** What the Chief, or the project's Coordinator that took it (HT-56), did with a run's question (GA-70), in a few words:
 *  "With the Chief", "Chief answered", "Chief escalated to you: <why>"; "With HT Coordinator", "HT Coordinator answered",
 *  "HT Coordinator escalated to you: <why>". */
export function leadText(l: LeadAnswer): string {
  const who = l.coordinator || "Chief";
  const the = questionWith(l.coordinator);
  switch (l.state) {
    case "asking": return withText(l.coordinator);
    case "answering": return `${who} answered; the agent carries on`;
    case "answered": return `${who} answered`;
    case "escalated": return `${who} escalated to you${l.reason ? `: ${l.reason}` : ""}`;
    case "dropped": return `${l.coordinator || "The Chief"} stopped: the card moved on first`;
    case "skipped": return `Went to you: ${the} can't look at questions here${l.reason ? ` (${l.reason})` : ""}`;
    case "limit": return `Went to you: ${l.reason ?? `${the}'s limit for this card`}`;
    default: return who;
  }
}

/** What started a run, in a word: a Continue (yours, the Team Lead's or Done, continue) is "Continue", and Gizai's own
 *  nudge after a run ended without its result line is "Nudge" (trigger result_nudge; an older nudge was recorded as a
 *  Continue, and is told apart by `nudged`). */
export function triggerName(r: Pick<Run, "trigger" | "nudged">): string {
  if (r.nudged) return TRIGGER_TEXT.result_nudge;
  return TRIGGER_TEXT[r.trigger] ?? r.trigger;
}

/** A run that stopped part-way after doing some work: Continue resumes its session in its worktree. */
export function canContinue(r: Run): boolean {
  const stopped = ["timed_out", "failed", "cancelled"].includes(r.status) || (r.status === "succeeded" && r.outcome === "no_result");
  return stopped && !!r.sessionId && !!r.worktreePath && r.costUsdMicros > 0;
}

export function toolCalls(events: SeqEvent[]): number {
  return events.filter((e) => e.event.kind === "tool_use").length;
}

/** How many commits a run made, in words: "No commits", "1 commit", "2 commits". */
export function commitCount(n: number): string {
  return n === 0 ? "No commits" : n === 1 ? "1 commit" : `${n} commits`;
}
