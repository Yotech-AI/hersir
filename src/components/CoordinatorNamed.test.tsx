// HT-56 QA: while a card's question is with its project's Coordinator (Task.withCoordinator), the board (both layouts), the
// List view and the card's Properties name it: the badge Coordinator, "Its question is with HT Coordinator", "With HT
// Coordinator". A card whose question is with the Chief (a project without a Coordinator) keeps the Chief's words. HT-74's
// dot stays beside the badge. Rendered to HTML on the server, as BoardWorkDot.test.tsx and CardFlow.test.tsx do.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Task, Team, WorkflowState } from "../types";
import { Board } from "./Board";
import { TaskList } from "./TaskList";
import { Properties } from "./Properties";

const states: WorkflowState[] = [{ id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a2" }];
const task = (n: number, more: Partial<Task> = {}): Task => ({
  id: `t${n}`, identifier: `HT-${n}`, projectId: "p1", title: `Card ${n}`, descriptionMd: "", stateId: "s-prog", stateName: "In progress",
  stateCategory: "in_progress", priority: 0, labels: [], hold: null, holdReason: null, bounceCount: 0, failCount: 0, sortKey: `a${n}`,
  testing: true, createdAt: 0, updatedAt: 0, byHand: false, screenshots: null, ...more,
} as Task);

// HT-1 with HT Coordinator; GA-2 with the Chief (its project has no Coordinator); HT-3 HT Coordinator escalated it to you
const tasks = [
  task(1, { hold: "needs_decision", holdReason: "CSV or JSON?", withLead: true, withCoordinator: "HT Coordinator" }),
  task(2, { identifier: "GA-2", hold: "needs_decision", holdReason: "CSV or JSON?", withLead: true, withCoordinator: null }),
  task(3, { hold: "needs_decision", holdReason: "HT Coordinator escalated to you: money", withLead: false, withCoordinator: null }),
];

const card = (html: string, id: string) => {
  const at = html.indexOf(`data-card="${id}"`);
  if (at < 0) return "";
  const next = html.indexOf("data-card=", at + 1);
  return html.slice(html.lastIndexOf("<div", at), next < 0 ? undefined : next);
};

const COORDINATOR_BADGE = '<span class="badge live" title="Its question is with HT Coordinator">Coordinator</span>';
const CHIEF_BADGE = '<span class="badge live" title="Its question is with the Chief">Chief</span>';

describe.each([["the board", false], ["the chat side panel's compact board", true]])("%s (HT-56)", (_, compact) => {
  const html = renderToStaticMarkup(<Board states={states} tasks={tasks} compact={compact} onMove={() => {}} onOpen={() => {}} />);
  it("a card with HT Coordinator: the teal badge Coordinator, 'Its question is with HT Coordinator', not On hold", () => {
    const c = card(html, "HT-1");
    expect(c).toContain(COORDINATOR_BADGE);
    expect(c).not.toContain("Chief");
    expect(c).not.toContain("On hold");
  });
  it("a card with the Chief keeps the Chief's badge", () => {
    const c = card(html, "GA-2");
    expect(c).toContain(CHIEF_BADGE);
    expect(c).not.toContain("Coordinator");
  });
  it("a card HT Coordinator escalated to you is On hold", () => {
    const c = card(html, "HT-3");
    expect(c).toContain('<span class="badge needs">On hold</span>');
    expect(c).not.toContain("badge live");
  });
});

describe("the board keeps HT-74's dot beside the badge", () => {
  it("while an agent works on the card, the dot follows the id and the badge follows the dot", () => {
    const html = renderToStaticMarkup(<Board states={states} tasks={tasks} working={new Map([["t1", "Backend Agent"]])} onMove={() => {}} onOpen={() => {}} />);
    const c = card(html, "HT-1");
    const id = c.indexOf(">HT-1</span>");
    const dot = c.indexOf("work-dot");
    const badge = c.indexOf(COORDINATOR_BADGE);
    expect(id).toBeGreaterThan(0);
    expect(dot).toBeGreaterThan(id);
    expect(badge).toBeGreaterThan(dot);
  });
});

describe("the List view (HT-56)", () => {
  const html = renderToStaticMarkup(<TaskList groups={[{ key: "s-prog", label: "In progress", category: "in_progress", tasks }]}
    showHeads={false} live={new Map()} empty="" />);
  const row = (id: string) => {
    const at = html.indexOf(`>${id}<`);
    return html.slice(at, html.indexOf("</a>", at));
  };
  it("names HT Coordinator in the badge's hover text, and keeps the Chief's", () => {
    expect(row("HT-1")).toContain(COORDINATOR_BADGE);
    expect(row("GA-2")).toContain(CHIEF_BADGE);
    expect(row("HT-3")).toContain('<span class="badge needs">On hold</span>');
  });
});

describe("the card's Properties (HT-56)", () => {
  const team = { id: "team", name: "Software", members: [], labels: [], states } as unknown as Team;
  const props = (t: Task) => renderToStaticMarkup(<Properties task={t} team={team} people={[]} onError={() => {}} onClose={() => {}} />);
  it("the Hold row: With HT Coordinator, which answers it or asks you", () => {
    expect(props(tasks[0])).toContain('<span class="badge live" title="HT Coordinator answers it, or asks you in the chat">With HT Coordinator</span>');
  });
  it("the Chief's stays the Chief's", () => {
    const html = props(tasks[1]);
    expect(html).toContain('<span class="badge live" title="The Chief answers it, or asks you in the chat">With the Chief</span>');
    expect(html).not.toContain("Coordinator");
  });
});
