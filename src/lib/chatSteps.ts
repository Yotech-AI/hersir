// HT-61: the working line under an answer of the Chief's or a Coordinator's: what it does now and for how long, and once the
// answer has had more than one step, how long the whole answer took. Pure, so it is tested.
import { isHersirTool, toolName } from "./chat";
import type { ChatStatus, ChatStep } from "../types";

/** What the line knows of the answer: when it started, what it does and since when (ms since 1970), and its tool. */
export type LiveStep = { startedAt: number; step: ChatStep; stepSince: number; stepTool?: string | null };

/** A time on the line: "12 s", "1 min 20 s", "2 min", and from 10 minutes whole minutes only: "12 min". */
export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60), rest = s % 60;
  return m >= 10 || rest === 0 ? `${m} min` : `${m} min ${rest} s`;
}

/** A tool in words, as the chat names it: Hersir's own by its name in words ("mcp__hersir__create_task" → "create task"), a
 *  tool of another MCP server with its server ("search on the otus server"), Claude Code's own by its name ("Bash"). */
export function toolWords(raw?: string | null): string {
  if (!raw) return "a tool";
  if (isHersirTool(raw)) return toolName(raw).replace(/_/g, " ");
  const m = /^mcp__(.+?)__(.+)$/.exec(raw);
  if (m) return `${m[2].replace(/_/g, " ")} on the ${m[1]} server`;
  return raw;
}

const WORDS: Record<ChatStep, string> = {
  starting: "Starting Claude Code",
  thinking: "Thinking",
  writing: "Writing",
  tool: "Running",
  compacting: "Compacting the conversation",
  asking: "Waiting for your OK below",
  retrying: "The API is busy, trying again",
};

/** A step in words: "Thinking", "Running Bash", "Waiting for your OK below". */
export function stepWords(step: ChatStep, tool?: string | null): string {
  return step === "tool" ? `${WORDS.tool} ${toolWords(tool)}` : WORDS[step] ?? WORDS.thinking;
}

/** The line at `now`: the step and its time ("Running Bash · 8 s"), and the whole answer's time ("1 min 3 s in all") once the
 *  answer had a step before this one that took a second or more; null before that. */
export function stepLine(s: LiveStep, now: number): { text: string; total: string | null } {
  const text = `${stepWords(s.step, s.stepTool)} · ${elapsed(now - s.stepSince)}`;
  const total = s.stepSince - s.startedAt >= 1000 ? `${elapsed(now - s.startedAt)} in all` : null;
  return { text, total };
}

/** What `chatLive` says of the answer (none: the chat doesn't answer). One the line heard of later (a step event since) stays. */
export function fromStatus(cur: LiveStep | null, s: ChatStatus | undefined): LiveStep | null {
  if (!s) return null;
  if (cur && cur.stepSince > s.stepSince) return cur;
  return { startedAt: s.startedAt, step: s.step, stepSince: s.stepSince, stepTool: s.stepTool ?? null };
}

/** A step event (`kind: "step"`) on what the line knew. An older one than it knew changes nothing. "starting" after another
 *  step is the next answer (to messages queued meanwhile): its time counts from then. Without a start known yet, the step's. */
export function withStep(cur: LiveStep | null, e: { step: ChatStep; stepSince: number; stepTool?: string | null }): LiveStep {
  if (cur && e.stepSince < cur.stepSince) return cur;
  const next = !cur || (e.step === "starting" && cur.step !== "starting");
  return { startedAt: next ? e.stepSince : cur.startedAt, step: e.step, stepSince: e.stepSince, stepTool: e.stepTool ?? null };
}
