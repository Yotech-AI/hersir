// HT-11 QA: an answer's details (a run's open row in the Runs list) say how much of its input came from the prompt cache:
// "Tokens 40k in (80% from cache), 2k out". A run that read nothing from it, or from before HT-11, shows its tokens as
// before. Rendered to HTML on the server with the row open, as RunHistoryLead.test.tsx does: React's useState is replaced
// so `useState(false)` (the row's open switch) starts true, and effects don't run, so nothing loads.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Run } from "../types";

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init?: unknown) => [init === false ? true : init, () => {}]) as unknown as typeof R.useState;
  const useEffect = (() => {}) as typeof R.useEffect;
  return { ...R, default: { ...R, useState, useEffect }, useState, useEffect };
});
vi.mock("../api", () => ({ runCommits: () => Promise.resolve([]), runEvents: () => Promise.resolve([]) }));

const { RunHistory } = await import("./RunHistory");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();
const answer = (more: Partial<Run>): Run => ({
  id: "01HZRUN0000000000000000001", agentId: "lead", agentName: "Team Lead", taskId: null, roleKey: "lead", trigger: "chat",
  status: "succeeded", createdAt: 1, costUsdMicros: 12_000, inputTokens: 40_000, outputTokens: 2_000, logPath: "/runs/r.jsonl", ...more,
} as Run);
const render = (r: Run) => text(renderToStaticMarkup(<RunHistory runs={[r]} />));

describe("a run's details: how much of its input came from the prompt cache (HT-11)", () => {
  it("says the share beside the input tokens", () => {
    expect(render(answer({ cacheReadTokens: 32_000 }))).toContain("Tokens 40k in (80% from cache), 2k out");
  });
  it("says nothing of the cache for a run that read nothing from it, or from before", () => {
    for (const r of [answer({ cacheReadTokens: 0 }), answer({})]) {
      const t = render(r);
      expect(t).toContain("Tokens 40k in, 2k out");
      expect(t).not.toContain("from cache");
    }
  });
});
