// HT-30 QA: the progress block's words and numbers (src/lib/chatProgress.ts), from what the Chief's show_progress returned
// and the chat saved with the answer (src-tauri/src/tools/progress.rs). progressOf reads only a show_progress call of
// Hersir's own that ended well and whose result reads as one; the strip is the columns' cards added up (the project's open
// and done cards); the head says "working · 4 h 12 min", with "then" on an answer older than ten minutes; the model and
// effort read "Opus 5.5 · High"; the foot reads "3.4M tokens today · QA sent 2 cards back · nothing waits for you".
import { describe, expect, it } from "vitest";
import {
  cliLetter, duration, effortLabel, footText, headState, isThen, modelLabel, modelText, moreRunning, progressOf, stepText, stripLabel, stripTotal,
  THEN_AFTER_MS,
} from "./chatProgress";
import { toolCard } from "./chat";
import type { ChatMessage } from "../types";

const AT = 1_765_500_000_000;

/** Frame 27: shop-web, working for 4 h 12 min on Claude 2, Opus 5.5 at high effort. */
const FRAME = {
  project: { id: "p-web", key: "SHOP", name: "shop-web", color: "#2f9e6e" },
  at: AT,
  state: "working",
  minutes: 252,
  cli: { kind: "claude_code", name: "Claude 2" },
  model: "claude-opus-5-5",
  effort: "high",
  columns: [
    { name: "Done", category: "done", cards: 9 }, { name: "Review", category: "review", cards: 1 }, { name: "Testing", category: "testing", cards: 2 },
    { name: "In progress", category: "in_progress", cards: 3 }, { name: "To do", category: "ready", cards: 3 }, { name: "Backlog", category: "backlog", cards: 6 },
  ],
  open: 15,
  done: 9,
  running_count: 3,
  running: [
    { task: "SHOP-41", title: "Shipping options", column: "In progress", agent: "Frontend Agent", role: "frontend", step: "Edit: src/checkout/Shipping.tsx", minutes: 12 },
    { task: "SHOP-44", title: "Carrier rates", column: "In progress", agent: "Backend Agent", role: "backend", step: null, minutes: 75 },
    { task: "SHOP-38", title: "Coupons", column: "Testing", agent: "QA Agent", role: "qa", step: "Bash: npm test", minutes: 3 },
  ],
  tokens_today: 3_400_000,
  sent_back_today: 2,
  waiting: 0,
};

let n = 0;
const call = (result: unknown, more: Partial<ChatMessage> = {}): ChatMessage => ({
  id: `m${++n}`, threadId: "main", role: "tool", createdAt: AT + 5, toolName: "mcp__hersir__show_progress",
  tool: { input: { project: "shop-web" }, result: typeof result === "string" ? result : JSON.stringify(result), isError: false }, ...more,
});

describe("progressOf: the block's numbers from the saved call", () => {
  it("reads frame 27's result", () => {
    const p = progressOf(call(FRAME))!;
    expect(p).toEqual({
      project: { id: "p-web", key: "SHOP", name: "shop-web", color: "#2f9e6e" }, at: AT, state: "working", minutes: 252,
      cli: { kind: "claude_code", name: "Claude 2" }, model: "claude-opus-5-5", effort: "high", columns: FRAME.columns, open: 15, done: 9,
      running: FRAME.running, runningCount: 3, tokensToday: 3_400_000, sentBackToday: 2, waiting: 0,
    });
  });

  it("makes the strip of the columns: their cards add up to the project's open and done cards", () => {
    const p = progressOf(call(FRAME))!;
    expect(stripTotal(p)).toBe(24);
    expect(stripTotal(p)).toBe(p.open + p.done);
    expect(stripLabel(p)).toBe("Done 9, Review 1, Testing 2, In progress 3, To do 3, Backlog 6 of 24 cards");
    expect(stripLabel({ columns: [{ name: "To do", category: "ready", cards: 1 }] })).toBe("To do 1 of 1 card");
    expect(stripTotal({ columns: [] })).toBe(0);
  });

  it("leaves out a column without cards and a running card without an id; an older result without at keeps the message's time", () => {
    const p = progressOf(call({ ...FRAME, at: undefined, columns: [...FRAME.columns, { name: "Deploy", category: "deploy", cards: 0 }, { cards: 2 }],
      running: [...FRAME.running, { title: "no id" }, null] }))!;
    expect(p.columns.map((c) => c.name)).toEqual(["Done", "Review", "Testing", "In progress", "To do", "Backlog"]);
    expect(p.running.map((r) => r.task)).toEqual(["SHOP-41", "SHOP-44", "SHOP-38"]);
    expect(p.at).toBe(AT + 5);
  });

  it("an idle project: no time, CLI, model or effort; how many run is at least the rows it lists", () => {
    const p = progressOf(call({ ...FRAME, state: "idle", minutes: null, cli: null, model: null, effort: null, running: [], running_count: 0 }))!;
    expect([p.state, p.minutes, p.cli, p.model, p.effort, p.running, p.runningCount]).toEqual(["idle", null, null, null, null, [], 0]);
    expect(progressOf(call({ ...FRAME, running_count: undefined }))!.runningCount).toBe(3);
    expect(progressOf(call({ ...FRAME, state: "something else" }))!.state).toBe("idle");
    // a result from before the project's id was in it: no id
    expect(progressOf(call({ ...FRAME, project: { key: "SHOP", name: "shop-web" } }))!.project).toEqual({ id: undefined, key: "SHOP", name: "shop-web", color: null });
  });

  it("is null, so the call shows as its tool card, for anything else", () => {
    const ok = call(FRAME);
    expect(progressOf({ ...ok, role: "agent" })).toBeNull();
    expect(progressOf({ ...ok, toolName: "mcp__hersir__get_project" })).toBeNull();
    expect(progressOf({ ...ok, toolName: "mcp__otus__show_progress" })).toBeNull();
    expect(progressOf({ ...ok, toolName: "show_progress" })).toBeNull();
    // still running, refused, or kept for your OK
    expect(progressOf({ ...ok, tool: { input: { project: "shop-web" } } })).toBeNull();
    expect(progressOf({ ...ok, tool: { input: {}, result: "show_progress: no project matches nowhere", isError: true } })).toBeNull();
    // a result that doesn't read as one
    for (const bad of ["not json", "[1, 2]", "null", JSON.stringify({ ...FRAME, project: { key: "SHOP" } }), JSON.stringify({ ...FRAME, columns: "Done 9" })]) {
      expect(progressOf(call(bad)), bad).toBeNull();
    }
    // Hersir's tools before the rename (GA-433) still count
    expect(progressOf({ ...ok, toolName: "mcp__gizai__show_progress" })).not.toBeNull();
  });

  it("a result the chat had to cut (whole JSON with a cut note) still shows", () => {
    expect(progressOf(call({ ...FRAME, running: FRAME.running.slice(0, 1), cut: "This result was too long and was cut" }))!.running).toHaveLength(1);
  });
});

describe("the head: its state and time, with 'then' on an old answer", () => {
  it("says how long it works, in hours and minutes", () => {
    expect([0, 12, 59, 60, 61, 252, 600].map(duration)).toEqual(["0 min", "12 min", "59 min", "1 h", "1 h 1 min", "4 h 12 min", "10 h"]);
    expect(duration(-3)).toBe("0 min");
    expect(duration(12.7)).toBe("12 min");
  });

  it("'working · 4 h 12 min', 'testing · 7 min', 'idle'", () => {
    expect(headState({ state: "working", minutes: 252 }, false)).toBe("working · 4 h 12 min");
    expect(headState({ state: "testing", minutes: 7 }, false)).toBe("testing · 7 min");
    expect(headState({ state: "idle", minutes: null }, false)).toBe("idle");
    expect(headState({ state: "working", minutes: null }, false)).toBe("working");
  });

  it("an old answer says 'then' beside its time", () => {
    expect(headState({ state: "working", minutes: 252 }, true)).toBe("working · 4 h 12 min then");
    expect(headState({ state: "idle", minutes: null }, true)).toBe("idle then");
  });

  it("is old from ten minutes after it was taken", () => {
    expect(THEN_AFTER_MS).toBe(10 * 60_000);
    expect(isThen(AT, AT)).toBe(false);
    expect(isThen(AT, AT + THEN_AFTER_MS)).toBe(false);
    expect(isThen(AT, AT + THEN_AFTER_MS + 1)).toBe(true);
    expect(isThen(AT, AT + 24 * 60 * 60_000)).toBe(true);
  });

  it("names the model and effort as people say them: 'Opus 5.5 · High'", () => {
    expect(modelText({ model: "claude-opus-5-5", effort: "high" })).toBe("Opus 5.5 · High");
    expect([modelLabel("claude-opus-5-5"), modelLabel("opus"), modelLabel("claude-sonnet-4-5-20250929"), modelLabel("claude-fable-5-2"),
      modelLabel("claude-haiku-5-5"), modelLabel("claude-opus-4-1[1m]"), modelLabel("gpt-5"), modelLabel(null), modelLabel(" ")])
      .toEqual(["Opus 5.5", "Opus", "Sonnet 4.5", "Fable 5.2", "Haiku 5.5", "Opus 4.1", "gpt-5", "", ""]);
    expect([effortLabel("high"), effortLabel("xhigh"), effortLabel("LOW"), effortLabel(null)]).toEqual(["High", "Extra high", "Low", ""]);
    expect(modelText({ model: null, effort: "medium" })).toBe("Medium");
    expect(modelText({ model: "claude-sonnet-5-5", effort: null })).toBe("Sonnet 5.5");
    expect(modelText({ model: null, effort: null })).toBe("");
  });

  it("puts the CLI's letter in its badge", () => {
    expect([cliLetter("claude_code", "Claude 2"), cliLetter("codex", "Codex"), cliLetter("gemini", "Gemini"), cliLetter("other", "ollama"), cliLetter("other", " "), cliLetter(null, null)])
      .toEqual(["C", "X", "G", "O", "?", "?"]);
  });
});

describe("the rows and the foot", () => {
  it("a running card's row shows its newest step, else its column", () => {
    expect(stepText(FRAME.running[0]!)).toBe("Edit: src/checkout/Shipping.tsx");
    expect(stepText(FRAME.running[1]!)).toBe("In progress");
  });

  it("says how many more run than it lists", () => {
    expect(moreRunning({ running: progressOf(call(FRAME))!.running, runningCount: 3 })).toBeNull();
    expect(moreRunning({ running: progressOf(call(FRAME))!.running, runningCount: 9 })).toBe("and 6 more running");
  });

  it("reads '3.4M tokens today · QA sent 2 cards back · nothing waits for you'", () => {
    expect(footText({ tokensToday: 3_400_000, sentBackToday: 2, waiting: 0 })).toBe("3.4M tokens today · QA sent 2 cards back · nothing waits for you");
    expect(footText({ tokensToday: 12_345, sentBackToday: 1, waiting: 1 })).toBe("12k tokens today · QA sent 1 card back · 1 thing waits for you");
    expect(footText({ tokensToday: 0, sentBackToday: 0, waiting: 3 })).toBe("0 tokens today · 3 things wait for you");
  });

  it("a call still running or refused is a tool card: 'Looked at the progress of', 'Couldn't look at the progress of'", () => {
    expect(toolCard(call(FRAME, { tool: { input: { project: "shop-web" } } }))).toEqual({ verb: "Looked at the progress of", label: "shop-web", state: "running" });
    expect(toolCard(call(FRAME, { tool: { input: { project: "nowhere" }, result: "no project matches nowhere", isError: true } })))
      .toEqual({ verb: "Couldn't look at the progress of", label: "nowhere", state: "error", detail: "no project matches nowhere" });
  });
});
