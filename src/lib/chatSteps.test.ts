// HT-61 QA: the working line under an answer of the Chief's or a Coordinator's (lib/chatSteps): the step in words, how long it
// has taken ("12 s", "1 min 20 s", from 10 min "12 min"), counting every second, and once the answer had a step before this
// one, how long the whole answer took. And how the line keeps what it knows from chat_live and the step events.
import { describe, expect, it } from "vitest";
import { elapsed, fromStatus, stepLine, stepWords, toolWords, withStep, type LiveStep } from "./chatSteps";
import type { ChatStatus, ChatStep } from "../types";

const S = 1000, MIN = 60 * S;
const T0 = 1_797_069_600_000;
/** The line `ms` after the step started, the answer having started `before` ms before the step. */
const line = (step: ChatStep | null, ms: number, before = 0, tool?: string) =>
  stepLine({ startedAt: T0 - before, step, stepSince: T0, stepTool: tool }, T0 + ms);
const said = (l: { text: string; total: string | null }) => l.text + (l.total ? ` · ${l.total}` : "");

describe("a time on the line", () => {
  it("is seconds under a minute, minutes and seconds under 10 minutes, and whole minutes from 10 minutes", () => {
    for (const [ms, words] of [
      [0, "0 s"], [999, "0 s"], [1 * S, "1 s"], [12 * S, "12 s"], [59 * S + 999, "59 s"],
      [MIN, "1 min"], [MIN + 20 * S, "1 min 20 s"], [2 * MIN, "2 min"], [9 * MIN + 59 * S, "9 min 59 s"],
      [10 * MIN, "10 min"], [10 * MIN + 30 * S, "10 min"], [12 * MIN + 40 * S, "12 min"], [75 * MIN, "75 min"],
    ] as const) expect(elapsed(ms), `${ms} ms`).toBe(words);
  });

  it("is never below 0 s (a clock a little behind the computer's)", () => {
    expect(elapsed(-2500)).toBe("0 s");
  });
});

describe("the step in words", () => {
  it("names each step as the card says", () => {
    expect(stepWords("starting")).toBe("Starting Claude Code");
    expect(stepWords("thinking")).toBe("Thinking");
    expect(stepWords("writing")).toBe("Writing");
    expect(stepWords("tool", "Bash")).toBe("Running Bash");
    expect(stepWords("compacting")).toBe("Compacting the conversation");
    expect(stepWords("asking", "Bash")).toBe("Waiting for your OK below");
    expect(stepWords("retrying")).toBe("The API is busy, trying again");
  });

  it("says Working while the chat doesn't know the step yet, or a Hersir from before says none", () => {
    expect(stepWords(null)).toBe("Working");
    expect(stepWords("something new" as ChatStep)).toBe("Working");
  });

  it("names a tool in words: Hersir's own without its prefix, another server's with its server, Claude Code's own as it is", () => {
    expect(toolWords("Bash")).toBe("Bash");
    expect(toolWords("WebFetch")).toBe("WebFetch");
    expect(toolWords("mcp__hersir__create_task")).toBe("create task");
    expect(toolWords("mcp__gizai__get_overview")).toBe("get overview");
    expect(toolWords("mcp__otus__get_card")).toBe("get card on the otus server");
    expect(toolWords(null)).toBe("a tool");
    expect(toolWords(undefined)).toBe("a tool");
    expect(stepWords("tool", "mcp__hersir__hand_to_coordinator")).toBe("Running hand to coordinator");
    expect(stepWords("tool")).toBe("Running a tool");
  });
});

describe("the line", () => {
  it("says the card's examples word for word", () => {
    expect(said(line("starting", 3 * S))).toBe("Starting Claude Code · 3 s");
    expect(said(line("thinking", 12 * S))).toBe("Thinking · 12 s");
    expect(said(line("writing", 4 * S))).toBe("Writing · 4 s");
    expect(said(line("tool", 8 * S, 55 * S, "Bash"))).toBe("Running Bash · 8 s · 1 min 3 s in all");
    expect(said(line("compacting", MIN + 20 * S))).toBe("Compacting the conversation · 1 min 20 s");
    expect(said(line("asking", 2 * MIN, 0, "Bash"))).toBe("Waiting for your OK below · 2 min");
    expect(said(line("retrying", 5 * S))).toBe("The API is busy, trying again · 5 s");
  });

  it("adds the whole answer's time, apart, only once the answer had a step before this one", () => {
    // the first step: no total
    expect(line("starting", 3 * S, 0)).toEqual({ text: "Starting Claude Code · 3 s", total: null });
    // a step that came less than a second after the start: still none
    expect(line("thinking", 5 * S, 999).total).toBeNull();
    // a second step: the total, apart from the step's words (the line shows it quieter)
    expect(line("thinking", 5 * S, 3 * S)).toEqual({ text: "Thinking · 5 s", total: "8 s in all" });
    expect(line("writing", 30 * S, 11 * MIN).total).toBe("11 min in all");
  });

  it("counts every second", () => {
    const live: LiveStep = { startedAt: T0 - 10 * S, step: "tool", stepSince: T0, stepTool: "Bash" };
    const each = [0, 1, 2, 3, 59, 60, 61].map((s) => said(stepLine(live, T0 + s * S)));
    expect(each).toEqual([
      "Running Bash · 0 s · 10 s in all", "Running Bash · 1 s · 11 s in all", "Running Bash · 2 s · 12 s in all",
      "Running Bash · 3 s · 13 s in all", "Running Bash · 59 s · 1 min 9 s in all", "Running Bash · 1 min · 1 min 10 s in all",
      "Running Bash · 1 min 1 s · 1 min 11 s in all",
    ]);
  });
});

const status = (o: Partial<ChatStatus> = {}): ChatStatus =>
  ({ threadId: "c1", runId: "r1", draft: "", tool: null, seq: 0, startedAt: T0, step: "thinking", stepSince: T0 + 2 * S, ...o });

describe("what the line knows", () => {
  it("takes chat_live's start, step and since; none when the chat doesn't answer", () => {
    expect(fromStatus(null, status())).toEqual({ startedAt: T0, step: "thinking", stepSince: T0 + 2 * S, stepTool: null });
    expect(fromStatus(null, status({ step: "tool", stepTool: "Bash" }))?.stepTool).toBe("Bash");
    expect(fromStatus({ startedAt: T0, step: "writing", stepSince: T0 + 9 * S }, undefined)).toBeNull();
  });

  it("keeps what it knows when chat_live comes from a Hersir from before HT-61 (over Remote), which says no step", () => {
    const old = { threadId: "c1", runId: "r1", draft: "", tool: null, seq: 0 } as unknown as ChatStatus;
    expect(fromStatus(null, old)).toBeNull();
    const cur: LiveStep = { startedAt: T0, step: "writing", stepSince: T0 + S };
    expect(fromStatus(cur, old)).toBe(cur);
  });

  it("keeps a step it heard of after chat_live's, and takes chat_live's start when it had only guessed it", () => {
    // heard "writing" at +5 s before it knew the start (a step event first): the start was a guess
    const guessed = withStep(null, { step: "writing", stepSince: T0 + 5 * S });
    expect(guessed).toEqual({ startedAt: T0 + 5 * S, step: "writing", stepSince: T0 + 5 * S, stepTool: null });
    expect(fromStatus(guessed, status())).toEqual({ startedAt: T0, step: "writing", stepSince: T0 + 5 * S, stepTool: null });
    // a start it knew stays
    const known: LiveStep = { startedAt: T0 - MIN, step: "tool", stepSince: T0 + 5 * S, stepTool: "Bash" };
    expect(fromStatus(known, status())).toBe(known);
    // chat_live newer than what it heard: chat_live's
    expect(fromStatus({ startedAt: T0, step: "starting", stepSince: T0 }, status())?.step).toBe("thinking");
  });

  it("follows the step events: a new step keeps the answer's start, an older event changes nothing", () => {
    let cur = withStep(null, { step: "starting", stepSince: T0 });
    cur = withStep(cur, { step: "thinking", stepSince: T0 + 3 * S });
    cur = withStep(cur, { step: "tool", stepSince: T0 + 9 * S, stepTool: "mcp__hersir__get_overview" });
    expect(cur).toEqual({ startedAt: T0, step: "tool", stepSince: T0 + 9 * S, stepTool: "mcp__hersir__get_overview" });
    expect(withStep(cur, { step: "thinking", stepSince: T0 + 4 * S })).toBe(cur);
    cur = withStep(cur, { step: "thinking", stepSince: T0 + 12 * S });
    expect(cur.stepTool).toBeNull();
    expect(said(stepLine(cur, T0 + 15 * S))).toBe("Thinking · 3 s · 15 s in all");
  });

  it("starts again with the next answer (to messages queued meanwhile): its time counts from its own start", () => {
    let cur = withStep(null, { step: "starting", stepSince: T0 });
    cur = withStep(cur, { step: "writing", stepSince: T0 + 40 * S });
    cur = withStep(cur, { step: "starting", stepSince: T0 + 50 * S });
    expect(cur).toEqual({ startedAt: T0 + 50 * S, step: "starting", stepSince: T0 + 50 * S, stepTool: null });
    expect(said(stepLine(cur, T0 + 52 * S))).toBe("Starting Claude Code · 2 s");
  });
});
