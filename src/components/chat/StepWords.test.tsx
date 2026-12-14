// HT-61 QA: the words of the working line (StepWords), as the window draws them, rendered to HTML on the server with the clock
// mocked (lib/windowFocus's useClock): the step and its time, counting every second; once the answer had more than one step
// the whole answer's time in a span of its own, which the line shows quieter (.chat-working-total, opacity, no live colour);
// "Working" and the time since the line showed while the chat doesn't know the step.
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { LiveStep } from "../../lib/chatSteps";

const h = vi.hoisted(() => ({ now: 0 }));
vi.mock("../../lib/windowFocus", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useClock: () => h.now }));
const { StepWords } = await import("./StepWords");

const T0 = 1_797_069_600_000;
const draw = (live: LiveStep | null, now: number) => { h.now = now; return renderToStaticMarkup(<StepWords live={live} />).replace(/<!-- -->/g, ""); };
const words = (html: string) => html.replace(/<[^>]+>/g, "");
// the styles are read from disk (vitest hands a .css import back empty); node:fs through a computed specifier, as
// ChatFigmaLook.test.tsx does, so the app's type check doesn't need Node's types
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const css: string = fs.readFileSync(new URL("../../styles/components.css", import.meta.url), "utf8");

afterEach(() => { vi.useRealTimers(); });

describe("the working line's words", () => {
  it("say the step and its time, one span, with no total for the answer's first step", () => {
    const html = draw({ startedAt: T0, step: "starting", stepSince: T0 }, T0 + 3000);
    expect(html).toBe('<span class="chat-working-words">Starting Claude Code · 3 s</span>');
  });

  it("count every second", () => {
    const live: LiveStep = { startedAt: T0, step: "thinking", stepSince: T0 };
    expect([0, 1, 2, 3, 12].map((s) => words(draw(live, T0 + s * 1000)))).toEqual(
      ["Thinking · 0 s", "Thinking · 1 s", "Thinking · 2 s", "Thinking · 3 s", "Thinking · 12 s"]);
  });

  it("add the whole answer's time in a span of its own once the answer had more than one step", () => {
    const html = draw({ startedAt: T0 - 55_000, step: "tool", stepSince: T0, stepTool: "Bash" }, T0 + 8000);
    expect(html).toBe('<span class="chat-working-words">Running Bash · 8 s<span class="chat-working-total"> · 1 min 3 s in all</span></span>');
  });

  it("say Waiting for your OK below while a question waits, with its time", () => {
    expect(words(draw({ startedAt: T0 - 30_000, step: "asking", stepSince: T0, stepTool: "Bash" }, T0 + 120_000)))
      .toBe("Waiting for your OK below · 2 min · 2 min 30 s in all");
  });

  it("say Working, counted from when the line showed, while the chat doesn't know the step", () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(T0);
    expect(words(draw(null, T0 + 4000))).toBe("Working · 4 s");
  });

  it("show the total in the line's quieter tone: less opacity, no colour of its own and no live colour", () => {
    const rule = /\.chat-working-total\s*\{([^}]*)\}/.exec(css)?.[1] ?? "";
    expect(rule).toMatch(/opacity:\s*0\.\d+/);
    expect(rule).not.toMatch(/color|--live|animation/);
  });
});
