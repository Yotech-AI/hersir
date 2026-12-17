// HT-112 QA: a batch on the board (HT-111's feature batches). In each lane its cards sit together in one group under the
// batch's name and its state (with the dot of a column kind and always words), in the batch's order with its QA card last,
// at the place of its first card there; other cards keep their places. A batch card names its batch first in its quiet
// line, before "after …"; its QA card doesn't (its title names the batch); a card in no batch looks as before. The compact
// board (the chat's Board tab) shows the same groups, with the name under a card's title. Rendered to HTML on the server,
// with every rail open as in BoardBuildsOn.test.tsx.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Batch, BatchCard, Task, WorkflowState } from "../types";
import { boardBatches } from "../lib/batches";

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => R.useState(init instanceof Set && init.size === 0 ? { has: () => true } : init)) as typeof R.useState;
  return { ...R, default: { ...R, useState }, useState };
});

const { Board } = await import("./Board");

const states: WorkflowState[] = [
  { id: "s-todo", name: "To do", category: "ready", sortKey: "a1", auto: true, agentIds: ["backend"] },
  { id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a2", auto: true, agentIds: ["backend"] },
  { id: "s-test", name: "Testing", category: "testing", sortKey: "a3", auto: true, agentIds: ["qa"] },
  { id: "s-done", name: "Done", category: "done", sortKey: "a4", auto: false, agentIds: [] },
];
const at = (id: string) => states.find((s) => s.id === id)!;
const task = (n: number, stateId: string, more: Partial<Task> = {}): Task => ({
  id: `t${n}`, identifier: `HT-${n}`, projectId: "p1", title: `Card ${n}`, descriptionMd: "", stateId, stateName: at(stateId).name,
  stateCategory: at(stateId).category, priority: 0, labels: [], bounceCount: 0, failCount: 0, sortKey: `a${n}`, testing: true, createdAt: 0,
  updatedAt: 0, byHand: false, screenshots: null, ...more,
} as Task);
const bc = (t: Task, pos: number, merged = false): BatchCard => ({
  id: t.id, identifier: t.identifier, title: t.title, column: t.stateName, category: t.stateCategory, pos, merged,
});

// A batch of 3 cards in To do, shuffled on the board by their sort keys (HT-12 first, then HT-10, HT-11), with cards in no
// batch before, between and after them.
const t9 = task(9, "s-todo", { sortKey: "a01", title: "Before the batch" });
const t12 = task(12, "s-todo", { sortKey: "a02", batchId: "b1", title: "Team templates (docs)", waitsFor: ["HT-10"] });
const t20 = task(20, "s-todo", { sortKey: "a03", title: "Between the batch's cards" });
const t10 = task(10, "s-todo", { sortKey: "a04", batchId: "b1", title: "Team templates (backend)", labels: [{ id: "l1", name: "backend", color: "#00f" }] as Task["labels"] });
const t21 = task(21, "s-todo", { sortKey: "a05", title: "After the batch" });
const t11 = task(11, "s-todo", { sortKey: "a06", batchId: "b1", title: "Team templates (screens)" });
const t30 = task(30, "s-prog", { title: "Somewhere else" });
const tasks = [t9, t12, t20, t10, t21, t11, t30];
const batch = (merged: [boolean, boolean, boolean], more: Partial<Batch> = {}): Batch => ({
  id: "b1", projectId: "p1", name: "team-templates", branch: "hersir/batch-team-templates", createdAt: 0,
  cards: [bc(t10, 1, merged[0]), bc(t11, 2, merged[1]), bc(t12, 3, merged[2])], ...more,
});

const draw = (list: Task[], batches?: Batch[], compact = false) => renderToStaticMarkup(
  <Board states={states} onMove={() => {}} onOpen={() => {}} working={new Map()} tasks={list} compact={compact}
    batches={batches ? boardBatches(batches, list) : undefined} />);
// dnd-kit numbers its description per render
const text = (s: string) => s.replace(/DndDescribedBy-\d+/g, "DndDescribedBy").replace(/&#x27;/g, "'").replace(/&amp;/g, "&").replace(/&quot;/g, '"');
/** The cards in a lane, in the order shown. */
const lane = (html: string, stateName: string) => {
  const from = html.indexOf(`>${stateName}<`);
  const next = states.map((s) => html.indexOf(`>${s.name}<`, from + 1)).filter((i) => i > from).sort((a, b) => a - b)[0];
  return [...html.slice(from, next).matchAll(/data-card="([^"]+)"/g)].map((m) => m[1]);
};
/** The whole <div> element (its tag, everything in it and its end) whose opening tag holds `html[at]`. */
const element = (html: string, at: number) => {
  const from = html.lastIndexOf("<div", at);
  const re = /<div\b|<\/div>/g;
  re.lastIndex = from;
  let depth = 0;
  for (let m = re.exec(html); m; m = re.exec(html)) {
    depth += m[0] === "</div>" ? -1 : 1;
    if (depth === 0) return html.slice(from, m.index + m[0].length);
  }
  return html.slice(from);
};
/** A batch's group: its opening tag, all of it, and its cards in order. */
const group = (html: string, name: string) => {
  const at = html.indexOf(`data-batch="${name}"`);
  if (at < 0) return null;
  const body = element(html, at);
  return { open: text(body.slice(0, body.indexOf(">") + 1)), body: text(body), cards: [...body.matchAll(/data-card="([^"]+)"/g)].map((m) => m[1]) };
};
/** One card's HTML, all of it and nothing else. */
const card = (html: string, id: string) => {
  const at = html.indexOf(`data-card="${id}"`);
  return at < 0 ? "" : text(element(html, at));
};

describe("a batch of 3 cards on the board (HT-112)", () => {
  const html = draw(tasks, [batch([false, false, false])]);

  it("shows its cards together under its name, in the batch's order, with its state line", () => {
    const g = group(html, "team-templates")!;
    expect(g).not.toBeNull();
    expect(g.cards).toEqual(["HT-10", "HT-11", "HT-12"]);
    expect(g.open).toContain('class="batch-group"');
    expect(g.open).toContain('role="group"');
    expect(g.open).toContain('aria-label="Batch team-templates: 0 of 3 merged into the feature branch"');
    expect(g.body).toMatch(/<div class="batch-head"><span class="batch-name" title="team-templates">team-templates<\/span>/);
    // the state has its words and a dot (the colour is never alone)
    expect(g.body).toMatch(/<span class="batch-state"><span class="col-dot [^"]*" aria-hidden="true"><\/span>0 of 3 merged into the feature branch<\/span>/);
  });

  it("puts the group at the place of the batch's first card; other cards keep their places", () => {
    expect(lane(html, "To do")).toEqual(["HT-9", "HT-10", "HT-11", "HT-12", "HT-20", "HT-21"]);
    expect(lane(html, "In progress")).toEqual(["HT-30"]);
    // one group only, and no card outside the batch in it
    expect(html.split('class="batch-group"').length - 1).toBe(1);
  });

  it("names the batch on each of its cards, first in the quiet line, before 'after …' and the labels", () => {
    for (const id of ["HT-10", "HT-11", "HT-12"]) {
      expect(card(html, id)).toContain('<span class="batch" title="In the batch team-templates">team-templates</span>');
    }
    const docs = card(html, "HT-12");
    expect(docs.indexOf('class="batch"')).toBeLessThan(docs.indexOf('class="waits"'));
    const backend = card(html, "HT-10");
    expect(backend.indexOf('class="batch"')).toBeLessThan(backend.indexOf("label-chip"));
  });

  it("leaves a card in no batch as it was", () => {
    const before = draw(tasks);
    for (const id of ["HT-9", "HT-20", "HT-21", "HT-30"]) {
      expect(card(html, id)).not.toContain('class="batch"');
      // the same card as on a board without batches
      expect(card(html, id)).toBe(card(before, id));
    }
    expect(card(html, "HT-30")).not.toContain("quiet");
  });

  it("without batches, the board is exactly as before", () => {
    const plain = draw(tasks);
    expect(plain).not.toMatch(/batch-group|batch-head|class="batch"/);
    expect(text(draw(tasks, []))).toBe(text(plain));
    expect(lane(plain, "To do")).toEqual(["HT-9", "HT-12", "HT-20", "HT-10", "HT-21", "HT-11"]);
  });

  it("no text says Inbox, New task or New chat", () => {
    expect(text(html)).not.toMatch(/inbox|new task|new chat/i);
  });
});

describe("the state follows the batch (HT-112)", () => {
  it("counts each card merged into the feature branch", () => {
    expect(group(draw(tasks, [batch([true, false, false])]), "team-templates")!.open).toContain("1 of 3 merged into the feature branch");
    expect(group(draw(tasks, [batch([true, true, false])]), "team-templates")!.open).toContain("2 of 3 merged into the feature branch");
  });

  it("is With QA with every card merged and its QA card, which sits last without the batch's name", () => {
    const qa = task(40, "s-todo", { sortKey: "a00", batchId: "b1", title: "Batch: team-templates" });
    const list = [qa, ...tasks];
    const html = draw(list, [batch([true, true, true], { qaTaskId: qa.id })]);
    const g = group(html, "team-templates")!;
    expect(g.open).toContain('aria-label="Batch team-templates: With QA"');
    expect(g.cards).toEqual(["HT-10", "HT-11", "HT-12", "HT-40"]);
    expect(card(html, "HT-40")).not.toContain('class="batch"');
  });

  it("is Pull request to main open, then Merged, from its QA card's pull request", () => {
    const qa = (prState: Task["prState"]) => task(40, "s-test", { batchId: "b1", title: "Batch: team-templates", prUrl: "https://github.com/o/r/pull/7", prState });
    const open = [qa("open"), ...tasks];
    expect(group(draw(open, [batch([true, true, true], { qaTaskId: "t40" })]), "team-templates")!.body).toContain("Pull request to main open");
    const merged = [qa("merged"), ...tasks];
    expect(group(draw(merged, [batch([true, true, true], { qaTaskId: "t40" })]), "team-templates")!.body).toContain(">Merged</span>");
    expect(group(draw(tasks, [batch([true, true, true], { mergedAt: 1 })]), "team-templates")!.open).toContain("Batch team-templates: Merged");
  });

  it("shows a group in each lane where the batch has cards", () => {
    const moved = tasks.map((t) => (t.id === "t10" ? { ...t, stateId: "s-prog", stateName: "In progress", stateCategory: "in_progress" } : t));
    const html = draw(moved, [batch([false, false, false])]);
    expect(html.split('data-batch="team-templates"').length - 1).toBe(2);
    expect(lane(html, "In progress")).toEqual(["HT-10", "HT-30"]);
    expect(lane(html, "To do")).toEqual(["HT-9", "HT-11", "HT-12", "HT-20", "HT-21"]);
  });
});

describe("the compact board (the chat's Board tab)", () => {
  const html = draw(tasks, [batch([true, false, false])], true);

  it("shows the same group, with the batch's name under each card's title", () => {
    const g = group(html, "team-templates")!;
    expect(g.cards).toEqual(["HT-10", "HT-11", "HT-12"]);
    expect(g.open).toContain("1 of 3 merged into the feature branch");
    expect(card(html, "HT-11")).toMatch(/<div class="title">Team templates \(screens\)<\/div><div class="batch" title="In the batch team-templates">team-templates<\/div>/);
    expect(card(html, "HT-9")).not.toContain('class="batch"');
  });
});
