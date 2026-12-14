// HT-42 QA (Figma hersir-slim, frame 23 Board): the board's column heads in sentence case (the kind's dot, the name, the
// count, Auto as a small tag; the old note is the name's tooltip) and a card's top line (the id, the agent's two letters)
// and one quiet line with what applies: "after …", label chips (Must have in needs), a running card's CLI, model and
// minutes, a pull request's number with "QA passed" in Review, "merged · #207" in Done. Done is a rail until it's opened,
// which a server render can't click, so here every rail starts open (as in BoardByHand.test).
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Member, Task, WorkflowState } from "../types";
import type { CardRun } from "../lib/boardCard";

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => R.useState(init instanceof Set && init.size === 0 ? { has: () => true } : init)) as typeof R.useState;
  return { ...R, default: { ...R, useState }, useState };
});

const { Board } = await import("./Board");

const states: WorkflowState[] = [
  { id: "s-todo", name: "To do", category: "ready", sortKey: "a1", auto: true, agentIds: ["be"] },
  { id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a2", auto: true, agentIds: ["be"] },
  { id: "s-test", name: "Testing", category: "testing", sortKey: "a3", auto: false, agentIds: ["qa"] },
  { id: "s-rv", name: "Review", category: "review", sortKey: "a4" },
  { id: "s-dep", name: "Deploy", category: "deploy", sortKey: "a5" },
  { id: "s-done", name: "Done", category: "done", sortKey: "a6" },
];
const member = (actorId: string, name: string, roleKey: string, model?: string): Member => ({ actorId, name, kind: "agent", roleKey, handle: actorId,
  status: "active", isLead: false, allowedTools: [], chatEnabled: false, model }) as Member;
const members = [member("be", "Backend Agent", "backend", "claude-sonnet-5-5"), member("fe", "Frontend Agent", "frontend"), member("qa", "QA Agent", "qa")];
const task = (n: number, stateId: string, more: Partial<Task> = {}): Task => {
  const s = states.find((x) => x.id === stateId)!;
  return { id: `t${n}`, identifier: `WEB-${n}`, projectId: "p1", title: `Card ${n}`, descriptionMd: "", stateId, stateName: s.name, stateCategory: s.category,
    priority: 0, labels: [], bounceCount: 0, failCount: 0, sortKey: `a${n}`, testing: true, createdAt: 0, updatedAt: 0, byHand: false, ...more } as Task;
};
const card = (html: string, id: string) => {
  const at = html.indexOf(`data-card="${id}"`);
  const next = html.indexOf("data-card=", at + 1);
  return html.slice(at, next < 0 ? undefined : next);
};
const head = (html: string, col: string) => {
  const at = html.indexOf(`data-col="${col}"`);
  return html.slice(at, html.indexOf("</div>", at));
};

const now = 1_000_000_000;
const runs = new Map<string, CardRun>([
  ["t2", { agentId: "be", cliKind: "claude_code", model: "claude-opus-5-5", sinceMs: now - 10 * 60_000 }],
  // no model of its own: its agent's
  ["t3", { agentId: "be", cliKind: "codex", model: null, sinceMs: now - 3 * 60_000 }],
]);
const tasks = [
  task(1, "s-todo", { waitsFor: ["WEB-52", "WEB-54"], labels: [{ id: "l1", name: "Must have", color: "#f00" }, { id: "l2", name: "frontend", color: "#0f0" }] as Task["labels"],
    assigneeId: "fe", assigneeName: "Frontend Agent", assigneeKind: "agent" }),
  task(2, "s-prog", { assigneeId: "fe", assigneeName: "Frontend Agent", assigneeKind: "agent" }),
  task(3, "s-prog"),
  task(4, "s-rv", { prUrl: "https://github.com/acme/web/pull/212", prState: "open" }),
  task(5, "s-rv", { prUrl: "https://github.com/acme/web/pull/213", prState: "open", testing: false }),
  task(6, "s-done", { prUrl: "https://github.com/acme/web/pull/207", prState: "merged" }),
  task(7, "s-todo"),
];
const html = renderToStaticMarkup(<Board states={states} tasks={tasks} members={members} onMove={() => {}} onOpen={() => {}}
  working={new Map([["t2", "Backend Agent"], ["t3", "Backend Agent"]])} runs={runs} now={now} />);

describe("the board's column heads (HT-42)", () => {
  it("have the kind's dot, the name, the count, and no note under the head", () => {
    expect(head(html, "To do")).toContain('<span class="col-dot ring" aria-hidden="true"></span><span class="name" title="Auto: Backend Agent">To do</span><span class="n">2</span>');
    expect(head(html, "In progress")).toContain('class="col-dot work"');
    expect(head(html, "Testing")).toContain('class="col-dot testing"');
    expect(head(html, "Review")).toContain('class="col-dot review"');
    expect(head(html, "Deploy")).toContain('class="col-dot deploy"');
    expect(head(html, "Done")).toContain('class="col-dot done"');
    expect(html).not.toContain("col-note");
  });

  it("tag Auto columns that take agents, and no other column", () => {
    expect(head(html, "To do")).toContain('<span class="auto-tag" title="Auto: Backend Agent">Auto</span>');
    expect(head(html, "In progress")).toContain(">Auto</span>");
    expect(head(html, "Testing")).not.toContain("auto-tag");
    expect(head(html, "Review")).not.toContain("auto-tag");
    expect(head(html, "Done")).not.toContain("auto-tag");
  });

  it("put the old note in the name's tooltip: a manual column's and Review's", () => {
    expect(head(html, "Testing")).toContain('<span class="name" title="Manual: press Run on a card">Testing</span>');
    expect(head(html, "Review")).toContain('<span class="name" title="Waiting for your review">Review</span>');
  });
});

describe("a card on the board (HT-42)", () => {
  it("has the id and the agent's two letters on its top line, whose they are as their tooltip, and then the title", () => {
    const c = card(html, "WEB-1");
    expect(c).toMatch(/<div class="top"><span class="id">WEB-1<\/span><span class="agent-badge" title="Frontend Agent">FE<\/span><\/div><div class="title">Card 1<\/div>/);
    expect(card(html, "WEB-7")).not.toContain("agent-badge");
  });

  it("a waiting card says 'after …' and shows its labels as chips, Must have in the needs colours", () => {
    const c = card(html, "WEB-1");
    expect(c).toContain('<div class="quiet"><span class="waits" title="Waits for these cards to be merged:\nWEB-52\nWEB-54">after WEB-52, WEB-54</span>');
    expect(c).toContain('<span class="label-chip must">Must have</span><span class="label-chip">frontend</span>');
  });

  it("a running card has its runner's two letters and its CLI, model and minutes", () => {
    const c = card(html, "WEB-2");
    expect(c).toContain('<span class="agent-badge" title="Backend Agent">BE</span>');
    expect(c).toContain('<span class="run" title="Backend Agent is working"><span class="cli">C</span>Opus 5.5 · 10 min</span>');
    expect(c).not.toContain('class="working"');
  });

  it("a run without a model of its own shows its agent's", () => {
    expect(card(html, "WEB-3")).toContain('<span class="cli">X</span>Sonnet 5.5 · 3 min</span>');
  });

  it("in Review: the pull request's number with QA passed, but no QA passed when it skipped testing", () => {
    const c = card(html, "WEB-4");
    expect(c).toContain('<span class="pr" title="Pull request: open on GitHub">#212</span><span class="passed">QA passed</span>');
    expect(c).not.toContain("PR #212");
    const skipped = card(html, "WEB-5");
    expect(skipped).toContain(">#213</span>");
    expect(skipped).not.toContain("QA passed");
  });

  it("in Done: 'merged · #207'", () => {
    expect(card(html, "WEB-6")).toContain(">merged · #207</span>");
  });

  it("without anything that applies has no quiet line", () => {
    expect(card(html, "WEB-7")).not.toContain('class="quiet"');
  });
});
